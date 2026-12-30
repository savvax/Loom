#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Screen, at, square};
use loom_runtime::{
    controls::{
        Point,
        batch::{Input as Touch, Pinch},
        keyboard::SHIFT,
        wheel::Phase,
    },
    page::Surface,
    session::Input,
};
use std::collections::HashSet;

struct DragScreen {
    screen: Screen,
    threshold: f64,
    pointer: Point,
    held: bool,
}

impl DragScreen {
    fn open(source: &str, right_to_left: bool) -> Self {
        let surface = Surface {
            right_to_left,
            ..square(200.)
        };
        let mut screen = Screen::open(source, surface);
        screen.page.set_keeps_tooltip(true);
        screen.take();
        Self {
            screen,
            threshold: 3.,
            pointer: at(0., 0.),
            held: false,
        }
    }

    fn down(&mut self, point: Point, modifiers: u32) {
        self.pointer = point;
        self.held = true;
        let _ = modifiers;
        self.screen.input(&[
            Touch::DragBegin { point },
            Touch::PressHandlerBegin { point, replacing: true },
            Touch::ClickPress { point, clicks: 1 },
        ]);
    }

    fn move_held(&mut self, point: Point, modifiers: u32) {
        self.pointer = point;
        let threshold = self.threshold;
        self.screen.input(&[
            Touch::MovePress { point, threshold },
            Touch::DragMove { point, threshold, modifiers },
        ]);
    }

    fn up(&mut self, point: Point, modifiers: u32) {
        self.pointer = point;
        self.held = false;
        let threshold = self.threshold;
        self.screen.input(&[
            Touch::PressHandlerEnd { point: Some(point) },
            Touch::DragEnd { point, threshold, modifiers },
            Touch::Release { point, window_local: None, cancelled: false },
        ]);
    }

    fn drag(&mut self, points: &[Point], modifiers: u32) -> Vec<String> {
        self.screen.take();
        self.down(points[0], modifiers);
        for &p in &points[1..] {
            self.move_held(p, modifiers);
        }
        self.up(*points.last().unwrap(), modifiers);
        self.screen.take()
    }

    fn click(&mut self, start: Point, end: Point) {
        self.down(start, 0);
        self.up(end, 0);
    }

    fn frame(&mut self, time: f64) {
        self.screen.now = time;
        if self.held {
            let point = self.pointer;
            self.screen.input(&[Touch::CheckHold { point, window_hit: true, shown: true }]);
        }
        self.screen.frame();
    }

    fn pinch(&mut self, point: Point, amount: f64, phase: Phase) {
        self.screen.input(&[Touch::Pinch {
            kind: Pinch::Magnify,
            point,
            phase,
            amount,
        }]);
    }

    fn scroll(&mut self, point: Point, dx: f64, dy: f64, precise: bool) {
        self.screen.scroll(point, dx, dy, precise);
    }

    fn events(&mut self) -> Vec<String> {
        self.screen.take()
    }
}

#[test]
fn a_drag_reports_its_moves_and_one_end_and_never_taps() {
    let mut screen = DragScreen::open(
        r#"
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 80, height: 60).margin(leading: 100, top: 50)
                .onPress { emit("press", pressed) }
                .onTap { emit("tap") }
                .onDrag { emit("drag", dx, dy, ended, x, y, began, join(modifiers, "+")) }
        }
        "#,
        false,
    );
    let start = at(130., 70.);
    assert_eq!(
        screen.drag(&[start, at(132., 70.), at(140., 60.), start], SHIFT),
        [
            "press true",
            "drag 10 -10 false 30 20 true shift",
            "drag 0 0 false 30 20 false shift",
            "press false",
            "drag 0 0 true 30 20 false shift",
        ]
    );
    assert_eq!(
        screen.drag(&[start, at(132., 70.)], 0),
        ["press true", "press false", "tap"]
    );
    assert_eq!(screen.drag(&[at(20., 20.), start], 0), Vec::<String>::new());
}

#[test]
fn a_zero_threshold_drags_from_the_first_point() {
    let mut screen = DragScreen::open(
        r#"Rect().frame(width: 200, height: 200).onTap { emit("tap") }.onDrag { emit("drag", dx, ended, began) }.dragThreshold(0)"#,
        false,
    );
    let start = at(100., 100.);
    let next = at(101., 100.);
    assert_eq!(
        screen.drag(&[start, next], 0),
        ["drag 1 false true", "drag 1 true false"]
    );
    assert_eq!(screen.drag(&[start, start], 0), ["tap"]);
    screen.events();
    screen.click(start, next);
    assert_eq!(screen.events(), ["drag 1 true true"]);
}

