#![forbid(unsafe_code)]

use crate::desktop::{glass, media::tests::exclusive, window};
use gpui::{EffectBinding, EffectStep};
use loom_compiler::{Options, Trust, libraries::Libraries};
#[cfg(feature = "capture")]
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::CString,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
};

const APP: u32 = 2;
const DAY_BG: u32 = 0xffff_ffff;
const HELD: i64 = 4096 | 16 | 262144;
const UNIFORM_ELEMENT_STRIDE: usize = 12;
const UNIFORM_DEVICE_SCALE: usize = 129;
const UNIFORM_ELEMENT_COUNT: usize = 130;
const UNIFORM_ELEMENTS: usize = 136;

#[cfg(feature = "capture")]
static CAPTURE_SEQ: AtomicU32 = AtomicU32::new(1);

fn int(n: i64) -> Vec<u8> {
    [&[3][..], &n.to_le_bytes()].concat()
}

fn num(n: f64) -> Vec<u8> {
    [&[4][..], &n.to_le_bytes()].concat()
}

fn flag(on: bool) -> Vec<u8> {
    vec![1 + u8::from(on)]
}

fn text(s: &str) -> Vec<u8> {
    [&[5][..], &(s.len() as u32).to_le_bytes(), s.as_bytes()].concat()
}

fn list(items: &[Vec<u8>]) -> Vec<u8> {
    [&[6][..], &(items.len() as u32).to_le_bytes(), &items.concat()].concat()
}

fn read_answer(answer: loom_bridge::LoomBridgeAnswer) -> Vec<u8> {
    assert_eq!((answer.state, answer.reason), (0, 0));
    let bytes = loom_bridge::find::<Vec<u8>>(answer.id).unwrap().to_vec();
    loom_bridge::loom_bridge_free(answer.id);
    bytes
}

extern "C" fn measure_callback(_: u64, kind: u32, request: u64, length: usize) {
    if kind == 0 || kind == 22 {
        let mut question = vec![0; length];
        if length > 0 {
            assert!(loom_bridge::loom_bridge_read(
                request,
                question.as_mut_ptr(),
                length
            ));
        }
        let width = if question.len() > 28 && question[23] == 5 {
            let len = u32::from_le_bytes(question[24..28].try_into().unwrap()) as usize;
            (len.max(1) as f64) * 10.
        } else {
            48.
        };
        let size = [b"LPI1".to_vec(), list(&[num(width), num(24.)])].concat();
        assert!(loom_bridge::loom_page_answer(
            request,
            size.as_ptr(),
            size.len()
        ));
    } else if kind == 1 || kind == 13 {
        let size = [b"LPI1".to_vec(), list(&[num(20.), num(20.)])].concat();
        assert!(loom_bridge::loom_page_answer(
            request,
            size.as_ptr(),
            size.len()
        ));
    }
}

fn compile_bytes(source: &str) -> (Vec<u8>, loom_compiler::Document) {
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let document = loom_compiler::compile(source, &options).unwrap().document;
    let bytes = document.encoded().unwrap();
    (bytes, document)
}

fn stretch_pose(w: f64, h: f64, dx: f64, dy: f64) -> [f64; 4] {
    let w = w.max(1.);
    let h = h.max(1.);
    let aspect = w / h;
    let base = 1. + 4. / w.max(h);
    let x = dx / aspect;
    let y = dy;
    let length = (x * x + y * y).sqrt();
    if length == 0. {
        return [base, base, 0., 0.];
    }
    let nx = x / length;
    let ny = y / length;
    let k = -1. / ((length / h) / (5. * aspect) + 1.) + 1.;
    let extra = (h + 16. / aspect) / h - 1.;
    let t = extra * k * aspect;
    let a = 1. + t * (nx.abs() - ny.abs()).abs();
    let (sx, sy) = if nx.abs() > ny.abs() {
        (base * a, base / a)
    } else {
        (base / a, base * a)
    };
    [sx, sy, nx * 24. * k, ny * 24. * k]
}

struct HostPage {
    id: u64,
    size: [f64; 2],
    scale: f64,
    reduces_transparency: bool,
    now: f64,
    #[cfg(feature = "capture")]
    slots: Vec<String>,
}

