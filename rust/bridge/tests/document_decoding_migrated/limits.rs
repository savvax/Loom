use crate::{
    assert_failure,
    documents::{assert_same, document, node, parent, read, record, slot, spacer},
    fixture::{
        Fixture, NO_HANDLERS_SOURCES_OR_META, SPACER, SPACER_ROOT, STACK_AND_SPACER,
        TITLE_AND_EMPTY_TABLES, header, uint,
    },
};
use loom_compiler::{Action, Document, Expr, Instr, NodeKind, Value};
use loom_runtime::{
    binary::{DecodeError, DecodeProfile, LIMITS},
    document::{Picture, VectorLimits, decode, decode_with_vector_limits},
};

const ONE_OVER: usize = 200_001;

fn assert_reads(bytes: &[u8], expected: &Document, context: &str) {
    assert_same(
        &read(&decode(bytes, DecodeProfile::Standard).unwrap()),
        expected,
        context,
    );
}

fn state_list(item: Value) -> Document {
    let mut source = document(vec![parent(NodeKind::Vstack, [1]), spacer()], 0);
    source.state = vec![slot("x", item)];
    source.exprs = vec![Expr::new(vec![Instr::Push(Value::Null)])];
    source.actions = vec![Action {
        ops: Vec::new(),
        overlap: Default::default(),
    }];
    source
}

#[test]
fn a_document_at_each_limit_is_read_and_one_above_is_refused() {
    let source = state_list(Value::list(vec![Value::Bool(true)]));
    let before_list = [
        &Fixture::tables(4, &["", "x"], None).bytes[..],
        &[0, 1, 1, 6],
    ]
    .concat();
    let before_expressions = [&before_list[..], &[1, 2, 0]].concat();
    let before_actions = [&before_expressions[..], &[1, 1, 0, 0]].concat();
    let before_nodes = [&before_actions[..], &[1, 0]].concat();
    let rest = [&STACK_AND_SPACER[..], &NO_HANDLERS_SOURCES_OR_META].concat();
    let bytes = [&before_nodes[..], &rest].concat();
    assert_eq!(source.encoded().unwrap(), bytes);
    assert_reads(&bytes, &source, "small counts");

    let over = "value 200001 over limit 200000";
    let refused = |field: &str, prefix: &[u8], count: usize, message: &str| {
        let input = [prefix, &uint(count)].concat();
        assert_failure(&input, message, input.len(), field);
    };
    refused("string count", &header(4), ONE_OVER, over);
    refused(
        "state list count",
        &before_list,
        100_001,
        "value 100001 over limit 100000",
    );
    refused("expression count", &before_expressions, ONE_OVER, over);
    refused(
        "action count",
        &[&before_expressions[..], &[0]].concat(),
        ONE_OVER,
        over,
    );
    refused("node count", &before_nodes, ONE_OVER, over);

    let strings = [&header(4)[..], &uint(200_000), &[0; 200_000]].concat();
    let empty = document(vec![spacer()], 0);
    let after_strings = [
        &TITLE_AND_EMPTY_TABLES[..],
        &SPACER_ROOT,
        &NO_HANDLERS_SOURCES_OR_META,
    ]
    .concat();
    assert_reads(
        &[&strings[..], &after_strings].concat(),
        &empty,
        "string count",
    );
    assert_reads_itself(
        &state_list(Value::list(vec![Value::Null; 100_000])),
        "state list count",
    );
    let mut long = source.clone();
    long.exprs = vec![source.exprs[0].clone(); 200_000];
    assert_reads_itself(&long, "expression count");
    let mut long = source.clone();
    long.actions = vec![source.actions[0].clone(); 200_000];
    assert_reads_itself(&long, "action count");
    let mut long = source.clone();
    long.nodes.resize(200_000, spacer());
    assert_reads_itself(&long, "node count");
}

fn assert_reads_itself(source: &Document, context: &str) {
    assert_reads(&source.encoded().unwrap(), source, context);
}

