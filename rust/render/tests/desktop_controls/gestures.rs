use crate::{
    desktop_input::{Screen, at},
    pointer::surface,
};
use loom_runtime::{
    controls::{
        Point,
        batch::{Change, Input as Touch, Pinch},
        keyboard::{COMMAND, CONTROL, OPTION, SHIFT},
        wheel::Phase,
    },
    model::{Frame, Value},
    page::Surface,
    session::Input,
};

const INSIDE: Point = Point { x: 130., y: 70. };
const OUTSIDE: Point = Point { x: 350., y: 250. };
const SLOP: f64 = 3.;

impl Screen {
    fn items(&self, name: &str) -> Vec<Value> {
        let Value::List(items) = self.value(name) else { panic!("{name}: {:?}", self.value(name)) };
        self.page.session().values().list(items).unwrap().to_vec()
    }

    fn rows(&self, name: &str) -> Vec<Vec<Value>> {
        let values = self.page.session().values();
        self.items(name).into_iter().map(|row| {
            let Value::List(row) = row else { panic!("{row:?}") };
            values.list(row).unwrap().to_vec()
        }).collect()
    }

    fn words(&self, name: &str) -> Vec<String> {
        let values = self.page.session().values();
        self.items(name).into_iter().map(|word| values.text(word).unwrap()).collect()
    }

    fn begin_drag(&mut self, point: Point) {
        assert!(!drags(&self.changes_after(Touch::DragBegin { point })));
    }

    fn drags_to(&mut self, point: Point, modifiers: u32) -> bool {
        drags(&self.changes_after(Touch::DragMove { point, threshold: SLOP, modifiers }))
    }

    fn drops_at(&mut self, point: Point, modifiers: u32) -> bool {
        drags(&self.changes_after(Touch::DragEnd { point, threshold: SLOP, modifiers }))
    }

    fn holds_drag(&mut self, point: Point) -> bool {
        self.page.pointer_look(point).unwrap().0.held
    }

    fn pinches(&mut self, kind: Pinch, point: Point, phase: Phase, amount: f64) -> bool {
        let changes = self.changes_after(Touch::Pinch { kind, point, phase, amount });
        changes.iter().any(|change| matches!(change, Change::Pinch { .. }))
    }

    fn turns(&mut self, point: Point, [phase, momentum]: [Phase; 2], dy: f64, modifiers: u32) -> bool {
        let wheel = Touch::Wheel { point, dx: 0., dy, phase, momentum, precise: true, modifiers, inverted: false };
        self.changes_after(wheel).iter().any(|change| matches!(change, Change::Wheel { .. }))
    }

    fn press_handler(&mut self, point: Point) -> bool {
        let changes = self.changes_after(Touch::PressHandlerBegin { point, replacing: true });
        changes.iter().any(|change| matches!(change, Change::PressHandler { pressed: true, .. }))
    }
}

fn drags(changes: &[Change]) -> bool {
    changes.iter().any(|change| matches!(change, Change::Drag { .. } | Change::LeaveDragged(_)))
}

fn pad(handlers: &str, right_to_left: bool) -> Screen {
    let source = format!("state log = []\nstate scale = 1.0\nstate angle = 0.0\nZStack(alignment: .topLeading) {{\n    Rect().frame(width: 80, height: 60).margin(leading: 100, top: 50)\n        {handlers}\n}}");
    Screen::open(&source, Surface { right_to_left, ..surface(400., 300.) })
}

fn doubles<const N: usize>(numbers: [f64; N]) -> [Value; N] {
    numbers.map(Value::Double)
}

