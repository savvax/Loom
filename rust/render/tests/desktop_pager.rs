#![forbid(unsafe_code)]
use std::collections::BTreeMap;

use loom_compiler::libraries::Libraries;
use loom_runtime::{
    access::AccessHost,
    controls::{
        Point,
        actions::Tap,
        batch::{Input as Touch, TimedInput},
        wheel::Phase,
    },
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        tree::{Kind, NIL},
    },
    model::{SlotId, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input},
};

const SIDE: f64 = 200.;

const PAGES: &str = r#"state page = 0
on show(p) { page = p }
Pager(selection: $page) { for i in range(4) { Media("\(i)").fillWidth().fillHeight() } }.fillWidth().fillHeight().opacity(env.reduceMotion ? 1 : 0.5)"#;

const FEED: &str = r#"state page = 0
state loaded = 0
state height = 50
on show(p) { page = p }
on grow() { height = 60 }
Pager(selection: $page) {
    Rect()
    ScrollView { List(spacing: 0) {
        for i in range(100) key i { Media("\(i)").fillWidth().frame(height: height).onAppear { loaded += 1 } }
    } }.fillWidth().fillHeight()
}.fillWidth().fillHeight()"#;

struct Host;

impl AccessHost for Host {}

impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn compiled(source: &str) -> Vec<u8> {
    let options = loom_compiler::Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap()
}

fn square() -> Surface {
    Surface { viewport: Size { width: SIDE, height: SIDE }, ..Default::default() }
}

struct Screen<'doc> {
    page: Page<'doc>,
    surface: Surface,
}

impl<'doc> Screen<'doc> {
    fn open(document: &'doc [u8], surface: Surface, initial: &[(SlotId, Input<'_>)]) -> Self {
        let page = Page::open_bytes(document, Trust::App, initial, &[], surface, &mut Host).unwrap();
        let mut screen = Self { page, surface };
        screen.painted(0.);
        screen
    }

    fn send(&mut self, name: &str, arguments: &[Input<'_>]) {
        self.page.step(&[Event::Handler(name, arguments)], &[], self.surface, &mut Host).unwrap();
    }

    fn set(&mut self, slot: u32, value: Input<'_>) {
        self.page.step(&[Event::Set(SlotId(slot), value)], &[], self.surface, &mut Host).unwrap();
    }

    fn scroll(&mut self, point: Point, dx: f64, dy: f64) {
        let event = Touch::Wheel { point, dx, dy, phase: Phase::None, momentum: Phase::None, precise: true, modifiers: 0, inverted: false };
        let events = [TimedInput { time: self.surface.now, event }];
        self.page.step_inputs(&[], &events, self.surface, &mut Host, |_, _, _| Tap::default()).unwrap();
    }

    fn places_in(&mut self, seconds: f64, size: Size) -> BTreeMap<i64, [f64; 4]> {
        self.surface.now += seconds;
        let surface = Surface { viewport: size, ..self.surface };
        let shown = self.page.step(&[], &[], surface, &mut Host).unwrap();
        let tree = &shown.layout.layout.tree;
        let mut names = BTreeMap::new();
        for at in 0..shown.session.instances().len() {
            let Some(view) = shown.layout.element(at).filter(|&view| view != NIL) else { continue };
            if tree.n(view).kind != Kind::Media {
                continue;
            }
            let properties = shown.session.instances()[at].properties.slice(shown.session.properties()).unwrap();
            let image = properties.iter().find(|p| p.key == loom_compiler::PropKey::Image as u16).unwrap();
            let name = shown.session.values().text(image.value).unwrap().parse::<i64>().unwrap();
            names.insert(at as u32, name);
        }
        let mut places = BTreeMap::new();
        for layer in &shown.display.layers {
            if let Some(&name) = names.get(&layer.instance) {
                places.insert(name, [layer.frame.x, layer.frame.y, layer.frame.width, layer.frame.height]);
            }
        }
        places
    }

    fn places(&mut self, seconds: f64) -> BTreeMap<i64, [f64; 4]> {
        self.places_in(seconds, self.surface.viewport)
    }

    fn painted(&mut self, seconds: f64) -> BTreeMap<i64, f64> {
        self.places(seconds).into_iter().map(|(name, place)| (name, place[0])).collect()
    }

    fn state(&self, slots: &[usize]) -> Vec<Value> {
        let shown = self.page.snapshot().unwrap();
        slots.iter().map(|&slot| shown.session.state()[slot].clone()).collect()
    }
}

