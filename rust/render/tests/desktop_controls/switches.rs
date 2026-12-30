use crate::{
    desktop_input::{Screen, near},
    picture::Picture,
    pointer::surface,
};
use loom_runtime::{
    model::Value,
    page::{AccessAction, Surface},
    session::Input,
};

const SOUND: &str = "Toggle(value: on).onChange { emit(\"set\", newValue) }";

fn small() -> Surface {
    surface(44., 24.)
}

fn wide() -> Surface {
    surface(100., 24.)
}

fn with_state(toggle: &str) -> Screen {
    Screen::open(&format!("state on = false\nstate busy = false\n{toggle}.accessibilityLabel(\"Sound\")"), small())
}

#[derive(Clone, Copy, Debug)]
struct Knob {
    place: f64,
    lift: f64,
    offset: f64,
}

impl Screen {
    fn press(&mut self, x: f64, dx: f64) -> bool {
        self.down(x, 12.);
        if dx != 0. {
            self.drag_to(x + dx, 12.);
        }
        self.up(x + dx, 12.);
        self.frame();
        self.on()
    }

    fn on(&self) -> bool {
        self.spoken().on.unwrap()
    }

    fn shown(&mut self, name: &str, value: bool) -> bool {
        self.set(name, Input::Bool(value));
        self.frame();
        self.on()
    }

    fn drags(&mut self, x: f64, steps: &[f64]) -> Vec<String> {
        self.take();
        self.down(x, 12.);
        for dx in steps {
            self.drag_to(x + dx, 12.);
        }
        self.up(x + steps.last().unwrap_or(&0.), 12.);
        self.frame();
        self.take()
    }

    fn knob_at(&mut self, time: f64, side: f64) -> Knob {
        self.frame_at(time);
        let frame = self.fills().last().unwrap().0.frame;
        let lift = (frame.width - 26.) / 14.;
        let middle = frame.x - 2. + 7. * lift;
        Knob { place: middle / 14., lift, offset: middle - 14. * side }
    }

    fn slides(&mut self, side: f64, time: f64, name: &str) {
        self.slides_pulled(side, time, 0., name);
    }

    fn slides_pulled(&mut self, side: f64, time: f64, pull: f64, name: &str) {
        let start = self.knob_at(time, side).place - pull / 14.;
        assert!(near(start, 1. - side, 1e-6), "{name}: {start}");
        assert!(self.wakes(), "{name}");
        let middle = self.knob_at(time + 0.1, side).place - pull / 14.;
        assert!(self.wakes(), "{name}");
        assert!(middle > 0.2 && middle < 0.8, "{name}: {middle}");
        let end = self.knob_at(time + 1.1, side).place - pull / 14.;
        assert!(near(end, side, 1e-12), "{name}: {end}");
        assert!(!self.wakes(), "{name}");
    }
}

#[test]
fn a_click_moves_the_switch_before_its_value_arrives() {
    let mut screen = with_state(SOUND);
    assert!(screen.press(20., 0.));
    assert!(!screen.press(20., 0.));
    assert!(screen.press(20., 0.));
    assert!(screen.shown("on", true));
    assert!(!screen.shown("on", false));
    assert!(screen.press(20., 0.));
    assert_eq!(screen.take(), ["set true", "set false", "set true", "set true"]);
}

#[test]
fn the_next_rendered_value_decides_where_the_switch_stays() {
    let mut screen = with_state("Toggle(value: on).tint(busy ? .red : .green).onTap { emit(\"tap\") }");
    assert!(screen.press(20., 0.));
    assert!(!screen.shown("busy", true));
    assert!(screen.press(20., 0.));
    assert_eq!(screen.take(), ["tap", "tap"]);
}

#[test]
fn a_drag_leaves_the_switch_on_its_side() {
    let mut screen = with_state(SOUND);
    assert!(screen.press(10., 14.));
    assert!(screen.press(30., 5.));
    assert_eq!(screen.take(), ["set true"]);
    assert!(!screen.press(30., -14.));
    assert_eq!(screen.take(), ["set false"]);
}

