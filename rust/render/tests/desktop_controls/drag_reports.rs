use crate::{
    desktop_input::{Screen, at},
    pointer::surface,
};
use loom_runtime::{
    controls::{
        batch::Input as Touch,
        input_keys::code,
        keyboard::{COMMAND, SHIFT},
        typing::Typed,
    },
    page::Surface,
};

const THRESHOLD: f64 = 3.;

fn drag(screen: &mut Screen, from: (f64, f64), to: (f64, f64)) -> Vec<String> {
    let (from, to) = (at(from.0, from.1), at(to.0, to.1));
    screen.input(&[Touch::DragBegin { point: from }]);
    screen.input(&[Touch::DragEnd {
        point: to,
        threshold: THRESHOLD,
        modifiers: 0,
    }]);
    screen.take()
}

#[test]
fn a_drag_is_told_in_the_reading_direction() {
    let source = r#"VStack { Rect().frame(width: 120, height: 40).onDrag { emit("drag", dx, dy, ended, x, y, began, modifiers) } }"#;
    for (right_to_left, moved) in [
        (true, "-10 10 false 100 5 true [shift]"),
        (false, "10 10 false 20 5 true [shift]"),
    ] {
        let mut screen = Screen::open(
            source,
            Surface {
                right_to_left,
                ..surface(200., 100.)
            },
        );
        let spot = |x: f64, y: f64| at(60. + x, 35. + y);
        let step = |dx, dy, modifiers| Touch::DragMove {
            point: spot(dx, dy),
            threshold: THRESHOLD,
            modifiers,
        };
        screen.now = 1.;
        screen.input(&[Touch::DragBegin {
            point: spot(0., 0.),
        }]);
        screen.input(&[step(1., 0., SHIFT)]);
        assert!(screen.take().is_empty());
        screen.now = 1.05;
        screen.input(&[step(10., 10., SHIFT)]);
        assert_eq!(screen.take(), [format!("drag {moved}")], "{right_to_left}");
        screen.input(&[Touch::DragEnd {
            point: spot(10., 10.),
            threshold: THRESHOLD,
            modifiers: 0,
        }]);
        let ended = moved
            .replace("false", "true")
            .replace("true [shift]", "false []");
        assert_eq!(screen.take(), [format!("drag {ended}")], "{right_to_left}");
    }
    let mut screen = Screen::open(source, surface(200., 100.));
    screen.input(&[Touch::DragBegin {
        point: at(60., 35.),
    }]);
    screen.input(&[Touch::DragMove {
        point: at(65., 39.),
        threshold: THRESHOLD,
        modifiers: 0,
    }]);
    assert_eq!(screen.take().len(), 1);
}

#[test]
fn a_drag_without_a_threshold_ends_after_any_movement() {
    let open = |threshold: &str| {
        let source = format!(
            "Rect().frame(width: 80, height: 40){threshold}.onDrag {{ emit(\"drag\", dx, ended) }}"
        );
        Screen::open(&source, surface(80., 40.))
    };
    assert!(drag(&mut open(".dragThreshold(0)"), (10., 10.), (10., 10.)).is_empty());
    assert!(drag(&mut open(""), (10., 10.), (10.5, 10.)).is_empty());
    assert_eq!(
        drag(&mut open(".dragThreshold(0)"), (10., 10.), (10.5, 10.)),
        ["drag 0.5 true"]
    );
}

#[test]
fn a_press_and_a_double_click_tell_their_place() {
    let source = r#"Rect().frame(width: 80, height: 40).onPress { emit("press", pressed, x, y) }.onDoubleTap { emit("double", x, y) }"#;
    let mut screen = Screen::open(source, surface(80., 40.));
    screen.input(&[Touch::PressHandlerBegin {
        point: at(4., 8.),
        replacing: true,
    }]);
    assert_eq!(screen.take(), ["press true 4 8"]);
    screen.input(&[Touch::PressHandlerEnd {
        point: Some(at(4., 8.)),
    }]);
    assert_eq!(screen.take(), ["press false 4 8"]);
    screen.input(&[Touch::DoubleTap {
        point: at(7., 9.),
        clicks: 2,
    }]);
    assert_eq!(screen.take(), ["double 7 9"]);
}

#[test]
fn the_selection_of_a_key_entry_comes_from_its_markers() {
    for (markers, selected) in [
        ("[1, 3]", Some("2.")),
        ("[3, 1]", Some("2.")),
        ("[-4, 99]", Some("12.5")),
        ("[7, 9]", None),
        ("[2]", None),
        ("[2, \"x\"]", None),
        ("[\"x\", 2]", None),
        ("nil", None),
        ("[]", None),
        ("3", None),
    ] {
        let source = format!(
            "KeyEntry(text: \"12.5\", selection: {markers}).frame(width: 80, height: 40).onChange {{ }}"
        );
        let mut screen = Screen::open(&source, surface(80., 40.));
        screen.tap(10., 10.);
        let copied = screen
            .outcome(Typed::Key {
                code: code("c").unwrap_or(0),
                letter: Some("c"),
                flags: COMMAND,
            })
            .copied;
        assert_eq!(copied.as_deref(), selected, "{markers}");
    }
}