fn shown<const N: usize>(pages: [(i64, f64); N]) -> BTreeMap<i64, f64> {
    BTreeMap::from(pages)
}

#[test]
fn changing_the_selection_slides_to_that_page() {
    let document = compiled(PAGES);
    for mirrored in [false, true] {
        let side = if mirrored { -1. } else { 1. };
        let mut screen = Screen::open(&document, Surface { right_to_left: mirrored, ..square() }, &[]);
        screen.send("show", &[Input::Int(1)]);
        assert_eq!(screen.painted(0.), shown([(0, 0.), (1, 200. * side)]));
        let moving = screen.painted(0.1);
        let old = moving[&0] * side;
        assert!((-199. ..=-20.).contains(&old), "{old}");
        assert_eq!(moving.get(&1).map(|place| place * side), Some(old + 200.));
        assert_eq!(screen.painted(1.), shown([(1, 0.)]));
        screen.send("show", &[Input::Int(3)]);
        assert_eq!(screen.painted(0.), shown([(1, 0.), (3, 200. * side)]));
        screen.send("show", &[Input::Int(0)]);
        screen.painted(0.1);
        assert_eq!(screen.painted(1.), shown([(0, 0.)]));
    }
}

#[test]
fn reduced_motion_changes_the_page_at_once() {
    let document = compiled(PAGES);
    let mut screen = Screen::open(&document, Surface { reduces_motion: true, ..square() }, &[]);
    screen.send("show", &[Input::Int(1)]);
    assert_eq!(screen.painted(0.), shown([(1, 0.)]));
}

#[test]
fn a_centred_strip_slides_to_its_revealed_child() {
    for row in ["HStack(spacing: 0)", "List(.horizontal, spacing: 0)"] {
        let document = compiled(&format!(
            r#"state tab = 0
on show(t) {{ tab = t }}
ScrollView(.horizontal, reveal: "tab-\(tab)", justify: .center) {{
    {row} {{ for i in range(20) key i {{ Media("\(i)").frame(width: 50, height: 40).id("tab-\(i)") }} }}
}}.fillWidth()"#
        ));
        let mut screen = Screen::open(&document, square(), &[]);
        screen.send("show", &[Input::Int(6)]);
        assert_eq!(screen.painted(0.).get(&0), Some(&0.), "{row}");
        let moving = screen.painted(0.1)[&3];
        assert!(moving < 149., "{row}");
        assert!(moving > -75., "{row}");
        assert_eq!(screen.painted(1.).get(&6), Some(&75.), "{row}");
        assert_eq!(screen.painted(1.).get(&6), Some(&75.), "{row}");
    }
}

fn centred_strip(row: &str) -> Vec<u8> {
    compiled(&format!(
        r#"state tab = 0
state height = 40
on show(t) {{ tab = t }}
on grow() {{ height = 60 }}
VStack {{ ScrollView(.horizontal, reveal: "tab-\(tab)", justify: .center) {{
    {row} {{ for i in range(20) key i {{ Media("\(i)").frame(width: 50).fillHeight().id("tab-\(i)") }} }}
}}.fillWidth().frame(height: height) }}"#
    ))
}

const ROWS: [&str; 2] = ["HStack(spacing: 0)", "List(.horizontal, spacing: 0)"];

#[test]
fn a_centred_strip_opens_at_its_revealed_child() {
    for row in ROWS {
        let document = centred_strip(row);
        let mut screen = Screen::open(&document, square(), &[(SlotId(0), Input::Int(10))]);
        for seconds in [0., 0.1, 1.] {
            assert_eq!(screen.painted(seconds).get(&10), Some(&75.), "{row} {seconds}");
        }
        let mut screen = Screen::open(&document, square(), &[(SlotId(0), Input::Int(-1))]);
        assert_eq!(screen.painted(1.).get(&0), Some(&0.), "{row}");
        screen.send("show", &[Input::Int(10)]);
        for seconds in [0., 0.1, 1.] {
            assert_eq!(screen.painted(seconds).get(&10), Some(&75.), "{row} {seconds}");
        }
    }
}