#[test]
fn an_action_that_turns_its_own_state_runs_once() {
    let toggle = "Toggle(value: on).onChange { on = !on; sets = sets + 1; emit(\"set\", on, sets) }";
    let mut screen = with_state(&format!("state sets = 0\n{toggle}"));
    assert_eq!([screen.press(20., 0.), screen.press(30., -14.)], [true, false]);
    assert_eq!(screen.take(), ["set true 1", "set false 2"]);
}

#[test]
fn a_controlled_switch_waits_for_its_value() {
    let mut screen = with_state("Toggle(value: on).controlled().onChange { emit(\"set\", newValue) }");
    assert!(!screen.press(20., 0.));
    assert!(!screen.press(10., 14.));
    assert_eq!(screen.take(), ["set true", "set true"]);
    assert!(screen.shown("on", true));
}

#[test]
fn a_bound_switch_shows_its_slot() {
    let mut screen = with_state("Toggle(isOn: $on).onTap { if busy { on = false } }");
    assert!(screen.press(20., 0.));
    assert!(!screen.press(20., 0.));
    screen.shown("busy", true);
    assert!(!screen.press(20., 0.));
}

#[test]
fn space_and_a_screen_reader_move_the_switch_too() {
    let mut screen = with_state(SOUND);
    screen.tab();
    screen.key("space");
    screen.frame();
    assert!(screen.on());
    assert!(screen.perform(AccessAction::Press));
    screen.frame();
    assert!(!screen.on());
    assert_eq!(screen.take(), ["set true", "set false"]);
}

fn shot(source: &str, surface: Surface, at: Option<f64>, by: Option<f64>, lets_go: bool) -> Picture {
    let mut screen = Screen::open(source, surface);
    if let Some(x) = at {
        screen.down(x, 12.);
        if let Some(dx) = by {
            screen.drag_to(x + dx, 12.);
        }
        if lets_go {
            screen.up(x + by.unwrap_or(0.), 12.);
        }
        screen.frame();
        screen.frame_at(2.);
    }
    screen.picture()
}

#[test]
fn the_switch_is_drawn_on_the_chosen_side() {
    let toggle = |on: bool| format!("Toggle(value: {on}).onChange {{ emit(\"set\", newValue) }}");
    let row = |on: bool| {
        format!("HStack {{ Spacer(); Toggle(value: {on}).frame(width: 44, height: 24) }}.frame(width: 100, height: 24).pressOpacity(1).onTap {{ emit(\"row\") }}")
    };
    let still = |source: &str, surface| shot(source, surface, None, None, true);
    let (off, on) = (still(&toggle(false), small()), still(&toggle(true), small()));
    assert_ne!(off, on);
    assert_eq!(shot(&toggle(false), small(), Some(20.), None, true), on);
    assert_eq!(shot(&toggle(true), small(), Some(20.), None, true), off);
    assert_eq!(shot(&toggle(false), small(), Some(10.), Some(14.), true), on);
    assert_eq!(shot(&row(false), wide(), Some(78.), None, true), still(&row(true), wide()));
    assert_eq!(shot(&row(false), wide(), Some(20.), None, true), still(&row(false), wide()));
}

#[test]
fn a_switch_follows_the_drag_instead_of_the_click() {
    for on in [false, true] {
        let toward = if on { -1. } else { 1. };
        let turned = vec![format!("on {}", !on)];
        let source = format!("Toggle(value: {on}).onChange {{ emit(\"on\", newValue) }}");
        let drag = |steps: &[f64]| {
            let steps: Vec<_> = steps.iter().map(|dx| dx * toward).collect();
            Screen::open(&source, small()).drags(20., &steps)
        };
        assert_eq!(drag(&[]), turned);
        assert_eq!(drag(&[2.]), turned);
        assert!(drag(&[5.]).is_empty());
        assert_eq!(drag(&[9.]), turned);
        assert!(drag(&[-12.]).is_empty());
        assert!(drag(&[12., 0.]).is_empty());
        assert_eq!(drag(&[90.]), turned, "released outside of the switch");
    }
}

