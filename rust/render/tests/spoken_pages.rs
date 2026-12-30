#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::{AccessHost, AccessNode, Allowed, Role, Told, ToldRole, identified_actions},
    controls::{
        actions::Tap,
        batch::{Input as Touch, TimedInput},
    },
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{Frame, SlotId, Trust},
    page::{AccessAction, Page, Surface},
    session::{Event, Input},
};

#[derive(Clone, Copy, Default)]
struct Reader {
    reads_sensitive: bool,
}

impl AccessHost for Reader {
    fn reads_sensitive(&self) -> bool {
        self.reads_sensitive
    }
}

impl TextHost for Reader {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: item.text.chars().count() as f64 * 8.,
                height: 16.,
            },
            reusable: true,
        }
    }

    fn segment_width(&mut self, text: &str, size: f32) -> Option<f64> {
        Some(text.chars().count() as f64 * f64::from(size) / 2.)
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

const VIEWPORT: Size = Size {
    width: 400.,
    height: 300.,
};

fn surface() -> Surface {
    Surface {
        viewport: VIEWPORT,
        accessibility: true,
        ..Surface::default()
    }
}

struct Heard {
    page: Page<'static>,
    reader: Reader,
}

impl Heard {
    fn open(source: &str) -> Self {
        Self::trusted(source, Trust::App)
    }

    fn trusted(source: &str, trust: Trust) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options)
            .unwrap_or_else(|error| panic!("{error:?}\n{source}"))
            .document
            .encoded()
            .unwrap();
        let mut reader = Reader::default();
        let page = Page::open_owned(&bytes, trust, &[], &[], surface(), &mut reader).unwrap();
        Self { page, reader }
    }

    fn reading_secrets(mut self) -> Self {
        self.reader.reads_sensitive = true;
        self
    }

    fn nodes(&mut self) -> Vec<AccessNode> {
        self.page.spoken_nodes(&self.reader).unwrap()
    }

    fn only(&mut self) -> AccessNode {
        let mut nodes = self.nodes();
        assert_eq!(nodes.len(), 1, "{nodes:?}");
        nodes.remove(0)
    }

    fn told(&mut self) -> Vec<Told> {
        let area = Frame {
            x: 0.,
            y: 0.,
            width: VIEWPORT.width,
            height: VIEWPORT.height,
        };
        let mut reader = self.reader;
        self.page
            .told(&self.reader, area, &mut reader)
            .unwrap()
            .unwrap()
    }

    fn set(&mut self, slot: u32, value: Input<'_>) {
        self.page
            .step(
                &[Event::Set(SlotId(slot), value)],
                &[],
                surface(),
                &mut self.reader,
            )
            .unwrap();
    }

    fn state(&self, slot: usize) -> String {
        let session = self.page.session();
        session.values().text(session.state()[slot]).unwrap()
    }

    fn tab(&mut self) {
        let next = TimedInput {
            time: 0.,
            event: Touch::Traverse { forward: true },
        };
        self.page
            .step_inputs(&[], &[next], surface(), &mut self.reader, |_, _, _| {
                Tap::default()
            })
            .unwrap();
    }

    fn offers(&self, id: &str) -> Vec<(AccessAction, String, Option<String>)> {
        let view = self.page.snapshot().unwrap();
        let instance = self.page.named_instance(id).unwrap();
        identified_actions(view.session, view.layout, instance)
            .unwrap()
            .into_iter()
            .map(|(offered, swipe)| (offered.action, offered.name, swipe))
            .collect()
    }

    fn names(&self, id: &str) -> Vec<String> {
        self.offers(id)
            .into_iter()
            .map(|(_, name, _)| name)
            .collect()
    }

    fn swipes(&self, id: &str) -> Vec<(String, String)> {
        self.offers(id)
            .into_iter()
            .filter_map(|(_, name, swipe)| Some((swipe?, name)))
            .collect()
    }

    fn act(&mut self, label: &str, action: AccessAction) -> bool {
        let view = self.page.snapshot().unwrap();
        let revision = view.revision;
        let Some(row) = view.access.iter().position(|node| node.label == label) else {
            return false;
        };
        self.page
            .accessibility_action(
                revision,
                row as u32,
                action,
                Tap::default(),
                &mut self.reader,
            )
            .unwrap()
    }

    fn allowed(&self, linked: bool) -> [bool; 3] {
        let view = self.page.snapshot().unwrap();
        let instance = self.page.named_instance("it").unwrap();
        let found = Allowed::for_item(view.session, instance, false, linked).unwrap();
        [Allowed::PRESS, Allowed::ADJUST, Allowed::EDIT].map(|action| found.has(action))
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|&(id, name)| (id.to_owned(), name.to_owned()))
        .collect()
}

