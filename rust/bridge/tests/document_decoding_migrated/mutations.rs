use crate::{
    assert_failure,
    documents::{assert_same, document, node, parent, read, record, slot},
    failure,
    fixture::{Fixture, header, operations, sint, uint},
};
use loom_compiler::{
    Action, ActionOp, Document, EachOp, Expr, Handler, Instr, NodeKind, Prop, PropKey, PropValue,
    Record, Source, Value,
};
use loom_runtime::{binary::DecodeProfile, document::Picture, document::decode};
use std::ops::Range;

const INTEGER: i64 = -8193;

struct Wire {
    fixture: Fixture,
    integer: Range<usize>,
    expression: Range<usize>,
}

fn legacy() -> Document {
    let label = Prop::new(PropKey::Text, PropValue::Expr(0));
    let nodes = vec![
        parent(NodeKind::Vstack, [1]),
        node(NodeKind::Text, vec![label]),
    ];
    let mut source = document(nodes, 0);
    source.title = "Legacy".into();
    source.state = vec![slot(
        "items",
        Value::list(vec![record(&[("item", Value::string("e\u{301}"))])]),
    )];
    source.exprs = vec![
        Expr::new(vec![Instr::Slot(0)]),
        Expr::new(Vec::new()),
        Expr::new(vec![Instr::Push(Value::Int(INTEGER))]),
    ];
    let set = ActionOp::Set { slot: 0, expr: 2 };
    let animate = ActionOp::Animate {
        duration: 180,
        curve: None,
        ops: vec![set],
    };
    source.actions = vec![Action {
        ops: vec![animate],
        overlap: Default::default(),
    }];
    source
}

fn current() -> Document {
    let mut source = legacy();
    source.title = "α".repeat(70).as_str().into();
    source.exprs.push(Expr::new(vec![
        Instr::Slot(0),
        Instr::Field("item".into()),
        Instr::JumpIfFalse(4),
        Instr::Local(0),
    ]));
    source.exprs.push(Expr::new(vec![
        Instr::Apply(3, 0),
        Instr::Each(EachOp::Filter, 3, 1),
        Instr::Host(0, 1),
    ]));
    source.functions = vec!["app.value".into()];
    source.handlers = vec![Handler {
        name: "appear".into(),
        parameters: 0,
        action: 0,
    }];
    source.sources = Box::new([Source {
        slot: 0,
        function: 0,
        args: vec![0],
    }]);
    source.meta = Record::from_pairs([("key".into(), Value::Int(42))]);
    source
}

fn wire(source: &Document, version: u8) -> Wire {
    let is_current = version == 6;
    let mut strings = vec![&*source.title, "items", "item", "e\u{301}"];
    if is_current {
        strings.extend(["app.value", "appear", "key"]);
    }
    let shapes = [vec![2], vec![6]];
    let mut fixture = Fixture::tables(version, &strings, is_current.then_some(&shapes[..]));
    fixture.fields("title and state slot", &[0, 1, 1]);
    fixture.fields("state list tag and count", &[6, 1]);
    fixture.fields("item record", if is_current { &[8, 0] } else { &[7, 1, 2] });
    fixture.fields("item string value", &[5, 3]);
    if is_current {
        fixture.fields("function table", &[1, 4]);
    }
    fixture.uint("expression count", source.exprs.len());
    fixture.fields("slot expression", &[1, 1, 0]);
    fixture.fields("empty expression", &[0]);
    fixture.fields("push integer expression", &[1, 0, 3]);
    let integer = fixture.fields("push integer operand", &sint(INTEGER));
    if is_current {
        fixture.fields("field and jump expression", &[4, 1, 0, 3, 2, 8, 4, 2, 0]);
        fixture.fields(
            "apply, filter, and host expression",
            &[3, 14, 3, 0, 15, 1, 3, 1, 13, 0, 1],
        );
    }
    fixture.uint("action count", source.actions.len());
    fixture.fields(
        "animate and set operations",
        &operations(&source.actions[0].ops),
    );
    fixture.uint("node count", source.nodes.len());
    fixture.fields("stack node with one child", &[0, 0, 0, 1, 1]);
    fixture.fields("text node with one expression property", &[3, 0, 1, 0, 1]);
    let expression = fixture.fields("text property expression index", &uint(0));
    fixture.fields("text child count and root index", &[0, 0]);
    if is_current {
        fixture.fields("appear handler table", &[1, 5, 0, 0]);
        fixture.fields("source table with one argument", &[1, 0, 0, 1, 0]);
        fixture.fields("metadata record and integer tag", &[8, 1, 3]);
        fixture.fields("metadata integer operand", &sint(42));
        fixture.uint("vector count", 1);
        fixture.vector();
    }
    Wire {
        fixture,
        integer,
        expression,
    }
}