#[test]
fn a_disabled_switch_taps_on_a_click_but_not_on_a_drag() {
    let drag = |steps: &[f64]| {
        Screen::open("Toggle(value: false).onTap { emit(\"tap\") }.disabled(true)", small()).drags(20., steps)
    };
    assert_eq!(drag(&[]), ["tap"]);
    assert_eq!(drag(&[1.]), ["tap"]);
    assert!(drag(&[8.]).is_empty());
    assert!(drag(&[8., 0.]).is_empty());
}

#[test]
fn a_dragged_switch_taps_at_its_center() {
    let drag = |steps: &[f64]| {
        Screen::open("state on = false\nToggle(isOn: $on).onTap { emit(\"tap\", x, y) }", small()).drags(10., steps)
    };
    assert_eq!(drag(&[9.]), ["tap 22 12"]);
    assert_eq!(drag(&[90.]), ["tap 22 12"], "released outside of the switch");
    assert_eq!(drag(&[]), ["tap 10 12"]);
}

#[test]
fn a_padded_switch_turns_halfway_along_its_own_track() {
    let source = "Toggle(value: false).onChange { emit(\"on\", newValue) }.padding(10).frame(width: 108, height: 68)";
    let drag = |x, dx| Screen::open(source, surface(108., 68.)).drags(x, &[dx]);
    assert!(drag(40., 13.).is_empty());
    assert_eq!(drag(40., 16.), ["on true"]);
    assert_eq!(drag(4., 16.), ["on true"]);
}

#[test]
fn a_drag_writes_the_binding_before_the_tap_sees_it() {
    let mut screen = Screen::open("state on = false\nToggle(isOn: $on).onTap { emit(\"tap\", on) }", small());
    assert_eq!(screen.drags(10., &[12.]), ["tap true"]);
    assert!(screen.drags(30., &[8.]).is_empty());
    assert_eq!(screen.drags(30., &[-12.]), ["tap false"]);
}

#[test]
fn a_switch_turns_the_row_that_owns_it() {
    let source = r#"state on = false
        HStack { Spacer(); Toggle(value: on).frame(width: 44, height: 24) }.frame(width: 100, height: 24)
            .onTap { on = !on; emit("row", on) }.onDrag { emit("drag") }"#;
    let mut screen = Screen::open(source, wide());
    assert_eq!(screen.drags(66., &[12.]), ["row true"]);
    assert!(screen.drags(80., &[5.]).is_empty());
    assert_eq!(screen.drags(80., &[-12.]), ["row false"]);
    assert_eq!(screen.drags(10., &[12.]), ["drag", "drag"]);
}

#[test]
fn escape_and_a_disabled_switch_leave_the_value() {
    let mut screen = Screen::open("Toggle(value: false).onChange { emit(\"on\", newValue) }", small());
    let rest = screen.fills();
    for dx in [0., 12.] {
        screen.down(10., 12.);
        screen.drag_to(10. + dx, 12.);
        screen.frame();
        screen.frame_at(screen.now + 1.);
        assert_ne!(screen.fills(), rest);
        screen.escape();
        screen.frame();
        assert_eq!(screen.fills(), rest);
        screen.up(10. + dx, 12.);
    }
    assert!(screen.take().is_empty());
    let disabled = "Toggle(value: false).disabled(true).onChange { emit(\"on\", newValue) }";
    assert!(Screen::open(disabled, small()).drags(10., &[12.]).is_empty());
}

#[test]
fn a_switch_disabled_during_a_drag_skips_tap_on_release() {
    let source = r#"state on = false
        state locked = false
        Toggle(isOn: $on).disabled(locked).onTap { emit("tap", on) }"#;
    let mut screen = Screen::open(source, small());
    screen.down(10., 12.);
    screen.drag_to(22., 12.);
    screen.set("locked", Input::Bool(true));
    screen.frame();
    screen.up(22., 12.);
    screen.frame();
    assert!(screen.take().is_empty());
    assert_eq!(screen.value("on"), Value::Bool(false));
}

