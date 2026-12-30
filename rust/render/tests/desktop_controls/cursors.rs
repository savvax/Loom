use crate::{desktop_input::{Screen, near}, pointer::surface};
use loom_runtime::{controls::{Point, hover::CursorName}, session::Input};

fn open(source: &str) -> Screen {
    let mut screen = Screen::open(source, surface(200., 200.));
    screen.page.set_keeps_hovered(true);
    screen.page.set_looks_again(true);
    screen
}

impl Screen {
    fn hides(&mut self, name: &str, hidden: bool, time: f64) {
        self.set(name, Input::Bool(hidden));
        self.frame_at(time);
    }

    fn shape(&mut self, x: f64, y: f64) -> String {
        self.now += 1.;
        self.move_to(x, y);
        self.frame_at(self.now);
        let shape = self.page.cursor_at(Point { x, y }, false).unwrap();
        shape.unwrap_or(CursorName::Arrow.as_str()).to_owned()
    }

    fn lit(&self) -> Vec<f64> {
        self.fills().iter().filter(|(_, color)| near(color[0], 1., 0.001) && color[1] < 0.5).map(|(shell, _)| shell.frame.y).collect()
    }
}

#[test]
fn leaving_the_window_reports_the_last_point() {
    let mut screen = open(r#"Rect().frame(width: 100, height: 100).margin(leading: 10, top: 20).onHover { emit("hover", hovering, x, y) }"#);
    screen.move_to(15., 25.);
    screen.move_to(30., 50.);
    screen.exit();
    assert_eq!(screen.events, ["hover true 5 5", "hover true 20 30", "hover false 20 30"]);
}

#[test]
fn a_press_and_a_repaint_do_not_repeat_the_same_point() {
    let mut screen = open(
        r#"
        state wide = 60
        Rect().frame(width: 100, height: 100).onHover { emit("hover", hovering, x, y) }.onTap { wide = 80 }"#,
    );
    screen.move_to(15., 25.);
    screen.press_here(15., 25., 1);
    screen.up(15., 25.);
    screen.look_again(15., 25.);
    assert_eq!(screen.events, ["hover true 15 25"]);
    screen.look_again(16., 25.);
    assert_eq!(screen.events, ["hover true 15 25", "hover true 16 25"]);
}

#[test]
fn moving_off_a_view_reports_the_point_in_that_view() {
    let mut screen = open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 40)
            HStack(spacing: 0) {
                Rect().frame(width: 100, height: 160).onHover { emit("left", hovering, x, y) }
                Rect().frame(width: 100, height: 160).onHover { emit("right", hovering, x, y) }
            }
        }"#,
    );
    for (x, y) in [(90., 50.), (120., 60.), (130., 10.)] {
        screen.move_to(x, y);
    }
    assert_eq!(screen.events, ["left true 90 10", "left false 120 20", "right true 20 20", "right false 30 -30"]);
}

#[test]
fn a_removed_view_reports_the_last_point_it_saw() {
    let mut screen = open(
        r#"
        state shown = true
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 40)
            VStack(spacing: 0) {
                if shown { Rect().frame(width: 200, height: 160).onHover { emit("hover", hovering, x, y) } }
            }
        }"#,
    );
    screen.move_to(20., 70.);
    screen.hides("shown", false, 1.);
    screen.move_to(25., 80.);
    assert_eq!(screen.events, ["hover true 20 30", "hover false 20 30"]);
}

#[test]
fn removing_a_hovered_subtree_exits_at_the_last_local_point() {
    let mut screen = open(
        r#"
        state shown = true
        ZStack(alignment: .topLeading) {
            if shown {
                ZStack(alignment: .topLeading) {
                    Rect().frame(width: 50, height: 50).offset(x: 10, y: 15)
                        .onHover { emit("pad", hovering, x, y) }.id("pad")
                }.frame(width: 80, height: 80).offset(x: 30, y: 35)
            }
        }.fillWidth().fillHeight()"#,
    );
    screen.move_to(60., 80.);
    screen.hides("shown", false, 1.);
    screen.look_again(60., 80.);
    assert!(screen.page.named_instance("pad").is_none());
    assert_eq!(screen.events, ["pad true 20 30", "pad false 20 30"]);
    screen.exit();
    assert_eq!(screen.events.len(), 2);
}

#[test]
fn hiding_an_ancestor_exits_only_once() {
    let mut screen = open(
        r#"
        state gone = false
        VStack {
            Rect().frame(width: 200, height: 200).onHover { emit("pad", hovering, x, y) }
        }.hidden(gone)"#,
    );
    screen.move_to(20., 30.);
    for time in [1., 2.] {
        screen.hides("gone", true, time);
        screen.look_again(20., 30.);
    }
    assert_eq!(screen.events, ["pad true 20 30", "pad false 20 30"]);
}

#[test]
fn the_steps_of_a_slider_show_a_hand() {
    let steps = |modifier: &str| {
        open(&format!(
            "state size = 0\nVStack(alignment: .leading, spacing: 0) {{ StepSlider(value: size, steps: [\"S\", \"M\", \"L\"]).frame(width: 200, height: 60).id(\"steps\"){modifier}.onChange {{ size = newValue }}; Spacer() }}.frame(width: 200, height: 200)"
        ))
    };
    let mut screen = steps("");
    assert_eq!([100., 150.].map(|x| screen.shape(x, 52.)), ["pointingHand", "arrow"]);
    let mut screen = steps(".disabled(true)");
    assert_eq!(screen.shape(100., 52.), "arrow");
}