#[test]
fn the_threshold_of_the_host_decides_when_a_press_is_a_drag() {
    let mut screen = DragScreen::open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 50).onTap { emit("tap") }.onDrag { emit("drag", dx, ended) }
            Rect().frame(width: 200, height: 50).onTap { emit("own") }.onDrag { emit("ownDrag", dx, ended) }.dragThreshold(8)
            Rect().frame(width: 200, height: 50).onTap { emit("plain") }
        }
        "#,
        false,
    );
    let press = |s: &mut DragScreen, y: f64, dx: f64| s.drag(&[at(100., y), at(100. + dx, y)], 0);
    assert_eq!(press(&mut screen, 25., 1.), ["tap"]);
    assert_eq!(press(&mut screen, 25., 2.), ["tap"]);
    assert_eq!(press(&mut screen, 25., 3.), ["drag 3 false", "drag 3 true"]);
    assert_eq!(press(&mut screen, 125., 2.), ["plain"]);
    assert_eq!(press(&mut screen, 125., 3.), Vec::<String>::new());

    screen.threshold = 0.;
    assert_eq!(press(&mut screen, 25., 0.), ["tap"]);
    assert_eq!(press(&mut screen, 25., 1.), ["drag 1 false", "drag 1 true"]);
    assert_eq!(press(&mut screen, 75., 7.), ["own"]);
    assert_eq!(press(&mut screen, 75., 8.), ["ownDrag 8 false", "ownDrag 8 true"]);
    assert_eq!(press(&mut screen, 125., 0.), ["plain"]);
    assert_eq!(press(&mut screen, 125., 1.), Vec::<String>::new());

    screen.events();
    screen.click(at(100., 25.), at(101., 25.));
    assert_eq!(screen.events(), ["drag 1 true"]);

    screen.threshold = 10.;
    assert_eq!(press(&mut screen, 25., 9.), ["tap"]);
    assert_eq!(press(&mut screen, 25., 10.), ["drag 10 false", "drag 10 true"]);
}

#[test]
fn a_long_press_with_a_delay_starts_the_drag() {
    let mut screen = DragScreen::open(
        r#"
        VStack { Rect().frame(width: 200, height: 200).onTap { emit("tap") }.onLongPress(delay: 0.2) { emit("hold") } }
            .onDrag { emit("drag", dx, ended) }
        "#,
        false,
    );
    let start = at(100., 100.);
    let next = at(101., 100.);
    screen.down(start, 0);
    screen.frame(1.);
    screen.move_held(next, 0);
    screen.up(next, 0);
    assert_eq!(screen.events(), ["hold", "drag 1 false", "drag 1 true"]);
}

#[test]
fn a_control_above_takes_the_drag_from_a_view_that_yields() {
    let mut screen = DragScreen::open(
        r#"
        ZStack(alignment: .topLeading) {
            VStack { Rect().frame(width: 200, height: 200).onTap { emit("inside") } }.onDrag { emit("drag", ended) }.yieldsToControls()
            Rect().frame(width: 60, height: 60).onTap { emit("above") }
            ScrollView { Rect().frame(width: 60, height: 400) }.frame(width: 60, height: 60).margin(leading: 140)
        }
        "#,
        false,
    );
    let end = at(150., 150.);
    assert_eq!(screen.drag(&[at(30., 30.), end], 0), Vec::<String>::new());
    assert_eq!(screen.drag(&[at(170., 30.), end], 0), Vec::<String>::new());
    assert_eq!(screen.drag(&[at(100., 100.), end], 0), ["drag false", "drag true"]);
}

#[test]
fn segments_inside_a_drag_view_still_switch() {
    let mut screen = DragScreen::open(
        r#"
        state tab = 0
        VStack(spacing: 0) {
            Segments(titles: ["A", "B"], binding: $tab).frame(width: 200, height: 40)
            Rect().frame(width: 200, height: 160).onTap { emit("tab", tab) }
        }.onDrag { emit("drag", ended) }
        "#,
        false,
    );
    assert_eq!(screen.drag(&[at(150., 20.), at(154., 20.)], 0), Vec::<String>::new());
    assert_eq!(screen.drag(&[at(100., 100.)], 0), ["tab 1"]);
}