#[test]
fn a_switch_disabled_during_a_drag_inside_a_tappable_row_goes_back_and_the_row_is_tapped() {
    let source = r#"state locked = false
        HStack { Spacer(); Toggle(value: false).disabled(locked).frame(width: 44, height: 24) }.frame(width: 100, height: 24).onTap { emit("row") }"#;
    let mut screen = Screen::open(source, wide());
    screen.down(66., 12.);
    screen.drag_to(78., 12.);
    screen.set("locked", Input::Bool(true));
    screen.frame();
    screen.up(78., 12.);
    screen.frame();
    assert_eq!(screen.take(), ["row"]);
    assert_eq!(screen.knob_at(2., 0.).place, 4.);
}

#[test]
fn a_switch_that_leaves_during_a_drag_turns_nothing() {
    for gone in [false, true] {
        let mut screen = Screen::open(
            r#"state on = false
            state gone = false
            HStack { if !gone { Toggle(isOn: $on).frame(width: 44, height: 24) } }.frame(width: 100, height: 24).onTap { emit("row") }"#,
            wide(),
        );
        let x = screen.fills().last().unwrap().0.frame.x + 4.;
        screen.down(x, 12.);
        screen.drag_to(x + 12., 12.);
        screen.set("gone", Input::Bool(gone));
        screen.frame();
        screen.up(x + 12., 12.);
        screen.frame();
        assert_eq!(screen.value("on"), Value::Bool(!gone));
    }
}

#[test]
fn a_mirrored_switch_turns_on_towards_the_left() {
    let drag = |dx| {
        let mirrored = Surface { right_to_left: true, ..small() };
        Screen::open("Toggle(value: false).flipsForRightToLeft().onChange { emit(\"on\", newValue) }", mirrored)
            .drags(30., &[dx])
    };
    assert_eq!(drag(-12.), ["on true"]);
    assert!(drag(12.).is_empty());
}

#[test]
fn a_held_switch_is_drawn_on_the_side_of_the_pointer() {
    let held = |on: bool, dx: Option<f64>| {
        let source = format!("Toggle(value: {on}).onChange {{ emit(\"on\", newValue) }}");
        let mut screen = Screen::open(&source, small());
        if let Some(dx) = dx {
            screen.down(20., 12.);
            screen.drag_to(20. + dx, 12.);
        }
        screen.knob_at(0., 0.);
        screen.knob_at(2., 0.)
    };
    let (off, on) = (held(false, None).place, held(true, None).place);
    assert_eq!([off, on], [0., 1.]);
    assert_eq!(held(false, Some(14.)).place, on);
    assert_eq!(held(true, Some(-14.)).place, off);
    assert_ne!(held(false, Some(6.)).lift, 0.);
}

fn moving(toggle: &str) -> Screen {
    Screen::open(&format!("state on = false\nstate away = false\n{toggle}"), small())
}

#[test]
fn a_changed_value_slides_the_thumb() {
    for modifier in ["", ".opacity(0.5)", ".rotation(20)", ".blend(\"multiply\")"] {
        let mut screen = moving(&format!("Toggle(value: on){modifier}"));
        screen.set_at(1., "on", Input::Bool(true));
        screen.slides(1., 1., modifier);
        screen.set_at(3., "on", Input::Bool(false));
        screen.slides(0., 3., modifier);
    }
}

#[test]
fn a_key_and_a_screen_reader_slide_the_thumb() {
    let mut screen = moving("Toggle(isOn: $on).accessibilityLabel(\"Sound\")");
    screen.now = 1.;
    screen.tab();
    screen.key("space");
    screen.slides(1., 1., "space");
    screen.now = 3.;
    assert!(screen.perform(AccessAction::Press));
    screen.slides(0., 3., "press");
}

#[test]
fn a_thumb_turned_back_keeps_its_place_and_speed() {
    let mut screen = moving("Toggle(value: on)");
    screen.set_at(1., "on", Input::Bool(true));
    screen.knob_at(1., 0.);
    let before = screen.knob_at(1.1, 0.).place;
    screen.set("on", Input::Bool(false));
    assert!(near(screen.knob_at(1.1, 0.).place, before, 1e-9));
    let after = screen.knob_at(1.11, 0.).place;
    assert!(after > before && after < before + 0.1, "{before} {after}");
    assert_eq!(screen.knob_at(2.2, 0.).place, 0.);
}

