use crate::{
    assert_round_trip,
    documents::{
        assert_same, document, int, node, parent, property_lists, read, record, shared_lists,
        spacer, text,
    },
    failure, fixture,
};
use loom_compiler::{Node, NodeKind, Prop, PropKey, Value};
use loom_runtime::{binary::DecodeProfile, document::decode};

fn in_a_stack(mut nodes: Vec<Node>) -> loom_compiler::Document {
    let root = nodes.len();
    nodes.push(parent(NodeKind::Vstack, 0..root));
    document(nodes, root)
}

fn list(key: PropKey, items: Vec<Value>) -> Prop {
    crate::documents::constant(key, Value::list(items))
}

#[test]
fn repeated_lists_between_empty_nodes_and_in_growing_tables_are_shared() {
    for count in [32, 64, 65, 320] {
        let mut nodes = Vec::new();
        for row in 0..count {
            let props = vec![int(PropKey::Width, row), text(&format!("row {row}"))];
            nodes.push(spacer());
            nodes.push(node(NodeKind::Text, props.clone()));
            nodes.push(node(NodeKind::Text, props));
        }
        let bytes = assert_round_trip(&in_a_stack(nodes));
        let decoded = decode(&bytes, DecodeProfile::Standard).unwrap();
        for row in decoded.tree.nodes[..3 * count as usize].chunks(3) {
            assert_eq!(row[0].properties.count, 0);
            assert_eq!(row[1].properties, row[2].properties);
        }
        assert_eq!(shared_lists(&decoded), count as usize);
    }
}

#[test]
fn a_large_document_keeps_repeated_and_empty_lists() {
    let properties = [
        vec![int(PropKey::Width, 32)],
        vec![],
        vec![int(PropKey::Width, 64), int(PropKey::Height, 32)],
        vec![int(PropKey::Width, 32)],
    ];
    let nodes = (0..1200)
        .map(|n| node(NodeKind::Rect, properties[n % 4].clone()))
        .collect();
    assert_round_trip(&in_a_stack(nodes));
}

#[test]
fn a_small_document_shares_a_repeated_list_and_keeps_the_other_one() {
    let repeated = vec![
        int(PropKey::Width, 32),
        text("a long repeated constant string"),
    ];
    let other = vec![int(PropKey::Width, 33)];
    let nodes = (0..6)
        .map(|n| {
            node(
                NodeKind::Text,
                if n == 3 {
                    other.clone()
                } else {
                    repeated.clone()
                },
            )
        })
        .collect();
    let bytes = assert_round_trip(&in_a_stack(nodes));
    let decoded = decode(&bytes, DecodeProfile::Standard).unwrap();
    let ranges: Vec<_> = decoded.tree.nodes[..6]
        .iter()
        .map(|node| node.properties)
        .collect();
    for (n, range) in ranges.iter().enumerate() {
        assert_eq!(*range == ranges[0], n != 3);
    }
    assert_eq!(read(&decoded).nodes[3].props, other);
}

#[test]
fn many_distinct_lists_are_read_unchanged() {
    let mut nodes: Vec<_> = (0..5000)
        .map(|n| vec![int(PropKey::Width, n % 2500), int(PropKey::Height, n / 7)])
        .map(|props| node(NodeKind::Rect, props))
        .collect();
    nodes.push(parent(NodeKind::Vstack, (0..5000).rev()));
    let bytes = assert_round_trip(&document(nodes, 5000));
    let decoded = decode(&bytes, DecodeProfile::Standard).unwrap();
    assert_eq!(read(&decoded).nodes[5000].children[0], 4999);
}