impl HostPage {
    fn open(source: &str, size: [f64; 2], scale: f64, reduces_transparency: bool) -> Self {
        let (bytes, document) = compile_bytes(source);
        let flags = HELD | if reduces_transparency { 32 } else { 0 };
        let surface = list(&[
            num(size[0]),
            num(size[1]),
            num(0.),
            num(scale),
            num(scale),
            int(flags),
            vec![0],
            int(1),
        ]);
        let sources = document
            .functions
            .iter()
            .map(|name| list(&[text(name), int(2), int(0), int(0), int(4)]));
        let bindings = list(&sources.collect::<Vec<_>>());
        let state = list(
            &document
                .sources
                .iter()
                .map(|source| list(&[int(source.slot.into()), int(0)]))
                .collect::<Vec<_>>(),
        );
        let record = vec![7, 0, 0, 0, 0];
        let config = [
            b"LPI1".to_vec(),
            list(&[
                surface,
                bindings,
                state,
                record,
                vec![0],
                flag(true),
                text("drawsPins"),
            ]),
        ]
        .concat();
        let opened = loom_bridge::loom_page_open_hosted(
            bytes.as_ptr(),
            bytes.len(),
            APP,
            config.as_ptr(),
            config.len(),
            1,
            Some(measure_callback),
        );
        assert_eq!((opened.state, opened.reason), (0, 0));
        #[cfg(feature = "capture")]
        let slots = document
            .state
            .iter()
            .map(|slot| slot.name.to_string())
            .collect();
        let mut page = Self {
            id: opened.id,
            size,
            scale,
            reduces_transparency,
            now: 0.,
            #[cfg(feature = "capture")]
            slots,
        };
        page.send(&[int(2), int(0)]);
        page.request(&[text("projectChanges"), list(&[])]);
        page.request(&[text("resume")]);
        page
    }

    fn surface(&self) -> Vec<u8> {
        let flags = HELD | if self.reduces_transparency { 32 } else { 0 };
        let field = list(&[num(8.), flag(false), flag(true)]);
        list(&[
            num(self.size[0]),
            num(self.size[1]),
            num(self.now),
            num(self.scale),
            num(self.scale),
            int(flags),
            vec![0],
            int(1),
            vec![0],
            vec![0],
            list(&[]),
            field,
            vec![0],
        ])
    }

    fn request(&mut self, command: &[Vec<u8>]) -> Vec<u8> {
        let packet = [b"LPS1LPI1".to_vec(), list(command)].concat();
        read_answer(loom_bridge::loom_page_advance(
            self.id,
            packet.as_ptr(),
            packet.len(),
        ))
    }

    #[cfg(feature = "capture")]
    fn observe(&self, command: &[Vec<u8>]) -> Vec<u8> {
        let packet = [b"LPI1".to_vec(), list(command)].concat();
        read_answer(loom_bridge::loom_page_observe(
            self.id,
            packet.as_ptr(),
            packet.len(),
        ))
    }

    #[cfg(feature = "capture")]
    fn tick(&self) {
        let clock = [&b"LPI0"[..], &self.now.to_le_bytes()].concat();
        assert_eq!(
            loom_bridge::loom_page_advance(self.id, clock.as_ptr(), clock.len()).state,
            0
        );
    }

    fn send(&mut self, event: &[Vec<u8>]) {
        let _ = self.request(&[text("send"), num(self.now), list(event), flag(false)]);
    }

    #[cfg(feature = "capture")]
    fn set(&mut self, name: &str, value: Vec<u8>) {
        let slot = self.slots.iter().position(|slot| slot == name).unwrap();
        self.send(&[int(0), int(slot as i64), value]);
    }

    fn frame(&mut self, now: f64) {
        self.now = now;
        let _ = self.request(&[text("render"), self.surface(), list(&[])]);
    }

