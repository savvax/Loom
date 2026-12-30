use crate::{
    desktop_input::{Screen, near},
    picture::Picture,
    pointer::surface,
};
use loom_runtime::{
    display::{Grid, Step},
    model::{Frame, Value},
    page::Surface,
};

fn shot(parts: &str) -> Picture {
    let source = format!("ZStack(alignment: .topLeading) {{ {parts} }}.frame(width: 120, height: 20).margin(10)");
    Screen::open(&source, surface(140., 40.)).picture()
}

fn track(color: &str, width: i32) -> String {
    format!("Rect().background({color}).cornerRadius(2).frame(width: {width}, height: 4).offset(x: 0, y: 8)")
}

#[test]
fn a_plain_slider_has_a_round_knob_as_tall_as_the_view() {
    let knob = "Circle().background(\"#ffffff\").frame(width: 20, height: 20).shadow(color: \"#000000\", opacity: 0.25, radius: 2, x: 0, y: 1).offset(x: 50, y: 0)";
    let drawn = shot(&format!("{}; {}; {knob}", track(".blue", 120), track(".red", 60)));
    let slider = |value: &str| shot(&format!("Slider({value}).background(.blue).frame(width: 120, height: 20)"));
    assert_eq!(slider("0.5).tint(.red"), drawn);
    assert_eq!(slider("0.5).foreground(.red"), drawn);
    assert_ne!(slider("0.6).tint(.red"), drawn);
}

#[test]
fn a_track_slider_has_a_flat_knob_with_a_ring() {
    let knob = "Circle().background(.black).frame(width: 20, height: 20).offset(x: 50, y: 0); Circle().background(.green).frame(width: 18, height: 18).offset(x: 51, y: 1)";
    let slider = "Slider(0.5, lineWidth: 4).tint(.red).background(.blue).foreground(.green).borderColor(.black).frame(width: 120, height: 20)";
    let filled = "ZStack(alignment: .topLeading) { Rect().background(.red).cornerRadius(2).frame(width: 60, height: 4) }.frame(width: 120, height: 4).cornerRadius(2).clip().offset(x: 0, y: 8)";
    assert_eq!(shot(slider), shot(&format!("{}; {filled}; {knob}", track(".blue", 120))));
}

#[test]
fn a_click_on_a_padded_slider_follows_its_track() {
    for (option, track) in [("", 200.), (", knob: 20", 180.), (", lineWidth: 3", 200.)] {
        for right_to_left in [false, true] {
            let (padding, inset) = if right_to_left { ("h: 25", 25.) } else { ("leading: 40, trailing: 10", 40.) };
            let source = format!("state v = 50.0\nSlider(value: $v, min: 0, max: 100{option}).padding({padding}).frame(width: 250, height: 22)");
            let mut screen = Screen::open(&source, Surface { right_to_left, ..surface(250., 22.) });
            let start = inset + (200. - track) / 2. + track / 4.;
            screen.click(if right_to_left { 250. - start } else { start }, 11.);
            let Value::Double(value) = screen.value("v") else { panic!("{:?}", screen.value("v")) };
            assert!(near(value, 25., 0.5), "{option} {right_to_left}: {value}");
        }
    }
}

fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame { x, y, width, height }
}

fn drawn(control: &str, width: f64, height: f64, scale: f64) -> Vec<Frame> {
    let grid = Grid { factor: 1., backing: scale };
    let source = format!("VStack(spacing: 0) {{ {control}.frame(width: {width:?}, height: {height:?}) }}");
    let screen = Screen::open(&source, Surface { grid, ..surface(width, height) });
    screen.fills().into_iter().map(|(shell, _)| shell.frame).collect()
}

#[test]
fn the_knob_of_a_plain_slider_stays_inside_the_view() {
    let shown = |fraction: f64| drawn(&format!("Slider({fraction:?})"), 200., 22., 1.);
    assert_eq!(shown(0.5), [frame(0., 9., 200., 4.), frame(0., 9., 100., 4.), frame(89., 0., 22., 22.)]);
    let knobs = [0., 0.05, 0.95, 1.].map(|fraction| shown(fraction).last().unwrap().x);
    assert_eq!(knobs, [0., 0., 178., 178.]);
}

