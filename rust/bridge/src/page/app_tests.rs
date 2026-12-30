use super::{Output, PageHandle, host, input, interaction, motion_tests::test_document, observe, step, with_page_snapshot};
use loom_runtime::{
    layout::tree::Kind,
    model::Value,
    session::Input::{self, Bool, Double, Int, List, Null, Record, Text},
};

const LIFT: i64 = 8;
const CANCEL: i64 = 16;
const MOMENTUM: i64 = 4;
const RIGHT_TO_LEFT: i64 = 2;
const DESKTOP: i64 = 4096 | 64 | 16;

fn word(text: &str) -> Vec<u8> {
    [&(text.len() as u32).to_le_bytes(), text.as_bytes()].concat()
}

fn written(value: Input<'_>) -> Vec<u8> {
    match value {
        Null => vec![0],
        Bool(yes) => vec![1 + u8::from(yes)],
        Int(n) => [&[3][..], &n.to_le_bytes()].concat(),
        Double(n) => [&[4][..], &n.to_le_bytes()].concat(),
        Text(text) => [&[5][..], &word(text)].concat(),
        List(items) => items.iter().fold([&[6][..], &(items.len() as u32).to_le_bytes()].concat(), |mut bytes, &item| {
            bytes.extend(written(item));
            bytes
        }),
        Record(fields) => fields.iter().fold([&[7][..], &(fields.len() as u32).to_le_bytes()].concat(), |mut bytes, &(name, field)| {
            bytes.extend([word(name), written(field)].concat());
            bytes
        }),
        Input::Rows(_) => unreachable!(),
    }
}