    #[cfg(feature = "capture")]
    fn ways_for_id(&self, target_id: &str) -> Vec<Vec<u8>> {
        loom_bridge::with_page_snapshot(self.id, |s| {
            let items = s.session.instances();
            let props = s.session.properties();
            let values = s.session.values();
            let mut ways = Vec::new();
            for (at, item) in items.iter().enumerate() {
                let Some(slice) = item.properties.slice(props) else {
                    continue;
                };
                let matches_id = slice.iter().rev().any(|p| {
                    p.key == 48
                        && p.action.is_none()
                        && values.text(p.value).ok().as_deref() == Some(target_id)
                });
                if !matches_id {
                    continue;
                }
                let opacity = slice
                    .iter()
                    .rev()
                    .find(|p| p.key == 22 && p.action.is_none())
                    .and_then(|p| {
                        values
                            .double(p.value)
                            .or_else(|| values.integer(p.value).map(|n| n as f64))
                    })
                    .unwrap_or(1.);
                if opacity <= 0. {
                    continue;
                }
                let mut steps = Vec::new();
                let mut next = Some(at as u32);
                while let Some(cur) = next {
                    let node_item = &items[cur as usize];
                    let (nth, key) = if let Some(rk) = node_item.row_key {
                        if let Some(k) = values.integer(rk) {
                            (-1, int(k))
                        } else if let Some(k) = values.double(rk) {
                            (-1, num(k))
                        } else if let Ok(k) = values.text(rk) {
                            (-1, text(&k))
                        } else {
                            (0, vec![0])
                        }
                    } else {
                        let twins = items[..cur as usize]
                            .iter()
                            .filter(|other| (other.parent, other.node) == (node_item.parent, node_item.node))
                            .count();
                        (twins as i64, vec![0])
                    };
                    steps.push([int(node_item.node.0.into()), int(nth), key]);
                    next = node_item.parent;
                }
                let flat: Vec<Vec<u8>> = steps.into_iter().rev().flatten().collect();
                ways.push(list(&flat));
            }
            ways
        })
        .unwrap()
    }

    #[cfg(feature = "capture")]
    fn forward_glass_presses(&self, presses: &[(&str, [f64; 4])]) {
        let mut encoded = Vec::new();
        for &(id, pose) in presses {
            if let Some(way) = self.ways_for_id(id).into_iter().next() {
                encoded.push(list(&[
                    way,
                    num(pose[0]),
                    num(pose[1]),
                    num(pose[2]),
                    num(pose[3]),
                ]));
            }
        }
        assert_eq!(self.observe(&[text("glassPresses"), list(&encoded)]), [1]);
        self.tick();
    }