#[test]
fn a_document_of_sixteen_megabytes_is_read_and_one_byte_more_is_too_large() {
    let limit = LIMITS.bytes as usize;
    assert_eq!(limit, 16 << 20);
    let rest = [
        &TITLE_AND_EMPTY_TABLES[..],
        &SPACER_ROOT,
        &NO_HANDLERS_SOURCES_OR_META,
    ]
    .concat();
    let mut bytes = [header(4), vec![17, 0]].concat();
    for _ in 0..15 {
        bytes.extend(uint(1 << 20));
        bytes.resize(bytes.len() + (1 << 20), b'x');
    }
    let last = limit - bytes.len() - rest.len() - 3;
    assert_eq!(uint(last).len(), 3);
    bytes.extend(uint(last));
    bytes.resize(bytes.len() + last, b'x');
    bytes.extend(rest);
    assert_eq!(bytes.len(), limit);
    assert_reads(&bytes, &document(vec![spacer()], 0), "document size");
    bytes.push(0);
    assert_failure(&bytes, "too large", 0, "document size");
}

#[test]
fn values_and_trees_end_at_the_deepest_level() {
    let nested = |lists: usize| {
        let item = (0..lists).fold(Value::Bool(true), |item, _| Value::list(vec![item]));
        state_list(item)
    };
    assert_reads_itself(&nested(63), "state list element");
    let refused = nested(64).encoded().unwrap();
    let before_lists = Fixture::tables(4, &["", "x"], None).bytes.len() + 3;
    assert_failure(
        &refused,
        "value too deep",
        before_lists + 128,
        "state list element",
    );

    let chain = |depth: usize| {
        let mut nodes: Vec<_> = (1..=depth)
            .map(|child| parent(NodeKind::Vstack, [child]))
            .collect();
        nodes.push(spacer());
        document(nodes, 0)
    };
    assert_reads_itself(&chain(64), "tree depth");
    let refused = chain(65).encoded().unwrap();
    assert_failure(&refused, "tree too deep", 65, "tree depth");
}