#[test]
fn a_progress_bar_is_as_tall_as_the_view_and_has_no_knob() {
    assert_eq!(drawn("ProgressBar(0.25)", 200., 6., 1.), [frame(0., 0., 200., 6.), frame(0., 0., 50., 6.)]);
}

#[test]
fn a_track_slider_ends_on_a_pixel() {
    for (scale, y, width) in [(1., 8., 33.), (2., 8.5, 33.5), (3., 8. + 1. / 3., 33. + 1. / 3.)] {
        let shown = drawn("Slider(0.335, lineWidth: 3)", 100., 20., scale);
        let expected = [frame(0., y, 100., 3.), frame(0., y, width, 3.), frame(width - 10., 0., 20., 20.)];
        assert_eq!(shown[..3], expected, "{scale}");
    }
}

#[test]
fn a_small_knob_moves_between_the_ends_of_its_track() {
    let shown = |value: f64, origin: &str| drawn(&format!("Slider({value:?}, knob: 17){origin}"), 200., 24., 1.);
    let tick = frame(98., 6., 4., 12.);
    for (value, x, width) in [(0.25, 54.25, 45.75), (0.5, 100., 0.), (0.75, 100., 45.75)] {
        let knob = frame(value * 183., 3., 17., 17.);
        assert_eq!(shown(value, ".origin(0.5)"), [frame(8.5, 11., 183., 2.), frame(x, 11., width, 2.), tick, knob]);
    }
    assert_eq!(shown(0.25, ".origin(0.5)")[3], frame(45.75, 3., 17., 17.));
    assert_eq!(shown(0.5, ""), [frame(8.5, 11., 183., 2.), frame(8.5, 11., 91.5, 2.), frame(91.5, 3., 17., 17.)]);
    assert_eq!(drawn("Slider(1.0, knob: 30)", 20., 20., 1.)[0].width, 1.);
}

#[test]
fn a_click_on_the_middle_of_the_knob_keeps_the_value() {
    for value in [0., 0.3, 0.5, 1.] {
        for (option, width) in [(", knob: 16", 216.), ("", 200.)] {
            let source = format!("state v = {value:?}\nSlider(value: $v{option}).frame(width: {width:?}, height: 20)");
            let mut screen = Screen::open(&source, surface(width, 20.));
            let fills = screen.fills();
            let x = if option.is_empty() { value * width } else { fills.last().unwrap().0.frame.x + 8. };
            screen.click(x.min(width - 1e-10), 10.);
            let Value::Double(kept) = screen.value("v") else { panic!("{:?}", screen.value("v")) };
            assert!(near(kept, value, 1e-9), "{option} {value}: {kept}");
        }
    }
}

#[test]
fn a_value_needs_a_range() {
    let filled = |value: f64, min: f64, max: f64| {
        let shown = drawn(&format!("ProgressBar({value:?}, min: {min:?}, max: {max:?})"), 200., 6., 1.);
        shown.get(1).map_or(0., |fill| fill.width / 200.)
    };
    assert_eq!(filled(30., -10., 90.), 0.4);
    assert_eq!([-20., 100.].map(|value| filled(value, -10., 90.)), [0., 1.]);
    assert_eq!([(5., 5.), (9., 1.)].map(|(min, max)| filled(5., min, max)), [0., 0.]);
}

#[test]
fn the_form_follows_the_options_of_the_slider() {
    let sizes = |options: &str| {
        let shown = drawn(&format!("Slider(0.5{options})"), 200., 22., 1.);
        (shown[0].height, shown[2].height)
    };
    assert_eq!(sizes(""), (4., 22.));
    assert_eq!(sizes(", knob: 17"), (2., 17.));
    assert_eq!(sizes(", lineWidth: 3"), (3., 22.));
    assert_eq!(sizes(", lineWidth: 3, knob: 17"), (3., 22.));
    assert_eq!(drawn("Slider(0.5, lineWidth: -2)", 200., 22., 1.), [frame(89., 0., 22., 22.), frame(90., 1., 20., 20.)]);
}

