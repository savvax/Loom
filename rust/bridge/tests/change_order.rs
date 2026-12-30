#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::Trust,
    session::{Event, Session},
};

fn log(states: &str, action: &str, views: &str) -> String {
    let page = format!("{states}\nstate log = []\non go() {{ {action} }}\nVStack {{\n{views}\n}}");
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let compiled = compile(&page, &options).unwrap().document;
    let bytes = compiled.encoded().unwrap();
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session.step(&[Event::Handler("go", &[])]).unwrap();
    let slot = compiled
        .state
        .iter()
        .position(|slot| &*slot.name == "log")
        .unwrap();
    session.values().text(session.state()[slot]).unwrap()
}

const TWO: &str = "state a = 1\nstate b = 1";
const ROWS: &str =
    "state a = 1\nstate b = 1\nstate rows = [[\"id\": 1, \"n\": 1], [\"id\": 2, \"n\": 1]]";

#[test]
fn blocks_run_in_the_order_of_the_page_not_of_the_states() {
    let text = |value: &str, name: &str| {
        format!("Text(\"x\").onChange(of: {value}) {{ log.append(\"{name}\") }}")
    };
    let (first, second) = (text("b", "first"), text("a", "second"));
    for action in ["a = 2; b = 2", "b = 2; a = 2"] {
        assert_eq!(
            log(TWO, action, &format!("{first}\n{second}")),
            "[first, second]",
            "{action}"
        );
    }
    let four =
        [("b", "1"), ("a", "2"), ("b", "3"), ("a", "4")].map(|(value, name)| text(value, name));
    assert_eq!(log(TWO, "a = 2; b = 2", &four.join("\n")), "[1, 2, 3, 4]");
    let sums = [text("b + 1", "1"), text("a + b", "2")];
    assert_eq!(log(TWO, "a = 2; b = 2", &sums.join("\n")), "[1, 2]");
    let shown = format!("if a > 0 {{\n{first}\n}}\n{second}");
    assert_eq!(log(TWO, "a = 2; b = 2", &shown), "[first, second]");
    let hidden = format!("if show {{ Text(\"s\") }}\n{first}\n{second}");
    assert_eq!(
        log(
            &format!("{TWO}\nstate show = true"),
            "a = 2; b = 2; show = false",
            &hidden
        ),
        "[first, second]"
    );
}

#[test]
fn the_blocks_of_one_view_run_in_their_order_and_a_view_before_its_children() {
    let chain = "Text(\"x\").onChange(of: b) { log.append(1) }.onChange(of: a) { log.append(2) }";
    assert_eq!(log(TWO, "a = 2; b = 2", chain), "[1, 2]");
    let nested = "VStack {\nText(\"x\").onChange(of: b) { log.append(\"inner\") }\n}.onChange(of: a) { log.append(\"outer\") }";
    assert_eq!(log(TWO, "a = 2; b = 2", nested), "[outer, inner]");
}

#[test]
fn rows_take_their_place_among_the_other_views() {
    let rows = "for z in rows key z.id { Text(\"r\").onChange(of: z.n) { log.append(z.id) } }";
    let action = "rows[0].n = 5; a = 2; rows[1].n = 6";
    let after = format!("{rows}\nText(\"x\").onChange(of: a) {{ log.append(\"a\") }}");
    assert_eq!(log(ROWS, action, &after), "[1, 2, a]");
    let before = format!(
        "Text(\"x\").onChange(of: rows[1].n) {{ log.append(\"n\") }}\nText(\"x\").onChange(of: a) {{ log.append(\"a\") }}\n{rows}"
    );
    assert_eq!(log(ROWS, action, &before), "[n, a, 1, 2]");
    let counted = "for i in range(2) key i { Text(\"r\").onChange(of: b + i) { log.append(i) } }\nText(\"x\").onChange(of: a) { log.append(\"a\") }";
    assert_eq!(log(TWO, "a = 2; b = 2", counted), "[0, 1, a]");
}

#[test]
fn rows_that_compare_with_a_selection_run_after_the_other_views() {
    let states = "state sel = 1\nstate a = 1\nstate rows = [[\"id\": 1], [\"id\": 2]]";
    for test in [
        "sel == z.id",
        "z.id == sel",
        "sel != z.id",
        "!(sel == z.id)",
        "sel == z.id ? 1 : 2",
    ] {
        let rows = format!(
            "for z in rows key z.id {{ Text(\"r\").onChange(of: {test}) {{ log.append(z.id) }} }}"
        );
        let page = format!("{rows}\nText(\"x\").onChange(of: a) {{ log.append(\"a\") }}");
        assert_eq!(log(states, "sel = 2; a = 2", &page), "[a, 1, 2]", "{test}");
    }
}
