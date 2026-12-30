use crate::{desktop_input::{Host, Screen}, pointer::surface};
use loom_runtime::session::{Event, Input};

const WIDTH: f64 = 216.;
const SLIDERS: [&str; 2] = ["lineWidth: 3).linear([\"live\": false]).padding(h: 8)", "knob: 16)"];

fn open(slider: &str) -> Screen {
    let source = format!(
        r#"
        state position = 0
        state off = false
        state shown = true
        state gone = false
        VStack(alignment: .leading, spacing: 0) {{
            if shown {{ {slider}.frame(width: 216, height: 40)
                .onScrub {{ emit("scrub", phase, value == null ? "null" : value) }}
                .onChange {{ emit("change", newValue) }}
                .disabled(off) }}
            Rect().frame(width: 216, height: 20)
        }}"#
    );
    Screen::open(&source, surface(WIDTH, 60.))
}

fn on_knob_track(distance: f64) -> f64 {
    8. + distance
}

#[test]
fn a_hidden_bar_that_is_also_disabled_or_busy_reports_nothing() {
    for slider in SLIDERS {
        for is_disabled in [true, false] {
            let mut screen = open(&format!("Slider(position, min: 0, max: 100, {slider}.hidden(gone).busy(gone && !off)"));
            screen.down(on_knob_track(50.), 20.);
            let events = [("gone", true), ("off", is_disabled)].map(|(name, value)| Event::Set(screen.slot(name), Input::Bool(value)));
            screen.page.step(&events, &[], screen.surface, &mut Host).unwrap();
            screen.frame_at(1.);
            screen.take();
            screen.up(on_knob_track(100.), 20.);
            assert!(screen.events.is_empty(), "{is_disabled} {slider} {:?}", screen.events);
        }
    }
}
