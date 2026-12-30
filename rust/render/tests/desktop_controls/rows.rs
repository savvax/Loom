use crate::{
    desktop_input::{Host, Screen, at},
    pointer::surface,
};
use loom_motion::Curve;
use loom_runtime::{
    controls::{Point, batch::Input as Touch},
    display::{Affine, Effect, Rgba, Step},
    layout::tree::Kind,
    model::Frame,
    page::Surface,
};

const SLOP: f64 = 3.;

fn still() -> Affine {
    Affine::moved(0., 0.)
}

fn rows(list: &str, hold: bool, modifiers: &str) -> String {
    format!("{list}(spacing: 0) {{ for n in [1, 2] key n {{ Rect().fill(n == 1 ? \"#010101\" : \"#020202\").frame(width: 100, height: 40) }}.onMove(hold: {hold}) {{ moved = \"\\(from) \\(to)\" }} }}{modifiers}")
}

fn row(n: u8) -> Rgba {
    let part = f64::from(n) / 255.;
    [part, part, part, 1.]
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fill {
    color: Rgba,
    frame: Frame,
    turn: Affine,
    card: Option<(Frame, [f64; 4])>,
}

struct Rows {
    view: Screen,
}

impl Rows {
    fn open(source: &str) -> Self {
        let source = format!("state moved = \"\"\nZStack(alignment: .topLeading) {{ {source} }}.fillWidth().fillHeight()");
        Self { view: Screen::open(&source, Surface { renders_frames: true, ..surface(300., 200.) }) }
    }

    fn send(&mut self, event: Touch<'_>) {
        self.view.changes_after(event);
    }

    fn press(&mut self, point: Point) {
        self.send(Touch::ClickPress { point, clicks: 1 });
    }

    fn drag(&mut self, point: Point) {
        self.send(Touch::MovePress { point, threshold: SLOP });
    }

    fn lift(source: &str, hold: bool) -> Self {
        let mut rows = Self::open(source);
        rows.view.now = 1.;
        rows.press(at(50., 20.));
        if hold {
            rows.view.frame_at(1.4);
        }
        rows
    }

    fn fills(&self) -> Vec<Fill> {
        let shown = self.view.page.snapshot().unwrap();
        let scene = shown.display.drawing().unwrap();
        let mut open: Vec<(usize, Affine, _)> = Vec::new();
        let mut fills = Vec::new();
        for (index, command) in scene.commands.iter().enumerate() {
            while open.last().is_some_and(|&(end, ..)| end <= index) {
                open.pop();
            }
            let (turn, card) = open.last().map_or((still(), None), |&(_, turn, card)| (turn, card));
            match command.step {
                Step::Group { effect: Effect::Transform(own), end } => open.push((end as usize, own.then(turn), card)),
                Step::Group { effect: Effect::Clip(shell), end } if shell.radii != [0.; 4] => {
                    open.push((end as usize, turn, Some((turn.bounds(shell.frame), shell.radii))));
                }
                Step::Group { end, .. } => open.push((end as usize, turn, card)),
                Step::Fill { shell, color } => fills.push(Fill { color, frame: turn.bounds(shell.frame), turn, card }),
                _ => (),
            }
        }
        fills
    }

    fn row(&self, n: u8) -> Fill {
        let found: Vec<_> = self.fills().into_iter().filter(|fill| fill.color == row(n)).collect();
        assert_eq!(found.len(), 1, "{found:?}");
        found[0]
    }

    fn plates(&self) -> Vec<(Rgba, bool)> {
        let is_plate = |fill: &Fill| (fill.frame.width, fill.frame.height) == (100., 40.) && ![row(1), row(2)].contains(&fill.color);
        self.fills().into_iter().filter(is_plate).map(|fill| (fill.color, fill.turn != still())).collect()
    }

    fn token(&self, name: &str) -> Rgba {
        self.view.page.snapshot().unwrap().layout.theme.token(name)
    }
}

fn near(value: f64, expected: f64) -> bool {
    (value - expected).abs() <= 0.001
}

#[test]
fn a_row_catches_up_with_the_pointer_at_the_speed_of_the_mac() {
    for (time, share) in [(0., 0.), (0.025, 0.316), (0.05, 0.665), (0.07, 0.828), (0.1, 0.942), (0.15, 0.992), (0.2, 1.), (1., 1.)] {
        let mut rows = Rows::open(&rows("VStack", false, ""));
        rows.press(at(50., 20.));
        rows.drag(at(50., 45.));
        rows.view.frame_at(time);
        let travelled = rows.row(1).frame.y / 25.;
        assert!(near(travelled, share), "{time}: {travelled}");
    }
}

#[test]
fn the_other_rows_make_room_faster_for_a_held_row() {
    for (list, hold, duration, timing) in [
        ("VStack", false, 0.25, "default"), ("HStack", false, 0.25, "default"), ("VStack", true, 0.2, "easeOut"), ("HStack", true, 0.2, "easeOut"),
    ] {
        let (is_line, step) = (list == "HStack", if list == "HStack" { 100. } else { 40. });
        let curve = Curve::named(timing, duration, 0.);
        for time in [0., 0.05, 0.1, 0.15, duration - 0.01, duration, 1.] {
            let mut rows = Rows::lift(&rows(list, hold, ""), hold);
            let start = rows.view.now;
            rows.drag(if is_line { at(140., 20.) } else { at(50., 55.) });
            rows.view.frame_at(start + time);
            let frame = rows.row(2).frame;
            let left = if is_line { frame.x } else { frame.y } / step;
            assert!(near(left, 1. - curve.progress(time)), "{list} {hold} {time}: {left}");
        }
    }
}

#[test]
fn a_moved_row_rounds_the_corners_of_its_new_place_in_time() {
    let card = rows("VStack", false, ".clip().cornerRadius(9).background(.surface)");
    let curve = Curve::named("easeOut", 0.18, 0.);
    for time in [0., 0.05, 0.09, 0.15, 0.18, 1.] {
        let mut rows = Rows::lift(&card, false);
        rows.drag(at(50., 24.));
        let shown = rows.row(1);
        assert_eq!(shown.card.unwrap(), (Frame { y: shown.frame.y, width: 100., height: 80., ..Frame::default() }, [9.; 4]));
        rows.view.frame_at(1.5);
        rows.drag(at(50., 55.));
        rows.view.frame_at(1.5 + time);
        let shown = rows.row(1);
        let top = shown.card.unwrap().0.y - shown.frame.y;
        assert!((top + 40. * curve.progress(time)).abs() <= 0.001, "{time}: {top}");
    }
}

#[test]
fn a_control_that_follows_the_pointer_itself_keeps_the_press() {
    let kept = [
        (Kind::Toggle, "Toggle($on)"),
        (Kind::TextField, "TextField(\"Name\", text: $text)"),
        (Kind::Slider, "Slider(value: $level)"),
        (Kind::Segments, "Segments(titles: [\"a\", \"b\"], binding: $pick)"),
        (Kind::ColorPicker, "ColorPicker($color)"),
        (Kind::TimePicker, "TimePicker(value: $minutes)"),
        (Kind::CodeField, "CodeField(text: $text)"),
        (Kind::StepSlider, "StepSlider(value: $pick, steps: [\"a\", \"b\"])"),
        (Kind::SearchField, "SearchField(\"Search\", text: $text)"),
        (Kind::TokenField, "TokenField(tokens: tokens, text: $text)"),
        (Kind::KeyEntry, "KeyEntry()"),
    ];
    let kinds: Vec<_> = (0..=u8::MAX).filter_map(Kind::from_code).filter(|&kind| loom_runtime::controls::gesture::leaves_press(kind)).collect();
    assert_eq!(kinds.len(), kept.len());
    let free = [(Kind::Rect, "Rect()"), (Kind::Button, "Button(\"Go\") { }"), (Kind::Text, "Text(\"Go\")")];
    for (index, (kind, control)) in kept.into_iter().chain(free).enumerate() {
        assert_eq!(kinds.contains(&kind), index < kept.len(), "{control}");
        let source = format!(r##"
            state on = false
            state text = ""
            state level = 0.5
            state pick = 0
            state color = "#ff0000"
            state minutes = 60
            state tokens = []
            state moved = ""
            VStack(spacing: 0) {{
                for n in [1, 2] key n {{ ZStack {{ {control}.frame(width: 100, height: 40).id("control\(n)") }}.frame(width: 100, height: 40) }}.onMove {{ moved = "\(from) \(to)" }}
            }}
        "##);
        let mut view = Screen::open(&source, surface(100., 80.));
        let instance = view.page.named_instance("control1").unwrap();
        assert_eq!(Kind::from_code(view.page.session().instances()[instance as usize].kind), Some(kind), "{control}");
        view.now = 1.;
        view.changes_after(Touch::ClickPress { point: at(50., 20.), clicks: 1 });
        for y in [30., 65.] {
            view.changes_after(Touch::MovePress { point: at(50., y), threshold: SLOP });
        }
        assert_eq!(view.page.is_reordering(), index >= kept.len(), "{control}");
        view.changes_after(Touch::Release { point: at(50., 65.), window_local: None, cancelled: false });
        view.frame_at(3.);
        let moved = view.page.session().values().text(view.value("moved")).unwrap();
        assert_eq!(moved, if index < kept.len() { "" } else { "0 1" }, "{control}");
    }
}

#[test]
fn the_nearest_scroll_view_of_the_same_direction_follows() {
    let page = |list: &str, room: &str| {
        let list = rows(list, false, "").replace("[1, 2]", "range(1, 11)");
        format!("ScrollView {{ VStack(alignment: .leading, spacing: 0) {{ ScrollView(.horizontal) {{ HStack(alignment: .top, spacing: 0) {{ {list}; Rect(){room} }} }}.id(\"strip\"); Rect().frame(width: 10, height: 300) }} }}.id(\"page\").frame(width: 300, height: 200)")
    };
    for (source, edge, follows) in [
        (page("VStack", ".frame(width: 900, height: 10)"), at(50., 230.), "page"),
        (page("HStack", ".frame(width: 10, height: 400)"), at(330., 20.), "strip"),
    ] {
        let mut rows = Rows::lift(&source, false);
        rows.drag(edge);
        for frame in 1..60 {
            rows.view.frame_at(1. + f64::from(frame) / 60.);
        }
        for name in ["page", "strip"] {
            let Point { x, y } = rows.view.offset(name);
            assert_eq!(x + y > 20., name == follows, "{follows}: {name} {x} {y}");
        }
    }
    let mut rows = Rows::lift(&rows("VStack", false, ""), false);
    rows.drag(at(50., 199.));
    assert!(rows.view.page.is_reordering());
    rows.view.frame_at(2.);
    assert_eq!(rows.row(1).frame, Frame { x: 0., y: 179., width: 100., height: 40. });
}

#[test]
fn the_card_is_the_nearest_view_that_cuts_round_corners() {
    let nested = format!("VStack {{ VStack {{ VStack {{ {} }}.cornerRadius(5) }}.clip() }}.clip().cornerRadius(9)", rows("VStack", false, ""));
    for (source, radius) in [
        (nested, Some(9.)),
        (rows("VStack", false, ".clip().cornerRadius(3)"), Some(3.)),
        (rows("VStack", false, ""), None),
    ] {
        let mut rows = Rows::lift(&source, false);
        rows.drag(at(50., 41.));
        assert!(rows.view.page.is_reordering());
        assert_eq!(rows.row(1).card.map(|(_, radii)| radii), radius.map(|radius| [radius; 4]), "{source}");
    }
}

#[test]
fn a_list_row_lies_on_the_color_of_its_card_and_the_free_place_shows_what_is_below() {
    let nested = |card: &str| format!("VStack {{ VStack {{ {} }}.background({card}) }}.background(.accent)", rows("VStack", false, ""));
    for (source, plate, gap) in [
        (nested(".surface"), "surface", Some("accent")),
        (nested("\"no such color\""), "accent", Some("background")),
        (rows("VStack", false, ""), "background", None),
    ] {
        let mut rows = Rows::lift(&source, false);
        rows.drag(at(50., 41.));
        rows.view.frame_at(2.);
        let expected: Vec<_> = gap.into_iter().map(|gap| (rows.token(gap), false)).chain([(rows.token(plate), true)]).collect();
        assert_eq!(rows.plates(), expected, "{source}");
    }
}

#[test]
fn a_held_row_and_a_chip_of_a_line_have_no_plate() {
    for (list, hold) in [("VStack", true), ("HStack", false)] {
        let source = format!("VStack {{ {} }}.background(.surface)", rows(list, hold, ""));
        let mut rows = Rows::lift(&source, hold);
        rows.drag(if hold { at(50., 30.) } else { at(110., 20.) });
        assert!(rows.view.page.is_reordering());
        rows.view.frame_at(3.);
        assert_eq!(rows.plates(), [], "{list}");
        assert_ne!(rows.row(1).turn, still(), "{list}");
    }
}

#[test]
fn the_movable_range_stops_at_its_reach() {
    let mut view = Screen::open(r#"
        VStack { for row in range(8) key row { Text(str(row)).moveDisabled(row == 6) }.onMove { emit("move", from, to) } }
    "#, surface(100., 300.));
    let list = view.page.session().instances().iter().find(|item| item.kind == Kind::ForEach as u8).unwrap().identity;
    view.page.step(&[], &[], view.surface, &mut Host).unwrap();
    for (index, reach, range) in [(3, usize::MAX, Some(0..=5)), (3, 1, Some(2..=4)), (5, 1, Some(4..=5)), (6, 1, None)] {
        assert_eq!(view.page.movable_range_for_loop(list, index, reach).unwrap(), range, "{index} {reach}");
    }
}