#[test]
fn shapes_and_their_keys_have_limits_of_their_own() {
    let shaped = state_list(record(&[("x", Value::Int(5))]));
    let bytes = shaped.encoded().unwrap();
    assert_eq!(bytes[4], 6);
    assert_reads(&bytes, &shaped, "one shape");

    let before_shapes = Fixture::tables(6, &[""], None).bytes;
    let rest = [
        &TITLE_AND_EMPTY_TABLES[..],
        &SPACER_ROOT,
        &NO_HANDLERS_SOURCES_OR_META,
        &[0],
    ]
    .concat();
    let shapes = |count: usize| [&before_shapes[..], &uint(count), &[1, 0].repeat(count)].concat();
    let full = [&shapes(16_384)[..], &rest].concat();
    assert_reads(&full, &document(vec![spacer()], 0), "shape count");
    let input = [&before_shapes[..], &uint(16_385)].concat();
    let message = "value 16385 over limit 16384";
    assert_failure(&input, message, input.len(), "shape count");

    let names: Vec<String> = (0..100_000).map(|n| format!("{n:05}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let keys: Vec<u8> = (0..100_000).flat_map(uint).collect();
    let shape = [&uint(100_000)[..], &keys].concat();
    let two = |count| {
        [
            &Fixture::tables(6, &names, None).bytes[..],
            &uint(count),
            &shape,
            &shape,
        ]
        .concat()
    };
    let full = [&two(2)[..], &rest].concat();
    assert!(decode(&full, DecodeProfile::Standard).is_ok());
    let input = [&two(3)[..], &[1]].concat();
    assert_failure(&input, "bad shape", input.len(), "keys of all shapes");
}

#[test]
fn an_expression_has_at_most_4096_instructions() {
    let mut long = document(vec![spacer()], 0);
    long.exprs = vec![Expr::new(vec![Instr::Push(Value::Null); 4096])];
    assert_reads_itself(&long, "instruction count");
    let before_count = Fixture::tables(4, &[""], None).bytes;
    let input = [&before_count[..], &[0, 0, 0, 1], &uint(4097)].concat();
    assert_failure(
        &input,
        "value 4097 over limit 4096",
        input.len(),
        "instruction count",
    );
}

#[test]
fn every_fixed_limit_names_the_value_and_its_place() {
    let join = |start: &[u8], rest: &[u8]| [start, rest].concat();
    let before_state = join(&Fixture::tables(4, &[""], None).bytes, &[0]);
    let before_functions = join(&before_state, &[0]);
    let before_expressions = join(&before_functions, &[0]);
    let instruction = join(&before_expressions, &[1, 1]);
    let before_actions = join(&before_expressions, &[0]);
    let action = join(&before_actions, &[1]);
    let operation = join(&action, &[1]);
    let before_nodes = join(&before_actions, &[0]);
    let before_handlers = join(&before_nodes, &SPACER_ROOT);
    let before_sources = join(&before_handlers, &[0]);
    let before_vectors = [
        &Fixture::tables(5, &[""], None).bytes[..],
        &TITLE_AND_EMPTY_TABLES,
        &SPACER_ROOT,
        &NO_HANDLERS_SOURCES_OR_META,
    ]
    .concat();
    let with_function = join(
        &Fixture::tables(4, &["", "a.b", "h"], None).bytes,
        &[0, 1, 2, 0, 1, 1],
    );
    let with_action = [&with_function[..], &[0, 1, 0], &SPACER_ROOT].concat();
    let cases = [
        ("state count", before_state, 4096),
        ("function count", before_functions, 1024),
        ("action operation count", action.clone(), 1024),
        (
            "node property count",
            join(&before_nodes, &[1, SPACER, 0]),
            64,
        ),
        (
            "node child count",
            join(&before_nodes, &[1, SPACER, 0, 0]),
            1,
        ),
        ("handler count", before_handlers, 256),
        ("source count", before_sources, 64),
        ("vector count", before_vectors, 4096),
        ("handler parameter count", join(&with_action, &[1, 2]), 16),
        (
            "source argument count",
            join(&with_action, &[0, 1, 0, 0]),
            16,
        ),
        ("local index", join(&instruction, &[2]), 255),
        ("jump target", join(&instruction, &[7]), 4096),
        ("jump-if-false target", join(&instruction, &[8]), 4096),
        ("concat count", join(&instruction, &[10]), 4096),
        ("make-list count", join(&instruction, &[11]), 4096),
        ("make-record key count", join(&instruction, &[12]), 256),
        ("emit argument count", join(&operation, &[4, 0]), 64),
        ("animate duration", join(&operation, &[6]), 60_000),
        ("set-local index", join(&operation, &[10]), 255),
        (
            "host action argument count",
            join(&with_function, &[0, 1, 1, 8, 0]),
            16,
        ),
    ];
    for (field, prefix, limit) in cases {
        let input = join(&prefix, &uint(limit + 1));
        let message = format!("value {} over limit {limit}", limit + 1);
        assert_failure(&input, &message, input.len(), field);
    }

    let nested = join(&action, &[1, 6, 0].repeat(16));
    assert_failure(
        &nested,
        "actions too deep",
        nested.len(),
        "nested animate operations",
    );
    let apply = join(&instruction, &[14, 0, 65]);
    assert_failure(
        &apply,
        "too many arguments",
        apply.len(),
        "apply argument count",
    );
    let host = join(&with_function, &[1, 1, 13, 0, 17]);
    assert_failure(
        &host,
        "too many arguments",
        host.len(),
        "host instruction argument count",
    );

    let mut keys: Vec<String> = (0..65).map(|n| format!("k{n}")).collect();
    keys.sort();
    let strings: Vec<&str> = std::iter::once("")
        .chain(keys.iter().map(String::as_str))
        .collect();
    let metadata = [
        &Fixture::tables(6, &strings, Some(&[(1..=65).collect()])).bytes[..],
        &TITLE_AND_EMPTY_TABLES,
        &SPACER_ROOT,
        &[0, 0, 8, 0],
        &[0; 65],
    ]
    .concat();
    assert_failure(
        &join(&metadata, &[0]),
        "too much meta",
        metadata.len(),
        "metadata key count",
    );
}

#[test]
fn a_vector_at_each_limit_is_read_and_one_above_is_refused() {
    let mut alone = Fixture::default();
    alone.vector();
    let picture = Picture::decode(&alone.bytes, &VectorLimits::APP).unwrap();
    assert_eq!(
        (
            picture.nodes.len(),
            picture.point_count(),
            picture.gradients.len()
        ),
        (2, 2, 1)
    );
    let encoded = picture.encode();
    assert_eq!(
        Picture::decode(&encoded, &VectorLimits::APP)
            .unwrap()
            .encode(),
        encoded
    );
    assert_eq!(encoded, alone.bytes);

    let mut fixture = Fixture::tables(5, &[""], None);
    fixture.bytes.extend(TITLE_AND_EMPTY_TABLES);
    fixture.bytes.extend(SPACER_ROOT);
    fixture.bytes.extend(NO_HANDLERS_SOURCES_OR_META);
    let before_vectors = fixture.bytes.clone();
    fixture.bytes.push(1);
    let counts = fixture.vector();
    let bytes = fixture.bytes;
    let expected = document(vec![node(NodeKind::Spacer, Vec::new())], 0);
    let assert_reads = |limits, context: &str| {
        let decoded = decode_with_vector_limits(&bytes, DecodeProfile::Standard, limits).unwrap();
        assert_same(&read(&decoded), &expected, context);
        let found: Vec<_> = decoded.vectors().iter().map(Picture::encode).collect();
        assert_eq!(found, std::slice::from_ref(&encoded), "{context}");
    };
    let refused = |bytes: &[u8], limits, message: &str, offset: usize, context: &str| {
        let error = decode_with_vector_limits(bytes, DecodeProfile::Standard, limits).unwrap_err();
        assert_eq!(
            error,
            DecodeError {
                message: message.into(),
                offset
            },
            "{context}"
        );
    };
    type Field = fn(&mut VectorLimits) -> &mut usize;
    let cases: [(&str, Field, usize, &str, usize); 7] = [
        (
            "node count",
            |l| &mut l.max_nodes,
            2,
            "value 2 over limit 1",
            counts.nodes,
        ),
        (
            "point count",
            |l| &mut l.max_points,
            2,
            "value 4 over limit 2",
            counts.points,
        ),
        (
            "gradient stop count",
            |l| &mut l.max_stops,
            2,
            "value 2 over limit 1",
            counts.stops,
        ),
        (
            "group depth",
            |l| &mut l.max_depth,
            1,
            "vector: drawing nested too deeply",
            bytes.len(),
        ),
        (
            "gradient count",
            |l| &mut l.max_gradients,
            1,
            "value 1 over limit 0",
            counts.gradients,
        ),
        (
            "clip count",
            |l| &mut l.max_clips,
            1,
            "value 1 over limit 0",
            counts.clips,
        ),
        (
            "dash count",
            |l| &mut l.max_dash,
            1,
            "value 1 over limit 0",
            counts.dash,
        ),
    ];
    for (context, field, boundary, message, offset) in cases {
        let mut limits = VectorLimits::APP;
        *field(&mut limits) = boundary;
        assert_reads(limits, context);
        *field(&mut limits) -= 1;
        refused(&bytes, limits, message, offset, context);
    }
    let unused = VectorLimits {
        max_source_bytes: 0,
        max_use_depth: 0,
        ..VectorLimits::APP
    };
    assert_reads(unused, "source limits");
    let two = [&before_vectors[..], &[2], &encoded, &encoded].concat();
    for limits in [
        VectorLimits {
            max_nodes: 2,
            ..VectorLimits::APP
        },
        VectorLimits {
            max_points: 2,
            ..VectorLimits::APP
        },
    ] {
        refused(
            &two,
            limits,
            "vectors over limit",
            two.len(),
            "all vectors together",
        );
    }
}
