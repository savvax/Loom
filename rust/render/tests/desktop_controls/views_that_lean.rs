use crate::{
    desktop_input::{Screen, at},
    pointer::surface,
};
use loom_runtime::{controls::{Point, batch::Input as Touch}, session::Input};

const CENTER: Point = Point { x: 60., y: 42. };
const CORNER: Point = Point { x: 85., y: 58. };

fn card(face: &str, tile: &str) -> Screen {
    let source = format!(r#"
        state off = false
        state shown = false
        ZStack(alignment: .topLeading) {{
            ZStack(alignment: .topLeading) {{ {face} }}.frame(width: 100, height: 64){tile}.id("tile")
        }}.padding(10)
    "#);
    Screen::open(&source, surface(120., 84.))
}

fn point(view: &mut Screen, point: Point) {
    view.changes_after(Touch::Hover { point, leave_local: None, content_changed: false });
}

fn target(view: &Screen) -> [f64; 3] {
    view.page.snapshot().unwrap().layout.pointer_target(view.element("face")).unwrap()
}

fn runs(view: &Screen) -> bool {
    view.page.snapshot().unwrap().moves_on
}

const FACE: &str = "Rect().frame(width: 100, height: 64).background(.accent)";

#[test]
fn a_view_rests_while_its_reference_is_disabled() {
    for (face, tile) in [
        (format!("{FACE}.pointerTransform(reference: \"tile\", returnSpring: 0).id(\"face\")"), ".disabled(off)"),
        (format!("{FACE}.pointerTransform(reference: \"face\", returnSpring: 0).disabled(off).id(\"face\")"), ""),
        (format!("{FACE}.pointerTransform(returnSpring: 0).disabled(off).id(\"face\")"), ""),
    ] {
        let mut view = card(&face, tile);
        point(&mut view, CENTER);
        assert_eq!(target(&view), [0., 0., 1.], "{face}");
        view.set("off", Input::Bool(true));
        assert_eq!(target(&view), [0.; 3], "{face}");
        point(&mut view, CORNER);
        assert_eq!(target(&view), [0.; 3], "{face}");
        assert!(!runs(&view), "{face}");
        view.set("off", Input::Bool(false));
        assert_eq!(target(&view), [0.5, 0.5, 1.], "{face}");
        assert!(runs(&view), "{face}");
    }
}

#[test]
fn a_view_that_appears_under_a_resting_pointer_leans_at_once() {
    for reference in ["reference: \"tile\"", "reference: \"face\"", "pitch: 1"] {
        let mut view = card(&format!("if shown {{ {FACE}.pointerTransform({reference}).id(\"face\") }}"), "");
        point(&mut view, at(20., 20.));
        point(&mut view, CORNER);
        assert!(!runs(&view));
        for _ in 0..2 {
            view.set("shown", Input::Bool(true));
            assert_eq!(target(&view), [0.5, 0.5, 1.], "{reference}");
            assert!(runs(&view), "{reference}");
            view.set("shown", Input::Bool(false));
            assert!(!runs(&view), "{reference}");
        }
    }
}