fn sent(head: &str, items: &[Input<'_>]) -> Vec<u8> {
    [head.as_bytes(), &written(List(items))].concat()
}

fn read(answer: crate::LoomBridgeAnswer) -> Option<Vec<u8>> {
    if answer.state != crate::DONE {
        return None;
    }
    let bytes = crate::find::<Vec<u8>>(answer.id).unwrap().to_vec();
    assert!(crate::free(answer.id));
    Some(bytes)
}

fn numbers(bytes: &[u8]) -> Vec<f64> {
    let (words, rest) = bytes.as_chunks();
    assert!(rest.is_empty());
    words.iter().map(|&word| f64::from_le_bytes(word)).collect()
}

fn rects(bytes: &[u8]) -> Vec<[f64; 4]> {
    let numbers = numbers(bytes);
    let (rects, rest) = numbers.as_chunks();
    assert!(rest.is_empty());
    rects.to_vec()
}

extern "C" fn measure(field_height: u64, kind: u32, request: u64, _: usize) {
    const TEXT_SIZE: u32 = 22;
    let question = crate::find::<Vec<u8>>(request).unwrap();
    let size = match kind {
        host::TEXT | TEXT_SIZE => {
            let length = u32::from_le_bytes(question[24..28].try_into().unwrap()) as usize;
            let text = std::str::from_utf8(&question[28..28 + length]).unwrap();
            let width = match text {
                "Media" => 39,
                "Files" | "GIFs" => 31,
                "One" => 26,
                "Two" => 27,
                "Ann" => 25,
                "Jo" => 15,
                text => 8 * text.len(),
            };
            [width as f64, 17.]
        }
        host::CONTROL => [f64::from_le_bytes(question[..8].try_into().unwrap()), field_height as f64],
        _ => return,
    };
    let size = sent("LPI1", &size.map(Double));
    assert!(host::answer(request, Some(&size)));
}

struct App {
    id: u64,
    size: [f64; 2],
    now: f64,
    flags: i64,
}

impl App {
    fn open(source: &str, size: [f64; 2], flags: i64, field_height: u64) -> Self {
        let surface = [Int(0), Int(0), Int(0), Int(1), Int(1), Int(0), Null, Int(0)];
        let config = [List(&surface), List(&[]), List(&[]), Record(&[]), Null, Bool(true), Text("drawsPins")];
        let asker = host::Asker::new(field_height, measure);
        let opened = super::open_hosted(Some(&test_document(source)), 2, Some(&sent("LPI1", &config)), asker);
        assert_eq!(opened.state, crate::DONE);
        let mut app = Self { id: opened.id, size, now: 0., flags: DESKTOP | flags };
        app.event(&[Int(2), Int(0)]);
        app.now = 1.;
        let theme = [Record(&[("background", List(&[Double(0.9375), Double(0.9375), Double(0.953125), Double(1.)]))]), Null];
        app.advance(&[Text("render"), List(&app.surface()), List(&[]), List(&theme)]);
        app
    }

    fn surface(&self) -> [Input<'static>; 13] {
        const FIELD: Input<'static> = List(&[Double(8.), Bool(false), Bool(true)]);
        let [width, height] = self.size.map(Double);
        [width, height, Double(self.now), Int(1), Int(1), Int(self.flags), Null, Int(1), Null, Null, List(&[]), FIELD, Bool(false)]
    }

    fn advance(&self, command: &[Input<'_>]) -> Vec<u8> {
        read(step(self.id, Some(&sent("LPS1LPI1", command)), Output::Advance)).unwrap()
    }

    fn event(&self, event: &[Input<'_>]) {
        self.advance(&[Text("send"), Double(self.now), List(event), Bool(false)]);
    }

    fn place(&mut self, now: f64, places: &[Input<'_>]) {
        self.now = now;
        self.advance(&[Text("render"), List(&self.surface()), List(places)]);
    }

    fn draw(&mut self, now: f64) {
        self.place(now, &[]);
    }

    fn input(&self, at: &[Input<'_>], events: &[Input<'_>]) -> Vec<u8> {
        let packet = sent("LPI1", &[List(&self.surface()), List(&[]), List(at), List(events)]);
        let reply = read(interaction::dispatch(self.id, Some(&packet))).unwrap();
        assert_eq!(reply[..4], *b"LPU1");
        reply
    }

    fn turn(&self, wheel: [f64; 2], phase: i64, momentum: i64, precise: bool) -> bool {
        let [x, y, dx, dy] = [180., 50., wheel[0], wheel[1]].map(Double);
        let turn = [Int(3), x, y, dx, dy, Int(phase), Int(momentum), Bool(precise), Int(0), Bool(true)];
        let rules = [List(&[Int(9), Bool(false), Bool(false)]), List(&[Int(24), Bool(false)]), List(&[Int(23), Bool(true)])];
        self.input(&[x, y, Int(0)], &[&rules[..], &[List(&turn)]].concat())[4] != 0
    }

    fn scroll(&self, dx: f64, dy: f64) -> bool {
        self.turn([dx, dy], 0, 0, true)
    }

    fn lift(&self) {
        assert!(!self.turn([0.; 2], LIFT, 0, true));
    }

    fn glide(&self, dx: f64, dy: f64) -> bool {
        self.turn([dx, dy], 0, MOMENTUM, true)
    }

    fn ask(&self, request: &[Input<'_>]) -> Option<Vec<u8>> {
        read(observe(self.id, Some(&sent("LPI1", request))))
    }

    fn named(&self, name: &str) -> u32 {
        crate::find::<PageHandle>(self.id).unwrap().lock().unwrap().as_ref().unwrap().page.named_instance(name).unwrap()
    }

    fn every(&self, kind: Kind) -> Vec<u32> {
        with_page_snapshot(self.id, |s| {
            let found = s.session.instances().iter().enumerate().filter(|(_, item)| item.kind == kind as u8);
            found.map(|(at, _)| at as u32).collect()
        }).unwrap()
    }

    fn identity(&self, at: u32) -> i64 {
        with_page_snapshot(self.id, |s| s.session.instances()[at as usize].identity.0 as i64).unwrap()
    }

    fn way(&self, at: u32) -> Vec<Input<'static>> {
        with_page_snapshot(self.id, |s| {
            let items = s.session.instances();
            let mut steps = Vec::new();
            let mut next = Some(at);
            while let Some(at) = next {
                let item = &items[at as usize];
                let is_row = item.parent.is_some_and(|parent| items[parent as usize].kind == Kind::ForEach as u8);
                let (nth, key) = if is_row {
                    let Some(Value::Int(key)) = item.row_key else { panic!("{:?}", item.row_key) };
                    (-1, Int(key))
                } else {
                    let twins = items[..at as usize].iter().filter(|other| (other.parent, other.node) == (item.parent, item.node));
                    (twins.count() as i64, Null)
                };
                steps.push([Int(item.node.0.into()), Int(nth), key]);
                next = item.parent;
            }
            steps.into_iter().rev().flatten().collect()
        }).unwrap()
    }

    fn offsets(&self, at: u32) -> Vec<f64> {
        let shown = self.ask(&[Text("scrollOffsets"), Int(self.identity(at))]).unwrap();
        assert_eq!(self.ask(&[Text("scrollOffsets"), List(&self.way(at))]).unwrap(), shown);
        numbers(&shown)
    }

    fn glides(&self) -> i64 {
        let owner = self.ask(&[Text("glideOwner")]).unwrap();
        let (identity, index) = owner.split_at(8);
        let identity = i64::from_le_bytes(identity.try_into().unwrap());
        assert_eq!(self.identity(u32::from_le_bytes(index.try_into().unwrap())), identity);
        identity
    }

    fn slot(&self, at: i64) -> String {
        let value = self.advance(&[Text("read"), Int(at)]);
        input::packet(&[b"LPI1", &value[..]].concat(), |value| Some(match value {
            Text(text) => text.to_string(),
            List(items) => items.iter().map(|item| match item {
                Text(text) => format!("{text}|"),
                item => panic!("{item:?}"),
            }).collect(),
            value => panic!("{value:?}"),
        })).unwrap()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        assert!(crate::find::<PageHandle>(self.id).is_some() && crate::free(self.id));
    }
}

const LISTS: [f64; 2] = [240., 120.];

#[test]
fn a_glide_goes_on_from_the_shown_offset_when_rows_arrive() {
    let mut app = App::open(r#"
        state rows = 5
        on more() { rows = 20 }
        ZStack(alignment: .topLeading) {
            if rows > 5 { Rect().frame(width: 1, height: 1) }
            ScrollView { VStack(spacing: 0) { for i in range(rows) key i { Rect().frame(width: 240, height: 40) } } }.id("feed").fillWidth().fillHeight()
        }.fillWidth().fillHeight()
    "#, LISTS, 0, 0);
    let place = app.named("feed");
    let feed = app.identity(place);
    let shown = |app: &App| {
        assert_eq!((app.glides(), app.identity(app.named("feed"))), (feed, feed));
        app.offsets(app.named("feed"))
    };
    assert!(!app.scroll(0., -40.));
    assert_eq!(shown(&app), [0., 40.]);
    app.lift();
    assert!(app.glide(0., -20.));
    assert_eq!(shown(&app), [0., 60.]);
    app.event(&[Int(1), Text("more"), List(&[])]);
    app.draw(1.02);
    assert_ne!(app.named("feed"), place);
    assert_eq!(shown(&app), [0., 60.]);
    assert!(app.glide(0., -30.));
    assert_eq!(shown(&app), [0., 90.]);
}

#[test]
fn a_list_opened_at_its_end_takes_the_position_the_app_holds() {
    let mut app = App::open(r#"
        ScrollView(anchor: .bottom) { VStack(spacing: 0) { for i in range(30) key i { Rect().frame(width: 240, height: 40) } } }.id("feed").fillWidth().fillHeight()
    "#, LISTS, 0, 0);
    let feed = app.named("feed");
    assert_eq!(app.offsets(feed), [0., 1080.]);
    assert_eq!(app.ask(&[Text("restoreScroll")]).unwrap(), [1]);
    app.place(1.02, &[List(&[Int(feed.into()), Double(300. - 1080.), Double(1080.)])]);
    assert_eq!(app.offsets(feed), [0., 300.]);
}

#[test]
fn only_the_keyed_list_under_the_pointer_glides() {
    let app = App::open(r#"
        HStack(spacing: 0) {
            for i in [7, 42] key i {
                ScrollView { Rect().frame(width: 120, height: 600) }.frame(width: 120, height: 120).id("list" + str(i))
            }
        }
    "#, LISTS, 0, 0);
    let (left, right) = (app.named("list7"), app.named("list42"));
    let seen = |act: &dyn Fn() -> bool, glides: bool, offset: f64| {
        assert_eq!(act(), glides);
        assert_eq!((app.offsets(left), app.offsets(right)), (vec![0., 0.], vec![0., offset]));
        assert_eq!(app.glides(), app.identity(right));
    };
    seen(&|| app.scroll(0., -25.), false, 25.);
    seen(&|| app.scroll(0., -10.), false, 35.);
    app.lift();
    seen(&|| app.glide(0., -15.), true, 50.);
    seen(&|| app.glide(0., -10.), true, 60.);
}

#[test]
fn the_list_around_takes_the_rest_of_the_gesture_and_glides() {
    let app = App::open(r#"
        ScrollView { VStack(spacing: 0) {
            ScrollView { Rect().frame(width: 240, height: 160) }.id("inner").frame(width: 240, height: 100)
            Rect().frame(width: 240, height: 600)
        } }.id("outer").fillWidth().fillHeight()
    "#, LISTS, 0, 0);
    let (inner, outer) = (app.named("inner"), app.named("outer"));
    let both = || [app.offsets(inner)[1], app.offsets(outer)[1]];
    assert!(!app.scroll(0., -20.));
    assert_eq!((both(), app.glides()), ([20., 0.], app.identity(inner)));
    assert!(!app.scroll(0., -70.));
    assert_eq!((both(), app.glides()), ([60., 30.], app.identity(outer)));
    app.lift();
    assert!(app.glide(0., -10.));
    assert_eq!((both(), app.glides()), ([60., 40.], app.identity(outer)));
    assert!(!app.turn([0., -1.], 0, 0, false));
    assert_eq!(both(), [60., 80.]);
}

#[test]
fn a_cancelled_touch_and_a_flick_that_ends_at_the_edge_start_no_glide() {
    let app = App::open(r#"
        ScrollView { Rect().frame(width: 240, height: 200) }.id("feed").fillWidth().fillHeight()
    "#, LISTS, 0, 0);
    let shown = || app.offsets(app.named("feed"));
    assert!(!app.scroll(0., -20.));
    assert_eq!(shown(), [0., 20.]);
    assert!(!app.turn([0.; 2], CANCEL, 0, true));
    assert_eq!(shown(), [0., 20.]);
    assert!(!app.scroll(0., -50.));
    assert_eq!(shown(), [0., 70.]);
    app.lift();
    assert!(!app.glide(0., -30.));
    assert_eq!(shown(), [0., 80.]);
}

#[test]
fn a_strip_inside_a_page_keeps_its_own_offset() {
    let app = App::open(r#"
        ScrollView { VStack(spacing: 0) {
            ScrollView(.horizontal, wheel: "horizontal") { Rect().frame(width: 600, height: 80) }.id("strip").fillWidth().frame(height: 80)
            Rect().frame(width: 240, height: 600)
        } }.id("list").fillWidth().fillHeight()
    "#, LISTS, 0, 0);
    let (strip, list) = (app.named("strip"), app.named("list"));
    assert!(!app.scroll(-48., 0.));
    assert_eq!((app.offsets(strip), app.offsets(list)), (vec![48., 0.], vec![0., 0.]));
    app.lift();
    assert!(app.glide(-12., 0.));
    assert_eq!((app.offsets(strip), app.glides()), (vec![60., 0.], app.identity(strip)));
}

#[test]
fn a_reveal_tells_its_destination_before_the_row_arrives() {
    let mut app = App::open(r#"
        ScrollView { VStack(spacing: 0) {
            for i in range(20) key i { Rect().frame(width: 240, height: 40).id("row" + str(i)) }
        } }.id("list").fillWidth().fillHeight()
    "#, LISTS, 0, 0);
    let list = app.named("list");
    let reveal = |app: &App, row| {
        assert_eq!(app.ask(&[Text("revealRow"), Text(row), Double(1.), Bool(true), Bool(false)]).unwrap(), [1]);
        let clock = [&b"LPI0"[..], &app.now.to_le_bytes()].concat();
        assert_eq!(step(app.id, Some(&clock), Output::Advance).state, crate::DONE);
    };
    reveal(&app, "row3");
    assert_eq!(app.offsets(list), [0., 0., 80.]);
    app.draw(1.07);
    let moving = app.offsets(list);
    assert!((moving[1] - 80. * 0.54478).abs() < 0.01, "{moving:?}");
    assert_eq!((moving[0], moving[2], app.offsets(list)), (0., 80., moving.clone()));
    app.draw(1.5);
    assert_eq!(app.offsets(list), [0., 80.]);
    reveal(&app, "row5");
    assert_eq!(app.offsets(list), [0., 80., 160.]);
    assert!(!app.scroll(0., -20.));
    assert_eq!(app.offsets(list), [0., 100.]);
}

fn slots(app: &App, at: u32) -> Vec<[f64; 4]> {
    let answer = app.ask(&[Text("segmentSlots"), List(&app.way(at))]).unwrap();
    let (count, slots) = answer.split_at(4);
    let slots = rects(slots);
    assert_eq!(count, (slots.len() as u32).to_le_bytes());
    slots
}

fn scrolls(app: &App, at: u32) -> bool {
    app.ask(&[Text("scrollsTitles"), List(&app.way(at))]).unwrap() == [1]
}

#[test]
fn titles_that_do_not_fit_scroll_under_the_pointer_in_one_of_two_strips() {
    for flags in [0, RIGHT_TO_LEFT] {
        let mut app = App::open(r#"
            VStack(spacing: 0) {
                for i in [7, 42] key i {
                    Segments(titles: ["Media", "Files", "GIFs"], selected: 0, fit: true)
                        .onMenu { emit("menu", i, segment) }.glass(radius: 20)
                        .padding(h: 50, v: 10).frame(width: 236, height: 60).id("tabs")
                }
            }
        "#, LISTS, flags, 0);
        let [other, tabs] = app.every(Kind::Segments)[..] else { panic!() };
        let bounds = [136., 40.];
        let turned = |slots: [[f64; 2]; 3]| slots.map(|[x, width]| {
            [if flags == 0 { x } else { bounds[0] - x - width }, 3., width, bounds[1] - 6.]
        });
        let before = turned([[3., 71.], [74., 63.], [137., 63.]]);
        assert_eq!(slots(&app, tabs), before);
        assert!(scrolls(&app, tabs));
        let (x, step) = if flags == 0 { (174., -25.) } else { (66., 25.) };
        let turn = [Int(3), Double(x), Double(90.), Double(step), Double(0.), Int(0), Int(0), Bool(false), Int(0), Bool(true)];
        let rules = [List(&[Int(9), Bool(false), Bool(false)]), List(&[Int(24), Bool(false)]), List(&[Int(23), Bool(true)])];
        let reply = app.input(&[Double(x), Double(90.), Int(0)], &[&rules[..], &[List(&turn)]].concat());
        assert_eq!(reply[4], 1);
        app.draw(1.1);
        let after = turned([[-64., 71.], [7., 63.], [70., 63.]]);
        assert_eq!(slots(&app, tabs), after);
        assert_eq!(slots(&app, other), before);
    }
}

fn chip(app: &App, field: u32, id: i64, removed: &[Input<'_>]) -> Option<[f64; 4]> {
    let found = rects(&app.ask(&[Text("tokenRect"), List(&app.way(field)), Int(id), List(removed)]).unwrap());
    assert!(found.len() < 2);
    found.first().copied()
}

#[test]
fn a_recipient_is_found_whole_in_one_of_two_scrolled_fields() {
    const FIRST: i64 = 4294967296;
    let people: Vec<_> = (0..10).map(|at| format!(r#"["id": {}, "title": "Jo"]"#, FIRST + at)).collect();
    let source = format!(r#"
        state text = ""
        HStack(spacing: 0) {{
            for i in [7, 42] key i {{
                TokenField("To", text: $text, tokens: [{}]).padding(6).frame(width: 96, height: 80).id("to" + str(i))
            }}
        }}
    "#, people.join(", "));
    for flags in [0, RIGHT_TO_LEFT] {
        let mut app = App::open(&source, LISTS, flags, 108);
        let (other, field) = (app.named("to7"), app.named("to42"));
        let x = if flags == 0 { 11. } else { 36. };
        let first = [x, 10., 49., 22.];
        assert_eq!(chip(&app, field, FIRST, &[]), Some(first));
        assert_eq!(chip(&app, field, 0, &[]), None);
        assert_eq!(chip(&app, other, FIRST, &[]), Some(first));
        let middle = if flags == 0 { 168. } else { 72. };
        let turn = [Int(3), Double(middle), Double(60.), Double(0.), Double(-18.), Int(0), Int(0), Bool(true), Int(0), Bool(true)];
        let rules = [List(&[Int(9), Bool(false), Bool(false)]), List(&[Int(24), Bool(false)]), List(&[Int(23), Bool(true)])];
        app.input(&[Double(middle), Double(60.), Int(0)], &[&rules[..], &[List(&turn)]].concat());
        let moved = [x, -8., 49., 22.];
        assert_eq!(chip(&app, field, FIRST, &[]), Some(moved));
        assert_eq!(chip(&app, other, FIRST, &[]), Some(first));
        app.draw(1.1);
        assert_eq!(chip(&app, field, FIRST, &[]), Some(moved));
        assert_eq!(chip(&app, field, FIRST + 1, &[]), Some([x, 18., 49., 22.]));
    }
}

#[test]
fn the_second_of_two_chips_with_one_id_is_found_when_the_first_was_removed() {
    let app = App::open(r#"
        state query = ""
        TokenField("To", text: $query, tokens: [["id": 7, "title": "Ann"], ["id": 7, "title": "Jo"]])
            .onRemove { emit("remove", id) }.frame(width: 220, height: 44).id("people")
    "#, LISTS, 0, 30);
    let field = app.named("people");
    let first = [5., 4., 59., 22.];
    assert_eq!(chip(&app, field, 7, &[]), Some(first));
    let clear = [first[0] + first[2] - 14.5, first[1] + first[3] / 2.];
    let at = [Double(clear[0]), Double(clear[1]), Int(0), Bool(true)];
    app.input(&at, &[List(&[Int(0), at[0], at[1], Int(1)])]);
    let reply = app.input(&at, &[List(&[Int(1), at[0], at[1], Null, Bool(false), Int(1)])]);
    let said = [&word("remove")[..], &1u32.to_le_bytes(), &written(Int(7))].concat();
    assert_eq!(reply.windows(said.len()).filter(|part| *part == said).count(), 1);
    assert_eq!(chip(&app, field, 7, &[Int(0)]), Some([first[0] + first[2] + 5., 4., 49., 22.]));
}

#[derive(Debug, PartialEq)]
struct Search(&'static str, bool, bool);

fn is_search(app: &App, at: u32, expected: Search) {
    let answer = app.ask(&[Text("searchState"), List(&app.way(at))]).unwrap();
    let known = [&app.identity(at).to_le_bytes()[..], &word(expected.0), &[expected.1.into(), expected.2.into()]].concat();
    assert_eq!(answer, known, "{expected:?}");
}

impl App {
    fn field(&self, events: &[Input<'_>]) -> Vec<u8> {
        self.input(&[Double(0.), Double(0.), Int(0), Bool(true)], events)
    }

    fn focus(&self, at: Option<u32>) -> Vec<u8> {
        let owner = at.map_or(Int(-1), |at| Int(self.identity(at)));
        let events = [Int(16), owner, Int(0)];
        self.field(&[List(&events[..if at.is_some() { 3 } else { 2 }])])
    }

    fn edit(&self, event: &[Input<'_>]) -> Vec<u8> {
        let editing = self.ask(&[Text("editing")]).unwrap();
        let session = i64::from_le_bytes(editing[..8].try_into().unwrap());
        let owner = i64::from_le_bytes(editing[12..20].try_into().unwrap());
        let editor = [Int(self.id as i64), Int(owner), Int(session)];
        self.input(&[Double(0.), Double(0.), Int(0), Bool(true), List(&editor)], &[List(event)])
    }

    fn write(&self, at: u32, text: &str) {
        self.advance(&[Text("writeField"), List(&[Int(self.id as i64), Int(self.identity(at))]), Text(text)]);
    }
}

const FIELDS: [f64; 2] = [260., 140.];

#[test]
fn an_open_search_is_told_apart_from_the_one_with_the_keyboard() {
    let mut app = App::open(r#"
        state query = ""
        state other = "old"
        VStack {
            SearchField("Find", text: $query).id("search").onFocus { emit("search", focused, responder) }
            SearchField("Other", text: $other).id("other")
            TextField("Name").id("name")
        }
    "#, FIELDS, 0, 30);
    let (find, other, name) = (app.named("search"), app.named("other"), app.named("name"));
    let said = |reply: &[u8], focused: bool, responder: bool| {
        let call = [&word("search")[..], &2u32.to_le_bytes(), &written(Bool(focused)), &written(Bool(responder))].concat();
        reply.windows(call.len()).filter(|part| *part == call).count()
    };
    assert!(app.ask(&[Text("searchState"), List(&app.way(name))]).is_none());
    is_search(&app, find, Search("", false, false));
    is_search(&app, other, Search("old", false, false));
    assert_eq!(said(&app.focus(Some(find)), true, true), 1);
    is_search(&app, find, Search("", true, true));
    app.edit(&[Int(12), Text("new ")]);
    is_search(&app, find, Search("new ", true, true));
    assert_eq!(app.slot(0), "new");
    assert_eq!(said(&app.field(&[List(&[Int(5), Bool(true)]), List(&[Int(19)])]), true, false), 1);
    is_search(&app, find, Search("new ", true, false));
    is_search(&app, other, Search("old", true, true));
    app.event(&[Int(0), Int(0), Text("")]);
    app.draw(2.);
    is_search(&app, find, Search("", false, false));
    is_search(&app, other, Search("old", true, true));
}

#[test]
fn a_search_without_a_binding_keeps_the_draft_the_app_writes() {
    let app = App::open(r#"
        state changes = []
        VStack { SearchField("Find").id("search").onChange { changes = changes + [newValue] } }
    "#, FIELDS, 0, 30);
    let find = app.named("search");
    app.focus(Some(find));
    app.edit(&[Int(12), Text("one ")]);
    is_search(&app, find, Search("one ", true, true));
    app.focus(None);
    is_search(&app, find, Search("one ", true, false));
    app.write(find, "one  ");
    is_search(&app, find, Search("one  ", true, false));
    app.focus(Some(find));
    app.edit(&[Int(12), Text("two")]);
    is_search(&app, find, Search("one  two", true, true));
    app.edit(&[Int(12), Text(""), Int(0), Int(8)]);
    is_search(&app, find, Search("", true, true));
    app.focus(None);
    is_search(&app, find, Search("", false, false));
    assert_eq!(app.slot(0), "one|one  two||");
}

#[test]
fn the_app_changes_a_search_while_another_field_has_the_keyboard() {
    let app = App::open(r#"
        state query = ""
        state changes = []
        VStack {
            SearchField("Find", text: $query, chrome: false).id("search").onChange { changes = changes + [newValue] }
            TextField("Name").id("name")
        }
    "#, FIELDS, 0, 30);
    let (find, name) = (app.named("search"), app.named("name"));
    let typing = || {
        let editing = app.ask(&[Text("editing")]).unwrap();
        i64::from_le_bytes(editing[12..20].try_into().unwrap())
    };
    app.focus(Some(find));
    app.edit(&[Int(12), Text("new york "), Int(0), Int(0)]);
    is_search(&app, find, Search("new york ", true, true));
    assert_eq!(app.slot(0), "new york");
    app.focus(Some(name));
    is_search(&app, find, Search("new york ", true, false));
    app.write(find, "york ");
    is_search(&app, find, Search("york ", true, false));
    app.write(find, "");
    is_search(&app, find, Search("", false, false));
    assert_eq!(typing(), app.identity(name));
    assert_eq!(app.slot(1), "new york|york||");
}

const FIELD: [f64; 2] = [240., 40.];

#[test]
fn a_command_the_app_passes_reaches_the_empty_field() {
    let app = App::open(r#"
        state query = ""
        state log = ""
        TextField("", text: $query).fillWidth().id("query").onRemove { log = log + "-" }.onTap { log = log + "+" }
    "#, FIELD, 0, 30);
    app.field(&[List(&[Int(5), Bool(true)]), List(&[Int(19)])]);
    let press = |name, modifiers| app.edit(&[Int(11), Text(name), Null, Int(modifiers)]);
    assert_eq!(app.slot(1), "");
    press("backspace", 0);
    press("enter", 0);
    assert_eq!(app.slot(1), "-+");
    press("backspace", 524288);
    press("backspace", 1310720);
    assert_eq!((app.slot(0), app.slot(1)), (String::new(), "-+--".into()));
}

#[test]
fn marked_text_takes_backspace_and_escape_and_is_cut_when_it_is_committed() {
    let app = App::open(r#"
        state query = ""
        state log = ""
        on fieldKey(name) { log = log + name }
        TextField("", text: $query).limit(1).id("query")
    "#, FIELD, 0, 30);
    app.focus(Some(app.named("query")));
    let text = || {
        let editing = app.ask(&[Text("editing")]).unwrap();
        let length = u32::from_le_bytes(editing[20..24].try_into().unwrap()) as usize;
        String::from_utf8(editing[24..24 + length].to_vec()).unwrap()
    };
    app.event(&[Int(9), Int(0), List(&[Text("delete")]), Text(""), Bool(true)]);
    assert_eq!(app.slot(1), "delete");
    for key in ["backspace", "escape"] {
        app.edit(&[Int(14), Text("ni"), Int(2), Int(2)]);
        assert_eq!((text(), app.slot(0)), ("ni".into(), String::new()));
        app.edit(&[Int(11), Text(key), Null, Int(0)]);
        assert_eq!((text(), app.slot(0)), (String::new(), String::new()));
    }
    app.edit(&[Int(14), Text("ni"), Int(2), Int(2)]);
    app.edit(&[Int(15)]);
    assert_eq!((text(), app.slot(0), app.slot(1)), ("n".into(), "n".into(), "delete".into()));
}

#[test]
fn a_command_does_not_change_the_field_that_took_the_focus() {
    let app = App::open(r#"
        state query = ""
        state draft = "abc"
        HStack {
            TextField("", text: $query).frame(width: 100, height: 30).id("query")
            TextField("", text: $draft).frame(width: 100, height: 30).id("draft")
        }
    "#, FIELD, 0, 30);
    let draft = app.named("draft");
    app.focus(Some(app.named("query")));
    let editing = app.ask(&[Text("editing")]).unwrap();
    let old = [&editing[..8], &editing[12..20]].map(|id| i64::from_le_bytes(id.try_into().unwrap()));
    app.field(&[List(&[Int(16), Int(app.identity(draft)), Int(1)])]);
    let editor = [Int(app.id as i64), Int(old[1]), Int(old[0])];
    let backspace = [List(&[Int(11), Text("backspace"), Null, Int(0)])];
    let packet = sent("LPI1", &[
        List(&app.surface()), List(&[]), List(&[Double(0.), Double(0.), Int(0), Bool(true), List(&editor)]), List(&backspace),
    ]);
    let answer = interaction::dispatch(app.id, Some(&packet));
    assert_eq!((answer.state, answer.reason), (crate::REFUSED, super::Reason::Stale as u32));
    assert_eq!(app.slot(1), "abc");
    let editing = app.ask(&[Text("editing")]).unwrap();
    let counts = |at: usize| u32::from_le_bytes(editing[at..at + 4].try_into().unwrap());
    assert_eq!((&editing[24..27], counts(27 + 4), counts(27 + 8)), (&b"abc"[..], 0, 3));
    app.edit(&[Int(11), Text("backspace"), Null, Int(0)]);
    assert_eq!(app.slot(1), "");
}

#[test]
fn only_the_parts_that_the_page_moves_count_as_moving() {
    let source = |duration: f64| format!(r##"
        meta structuralAnimation = {duration}
        state expanded = false
        ZStack(alignment: .topLeading) {{
            HStack(alignment: .top, spacing: 0) {{
                for i in [7, 42] key i {{
                    VStack(spacing: 0) {{
                        VStack(spacing: 0) {{
                            Rect().fill("#222222").frame(width: 40, height: 10).opacity(expanded ? 0.5 : 1).animation(0.4).id("fade" + str(i))
                            if expanded && i == 42 {{ Rect().fill("#444444").frame(width: 40, height: 20) }}
                            Rect().fill("#00aa00").frame(width: 40, height: 10).id("time" + str(i))
                        }}.background("#eeeeee")
                        Rect().fill("#0000aa").frame(width: 40, height: 10).id("mark" + str(i))
                    }}.id("row" + str(i))
                }}
            }}
        }}.fillWidth().fillHeight()
    "##);
    let still = [false; 4];
    let cases = [(0.4, Some(1.2), [true, true, false, false]), (0.4, Some(1.), [true, true, false, false]), (0., Some(1.), still), (0.4, None, [true, true, false, false])];
    for (duration, slide, moves) in cases {
        let mut app = App::open(&source(duration), [120., 100.], 0, 0);
        let parts = |app: &App| ["time42", "mark42", "time7", "fade42"].map(|name| app.named(name));
        let moving = |app: &App| {
            let ways = parts(app).map(|part| app.way(part));
            let answer = app.ask(&[Text("movingParts"), List(&ways.each_ref().map(|way| List(way)))]).unwrap();
            answer.iter().map(|&moves| moves == 1).collect::<Vec<_>>()
        };
        let slide_row = |app: &App, start: f64| {
            let way = app.way(app.named("row42"));
            let slide = [List(&way), List(&[Double(0.), Double(0.)]), Int(0), Null, Double(start), Double(0.4), Text("linear")];
            assert_eq!(app.ask(&[Text("slideRows"), List(&[List(&slide)])]).unwrap(), [1]);
        };
        assert_eq!(moving(&app), still);
        app.event(&[Int(0), Int(0), Bool(true)]);
        let options = [Bool(false), Bool(false), Bool(false), Int(250), Int(16384), Int(64), Bool(false), List(&[]), Null];
        app.advance(&[Text("place"), List(&app.surface()), List(&options), List(&[]), List(&[]), Bool(false), Int(0), Null]);
        assert_eq!(moving(&app)[..2], moves[..2]);
        app.draw(1.01);
        if slide == Some(1.) {
            slide_row(&app, 1.);
        }
        app.draw(1.2);
        assert_eq!(moving(&app), moves);
        app.draw(1.6);
        if slide == Some(1.2) {
            slide_row(&app, 1.2);
        }
        assert_eq!(moving(&app), still);
    }
}

const LIFTS: i64 = 2097152;
const PHOTO: &str = r#"Media("photo").frame(width: 200, height: 120).id("photo")"#;

fn pill(id: &str, x: i32, y: i32) -> String {
    format!(r##"Rect().fill("#ff0000").frame(width: 40, height: 18).offset(x: {x}, y: {y}).id("{id}")"##)
}

fn stack(rows: &str) -> String {
    format!("ZStack(alignment: .topLeading) {{ {rows} }}")
}

fn over_media(app: &App) -> Vec<String> {
    let (drawn, _) = crate::mac_display::slide_tests::raised(app.id, 1.);
    let pills = with_page_snapshot(app.id, |s| {
        let all = 0..s.session.instances().len();
        all.filter_map(|at| {
            let name = s.layout.id(s.session, s.layout.element(at)?);
            let frame = crate::mac_display::frame_on_page(&s.layout.layout.tree, s.layout.element(at)?);
            let pose = |key| s.session.instances()[at].properties.slice(s.session.properties()).unwrap().iter()
                .find(|p| p.key == key).and_then(|p| s.session.values().double(p.value)).unwrap_or(0.);
            name.starts_with("pill").then(|| (at as u32, name.to_string(), [frame.x + pose(44) + 5., frame.y + pose(45) + 5.]))
        }).collect::<Vec<_>>()
    }).unwrap();
    pills.into_iter().filter_map(|(at, name, [x, y])| {
        let is_hit = app.ask(&[Text("foreground"), Double(x), Double(y)]).unwrap() == [1];
        assert_eq!(drawn.contains(&at), is_hit, "{name} is drawn and clicked in one plane");
        is_hit.then_some(name)
    }).collect()
}

#[test]
fn content_declared_after_media_in_its_row_is_drawn_and_clicked_above_it() {
    let row = |rows: &str| format!("ScrollView {{ VStack(alignment: .leading, spacing: 0) {{ {} }} }}", stack(rows));
    let (a, b) = (pill("pill-a", 150, 90), pill("pill-b", 10, 10));
    let inner = |modifier: &str| row(&format!("{}{modifier} {b}", stack(&format!("{PHOTO} {a}"))));
    let late = r#"Media("late").frame(width: 20, height: 20).offset(x: 260, y: 100)"#;
    let cases: Vec<(String, &[&str])> = vec![
        (row(&format!("{PHOTO} {a}")), &["pill-a"]),
        (row(&format!("{a} {PHOTO} {b}")), &["pill-b"]),
        (row(&format!("{PHOTO} {} {}", pill("pill-a", 200, 0), pill("pill-b", 199, 40))), &["pill-b"]),
        (row(&format!("{PHOTO}.offset(x: 60, y: 40) {} {}", pill("pill-a", 19, 60), pill("pill-b", 21, 90))), &["pill-b"]),
        (row(&format!("{}.offset(y: 40) {} {}", stack(PHOTO), pill("pill-a", 0, 23), pill("pill-b", 60, 142))), &["pill-a", "pill-b"]),
        (row(&format!("{}.offset(y: 40) {} {}", stack(PHOTO), pill("pill-a", 0, 22), pill("pill-b", 60, 160))), &[]),
        (row(&format!("{PHOTO} if true {{ {a} }} for n in [1] key n {{ {b} }}")), &["pill-a", "pill-b"]),
        (row(&format!("{PHOTO} {a} {late} {b}")), &["pill-b"]),
        (row(&format!("{PHOTO} {a} {}", stack(late))), &[]),
        (row(&format!("{} {}", stack(&format!("{PHOTO} {a}")), stack(late))), &[]),
        (inner(""), &["pill-a", "pill-b"]),
        (inner(".opacity(0.5)"), &["pill-b"]),
        (inner(".pressScale(0.95)"), &["pill-b"]),
        (inner(".scale(0.9)"), &["pill-b"]),
        (inner(".rotation(10)"), &["pill-b"]),
        (inner(".scale(x: 0.9, y: 1)"), &["pill-b"]),
        (inner(".scale(x: 1, y: 0.9)"), &["pill-b"]),
        (inner(r#".rotation3D(10, axis: "y")"#), &["pill-b"]),
        (inner(".transform(matrix: [1, 0, 0, 1, 5, 0])"), &["pill-b"]),
        (inner(r#".cube(["progress": 0.1, "direction": "right", "settle": false])"#), &["pill-b"]),
        (row(&format!("{PHOTO} {a} {late}.hidden(true)")), &["pill-a"]),
        (row(&format!("{PHOTO} {a}.hidden(true) {b}")), &["pill-b"]),
        (row(&format!(r##"{PHOTO} Spacer().frame(width: 40, height: 18).background("#ff0000").id("pill-a") {b}"##)), &["pill-b"]),
        (format!("ScrollView {{ ViewThatFits {{ {PHOTO} {a} }} }}"), &[]),
        (format!("ScrollView {{ List(spacing: 0) {{ for n in [1] key n {{ {} }} }} }}", stack(&format!("{PHOTO} {a}"))), &["pill-a"]),
        (stack(&format!("ScrollView {{ {} }} {b}", stack(&format!("{PHOTO} {a}")))), &["pill-a"]),
        (format!("ScrollView {{ {} }}", stack(&format!("ScrollView(.horizontal) {{ {} }}", stack(&format!("{PHOTO} {a}"))))), &[]),
        (format!("List {{ for n in [1] key n {{ {} }} }}", stack(&format!("{PHOTO} {a}"))), &[]),
        (stack(&format!("{PHOTO} {a}")), &[]),
        (format!("{}.belowNatives()", row(&format!("{PHOTO} {a}"))), &[]),
        (inner(".belowNatives()"), &["pill-b"]),
        (format!(r#"{}.mask("circle")"#, row(&format!("{PHOTO} {a}"))), &["pill-a"]),
        (format!("{}.mask(path: \"M0 0H300V400H0Z\")", row(&format!("{PHOTO} {a}"))), &[]),
        (format!("{}.blend(\"multiply\")", row(&format!("{PHOTO} {a}"))), &[]),
        (row(&format!(r#"{PHOTO} {a}.mask("circle") {b}.mask(path: "M0 0H40V18H0Z")"#)), &["pill-a", "pill-b"]),
        (row(&format!(r#"Media("layer:photo").frame(width: 200, height: 120) {a}"#)), &[]),
    ];
    for (source, expected) in cases {
        let app = App::open(&source, [300., 400.], LIFTS, 0);
        assert_eq!(over_media(&app), expected, "{source}");
        let off = App::open(&source, [300., 400.], 0, 0);
        assert!(over_media(&off).is_empty(), "{source}");
    }
    let raised = App::open(&format!("ScrollView {{ {}.aboveNatives() }}", row(&format!("{PHOTO} {a}"))), [300., 400.], LIFTS, 0);
    assert!(crate::mac_display::slide_tests::raised(raised.id, 1.).0.is_empty());
}

#[test]
fn lifted_content_outside_its_scroll_takes_no_clicks() {
    let shape = |side: &str| format!("Rect().frame(width: 300, height: 100).id(\"{side}\")");
    let row = stack(&format!("{PHOTO} {} {}", pill("pill-in", 0, 30), pill("pill-out", 0, 70)));
    let source = format!("VStack(spacing: 0) {{ {} ScrollView {{ {row} }}.frame(width: 300, height: 60) {} }}", shape("over"), shape("under"));
    let app = App::open(&source, [300., 400.], LIFTS, 0);
    let click = |y| app.ask(&[Text("foreground"), Double(10.), Double(y)]).unwrap() == [1];
    let top = |name| {
        let at = app.named(name) as usize;
        with_page_snapshot(app.id, |s| crate::mac_display::frame_on_page(&s.layout.layout.tree, s.layout.element(at).unwrap()).y).unwrap()
    };
    assert!(click(top("pill-in") + 35.));
    assert!(!click(top("pill-out") + 75.));
}

#[test]
fn lifted_content_follows_the_state_and_the_option() {
    let source = format!("state late = false\nstate faded = false\nScrollView {{ {}.opacity(faded ? 0.5 : 1) }}",
        stack(&format!(r#"{PHOTO} {} if late {{ Media("late").frame(width: 20, height: 20) }}"#, pill("pill", 20, 20))));
    let mut app = App::open(&source, [300., 400.], LIFTS, 0);
    assert_eq!(over_media(&app), ["pill"]);
    for slot in [0, 1] {
        for (value, expected) in [(true, &[][..]), (false, &["pill"])] {
            app.event(&[Int(0), Int(slot), Bool(value)]);
            app.draw(app.now + 1.);
            assert_eq!(over_media(&app), expected, "{slot} {value}");
        }
    }
    for (flags, expected) in [(DESKTOP, &[][..]), (DESKTOP | LIFTS, &["pill"])] {
        let before = with_page_snapshot(app.id, |s| s.revision).unwrap();
        app.flags = flags;
        app.draw(app.now + 1.);
        assert_ne!(with_page_snapshot(app.id, |s| s.revision).unwrap(), before);
        assert_eq!(over_media(&app), expected);
    }
}

#[test]
fn a_page_without_content_over_media_gets_no_layers_for_it() {
    let rects = pill("pill-a", 0, 0) + &pill("pill-b", 10, 10);
    for source in [format!("ScrollView {{ {} }}", stack(&rects)), format!("ScrollView {{ VStack(spacing: 0) {{ {PHOTO} {} }} }}", pill("pill", 0, 0))] {
        let [off, on] = [0, LIFTS].map(|flags| {
            let app = App::open(&source, [300., 400.], flags, 0);
            crate::mac_display::slide_tests::raised(app.id, 1.)
        });
        assert_eq!(on, off);
        assert!(on.0.is_empty());
    }
}
