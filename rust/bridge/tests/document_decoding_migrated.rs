#![forbid(unsafe_code)]

#[path = "document_decoding_migrated/documents.rs"]
mod documents;
#[path = "document_decoding_migrated/fixture.rs"]
mod fixture;
#[path = "document_decoding_migrated/limits.rs"]
mod limits;
#[path = "document_decoding_migrated/links.rs"]
mod links;
#[path = "document_decoding_migrated/mutations.rs"]
mod mutations;
#[path = "document_decoding_migrated/pages.rs"]
mod pages;
#[path = "document_decoding_migrated/property_lists.rs"]
mod property_lists;

use documents::{assert_same, document, node, parent, property_lists, read, slot, spacer, text};
use fixture::{SPACER_ROOT, header, sint, uint};
use loom_compiler::{Action, Document, Expr, Handler, Instr, NodeKind, SlotField, Source, Value};
use loom_runtime::{
    binary::{DecodeError, DecodeProfile, read_state_table},
    document::decode,
};
use std::rc::Rc;

fn failure(bytes: &[u8]) -> (String, usize) {
    let DecodeError { message, offset } = decode(bytes, DecodeProfile::Standard).unwrap_err();
    (message, offset)
}

fn assert_failure(bytes: &[u8], message: &str, offset: usize, context: &str) {
    assert_eq!(failure(bytes), (message.to_string(), offset), "{context}");
}

fn assert_round_trip(source: &Document) -> Vec<u8> {
    let bytes = source.encoded().unwrap();
    let found = read(&decode(&bytes, DecodeProfile::Standard).unwrap());
    assert_same(&found, source, "");
    assert_eq!(found.encoded().unwrap(), bytes);
    bytes
}

#[test]
fn decoded_tables_keep_their_order_and_repeated_record_keys() {
    for count in [0, 1, 17, 64] {
        let keys: Rc<[Rc<str>]> = (0..count)
            .map(|n| format!("field{}", n % 13).into())
            .collect();
        let mut code: Vec<Instr> = (0..count).map(|n| Instr::Push(Value::Int(n))).collect();
        code.push(Instr::MakeRecord(keys.clone()));
        let mut source = document(vec![spacer()], 0);
        source.state = (0..count)
            .map(|n| slot(&format!("s{n}"), Value::Null))
            .collect();
        source.exprs = vec![Expr::new(code)];
        source.actions = vec![Action {
            ops: Vec::new(),
            overlap: Default::default(),
        }];
        source.functions = (0..count).map(|n| format!("host.call{n}").into()).collect();
        source.handlers = (0..count)
            .map(|n| Handler {
                name: format!("handle{n}").into(),
                parameters: n as usize % 4,
                action: 0,
            })
            .collect();
        source.sources = (0..count as i32)
            .map(|n| Source {
                slot: n,
                function: count as i32 - 1 - n,
                args: vec![0],
            })
            .collect();
        let bytes = assert_round_trip(&source);
        let summary = read_state_table(&bytes, DecodeProfile::Standard).unwrap();
        let names: Vec<Rc<str>> = summary
            .functions
            .iter()
            .map(|&name| summary.constants.string(name).unwrap().into())
            .collect();
        assert_eq!(names, source.functions);
        let found = read(&decode(&bytes, DecodeProfile::Standard).unwrap());
        assert_eq!(found.exprs[0].code.last(), Some(&Instr::MakeRecord(keys)));
        assert!(decode(&bytes[..bytes.len() - 1], DecodeProfile::Standard).is_err());
    }
}

#[test]
fn jumps_stay_inside_their_expression_and_later_callees_are_linked() {
    let mut source = document(vec![spacer()], 0);
    source.state = vec![slot("row", Value::Null)];
    source.exprs = vec![
        Expr::new(vec![Instr::Apply(2, 0)]),
        Expr::new(Vec::new()),
        Expr::new(vec![
            Instr::Slot(0),
            Instr::Field("ready".into()),
            Instr::JumpIfFalse(5),
            Instr::Local(0),
            Instr::Jump(5),
        ]),
    ];
    let bytes = assert_round_trip(&source);
    let mut linked = read(&decode(&bytes, DecodeProfile::Standard).unwrap()).exprs;
    Expr::link(&mut linked);
    assert_eq!(
        linked[0].field_deps(),
        [SlotField {
            slot: 0,
            name: "ready".into()
        }]
    );

    let prefix = [&header(1)[..], &[1, 0, 0, 0, 1, 3, 2, 0]].concat();
    for op in [7, 8] {
        for target in [0, 1, 4] {
            let context = format!("{op} to {target}");
            let truncated = [&prefix[..], &[op, target, 2]].concat();
            assert_failure(&truncated, "unexpected end", truncated.len(), &context);
            let complete = [&truncated[..], &[1]].concat();
            let whole = [&complete[..], &[0], &SPACER_ROOT].concat();
            assert_failure(&whole, "bad jump target", complete.len(), &context);
        }
    }
}

