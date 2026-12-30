#![forbid(unsafe_code)]

use loom_compiler::{
    Document, Node, NodeKind, Options, Prop, PropKey, PropValue, Trust as CompileTrust,
    Value as CompileValue, compile, libraries::Libraries,
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{Trust, Value},
    session::Session,
};
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

fn version(data: &[u8]) -> u16 {
    u16::from(data[4]) | (u16::from(data[5]) << 8)
}

fn compile_source(source: &str) -> Document {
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
    compile(source, &options).unwrap().document
}

fn wire_prop_keys() -> Vec<PropKey> {
    PropKey::ALL
        .iter()
        .copied()
        .filter(|&key| (key as u16) < 1024)
        .collect()
}

fn empty_document(title: &str, nodes: Vec<Node>) -> Document {
    Document {
        title: Rc::from(title),
        state: Vec::new(),
        exprs: Vec::new(),
        actions: Vec::new(),
        nodes,
        root: 0,
        functions: Vec::new(),
        handlers: Vec::new(),
        sources: Box::new([]),
        meta: loom_compiler::Record::empty(),
        extra: None,
    }
}

fn every_property_document() -> Document {
    let keys = wire_prop_keys();
    let mut nodes = vec![Node::new(NodeKind::Vstack, Vec::new(), Vec::new())];
    for chunk in keys.chunks(60) {
        let props = chunk
            .iter()
            .map(|&key| Prop::new(key, PropValue::Constant(CompileValue::Int(i64::from(key as u16)))))
            .collect();
        nodes.push(Node::new(NodeKind::Rect, props, Vec::new()));
    }
    nodes[0].children = (1..nodes.len() as i32).collect();
    empty_document("every property", nodes)
}

fn decode_failure(data: &[u8]) -> Option<String> {
    decode(data, DecodeProfile::Bundled)
        .err()
        .map(|err| err.message.to_owned())
}

#[test]
fn a_document_with_every_property_round_trips() {
    let keys = wire_prop_keys();
    assert!(keys.len() > 256);
    let document = every_property_document();
    let data = document.encoded().unwrap();
    assert_eq!(version(&data), 9);
    let decoded = decode(&data, DecodeProfile::Bundled).unwrap();
    let decoded_keys: BTreeSet<u16> = decoded.tree.properties.iter().map(|p| p.key).collect();
    let expected_keys: BTreeSet<u16> = keys.iter().map(|&k| k as u16).collect();
    assert_eq!(decoded_keys, expected_keys);
    for prop in &decoded.tree.properties {
        assert_eq!(
            prop.value,
            loom_runtime::model::PropertyValue::Constant(Value::Int(i64::from(prop.key)))
        );
    }
}

#[test]
fn old_documents_decode_and_keep_their_format_versions() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Tests/Fixtures/format");
    for (expected, compiled_version) in [(4u16, 4u16), (6, 10), (7, 7), (8, 10), (9, 10)] {
        let data = std::fs::read(fixtures.join(format!("format.v{expected}.loomb"))).unwrap();
        assert_eq!(version(&data), expected);
        let decoded = decode(&data, DecodeProfile::Bundled).unwrap();
        let source =
            std::fs::read_to_string(fixtures.join(format!("format.v{expected}.loom"))).unwrap();
        let compiled = compile_source(&source).encoded().unwrap();
        assert_eq!(version(&compiled), compiled_version);
        let session = Session::open(decoded, Trust::App).unwrap();
        assert!(session.instances().len() > 1);
    }
}

