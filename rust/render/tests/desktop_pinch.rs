#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Screen, at, square};
use loom_runtime::controls::{
    Point,
    batch::{Input as Touch, Pinch},
    wheel::Phase,
};

const SLOP: f64 = 3.;

fn open(source: &str, right_to_left: bool) -> Screen {
    let mut surface = square(200.);
    surface.right_to_left = right_to_left;
    surface.renders_frames = true;
    Screen::open(source, surface)
}

impl Screen {
    fn pinch(&mut self, point: Point, amount: f64, phase: Phase) {
        self.input(&[Touch::Pinch {
            kind: Pinch::Magnify,
            point,
            phase,
            amount,
        }]);
    }

    fn twist(&mut self, point: Point, degrees: f64, phase: Phase) {
        self.input(&[Touch::Pinch {
            kind: Pinch::Rotate,
            point,
            phase,
            amount: degrees,
        }]);
    }

    fn drag_down(&mut self, point: Point) {
        self.input(&[Touch::Hover { point, leave_local: None, content_changed: false }]);
        self.input(&[
            Touch::DragBegin { point },
            Touch::PressHandlerBegin { point, replacing: true },
            Touch::ClickPress { point, clicks: 1 },
        ]);
    }

    fn drag_move(&mut self, point: Point) {
        self.input(&[
            Touch::DragMove { point, threshold: SLOP, modifiers: 0 },
            Touch::MovePress { point, threshold: SLOP },
            Touch::Hover { point, leave_local: None, content_changed: false },
        ]);
    }

    fn drag_up(&mut self, point: Point) {
        self.input(&[
            Touch::DragEnd { point, threshold: SLOP, modifiers: 0 },
            Touch::PressHandlerEnd { point: Some(point) },
            Touch::Release { point, window_local: None, cancelled: false },
        ]);
    }
}

#[test]
fn a_pinch_stays_with_the_view_it_started_over() {
    let mut screen = open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onMagnify { emit("top", magnification, ended, x, y, cancelled) }
            Rect().frame(width: 200, height: 100).onMagnify { emit("bottom", magnification, ended) }
        }
        "#,
        false,
    );
    screen.pinch(at(20., 90.), 0., Phase::Began);
    screen.pinch(at(20., 120.), 0.5, Phase::Changed);
    screen.pinch(at(20., 120.), 0., Phase::Cancelled);
    screen.pinch(at(20., 120.), 0.5, Phase::Changed);
    assert_eq!(
        screen.take(),
        ["top 0 false 20 90 false", "top 0.5 false 20 120 false", "top 0 true 20 120 true"]
    );
}

#[test]
fn a_right_to_left_view_reports_the_logical_position_of_a_pinch() {
    let view = r#"Rect().frame(width: 200, height: 200).onMagnify { emit("pinch", x, y) }"#;
    let flips = ".flipsForRightToLeft()";
    let logical = ["pinch 180 90", "pinch 170 90"];
    let physical = ["pinch 20 90", "pinch 30 90"];
    for (source, expected) in [
        (view.to_string(), logical),
        (format!("{view}{flips}"), logical),
        (format!("ZStack {{ {view} }}{flips}"), logical),
        (format!(r#"{view}.layoutDirection(.leftToRight)"#), physical),
    ] {
        let mut screen = open(&source, true);
        screen.pinch(at(20., 90.), 0., Phase::Began);
        screen.pinch(at(30., 90.), 0.5, Phase::Changed);
        assert_eq!(screen.take(), expected, "{source}");
    }
}

#[test]
fn a_pinch_follows_the_dragged_view_until_the_pinch_ends() {
    let mut screen = open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onDrag { emit("drag", ended) }.onMagnify { emit("top", y, ended, cancelled) }
            Rect().frame(width: 200, height: 100).onMagnify { emit("bottom", ended) }
        }
        "#,
        false,
    );
    let away = at(20., 150.);
    screen.drag_down(at(20., 50.));
    screen.drag_move(away);
    screen.pinch(away, 0., Phase::Began);
    screen.drag_up(away);
    screen.pinch(away, 0.5, Phase::Changed);
    screen.pinch(away, 0., Phase::Cancelled);
    screen.pinch(away, 0.5, Phase::Changed);
    screen.pinch(away, 0., Phase::Began);
    screen.pinch(away, 0., Phase::Ended);
    assert_eq!(
        screen.take(),
        [
            "drag false",
            "top 150 false false",
            "drag true",
            "top 150 false false",
            "top 150 true true",
            "bottom false",
            "bottom true",
        ]
    );
}