    #[cfg(feature = "capture")]
    fn pointer_down_glass(&mut self, x: f64, y: f64) -> (u8, [f64; 4], bool) {
        let event = list(&[int(0), num(x), num(y), int(1)]);
        let reply = self.request(&[
            text("pointerDown"),
            event,
            num(x),
            num(y),
            int(0),
            num(self.now),
            flag(true),
            num(4.),
            num(0.),
            flag(true),
        ]);
        let mut at = 0usize;
        let hit_len = u32::from_le_bytes(reply[at..at + 4].try_into().unwrap()) as usize;
        at += 4 + hit_len;
        at += 4 + 8;
        let changed_slots = u32::from_le_bytes(reply[at..at + 4].try_into().unwrap()) as usize;
        at += 4 + changed_slots * 4;
        let effects = u32::from_le_bytes(reply[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(effects, 0);
        at += 4;
        let _changed = reply[at];
        let flags = reply[at + 1];
        at += 2;
        let cursor_len = u32::from_le_bytes(reply[at..at + 4].try_into().unwrap()) as usize;
        at += 4 + cursor_len;
        at += 8;
        if flags & (1 << 6) != 0 {
            at += 8 + 4;
        }
        let tag = reply[at];
        at += 1;
        let mut frame = [0.; 4];
        let mut has_attach = false;
        if tag == 1 || tag == 2 {
            at += 8;
            for slot in &mut frame {
                *slot = f64::from_le_bytes(reply[at..at + 8].try_into().unwrap());
                at += 8;
            }
            has_attach = reply[at..].windows(6).any(|w| w == b"attach");
        }
        (tag, frame, has_attach)
    }

    fn pointer_down(&mut self, x: f64, y: f64) {
        let place = list(&[num(x), num(y), int(0), flag(true)]);
        let event = list(&[int(0), num(x), num(y), int(1)]);
        let packet = [
            b"LPI1".to_vec(),
            list(&[self.surface(), list(&[]), place, list(&[event])]),
        ]
        .concat();
        let reply = read_answer(loom_bridge::loom_page_input(
            self.id,
            packet.as_ptr(),
            packet.len(),
        ));
        assert!(reply.starts_with(b"LPU1"));
    }

    fn pointer_drag(&mut self, x: f64, y: f64) {
        let place = list(&[num(x), num(y), int(0), flag(true)]);
        let event = list(&[int(6), num(x), num(y), num(4.)]);
        let packet = [
            b"LPI1".to_vec(),
            list(&[self.surface(), list(&[]), place, list(&[event])]),
        ]
        .concat();
        let reply = read_answer(loom_bridge::loom_page_input(
            self.id,
            packet.as_ptr(),
            packet.len(),
        ));
        assert!(reply.starts_with(b"LPU1"));
    }

    fn draw_scene(&mut self, now: f64) -> super::Scene {
        let mut local = super::Stage::default();
        super::swap(&mut local);
        super::begin(
            super::rect(0., 0., self.size[0] as f32, self.size[1] as f32),
            self.scale as f32,
        );
        self.show(now);
        let built = super::end();
        super::swap(&mut local);
        built
    }

    fn show(&mut self, now: f64) {
        self.frame(now);
        window::loom_host_page_begin_at(now);
        window::loom_host_scene_parts(false);
        window::loom_host_page_part(0, 0);
        let [width, height] = self.size.map(|side| side as f32);
        assert!(window::loom_host_page_place(
            self.id,
            width,
            height,
            self.scale as f32,
            0.,
            0.,
            1.,
            1.,
            false,
            DAY_BG,
        ));
    }
}

impl Drop for HostPage {
    fn drop(&mut self) {
        loom_bridge::loom_bridge_free(self.id);
    }
}

#[cfg(feature = "capture")]
struct CaptureRun {
    page: HostPage,
    steps: usize,
    time: f64,
    on_step: Box<dyn FnMut(&mut HostPage, usize)>,
}

#[cfg(feature = "capture")]
thread_local! {
    static ACTIVE: RefCell<Option<CaptureRun>> = const { RefCell::new(None) };
}

#[cfg(feature = "capture")]
fn capture_page(
    page: HostPage,
    steps: usize,
    on_step: impl FnMut(&mut HostPage, usize) + 'static,
) -> image::RgbaImage {
    extern "C" fn frame(_: f32, _: f32, _: f32, _: f64) {
        ACTIVE.with_borrow_mut(|slot| {
            let run = slot.as_mut().unwrap();
            let now = run.time;
            run.page.show(now);
        });
    }
    extern "C" fn step(index: u32) -> bool {
        ACTIVE.with_borrow_mut(|slot| {
            let run = slot.as_mut().unwrap();
            let idx = index as usize;
            if idx >= run.steps {
                return false;
            }
            run.time += 0.05;
            (run.on_step)(&mut run.page, idx);
            true
        })
    }
    extern "C" fn mouse(_: u32, _: f32, _: f32, _: u32, _: u32, _: u32) {}
    extern "C" fn scroll(_: f32, _: f32, _: f32, _: f32, _: bool) {}
    extern "C" fn key(_: u32, _: u32, _: u32) {}

    let [w, h] = page.size.map(|s| s as f32);
    let scale = page.scale as f32;
    ACTIVE.set(Some(CaptureRun {
        page,
        steps,
        time: 1.,
        on_step: Box::new(on_step),
    }));
    let seq = CAPTURE_SEQ.fetch_add(1, Ordering::Relaxed);
    let file = std::env::temp_dir().join(format!("loom-gpw-{}-{seq}.png", std::process::id()));
    let path = CString::new(file.to_str().unwrap()).unwrap();
    let ok = window::loom_host_capture(
        path.as_c_str().into(),
        w,
        h,
        scale,
        frame,
        mouse,
        scroll,
        key,
        step,
    );
    ACTIVE.take();
    assert!(ok, "loom_host_capture failed");
    let bytes = std::fs::read(&file).unwrap();
    let _ = std::fs::remove_file(&file);
    image::load_from_memory(&bytes).unwrap().to_rgba8()
}

fn glass_uniforms_from_scene(scene: &super::Scene) -> Vec<Vec<f32>> {
    scene
        .items()
        .iter()
        .filter_map(|item| {
            let super::Shape::Glass(g) = &item.shape else {
                return None;
            };
            g.effect.steps.iter().find_map(|step| match step {
                EffectStep::Draw {
                    fragment: "glass_frag" | "glass_rim_frag" | "glass_tint_rim_frag",
                    bindings,
                    ..
                } => match bindings.get(2) {
                    Some(EffectBinding::Uniform(values)) => Some(values.to_vec()),
                    _ => None,
                },
                _ => None,
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct UniformShape {
    cx: f64,
    cy: f64,
    w: f64,
    h: f64,
    sx: f64,
    sy: f64,
    radius: f64,
}

fn uniform_shapes(u: &[f32], scale: f64) -> Vec<UniformShape> {
    let zoom = f64::from(u[UNIFORM_DEVICE_SCALE]) / scale;
    let count = u[UNIFORM_ELEMENT_COUNT] as usize;
    (0..count)
        .map(|index| {
            let base = UNIFORM_ELEMENTS + index * UNIFORM_ELEMENT_STRIDE;
            let e = &u[base..base + 12];
            let sx = (if e[2] > 0. { f64::from(e[2]) } else { 1. }) * zoom;
            let sy = (if e[3] > 0. { f64::from(e[3]) } else { 1. }) * zoom;
            UniformShape {
                cx: f64::from(e[0]) * zoom,
                cy: f64::from(e[1]) * zoom,
                w: f64::from(e[4]) * 2. * sx,
                h: f64::from(e[5]) * 2. * sy,
                sx,
                sy,
                radius: f64::from(e[10]),
            }
        })
        .collect()
}

fn near(a: f64, b: f64, eps: f64, label: &str) {
    assert!((a - b).abs() <= eps, "{label}: {a} != {b} (eps {eps})");
}

#[cfg(feature = "capture")]
#[test]
fn gpui_glass_wave_draws_distinct_bar_flat_bar_and_disc() {
    let _guard = exclusive();
    let cases = [
        "Spacer()",
        "GlassWave(seed: 7).frame(width: 100, height: 100)",
        "GlassWave(flat: true, seed: 7).frame(width: 100, height: 100)",
        "GlassWave(seed: 7, disc: 40).frame(width: 100, height: 100)",
    ];
    let shots: Vec<Vec<u8>> = cases
        .iter()
        .map(|body| {
            let source = format!("ZStack {{ {body} }}.frame(width: 120, height: 120)");
            capture_page(HostPage::open(&source, [120., 120.], 1., false), 0, |_, _| {}).into_raw()
        })
        .collect();
    let unique: HashSet<&Vec<u8>> = shots.iter().collect();
    assert_eq!(unique.len(), shots.len());
}

#[cfg(feature = "capture")]
#[test]
fn gpui_glass_wave_disc_respects_crests() {
    let _guard = exclusive();
    let one = capture_page(
        HostPage::open(
            r##"ZStack { GlassWave(level: 1.5, animated: false, disc: 40, crests: 1, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 40, height: 40) }.frame(width: 100, height: 100).background("#FFFFFF")"##,
            [100., 100.],
            1.,
            false,
        ),
        0,
        |_, _| {},
    );
    let three = capture_page(
        HostPage::open(
            r##"ZStack { GlassWave(level: 1.5, animated: false, disc: 40, crests: 3, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 40, height: 40) }.frame(width: 100, height: 100).background("#FFFFFF")"##,
            [100., 100.],
            1.,
            false,
        ),
        0,
        |_, _| {},
    );
    assert_ne!(one.into_raw(), three.into_raw());
}

#[cfg(feature = "capture")]
#[test]
fn gpui_glass_wave_half_opacity_matches_half_of_opaque_wave_and_turns_gradient() {
    let _guard = exclusive();
    let opaque = capture_page(
        HostPage::open(
            r##"GlassWave(level: 1.5, animated: false, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 220, height: 80).background("#FFFFFF")"##,
            [220., 80.],
            1.,
            false,
        ),
        0,
        |_, _| {},
    );
    let half = capture_page(
        HostPage::open(
            r##"ZStack { GlassWave(level: 1.5, animated: false, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 220, height: 80).opacity(0.5) }.frame(width: 220, height: 80).background("#FFFFFF")"##,
            [220., 80.],
            1.,
            false,
        ),
        0,
        |_, _| {},
    );
    for y in 2..78 {
        let a = opaque.get_pixel(110, y).0;
        let b = half.get_pixel(110, y).0;
        for c in 0..3 {
            let expected = (i32::from(a[c]) + 255) / 2;
            assert!(
                (i32::from(b[c]) - expected).abs() <= 2,
                "y={y} c={c}: {} vs {expected}",
                b[c]
            );
        }
    }

    let turned = capture_page(
        HostPage::open(
            r##"ZStack { GlassWave(level: 1.5, animated: false, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 150, height: 70).rotation(90) }.frame(width: 180, height: 180).background("#FFFFFF")"##,
            [180., 180.],
            1.,
            false,
        ),
        0,
        |_, _| {},
    );
    let top = turned.get_pixel(105, 30).0;
    let bottom = turned.get_pixel(105, 150).0;
    assert!(i32::from(top[0]) > i32::from(bottom[0]) + 40);
    assert!(i32::from(bottom[2]) > i32::from(top[2]) + 40);
}

#[test]
fn gpui_pulled_glass_uniforms_match_mac_stretch_across_sizes_and_scales() {
    let _guard = exclusive();
    let was_effects = glass::loom_glass_supported();
    glass::set_window_effects(true);
    glass::reset();

    for (w, h) in [(36., 36.), (40., 40.), (200., 40.)] {
        for scale in [1., 2.] {
            let r = h / 2.;
            let source = format!(
                r#"ZStack(alignment: .topLeading) {{ ZStack {{ Image("icon").frame(width: 20, height: 20) }}.frame(width: {w}, height: {h}).glass(radius: {r}, interactive: true).onTap {{ emit("tap") }}.offset(x: 100, y: 120) }}.frame(width: 400, height: 300)"#
            );
            let mut page = HostPage::open(&source, [400., 300.], scale, false);
            let _ = page.draw_scene(0.);
            let (start_x, start_y) = (106., 140.);
            let (center_x, center_y) = (100. + w / 2., 120. + h / 2.);
            page.pointer_down(start_x, start_y);

            let mut next = 2.0;
            for pull in [0.0, 10., 30., 60., 120.] {
                for (dx, dy) in [(pull, 0.), (0., pull), (pull, pull), (-pull, 0.)] {
                    let note = format!("{w}x{h} @{scale}: {dx},{dy}");
                    page.now = next;
                    if pull > 0. {
                        page.pointer_drag(start_x + dx, start_y + dy);
                    }
                    let scene = page.draw_scene(next);
                    next += 0.1;
                    let uniforms = glass_uniforms_from_scene(&scene);
                    assert!(!uniforms.is_empty(), "{note}");
                    let shapes = uniform_shapes(&uniforms[0], scale);
                    let s = shapes[0];
                    let mac = stretch_pose(w, h, dx, dy);
                    near(s.cx, center_x + mac[2], 0.02, &note);
                    near(s.cy, center_y + mac[3], 0.02, &note);
                    near(s.w, w * mac[0], 0.02, &note);
                    near(s.h, h * mac[1], 0.02, &note);
                    near(s.sx / s.sy, mac[0] / mac[1], 0.002, &note);
                    near(s.radius * s.sy, (h / 2.) * mac[1], 0.02, &note);
                }
            }
        }
    }
    glass::reset();
    glass::set_window_effects(was_effects);
}

#[test]
fn gpui_glass_group_press_stretches_only_the_pressed_block() {
    let _guard = exclusive();
    let was_effects = glass::loom_glass_supported();
    glass::set_window_effects(true);
    glass::reset();

    let blocks = [(20., 20.), (100., 20.), (180., 20.)];
    let body: String = blocks
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            format!(
                r#"ZStack {{ Image("icon{i}").frame(width: 20, height: 20) }}.frame(width: 60, height: 40).glass(radius: 20, interactive: true).onTap {{ emit("tap") }}.offset(x: {x}, y: {y})"#
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!(
        "ZStack(alignment: .topLeading) {{\nZStack(alignment: .topLeading) {{\n{body}\n}}.frame(width: 400, height: 300).glassGroup(spacing: 5)\n}}.frame(width: 400, height: 300)"
    );

    for pressed in 0..blocks.len() {
        let mut page = HostPage::open(&source, [400., 300.], 1., false);
        let resting_scene = page.draw_scene(0.);
        let resting_u = glass_uniforms_from_scene(&resting_scene);
        assert_eq!(resting_u.len(), 1);
        let resting_shapes = uniform_shapes(&resting_u[0], 1.);
        assert_eq!(resting_shapes.len(), 3);

        let bx = blocks[pressed].0;
        page.pointer_down(bx + 30., 40.);
        page.pointer_drag(bx + 50., 40.);
        let moved_scene = page.draw_scene(2.);
        let moved_u = glass_uniforms_from_scene(&moved_scene);
        assert_eq!(moved_u.len(), 1);
        let moved_shapes = uniform_shapes(&moved_u[0], 1.);
        assert_eq!(moved_shapes.len(), 3);
        let mac = stretch_pose(60., 40., 20., 0.);
        let expected_x = bx + 30. + mac[2];
        let label = format!("block {pressed}");
        near(moved_shapes[pressed].cx, expected_x, 0.02, &label);
        near(moved_shapes[pressed].w, 60. * mac[0], 0.02, &label);
        near(moved_shapes[pressed].h, 40. * mac[1], 0.02, &label);
        for (i, rest) in resting_shapes.iter().enumerate() {
            if i != pressed {
                near(moved_shapes[i].cx, rest.cx, 0.01, &label);
                near(moved_shapes[i].cy, rest.cy, 0.01, &label);
                near(moved_shapes[i].w, rest.w, 0.01, &label);
                near(moved_shapes[i].h, rest.h, 0.01, &label);
            }
        }
    }
    glass::reset();
    glass::set_window_effects(was_effects);
}

#[cfg(feature = "capture")]
#[test]
fn gpui_hosted_lifts_and_drags_pane_and_separate_icon_then_lets_go() {
    let _guard = exclusive();
    let source = r##"
    ZStack(alignment: .topLeading) {
        ZStack { Rect().fill("#c02020").frame(width: 16, height: 16) }
            .frame(width: 64, height: 40).glass(radius: 0, interactive: true, tint: "#2060c0", customTint: true, shadow: false, border: false)
            .anchor(x: 0.25, y: 1).offset(x: 24, y: 36).id("pane")
        Rect().fill("#208040").frame(width: 24, height: 20).offset(x: 112, y: 46).id("icon")
        Rect().fill("#404040").frame(width: 24, height: 20).offset(x: 170, y: 46)
    }.fillWidth().fillHeight().background("#ffffff")
    "##;
    let rest = capture_page(HostPage::open(source, [240., 120.], 1., true), 0, |_, _| {});
    let lift = stretch_pose(40., 40., 0., 0.);
    let drag = stretch_pose(40., 40., 60., -20.);
    let lifted = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        1,
        move |page, _| page.forward_glass_presses(&[("pane", lift), ("icon", lift)]),
    );
    let dragged = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        2,
        move |page, i| match i {
            0 => page.forward_glass_presses(&[("pane", lift), ("icon", lift)]),
            _ => page.forward_glass_presses(&[("pane", drag), ("icon", drag)]),
        },
    );
    let released = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        3,
        move |page, i| match i {
            0 => page.forward_glass_presses(&[("pane", lift), ("icon", lift)]),
            1 => page.forward_glass_presses(&[("pane", drag), ("icon", drag)]),
            _ => page.forward_glass_presses(&[]),
        },
    );
    assert_ne!(rest.as_raw(), lifted.as_raw());
    assert_ne!(lifted.as_raw(), dragged.as_raw());
    assert_eq!(rest.as_raw(), released.as_raw());
}

#[cfg(feature = "capture")]
#[test]
fn gpui_hosted_outside_press_forwarding_and_release_restores_pixels() {
    let _guard = exclusive();
    let source = r##"
    ZStack(alignment: .topLeading) {
        Rect().fill("#ffffff").frame(width: 40, height: 40).id("attach").onTap { }
        Rect().fill("#208040").frame(width: 24, height: 20).offset(x: 112, y: 46).id("icon")
    }.fillWidth().fillHeight().background("#ffffff")
    "##;
    let rest = capture_page(HostPage::open(source, [240., 120.], 1., true), 0, |_, _| {});
    let lift = stretch_pose(40., 40., 0., 0.);
    let down_hit = Rc::new(Cell::new(None));
    let hit_pressed = down_hit.clone();
    let pressed = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        1,
        move |page, _| {
            hit_pressed.set(Some(page.pointer_down_glass(20., 20.)));
            page.forward_glass_presses(&[("icon", lift)]);
        },
    );
    let (tag, frame, has_attach) = down_hit.get().unwrap();
    assert_eq!(tag, 2);
    assert_eq!(frame, [0., 0., 40., 40.]);
    assert!(has_attach);
    let released = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        2,
        move |page, i| match i {
            0 => {
                let _ = page.pointer_down_glass(20., 20.);
                page.forward_glass_presses(&[("icon", lift)]);
            }
            _ => page.forward_glass_presses(&[]),
        },
    );
    assert_ne!(rest.as_raw(), pressed.as_raw());
    assert_eq!(rest.as_raw(), released.as_raw());
}

#[cfg(feature = "capture")]
#[test]
fn gpui_hosted_replacing_view_and_cancelling_clears_only_its_press() {
    let _guard = exclusive();
    let source = r##"
    state replaced = false
    ZStack(alignment: .topLeading) {
        if replaced {
            Rect().fill("#c02020").frame(width: 40, height: 40).id("button")
        } else {
            Rect().fill("#c02020").frame(width: 40, height: 40).id("button")
        }
        for i in [7, 42] key i {
            Rect().fill("#208040").frame(width: 24, height: 20).offset(x: 112, y: 46).opacity(i == 7 ? 0 : 1).id("icon")
        }
    }.fillWidth().fillHeight().background("#ffffff")
    "##;
    let drag = stretch_pose(40., 40., 60., -20.);
    let p0 = capture_page(HostPage::open(source, [240., 120.], 1., true), 0, |_, _| {});
    let p1 = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        1,
        move |page, _| page.forward_glass_presses(&[("icon", drag)]),
    );
    let p2 = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        2,
        move |page, i| match i {
            0 => page.forward_glass_presses(&[("icon", drag)]),
            _ => page.forward_glass_presses(&[("icon", drag), ("button", drag)]),
        },
    );
    let p3 = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        3,
        move |page, i| match i {
            0 => page.forward_glass_presses(&[("icon", drag)]),
            1 => page.forward_glass_presses(&[("icon", drag), ("button", drag)]),
            _ => page.set("replaced", flag(true)),
        },
    );
    let p4 = capture_page(
        HostPage::open(source, [240., 120.], 1., true),
        4,
        move |page, i| match i {
            0 => page.forward_glass_presses(&[("icon", drag)]),
            1 => page.forward_glass_presses(&[("icon", drag), ("button", drag)]),
            2 => page.set("replaced", flag(true)),
            _ => page.forward_glass_presses(&[]),
        },
    );
    assert_ne!(p0.as_raw(), p1.as_raw());
    assert_ne!(p1.as_raw(), p2.as_raw());
    assert_eq!(p1.as_raw(), p3.as_raw());
    assert_eq!(p0.as_raw(), p4.as_raw());
}

