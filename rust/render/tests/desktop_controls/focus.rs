use crate::{
    desktop_input::{Screen, at},
    pointer::surface,
};
use loom_runtime::{
    controls::batch::Input as Touch, layout::box_model::Size, model::Frame, session::Input,
};

fn show(source: &str) -> Screen {
    Screen::open(source, surface(300., 200.))
}

impl Screen {
    fn named(&self, id: &str) -> u32 {
        self.page
            .named_instance(id)
            .unwrap_or_else(|| panic!("{id}"))
    }

    fn id_of(&self, instance: u32) -> String {
        let session = self.page.session();
        let node = &session.instances()[instance as usize];
        let mut properties = node.properties.slice(session.properties()).unwrap().iter();
        properties
            .find(|property| property.key == 48)
            .map_or(String::new(), |property| {
                session.values().text(property.value).unwrap()
            })
    }

    fn next(&mut self, from: Option<u32>, forward: bool) -> Option<u32> {
        self.page.tab_stop(from, forward).unwrap()
    }

    fn stops(&mut self, forward: bool) -> Vec<u32> {
        let mut stops = Vec::new();
        while let Some(next) = self
            .next(stops.last().copied(), forward)
            .filter(|next| stops.first() != Some(next))
        {
            assert!(!stops.contains(&next), "{}", self.id_of(next));
            stops.push(next);
        }
        stops
    }

    fn order(&mut self) -> Vec<String> {
        self.stops(true)
            .into_iter()
            .map(|stop| self.id_of(stop))
            .collect()
    }

    fn widen(&mut self, width: f64) {
        self.surface.viewport = Size {
            width,
            ..self.surface.viewport
        };
        self.frame();
    }

    fn ring(&mut self, id: &str) -> Option<Frame> {
        let at = self.page.named_instance(id)?;
        self.page.tab_ring(at, None).map(|ring| ring.frame)
    }

    pub fn area(&self, id: &str) -> Frame {
        let layout = self.page.snapshot().unwrap().layout;
        layout.layout.tree.n(self.element(id)).frame
    }
}

fn around(frame: Frame) -> Frame {
    Frame {
        x: frame.x - 3.,
        y: frame.y - 3.,
        width: frame.width + 6.,
        height: frame.height + 6.,
    }
}

#[test]
fn tab_visits_the_selected_page_of_a_pager_also_through_a_repeating_group() {
    let mut screen = show(
        r#"
        state page = 0
        VStack {
            TextField("Before").id("before")
            Pager(selection: $page) {
                for i in range(2) { VStack { TextField("Edit").id("field\(i)") } }
            }.frame(height: 80)
            Button("After") {}.id("after")
        }"#,
    );
    assert_eq!(screen.order(), ["before", "field0", "after"]);
    let field = screen.named("field0");
    assert!(screen.page.tab_visible(field));
    screen.set("page", Input::Int(1));
    screen.frame();
    assert!(
        screen
            .page
            .named_instance("field0")
            .is_none_or(|field| !screen.page.tab_visible(field))
    );
    assert_eq!(screen.order(), ["before", "field1", "after"]);
    let [first, last] = ["before", "after"].map(|id| Some(screen.named(id)));
    assert_eq!(screen.next(Some(field), false), last);
    assert_eq!(screen.next(last, true), first);
    assert_eq!(screen.next(first, false), last);
    assert_eq!(show("Text(\"Nothing\")").next(None, true), None);
}

#[test]
fn a_focused_field_is_named_by_itself_or_the_nearest_view_around_it() {
    let mut screen = show(
        r#"
        VStack {
            VStack {
                TextField("First")
                TextField("Second").id("input")
            }.id("group")
        }.id("outer")"#,
    );
    let stops = screen.stops(true);
    let named = stops.into_iter().map(|stop| {
        screen.input(&[Touch::Focus(Some(stop))]);
        screen.page.paste_target().unwrap().unwrap().0.to_owned()
    });
    assert_eq!(named.collect::<Vec<_>>(), ["group", "input"]);
}