#[test]
fn a_switch_that_was_not_shown_does_not_slide() {
    let mut fresh = moving("Toggle(value: true)");
    assert_eq!(fresh.knob_at(0., 1.).place, 1.);
    assert!(!fresh.wakes());
    let mut screen = moving("Toggle(value: on).hidden(away)");
    screen.set("away", Input::Bool(true));
    screen.set("on", Input::Bool(true));
    screen.frame_at(1.);
    screen.set("away", Input::Bool(false));
    assert_eq!(screen.knob_at(2., 1.).place, 1.);
    assert!(!screen.wakes());
}

#[test]
fn a_press_lifts_the_thumb_without_glass() {
    let source = "state on = false\nToggle(isOn: $on)";
    let mut screen = Screen::open(source, Surface { reduces_transparency: true, ..small() });
    screen.now = 1.;
    screen.down(10., 12.);
    assert_eq!(screen.knob_at(1., 0.).lift, 0.);
    let half = screen.knob_at(1.1, 0.).lift;
    assert!(near(half, 0.5, 0.01), "{half}");
    assert_eq!(screen.knob_at(1.21, 0.).lift, 1.);
    screen.now = 2.;
    screen.drag_to(30., 12.);
    screen.slides_pulled(1., 2., 2., "drag");
    screen.now = 4.;
    screen.up(30., 12.);
    let released = screen.knob_at(4., 1.);
    assert_eq!(released.lift, 1.);
    assert!(near(released.offset, 2., 1e-9), "{released:?}");
    let half = screen.knob_at(4.1, 1.);
    assert!(near(half.offset, 1., 0.02), "{half:?}");
    let rest = screen.knob_at(4.21, 1.);
    assert_eq!([rest.lift, rest.offset, rest.place], [0., 0., 1.]);
    assert!(!screen.wakes());
}

#[test]
fn escape_puts_the_thumb_back_at_once() {
    let mut screen = moving("Toggle(isOn: $on)");
    for x in [10., 30.] {
        screen.now = x;
        screen.down(10., 12.);
        screen.drag_to(x, 12.);
        screen.frame();
        let side = if x == 30. { 1. } else { 0. };
        let held = screen.knob_at(x + 1.1, side);
        assert!(near(held.place, side + if side == 1. { 2. / 14. } else { 0. }, 1e-12) && held.lift == 1., "{held:?}");
        screen.escape();
        let back = screen.knob_at(x + 1.1, 0.);
        assert_eq!([back.place, back.lift, back.offset], [0.; 3]);
        assert!(!screen.wakes());
        screen.up(x, 12.);
    }
}

#[test]
fn reduced_motion_moves_the_thumb_at_once() {
    let source = "state on = false\nToggle(isOn: $on)";
    let mut screen = Screen::open(source, Surface { reduces_motion: true, raises_thumbs: true, flat_glass: false, ..small() });
    screen.set_at(1., "on", Input::Bool(true));
    assert_eq!(screen.knob_at(1., 1.).place, 1.);
    assert!(!screen.wakes());
    screen.now = 2.;
    screen.down(10., 12.);
    screen.knob_at(2., 0.);
    let held = screen.knob_at(2.1, 0.);
    assert_eq!(held.lift, 0.);
    assert!(screen.page.snapshot().unwrap().display.drawing().unwrap().raised_switches.is_empty());
}

#[test]
fn the_track_fades_between_its_colours() {
    let track = |off: &str, on: &str, time: f64| {
        let mut screen = moving(&format!("Toggle(value: on).offTint(\"{off}\").tint(\"{on}\")"));
        screen.set_at(1., "on", Input::Bool(true));
        screen.frame_at(time);
        screen.fills()[0].1
    };
    let (blue, green, red) = ("#0000ff", "#00ff00", "#ff0000");
    let (middle, end) = (track(blue, red, 1.1), track(blue, red, 2.1));
    assert_ne!(middle, track(green, red, 1.1));
    assert_ne!(middle, track(blue, green, 1.1));
    assert_eq!(end, track(green, red, 2.1));
    assert_ne!(end, track(blue, green, 2.1));
}

