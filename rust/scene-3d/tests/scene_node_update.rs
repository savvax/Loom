#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::Mesh;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Value},
    session::{Event, Input, Session},
};
use loom_scene_3d::{Bounds, Command, DocumentScene, Matrix, NoPhysics, Node, Pose, Rest, Scene, Trust, V};
use loom_terrain_particles::rig_math::fused;
use std::collections::HashMap;

struct Dice {
    state: u64,
}

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.state >> 33) % sides as u64) as usize
    }
}

struct Item {
    id: usize,
    parent: usize,
    shape: usize,
    place: [i32; 3],
    turn: [i32; 3],
    scale: i32,
    size: [i32; 3],
    visible: bool,
}

impl Item {
    fn new(id: usize, dice: &mut Dice) -> Self {
        Self {
            id,
            parent: dice.roll(4),
            shape: dice.roll(3),
            place: std::array::from_fn(|_| dice.roll(41) as i32 - 20),
            turn: std::array::from_fn(|_| dice.roll(360) as i32),
            scale: 1 + dice.roll(4) as i32,
            size: std::array::from_fn(|_| 1 + dice.roll(5) as i32),
            visible: dice.roll(5) > 0,
        }
    }
}

struct ItemStorage {
    id: String,
    place: [Input<'static>; 3],
    turn: [Input<'static>; 3],
    size: [Input<'static>; 3],
    parent: i64,
    shape: i64,
    scale: f64,
    visible: bool,
}

impl ItemStorage {
    fn from_item(item: &Item) -> Self {
        let half = |numbers: [i32; 3]| numbers.map(|n| Input::Double(f64::from(n) / 2.));
        Self {
            id: format!("n{}", item.id),
            place: half(item.place),
            turn: half(item.turn),
            size: half(item.size),
            parent: item.parent as i64,
            shape: item.shape as i64,
            scale: f64::from(item.scale) / 2.,
            visible: item.visible,
        }
    }

    fn fields(&self) -> [(&'static str, Input<'_>); 8] {
        [
            ("id", Input::Text(&self.id)),
            ("parent", Input::Int(self.parent)),
            ("shape", Input::Int(self.shape)),
            ("place", Input::List(&self.place)),
            ("turn", Input::List(&self.turn)),
            ("scale", Input::Double(self.scale)),
            ("size", Input::List(&self.size)),
            ("visible", Input::Bool(self.visible)),
        ]
    }
}

const SOURCE: &str = r#"
state items = []
state lift = 0
Scene3D(camera: .perspective(position: [0, 8, 12], target: [0, 0, 0])) {
    for g in range(4) key g {
        Group {
            for n in filter(items, n => n.parent == g && n.shape == 0) key n.id {
                Mesh(.box).position(n.place).rotation(n.turn).scale(n.scale).size(n.size).visible(n.visible).id(n.id)
            }
            for n in filter(items, n => n.parent == g && n.shape == 1) key n.id {
                Mesh(.sphere).position(n.place).rotation(n.turn).scale(n.scale).size(n.size).visible(n.visible).id(n.id)
            }
            for n in filter(items, n => n.parent == g && n.shape == 2) key n.id {
                Mesh(.plane).position(n.place).rotation(n.turn).scale(n.scale).size(n.size).visible(n.visible).id(n.id)
            }
        }.position([g * 3, lift, 0]).rotation([0, g * 30, 0]).visible(g != 3 || lift < 4).id("g\(g)")
    }
}.frame(width: 400, height: 300)
"#;

fn compile(source: &str) -> Vec<u8> {
    let libs = Libraries::standard();
    let opts = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libs,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &opts)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

fn mul_vec(m: Matrix, v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|row| (1..4).fold(m[0][row] * v[0], |sum, k| fused(m[k][row], v[k], sum)))
}

fn mesh_bounds(mesh: &Mesh) -> Bounds {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for v in mesh.vertices() {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(v.position[axis]);
            hi[axis] = hi[axis].max(v.position[axis]);
        }
    }
    Bounds { lo, hi }
}

fn primitive_specs(bytes: &[u8]) -> [(usize, Bounds); 3] {
    let session = Session::open(
        decode(bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
        .unwrap();
    [0, 1, 2].map(|i| {
        let mesh = &frame.picture.instances[i].mesh;
        (mesh.indices().len() / 3, mesh_bounds(mesh))
    })
}

struct Stage<'a> {
    session: Session<'a>,
    scene: DocumentScene,
    root: usize,
}

impl<'a> Stage<'a> {
    fn open(bytes: &'a [u8]) -> Self {
        let session = Session::open(
            decode(bytes, DecodeProfile::Bundled).unwrap(),
            loom_runtime::model::Trust::App,
        )
        .unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        Self {
            session,
            scene: DocumentScene::new(Trust::App),
            root,
        }
    }

    fn show(&mut self, items: &[Item], lift: i64) {
        let storages: Vec<ItemStorage> = items.iter().map(ItemStorage::from_item).collect();
        let records: Vec<[(&'static str, Input<'_>); 8]> =
            storages.iter().map(ItemStorage::fields).collect();
        let list: Vec<Input<'_>> = records.iter().map(|r| Input::Record(r)).collect();
        self.session
            .step(&[
                Event::Set(SlotId(1), Input::Int(lift)),
                Event::Set(SlotId(0), Input::List(&list)),
            ])
            .unwrap();
    }

    fn named_keys(&self) -> HashMap<String, u64> {
        let mut out = HashMap::new();
        for inst in self.session.instances().iter().skip(self.root + 1) {
            let props = inst.properties.slice(self.session.properties()).unwrap();
            if let Some(prop) = props.iter().rev().find(|p| p.key == 48 && p.action.is_none())
                && let Value::String(id) = prop.value
                && let Ok(name) = self.session.values().string(id)
            {
                out.insert(name.to_owned(), inst.identity.0);
            }
        }
        out
    }
}

#[test]
fn changed_trees_match_fresh_ones() {
    let bytes = compile(SOURCE);
    let shape_bytes = compile(
        r#"
Scene3D(camera: .perspective(position: [0, 8, 12], target: [0, 0, 0])) {
    Mesh(.box)
    Mesh(.sphere)
    Mesh(.plane)
}.frame(width: 400, height: 300)
"#,
    );
    let shapes = primitive_specs(&shape_bytes);
    for seed in 1u64..=6 {
        let mut dice = Dice { state: seed };
        let mut next = 12usize;
        let mut lift = 0i64;
        let mut items: Vec<Item> = (0..next).map(|id| Item::new(id, &mut dice)).collect();
        let mut live = Stage::open(&bytes);
        live.show(&items, lift);
        live.scene
            .frame_session(&live.session, 1, live.root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
            .unwrap();
        for step in 0..24 {
            let at = dice.roll(items.len());
            match dice.roll(6) {
                0 => {
                    items.push(Item::new(next, &mut dice));
                    next += 1;
                }
                1 if items.len() > 1 => {
                    items.remove(at);
                }
                2 => items[at].parent = dice.roll(4),
                3 => items[at].visible = !items[at].visible,
                4 => lift = dice.roll(8) as i64,
                _ => {
                    let id = items[at].id;
                    items[at] = Item::new(id, &mut dice);
                }
            }
            live.show(&items, lift);
            let mut fresh = Stage::open(&bytes);
            fresh.show(&items, lift);
            let live_names = live.named_keys();
            let fresh_names = fresh.named_keys();
            let live_frame = live
                .scene
                .frame_session(&live.session, 1, live.root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
                .unwrap();
            let fresh_frame = fresh
                .scene
                .frame_session(&fresh.session, 1, fresh.root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
                .unwrap();
            assert_eq!(live_names.len(), items.len() + 4, "step {step}");
            assert_eq!(fresh_names.len(), items.len() + 4, "step {step}");
            let bits = |m: Matrix| m.map(|c| c.map(f32::to_bits));
            let mut live_meshes: HashMap<[[u32; 4]; 4], &Mesh> = HashMap::new();
            for inst in &live_frame.picture.instances {
                live_meshes.insert(bits(inst.transform), &inst.mesh);
            }
            let mut fresh_meshes: HashMap<[[u32; 4]; 4], &Mesh> = HashMap::new();
            for inst in &fresh_frame.picture.instances {
                fresh_meshes.insert(bits(inst.transform), &inst.mesh);
            }
            assert_eq!(
                live_frame.picture.instances.len(),
                fresh_frame.picture.instances.len(),
                "step {step}"
            );
            for item in &items {
                let name = format!("n{}", item.id);
                let gname = format!("g{}", item.parent);
                let node = live_frame
                    .snapshot
                    .get(live_frame.snapshot.authored(live_names[&name]).unwrap())
                    .unwrap();
                let other = fresh_frame
                    .snapshot
                    .get(fresh_frame.snapshot.authored(fresh_names[&name]).unwrap())
                    .unwrap();
                let group = live_frame
                    .snapshot
                    .get(live_frame.snapshot.authored(live_names[&gname]).unwrap())
                    .unwrap();
                let shown = item.visible && (item.parent != 3 || lift < 4);
                let about = format!("step {step}, node {}", item.id);
                let half = |numbers: [i32; 3]| numbers.map(|n| n as f32 / 2.);
                let pose = Pose {
                    position: half(item.place),
                    rotation: half(item.turn),
                    scale: [item.scale as f32 / 2.; 3],
                };
                let world = pose.matrix().map(|column| mul_vec(group.world, column));
                assert_eq!(node.shown, shown, "{about}");
                assert_eq!(node.bounds.is_some(), shown, "{about}");
                assert_eq!(node.world, other.world, "{about}");
                assert_eq!(node.world, world, "{about}");
                if !shown {
                    continue;
                }
                let live_mesh = live_meshes.get(&bits(node.instance)).unwrap();
                let fresh_mesh = fresh_meshes.get(&bits(other.instance)).unwrap();
                let (tris, shape_bounds) = shapes[item.shape];
                assert_eq!(live_mesh.indices().len() / 3, tris, "{about}");
                assert_eq!(fresh_mesh.indices().len() / 3, tris, "{about}");
                assert_eq!(mesh_bounds(live_mesh), shape_bounds, "{about}");
                assert_eq!(mesh_bounds(fresh_mesh), shape_bounds, "{about}");
                let node_bounds = node.bounds.unwrap();
                let other_bounds = other.bounds.unwrap();
                assert_eq!(node_bounds.lo, other_bounds.lo, "{about}");
                assert_eq!(node_bounds.hi, other_bounds.hi, "{about}");
                let item_size = half(item.size);
                for corner in 0..8 {
                    let point: V = [
                        if corner & 1 == 0 { shape_bounds.lo[0] } else { shape_bounds.hi[0] },
                        if corner & 2 == 0 { shape_bounds.lo[1] } else { shape_bounds.hi[1] },
                        if corner & 4 == 0 { shape_bounds.lo[2] } else { shape_bounds.hi[2] },
                    ];
                    let at = mul_vec(
                        world,
                        [
                            point[0] * item_size[0],
                            point[1] * item_size[1],
                            point[2] * item_size[2],
                            1.,
                        ],
                    );
                    for axis in 0..3 {
                        assert!(at[axis] >= node_bounds.lo[axis] - 1e-3, "{about}");
                        assert!(at[axis] <= node_bounds.hi[axis] + 1e-3, "{about}");
                    }
                }
            }
            for g in 0..4 {
                let gname = format!("g{g}");
                let group = live_frame
                    .snapshot
                    .get(live_frame.snapshot.authored(live_names[&gname]).unwrap())
                    .unwrap();
                let other = fresh_frame
                    .snapshot
                    .get(fresh_frame.snapshot.authored(fresh_names[&gname]).unwrap())
                    .unwrap();
                let about = format!("step {step}, group {g}");
                assert_eq!(group.world, other.world, "{about}");
                assert_eq!(group.bounds, other.bounds, "{about}");
            }
        }
    }
}

#[test]
fn an_updated_mesh_takes_the_new_bounds() {
    let mut scene = Scene::new(Trust::App);
    let initial = Bounds {
        lo: [-1., -2., -3.],
        hi: [4., 5., 6.],
    };
    let frame = scene.frame(
        0.,
        0.,
        &[Command::Add(
            None,
            Node {
                shape: Some(initial),
                ..Node::default()
            },
        )],
        &mut NoPhysics,
    );
    let id = frame.added[0];
    assert_eq!(frame.get(id).unwrap().bounds, Some(initial));

    let updated = Bounds {
        lo: [-7., -8., -9.],
        hi: [10., 11., 12.],
    };
    let frame = scene.frame(
        0.,
        0.,
        &[Command::Set(
            id,
            Node {
                shape: Some(updated),
                ..Node::default()
            },
        )],
        &mut NoPhysics,
    );
    assert_eq!(frame.get(id).unwrap().bounds, Some(updated));

    let bytes = compile(
        r#"
state wide = false
Scene3D(shadows: false) {
    Mesh(geometry: [
        "positions": wide ? [-7, -8, -9, 10, -8, -9, 10, 11, 12, -7, 11, 12] : [-1, -2, -3, 4, -2, -3, 4, 5, 6],
        "indices": wide ? [0, 1, 2, 0, 2, 3] : [0, 1, 2]
    ]).id("m")
}.frame(width: 64, height: 64)
"#,
    );
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let key = session.instances()[root + 1].identity.0;
    let mut doc_scene = DocumentScene::new(Trust::App);
    let frame = doc_scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let nid = frame.snapshot.authored(key).unwrap();
    assert_eq!(frame.snapshot.get(nid).unwrap().bounds, Some(initial));
    assert_eq!(frame.picture.instances[0].mesh.indices().len() / 3, 1);

    session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
    let frame = doc_scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(frame.snapshot.get(nid).unwrap().bounds, Some(updated));
    assert_eq!(frame.picture.instances[0].mesh.indices().len() / 3, 2);
}
