use crate::{
    desktop_input::{Screen, at},
    pointer::surface,
};
use loom_runtime::{
    controls::{Point, batch::{Change, Input as Touch}, keyboard::scroll_step, pointer::PressTravel},
    model::Value,
};

const START: Point = Point { x: 40., y: 60. };

fn held(modifiers: &str) -> Screen {
    let source = format!("state held = 0\nstate taps = 0\nZStack {{ Rect().frame(width: 40, height: 40).id(\"held\"){modifiers} }}.frame(width: 80, height: 120)");
    Screen::open(&source, surface(80., 120.))
}

impl Screen {
    fn press_at(&mut self, point: Point) {
        self.changes_after(Touch::ClickPress { point, clicks: 1 });
    }

    fn check(&mut self, point: Point, shown: bool) -> bool {
        self.changes_after(Touch::CheckHold { point, window_hit: true, shown }).iter().any(|change| matches!(change, Change::Hold { .. }))
    }

    fn lift_at(&mut self, point: Point) {
        self.changes_after(Touch::Release { point, window_local: None, cancelled: false });
    }

    fn counts(&self) -> [i64; 2] {
        ["held", "taps"].map(|name| match self.value(name) {
            Value::Int(count) => count,
            value => panic!("{value:?}"),
        })
    }
}

const HOLD: &str = ".onLongPress { held += 1 }";

#[test]
fn a_view_with_a_handler_asks_to_be_held() {
    for (modifiers, delay) in [
        (HOLD, Some(0.35)),
        (".onLongPress(delay: 0.8) { held += 1 }", Some(0.8)),
        (".onTap { taps += 1 }", None),
        (".onLongPress { held += 1 }.disabled(true)", None),
    ] {
        let mut view = held(modifiers);
        view.now = 1.;
        view.press_at(START);
        assert_eq!(view.page.hold_deadline(), delay.map(|delay| 1. + delay), "{modifiers}");
        if let Some(delay) = delay {
            view.now = 1. + delay - 0.001;
            assert!(!view.check(START, true), "{modifiers}");
        }
        view.now = 1. + delay.unwrap_or(9.);
        assert_eq!(view.check(START, true), delay.is_some(), "{modifiers}");
        assert_eq!(view.counts(), [i64::from(delay.is_some()), 0], "{modifiers}");
    }
}

#[test]
fn a_hold_runs_once() {
    let mut view = held(&format!("{HOLD}.onTap {{ taps += 1 }}"));
    view.press_at(START);
    view.now = 0.35;
    assert!(view.check(START, true));
    assert!(!view.check(START, true));
    view.now = 9.;
    assert!(!view.check(START, true));
    view.lift_at(START);
    assert_eq!(view.counts(), [1, 0]);
}

#[test]
fn a_busy_disabled_or_hidden_view_is_not_held() {
    for (modifiers, shown) in [
        (".onLongPress { held += 1 }.busy(true)", true),
        (HOLD, false),
        (".onLongPress { held += 1 }.disabled(true)", true),
        (".onTap { taps += 1 }", true),
    ] {
        let mut view = held(modifiers);
        view.press_at(START);
        view.now = 1.;
        assert!(!view.check(START, shown), "{modifiers}");
        assert!(!view.check(START, true), "{modifiers}");
        assert_eq!(view.counts(), [0, 0], "{modifiers}");
    }
}

#[test]
fn a_press_that_became_a_drag_is_not_held() {
    for (reached, is_held) in [(49., true), (50., false)] {
        let mut view = held(HOLD);
        view.press_at(START);
        for x in [49., reached, START.x] {
            view.changes_after(Touch::MovePress { point: at(x, START.y), threshold: 10. });
        }
        view.now = 1.;
        assert_eq!(view.check(START, true), is_held, "{reached}");
        assert_eq!(view.counts(), [i64::from(is_held), 0], "{reached}");
    }
}