#[test]
fn the_shown_alternative_and_opting_out_of_tab_are_independent() {
    let mut screen = show(
        r#"
        state include = true
        ViewThatFits {
            VStack { TextField("Wide").id("wide") }.frame(minWidth: 500)
            VStack { TextField("Narrow").id("narrow") }.focusable(include)
        }"#,
    );
    assert_eq!(screen.order(), ["narrow"]);
    screen.set("include", Input::Bool(false));
    screen.frame();
    assert!(screen.order().is_empty());
    let narrow = screen.named("narrow");
    assert!(screen.page.tab_visible(narrow));
    screen.widen(600.);
    assert!(
        screen
            .page
            .named_instance("narrow")
            .is_none_or(|narrow| !screen.page.tab_visible(narrow))
    );
    assert_eq!(screen.order(), ["wide"]);
}

#[test]
fn the_controls_of_a_tappable_row_follow_the_row() {
    let mut screen = show(
        r#"
        state on = false
        List(spacing: 0) {
            for i in range(2) key i {
                HStack {
                    Button("Accept") {}.id("accept\(i)")
                    Text("Decline").onTap {}.id("decline\(i)")
                    Toggle(isOn: $on).onTap {}.id("toggle\(i)")
                    TextField("Name").id("field\(i)")
                    Button("Off") {}.disabled(true).id("off\(i)")
                    Button("Mouse") {}.focusable(false).id("mouse\(i)")
                }.onTap {}.id("row\(i)")
            }
        }"#,
    );
    let names = [0, 1].map(|row| {
        ["row", "accept", "decline", "toggle", "field"].map(|name| format!("{name}{row}"))
    });
    assert_eq!(screen.order(), names.concat());
}

#[test]
fn shift_tab_visits_the_rows_and_their_controls_in_reverse() {
    let mut screen = show(
        r#"
        VStack {
            for i in range(2) key i {
                HStack {
                    Text("Name")
                    Button("Accept") {}.id("accept\(i)")
                    Button("Dismiss") {}.id("dismiss\(i)")
                }.onTap {}.id("row\(i)")
            }
            HStack { Text("Plain") }.onTap {}.id("plain")
        }"#,
    );
    assert_eq!(
        screen.order(),
        [
            "row0", "accept0", "dismiss0", "row1", "accept1", "dismiss1", "plain"
        ]
    );
    let forward = screen.stops(true);
    let mut backward = screen.stops(false);
    backward.reverse();
    assert_eq!(backward, forward);
}

#[test]
fn views_hidden_from_screen_readers_are_no_tab_stops() {
    let mut screen = show(
        r#"
        ZStack {
            Rect().onTap {}.accessibility(role: "none").id("dim")
            VStack {
                HStack {
                    Button("Inner") {}.id("inner")
                    TextField("Search").id("search")
                }.accessibility(role: "none").id("decor")
                Button("Close") {}.id("close")
            }
        }"#,
    );
    assert_eq!(screen.order(), ["search", "close"]);
}

#[test]
fn the_ring_lies_where_the_control_is_drawn_and_not_outside_its_scroll_view() {
    let ring = |list: &str, button: &str| {
        let source = format!(
            r#"ScrollView {{ VStack(spacing: 0) {{ Button("Close") {{}}.frame(width: 40, height: 20).id("close"){button} }} }}{list}"#
        );
        let mut screen = show(&source);
        (screen.area("close"), screen.ring("close"))
    };
    let (frame, still) = ring("", "");
    assert_eq!((frame.y, frame.width, frame.height), (0., 40., 20.));
    assert_eq!(still, Some(around(frame)));
    let (_, moved) = ring(".offset(x: 10, y: 30)", "");
    assert_eq!(
        moved,
        Some(around(Frame {
            x: frame.x + 10.,
            y: frame.y + 30.,
            ..frame
        }))
    );
    assert_eq!(ring("", ".offset(x: 0, y: 500)").1, None);
}

#[test]
fn a_hidden_or_removed_control_has_no_ring() {
    let mut screen = show(
        r#"
        state own = false
        state outer = false
        state shown = true
        ScrollView { VStack(spacing: 0) { if shown { HStack { Button("Close") {}.id("close").hidden(own) }.hidden(outer) } } }"#,
    );
    let mut ring = |name: &str, value: bool| {
        screen.set(name, Input::Bool(value));
        screen.frame();
        screen.ring("close")
    };
    assert!(ring("own", false).is_some());
    for name in ["own", "outer"] {
        assert_eq!(ring(name, true), None, "{name}");
        assert!(ring(name, false).is_some(), "{name}");
    }
    assert_eq!(ring("shown", false), None);
}