#[test]
fn a_white_tint_is_drawn_gray() {
    let picture = |modifiers: &str| moving(&format!("Toggle(value: true){modifiers}")).picture();
    assert_eq!(picture(".tint(\"#ffffff\")"), picture(".tint(\"#8a8a8a\")"));
    let disabled = |tint: &str| picture(&format!(".disabled(true).disabledTint(\"{tint}\")"));
    assert_ne!(disabled("#ffffff"), disabled("#8a8a8a"));
}

fn sixty(source: &str) -> Picture {
    Screen::open(source, surface(60., 40.)).picture()
}

#[test]
fn a_disabled_toggle_takes_its_disabled_tint() {
    let toggle = "Toggle(value: true).disabled(true).tint(.green).offTint(.orange)";
    let red = sixty(&format!("{toggle}.disabledTint(.red)"));
    assert_eq!(red, sixty("Toggle(value: true).disabled(true).tint(.blue).disabledTint(.red)"));
    assert_ne!(red, sixty(&format!("{toggle}.disabledTint(.blue)")));
    assert_ne!(red, sixty("Toggle(value: true).tint(.red)"));
    assert_eq!(sixty(toggle), sixty(&format!("{toggle}.disabledTint(.track)")));
    assert_ne!(sixty(toggle), sixty("Toggle(value: false).disabled(true)"));
}

#[test]
fn the_knob_and_its_shadow_are_those_of_loom_ui() {
    let drawn = |track: &str, x: i32, knob: &str, shadow: f64| {
        let bar = format!("Rect().background({track}).cornerRadius(10).frame(width: 44, height: 20).offset(x: 0, y: 2)");
        let shade = format!(".shadow(color: \"#000000\", opacity: {shadow}, radius: 0.5, x: 0, y: 0.5)");
        let thumb = format!("Rect().background(\"{knob}\").cornerRadius(8).frame(width: 26, height: 16){shade}.offset(x: {x}, y: 4)");
        sixty(&format!("ZStack(alignment: .topLeading) {{ {bar}; {thumb} }}"))
    };
    let toggle = |on: bool, modifiers: &str| {
        sixty(&format!("ZStack(alignment: .topLeading) {{ Toggle(value: {on}){modifiers}.frame(width: 44, height: 24) }}"))
    };
    assert_eq!(toggle(false, ""), drawn(".track", 2, "#ffffff", 0.12));
    assert_eq!(toggle(true, ".tint(.red)"), drawn(".red", 16, "#ffffff", 0.12));
    assert_eq!(toggle(false, ".disabled(true)"), drawn(".track", 2, "#ffffff99", 0.072));
}

#[test]
fn the_track_follows_the_tokens_of_the_document() {
    let toggle = "Toggle(value: false)";
    let red = sixty(&format!("{toggle}.offTint(.red)"));
    assert_eq!(sixty(&format!("meta tokens = [\"track\": \"red\"]\n{toggle}")), red);
    assert_ne!(sixty(toggle), red);
}

#[test]
fn padding_lies_around_a_whole_toggle() {
    for on in [true, false] {
        let toggle = format!("Toggle(value: {on})");
        let whole = sixty(&format!("ZStack {{ {toggle} }}"));
        let cut = sixty(&format!("ZStack {{ {toggle}.clip() }}"));
        assert_eq!(sixty(&format!("ZStack {{ {toggle}.padding(8) }}")), whole, "{on}");
        for modifiers in [".padding(8)", ".padding(8).cornerRadius(8)", ".padding(8).frame(width: 60, height: 40)"] {
            assert_eq!(sixty(&format!("ZStack {{ {toggle}{modifiers}.clip() }}")), cut, "{on} {modifiers}");
        }
    }
}