#[test]
fn a_drag_cannot_take_a_new_pinch_when_it_becomes_busy_or_disabled() {
    for modifier in ["busy", "disabled"] {
        let mut screen = open(
            &format!(
                r#"
                state locked = false
                VStack(spacing: 0) {{
                    Rect().frame(width: 200, height: 100).onDrag {{ locked = true }}.onMagnify {{ emit("top") }}.{modifier}(locked)
                    Rect().frame(width: 200, height: 100).onMagnify {{ emit("bottom") }}
                }}
                "#
            ),
            false,
        );
        let away = at(20., 150.);
        screen.drag_down(at(20., 50.));
        screen.drag_move(away);
        screen.frame_at(0.1);
        screen.pinch(away, 0., Phase::Began);
        screen.pinch(away, 0., Phase::Ended);
        screen.drag_up(away);
        assert_eq!(screen.take(), ["bottom", "bottom"], "{modifier}");
    }
}

#[test]
fn a_control_above_takes_the_pinch_from_a_view_that_yields() {
    let mut screen = open(
        r#"ZStack { Rect().frame(width: 200, height: 200).onMagnify { emit("pinch") }.yieldsToControls(); Rect().frame(width: 60, height: 60).onTap { emit("tap") } }"#,
        false,
    );
    screen.pinch(at(100., 100.), 0., Phase::Began);
    assert_eq!(screen.take(), Vec::<String>::new());
    screen.pinch(at(10., 10.), 0., Phase::Began);
    assert_eq!(screen.take(), ["pinch"]);
}

#[test]
fn a_turn_reaches_the_deepest_view_that_turns_and_keeps_it() {
    let mut screen = open(
        r#"
        ZStack {
            Rect().frame(width: 200, height: 200).onRotate { emit("outer", degrees) }
            Rect().frame(width: 100, height: 100).onRotate { emit("inner", degrees, ended, x, y, cancelled) }
        }
        "#,
        false,
    );
    screen.twist(at(100., 100.), 0., Phase::Began);
    screen.twist(at(10., 10.), -7.5, Phase::Changed);
    screen.twist(at(100., 110.), 2., Phase::Ended);
    screen.twist(at(100., 110.), 2., Phase::Changed);
    assert_eq!(
        screen.take(),
        ["inner 0 false 50 50 false", "inner -7.5 false -40 -40 false", "inner 2 true 50 60 false"]
    );
}

#[test]
fn a_zoom_and_a_turn_together_each_reach_their_own_view() {
    let mut screen = open(
        r#"
        ZStack {
            Rect().frame(width: 200, height: 200).onRotate { emit("turn", degrees, ended, cancelled) }
            Rect().frame(width: 100, height: 100).onMagnify { emit("zoom", magnification, ended, cancelled) }
        }
        "#,
        false,
    );
    let p = at(100., 100.);
    for (zoom, turn, phase) in [(0., 0., Phase::Began), (0.5, 4., Phase::Changed), (0., 0., Phase::Cancelled)] {
        screen.pinch(p, zoom, phase);
        screen.twist(p, turn, phase);
    }
    assert_eq!(
        screen.take(),
        [
            "zoom 0 false false",
            "turn 0 false false",
            "zoom 0.5 false false",
            "turn 4 false false",
            "zoom 0 true true",
            "turn 0 true true",
        ]
    );
}

#[test]
fn a_disabled_view_gets_no_turn_and_a_control_above_takes_it() {
    let mut screen = open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onRotate { emit("off") }.disabled(true)
            ZStack { Rect().frame(width: 200, height: 100).onRotate { emit("turn") }.yieldsToControls(); Rect().frame(width: 40, height: 40).onTap { } }
        }
        "#,
        false,
    );
    for y in [50.0, 150.0] {
        screen.twist(at(100., y), 1., Phase::Began);
        screen.twist(at(100., y), 0., Phase::Ended);
    }
    assert_eq!(screen.take(), Vec::<String>::new());
    screen.twist(at(10., 150.), 0., Phase::Began);
    assert_eq!(screen.take(), ["turn"]);
}

#[test]
fn a_right_to_left_view_reports_the_logical_position_of_a_turn() {
    let mut screen = open(
        r#"Rect().frame(width: 200, height: 200).onRotate { emit("turn", degrees, x, y) }"#,
        true,
    );
    screen.twist(at(20., 90.), 3., Phase::Began);
    assert_eq!(screen.take(), ["turn 3 180 90"]);
}
