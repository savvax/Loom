use crate::{
    documents::{document, read, slot, spacer},
    pages::compiled,
};
use loom_compiler::{
    BinaryOp::Add,
    CALL_DEPTH_LIMIT, Document,
    EachOp::Map,
    Expr,
    Instr::{self, Apply, Binary, Each, Field, Local, Slot},
    PropKey, PropValue, SlotField, Trust, Value,
};
use loom_runtime::{binary::DecodeProfile, document::decode};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug, PartialEq)]
struct Facts {
    deps: BTreeSet<usize>,
    whole: BTreeSet<usize>,
    fields: Vec<SlotField>,
    uses_locals: bool,
    refinable: bool,
}

impl Facts {
    fn of(expression: &Expr) -> Facts {
        Facts {
            deps: expression.deps().iter().copied().collect(),
            whole: expression.whole_deps().iter().copied().collect(),
            fields: expression.field_deps().to_vec(),
            uses_locals: expression.uses_locals(),
            refinable: expression.refinable(),
        }
    }
}

fn linked_by_visiting_every_caller_in_every_pass(expressions: &[Expr]) -> Vec<Facts> {
    let mut facts: Vec<Facts> = expressions.iter().map(Facts::of).collect();
    let calls = |index: usize| !expressions[index].callees().is_empty();
    let callers: Vec<usize> = (0..expressions.len())
        .filter(|&index| calls(index))
        .collect();
    let reads_later_caller = callers.iter().any(|&index| {
        let callees = expressions[index].callees();
        callees
            .iter()
            .any(|&(callee, _)| callee > index && calls(callee))
    });
    let mut captured = HashMap::new();
    for _ in 0..=CALL_DEPTH_LIMIT {
        let mut has_changed = false;
        for &index in &callers {
            let mut merged = facts[index].clone();
            let lowest_of = |captured: &HashMap<usize, usize>, index: usize| {
                captured
                    .get(&index)
                    .copied()
                    .unwrap_or(expressions[index].lowest_local())
            };
            let previous = lowest_of(&captured, index);
            let mut lowest = previous;
            for (callee, base) in expressions[index].callees() {
                let other = facts[callee].clone();
                merged.deps.extend(other.deps);
                merged.whole.extend(other.whole);
                for field in other.fields {
                    if !merged.fields.contains(&field) {
                        merged.fields.push(field);
                    }
                }
                let local = lowest_of(&captured, callee);
                if base.is_some_and(|base| local < base) {
                    lowest = lowest.min(local);
                }
                merged.refinable |= other.refinable;
            }
            has_changed |= merged != facts[index] || lowest != previous;
            if lowest != previous {
                captured.insert(index, lowest);
            }
            merged.uses_locals |= lowest != usize::MAX;
            facts[index] = merged;
        }
        if !has_changed || !reads_later_caller {
            break;
        }
    }
    facts
}

fn program(codes: &[Vec<Instr>], slots: usize) -> Document {
    let mut source = document(vec![spacer()], 0);
    source.state = (0..slots)
        .map(|n| slot(&format!("s{n}"), Value::Null))
        .collect();
    source.exprs = codes.iter().map(|code| Expr::new(code.clone())).collect();
    source
}

fn decoded(source: &Document) -> Vec<Expr> {
    let bytes = source.encoded().unwrap();
    let mut expressions = read(&decode(&bytes, DecodeProfile::Standard).unwrap()).exprs;
    assert_eq!(expressions, source.exprs);
    Expr::link(&mut expressions);
    expressions
}