#[test]
fn equal_lists_share_one_range_and_different_ones_keep_their_values() {
    use PropKey::{CornerRadius, Height, Width};
    let shape = record(&[("bold", Value::Bool(true)), ("size", Value::Int(12))]);
    let other = record(&[("bold", Value::Null), ("size", Value::Int(12))]);
    let string = Value::string;
    let values = [
        Value::Null,
        Value::Bool(false),
        Value::Int(7),
        Value::Int(-7_000_000_000),
        Value::Int(i64::MAX),
        Value::Double(1.5),
        string("a"),
        string("b"),
        Value::list(vec![]),
        Value::list(vec![Value::Int(1), Value::Null]),
        Value::list(vec![Value::list(vec![Value::Int(2)]), string("a")]),
        shape.clone(),
        Value::list(vec![shape, other]),
    ];
    let begin: Vec<Prop> = (0..6).map(|n| int(Width, n)).collect();
    let mut lists = vec![begin.clone(), [&begin[..], &begin].concat()];
    for value in values {
        let height = crate::documents::constant(Height, value);
        lists.push(vec![height.clone()]);
        lists.push([&begin[..], std::slice::from_ref(&height)].concat());
        lists.push(vec![height, int(Width, 3)]);
    }
    lists.extend((0..40).map(|n| vec![text(&format!("row {n}"))]));
    lists.extend((0..40).map(|n| vec![int(Width, 70 + n), int(Height, 3), int(CornerRadius, 2)]));
    let mut rows: Vec<_> = (0..1500)
        .map(|n| lists[n * 31 % lists.len()].clone())
        .collect();
    rows.push(Vec::new());
    let source = property_lists(&rows);
    assert_eq!(
        fixture::constant_nodes(&source, 6),
        source.encoded().unwrap()
    );
    for version in 4..=10 {
        let bytes = fixture::constant_nodes(&source, version);
        let decoded = decode(&bytes, DecodeProfile::Standard).unwrap();
        let found = read(&decoded);
        assert_same(&found, &source, &format!("version {version}"));
        assert_eq!(fixture::constant_nodes(&found, version), bytes);
        assert_eq!(shared_lists(&decoded), lists.len());
    }
}

#[test]
fn a_known_list_that_does_not_fit_the_budget_fails_where_an_unknown_one_does() {
    let long = vec![list(PropKey::Width, vec![Value::Int(1); 1000])];
    let known = vec![long.clone(); (1 << 20) / 1001];
    let bytes = |rows: &[Vec<Prop>]| property_lists(rows).encoded().unwrap();
    let fits = bytes(&known);
    assert_eq!(fits[4], 4);
    assert!(decode(&fits, DecodeProfile::Standard).is_ok());
    let failures = [long.clone(), [&long[..], &long].concat()]
        .map(|last| failure(&bytes(&[&known[..], &[last]].concat())));
    for (message, offset) in &failures {
        assert_eq!(
            (message.as_str(), *offset),
            ("too many constant values", failures[0].1)
        );
    }
}

#[test]
fn a_file_that_ends_inside_a_known_list_is_refused() {
    let props = vec![
        int(PropKey::Width, 300),
        crate::documents::constant(PropKey::Height, Value::Double(1.5)),
        list(
            PropKey::CornerRadius,
            vec![Value::Int(70_000), Value::string("a")],
        ),
        text("row"),
    ];
    let bytes = property_lists(&vec![props; 3]).encoded().unwrap();
    assert_eq!(bytes[4], 4);
    assert!(decode(&bytes, DecodeProfile::Standard).is_ok());
    for length in bytes.len() - 60..bytes.len() {
        assert_eq!(failure(&bytes[..length]).0, "unexpected end", "{length}");
    }
}

#[test]
fn lists_that_differ_in_one_byte_stay_apart() {
    for count in [1, 2, 3, 5, 8, 11] {
        let base: Vec<Prop> = (0..count).map(|n| int(PropKey::Width, n)).collect();
        let mut lists = vec![base.clone()];
        for place in 0..count {
            for changed in [int(PropKey::Width, 60), int(PropKey::Height, place)] {
                let mut list = base.clone();
                list[place as usize] = changed;
                lists.push(list);
            }
        }
        let backwards: Vec<_> = lists.iter().rev().cloned().collect();
        let bytes = assert_round_trip(&property_lists(&[&lists[..], &backwards, &lists].concat()));
        let decoded = decode(&bytes, DecodeProfile::Standard).unwrap();
        assert_eq!(shared_lists(&decoded), lists.len(), "{count}");
    }
}
