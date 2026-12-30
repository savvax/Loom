use crate::{desktop_input::Screen, pointer::surface};
use loom_runtime::session::Input;

const WAYS: [&str; 4] = ["removed", "removed parent", "hidden", "hidden parent"];
const CONTROLS: [&str; 8] = [
    "Slider(0, min: 0, max: 100).frame(width: 200, height: 100)",
    "Slider(0, min: 0, max: 100, knob: 16).frame(width: 200, height: 100)",
    "Slider(0, min: 0, max: 100, lineWidth: 3).linear([:]).frame(width: 200, height: 100)",
    r#"Slider(0, min: 0, max: 100, lineWidth: 3).linear(["live": false]).frame(width: 200, height: 100).onScrub { if phase == "move" { emit("move") } }"#,
    "Slider(50, min: 0, max: 100, vertical: true).frame(width: 30, height: 100)",
    r#"StepSlider(value: 0, steps: ["A", "B", "C"]).padding(h: 14, v: 12).frame(width: 200, height: 70)"#,
    r##"ColorPicker(color: "#2481cc").frame(width: 200, height: 100)"##,
    "ChartPreview(type: .line, series: series, x: days, range: [0.0, 0.4]).frame(width: 200, height: 100)",
];

fn open(control: &str) -> Screen {
    let source = format!(
        r#"
        state gone = ""
        state days = [1704067200.0, 1704153600.0, 1704240000.0]
        state series = [["id": "a", "name": "A", "values": [1.0, 3.0, 2.0]]]
        VStack(spacing: 0, alignment: .leading) {{
            if gone != "removed parent" {{
                HStack(spacing: 0) {{
                    if gone != "removed" {{ {control}.onChange {{ emit("change") }}.hidden(gone == "hidden").disabled(gone == "disabled") }}
                }}.hidden(gone == "hidden parent").busy(gone == "busy")
            }}
        }}"#
    );
    Screen::open(&source, surface(200., 100.))
}

impl Screen {
    fn vanish(&mut self, gone: &str, time: f64) {
        self.set("gone", Input::Text(gone));
        self.frame_at(time);
        self.take();
    }
}

fn drag(control: &str, gone: &str) -> Vec<String> {
    let mut screen = open(control);
    let is_vertical = control.contains("vertical");
    let (start, end) = if is_vertical { ((15., 10.), (15., 12.)) } else { ((15., 47.), (185., 20.)) };
    screen.down(start.0, start.1);
    screen.vanish(gone, 0.1);
    screen.drag_to(end.0, end.1);
    screen.up(end.0, end.1);
    screen.frame_at(1.);
    screen.take()
}

#[test]
fn a_drag_of_a_control_that_disappeared_changes_nothing() {
    for control in CONTROLS {
        assert!(!drag(control, "").is_empty(), "{control}");
        for gone in WAYS {
            assert!(drag(control, gone).is_empty(), "{gone} {control}");
        }
    }
}

#[test]
fn a_drag_of_a_disabled_or_busy_control_changes_nothing() {
    for control in CONTROLS {
        for gone in ["disabled", "busy"] {
            assert!(drag(control, gone).is_empty(), "{gone} {control}");
        }
    }
}

#[test]
fn a_drag_goes_on_when_the_slider_is_no_longer_busy() {
    let mut screen = open(CONTROLS[0]);
    screen.down(15., 47.);
    for (time, gone, changes) in [(0.1, "busy", 0), (0.2, "", 1)] {
        screen.vanish(gone, time);
        screen.drag_to(100. + time * 100., 47.);
        assert_eq!(screen.take(), vec!["change"; changes], "{gone}");
    }
}
