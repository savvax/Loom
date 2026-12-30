use super::{LivePage, PageHandle, find, frame::Writer, pointer_tests::Host, queries, state_tests::PointerPage};
use loom_runtime::{
    layout::tree::Kind,
    model::SlotId,
    session::{Event, HostRows, Input},
};

const HOVER_COLOR: u8 = 1;
const CURSOR: u8 = 2;
const MARKUP: u8 = 4;
const SELECTABLE: u8 = 8;
const TEXT_ACTIONS: u8 = 16;

struct Page {
    host: PointerPage,
    list: Option<u32>,
    revision: Option<i64>,
    flags: u8,
}

fn u32_field(bytes: &mut &[u8]) -> u32 {
    u32::from_le_bytes(bytes.split_off(..4).unwrap().try_into().unwrap())
}

impl Page {
    fn open(source: &str) -> Self {
        let host = PointerPage::at_size(source, 0, [300, 4000], 1., 0);
        let mut page = Self { host, list: None, revision: None, flags: 0 };
        page.list = page.with(|view| {
            let session = view.page.session();
            session.instances().iter().find(|item| session.lazy_rows(item.identity).is_some()).map(|item| item.node.0)
        });
        if page.list.is_some() {
            page.realize(&[]);
        }
        page
    }

    fn with<T>(&self, work: impl FnOnce(&mut LivePage) -> T) -> T {
        let handle = find::<PageHandle>(self.host.0).unwrap();
        let mut guard = handle.lock().unwrap();
        work(guard.as_mut().unwrap())
    }

    fn realize(&mut self, rows: &[u32]) {
        let rows = HostRows::sparse(self.list.unwrap(), rows.to_vec()).unwrap();
        self.with(|view| {
            view.page.set_host_rows(vec![rows]);
            view.page.step(&[], &[], view.surface, &mut Host).unwrap();
        });
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        self.with(|view| {
            let session = view.page.session();
            let slot = session.document().slots.iter().position(|slot| session.values().string(slot.name).unwrap() == name).unwrap();
            view.page.step(&[Event::Set(SlotId(slot as u32), value)], &[], view.surface, &mut Host).unwrap();
        });
    }

    fn turn(&mut self, names: &[&str], on: bool) {
        names.iter().for_each(|name| self.set(name, Input::Bool(on)));
    }

    fn read(&mut self, command: &str) -> Vec<u8> {
        let since = self.revision.map_or(Input::Null, Input::Int);
        let bytes = queries::query(self.host.0, &[Input::Text(command), since]).unwrap();
        let revision = i64::from_le_bytes(bytes[16..24].try_into().unwrap());
        if self.revision == Some(revision) { assert_eq!(bytes.len(), 24); }
        self.revision = Some(revision);
        bytes
    }

    fn tree<'a>(&self, packet: &'a [u8]) -> &'a [u8] {
        let mut bytes = &packet[25..];
        let count = u32_field(&mut bytes) as usize;
        assert!(count > 0);
        for index in 0..count {
            let flags = bytes.split_off(..13).unwrap()[12];
            if flags & 16 != 0 { bytes = &bytes[8..]; }
            if flags & 1 != 0 {
                self.with(|view| {
                    let session = view.page.session();
                    let mut key = Writer(Vec::new());
                    key.value(session.values(), session.instances()[index].row_key.unwrap(), 0).unwrap();
                    bytes = bytes.strip_prefix(key.0.as_slice()).unwrap();
                });
            }
            if flags & 4 != 0 {
                let rows = u32_field(&mut bytes) as usize;
                bytes = &bytes[4 * rows..];
            }
        }
        bytes
    }

    fn census(&mut self) -> u8 {
        let bytes = self.read("hostElements");
        if bytes.len() > 24 {
            let (flags, root) = self.tree(&bytes).split_first().unwrap();
            assert!(root.len() >= 4);
            self.flags = *flags;
        }
        self.flags
    }

    fn built(&self) -> Vec<u32> {
        self.with(|view| view.page.session().instances().iter().filter_map(|item| item.row_index).collect())
    }
}