#[test]
fn a_drag_reports_its_path_once_it_passes_the_threshold() {
    let mut view = pad(".onDrag { log = log + [[dx, dy, x, y, vx, vy, began, ended]] }", false);
    view.now = 1.;
    view.begin_drag(INSIDE);
    view.now = 1.25;
    assert!(!view.drags_to(at(132., 70.), 0));
    assert!(!view.holds_drag(at(132., 70.)));
    assert!(view.rows("log").is_empty());
    view.now = 1.3125;
    assert!(view.drags_to(at(150., 90.), 0));
    assert!(view.holds_drag(at(150., 90.)));
    view.now = 1.375;
    assert!(view.drops_at(at(170., 90.), 0));
    let path = |numbers: [f64; 6], [began, ended]: [bool; 2]| [&doubles(numbers)[..], &[Value::Bool(began), Value::Bool(ended)]].concat();
    let reports = [path([20., 20., 30., 20., 288., 320.], [true, false]), path([40., 20., 30., 20., 320., 0.], [false, true])];
    assert_eq!(view.rows("log"), reports);
    assert!(!view.holds_drag(at(170., 90.)));
    assert!(!view.drags_to(at(190., 90.), 0) && !view.drops_at(at(190., 90.), 0));
    assert_eq!(view.rows("log"), reports);
}

#[test]
fn a_click_on_a_view_that_can_be_dragged_is_no_drag() {
    let mut view = pad(".onDrag { log = log + [dx] }", false);
    for point in [INSIDE, OUTSIDE] {
        view.begin_drag(point);
        assert!(!view.drops_at(point, 0));
        assert!(!view.drags_to(at(200., 200.), 0));
    }
    view.begin_drag(OUTSIDE);
    assert!(!view.drags_to(INSIDE, 0));
    assert!(view.items("log").is_empty());
}

#[test]
fn a_drag_names_the_held_modifiers() {
    let mut view = pad(".onDrag { log = modifiers }", false);
    view.begin_drag(INSIDE);
    assert!(view.drags_to(OUTSIDE, CONTROL | SHIFT | COMMAND | OPTION));
    assert_eq!(view.words("log"), ["shift", "cmd", "option", "ctrl"]);
    assert!(view.drops_at(OUTSIDE, OPTION));
    assert_eq!(view.words("log"), ["option"]);
}

#[test]
fn a_page_from_right_to_left_mirrors_a_drag() {
    let mut view = pad(".onDrag { log = [dx, x, vx] }", true);
    let dragged = view.page.hit_target(at(230., 80.), |_, target| target.on_drag.is_some()).unwrap().unwrap();
    let frame = view.page.inspected_frame(dragged.instance).unwrap();
    assert_eq!(frame, Frame { x: 220., y: 50., width: 80., height: 60. });
    view.now = 1.;
    view.begin_drag(at(frame.x + 10., 80.));
    view.now = 1.0625;
    assert!(view.drags_to(at(frame.x + 30., 80.), 0));
    assert_eq!(view.items("log"), doubles([-20., 70., -320.]));
}