fn assert_reads(bytes: &[u8], expected: &Document, vector: &[Vec<u8>], context: &str) {
    let decoded =
        decode(bytes, DecodeProfile::Standard).unwrap_or_else(|error| panic!("{context}: {error}"));
    assert_same(&read(&decoded), expected, context);
    let found: Vec<_> = decoded.vectors().iter().map(Picture::encode).collect();
    assert_eq!(found, vector, "{context}");
}

#[test]
fn a_file_cut_at_any_byte_tells_what_is_missing_and_a_changed_number_is_checked() {
    let mut drawing = Fixture::default();
    drawing.vector();
    for (version, source, vectors) in [(1, legacy(), vec![]), (6, current(), vec![drawing.bytes])] {
        let wire = wire(&source, version);
        let bytes = &wire.fixture.bytes;
        assert_reads(bytes, &source, &vectors, &format!("version {version}"));
        for length in 0..bytes.len() {
            let context = format!("version {version}, prefix {length}");
            if length < header(version).len() {
                assert_failure(&bytes[..length], "bad magic", 0, &context);
            } else {
                let (message, offset, field) = wire.fixture.truncated(length);
                assert_eq!(
                    failure(&bytes[..length]),
                    (message, offset),
                    "{context}, {field}"
                );
            }
        }
        assert_mutations(&wire, version, &source, &vectors);
    }
}

fn assert_mutations(wire: &Wire, version: u8, source: &Document, vectors: &[Vec<u8>]) {
    let mut random = 0x72ed_562d_cc1c_d375_u64;
    let mut next = || {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        random >> 32
    };
    let mut refused = 0;
    for trial in 0..1024 {
        let range = if trial % 4 == 0 {
            &wire.integer
        } else {
            &wire.expression
        };
        let mut expected = source.clone();
        let mut failure = None;
        let mut replacement = match trial % 4 {
            0 => {
                let value = i64::from(next() as i16);
                expected.exprs[2] = Expr::new(vec![Instr::Push(Value::Int(value))]);
                sint(value)
            }
            1 => {
                let index = next() as usize % source.exprs.len();
                expected.nodes[1].props[0].value = PropValue::Expr(index as i32);
                uint(index)
            }
            2 => {
                let index = 128 + next() as usize % 65_536;
                failure = Some(format!("index {index} out of range {}", source.exprs.len()));
                uint(index)
            }
            _ => {
                let mut bytes: Vec<u8> = (0..9).map(|_| 0x80 | (next() % 128) as u8).collect();
                bytes.push((2 + next() % 254) as u8);
                failure = Some("varint overflow".into());
                bytes
            }
        };
        let width = 1 + next() as usize % 10;
        if replacement.len() < width {
            *replacement.last_mut().unwrap() |= 0x80;
            replacement.resize(width - 1, 0x80);
            replacement.push(0);
        }
        let mut input = wire.fixture.bytes.clone();
        input.splice(range.clone(), replacement.iter().copied());
        let context = format!("version {version}, trial {trial}, {range:?}, {replacement:?}");
        match failure {
            Some(message) => {
                refused += 1;
                assert_failure(&input, &message, range.start + replacement.len(), &context);
            }
            None => assert_reads(&input, &expected, vectors, &context),
        }
    }
    assert_eq!(refused, 512);
}
