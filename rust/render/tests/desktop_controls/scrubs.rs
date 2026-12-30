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

impl Screen {
    fn scrubbed(&mut self) -> Vec<String> {
        self.take().into_iter().map(|event| event.trim_start_matches("scrub ").to_owned()).collect()
    }

    fn set_and_wait(&mut self, name: &str, value: bool) {
        self.set(name, Input::Bool(value));
        self.frame_at(1.);
        self.take();
    }
}

fn on_bar(percent: f64) -> f64 {
    WIDTH * percent / 100.
}

fn on_knob_track(distance: f64) -> f64 {
    8. + distance
}

#[test]
fn a_bar_that_is_not_live_changes_the_value_on_release() {
    let mut screen = open(r#"Slider(position, min: 0, max: 100, lineWidth: 3).linear(["live": false])"#);
    screen.down(on_bar(25.), 20.);
    assert_eq!(screen.scrubbed(), ["hover 25", "start null", "move null"]);
    screen.drag_to(on_bar(50.), 20.);
    screen.drag_to(on_bar(75.), 300.);
    assert_eq!(screen.scrubbed(), ["hover 50", "move 50", "hover 75", "move 75"]);
    screen.up(on_bar(75.), 300.);
    assert_eq!(screen.scrubbed(), ["end null", "change 75", "move null"]);
}

#[test]
fn a_live_bar_changes_the_value_while_it_is_dragged() {
    let mut screen = open("Slider(position, min: 0, max: 100, lineWidth: 3).linear([:])");
    screen.down(on_bar(25.), 20.);
    screen.drag_to(on_bar(50.), 20.);
    screen.up(on_bar(50.), 20.);
    assert_eq!(screen.scrubbed(), ["hover 25", "start null", "hover 50", "change 50", "end null", "change 50", "move null"]);
}

#[test]
fn the_control_width_option_changes_scrub_values_but_not_the_progress() {
    for uses_control_width in [false, true] {
        for live in [false, true] {
            let option = if uses_control_width { r#", "scrubUsesControlWidth": true"# } else { "" };
            let mut screen = open(&format!(
                r#"Slider(position, min: 0, max: 100, lineWidth: 3).linear(["live": {live}{option}]).padding(h: 8)"#
            ));
            screen.move_to(on_knob_track(46.), 20.);
            assert_eq!(screen.scrubbed(), [if uses_control_width { "hover 25" } else { "hover 23" }]);
            screen.down(on_knob_track(46.), 20.);
            screen.take();

            let progress = 47.25 / 200.;
            let preview = 100. * if uses_control_width { 55.25 / WIDTH } else { progress };
            screen.drag_to(on_knob_track(47.25), 20.);
            let told = if live { format!("change {}", progress * 100.) } else { format!("move {preview}") };
            assert_eq!(screen.scrubbed(), [format!("hover {preview}"), told]);

            screen.up(on_knob_track(47.25), 20.);
            assert_eq!(screen.scrubbed(), ["end null".to_owned(), format!("change {}", progress * 100.), "move null".to_owned()]);
        }
    }
}

#[test]
fn a_track_slider_without_linear_options_ends_before_its_last_change() {
    let mut screen = open("Slider(position, min: 0, max: 100, lineWidth: 3)");
    screen.click(on_bar(25.), 20.);
    assert_eq!(screen.scrubbed(), ["hover 25", "start null", "end null", "change 25"]);
}

#[test]
fn a_scrubber_starts_before_and_ends_after_its_changes() {
    let mut screen = open("Slider(position, min: 0, max: 100, knob: 16)");
    screen.down(on_knob_track(50.), 20.);
    screen.drag_to(on_knob_track(100.), 20.);
    screen.up(on_knob_track(100.), 20.);
    assert_eq!(screen.scrubbed(), ["hover 25", "start null", "change 25", "change 50", "change 50", "end null"]);
}

#[test]
fn hovering_follows_the_pointer_and_leaves_once() {
    let mut screen = open("Slider(position, min: 0, max: 100, lineWidth: 3)");
    for (x, y) in [(on_bar(25.), 20.), (on_bar(25.), 30.), (on_bar(50.), 20.), (108., 50.), (98., 50.)] {
        screen.move_to(x, y);
    }
    assert_eq!(screen.scrubbed(), ["hover 25", "hover 50", "hover null"]);
    screen.move_to(on_bar(25.), 20.);
    screen.exit();
    assert_eq!(screen.scrubbed(), ["hover 25", "hover null"]);
}

#[test]
fn a_bar_disabled_during_a_drag_only_ends() {
    for slider in SLIDERS {
        let mut screen = open(&format!("Slider(position, min: 0, max: 100, {slider}"));
        screen.down(on_knob_track(50.), 20.);
        screen.set_and_wait("off", true);
        screen.up(on_knob_track(100.), 20.);
        assert_eq!(screen.scrubbed(), ["end null"], "{slider}");
    }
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
            assert_eq!(screen.scrubbed(), Vec::<String>::new(), "{is_disabled} {slider}");
        }
    }
}

#[test]
fn a_bar_removed_during_a_drag_reports_nothing() {
    let mut screen = open("Slider(position, min: 0, max: 100, lineWidth: 3)");
    screen.down(on_knob_track(50.), 20.);
    screen.set_and_wait("shown", false);
    screen.up(on_knob_track(100.), 20.);
    assert!(screen.scrubbed().is_empty());
}
