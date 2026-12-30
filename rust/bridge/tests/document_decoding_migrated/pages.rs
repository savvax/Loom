use loom_compiler::{
    Document, Options, PropKey, Trust as CompileTrust, compile, libraries::Libraries,
};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        tree::Kind,
    },
    model::{SlotId, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input, Session},
};

struct Host;

impl AccessHost for Host {}

impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size::default(),
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

pub fn compiled(source: &str, trust: CompileTrust) -> Document {
    let options = Options {
        trust,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document
}

fn state(session: &Session<'_>, name: &str) -> Value {
    let document = session.document();
    let slot = document
        .slots
        .iter()
        .position(|slot| document.constants.string(slot.name) == Some(name))
        .unwrap();
    session.state()[slot]
}

fn set(session: &mut Session<'_>, name: &str, value: i64) {
    let document = session.document();
    let slot = document
        .slots
        .iter()
        .position(|slot| document.constants.string(slot.name) == Some(name))
        .unwrap();
    let before = session.revision();
    session
        .step(&[Event::Set(SlotId(slot as u32), Input::Int(value))])
        .unwrap();
    assert!(session.revision() > before);
    assert!(session.changed().is_none_or(|changed| !changed.is_empty()));
}

fn texts(session: &Session<'_>) -> Vec<String> {
    let labels = session
        .instances()
        .iter()
        .filter(|item| item.kind == Kind::Text as u8);
    labels
        .map(|item| {
            let props = item.properties.slice(session.properties()).unwrap();
            let text = props
                .iter()
                .find(|prop| prop.key == PropKey::Text as u16)
                .unwrap();
            session.values().text(text.value).unwrap()
        })
        .collect()
}

#[test]
fn a_reloaded_screen_uses_its_own_modifiers_and_handlers() {
    let screen = |row: &str| {
        let source = format!(
            "state n = 1\nstate shown = 0\nScrollView {{ List {{ for r in [1, 2, 3] key r {{ {row} }} }} }}"
        );
        compiled(&source, CompileTrust::App)
    };
    let opened = |document: &Document, n: i64| {
        let bytes = document.encoded().unwrap();
        let surface = Surface {
            viewport: Size {
                width: 100.,
                height: 400.,
            },
            ..Surface::default()
        };
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
        let snapshot = page
            .step(
                &[Event::Set(SlotId(0), Input::Int(n))],
                &[],
                surface,
                &mut Host,
            )
            .unwrap();
        let tree = &snapshot.layout.layout.tree;
        let heights: Vec<f64> = snapshot
            .session
            .instances()
            .iter()
            .zip(&tree.nodes)
            .filter(|(item, _)| item.kind == Kind::Rect as u8)
            .map(|(_, node)| node.frame.height)
            .collect();
        (heights, state(snapshot.session, "shown"))
    };
    let old = screen("Rect().frame(height: 10 * n)");
    let new = screen("Rect().frame(height: 7 * n + r).onAppear { shown = shown + 1 }");
    for _ in 0..2 {
        assert_eq!(opened(&old, 2), (vec![20., 20., 20.], Value::Int(0)));
        assert_eq!(opened(&new, 2), (vec![15., 16., 17.], Value::Int(3)));
    }
    let mut edited = old.clone();
    edited.exprs = new.exprs.clone();
    edited.actions = new.actions.clone();
    edited.nodes = new.nodes.clone();
    edited.root = new.root;
    assert_eq!(opened(&edited, 3), (vec![22., 23., 24.], Value::Int(3)));
    assert_eq!(opened(&old, 3).1, Value::Int(0));
}

#[test]
fn repeated_rows_update_only_for_their_own_high_state_slot() {
    let unused: String = (0..254).map(|n| format!("state unused{n} = 0\n")).collect();
    let source = unused
        + r#"
state archived = 0
state current = 0
VStack {
    for i in range(8) key i {
        if i % 2 == 0 { Text("C\(current)") }
        else { Text("A\(archived)") }
    }
}
"#;
    let bytes = compiled(&source, CompileTrust::Untrusted)
        .encoded()
        .unwrap();
    let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    assert_eq!(session.state().len(), 256);
    assert_eq!(texts(&session), ["C0", "A0"].repeat(4));
    set(&mut session, "current", 3);
    assert_eq!(texts(&session), ["C3", "A0"].repeat(4));
    set(&mut session, "archived", 8);
    set(&mut session, "current", 4);
    assert_eq!(texts(&session), ["C4", "A8"].repeat(4));
}

#[test]
fn a_change_of_one_high_slot_leaves_the_rows_of_the_other_one_alone() {
    let unused: String = (0..70).map(|n| format!("state unused{n} = 0\n")).collect();
    let source = unused
        + r#"
state archived = 0
state current = 0
VStack {
    Text("C\(current)")
    for i in range(20) key i { Text("A\(archived)") }
}
"#;
    let bytes = compiled(&source, CompileTrust::Untrusted)
        .encoded()
        .unwrap();
    let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    let work = |session: &mut Session<'_>, name| {
        let before = session.evaluations();
        set(session, name, 1);
        session.evaluations() - before
    };
    let current = work(&mut session, "current");
    let archived = work(&mut session, "archived");
    assert_eq!((current, archived), (1, 20));
}

#[test]
fn a_handler_fills_a_table_and_counts_its_runs() {
    let table = compiled(
        r#"
state table = []
func entry(i) = ["shown": i % 2 == 1, "width": 16 + i]
on load() {
    table = map(range(8), i => entry(i))
}
VStack {}
"#,
        CompileTrust::App,
    )
    .encoded()
    .unwrap();
    let mut session =
        Session::open(decode(&table, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session.step(&[Event::Handler("load", &[])]).unwrap();
    let values = session.values();
    let Value::List(rows) = state(&session, "table") else {
        panic!()
    };
    let widths = values.list(rows).unwrap().iter().map(|&row| {
        let Value::Record(row) = row else { panic!() };
        let (keys, fields) = values.record(row).unwrap();
        let at = keys
            .iter()
            .position(|&key| values.string(key).unwrap() == "width")
            .unwrap();
        fields[at]
    });
    assert!(widths.eq((16..24).map(Value::Int)));

    for (delta, runs) in [
        (1, &[(20, 21, 1), (20, 21, 2), (21, 22, 3), (20, 21, 4)][..]),
        (2, &[(20, 22, 1), (20, 22, 2), (20, 22, 3)]),
    ] {
        let source = format!(
            "state count = 0\nstate result = 0\non measure(x) {{\n    count = count + 1\n    result = x + {delta}\n}}\nSpacer()"
        );
        let bytes = compiled(&source, CompileTrust::App).encoded().unwrap();
        let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
        for &(x, result, count) in runs {
            session
                .step(&[Event::Handler("measure", &[Input::Int(x)])])
                .unwrap();
            assert_eq!(state(&session, "result"), Value::Int(result));
            assert_eq!(state(&session, "count"), Value::Int(count));
        }
        assert!(!session.has_handler("missing"));
    }
}