#[test]
fn a_press_remembers_how_it_started() {
    for (modifiers, taps) in [(".onTap { taps += 1 }", [0, 1]), (".onTap { taps += 1 }.tapOnPress()", [1, 1])] {
        let mut view = held(modifiers);
        view.press_at(START);
        assert_eq!(view.counts(), [0, taps[0]], "{modifiers}");
        view.lift_at(START);
        assert_eq!(view.counts(), [0, taps[1]], "{modifiers}");
    }
}

#[test]
fn a_hold_needs_the_pointer_where_the_press_started() {
    for (point, dragged, is_held) in [(at(42., 58.), None, true), (at(42.5, 60.), None, false), (START, Some(at(60., 60.)), false)] {
        let mut view = held(HOLD);
        view.press_at(START);
        if let Some(point) = dragged {
            view.changes_after(Touch::MovePress { point, threshold: PressTravel::DRAG_THRESHOLD });
        }
        view.now = 1.;
        assert_eq!(view.check(point, true), is_held, "{point:?} {dragged:?}");
        assert_eq!(view.counts(), [i64::from(is_held), 0], "{point:?} {dragged:?}");
    }
}

#[test]
fn holds_clicks_and_keys_keep_their_rules_for_segments_buttons_and_disabled_rows() {
    let mut view = Screen::open(r#"
        state held = 0
        state taps = 0
        state wait = false
        VStack(spacing: 0) {
            Segments(titles: ["A", "B"], selected: 0).frame(width: 200, height: 40).onDoubleTap { taps += 1000 }.onLongPress { held += 1 }.id("seg")
            Button("Go") { taps += 100 }.frame(width: 200, height: 40).disabled(true).id("btn")
            HStack {}.frame(width: 200, height: 20).disabled(true).busy(wait).onTap { taps += 1 }.id("row")
            ScrollView { Rect().frame(width: 100, height: 400) }.frame(width: 100, height: 100).hidden(true).id("hidden")
            ScrollView { Rect().frame(width: 100, height: 400) }.frame(width: 100, height: 100).id("shown")
        }
    "#, surface(200., 300.));
    let middle = |view: &mut Screen, name: &str| {
        let frame = view.place(name);
        at(frame.x + frame.width / 2. + 10., frame.y + frame.height / 2.)
    };
    let [segments, button, row] = ["seg", "btn", "row"].map(|name| middle(&mut view, name));
    view.press_at(segments);
    assert_eq!(view.page.hold_deadline(), None);
    view.now = 9.;
    assert!(!view.check(segments, true));
    assert!(!view.changes_after(Touch::DoubleTap { point: segments, clicks: 2 }).iter().any(|change| matches!(change, Change::DoubleTap { .. })));
    view.lift_at(segments);
    view.press_at(button);
    view.lift_at(button);
    assert_eq!(view.counts(), [0, 0]);
    let wait = |view: &mut Screen, on| view.set("wait", loom_runtime::session::Input::Bool(on));
    wait(&mut view, true);
    view.press_at(row);
    view.lift_at(row);
    let space = |view: &mut Screen, name: &str| {
        let instance = view.page.named_instance(name).unwrap();
        view.changes_after(Touch::Focus(Some(instance)));
        view.changes_after(Touch::Key("space"))
    };
    for name in ["seg", "row"] {
        assert_eq!(space(&mut view, name), [Change::Consumed], "{name}");
    }
    assert_eq!(view.counts(), [0, 0]);
    wait(&mut view, false);
    view.press_at(row);
    view.lift_at(row);
    assert_eq!(view.counts(), [0, 1]);
    view.changes_after(Touch::Focus(None));
    let shown = view.page.named_instance("shown").unwrap();
    let keys = view.changes_after(Touch::Key("down"));
    assert!(matches!(keys[..], [Change::ScrollByKey { instance, step: 40., .. }, ..] if instance == shown), "{keys:?}");
    assert_eq!([true, false].map(|arrows| scroll_step("down", false, 100., arrows)), [Some(40.), None]);
}