#[test]
fn texts_of_every_length_are_read_with_their_letters_at_every_place() {
    for length in 0..20 {
        let mut texts = vec!["a".repeat(length)];
        texts.extend(
            (0..length)
                .map(|place| format!("{}é{}", "a".repeat(place), "b".repeat(length - place - 1))),
        );
        let lists: Vec<_> = texts.iter().map(|value| vec![text(value)]).collect();
        assert_round_trip(&property_lists(&lists));
    }
    let mut damaged = property_lists(&[vec![text("abcdefghé")]])
        .encoded()
        .unwrap();
    let last = damaged.iter().rposition(|&byte| byte == 0xa9).unwrap();
    damaged[last] = 0x41;
    assert_eq!(failure(&damaged).0, "bad utf8");
}

#[test]
fn record_literals_keep_the_order_and_the_spelling_of_their_keys() {
    let keys: [&[&str]; 8] = [
        &["a", "b"],
        &["b", "a"],
        &["a"],
        &[],
        &["a", "a"],
        &["é", "b"],
        &["a", "b"],
        &["b", "a"],
    ];
    let mut source = document(vec![spacer()], 0);
    source.exprs = keys
        .iter()
        .map(|names| {
            let mut code: Vec<Instr> = names
                .iter()
                .map(|name| Instr::Push(Value::string(name)))
                .collect();
            code.push(Instr::MakeRecord(
                names.iter().map(|&name| name.into()).collect(),
            ));
            Expr::new(code)
        })
        .collect();
    let bytes = assert_round_trip(&source);
    let found = read(&decode(&bytes, DecodeProfile::Standard).unwrap());
    for (expression, names) in found.exprs.iter().zip(keys) {
        let Some(Instr::MakeRecord(literal)) = expression.code.last() else {
            panic!()
        };
        assert!(
            literal.iter().map(|key| &**key).eq(names.iter().copied()),
            "{names:?}"
        );
    }
}

#[test]
fn children_in_a_row_and_apart_are_read_in_their_order() {
    let mut nodes: Vec<_> = (0..5).map(|_| spacer()).collect();
    nodes.push(parent(NodeKind::Hstack, [0, 1]));
    nodes.push(parent(NodeKind::Hstack, [4, 2]));
    nodes.push(parent(NodeKind::Zstack, [3]));
    nodes.push(parent(NodeKind::Vstack, [5, 6, 7]));
    assert_round_trip(&document(nodes, 8));
}

#[test]
fn a_titled_document_is_read_and_its_cut_body_is_refused() {
    let mut source = document(vec![spacer()], 0);
    source.title = "Settings".into();
    let bytes = assert_round_trip(&source);
    assert!(decode(&bytes[..bytes.len() - 1], DecodeProfile::Standard).is_err());
}

fn titled(utf8: &[u8], strings: &[u8], integer: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = [header(1), strings.to_vec(), uint(utf8.len()), utf8.to_vec()].concat();
    bytes.extend([0, 0]);
    match integer {
        Some(operand) => bytes.extend([&[1, 1, 0, 3], operand].concat()),
        None => bytes.push(0),
    }
    bytes.push(0);
    bytes.extend(SPACER_ROOT);
    bytes
}