#[cfg(feature = "capture")]
#[test]
fn gpui_hosted_forwarded_press_grouped_standalone_and_transformed() {
    let _guard = exclusive();
    for (grouped, transformed) in [(true, false), (false, false), (true, true)] {
        let anchor = if transformed { ".anchor(x: 0.25, y: 1)" } else { "" };
        let parent = if transformed { ".scale(1.25).offset(x: 7, y: -4)" } else { "" };
        let group = if grouped { ".glassGroup(spacing: 4)" } else { "" };
        let source = format!(
            r##"
            state generation = 0
            ZStack {{
                HStack(spacing: 48) {{
                    if generation == 0 {{
                        ZStack {{ Rect().fill("#c02020").frame(width: 32, height: 20) }}
                            .frame(width: 64, height: 44).glass(interactive: true){anchor}.id("target")
                    }} else if generation == 2 {{
                        ZStack {{ Rect().fill("#c02020").frame(width: 32, height: 20).id("newFace") }}
                            .frame(width: 64, height: 44).glass(interactive: true){anchor}.id("target")
                    }} else {{
                        Spacer().frame(width: 64, height: 44)
                    }}
                    ZStack {{ Rect().fill("#2060c0").frame(width: 32, height: 20) }}
                        .frame(width: 64, height: 44).glass(interactive: true).id("other")
                }}{group}{parent}
            }}.fillWidth().fillHeight().background("#ffffff")
            "##
        );
        let drag = stretch_pose(64., 44., 72., 0.);
        let rest = capture_page(HostPage::open(&source, [240., 120.], 1., true), 0, |_, _| {});
        let dragged = capture_page(
            HostPage::open(&source, [240., 120.], 1., true),
            1,
            move |page, _| page.forward_glass_presses(&[("target", drag)]),
        );
        let replaced = capture_page(
            HostPage::open(&source, [240., 120.], 1., true),
            3,
            move |page, i| match i {
                0 => page.forward_glass_presses(&[("target", drag)]),
                1 => page.set("generation", int(1)),
                _ => page.set("generation", int(2)),
            },
        );
        assert_ne!(rest.as_raw(), dragged.as_raw());
        assert_eq!(rest.as_raw(), replaced.as_raw());
    }
}