#[test]
fn the_host_receives_the_census_before_a_fresh_or_kept_root() {
    let source = r#"
        state pick = false
        VStack {
            for i in range(2) {
                Text("row \(i)").cursor(i == 1 ? "crosshair" : "").selectable(i == 0 && pick)
            }
        }
    "#;
    let (mut full, mut host) = (Page::open(source), Page::open(source));
    for (pick, expected) in [(None, CURSOR), (Some(true), CURSOR | SELECTABLE), (Some(false), CURSOR)] {
        if let Some(on) = pick {
            full.turn(&["pick"], on);
            host.turn(&["pick"], on);
        }
        let placed = full.read("elements");
        let hosted = host.read("hostElements");
        assert!(host.with(|view| view.projection.is_some()));
        let mut a = full.tree(&placed);
        let (&census, mut b) = host.tree(&hosted).split_first().unwrap();
        assert_eq!(census, expected);
        let count = u32::from_le_bytes(placed[25..29].try_into().unwrap());
        assert_eq!(placed[24..29], hosted[24..29]);
        let mut fresh = 0;
        let mut kept_texts = Vec::new();
        for index in 0..count {
            let parent = u32_field(&mut a);
            if index == 0 {
                assert_eq!(parent, 0);
            } else {
                assert!(parent < index);
                assert_eq!(u32_field(&mut b), parent);
            }
            let node = u32_field(&mut a);
            assert_eq!(u32_field(&mut b), node);
            if index == 0 { assert_eq!(node == u32::MAX, pick.is_some()); }
            if host.with(|view| view.page.session().instances()[index as usize].kind == Kind::Text as u8) {
                kept_texts.push(node == u32::MAX);
            }
            if node == u32::MAX { continue; }
            fresh += 1;
            assert_eq!(a[0], b[0]);
            a = &a[38..];
            b = &b[1..];
            let length = u32_field(&mut a);
            assert_eq!(u32_field(&mut b), length);
            assert_eq!(a.split_off(..length as usize).unwrap(), b.split_off(..length as usize).unwrap());
        }
        assert!(a.is_empty() && b.is_empty());
        assert_eq!(kept_texts, [false, pick.is_some()]);
        assert!(fresh > 0);
        assert_eq!(placed.len() - hosted.len(), 37 * fresh + 3);
        assert_eq!(host.read("hostElements").len(), 24);
        assert_eq!(full.read("elements").len(), 24);
    }
}