#[test]
fn a_drag_and_a_press_follow_their_row_of_a_long_grid() {
    let mut view = Screen::open(r#"
        state items = map(range(0, 300), i => ["id": i, "v": i])
        state log = []
        state released = -1
        ScrollView {
            LazyGrid(columns: 3, spacing: 2, cellHeight: 60) {
                for it in items key it.id {
                    Rect().fillWidth().frame(height: 60)
                        .onPress { if !pressed { released = it.v } }
                        .onDrag { log = log + [it.v] }
                }
            }
        }
    "#, surface(400., 300.));
    let start = at(20., 20.);
    assert!(view.press_handler(start));
    view.begin_drag(start);
    assert!(view.drags_to(at(40., 20.), 0));
    let fields: Vec<_> = (0..300).map(|i| [("id", Input::Int(i)), ("v", Input::Int(i + 1000))]).collect();
    let items: Vec<_> = fields.iter().map(|fields| Input::Record(fields)).collect();
    view.set("items", Input::List(&items));
    assert!(view.drags_to(at(60., 30.), 0));
    assert!(view.drops_at(at(60., 30.), 0));
    assert_eq!(view.value("released"), Value::Int(-1));
    view.changes_after(Touch::PressHandlerEnd { point: Some(at(60., 30.)) });
    assert_eq!(view.items("log"), [0, 1000, 1000].map(Value::Int));
    assert_eq!(view.value("released"), Value::Int(1000));
}

#[test]
fn a_drag_finishes_on_its_own_row_when_the_key_is_gone() {
    let mut view = Screen::open(r#"
        state items = [1, 2, 3]
        state log = []
        ScrollView {
            List(spacing: 0) { for it in items key it { Rect().fillWidth().frame(height: 40).onDrag { log = log + [it] } } }
        }
    "#, surface(400., 300.));
    view.begin_drag(at(20., 60.));
    assert!(view.drags_to(at(40., 60.), 0));
    view.set("items", Input::List(&[Input::Int(1), Input::Int(3)]));
    assert!(view.drops_at(at(60., 60.), 0));
    assert_eq!(view.items("log"), [2, 2].map(Value::Int));
}

#[test]
fn a_pinch_during_a_drag_stays_with_the_dragged_view() {
    let mut view = pad(".onDrag { }
        .onMagnify { scale = scale * (1.0 + magnification); log = log + [ended] }
        .onRotate { angle = angle + degrees }", false);
    assert!(!view.page.monitors_pinches().unwrap());
    view.begin_drag(INSIDE);
    assert!(view.page.monitors_pinches().unwrap());
    for (kind, phase, amount) in [
        (Pinch::Magnify, Phase::Began, 1.),
        (Pinch::Magnify, Phase::Ended, 0.),
        (Pinch::Rotate, Phase::Began, 30.),
        (Pinch::Rotate, Phase::Cancelled, -10.),
    ] {
        assert!(view.pinches(kind, OUTSIDE, phase, amount), "{kind:?} {phase:?}");
    }
    assert_eq!([view.value("scale"), view.value("angle")], doubles([2., 20.]));
    assert_eq!(view.items("log"), [false, true].map(Value::Bool));
    assert!(view.page.monitors_pinches().unwrap());
    assert!(!view.drops_at(INSIDE, 0));
    assert!(!view.page.monitors_pinches().unwrap());
    assert!(!view.pinches(Pinch::Magnify, OUTSIDE, Phase::Began, 1.));
}

#[test]
fn cancelling_ends_an_unfinished_pinch_and_rotation_once() {
    let mut view = pad(".onMagnify { log = log + [[magnification, ended, x, y, cancelled]] }
        .onRotate { log = log + [[degrees, ended, x, y, cancelled]] }", false);
    assert!(view.pinches(Pinch::Magnify, INSIDE, Phase::Began, 1.));
    assert!(view.pinches(Pinch::Rotate, INSIDE, Phase::Began, 30.));
    for _ in 0..2 {
        view.changes_after(Touch::CancelPinches);
        view.changes_after(Touch::CancelScroll);
    }
    let report = |amount, ended| {
        let [amount, x, y] = doubles([amount, 30., 20.]);
        vec![amount, Value::Bool(ended), x, y, Value::Bool(ended)]
    };
    assert_eq!(view.rows("log"), [report(1., false), report(30., false), report(0., true), report(0., true)]);
    assert!(!view.page.monitors_pinches().unwrap());
}

#[test]
fn a_pinch_without_a_drag_begins_over_its_view() {
    let mut view = pad(".onDrag { }.onMagnify { scale = scale * (1.0 + magnification) }", false);
    for (point, phase, amount, heard) in [
        (OUTSIDE, Phase::Began, 1., false),
        (INSIDE, Phase::Changed, 1., false),
        (INSIDE, Phase::Ended, 0., false),
        (INSIDE, Phase::Began, 1., true),
    ] {
        assert_eq!(view.pinches(Pinch::Magnify, point, phase, amount), heard, "{point:?} {phase:?}");
    }
    assert_eq!(view.value("scale"), Value::Double(2.));
}

#[test]
fn a_scroll_keeps_its_target_through_its_phases_and_momentum() {
    use Phase::{Began, Changed, Ended, MayBegin, None};
    let mut view = pad(".onScroll { log = log + [[phase, momentumPhase, dy, x, modifiers]] }", false);
    for (point, phases, dy, modifiers, heard) in [
        (INSIDE, [MayBegin, None], 0., 0, false),
        (INSIDE, [Began, None], 1., SHIFT, true),
        (OUTSIDE, [Changed, None], 2., 0, true),
        (OUTSIDE, [Ended, None], 3., 0, true),
        (OUTSIDE, [None, Began], 4., 0, true),
        (OUTSIDE, [None, Changed], 5., 0, true),
        (OUTSIDE, [None, Ended], 6., 0, true),
        (INSIDE, [None, Changed], 7., 0, false),
        (OUTSIDE, [None, None], 8., 0, false),
    ] {
        view.now += 0.01;
        assert_eq!(view.turns(point, phases, dy, modifiers), heard, "{point:?} {phases:?}");
    }
    let values = view.page.session().values();
    let heard: Vec<_> = view.rows("log").into_iter().map(|row| {
        let [phase, momentum, dy, x, Value::List(modifiers)] = row[..] else { panic!("{row:?}") };
        let words = [phase, momentum].into_iter().chain(values.list(modifiers).unwrap().iter().copied());
        (words.map(|word| values.text(word).unwrap()).collect::<Vec<_>>().join("|"), [dy, x])
    }).collect();
    assert_eq!(heard, [
        ("began||shift", [1., 30.]),
        ("changed|", [2., 250.]),
        ("ended|", [3., 250.]),
        ("|began", [4., 250.]),
        ("|changed", [5., 250.]),
        ("|ended", [6., 250.]),
    ].map(|(words, numbers)| (words.to_owned(), doubles(numbers))));
}

#[test]
fn cancelling_reports_an_unfinished_scroll_once() {
    let mut view = pad(".onScroll { log = log + [phase] }", false);
    assert!(view.turns(INSIDE, [Phase::Began, Phase::None], 1., 0));
    view.changes_after(Touch::CancelScroll);
    view.changes_after(Touch::CancelScroll);
    assert_eq!(view.words("log"), ["began", "cancelled"]);
    assert!(view.turns(INSIDE, [Phase::Changed, Phase::None], 1., 0), "the next scroll looks for its view again");
}

#[test]
fn a_surface_yields_to_the_controls_above_it() {
    let mut view = Screen::open(r#"
        state log = []
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 400, height: 300)
                .onDrag { }
                .onPress { log = log + [pressed] }
                .onScroll { }
                .yieldsToControls(true)
            Rect().frame(width: 80, height: 60).margin(leading: 100, top: 50).onTap { }
            ScrollView { Rect().frame(width: 80, height: 400) }.frame(width: 80, height: 100).margin(leading: 250, top: 50)
        }
    "#, surface(400., 300.));
    let list = at(280., 90.);
    let still = [Phase::None; 2];
    let away = |point: Point| at(point.x + 10., point.y);
    view.begin_drag(INSIDE);
    assert!(!view.drags_to(away(INSIDE), 0));
    assert!(!view.press_handler(INSIDE));
    assert!(view.turns(INSIDE, still, 1., 0));
    view.begin_drag(list);
    assert!(!view.drags_to(away(list), 0));
    view.now = 10.;
    assert!(!view.turns(list, still, 1., 0));
    view.begin_drag(OUTSIDE);
    assert!(view.drags_to(away(OUTSIDE), 0));
    assert!(view.press_handler(OUTSIDE));
    view.changes_after(Touch::PressHandlerEnd { point: None });
    assert_eq!(view.items("log"), [true, false].map(Value::Bool));
}

#[test]
fn a_surface_yields_only_to_a_control_in_front_that_is_not_its_own() {
    let surface_with = |front: &str, own: &str| format!("state presses = 0\nstate scrolls = 0\nZStack(alignment: .topLeading) {{ {front} }}").replace("BELOW", &format!("ZStack {{ {own} }}.frame(width: 100, height: 100).onPress {{ if pressed {{ presses += 1 }} }}.onScroll {{ scrolls += 1 }}.yieldsToControls(true)"));
    let control = "Rect().frame(width: 100, height: 100).onTap { }";
    let plain = "Rect().frame(width: 100, height: 100)";
    for (name, source, heard) in [
        ("a control in front", surface_with(&format!("BELOW\n{control}"), ""), [0, 1]),
        ("a plain view in front", surface_with(&format!("BELOW\n{plain}"), ""), [1, 1]),
        ("its own control", surface_with(&format!("{control}\nBELOW"), control), [1, 1]),
        ("in front of a control", surface_with(&format!("{control}\nBELOW"), ""), [1, 1]),
        ("only a plain view", surface_with(plain, ""), [0, 0]),
    ] {
        let mut view = Screen::open(&source, surface(400., 300.));
        assert_eq!(view.press_handler(at(50., 50.)), heard[0] == 1, "{name}");
        assert_eq!(view.turns(at(50., 50.), [Phase::None; 2], 1., 0), heard[1] == 1, "{name}");
        assert_eq!([view.value("presses"), view.value("scrolls")], heard.map(Value::Int), "{name}");
    }
}

#[test]
fn only_controls_and_scrolling_views_take_the_pointer_and_the_wheel_from_the_view_below() {
    for (control, pointer, wheel) in [
        ("Rect()", false, false),
        ("Rect().onHover { }", false, false),
        ("Rect().onTap { }", true, false),
        ("Rect().onPress { }", true, false),
        ("Slider(v)", false, false),
        ("Slider(value: $v)", true, false),
        ("TextField(\"Name\", text: $name).disabled(true)", true, false),
        ("ScrollView { Rect() }", true, true),
        ("List { Rect() }", true, true),
    ] {
        let source = format!("state v = 0.5\nstate name = \"\"\nstate presses = 0\nstate scrolls = 0\nZStack {{\n    Rect().frame(width: 100, height: 100).onPress {{ if pressed {{ presses += 1 }} }}.onScroll {{ scrolls += 1 }}.yieldsToControls(true)\n    {control}.frame(width: 100, height: 100).id(\"front\")\n}}");
        let mut view = Screen::open(&source, surface(100., 100.));
        let (front, middle) = (view.page.named_instance("front").unwrap(), at(50., 50.));
        let mut takes = None;
        view.page.hit_target(middle, |instance, target| {
            if instance == front {
                takes = Some((target.is_pointer_control(), target.is_scroll_control));
            }
            false
        }).unwrap();
        assert_eq!(takes, Some((pointer, wheel)), "{control}");
        view.press_handler(middle);
        view.turns(middle, [Phase::None; 2], 1., 0);
        let heard = [pointer, wheel].map(|taken| Value::Int(i64::from(!taken)));
        assert_eq!([view.value("presses"), view.value("scrolls")], heard, "{control}");
    }
}

#[test]
fn a_busy_disabled_or_removed_view_hears_no_more_of_its_gestures() {
    let mut view = Screen::open(r#"
        state shown = true
        state locked = false
        state log = []
        ZStack(alignment: .topLeading) {
            if shown {
                Rect().frame(width: 100, height: 100).busy(locked).disabled(locked)
                    .onPress { log = log + ["p"] }.onDrag { log = log + ["d"] }.onMagnify { log = log + ["m"] }.onScroll { log = log + ["s"] }
            }
            Rect().frame(width: 100, height: 100).margin(leading: 120).onMagnify { log = log + ["other"] }
        }
    "#, surface(400., 300.));
    let (a, b) = (at(50., 50.), at(150., 50.));
    assert!(view.press_handler(a));
    view.begin_drag(a);
    assert!(view.drags_to(at(70., 50.), 0));
    assert!(view.turns(a, [Phase::Began, Phase::None], 1., 0));
    view.set("locked", Input::Bool(true));
    assert!(!view.turns(a, [Phase::Changed, Phase::None], 2., 0));
    assert!(view.pinches(Pinch::Magnify, b, Phase::Began, 0.1));
    assert!(view.pinches(Pinch::Magnify, b, Phase::Cancelled, 0.));
    assert!(!view.pinches(Pinch::Magnify, b, Phase::Changed, 0.2));
    view.set("shown", Input::Bool(false));
    assert!(!view.drags_to(at(80., 50.), 0));
    assert!(!view.drops_at(at(80., 50.), 0));
    assert!(view.changes_after(Touch::PressHandlerEnd { point: Some(b) }).is_empty());
    assert_eq!(view.words("log"), ["p", "d", "s", "other", "other"]);
}