#[test]
fn compiler_writes_format_9_only_for_properties_above_255() {
    let plain = compile_source(r#"Text("$5").font(size: 24, weight: .bold, design: .rounded)"#)
        .encoded()
        .unwrap();
    assert!(version(&plain) < 9);
    let wide = compile_source(
        r#"Text("$5").font(size: 24, weight: .bold, design: .rounded, features: ["cv09"])"#,
    )
    .encoded()
    .unwrap();
    assert_eq!(version(&wide), 9);
    let decoded = decode(&wide, DecodeProfile::Bundled).unwrap();
    let features: Vec<_> = decoded
        .tree
        .properties
        .iter()
        .filter(|p| p.key == PropKey::FontFeatures as u16)
        .collect();
    assert_eq!(features.len(), 1);
    let loom_runtime::model::PropertyValue::Constant(Value::List(range)) = features[0].value else {
        panic!("expected constant list for fontFeatures");
    };
    let items = decoded.constants.list(range).unwrap();
    assert_eq!(items.len(), 1);
    let Value::String(id) = items[0] else {
        panic!("expected string feature");
    };
    assert_eq!(decoded.constants.string(id).unwrap(), "cv09");
}

#[test]
fn properties_above_255_need_format_9() {
    let data = every_property_document().encoded().unwrap();
    let mut older = data.clone();
    older[4] = 8;
    assert_eq!(decode_failure(&older).as_deref(), Some("bad prop tag"));
    let mut newer = data;
    newer[4] = 11;
    assert_eq!(
        decode_failure(&newer).as_deref(),
        Some("unsupported version 11")
    );
    let narrow = empty_document(
        "",
        vec![Node::new(
            NodeKind::Rect,
            vec![Prop::new(
                PropKey::OnAccessibilityAdjust,
                PropValue::Constant(CompileValue::Bool(true)),
            )],
            Vec::new(),
        )],
    )
    .encoded()
    .unwrap();
    assert!(version(&narrow) < 9);
    assert_eq!(decode_failure(&narrow), None);
}

#[test]
fn an_unknown_property_is_rejected() {
    assert_eq!(PropKey::FontFeatures as u16 & 0xff, PropKey::Text as u16);
    let first = Prop::new(
        PropKey::FontFeatures,
        PropValue::Constant(CompileValue::String(Rc::from("ss01"))),
    );
    let mut wide = empty_document(
        "",
        vec![Node::new(
            NodeKind::Rect,
            vec![
                first.clone(),
                Prop::new(
                    PropKey::FontFeatures,
                    PropValue::Constant(CompileValue::String(Rc::from("cv09"))),
                ),
            ],
            Vec::new(),
        )],
    )
    .encoded()
    .unwrap();
    let narrow = empty_document(
        "",
        vec![Node::new(
            NodeKind::Rect,
            vec![
                first,
                Prop::new(
                    PropKey::Text,
                    PropValue::Constant(CompileValue::String(Rc::from("cv09"))),
                ),
            ],
            Vec::new(),
        )],
    )
    .encoded()
    .unwrap();
    assert_eq!(wide.len(), narrow.len());
    let differences: Vec<usize> = (6..wide.len()).filter(|&i| wide[i] != narrow[i]).collect();
    assert_eq!(differences.len(), 1);
    let tag = differences[0];
    assert_eq!(wide[tag], 1 << 2);
    wide[tag] = 0xfc;
    assert_eq!(decode_failure(&wide).as_deref(), Some("bad prop key"));
}

#[test]
fn the_key_space_fits_the_encoding_and_compiler_set() {
    let keys = wire_prop_keys();
    let encodable_count = 1024usize;
    let compiler_set_bits = 8 * 64;
    assert!(keys.len() <= encodable_count);
    assert!(keys.len() <= compiler_set_bits);
    let unique: BTreeSet<u16> = keys.iter().map(|&k| k as u16).collect();
    assert_eq!(unique.len(), keys.len());
    for key in keys {
        assert!((key as usize) < encodable_count.min(compiler_set_bits));
    }
}

#[test]
fn compiler_keeps_the_last_of_a_repeated_property_above_255() {
    let document = compile_source(
        r#"Text("$").fontFeatures(["ss01"]).padding(2).fontFeatures(["cv09"])"#,
    );
    let features: Vec<_> = document
        .nodes
        .iter()
        .flat_map(|node| node.props.iter())
        .filter(|prop| prop.key == PropKey::FontFeatures)
        .map(|prop| &prop.value)
        .collect();
    assert_eq!(
        features,
        vec![&PropValue::Constant(CompileValue::List(Rc::from(vec![
            CompileValue::String(Rc::from("cv09")),
        ])))]
    );
}

#[test]
fn string_table_preserves_utf8_and_embedded_separators() {
    let labels = ["item", "café", "e\u{301}", "line\nnext", "before\0after"];
    let mut document = compile_source("state labels = []\nText(count(labels))");
    document.state[0].initial = CompileValue::List(Rc::from(
        labels
            .iter()
            .map(|&s| CompileValue::String(Rc::from(s)))
            .collect::<Vec<_>>(),
    ));
    let bytes = document.encoded().unwrap();
    let decoded = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let Value::List(range) = decoded.slots[0].initial else {
        panic!("expected initial list");
    };
    let got: Vec<&[u8]> = decoded
        .constants
        .list(range)
        .unwrap()
        .iter()
        .map(|value| match value {
            Value::String(id) => decoded.constants.string(*id).unwrap().as_bytes(),
            other => panic!("expected string, got {other:?}"),
        })
        .collect();
    let expected: Vec<&[u8]> = labels.iter().map(|s| s.as_bytes()).collect();
    assert_eq!(got, expected);
    assert_eq!(document.encoded().unwrap(), bytes);
}

#[test]
fn shaped_records_round_trip_deterministically_through_binary_encoding() {
    let source = r#"
state a = ["z": 1, "a": "first", "m": true]
state b = ["nested": ["y": 2, "x": 3], "tag": "ok", "items": [["id": 1, "label": "one"], ["id": 2, "label": "two"]]]
VStack {
    Text(a.a)
    Text(b.tag)
}
"#;
    let compiled = compile_source(source);
    let encoded = compiled.encoded().unwrap();
    assert_eq!(compiled.encoded().unwrap(), encoded);
    let decoded = decode(&encoded, DecodeProfile::Bundled).unwrap();
    assert_eq!(decoded.slots.len(), compiled.state.len());

    let Value::Record(first_id) = decoded.slots[0].initial else {
        panic!("expected decoded record for state a");
    };
    let (keys, vals) = decoded.constants.record(first_id).unwrap();
    let key_names: Vec<&str> = keys
        .iter()
        .map(|&id| decoded.constants.string(id).unwrap())
        .collect();
    assert_eq!(key_names, vec!["a", "m", "z"]);
    let Value::String(first_str) = vals[0] else {
        panic!("expected string for a");
    };
    assert_eq!(decoded.constants.string(first_str).unwrap(), "first");
    assert_eq!(vals[1], Value::Bool(true));
    assert_eq!(vals[2], Value::Int(1));

    let session = Session::open(decoded, Trust::App).unwrap();
    let Value::Record(second_id) = session.state()[1] else {
        panic!("expected decoded record for state b");
    };
    let (b_keys, b_vals) = session.values().record(second_id).unwrap();
    let b_names: Vec<&str> = b_keys
        .iter()
        .map(|&id| session.values().string(id).unwrap())
        .collect();
    assert_eq!(b_names, vec!["items", "nested", "tag"]);
    let Value::String(tag_str) = b_vals[2] else {
        panic!("expected tag string");
    };
    assert_eq!(session.values().string(tag_str).unwrap(), "ok");
    let Value::Record(nested_id) = b_vals[1] else {
        panic!("expected nested record");
    };
    let (n_keys, n_vals) = session.values().record(nested_id).unwrap();
    let n_names: Vec<&str> = n_keys
        .iter()
        .map(|&id| session.values().string(id).unwrap())
        .collect();
    assert_eq!(n_names, vec!["x", "y"]);
    assert_eq!(n_vals, &[Value::Int(3), Value::Int(2)]);
}

#[test]
fn a_string_table_refuses_broken_utf8_of_any_length() {
    let bytes = compile_source("Text(\"QQQQ\")\n").encoded().unwrap();
    let at = bytes.windows(4).position(|part| part == b"QQQQ").unwrap();
    let changed = |part: [u8; 4]| {
        let mut bytes = bytes.clone();
        bytes[at..at + 4].copy_from_slice(&part);
        bytes
    };
    for part in [[0xf0, 0x90, 0x80, 0x41], [0xc3, 0x41, 0x41, 0x41], [0x41, 0x41, 0x41, 0x80], [0xed, 0xa0, 0x80, 0x41]] {
        assert!(decode_failure(&changed(part)).is_some(), "{part:x?}");
    }
    let valid = changed([0xc3, 0xa9, 0x41, 0x42]);
    let decoded = decode(&valid, DecodeProfile::Bundled).unwrap();
    let texts = decoded.tree.properties.iter().filter_map(|property| match property.value {
        loom_runtime::model::PropertyValue::Constant(Value::String(id)) => Some(decoded.constants.string(id).unwrap()),
        _ => None,
    });
    assert_eq!(texts.collect::<Vec<_>>(), ["éAB"]);
}