#[test]
fn callers_skipped_in_a_later_pass_keep_the_same_facts() {
    let mut seed = 9_u64;
    let mut below = |limit: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % limit
    };
    let chain = |next: &dyn Fn(i32) -> Option<i32>| -> Vec<Vec<Instr>> {
        (0..40)
            .map(|n| {
                std::iter::once(Slot(n))
                    .chain(next(n).map(|to| Apply(to, 0)))
                    .collect()
            })
            .collect()
    };
    let mut captures: Vec<Vec<Instr>> = (1..40).map(|n| vec![Each(Map, n, 3)]).collect();
    captures.push(vec![Local(1), Slot(70), Field("a".into())]);
    let mut graphs = vec![
        chain(&|n| Some((n + 1) % 40)),
        chain(&|n| (n < 39).then_some(n + 1)),
        chain(&|n| (n > 0).then_some(n - 1)),
        captures,
    ];
    for _ in 0..400 {
        let count = 1 + below(24);
        let mut graph = Vec::new();
        for _ in 0..count {
            let length = below(6);
            let mut code = Vec::new();
            for _ in 0..length {
                code.push(match below(8) {
                    0 | 1 => Slot(if below(4) == 0 {
                        60 + below(80)
                    } else {
                        below(5)
                    } as i32),
                    2 => Field(["a", "b", "c"][below(3)].into()),
                    3 => Local(below(4) as i32),
                    4..=6 => Apply(below(count) as i32, 0),
                    _ => Each(Map, below(count) as i32, below(4) as u8),
                });
            }
            graph.push(code);
        }
        graphs.push(graph);
    }
    for (place, codes) in graphs.iter().enumerate() {
        let source = program(codes, 140);
        let expected = linked_by_visiting_every_caller_in_every_pass(&source.exprs);
        let mut built = source.exprs.clone();
        Expr::link(&mut built);
        assert_eq!(
            built.iter().map(Facts::of).collect::<Vec<_>>(),
            expected,
            "graph {place}"
        );
        let found: Vec<Facts> = decoded(&source).iter().map(Facts::of).collect();
        assert_eq!(found, expected, "graph {place}");
    }
    let chain = decoded(&program(&graphs[1], 140));
    assert!(chain[0].deps().contains(&33));
    assert!(!chain[0].deps().contains(&34));
}

#[test]
fn shared_callers_keep_their_capture_bounds_and_field_order_after_decoding() {
    let codes = [
        vec![Slot(0), Each(Map, 4, 2)],
        vec![Slot(1), Each(Map, 4, 3)],
        vec![Apply(4, 0), Apply(3, 0), Binary(Add)],
        vec![Slot(67), Field("title".into()), Local(2), Binary(Add)],
        vec![Slot(8), Field("values".into()), Each(Map, 3, 4)],
        vec![Apply(3, 0), Apply(4, 0), Binary(Add)],
    ];
    let source = program(&codes, 70);
    let expressions = decoded(&source);
    let uses_locals: Vec<bool> = expressions.iter().map(Expr::uses_locals).collect();
    assert_eq!(uses_locals, [false, true, false, true, true, false]);
    assert_eq!(expressions[0].whole_deps(), [0]);
    assert_eq!(expressions[1].whole_deps(), [1]);
    let values = SlotField {
        slot: 8,
        name: "values".into(),
    };
    let title = SlotField {
        slot: 67,
        name: "title".into(),
    };
    for expression in &expressions[..3] {
        assert_eq!(expression.field_deps(), [values.clone(), title.clone()]);
    }
    assert_eq!(expressions[5].field_deps(), [title, values]);
    let mut executed = source.exprs;
    Expr::link_for_execution(&mut executed);
    assert_eq!(executed, expressions);
}

#[test]
fn repeated_field_reads_and_enum_conversions_reuse_their_first_expression() {
    let source = compiled(
        r#"
enum Status { idle, busy }
state item = ["title": "First", "label": "Second"]
state choice = "idle"
on update() { item = ["title": "Next", "label": "Other"]; choice = "busy" }
VStack {
    Text(item.title)
    Text(item.label)
    Text(item.title)
    Text(Status.from(choice))
    Text(Status.from(choice))
}
"#,
        Trust::Untrusted,
    );
    let shown = source.nodes[source.root as usize]
        .children
        .iter()
        .map(|&child| {
            let Some(&PropValue::Expr(index)) = source.nodes[child as usize].prop(PropKey::Text)
            else {
                panic!()
            };
            index
        });
    assert!(shown.eq([0, 1, 0, 3, 3]));
    let expressions = decoded(&source);
    assert_eq!(expressions.len(), 6);
    assert_eq!(
        expressions[0].field_deps(),
        [SlotField {
            slot: 0,
            name: "title".into()
        }]
    );
    assert_eq!(
        expressions[1].field_deps(),
        [SlotField {
            slot: 0,
            name: "label".into()
        }]
    );
}

#[test]
fn an_expression_that_calls_itself_keeps_its_own_slot() {
    let expressions = decoded(&program(&[vec![Slot(0), Apply(0, 1)]], 1));
    assert_eq!(expressions[0].deps(), [0]);
}