#[test]
fn a_busy_view_shows_no_shape_of_its_own() {
    let mut screen = open("state busy = false\nRect().frame(width: 200, height: 200).cursor(\"crosshair\").busy(busy)");
    assert_eq!(screen.shape(20., 20.), "crosshair");
    screen.set("busy", Input::Bool(true));
    assert_eq!(screen.shape(21., 20.), "arrow");
}

#[test]
fn a_seek_bar_disabled_under_the_pointer_reports_that_it_ended() {
    let mut screen = open(
        r#"
        state off = false
        VStack(spacing: 0) {
            Slider(0, min: 0, max: 100, lineWidth: 3).frame(width: 200, height: 40).onScrub { emit("scrub", phase, value == null ? "null" : value) }.disabled(off)
            Rect().frame(width: 200, height: 160)
        }"#,
    );
    screen.move_to(50., 20.);
    screen.hides("off", true, 1.);
    screen.move_to(60., 20.);
    screen.move_to(60., 120.);
    assert_eq!(screen.events, ["scrub hover 25", "scrub hover null"]);
}

#[test]
fn a_drag_that_presses_no_view_lights_up_no_other() {
    let mut screen = open(
        r##"
        state gone = false
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 40)
            for name in gone ? ["b"] : ["a", "b"] key name { Rect().frame(width: 200, height: 40).id(name).hoverColor("#ff0000").onTap {} }
            Rect().frame(width: 200, height: 80)
        }"##,
    );
    screen.page.set_scene_only(true);
    screen.surface.resources += 1;
    let lit = |screen: &mut Screen, time| {
        screen.frame_at(time);
        screen.lit()
    };
    screen.down(20., 20.);
    screen.drag_to(20., 60.);
    assert!(lit(&mut screen, 1.).is_empty());
    screen.up(20., 60.);
    screen.move_to(21., 60.);
    assert_eq!(lit(&mut screen, 2.), [40.]);
    screen.down(20., 60.);
    screen.drag_to(20., 100.);
    assert_eq!(lit(&mut screen, 3.), [80.]);
    screen.down(20., 20.);
    screen.drag_to(20., 60.);
    assert!(lit(&mut screen, 4.).is_empty());
    screen.set("gone", Input::Bool(true));
    for time in [5., 6., 7.] {
        assert!(lit(&mut screen, time).is_empty());
    }
    screen.up(20., 60.);
    assert_eq!(lit(&mut screen, 8.), [60.]);
}

#[test]
fn busy_fields_and_chart_previews_keep_the_arrow_cursor() {
    let mut field = open(
        r#"
        state wait = false
        state text = ""
        VStack(spacing: 0) { TextField("Name", text: $text).id("field").frame(width: 200, height: 40).busy(wait) }"#,
    );
    let place = field.place("field");
    let (x, y) = (place.x + 50., place.y + 20.);
    assert_eq!(field.shape(x, y), "iBeam");
    field.set("wait", Input::Bool(true));
    assert_eq!(field.shape(x, y), "arrow");
    let mut chart = open(
        r##"
        state wait = false
        state days = [1704067200.0, 1704153600.0, 1704240000.0, 1704326400.0]
        state series = [["id": "y0", "name": "Joined", "color": "#34C759", "values": [10.0, 50.0, 20.0, 30.0]]]
        state range = [0.2, 0.8]
        state visible = ["y0"]
        VStack(spacing: 0) { ChartPreview(type: .line, series: series, x: days, range: $range, visible: $visible).id("chart").frame(width: 200, height: 48).busy(wait) }"##,
    );
    let place = chart.place("chart");
    let y = place.y + place.height / 2.;
    let edge = place.x + 16. + (place.width - 32.) * 0.2;
    assert_eq!(chart.shape(edge, y), "resizeLeftRight");
    chart.set("wait", Input::Bool(true));
    assert_eq!(chart.shape(edge, y), "arrow");
}

#[test]
fn a_button_shows_the_hand_only_when_the_app_asks_for_it() {
    let row = r#"Rect().frame(width: 200, height: 100).onTap { emit("tap") }"#;
    let kind = |view: &str, asks: bool, y: f64| {
        let source = format!("VStack(spacing: 0) {{ {view}; Rect().frame(width: 200, height: 100) }}");
        let mut screen = open(&source);
        screen.move_to(20., y);
        screen.frame_at(1.);
        screen.page.cursor_at(Point { x: 20., y }, asks).unwrap().map_or(CursorName::Arrow, |name| CursorName::parse(name).unwrap()).as_str()
    };
    let cross = r#"Rect().frame(width: 200, height: 100).cursor("crosshair")"#;
    assert_eq!(kind(row, false, 20.), "arrow");
    assert_eq!(kind(&format!(r#"{row}.cursor("pointer")"#), false, 20.), "pointingHand");
    for (view, y, shape) in [
        (row.to_owned(), 20., "pointingHand"),
        (row.to_owned(), 150., "arrow"),
        (r#"Button { Text("Title") }.frame(width: 200, height: 100).onTap {}"#.to_owned(), 20., "pointingHand"),
        (format!("{row}.disabled(true)"), 20., "arrow"),
        (format!(r#"{row}.accessibility("Row", role: "none")"#), 20., "arrow"),
        (format!(r#"{row}.cursor("crosshair")"#), 20., "crosshair"),
        (format!("ZStack {{ {cross}; {row} }}"), 20., "pointingHand"),
        (format!("ZStack {{ {row}; {cross} }}"), 20., "crosshair"),
    ] {
        assert_eq!(kind(&view, true, y), shape, "{view} {y}");
    }
}
