#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::Trust,
    session::{Event, Session},
};

fn texts_after_load(source: &str) -> Vec<String> {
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
    let bytes = compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session.step(&[Event::Handler("load", &[])]).unwrap();
    let texts = session
        .properties()
        .iter()
        .filter(|property| property.key == 0);
    texts
        .map(|property| session.values().text(property.value).unwrap())
        .collect()
}

#[test]
fn a_new_field_of_a_record_shows_after_a_shorter_record_was_read() {
    let page = r#"
state user = ["id": 1]
state other = ""
on load() {
    user.name = "Ann"
    let guest = ["id": 2]
    other = guest.name ?? "no name"
}
VStack {
    for t in ["a"] key t { Text(join(keys(["name": t]), ",")) }
    Text("user: \(user.name)")
    Text("other: \(other)")
}
"#;
    assert_eq!(
        texts_after_load(page),
        ["name", "user: Ann", "other: no name"]
    );
}

#[test]
fn a_missing_field_is_nil_after_a_longer_record_was_read() {
    let page = r#"
state user = ["id": 1]
state shown = ""
state guest = ""
on load() {
    user.name = "Ann"
    shown = user.name
    let visitor = ["id": 2]
    let secret = ["pin", "1234"]
    guest = visitor.name ?? "no name"
}
VStack {
    for t in ["a"] key t { Text(join(keys(["name": t]), ",")) }
    Text("user: \(user.name)")
    Text("guest: \(guest)")
}
"#;
    assert_eq!(
        texts_after_load(page),
        ["name", "user: Ann", "guest: no name"]
    );
}
