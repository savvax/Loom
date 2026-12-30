use crate::{
    desktop_input::{Screen, near},
    pointer::surface,
};
use loom_render::{Kind, page_paint::PagePaint};
use loom_runtime::{
    display::{Effect, Step},
    layout::tree::Kind as NodeKind,
    page::Surface,
};

const DOWN: f64 = 0.6;

fn show(source: &str, surface: Surface) -> Screen {
    let mut screen = Screen::open(source, surface);
    screen.page.set_scene_only(true);
    screen.surface.resources += 1;
    screen.frame();
    screen
}

fn open(modifiers: &str) -> Screen {
    let source = format!(
        r#"
        HStack(spacing: 0) {{
            ZStack {{ Image("rest").pressImage("down").frame(width: 100, height: 100) }}{modifiers}.onTap {{ emit("tap") }}
            Rect().frame(width: 100, height: 100)
        }}"#
    );
    show(&source, surface(200., 100.))
}

fn face(modifiers: &str, reduces_motion: bool, flat_glass: bool) -> f64 {
    let source = format!(r#"ZStack {{ Image("face").frame(width: 100, height: 40) }}.fillWidth().fillHeight(){modifiers}.onTap {{}}"#);
    let mut screen = show(&source, Surface { reduces_motion, flat_glass, ..surface(200., 100.) });
    screen.down(100., 50.);
    screen.art_at(0.);
    screen.art_at(1.).1
}

impl Screen {
    fn art_at(&mut self, time: f64) -> (String, f64) {
        self.frame_at(time);
        let shown = self.page.snapshot().unwrap();
        let paint = PagePaint::new(shown.session);
        let mut arts = Vec::new();
        let scene = shown.display.drawing().unwrap();
        let wanted = |kind| kind == Kind::Image;
        paint
            .visit_controls(shown.layout, scene, true, wanted, |_, _, layer, _, opacity, hidden, _| {
                if !hidden {
                    arts.push((paint.shown_image_name(shown.layout, &layer)?.to_string(), opacity));
                }
                Ok(())
            })
            .unwrap();
        arts.remove(0)
    }

    fn name_at(&mut self, time: f64) -> String {
        self.art_at(time).0
    }

    fn fades_to(&mut self, time: f64, opacity: f64) {
        let shown = self.art_at(time).1;
        assert!(near(shown, opacity, 1e-9), "{shown} is not {opacity} at {time}");
    }

    fn hold_view(&mut self) {
        self.down(50., 50.);
    }

    fn release(&mut self) {
        self.up(50., 50.);
    }

    pub fn dims(&self) -> bool {
        let shown = self.page.snapshot().unwrap();
        let commands = &shown.display.drawing().unwrap().commands;
        commands.iter().any(|command| match command.step {
            Step::Group { effect: Effect::Opacity(opacity), .. } => opacity < 1.,
            Step::Fill { color, .. } => color[..3] == [1., 0., 0.] && color[3] < 1.,
            _ => false,
        })
    }
}

#[test]
fn a_cancelled_button_press_does_not_restore_its_pressed_image() {
    for modifier in ["busy", "disabled"] {
        let source = format!(
            r#"
            state locked = false
            Button {{ Image("rest").pressImage("down").frame(width: 100, height: 100) }}
                .{modifier}(locked).onTap {{ emit("tap") }}"#
        );
        let mut screen = show(&source, surface(100., 100.));
        screen.hold_view();
        assert_eq!(screen.name_at(0.05), "down", "{modifier}");
        screen.set("locked", loom_runtime::session::Input::Bool(true));
        assert_eq!(screen.name_at(0.1), "rest", "{modifier}");
        screen.set("locked", loom_runtime::session::Input::Bool(false));
        assert_eq!(screen.name_at(0.15), "rest", "{modifier}");
    }
}

#[test]
fn the_press_look_follows_the_pointer() {
    let mut screen = open("");
    screen.hold_view();
    assert_eq!(screen.name_at(1.), "down");
    screen.fades_to(1.1, DOWN);
    let mut time = 1.1;
    let leaves: [fn(&mut Screen); 2] = [|screen| screen.drag_to(150., 50.), Screen::exit];
    for leave in leaves {
        leave(&mut screen);
        time += 1.;
        assert_eq!(screen.name_at(time), "rest");
        assert_eq!(screen.art_at(time + 0.3).1, 1.);
        screen.drag_to(50., 50.);
        time += 1.;
        assert_eq!(screen.name_at(time), "down");
        screen.fades_to(time + 0.1, DOWN);
    }
    screen.release();
    assert_eq!(screen.name_at(time + 1.), "rest");
    assert!(screen.events.is_empty());
}

#[test]
fn a_release_outside_does_not_tap() {
    let mut screen = open("");
    screen.hold_view();
    screen.drag_to(150., 50.);
    screen.up(150., 50.);
    assert_eq!(screen.art_at(1.).1, 1.);
    assert!(screen.events.is_empty());
}

#[test]
fn a_lost_button_ends_the_look() {
    let mut screen = open("");
    screen.hold_view();
    assert_eq!(screen.name_at(1.), "down");
    screen.move_to(50., 50.);
    assert_eq!(screen.name_at(2.), "rest");
    screen.drag_to(50., 50.);
    assert_eq!(screen.name_at(3.), "rest");
    screen.hold_view();
    assert_eq!(screen.name_at(4.), "down");
    screen.move_to(50., 50.);
    screen.down(150., 50.);
    screen.drag_to(50., 50.);
    assert_eq!(screen.name_at(5.), "rest");
    screen.release();
    assert!(screen.events.is_empty());
}

#[test]
fn a_press_after_an_exit_shows_the_look_again() {
    let mut screen = open("");
    screen.hold_view();
    screen.exit();
    assert_eq!(screen.name_at(1.), "rest");
    screen.hold_view();
    assert_eq!(screen.name_at(2.), "down");
}

#[test]
fn a_view_hidden_while_pressed_comes_back_opaque() {
    let mut screen = show(
        r#"
        state second = false
        ZStack {
            ZStack { Image("a").frame(width: 200, height: 100) }.hidden(second).onTap { second = true }
            ZStack { Image("b").frame(width: 200, height: 100) }.hidden(!second).onTap { second = false }
        }"#,
        surface(200., 100.),
    );
    for (time, name, next) in [(1., "a", "b"), (5., "b", "a"), (9., "a", "b")] {
        screen.hold_view();
        assert_eq!(screen.name_at(time), name);
        screen.fades_to(time + 0.1, DOWN);
        screen.release();
        assert_eq!(screen.art_at(time + 0.1), (next.to_owned(), 1.));
        screen.frame_at(time + 1.);
    }
}

#[test]
fn dimming_fades_in_and_out() {
    let mut screen = open("");
    screen.hold_view();
    assert_eq!(screen.art_at(0.).1, 1.);
    screen.fades_to(0.025, 0.6790386449660573);
    screen.fades_to(0.05, DOWN);
    screen.release();
    screen.fades_to(0.05, DOWN);
    let leaving = 0.7634042365421583;
    screen.fades_to(0.1, leaving);
    screen.hold_view();
    screen.fades_to(0.1, leaving);
    screen.fades_to(0.2, DOWN);
    screen.now = 0.21;
    screen.release();
    screen.fades_to(0.21, DOWN);
    assert_eq!(screen.art_at(0.42).1, 1.);
}

#[test]
fn a_view_that_does_not_dim_stays_opaque() {
    let mut screen = open(".pressOpacity(1)");
    screen.hold_view();
    for time in [0.02, 1.] {
        assert_eq!(screen.art_at(time).1, 1.);
    }
}

#[test]
fn frames_are_requested_only_during_the_fade() {
    let mut screen = open("");
    screen.frame_at(1.);
    assert!(!screen.wakes());
    screen.hold_view();
    for (time, runs) in [(1., true), (1.04, true), (1.06, false)] {
        screen.frame_at(time);
        assert_eq!(screen.wakes(), runs, "pressed at {time}");
    }
    screen.now = 2.;
    screen.release();
    for (time, runs) in [(2., true), (2.19, true), (2.21, false)] {
        screen.frame_at(time);
        assert_eq!(screen.wakes(), runs, "released at {time}");
    }
}

#[test]
fn a_press_dims_a_view_without_its_own_feedback() {
    assert!(near(face("", false, true), 0.6, 0.001));
    assert!(near(face(".pressOpacity(0.3)", false, true), 0.3, 0.001));
}

#[test]
fn a_view_with_a_state_color_does_not_dim() {
    for modifiers in [
        ".hoverColor(.highlight)",
        ".pressColor(.highlight)",
        ".hoverColor(.highlight).pressOpacity(0.3)",
        ".pressColor(\"#00000000\")",
        ".pressOpacity(1)",
    ] {
        assert_eq!(face(modifiers, false, true), 1., "{modifiers}");
    }
}

#[test]
fn interactive_glass_dims_only_where_it_stays_still() {
    for flat in [false, true] {
        for (reduces_motion, opacity) in [(false, 1.), (true, 0.6)] {
            for look in ["", ", look: \"baked\""] {
                let shown = face(&format!(".glass(radius: 12, interactive: true{look})"), reduces_motion, flat);
                assert!(near(shown, opacity, 0.001), "{shown} {flat} {reduces_motion}{look}");
            }
        }
    }
}

const PLAIN: &str = "Rect().fill(\"#ff0000\")";
const STATES: &str = r#"
    state on = false
    state level = 0.5
    state tab = 0
    state name = ""
    state days = [1704067200.0, 1704153600.0]
    state series = [["id": "a", "name": "A", "values": [1.0, 5.0]]]
    state range = [0.0, 1.0]
    state visible = ["a"]"#;
const CONTROLS: [(&str, NodeKind); 9] = [
    ("Toggle(on)", NodeKind::Toggle),
    ("Slider(level)", NodeKind::Slider),
    ("StepSlider(value: level, steps: [\"a\", \"b\"])", NodeKind::StepSlider),
    ("Segments(titles: [\"A\", \"B\"], binding: $tab)", NodeKind::Segments),
    ("Chart(type: .line, series: series, x: days, range: $range, visible: $visible)", NodeKind::Chart),
    ("ChartPreview(type: .line, series: series, x: days, range: $range, visible: $visible)", NodeKind::ChartPreview),
    ("ChartLegend(series: series, visible: $visible)", NodeKind::ChartLegend),
    ("TextField(\"Name\", text: $name)", NodeKind::TextField),
    (PLAIN, NodeKind::Rect),
];

fn pressed(view: &str, kind: NodeKind) -> (bool, bool) {
    let source = format!("{STATES}\nZStack {{ {view}.id(\"view\") }}.fillWidth().fillHeight()");
    let mut screen = show(&source, surface(200., 100.));
    let view = screen.page.named_instance("view").unwrap();
    assert_eq!(screen.page.session().instances()[view as usize].kind, kind as u8, "{source}");
    assert!(!screen.dims());
    screen.down(100., 50.);
    screen.frame();
    screen.frame_at(1.);
    let element = screen.element("view");
    let scales = screen.page.snapshot().unwrap().layout.press_scale(element).is_some();
    (scales, screen.dims())
}

#[test]
fn a_view_scales_or_dims_or_stays_as_it_is() {
    for (modifiers, answer) in [
        ("", (false, true)),
        (".pressOpacity(0.3)", (false, true)),
        (".pressOpacity(1)", (false, false)),
        (".hoverColor(.highlight)", (false, false)),
        (".pressColor(.highlight)", (false, false)),
        (".ripple(.track)", (false, false)),
        (".glass(radius: 8)", (false, true)),
        (".disabled(true)", (false, true)),
        (".glass(radius: 8, interactive: true)", (false, false)),
        (".glass(radius: 8, interactive: true).pressScale(0.9)", (false, false)),
        (".pressScale(0.9)", (true, false)),
        (".pressScale(1.1).pressOpacity(1)", (true, false)),
        (".pressScale(0.9).pressColor(.highlight)", (true, false)),
        (".glass(radius: 8).pressScale(0.9)", (true, false)),
    ] {
        let view = format!("{PLAIN}.frame(width: 160, height: 40){modifiers}.onTap {{}}");
        assert_eq!(pressed(&view, NodeKind::Rect), answer, "{modifiers}");
    }
}

#[test]
fn controls_that_show_a_press_themselves_neither_scale_nor_dim() {
    for (control, kind) in CONTROLS {
        let is_plain = kind == NodeKind::Rect;
        for tap in ["", ".onTap {}"] {
            let view = format!("{control}.frame(width: 160, height: 40){tap}");
            assert_eq!(pressed(&view, kind), (false, is_plain && !tap.is_empty()), "{view}");
            let view = format!("{view}.pressScale(0.5)");
            assert_eq!(pressed(&view, kind), (is_plain && !tap.is_empty(), false), "{view}");
        }
    }
}