#[test]
fn a_nested_control_is_brought_into_view_from_the_inside_out() {
    let mut screen = show(
        r#"
        ScrollView {
            VStack(spacing: 0) {
                Rect().frame(height: 220)
                ScrollView {
                    VStack(spacing: 0) {
                        Rect().frame(height: 160)
                        Button("Nested") {}.frame(height: 32).id("nested")
                        Rect().frame(height: 160)
                    }.fillWidth()
                }.frame(height: 96).id("inner")
                Rect().frame(height: 400)
            }.fillWidth()
        }.id("outer")"#,
    );
    assert_eq!(screen.ring("nested"), None);
    let nested = screen.named("nested");
    let moved: Vec<_> = screen
        .page
        .tab_reveal(nested)
        .unwrap()
        .into_iter()
        .map(|(at, _)| screen.id_of(at))
        .collect();
    assert_eq!(moved, ["inner", "outer"]);
    screen.input(&[Touch::Traverse { forward: true }, Touch::RevealFocus]);
    screen.frame();
    let ring = screen.page.tab_ring(nested, None).unwrap();
    assert_eq!(
        (ring.frame.y + ring.frame.height, ring.frame.height),
        (195., 38.)
    );
    assert!(ring.radius >= 4.);
}

#[test]
fn a_button_in_a_pinned_header_has_its_ring_where_the_header_is_drawn() {
    let mut screen = show(
        r#"
        state rows = map(range(100), i => ["id": i, "header": i % 50 == 0])
        ScrollView { List(spacing: 0) { for r in rows key r.id {
            if r.header { HStack { Button("Clear") { }.id("clear-\(r.id)") }.frame(height: 30).fillWidth().sticky() }
            else { Text("Row \(r.id)").frame(height: 30).fillWidth() }
        } } }.id("list")"#,
    );
    let still = screen.ring("clear-0").unwrap();
    screen.scroll(at(150., 100.), 0., -600., true);
    screen.frame();
    assert_eq!(screen.offset("list").y, 600.);
    let ring = screen.ring("clear-0").unwrap();
    assert!(
        ring.y + 3. >= 0. && ring.y + ring.height - 3. <= 30.,
        "{ring:?}"
    );
    assert_eq!(ring, still);
    let clear = screen.named("clear-0");
    assert!(screen.page.tab_reveal(clear).unwrap().is_empty());
}

#[test]
fn rows_are_visited_in_the_order_of_the_document_however_they_came() {
    let source = r#"
        state rows = map(range(100), i => ["id": i, "title": "Row \(i)"])
        on rename(i) { rows[i].title = "Renamed" }
        on insert() { rows = [["id": 100, "title": "New"]] + rows }
        ScrollView { List(spacing: 0) { for r in rows key r.id { Button(r.title) { emit("open", r.id) }.frame(height: 40).id("r\(r.id)") } } }.id("list")"#;
    let place = |name: &String| name[1..].parse::<i64>().unwrap();
    let mut screen = show(source);
    for to in [400., 200., 80.] {
        let by = screen.offset("list").y - to;
        screen.scroll(at(150., 100.), 0., by, true);
        screen.frame();
        let order: Vec<_> = screen.order().iter().map(place).collect();
        assert!(
            order.is_sorted() && order.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "{order:?}"
        );
        assert!(
            [0, 4]
                .iter()
                .all(|row| order.contains(&(to as i64 / 40 + row))),
            "{to} {order:?}"
        );
    }
    let mut screen = show(source);
    let before = screen.order();
    assert_eq!(before[..5], ["r0", "r1", "r2", "r3", "r4"]);
    screen.send("rename", &[1]);
    screen.frame();
    assert_eq!(screen.order(), before);
    screen.send("insert", &[]);
    screen.frame();
    assert_eq!(screen.order()[..5], ["r100", "r0", "r1", "r2", "r3"]);
}