#[test]
fn the_content_is_read_in_order_and_a_label_replaces_what_is_inside() {
    let row = Heard::open(
        r#"
HStack {
    Text("Language")
    VStack { Text("English"); Text("") }
    VStack { Text("not read") }.accessibilityLabel("Default")
    Text("gone").hidden()
    Text("skipped").accessibility(role: "none")
    ViewThatFits { Text("wide"); Text("narrow") }
}.onTap { }
"#,
    )
    .only();
    assert_eq!((row.role, row.on), (Role::Button, None));
    assert_eq!(row.label, "Language");
    assert_eq!(row.value.as_deref(), Some("English, Default, wide"));
    assert_eq!(row.help, "");
}

#[test]
fn sensitive_text_is_read_only_when_asked_for() {
    let source =
        r#"HStack { Text("Code"); Text("1234").accessibility(role: "sensitive") }.onTap { }"#;
    let row = Heard::open(source).only();
    assert_eq!((row.label.as_str(), row.value), ("Code", None));
    let row = Heard::open(source).reading_secrets().only();
    assert_eq!(
        (row.label.as_str(), row.value.as_deref()),
        ("Code", Some("1234"))
    );
}

#[test]
fn the_first_control_inside_gives_the_state() {
    for (content, role, on) in [
        (
            "Toggle(value: true); Toggle(value: false)",
            Role::Toggle,
            Some(true),
        ),
        (
            r#"Image("box").checkmark("check").selected(false)"#,
            Role::CheckBox,
            Some(false),
        ),
        (
            r#"Rect().accessibility(role: "radio").accessibilityValue("1")"#,
            Role::RadioButton,
            Some(true),
        ),
        (
            r#"Image("dot").checkmark("check").selected(true).accessibility(role: "radio", value: "0")"#,
            Role::RadioButton,
            Some(false),
        ),
        (
            r#"Rect().accessibility(role: "checkBox", value: "rare", selected: false)"#,
            Role::CheckBox,
            Some(false),
        ),
        (
            r#"Image("dot").checkmark("check").selected(true).accessibility(role: "radio")"#,
            Role::RadioButton,
            Some(true),
        ),
        (
            r#"Rect().accessibility(role: "checkBox"); Toggle(value: true)"#,
            Role::CheckBox,
            Some(false),
        ),
        ("VStack { Toggle(value: true) }", Role::Toggle, Some(true)),
        (
            r#"Image("photo"); Rect().accessibility(role: "button")"#,
            Role::Button,
            None,
        ),
    ] {
        let row = Heard::open(&format!(
            r#"HStack {{ Text("Sound"); {content} }}.onTap {{ }}"#
        ))
        .only();
        assert_eq!((row.role, row.on), (role, on), "{content}");
    }
}

