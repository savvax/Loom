#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Screen, at, near};
use loom_runtime::{
    controls::batch::Input as Touch, layout::box_model::Size, page::Surface, session::Input,
};

const PAGE: f64 = 76.;
const END: f64 = 4900.;

const LONG: &str = r#"VStack { ScrollView { List(spacing: 0) { for row in range(100) key row { Rect().frame(width: 200, height: 50).onTap { emit("row", row) } } } }.id("list").frame(width: 200, height: 100) }"#;

fn open(source: &str) -> Screen {
    let viewport = Size {
        width: 200.,
        height: 100.,
    };
    Screen::open(
        source,
        Surface {
            viewport,
            ..Surface::default()
        },
    )
}

fn long_list() -> Screen {
    let mut screen = open(LONG);
    screen.wait(1.);
    screen
}

impl Screen {
    fn wait(&mut self, seconds: f64) {
        self.now += seconds;
        self.frame();
    }

    fn settle_keys(&mut self) {
        self.wait(1.);
        self.wait(1.);
    }

    fn turn_page(&mut self, key: &str, seconds: f64) {
        self.now += seconds;
        self.input(&[Touch::Key(key)]);
        self.frame();
    }

    fn y_of(&self, id: &str) -> f64 {
        let shown = self.page.snapshot().unwrap();
        let mut instances = 0..shown.session.instances().len() as u32;
        let is_named = |&at: &u32| shown.layout.instance_has_id(shown.session, at, id).unwrap();
        let element = shown
            .layout
            .element(instances.find(is_named).unwrap() as usize);
        shown.layout.layout.tree.offset(element.unwrap()).y
    }

    fn y(&self) -> f64 {
        self.offset("list").y
    }
}

#[test]
fn keys_scroll_the_first_shown_list_wherever_the_pointer_is() {
    let list = "ScrollView { List(spacing: 0) { for row in range(100) key row { Rect().frame(width: 200, height: 10) } } }";
    let mut screen = open(&format!(
        r#"state page = 1
VStack(spacing: 0) {{
    Rect().frame(width: 200, height: 20)
    Pager(selection: $page) {{ {list}.id("other"); ViewThatFits {{ {list}.frame(minWidth: 400).id("wide"); {list}.id("shown") }}.frame(width: 200, height: 80) }}.frame(width: 200, height: 80)
}}"#
    ));
    screen.input(&[Touch::Hover {
        point: at(100., 10.),
        leave_local: None,
        content_changed: false,
    }]);
    let ends = [
        ("pagedown", 56.),
        ("pagedown", 112.),
        ("pageup", 56.),
        ("space", 112.),
        ("home", 0.),
        ("end", 920.),
    ];
    for (key, end) in ends {
        screen.turn_page(key, 1.);
        screen.wait(1.);
        let ends = ["shown", "other", "wide"].map(|id| screen.y_of(id));
        assert_eq!(ends, [end, 0., 0.], "{key}");
    }
}

#[test]
fn keys_outside_the_lists_skip_transparent_scrolls_and_parents() {
    let mut screen = open(
        r#"VStack(spacing: 0) {
    Rect().frame(width: 200, height: 20)
    ZStack {
        ScrollView { Rect().frame(width: 200, height: 400) }.opacity(0).id("main")
        ZStack { ScrollView { Rect().frame(width: 200, height: 400) }.id("other") }.opacity(0)
        ScrollView { Rect().frame(width: 200, height: 400) }.opacity(0.001).id("results")
    }.frame(width: 200, height: 80)
}"#,
    );
    screen.input(&[Touch::Hover {
        point: at(100., 10.),
        leave_local: None,
        content_changed: false,
    }]);
    screen.turn_page("end", 1.);
    screen.settle_keys();
    assert_eq!(
        ["main", "other", "results"].map(|id| screen.y_of(id)),
        [0., 0., 320.]
    );
    let results = screen.page.named_instance("results");
    assert_eq!(
        screen.page.wheel_hit(None, false, false, None).unwrap(),
        results
    );
}