#[test]
fn titles_keep_their_bytes_and_lose_one_byte_order_mark() {
    let title = |bytes: &[u8]| {
        let input = titled(bytes, &[1], None);
        let decoded = decode(&input, DecodeProfile::Standard).unwrap();
        decoded
            .constants
            .string(decoded.title)
            .unwrap()
            .as_bytes()
            .to_vec()
    };
    let long = "x".repeat(1 << 17);
    for text in [
        "",
        "abc\0def",
        "e\u{301}",
        "é",
        "\u{fffd}",
        "a\u{feff}b",
        "𐐀",
        &long,
    ] {
        assert_eq!(title(text.as_bytes()), text.as_bytes());
    }
    let mark = [0xef, 0xbb, 0xbf];
    for (input, expected) in [
        (mark.to_vec(), Vec::new()),
        ([&mark[..], b"a"].concat(), b"a".to_vec()),
        ([mark, mark].concat(), mark.to_vec()),
    ] {
        assert_eq!(title(&input), expected);
    }
    let invalid: [&[u8]; 11] = [
        &[0x80],
        &[0xff],
        &[0xc0, 0x80],
        &[0xe0, 0x80, 0x80],
        &[0xf0, 0x80, 0x80, 0x80],
        &[0xed, 0xa0, 0x80],
        &[0xf4, 0x90, 0x80, 0x80],
        &[0xf0, 0x90, 0x80],
        &[0xef, 0xbb],
        &[0xef, 0xbb, 0xbf, 0x80],
        &[0xef, 0xbb, 0xbf, 0xe0, 0x80, 0x80],
    ];
    for input in invalid {
        assert_failure(
            &titled(input, &[1], None),
            "bad utf8",
            8,
            &format!("{input:?}"),
        );
    }
    let keys = fixture::Fixture::tables(6, &["é", "e\u{301}"], Some(&[vec![0, 1]])).bytes;
    assert_failure(
        &keys,
        "shape keys not sorted",
        keys.len(),
        "canonically equivalent keys",
    );
}

#[test]
fn padded_wide_and_broken_numbers_of_a_document() {
    let padded_one = [&[0x81][..], &[0x80; 8], &[0]].concat();
    let decode_titled = |strings: &[u8], integer: Option<&[u8]>| {
        read(&decode(&titled(&[], strings, integer), DecodeProfile::Standard).unwrap())
    };
    let plain = document(vec![spacer()], 0);
    assert_same(
        &decode_titled(&padded_one, None),
        &plain,
        "padded string count",
    );
    let high_bit = [&[0x80; 9][..], &[1]].concat();
    let mut wide = plain;
    wide.exprs = vec![Expr::new(vec![Instr::Push(Value::Int(1 << 62))])];
    assert_same(
        &decode_titled(&[1], Some(&high_bit)),
        &wide,
        "ten-byte integer operand",
    );

    let prefix = header(4);
    for length in 0..=9 {
        let bytes = [&prefix[..], &vec![0x80; length]].concat();
        assert_failure(&bytes, "unexpected end", bytes.len(), "cut number");
    }
    for last in 2..=u8::MAX {
        let bytes = [&prefix[..], &[0x80; 9], &[last, 0]].concat();
        assert_failure(
            &bytes,
            "varint overflow",
            prefix.len() + 10,
            &format!("last byte {last}"),
        );
    }
    let bytes = [&prefix[..], &[0xff; 9], &[1]].concat();
    let message = "value 18446744073709551615 over limit 200000";
    assert_failure(&bytes, message, bytes.len(), "maximum string count");
}

#[test]
fn integer_extremes_and_double_bits_survive_a_document() {
    let integers = [i64::MIN, -65, -64, -1, 0, 63, 64, i64::MAX].map(Value::Int);
    let patterns = [
        0,
        0x8000_0000_0000_0000,
        0x7ff8_0000_0000_0017,
        0xfff0_0000_0000_0000_u64,
    ];
    let mut source = document(vec![node(NodeKind::Spacer, Vec::new())], 0);
    source.state = vec![
        slot("integers", Value::list(integers.to_vec())),
        slot(
            "doubles",
            Value::list(patterns.map(f64::from_bits).map(Value::Double).to_vec()),
        ),
    ];
    let bytes = source.encoded().unwrap();
    assert_eq!(bytes[4], 4);
    let found = read(&decode(&bytes, DecodeProfile::Standard).unwrap());
    assert_eq!(found.state[0].initial, source.state[0].initial);
    let Value::List(doubles) = &found.state[1].initial else {
        panic!()
    };
    let bits = doubles.iter().map(|value| match value {
        Value::Double(value) => value.to_bits(),
        other => panic!("{other:?}"),
    });
    assert!(bits.eq(patterns));
    assert_eq!(sint(i64::MIN), uint(u64::MAX as usize));
}