#[test]
fn a_centred_strip_laid_out_again_stays_where_it_is() {
    for row in ROWS {
        let document = centred_strip(row);
        for scrolled in [0., 400.] {
            let mut screen = Screen::open(&document, square(), &[(SlotId(0), Input::Int(10))]);
            if scrolled != 0. {
                let place = screen.places(0.)[&10];
                screen.scroll(Point { x: 100., y: place[1] + place[3] / 2. }, scrolled, 0.);
            }
            let before = screen.painted(1.);
            assert_eq!(before.get(&(10 - scrolled as i64 / 50)), Some(&75.), "{row} {scrolled}");
            screen.send("grow", &[]);
            for seconds in [0., 0.1, 1.] {
                let places = screen.places(seconds);
                assert!(places.values().all(|place| place[3] == 60.), "{row} {scrolled}");
                let across: BTreeMap<_, _> = places.into_iter().map(|(name, place)| (name, place[0])).collect();
                assert_eq!(across, before, "{row} {scrolled} {seconds}");
            }
        }
    }
}

#[test]
fn a_centred_strip_slides_once_from_where_it_was() {
    for row in ROWS {
        let document = centred_strip(row);
        let mut screen = Screen::open(&document, square(), &[(SlotId(0), Input::Int(10))]);
        screen.send("show", &[Input::Int(6)]);
        assert_eq!(screen.painted(0.).get(&10), Some(&75.), "{row}");
        let moving = screen.painted(0.1)[&8];
        assert!((-24. ..=174.).contains(&moving), "{row} {moving}");
        screen.send("grow", &[]);
        let places = screen.places(0.);
        assert!(places.values().all(|place| place[3] == 60.), "{row}");
        assert_eq!(places[&8][0], moving, "{row}");
        let rest = screen.painted(1.);
        assert_eq!(rest.get(&6), Some(&75.), "{row}");
        screen.send("show", &[Input::Int(6)]);
        screen.send("grow", &[]);
        screen.set(1, Input::Int(50));
        for seconds in [0., 0.1, 1.] {
            let places = screen.places(seconds);
            assert!(places.values().all(|place| place[3] == 50.), "{row}");
            let across: BTreeMap<_, _> = places.into_iter().map(|(name, place)| (name, place[0])).collect();
            assert_eq!(across, rest, "{row} {seconds}");
        }
    }
}

#[test]
fn a_slide_that_is_hidden_ends_at_its_place() {
    for (selection, modifier) in [("outer", ""), ("still", ".hidden(outer == 1)")] {
        let document = compiled(&format!(
            r#"state outer = 0
state still = 0
state page = 0
on show(p) {{ page = p }}
on turn(p) {{ outer = p }}
Pager(selection: ${selection}) {{
    Pager(selection: $page) {{ Media("0"); Media("1") }}.fillWidth().fillHeight(){modifier}
    Media("2")
}}.fillWidth().fillHeight()"#
        ));
        let mut screen = Screen::open(&document, square(), &[]);
        screen.send("show", &[Input::Int(1)]);
        screen.painted(0.);
        screen.painted(0.05);
        screen.send("turn", &[Input::Int(1)]);
        screen.painted(0.);
        screen.painted(0.05);
        screen.painted(1.);
        screen.send("turn", &[Input::Int(0)]);
        screen.painted(0.);
        assert_eq!(screen.painted(1.), shown([(1, 0.)]), "{selection}");
    }
}