#[test]
fn a_color_picker_inside_a_drag_view_keeps_the_pointer() {
    for disabled in [false, true] {
        let source = format!(
            r##"
            VStack(spacing: 0) {{
                VStack {{ ColorPicker(color: "#2481cc").frame(width: 200, height: 122).disabled({disabled}).onChange {{ emit("color") }} }}
                    .onDrag {{ emit("drag") }}.onMagnify {{ emit("pinch", "picker") }}
                Rect().frame(width: 200, height: 78).onMagnify {{ emit("pinch", "rect") }}
            }}
            "##
        );
        let mut screen = DragScreen::open(&source, false);
        let got: HashSet<String> = screen.drag(&[at(60., 60.), at(100., 80.)], 0).into_iter().collect();
        let expected: HashSet<String> = if disabled {
            HashSet::new()
        } else {
            HashSet::from(["color".to_string()])
        };
        assert_eq!(got, expected);
        screen.events();
        screen.pinch(at(100., 160.), 0., Phase::Began);
        assert_eq!(screen.events(), ["pinch rect"]);
    }
}

#[test]
fn a_control_that_cannot_change_leaves_the_press_to_the_view_around_or_behind_it() {
    let start = at(100., 100.);
    let end = at(120., 100.);
    let handlers = r#".frame(width: 200, height: 200).onTap { emit("tap") }.onDrag { emit("drag", ended) }"#;
    for control in [
        r#"StepSlider(value: 1, steps: ["S", "M", "L"])"#,
        r#"Slider(0.5).onTap { emit("slider") }"#,
        "Slider(0.5).onChange {}.disabled(true)",
    ] {
        let view = format!("{control}.frame(width: 200, height: 200)");
        for source in [
            format!("VStack {{ {view} }}{handlers}"),
            format!("ZStack {{ Rect(){handlers}; {view} }}"),
        ] {
            let mut screen = DragScreen::open(&source, false);
            assert_eq!(screen.drag(&[start], 0), ["tap"], "{source}");
            assert_eq!(screen.drag(&[start, end], 0), ["drag false", "drag true"], "{source}");
        }
    }
}

#[test]
fn a_tooltip_stays_away_during_a_drag() {
    let mut screen = DragScreen::open(
        r#"Rect().frame(width: 200, height: 200).tooltip("Tip").onTap { emit("tap") }.onDrag { emit("drag") }"#,
        false,
    );
    screen.down(at(50., 50.), 0);
    screen.move_held(at(52., 50.), 0);
    screen.move_held(at(60., 50.), 0);
    screen.frame(1.5);
    assert_eq!(screen.events(), ["drag"]);
    assert!(screen.screen.page.tooltip().is_none());
}

#[test]
fn a_drag_outlives_its_row_in_a_scrolled_list() {
    let mut screen = DragScreen::open(
        r#"ScrollView { List(spacing: 0) { for row in range(200) key row { Rect().frame(width: 200, height: 40).onDrag { emit("drag", row, ended) } } } }"#,
        false,
    );
    let start = at(100., 20.);
    let next = at(110., 20.);
    screen.down(start, 0);
    screen.move_held(next, 0);
    screen.scroll(next, 0., -4000., true);
    screen.frame(1.);
    screen.up(next, 0);
    assert_eq!(screen.events(), ["drag 0 false", "drag 0 true"]);
    assert_ne!(screen.drag(&[start, next], 0), ["drag 0 false", "drag 0 true"]);
}

#[test]
fn a_removed_view_gets_no_more_of_the_drag() {
    let mut screen = DragScreen::open(
        r#"
        state shown = true
        VStack {
            if shown { Rect().frame(width: 200, height: 100).onPress { emit("press", pressed) }.onDrag { emit("drag", ended) }.onMagnify { emit("pinch", "removed") } }
            else { Rect().frame(width: 200, height: 100).onMagnify { emit("pinch", "shown") } }
        }
        "#,
        false,
    );
    screen.down(at(100., 100.), 0);
    screen.move_held(at(120., 100.), 0);
    assert_eq!(screen.events(), ["press true", "drag false"]);
    screen.screen.set("shown", Input::Bool(false));
    screen.frame(0.);
    screen.events();
    screen.move_held(at(130., 100.), 0);
    screen.pinch(at(130., 100.), 0., Phase::Began);
    screen.up(at(130., 100.), 0);
    assert_eq!(screen.events(), ["pinch shown"]);
}

#[test]
fn a_right_to_left_view_reports_logical_directions() {
    let mut screen = DragScreen::open(
        r#"Rect().frame(width: 200, height: 200).onDrag { emit("drag", dx, dy, x, y, vx <= 0) }"#,
        true,
    );
    let got = screen.drag(&[at(10., 10.), at(30., 15.)], 0);
    assert_eq!(got.first().map(String::as_str), Some("drag -20 5 190 10 true"));
}