#[test]
fn keys_and_wheel_reach_the_list_under_a_transparent_overlay() {
    let mut screen = open(
        r#"state shown = false
ZStack {
    ScrollView { Rect().frame(width: 200, height: 600) }.id("list")
    ZStack { ScrollView { Rect().frame(width: 200, height: 600) }.id("overlay") }.opacity(shown ? 1 : 0)
}"#,
    );
    let point = at(100., 50.);
    let list = screen.page.named_instance("list");
    assert_eq!(
        screen
            .page
            .wheel_hit(Some(point), false, true, None)
            .unwrap(),
        list
    );
    screen.turn_page("pagedown", 1.);
    screen.settle_keys();
    assert_eq!(screen.y(), PAGE);
    assert_eq!(
        screen
            .page
            .wheel_targets(point, 0., -30., None)
            .unwrap()
            .targets[0],
        list
    );
    assert_eq!(
        screen
            .page
            .wheel_hit(Some(point), false, false, None)
            .unwrap(),
        list
    );
    screen.scroll(point, 0., -30., true);
    assert_eq!(screen.y(), PAGE + 30.);
    assert_eq!(screen.y_of("overlay"), 0.);
    screen.set("shown", Input::Bool(true));
    screen.wait(1.);
    screen.scroll(point, 0., -20., true);
    assert_eq!(screen.y_of("overlay"), 20.);
    screen.set("shown", Input::Bool(false));
    screen.scroll(point, 0., -10., true);
    assert_eq!(screen.y_of("overlay"), 20.);
    assert_eq!(screen.y(), PAGE + 40.);
}

#[test]
fn transparent_lists_do_not_take_keys_or_wheel_input_on_either_axis() {
    let mut screen = open(
        r#"ZStack {
    ScrollView { Rect().frame(width: 200, height: 600) }.opacity(0).id("list")
    ScrollView(.horizontal) { Rect().frame(width: 500, height: 100) }.opacity(0).id("strip")
}"#,
    );
    let point = at(100., 50.);
    for horizontal in [false, true] {
        for at in [None, Some(point)] {
            assert_eq!(
                screen.page.wheel_hit(at, horizontal, true, None).unwrap(),
                None
            );
        }
    }
    assert!(!screen.input(&[Touch::Key("end")]));
    assert!(!screen.scrolls(point, 0., -40., false));
    assert!(!screen.scrolls(point, -40., 0., true));
    screen.settle_keys();
    assert_eq!(screen.y(), 0.);
    assert_eq!(screen.offset("strip").x, 0.);
}

#[test]
fn a_page_leaves_out_the_content_insets() {
    let mut screen = open(
        r#"VStack { ScrollView { List(spacing: 0) { for row in range(100) key row { Rect().frame(width: 200, height: 10) } } }.contentInsets(top: 20, bottom: 10).id("list").frame(width: 200, height: 100) }"#,
    );
    let start = screen.y();
    screen.turn_page("pagedown", 1.);
    screen.wait(1.);
    assert_eq!(screen.y() - start, 46.);
}

#[test]
fn page_keys_glide_and_a_second_one_goes_on_from_the_goal() {
    let mut screen = long_list();
    assert_eq!(screen.end("list"), END);
    let keys = [
        ("pagedown", 0., PAGE),
        ("space", PAGE, PAGE * 2.),
        ("pageup", PAGE * 2., PAGE),
        ("end", PAGE, END),
        ("home", END, 0.),
    ];
    for (key, start, end) in keys {
        screen.turn_page(key, 1.);
        assert_ne!(screen.y(), end, "{key}");
        screen.wait(0.08);
        let shown = screen.y();
        assert!(
            shown > start.min(end) - 1. && shown < start.max(end) + 1.,
            "{key}: {shown}"
        );
        assert_ne!(shown, end, "{key}");
        screen.settle_keys();
        assert!(near(screen.y(), end, 0.01), "{key}: {}", screen.y());
    }
    screen.turn_page("pagedown", 0.01);
    screen.wait(0.08);
    screen.input(&[Touch::Key("pagedown")]);
    screen.input(&[Touch::Key("pagedown")]);
    screen.settle_keys();
    assert!(near(screen.y(), PAGE * 3., 0.01), "{}", screen.y());
}

#[test]
fn a_held_page_key_and_reduced_motion_jump() {
    let mut screen = long_list();
    screen.input(&[Touch::RepeatsKey, Touch::Key("pagedown")]);
    assert_eq!(screen.y(), PAGE);
    screen.input(&[Touch::Key("down")]);
    assert_eq!(screen.y(), PAGE + 40.);
    screen.surface.reduces_motion = true;
    screen.turn_page("pagedown", 1.);
    assert_eq!(screen.y(), PAGE * 2. + 40.);
}

#[test]
fn a_press_stops_a_gliding_list() {
    let mut screen = long_list();
    screen.turn_page("pagedown", 1.);
    screen.wait(0.05);
    let caught = screen.y();
    assert!(caught > 0. && caught < PAGE - 1., "{caught}");
    let point = at(100., 50.);
    screen.input(&[Touch::ClickPress { point, clicks: 1 }]);
    screen.input(&[Touch::Release {
        point,
        window_local: None,
        cancelled: false,
    }]);
    screen.settle_keys();
    assert!(near(screen.y(), caught, 0.01), "{} {caught}", screen.y());
}