#[test]
fn a_hidden_strip_still_reaches_its_revealed_child() {
    let document = compiled(
        r#"state tab = 0
state away = false
on show(t) { tab = t }
on hide(h) { away = h }
ScrollView(.horizontal, reveal: "tab-\(tab)", justify: .center) {
    HStack(spacing: 0) { for i in range(20) key i { Media("\(i)").frame(width: 50, height: 40).id("tab-\(i)") } }
}.fillWidth().hidden(away)"#,
    );
    let mut screen = Screen::open(&document, square(), &[]);
    screen.send("show", &[Input::Int(6)]);
    screen.painted(0.);
    screen.painted(0.05);
    screen.send("hide", &[Input::Bool(true)]);
    screen.painted(0.);
    screen.painted(0.05);
    screen.send("hide", &[Input::Bool(false)]);
    assert_eq!(screen.painted(0.).get(&6), Some(&75.));
}

#[test]
fn a_scroll_from_an_action_replaces_the_slide() {
    let document = compiled(
        r#"import scroll
state tab = 0
on show(t) { tab = t }
on jump() { scroll.toOffset("strip", 400, false) }
on both() { tab = 3; scroll.toOffset("strip", 100, false) }
ScrollView(.horizontal, reveal: "tab-\(tab)", justify: .center) {
    HStack(spacing: 0) { for i in range(20) key i { Media("\(i)").frame(width: 50, height: 40).id("tab-\(i)") } }
}.fillWidth().id("strip")"#,
    );
    let mut screen = Screen::open(&document, square(), &[]);
    screen.send("show", &[Input::Int(6)]);
    screen.painted(0.);
    screen.painted(0.05);
    screen.send("jump", &[]);
    assert_eq!(screen.painted(0.01).get(&8), Some(&0.));
    assert_eq!(screen.painted(1.).get(&8), Some(&0.));
    screen.send("both", &[]);
    assert_eq!(screen.painted(0.01).get(&2), Some(&0.));
    assert_eq!(screen.painted(1.).get(&2), Some(&0.));
}

#[test]
fn a_page_that_changed_while_closed_opens_up_to_date() {
    let document = compiled(FEED);
    let mut screen = Screen::open(&document, square(), &[]);
    let wide = Size { width: 300., height: 200. };
    for page in [1, 0] {
        screen.send("show", &[Input::Int(page)]);
        screen.painted(0.);
        screen.painted(1.);
    }
    screen.send("grow", &[]);
    assert_eq!(screen.places_in(0., wide), BTreeMap::new());
    screen.send("show", &[Input::Int(1)]);
    screen.places_in(0., wide);
    let shown = screen.places_in(1., wide);
    for row in 0..4 {
        assert_eq!(shown.get(&row), Some(&[0., 60. * row as f64, 300., 60.]));
    }
}

#[test]
fn a_closed_list_keeps_its_rows_and_its_place_when_rows_come_in() {
    let document = compiled(
        r#"state page = 1
state rows = []
state loaded = 0
state gone = 0
on show(p) { page = p }
Pager(selection: $page) {
    Rect()
    ScrollView { List(spacing: 0) {
        for i in rows key i { Media("\(i)").fillWidth().frame(height: 50).onAppear { loaded += 1 }.onDisappear { gone += 1 } }
    } }.fillWidth().fillHeight()
}.fillWidth().fillHeight()"#,
    );
    let first: Vec<_> = (0..100).map(Input::Int).collect();
    for rows in [-1..100, 0..200, -1..101] {
        let mut screen = Screen::open(&document, square(), &[(SlotId(1), Input::List(&first))]);
        let show = |screen: &mut Screen<'_>, page| {
            screen.send("show", &[Input::Int(page)]);
            for seconds in [0., 1., 1.] {
                screen.painted(seconds);
            }
        };
        screen.scroll(Point { x: 100., y: 100. }, 0., -1000.);
        screen.painted(1.);
        assert_eq!(screen.places(1.).get(&20).map(|place| place[1]), Some(0.));
        show(&mut screen, 0);
        let before = screen.state(&[2, 3]);
        let next: Vec<_> = rows.clone().map(Input::Int).collect();
        screen.set(1, Input::List(&next));
        screen.painted(1.);
        assert_eq!(screen.state(&[2, 3]), before, "{rows:?}");
        show(&mut screen, 1);
        assert_eq!(screen.state(&[2, 3]), before, "{rows:?}");
        assert_eq!(screen.places(1.).get(&20).map(|place| place[1]), Some(0.), "{rows:?}");
    }
}