#[test]
fn the_census_uses_inspected_styles_even_when_nothing_can_be_hit() {
    for (source, expected) in [
        (r#"Text("hidden").selectable().cursor("custom").hidden()"#, SELECTABLE | CURSOR),
        (r##"Text("clear").hoverColor("#00000000").frame(width: 0, height: 0)"##, HOVER_COLOR),
        (r#"Rect().hoverColor("none").cursor("")"#, 0),
        (r#"Rect().cursor(false)"#, CURSOR),
        (r#"Rect().cursor(0)"#, CURSOR),
        (r#"Text("plain").markdown("")"#, 0),
        (r#"Text("plain").markdown(["weight": ""])"#, 0),
        (r#"Text("link").markdown(["weight": "", "links": true])"#, MARKUP),
        (r#"Text("default").markdown(["links": false])"#, MARKUP),
        (r#"Text(spans: [])"#, MARKUP),
        (r#"Text("disabled").disabled().onTextAction {}"#, TEXT_ACTIONS),
    ] {
        assert_eq!(Page::open(source).census(), expected, "{source}");
    }
}

#[test]
fn a_plain_page_asks_nothing_of_the_pointer() {
    let mut page = Page::open(r#"
        VStack {
            Text("plain")
            Rect().frame(width: 20, height: 20)
        }
    "#);
    assert_eq!(page.census(), 0);
}

#[test]
fn views_count_while_their_condition_holds() {
    let mut page = Page::open(r##"
        state extras = false
        VStack {
            Text("plain")
            if extras {
                Rect().frame(width: 20, height: 20).cursor("pointingHand").hoverColor("#00ff00")
                Text("pick").selectable()
            }
        }
    "##);
    for (extras, census) in [(false, 0), (true, CURSOR | HOVER_COLOR | SELECTABLE), (false, 0)] {
        page.set("extras", Input::Bool(extras));
        assert_eq!(page.census(), census);
    }
}

#[test]
fn a_new_style_keeps_what_any_view_still_needs() {
    let mut page = Page::open(r##"
        state first = false
        state second = false
        state pointer = false
        state rich = false
        state pick = false
        state act = false
        VStack {
            Rect().frame(width: 20, height: 20).hoverColor(first ? "#00ff00" : "none")
            Rect().frame(width: 20, height: 20).hoverColor(second ? "#00ff00" : "none")
            Rect().frame(width: 20, height: 20).cursor(pointer ? "pointingHand" : "")
            Text("**bold**").markdown(rich)
            Text("pick").selectable(pick)
            if act { Text("go").onTextAction { first = false } }
        }
    "##);
    assert_eq!(page.census(), 0);
    page.turn(&["first", "second", "pointer", "rich", "pick", "act"], true);
    assert_eq!(page.census(), HOVER_COLOR | CURSOR | MARKUP | SELECTABLE | TEXT_ACTIONS);
    page.turn(&["first", "rich"], false);
    assert_eq!(page.census(), HOVER_COLOR | CURSOR | SELECTABLE | TEXT_ACTIONS);
    page.turn(&["second", "pointer", "pick", "act"], false);
    assert_eq!(page.census(), 0);
}

#[test]
fn spans_and_a_step_slider_count() {
    let mut page = Page::open(r#"
        state spans = false
        state slider = false
        VStack {
            if spans { Text(spans: [["text": "span"]]) }
            if slider { StepSlider(value: 0, steps: ["a", "b"]) }
        }
    "#);
    assert_eq!(page.census(), 0);
    page.turn(&["spans"], true);
    assert_eq!(page.census(), MARKUP);
    let texts = |page: &Page| -> Vec<_> {
        page.with(|view| view.page.session().instances().iter().filter(|item| item.kind == Kind::Text as u8).map(|item| item.identity).collect())
    };
    let shown = texts(&page);
    assert_eq!(shown.len(), 1);
    page.turn(&["slider"], true);
    assert_eq!(page.census(), MARKUP | CURSOR);
    assert_eq!(texts(&page), shown);
    page.turn(&["spans", "slider"], false);
    assert_eq!(page.census(), 0);
    assert_eq!(texts(&page), []);
}

#[test]
fn rows_of_a_long_list_count_only_while_they_are_built() {
    let mut page = Page::open(r##"
        ScrollView {
            List(spacing: 0) {
                for i in range(40) {
                    if i == 30 {
                        Text("Pending").frame(height: 40).cursor("pointingHand").hoverColor("#112233")
                    } else {
                        Rect().frame(height: 40)
                    }
                }
            }
        }
    "##);
    for (rows, census) in [(&[][..], 0), (&[30][..], CURSOR | HOVER_COLOR), (&[][..], 0), (&[29][..], 0)] {
        page.realize(rows);
        assert_eq!((page.built(), page.census()), (rows.to_vec(), census));
    }
}

#[test]
fn a_row_that_takes_the_place_of_another_counts_again() {
    let mut page = Page::open(r##"
        ScrollView {
            List(spacing: 0) {
                for i in range(24) {
                    VStack {
                        Text("row \(i)").selectable().cursor("pointingHand")
                        Text("**link**").markdown()
                        Rect().frame(width: 20, height: 20).hoverColor("#abcdef")
                        Text("act").onTextAction { }
                    }
                }
            }
        }
    "##);
    let all = CURSOR | HOVER_COLOR | MARKUP | SELECTABLE | TEXT_ACTIONS;
    for (rows, census) in [(&[0][..], all), (&[][..], 0), (&[1][..], all), (&[2][..], all)] {
        page.realize(rows);
        assert_eq!((page.built(), page.census()), (rows.to_vec(), census));
    }
}

#[test]
fn a_row_counts_what_its_own_item_has() {
    let mut page = Page::open(r##"
        state items = []
        ScrollView {
            List(spacing: 0) {
                for it in items key it.id {
                    Text("row").cursor(it.cursor ? "pointingHand" : "").hoverColor(it.hover ? "#00ff00" : "none").selectable(it.pick)
                }
            }
        }
    "##);
    let fields: Vec<_> = (0..16).map(|i| [
        ("id", Input::Int(i)), ("cursor", Input::Bool(i % 2 == 0)), ("hover", Input::Bool(i % 3 == 0)), ("pick", Input::Bool(i % 4 == 0)),
    ]).collect();
    let items: Vec<_> = fields.iter().map(|fields| Input::Record(fields)).collect();
    page.set("items", Input::List(&items));
    for (rows, census) in [
        (&[0][..], CURSOR | HOVER_COLOR | SELECTABLE), (&[][..], 0), (&[1][..], 0), (&[2][..], CURSOR), (&[3][..], HOVER_COLOR), (&[4][..], CURSOR | SELECTABLE),
    ] {
        page.realize(rows);
        assert_eq!((page.built(), page.census()), (rows.to_vec(), census));
    }
}

#[test]
fn views_that_overlap_count_until_the_last_one_leaves() {
    let mut page = Page::open(r##"
        state inner = true
        state outer = true
        ZStack {
            if outer {
                Rect().frame(width: 80, height: 80).hoverColor("#111111").cursor("pointingHand")
                if inner {
                    Rect().frame(width: 40, height: 40).hoverColor("#222222").cursor("crosshair")
                }
            }
        }
    "##);
    assert_eq!(page.census(), HOVER_COLOR | CURSOR);
    page.turn(&["inner"], false);
    assert_eq!(page.census(), HOVER_COLOR | CURSOR);
    page.turn(&["outer"], false);
    assert_eq!(page.census(), 0);
}

#[test]
fn a_replaced_list_counts_its_new_rows() {
    let mut page = Page::open(r#"
        state names = ["a", "b"]
        VStack {
            for n in names key n {
                Text(n).cursor("pointingHand")
            }
        }
    "#);
    assert_eq!(page.census(), CURSOR);
    page.set("names", Input::List(&[]));
    assert_eq!(page.census(), 0);
    page.set("names", Input::List(&[Input::Text("c")]));
    assert_eq!(page.census(), CURSOR);
}

#[test]
fn a_cleared_long_list_counts_nothing_until_it_has_rows_again() {
    let mut page = Page::open(r##"
        state items = [1, 2, 3, 4]
        ScrollView {
            List {
                for i in items {
                    Text("row").cursor("pointingHand").hoverColor("#333333")
                }
            }
        }
    "##);
    page.realize(&[0, 1]);
    assert_eq!((page.built(), page.census()), (vec![0, 1], CURSOR | HOVER_COLOR));
    page.realize(&[]);
    assert_eq!(page.census(), 0);
    page.set("items", Input::List(&[]));
    assert_eq!(page.census(), 0);
    page.set("items", Input::List(&[Input::Int(9)]));
    page.realize(&[0]);
    assert_eq!((page.built(), page.census()), (vec![0], CURSOR | HOVER_COLOR));
}

#[test]
fn the_size_of_a_page_does_not_change_what_it_asks() {
    let open = |count: usize| Page::open(&format!(r##"
        VStack {{
            for i in range({count}) {{
                Text("row \(i)")
            }}
            Text("hot").cursor("pointingHand").hoverColor("#ff0000")
        }}
    "##));
    let (mut small, mut large) = (open(8), open(400));
    let count = |page: &Page| page.with(|view| view.page.session().instances().len());
    assert!(count(&large) > count(&small) * 10);
    assert_eq!([small.census(), large.census()], [CURSOR | HOVER_COLOR; 2]);
}

#[test]
fn built_replaced_and_restyled_rows_keep_the_count_exact() {
    let mut page = Page::open(r##"
        state items = []
        state extra = false
        VStack {
            if extra { Text("chrome").selectable() }
            ScrollView {
                List {
                    for it in items key it.id {
                        Text("row").cursor(it.hot ? "pointingHand" : "").hoverColor(it.hot ? "#010101" : "none")
                    }
                }
            }
        }
    "##);
    let fields: Vec<_> = (0..20).map(|i| [("id", Input::Int(i)), ("hot", Input::Bool(i % 2 == 0))]).collect();
    let items: Vec<_> = fields.iter().map(|fields| Input::Record(fields)).collect();
    page.set("items", Input::List(&items));
    let mut shows = |rows: std::ops::Range<u32>, extra: bool, census: u8| {
        let rows: Vec<_> = rows.collect();
        page.realize(&rows);
        page.turn(&["extra"], extra);
        assert_eq!((page.built(), page.census()), (rows, census));
    };
    let hot = CURSOR | HOVER_COLOR;
    shows(0..6, false, hot);
    shows(0..0, false, 0);
    shows(6..12, false, hot);
    shows(6..12, true, hot | SELECTABLE);
    shows(0..0, true, SELECTABLE);
    shows(1..8, true, hot | SELECTABLE);
}