#[test]
fn a_row_is_named_by_its_first_part_unless_it_has_a_label() {
    let source = r#"HStack { Text("Sound"); Text("Note").accessibilityHelp("Turns it off"); Text("›").accessibilityHelp("Later"); Toggle(value: true) }.onTap { }"#;
    let row = Heard::open(source).only();
    assert_eq!(
        (row.label.as_str(), row.value.as_deref()),
        ("Sound", Some("Note"))
    );
    assert_eq!(row.help, "Turns it off");
    let row = Heard::open(&format!(r#"{source}.accessibilityLabel("Alerts")"#)).only();
    assert_eq!((row.label.as_str(), row.value), ("Alerts", None));
}

#[test]
fn a_silent_view_is_withheld_and_a_sensitive_one_unless_it_is_read() {
    for (role, reads, heard) in [
        ("none", true, false),
        ("sensitive", false, false),
        ("sensitive", true, true),
        ("button", false, true),
    ] {
        let mut page = Heard::open(&format!(
            r#"VStack {{ Text("Pin").accessibility(role: "{role}") }}"#
        ));
        page.reader.reads_sensitive = reads;
        assert_eq!(!page.nodes().is_empty(), heard, "{role} {reads}");
    }
    assert_eq!(Heard::open(r#"VStack { Text("Pin") }"#).only().label, "Pin");
}

#[test]
fn a_role_tells_whether_the_views_inside_are_read_too() {
    for (role, exposes) in [
        ("groupWithChildren", true),
        ("buttonWithChildren", true),
        ("tabGroup", true),
        ("group", false),
        ("button", false),
    ] {
        assert_eq!(Role::exposes_children(role), exposes, "{role}");
        let source = format!(r#"VStack {{ Text("Inside") }}.accessibility("Box", role: "{role}")"#);
        let labels: Vec<_> = Heard::open(&source)
            .nodes()
            .into_iter()
            .map(|node| node.label)
            .collect();
        let expected: &[&str] = if exposes {
            &["Box", "Inside"]
        } else {
            &["Box"]
        };
        assert_eq!(labels, expected, "{role}");
    }
}

#[test]
fn a_focused_view_without_a_name_takes_the_name_of_its_row() {
    for (inside, role, label) in [
        (r#"TextField("")"#, Role::TextField, "Parent"),
        (
            "Rect().frame(width: 20, height: 20).onTap { }",
            Role::Button,
            "",
        ),
        (r#"TextField("Own")"#, Role::TextField, "Own"),
    ] {
        let mut page = Heard::open(&format!(
            r#"HStack {{ Text("Parent"); {inside} }}.onTap {{ }}"#
        ));
        page.tab();
        page.tab();
        let nodes = page.nodes();
        assert_eq!(
            (nodes.len(), nodes[0].label.as_str()),
            (2, "Parent"),
            "{inside}"
        );
        assert_eq!(
            (nodes[1].role, nodes[1].label.as_str()),
            (role, label),
            "{inside}"
        );
    }
}

#[test]
fn buttons_of_one_name_are_told_with_the_text_before_them() {
    let labels = |source: &str| -> Vec<_> {
        Heard::open(source)
            .told()
            .into_iter()
            .map(|row| row.label)
            .collect()
    };
    assert_eq!(
        labels(
            r#"VStack { Text("Files"); Button("Open") { }; Text("PHOTOS"); Button("Open") { }; Button("Open") { } }"#
        ),
        ["Files", "Files, Open", "PHOTOS", "Photos, Open", "Open"]
    );
    assert_eq!(
        labels(r#"VStack { Text("Files"); Button("Open") { } }"#),
        ["Files", "Open"]
    );
}

#[test]
fn a_text_with_a_value_is_told_as_one_label() {
    for (value, label) in [("Hello", "Hello"), ("Detail", "Hello, Detail")] {
        let rows = Heard::open(&format!(
            r#"VStack {{ Text("Hello").accessibilityValue("{value}") }}"#
        ))
        .told();
        let [row] = rows.as_slice() else {
            panic!("{rows:?}")
        };
        assert_eq!(
            (row.role, row.label.as_str(), row.value.as_str()),
            (ToldRole::Text, label, "")
        );
    }
}

#[test]
fn numbers_are_told_with_their_ends() {
    for (source, range) in [
        (
            "state v = 25\nSlider(value: $v, min: 10, max: 50)",
            [25., 10., 50.],
        ),
        ("Progress(0.4)", [0.4, 0., 1.]),
        (
            r#"StepSlider(value: 2, steps: ["A", "B", "C", "D"])"#,
            [2., 0., 3.],
        ),
    ] {
        let rows = Heard::open(source).told();
        assert_eq!(
            rows.iter().map(|row| row.range).collect::<Vec<_>>(),
            [Some(range)],
            "{source}"
        );
    }
}

#[test]
fn segments_are_told_one_by_one_under_the_name_of_their_group() {
    let told = |source: &str| -> Vec<_> {
        let rows = Heard::open(source).told().into_iter();
        rows.map(|row| (row.role, row.label, row.value, row.on))
            .collect()
    };
    let item = |title: &str, on| {
        (
            ToldRole::RadioButton,
            title.to_owned(),
            String::new(),
            Some(on),
        )
    };
    assert_eq!(
        told(
            r#"Segments(titles: ["Chats", "Contacts", "Calls"], selected: 1).accessibility("Sections")"#
        ),
        [
            (
                ToldRole::RadioGroup,
                "Sections".to_owned(),
                "Contacts".to_owned(),
                None
            ),
            item("Chats", false),
            item("Contacts", true),
            item("Calls", false),
        ]
    );
    assert_eq!(
        told(r#"Segments(titles: ["Chats", "Contacts"], selected: 0)"#),
        [item("Chats", true), item("Contacts", false)]
    );
}

#[test]
fn named_actions_keep_their_index_and_leave_out_empty_names() {
    let mut page = Heard::open(
        r#"
state on = true
state pick = 1
state name = "Ann"
state chosen = -1
Rect().id("view").accessibilityAction([on ? "" : "Install", name]) { chosen = action }
    .disabled(pick == 2).hidden(pick == 3).accessibilityLabel("card")
"#,
    );
    let ann = (AccessAction::Named(1), "Ann".to_owned(), None);
    assert_eq!(page.offers("view"), [ann.clone()]);
    assert!(!page.act("card", AccessAction::Named(0)));
    assert!(!page.act("card", AccessAction::Named(2)));
    assert!(page.act("card", AccessAction::Named(1)));
    assert_eq!(page.state(3), "1");
    page.set(0, Input::Bool(false));
    assert_eq!(page.names("view"), ["Install", "Ann"]);
    assert_eq!(page.offers("view")[1], ann);
    page.set(1, Input::Int(2));
    assert!(page.offers("view").is_empty());
    assert!(!page.act("card", AccessAction::Named(1)));
    page.set(1, Input::Int(3));
    assert!(page.nodes().is_empty());
    assert!(!page.act("card", AccessAction::Named(1)));
    page.set(1, Input::Int(1));
    page.set(2, Input::Text("Bob"));
    assert_eq!(page.names("view"), ["Install", "Bob"]);
}

#[test]
fn an_action_of_an_earlier_name_does_not_reach_the_next_one() {
    let mut page = Heard::open(
        r#"
state first = true
state chosen = -1
Rect().id("view").accessibilityAction([first ? "Read" : "", first ? "" : "Read"]) { chosen = action }.accessibilityLabel("card")
"#,
    );
    assert_eq!(
        page.offers("view"),
        [(AccessAction::Named(0), "Read".to_owned(), None)]
    );
    let old = page.page.snapshot().unwrap().revision;
    page.set(0, Input::Bool(false));
    assert_eq!(
        page.offers("view"),
        [(AccessAction::Named(1), "Read".to_owned(), None)]
    );
    assert!(
        !page
            .page
            .accessibility_action(
                old,
                0,
                AccessAction::Named(0),
                Tap::default(),
                &mut page.reader
            )
            .unwrap()
    );
    assert!(!page.act("card", AccessAction::Named(0)));
    assert!(page.act("card", AccessAction::Named(1)));
    assert_eq!(page.state(1), "1");
}

#[test]
fn a_row_offers_its_swipes_to_the_views_inside() {
    let mut page = Heard::open(
        r#"
state on = true
state pick = 1
state chosen = ""
HStack {
    VStack { Text("Anna").accessibilityAction("Mute") { }.id("title") }
}.reveal(leading: [["id": "pin", "title": on ? "Pin" : ""]], trailing: [["id": "mute", "title": "Mute"], ["id": "delete", "title": "Delete"]]) { chosen = action }
    .disabled(pick == 2).id("row")
"#,
    );
    assert_eq!(
        page.swipes("title"),
        pairs(&[("pin", "Pin"), ("delete", "Delete")])
    );
    assert_eq!(
        page.swipes("row"),
        pairs(&[("pin", "Pin"), ("mute", "Mute"), ("delete", "Delete")])
    );
    let delete = page
        .offers("title")
        .into_iter()
        .find(|(_, name, _)| name == "Delete")
        .unwrap()
        .0;
    assert!(page.act("Anna", delete));
    assert_eq!(page.state(2), "delete");
    page.set(0, Input::Bool(false));
    assert_eq!(
        page.swipes("row"),
        pairs(&[("mute", "Mute"), ("delete", "Delete")])
    );
    page.set(1, Input::Int(2));
    assert!(page.swipes("title").is_empty());
    assert!(page.swipes("row").is_empty());
    assert!(!page.act("Anna", delete));
}

#[test]
fn moves_come_first_then_swipes_then_the_steps_of_a_chart_then_named_actions() {
    let page = Heard::open(
        r#"
state range = [0.2, 0.8]
HStack {
    for name in ["a", "b"] key name {
        ChartPreview(type: .line, x: [1, 2, 3], series: [["values": [1, 2, 3]]], range: $range).frame(width: 100, height: 40)
            .accessibilityAction(["", "Pin"]) { }
            .reveal(leading: [["id": "read", "title": "Read"]], trailing: [["id": "pin", "title": "Pin"]]) { }.id(name)
    }.onMove { range = [0, 1] }
}
"#,
    );
    let offers = page.offers("b");
    assert_eq!(
        offers
            .iter()
            .map(|(_, name, _)| name.as_str())
            .collect::<Vec<_>>(),
        [
            "Move Earlier",
            "Read",
            "Shorter Period",
            "Longer Period",
            "Reset Range",
            "Pin"
        ]
    );
    assert_eq!(offers[0].0, AccessAction::MoveBack);
    assert_eq!(
        (offers[1].0, offers[1].2.as_deref()),
        (AccessAction::Swipe(0), Some("read"))
    );
    assert_eq!(offers[5].0, AccessAction::Named(1));
}

#[test]
fn a_swipe_without_a_title_is_read_by_its_id_and_an_empty_one_is_left_out() {
    let page = Heard::open(
        r#"
Rect().reveal(leading: [["id": "Read", "icon": "eye", "color": .red], ["id": "skip", "title": ""]],
    trailing: [["id": "later", "title": "Later", "destructive": true]]) { }.id("row")
"#,
    );
    assert_eq!(
        page.swipes("row"),
        pairs(&[("Read", "Read"), ("later", "Later")])
    );
}

#[test]
fn a_disabled_view_inside_a_row_still_offers_the_swipes_of_the_row() {
    let page = Heard::open(
        r#"
HStack {
    Text("Anna").id("title").disabled(true)
}.reveal(trailing: [["id": "delete", "title": "Delete"]]) { }
"#,
    );
    assert_eq!(page.names("title"), ["Delete"]);
}

#[test]
fn only_swipes_with_buttons_are_offered() {
    let delete = r#"reveal(trailing: [["id": "delete", "title": "Delete"]]"#;
    for source in [
        r#"Rect().id("row")"#.to_owned(),
        format!(r#"Rect().{delete}, drag: true) {{ }}.id("row")"#),
        format!(r#"Rect().disabled(true).{delete}) {{ }}.id("row")"#),
    ] {
        assert!(Heard::open(&source).offers("row").is_empty(), "{source}");
    }
    assert_eq!(
        Heard::open(&format!(r#"Rect().{delete}) {{ }}.id("row")"#)).names("row"),
        ["Delete"]
    );
}

#[test]
fn a_press_needs_a_control_a_trusted_action_or_a_link() {
    let link = r#"Text("[Terms](terms)").markdown()"#;
    for (source, trust, linked, press) in [
        ("Rect()", Trust::App, false, false),
        ("Rect().onTap { }", Trust::App, false, true),
        ("Rect().onAccessibilityPress { }", Trust::App, false, true),
        ("Rect().onAccessibilityPress { }", Trust::User, false, false),
        (
            "Rect().onAccessibilityPress { }",
            Trust::Untrusted,
            false,
            false,
        ),
        (
            "Rect().onAccessibilityPress { }.disabled(true)",
            Trust::App,
            false,
            false,
        ),
        (
            "Rect().onTap { }.onAccessibilityPress { }.disabled(true)",
            Trust::User,
            false,
            true,
        ),
        (link, Trust::User, true, true),
        (link, Trust::App, false, false),
        (&format!("{link}.disabled(true)"), Trust::App, true, false),
    ] {
        let page = Heard::trusted(&format!(r#"{source}.id("it")"#), trust);
        assert_eq!(
            page.allowed(linked)[0],
            press,
            "{source} {trust:?} {linked}"
        );
    }
}

#[test]
fn sliders_steps_and_adjustable_views_take_an_adjustment() {
    let adjustable = "state on = false\nRect().accessibilityAdjustable(increment: { on = true }, decrement: { on = false })";
    for (source, adjusts, edits) in [
        ("state v = 0.5\nSlider(value: $v)", true, true),
        (
            "state v = 0.5\nSlider(value: $v).disabled(true)",
            false,
            false,
        ),
        ("state v = 0.5\nSlider(v)", false, false),
        (
            "state pick = 1\nStepSlider(value: pick, steps: [\"S\", \"M\"])",
            false,
            false,
        ),
        (
            "state pick = 1\nStepSlider(value: pick, steps: [\"S\", \"M\"]).onChange { pick = newValue }",
            true,
            true,
        ),
        (adjustable, true, false),
        (&format!("{adjustable}.disabled(true)"), false, false),
    ] {
        let page = Heard::open(&format!(r#"{source}.id("it")"#));
        assert_eq!(page.allowed(false)[1..], [adjusts, edits], "{source}");
    }
}
