use crate::{
    desktop_input::{Screen, at},
    pointer::surface,
};
use loom_runtime::{
    controls::{Point, batch::Input as Touch},
    display::{Effect, Step},
    page::{PointerTransform, Surface},
    session::Input,
};

const CENTER: Point = Point { x: 60., y: 42. };
const CORNER: Point = Point { x: 85., y: 58. };
const LEANING: [f64; 3] = [0.5, 0.5, 1.];
const FRAME: f64 = 1. / 60.;

struct Card {
    view: Screen,
}

impl Card {
    fn open(face: &str, title: &str) -> Self {
        Self::page(&format!(r#"
            ZStack(alignment: .topLeading) {{
                ZStack(alignment: .topLeading) {{
                    Rect().frame(width: wide ? 200 : 100, height: 64).background(.accent){face}.id("face")
                    Rect().frame(width: 20, height: 20).background(.accent){title}.id("title")
                }}.frame(width: 100, height: 64).disabled(off).id("tile")
            }}.padding(10)
        "#), 120., 84.)
    }

    fn page(views: &str, width: f64, height: f64) -> Self {
        let source = format!("state off = false\nstate wide = false\nstate shown = true\nstate rests = false\nstate frozen = false\nstate far = false\nstate roll = 0.0\nstate colors = [\"#000000\", \"#808080\", \"#ffffff\"]\n{views}");
        Self { view: Screen::open(&source, surface(width, height)) }
    }

    fn point(&mut self, point: Point) {
        self.view.changes_after(Touch::Hover { point, leave_local: None, content_changed: false });
    }

    fn step(&mut self, seconds: f64) -> bool {
        self.view.frame_at(self.view.now + seconds);
        self.runs()
    }

    fn runs(&self) -> bool {
        self.view.page.snapshot().unwrap().moves_on
    }

    fn run(&mut self) -> usize {
        (1..=200).find(|_| !self.step(FRAME)).expect("the frames end")
    }

    fn settle(&mut self) {
        if self.runs() {
            self.run();
        }
    }

    fn lean(&mut self, point: Point) {
        self.point(point);
        self.run();
    }

    fn control(&mut self, action: PointerTransform<'_>) -> (bool, bool) {
        let told = self.view.page.pointer_transform(action);
        self.view.frame();
        told
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        self.view.set(name, value);
    }

    fn seen(&self, name: &str) -> Option<[f64; 6]> {
        let instance = self.view.page.named_instance(name).unwrap();
        self.view.page.pointer_pose(self.view.page.session().instances()[instance as usize].identity)
    }

    fn pose(&self, name: &str) -> [f64; 3] {
        let [x, y, hover, ..] = self.seen(name).unwrap();
        if hover == 0. { [x, y, hover] } else { [x / hover, y / hover, hover] }
    }

    fn roll(&self, name: &str) -> f64 {
        self.seen(name).unwrap()[3]
    }

    fn target(&self, name: &str) -> [f64; 3] {
        self.view.page.snapshot().unwrap().layout.pointer_target(self.view.element(name)).unwrap()
    }

    fn matrix(&self, name: &str) -> Option<[f64; 16]> {
        let (element, shown) = (self.view.element(name), self.view.page.snapshot().unwrap());
        let scene = shown.display.drawing()?;
        scene.commands.iter().filter(|command| command.element == element).find_map(|command| match command.step {
            Step::Group { effect: Effect::Project { matrix, .. }, .. } => Some(scene.matrices[matrix as usize].0),
            Step::Group { effect: Effect::Transform(t), .. } => Some([t.a, t.b, 0., 0., t.c, t.d, 0., 0., 0., 0., 1., 0., t.tx, t.ty, 0., 1.]),
            _ => None,
        })
    }

    fn color(&self, name: &str) -> Option<[f64; 4]> {
        let (element, shown) = (self.view.element(name), self.view.page.snapshot().unwrap());
        let accent = shown.layout.theme.token("accent");
        shown.display.drawing()?.commands.iter().filter(|command| command.element == element).find_map(|command| match command.step {
            Step::Fill { color, .. } if color != accent => Some(color),
            _ => None,
        })
    }

    fn light(&self) -> [[f32; 4]; 8] {
        self.view.page.snapshot().unwrap().display.drawing().unwrap().shaders[0].arguments
    }
}

fn near(value: f64, expected: f64, accuracy: f64) {
    assert!((value - expected).abs() <= accuracy, "{value} is not {expected}");
}

const PLAIN: &str = ".pointerTransform(reference: \"tile\", returnSpring: 0)";

#[test]
fn a_shader_gets_the_pose_at_its_own_rate_and_exactly_at_rest() {
    let open = |fields: &str| Card::page(&format!(r#"
        shader light """
        LOOM_FILL(light) {{ return half4(half(u.args[2].x), half(u.args[2].y), half(u.args[2].z), 1.0h); }}
        """
        ZStack(alignment: .topLeading) {{
            ZStack(alignment: .topLeading) {{ MetalView("light", 0, [1, 1, 1, 1]).frame(width: 100, height: 64).pointerTransform(reference: "tile", {fields}).id("face") }}.id("tile")
        }}.padding(10)
    "#), 120., 84.);
    let mut every = open("shaderArgument: 2");
    assert_eq!(every.light()[2], [0.; 4]);
    every.point(CORNER);
    let mut written = vec![every.light()[2]];
    while every.runs() {
        every.step(FRAME);
        written.push(every.light()[2]);
    }
    let frames = written.len() - 1;
    assert!(frames > 20);
    assert!(written.windows(2).all(|pair| pair[0] != pair[1]), "{written:?}");
    assert_eq!(every.light()[2], [0.5, 0.5, 1., 0.]);

    let mut capped = open("shaderArgument: 0, shaderFps: 20");
    capped.point(CORNER);
    let mut written = vec![capped.light()[0]];
    while capped.runs() {
        capped.step(FRAME);
        written.push(capped.light()[0]);
    }
    assert_eq!(written.len() - 1, frames);
    written.dedup();
    assert!(written.len() < frames / 2, "{} of {frames}", written.len());
    assert_eq!(capped.light()[0], [0.5, 0.5, 1., 0.]);
    assert_eq!(capped.control(PointerTransform::Roll("tile", 0.25)), (true, true));
    assert_eq!(capped.light()[0], [0.5, 0.5, 1., 0.25]);
    assert_eq!(capped.control(PointerTransform::Reset), (true, true));
    assert_eq!(capped.light()[0], [0., 0., 0., 0.25]);
}

#[test]
fn the_value_of_a_shader_goes_only_into_its_argument_and_the_passes_that_ask_for_it() {
    let open = |fields: &str| Card::page(&format!(r#"
        shader light """
        LOOM_FILL(light) {{ return half4(half(u.args[0].x + u.args[1].x + u.args[2].x)); }}
        """
        shader under """
        LOOM_COLOR_EFFECT(under) {{ return half4(half(u.args[0].x + u.args[1].x)); }}
        """
        ZStack(alignment: .topLeading) {{
            ZStack(alignment: .topLeading) {{
                MetalView("light", 7, 7, 7, passes: [["shader": "under", "args": [7, 7], "pointer": 1], ["shader": "under", "args": [7, 7]]])
                    .frame(width: 100, height: 64).background(.accent).pointerTransform(reference: "tile"{fields}).id("face")
            }}.id("tile")
        }}.padding(10)
    "#), 120., 84.);
    let (seven, nothing, roll) = ([7., 0., 0., 0.], [0.; 4], [0., 0., 0., 0.5]);
    for (fields, own, first) in [
        (", shaderArgument: 1, roll: 0.5", [seven, roll, seven, nothing], [seven, roll, nothing]),
        (", shaderArgument: 5, roll: 0.5", [seven, seven, seven, nothing], [seven, seven, nothing]),
        ("", [seven, seven, seven, nothing], [seven, seven, nothing]),
    ] {
        let card = open(fields);
        assert_eq!(card.light()[..4], own, "{fields}");
        let shown = card.view.page.snapshot().unwrap();
        let passes = &shown.display.drawing().unwrap().shaders[0].passes;
        assert_eq!(passes.len(), 2);
        assert_eq!(passes[0].arguments[..3], first, "{fields}");
        assert_eq!(passes[1].arguments[..3], [seven, seven, nothing], "{fields}");
    }
}

#[test]
fn a_pointer_runs_frames_until_the_pose_settles() {
    let mut card = Card::open(".pointerTransform(reference: \"tile\", parallaxX: 4, parallaxY: -8, returnSpring: 0)", "");
    assert_eq!((card.matrix("face"), card.runs()), (None, false));
    card.point(CORNER);
    assert_eq!(card.target("face"), LEANING);
    assert!(card.runs());
    assert_eq!(card.run(), 52);
    assert_eq!(card.pose("face"), LEANING);
    let matrix = card.matrix("face").unwrap();
    assert_eq!((matrix[12], matrix[13]), (2., -4.));
    assert!(!card.step(FRAME));
    card.point(at(9., 42.));
    assert_eq!(card.target("face"), [0.; 3]);
    assert!(card.runs());
    card.run();
    assert_eq!(card.matrix("face"), None);
}

#[test]
fn new_colors_keep_the_pose_and_the_running_frames() {
    let mut card = Card::open(".pointerTransform(reference: \"tile\", parallaxX: 4, returnSpring: 0, colors: colors)", "");
    assert!(card.color("face").is_some());
    card.point(CORNER);
    card.step(FRAME);
    let (pose, target, matrix) = (card.pose("face"), card.target("face"), card.matrix("face"));
    assert!(matrix.is_some() && pose[0] > 0.);
    card.set("colors", Input::List(&[]));
    assert_eq!((card.pose("face"), card.target("face"), card.matrix("face")), (pose, target, matrix));
    assert_eq!(card.color("face"), None);
    assert!(card.runs());
    card.step(FRAME);
    assert!(card.pose("face")[0] > pose[0]);
}

#[test]
fn a_frame_lasts_as_long_as_its_time_and_never_over_a_tenth_of_a_second() {
    for (seconds, x, hover) in [(1. / 60., 0.1, 0.1), (1. / 30., 0.18, 0.19), (5., 0.368928, 0.468559), (0.1, 0.368928, 0.468559)] {
        let mut card = Card::open(PLAIN, "");
        card.point(CORNER);
        card.step(seconds);
        let pose = card.pose("face");
        near(pose[0], x, 1e-9);
        near(pose[2], hover, 1e-9);
    }
}

#[test]
fn a_roll_applies_at_once_at_rest_and_with_the_next_frame_in_motion() {
    let mut card = Card::open(".pointerTransform(reference: \"tile\", yaw: 6, returnSpring: 0, roll: roll, frozen: frozen)", "");
    let turn = |card: &Card| card.matrix("face").unwrap()[0];
    assert_eq!(card.control(PointerTransform::Roll("tile", 0.2)), (true, true));
    assert_eq!(card.control(PointerTransform::Roll("tile", 0.2)), (false, false));
    assert_eq!(card.control(PointerTransform::Roll("elsewhere", 0.9)), (false, false));
    near(turn(&card), 0.2_f64.cos(), 1e-12);
    card.point(CENTER);
    card.view.page.pointer_transform(PointerTransform::Roll("tile", 0.4));
    near(turn(&card), 0.2_f64.cos(), 1e-12);
    assert!(card.step(FRAME));
    near(turn(&card), 0.4_f64.cos(), 1e-12);
    card.set("roll", Input::Double(0.1));
    card.control(PointerTransform::Freeze(true));
    assert!(!card.runs());
    near(turn(&card), 0.5_f64.cos(), 1e-12);
}

#[test]
fn a_late_layer_takes_the_pose_and_the_roll_of_its_reference() {
    let mut card = Card::page(r#"
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 100, height: 64).background(.accent).pointerTransform(reference: "tile", returnSpring: 0).id("face")
                if !shown { Rect().frame(width: 20, height: 20).background(.accent).pointerTransform(reference: off ? "title" : "tile", parallaxX: far ? 6 : 4, returnSpring: 0).id("title") }
            }.frame(width: 100, height: 64).id("tile")
        }.padding(10)
    "#, 120., 84.);
    card.lean(CORNER);
    card.control(PointerTransform::Roll("tile", 0.3));
    card.settle();
    let across = |card: &Card| card.matrix("title").map(|matrix| matrix[12]);
    card.set("shown", Input::Bool(false));
    assert_eq!((card.pose("title"), card.roll("title"), across(&card), card.runs()), (LEANING, 0.3, Some(2.), false));
    card.set("far", Input::Bool(true));
    assert_eq!((card.pose("title"), card.roll("title"), across(&card), card.runs()), (LEANING, 0.3, Some(3.), false));
    card.set("off", Input::Bool(true));
    assert_eq!((card.pose("title"), card.roll("title"), across(&card)), ([0.; 3], 0., None));
}

#[test]
fn a_suspended_layer_rests_until_it_is_let_go() {
    let mut card = Card::open(".pointerTransform(reference: \"tile\", returnSpring: 0, suspended: rests)", "");
    card.point(CORNER);
    assert_eq!(card.target("face"), LEANING);
    card.set("rests", Input::Bool(true));
    assert_eq!(card.target("face"), [0.; 3]);
    card.point(CENTER);
    assert_eq!(card.target("face"), [0.; 3]);
    card.set("rests", Input::Bool(false));
    assert_eq!(card.target("face"), [0., 0., 1.]);
}

#[test]
fn freezing_holds_the_pose_and_resumes_toward_the_latest_pointer() {
    let mut card = Card::open(PLAIN, "");
    card.point(CORNER);
    card.step(FRAME);
    let held = card.pose("face");
    assert!(held[0] > 0.);
    card.control(PointerTransform::Freeze(true));
    assert!(!card.runs());
    card.point(at(35., 26.));
    assert!(!card.step(FRAME));
    assert_eq!(card.pose("face"), held);
    card.control(PointerTransform::Freeze(false));
    assert_eq!(card.target("face"), [-0.5, -0.5, 1.]);
    assert!(card.runs());
    card.run();
    assert_eq!(card.pose("face"), [-0.5, -0.5, 1.]);
}

#[test]
fn reduced_motion_rests_every_pose_and_starts_no_frames() {
    let mut card = Card::open(".pointerTransform(reference: \"tile\", parallaxX: 4, returnSpring: 0)", "");
    card.point(CORNER);
    assert!(card.step(FRAME));
    assert!(card.matrix("face").is_some());
    card.view.surface = Surface { reduces_motion: true, ..card.view.surface };
    assert!(!card.step(FRAME));
    assert_eq!((card.pose("face"), card.matrix("face")), ([0.; 3], None));
    card.point(CORNER);
    assert!(!card.runs() && !card.step(FRAME));
    assert_eq!(card.pose("face"), [0.; 3]);
}

#[test]
fn frames_end_with_the_last_layer() {
    let mut card = Card::page(&format!(r#"
        ZStack(alignment: .topLeading) {{
            ZStack(alignment: .topLeading) {{
                if shown {{ Rect().frame(width: 100, height: 64).background(.accent).pointerTransform(reference: "tile").id("face") }}
                if !far {{ Rect().frame(width: 20, height: 20).background(.accent).pointerTransform(reference: "tile").id("title") }}
            }}.frame(width: 100, height: 64).id("tile")
        }}.padding(10)
    "#), 120., 84.);
    card.point(CORNER);
    card.set("shown", Input::Bool(false));
    assert!(card.runs());
    card.set("far", Input::Bool(true));
    assert!(!card.runs());
    card.set("shown", Input::Bool(true));
    card.point(at(84., 58.));
    assert!(card.runs());
}

#[test]
fn a_new_size_and_a_new_place_of_the_pointer_refresh_the_perspective_and_the_color() {
    let mut card = Card::open(
        ".pointerTransform(reference: \"tile\", yaw: 6, perspective: 800, origin: [0, 0], returnSpring: 0)",
        ".pointerTransform(reference: \"tile\", returnSpring: 0, colors: colors)",
    );
    let (gray, white) = ([128. / 255., 128. / 255., 128. / 255., 1.], [1.; 4]);
    assert_eq!(card.color("title"), Some(gray));
    card.lean(at(109., 42.));
    assert_eq!(card.color("title"), Some(white));
    let toward = |card: &Card| {
        let matrix = card.matrix("face").unwrap();
        (matrix[8] + matrix[2]) / matrix[10]
    };
    near(toward(&card), 0.0625, 1e-12);
    card.set("wide", Input::Bool(true));
    near(toward(&card), 0.125, 1e-12);
    assert_eq!(card.color("title"), Some(white));
}

#[test]
fn a_reference_is_the_view_itself_or_its_named_ancestor() {
    for (fields, target) in [
        ("pitch: 6", Some([-0.8, -0.84375, 1.])),
        ("reference: \"face\"", Some([-0.8, -0.84375, 1.])),
        ("reference: \"tile\"", Some([0., -0.6875, 1.])),
        ("reference: \"title\"", None),
    ] {
        let mut card = Card::page(&format!(r#"
            ZStack(alignment: .topLeading) {{
                ZStack(alignment: .topLeading) {{
                    Rect().frame(width: 100, height: 64).background(.accent).pointerTransform({fields}).id("face")
                    Rect().frame(width: 20, height: 20).id("title")
                }}.frame(width: 20, height: 32).id("tile")
            }}.padding(10)
        "#), 120., 84.);
        let origin = card.view.place("face");
        card.point(at(origin.x + 10., origin.y + 5.));
        let shown = card.view.page.snapshot().unwrap();
        assert_eq!(shown.layout.pointer_target(card.view.element("face")), target, "{fields}");
        assert_eq!(card.runs(), target.is_some(), "{fields}");
    }
    let plain = Card::open("", "");
    assert_eq!(plain.seen("face"), None);
}

#[test]
fn suspending_rests_and_ignores_the_pointer_until_it_is_cleared() {
    let mut card = Card::open(PLAIN, "");
    card.lean(CORNER);
    assert_eq!(card.pose("face"), LEANING);
    card.control(PointerTransform::Suspend(true));
    assert_eq!(card.view.page.pointer_flags(), (false, true));
    assert_eq!(card.target("face"), [0.; 3]);
    assert!(card.runs());
    card.run();
    assert_eq!(card.pose("face"), [0.; 3]);
    card.point(CORNER);
    assert_eq!(card.target("face"), [0.; 3]);
    assert!(!card.runs());
    card.control(PointerTransform::Suspend(false));
    assert_eq!(card.view.page.pointer_flags(), (false, false));
    assert!(!card.runs());
    card.point(CORNER);
    assert_eq!(card.target("face"), LEANING);
    assert!(card.runs());
}

#[test]
fn views_without_a_name_stay_independent_and_leaving_or_freezing_them_stops_the_frames() {
    let mut card = Card::page(r#"
        HStack(spacing: 0) {
            if !off { Rect().frame(width: 100, height: 64).background(.accent).pointerTransform(parallaxX: far ? 8 : 4, returnSpring: 0) }
            if off { Spacer().frame(width: 100, height: 64) }
            if shown { Rect().frame(width: 100, height: 64) } else { Rect().frame(width: 100, height: 64).background(.accent).pointerTransform(parallaxX: 4, returnSpring: 0, roll: roll, frozen: frozen) }
        }
    "#, 200., 64.);
    let poses = |card: &Card| -> Vec<_> {
        let page = &card.view.page;
        page.session().instances().iter().filter_map(|item| page.pointer_pose(item.identity)).collect()
    };
    card.lean(at(75., 32.));
    card.set("shown", Input::Bool(false));
    assert_eq!(poses(&card), [[0.5, 0., 1., 0., 0., 0.], [0.; 6]]);
    card.set("far", Input::Bool(true));
    assert_eq!(poses(&card)[0], [0.5, 0., 1., 0., 0., 0.]);
    card.point(at(175., 32.));
    assert!(card.runs());
    card.set("roll", Input::Double(0.2));
    card.set("frozen", Input::Bool(true));
    assert!(card.runs());
    card.set("off", Input::Bool(true));
    assert!(!card.runs());
    assert_eq!(poses(&card), [[0., 0., 0., 0.2, 0., 0.]]);
    assert_eq!(card.control(PointerTransform::Reset), (false, false));
}