#[test]
fn a_vertical_slider_takes_its_ring_from_the_value() {
    let hex = |rgb: u32| [16, 8, 0].map(|shift| f64::from(rgb >> shift & 255) / 255.);
    for (value, ring) in [(0, 0x445566), (50, 0x778899)] {
        let source = format!(
            r##"VStack {{ Slider({value}, min: 0, max: 100, vertical: true).tint("#112233").offTint("#445566").borderColor("#778899").foreground("#aabbcc").frame(width: 20, height: 100) }}"##
        );
        let screen = Screen::open(&source, surface(20., 100.));
        let shown = screen.page.snapshot().unwrap();
        let mut rings = shown.display.drawing().unwrap().commands.iter().filter_map(|command| match &command.step {
            Step::Border { stroke, .. } => Some(stroke.color),
            _ => None,
        });
        assert_eq!(rings.next().unwrap()[..3], hex(ring), "{value}");
        assert_eq!(screen.fills().last().unwrap().1[..3], hex(0xaabbcc));
    }
    let screen = Screen::open(r##"VStack { Slider(0.5, lineWidth: 3).foreground("#aabbcc").frame(width: 200, height: 22) }"##, surface(200., 22.));
    assert_eq!(screen.fills().last().unwrap().1[..3], hex(0xaabbcc));
}

#[test]
fn every_form_of_slider_reports_its_drag_in_its_own_way() {
    let heard = |options: &str, modifiers: &str, size: (f64, f64), from: (f64, f64), to: (f64, f64)| {
        let source = format!(
            "state v = 0\nVStack {{ Slider(v, min: 0, max: 100{options}){modifiers}.frame(width: {:?}, height: {:?}).onScrub {{ emit(\"scrub\", phase, value) }}.onChange {{ v = newValue; emit(\"set\", newValue) }} }}",
            size.0, size.1
        );
        let mut screen = Screen::open(&source, surface(size.0, size.1));
        screen.down(from.0, from.1);
        screen.drag_to(to.0, to.1);
        let mut events = screen.take();
        events.push("up".into());
        screen.up(to.0, to.1);
        events.extend(screen.take());
        events.retain(|event| !event.starts_with("scrub hover"));
        events
    };
    let (wide, end) = ((200., 80.), (50., 40.));
    assert_eq!(heard("", "", wide, (0., 40.), end), ["set 0", "set 25", "up"]);
    let knob = heard(", knob: 16", "", (216., 80.), (8., 40.), (58., 40.));
    assert_eq!(knob, ["scrub start ", "set 0", "set 25", "up", "set 25", "scrub end "]);
    assert_eq!(heard(", lineWidth: 3", "", wide, (0., 40.), end), ["scrub start ", "set 25", "up", "scrub end ", "set 25"]);
    let linear = |live: bool| {
        let modifiers = format!(".linear([\"live\": {live}, \"scrubUsesControlWidth\": true]).padding(h: 8)");
        heard(", lineWidth: 3", &modifiers, (216., 80.), (8., 40.), (54., 40.))
    };
    assert_eq!(linear(false), ["scrub start ", "scrub move ", "scrub move 25", "up", "scrub end ", "set 23", "scrub move "]);
    assert_eq!(linear(true), ["scrub start ", "set 23", "up", "scrub end ", "set 23", "scrub move "]);
    let vertical = heard(", vertical: true", "", (20., 80.), (10., 40.), (10., 20.));
    assert_eq!(vertical, ["up".to_owned(), format!("set {}", 50. / 60. * 100.)]);
    assert_eq!(heard(", lineWidth: 3", ".linear([\"live\": false]).disabled(true)", wide, (0., 40.), end), ["up"]);
}
