use loom_compiler::{
    BinaryOp::Add,
    EachOp::Map,
    Expr,
    Instr::{self, Apply, Binary, Each, Field, Local, Slot},
    SlotField,
};

fn field(slot: usize, name: &str) -> SlotField {
    SlotField { slot, name: name.into() }
}

#[test]
fn linking_keeps_independent_expressions_and_finds_a_last_caller() {
    let leaves: Vec<_> = (0..96).map(|i| Expr::new(vec![Slot(i), Field("value".into())])).collect();
    let mut expressions = Vec::new();
    Expr::link_for_execution(&mut expressions);
    assert!(expressions.is_empty());
    expressions.clone_from(&leaves);
    Expr::link_for_execution(&mut expressions);
    assert_eq!(expressions, leaves);
    expressions.push(Expr::new(vec![Apply(95, 0), Apply(0, 0), Binary(Add)]));
    Expr::link_for_execution(&mut expressions);
    let (last, others) = expressions.split_last().unwrap();
    assert_eq!(others, leaves);
    assert_eq!(last.field_deps(), [field(95, "value"), field(0, "value")]);
}

#[test]
fn ordered_calls_include_later_leaves_and_keep_field_order() {
    let mut expressions = [
        Expr::new(vec![Slot(0), Field("tax".into()), Apply(2, 0), Binary(Add)]),
        Expr::new(vec![Slot(1), Field("amount".into()), Apply(0, 0), Binary(Add)]),
        Expr::new(vec![Slot(0), Field("amount".into()), Slot(0), Field("tax".into()), Binary(Add)]),
    ];
    Expr::link_for_execution(&mut expressions);
    assert_eq!(expressions[1].field_deps(), [field(1, "amount"), field(0, "tax"), field(0, "amount")]);
    assert!(expressions[1].whole_deps().is_empty());
    let linked = expressions.clone();
    Expr::link_for_execution(&mut expressions);
    assert_eq!(expressions, linked);
}

#[test]
fn forward_calls_propagate_fields_and_captured_locals_across_passes() {
    let mut expressions = [
        Expr::new(vec![Slot(0), Each(Map, 1, 1)]),
        Expr::new(vec![Slot(1), Each(Map, 2, 3)]),
        Expr::new(vec![Local(0), Slot(65), Field("price".into()), Binary(Add)]),
    ];
    Expr::link_for_execution(&mut expressions);
    let first = &expressions[0];
    assert!(first.uses_locals());
    assert!(first.whole_deps().contains(&1));
    assert!(first.deps().contains(&65));
    assert_eq!(first.field_deps(), [field(65, "price")]);
}

#[test]
fn mutual_calls_propagate_fields_around_the_cycle() {
    let mut expressions: Vec<_> =
        (0..3).map(|i| Expr::new(vec![Slot(i), Field("value".into()), Apply((i + 1) % 3, 0), Binary(Add)])).collect();
    Expr::link_for_execution(&mut expressions);
    assert_eq!(expressions.len(), 3);
    for (expr, [a, b, c]) in expressions.iter().zip([[0, 1, 2], [1, 2, 0], [2, 0, 1]]) {
        assert_eq!(expr.field_deps(), [field(a, "value"), field(b, "value"), field(c, "value")]);
    }
}

#[test]
fn facts_of_an_expression_equal_a_second_look_at_its_code() {
    use loom_compiler::Instr::{Index, MakeList};
    use std::collections::BTreeSet;

    let mut seed = 5_u64;
    let mut below = |limit: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % limit
    };
    for _ in 0..400 {
        let code = (0..below(9))
            .map(|_| match below(10) {
                0..=2 => Slot(if below(4) == 0 { 60 + below(80) } else { below(5) } as i32),
                3 | 4 => Field(["a", "b", "c"][below(3)].into()),
                5 => Local(below(3) as i32),
                6 => Index,
                7 => MakeList(below(3) as u16),
                8 => Apply(below(400) as i32, 0),
                _ => Each(Map, below(400) as i32, below(3) as u8),
            })
            .collect();
        let expr = Expr::new(code);
        let mut deps = BTreeSet::new();
        let mut whole = BTreeSet::new();
        let mut fields = Vec::new();
        for (place, op) in expr.code.iter().enumerate() {
            let Slot(slot) = op else { continue };
            let slot = *slot as usize;
            deps.insert(slot);
            if let Some(Field(name)) = expr.code.get(place + 1) {
                let key = field(slot, name);
                if !fields.contains(&key) {
                    fields.push(key);
                }
            } else {
                whole.insert(slot);
            }
        }
        assert!(expr.deps().iter().copied().eq(deps));
        assert!(expr.whole_deps().iter().copied().eq(whole));
        assert_eq!(expr.field_deps(), fields);
    }
}

const STATE_GROUPS: [&[i32]; 8] =
    [&[], &[0], &[63, 64], &[127], &[64, 190, 4095], &[2047, 3002], &[2048, 4094], &[63, 127, 4095]];

fn linked(parts: &[&[i32]]) -> Expr {
    let mut expressions = vec![Expr::new((1..=parts.len()).map(|part| Apply(part as i32, 0)).collect())];
    expressions.extend(parts.iter().map(|slots| Expr::new(slots.iter().map(|&slot| Slot(slot)).collect())));
    Expr::link(&mut expressions);
    expressions.swap_remove(0)
}

fn sorted(parts: &[&[i32]]) -> Vec<usize> {
    let slots: std::collections::BTreeSet<usize> = parts.iter().copied().flatten().map(|&slot| slot as usize).collect();
    slots.into_iter().collect()
}

#[test]
fn a_caller_reads_the_slots_of_its_callees_across_a_large_state() {
    for left in STATE_GROUPS {
        for right in STATE_GROUPS {
            let expected = sorted(&[left, right]);
            assert_eq!(linked(&[left, right]).deps(), expected);
            assert_eq!(linked(&[left, right]).whole_deps(), expected);
            let backwards: Vec<i32> = expected.iter().rev().map(|&slot| slot as i32).collect();
            assert_eq!(linked(&[&backwards]).deps(), expected);
        }
    }
    let high = [4095, 200, 1];
    assert_eq!(linked(&[&high]).deps(), [1, 200, 4095]);
    assert_eq!(linked(&[&[64, 4095], &[2048]]).deps(), [64, 2048, 4095]);
    assert_eq!(linked(&[&[4095], &[64, 2048]]).deps(), [64, 2048, 4095]);
    assert_eq!(linked(&[&[64, 4095], &[], &[3]]).deps(), [3, 64, 4095]);
    assert_eq!(linked(&[&[300, 900], &[100]]).deps(), [100, 300, 900]);
}

#[test]
fn the_order_of_reads_does_not_change_the_slots() {
    let slots = [4095, 64, 130, 2048, 7, 2111];
    let mut ascending = slots;
    ascending.sort();
    let mut descending = ascending;
    descending.reverse();
    let expected = linked(&[&ascending]);
    assert_eq!(expected.deps(), [7, 64, 130, 2048, 2111, 4095]);
    let one_by_one: Vec<&[i32]> = descending.chunks(1).collect();
    let halves: [&[i32]; 3] = [&[2048], &[130, 64], &[4095, 7, 2111]];
    for parts in [&[&descending[..]][..], &one_by_one, &halves] {
        let other = linked(parts);
        assert_eq!((other.deps(), other.whole_deps()), (expected.deps(), expected.whole_deps()));
    }
    for (left, right) in [(&slots[..], &[4095][..]), (&[4095], &[4031]), (&[64], &[128])] {
        assert_ne!(linked(&[left]).deps(), linked(&[right]).deps());
    }
}

#[test]
fn random_reads_of_a_large_state_match_a_reference_set() {
    let mut state = 0x0510_75e7_u64;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let shapes = [(0, 64), (0, 201), (64, 64), (3000, 1096), (4032, 64), (0, 4096)];
    let draw = |draws: &mut dyn FnMut() -> u64| {
        let (start, count) = shapes[(draws() % shapes.len() as u64) as usize];
        (0..draws() % 5).map(|_| start + (draws() % count) as i32).collect::<Vec<_>>()
    };
    let build = |values: &[i32], draws: &mut dyn FnMut() -> u64| {
        let (mut own, mut parts) = (Vec::new(), Vec::new());
        for &value in values {
            if draws().is_multiple_of(2) { own.push(value) } else { parts.push([value]) }
        }
        let mut parts: Vec<&[i32]> = parts.iter().map(|part| &part[..]).collect();
        parts.push(&own);
        linked(&parts)
    };
    for _ in 0..2000 {
        let left = [draw(&mut next), draw(&mut next)].concat();
        let right = draw(&mut next);
        assert_eq!(build(&left, &mut next).deps(), sorted(&[&left]));
        assert_eq!(build(&right, &mut next).deps(), sorted(&[&right]));
        let expected = sorted(&[&left, &right]);
        assert_eq!(linked(&[&left, &right]).deps(), expected);
        let mut shuffled: Vec<i32> = expected.iter().map(|&slot| slot as i32).collect();
        let mut sizes = 0..shuffled.len();
        while sizes.len() > 1 {
            let to = sizes.start + ((u128::from(next()) * sizes.len() as u128) >> 64) as usize;
            shuffled.swap(sizes.start, to);
            sizes.start += 1;
        }
        assert_eq!(build(&shuffled, &mut next).deps(), expected);
        shuffled.sort_by(|a, b| b.cmp(a));
        assert_eq!(build(&shuffled, &mut next).deps(), expected);
    }
}

#[test]
fn shared_callers_keep_separate_capture_bounds_and_field_order() {
    use loom_compiler::Instr::JumpIfFalse;

    let mut expressions = [
        Expr::new(vec![Slot(0), Each(Map, 4, 2)]),
        Expr::new(vec![Slot(1), Each(Map, 4, 3)]),
        Expr::new(vec![Apply(4, 0), Apply(3, 0), Binary(Add)]),
        Expr::new(vec![Slot(67), Field("title".into()), Local(2), Binary(Add)]),
        Expr::new(vec![Slot(8), Field("values".into()), Each(Map, 3, 4)]),
        Expr::new(vec![Apply(3, 0), Apply(4, 0), Binary(Add)]),
    ];
    Expr::link(&mut expressions);
    assert_eq!(expressions.each_ref().map(Expr::uses_locals), [false, true, false, true, true, false]);
    assert_eq!(expressions[0].whole_deps(), [0]);
    assert_eq!(expressions[1].whole_deps(), [1]);
    let (values, title) = (field(8, "values"), field(67, "title"));
    for at in 0..3 {
        assert_eq!(expressions[at].field_deps(), [values.clone(), title.clone()]);
    }
    assert_eq!(expressions[5].field_deps(), [title, values]);
    let linked = expressions.clone();
    Expr::link(&mut expressions);
    assert_eq!(expressions, linked);

    let mut later =
        [Expr::new(vec![Apply(2, 0)]), Expr::new(vec![]), Expr::new(vec![Slot(0), Field("ready".into()), JumpIfFalse(5)])];
    Expr::link(&mut later);
    assert_eq!(later[0].field_deps(), [field(0, "ready")]);
}

#[derive(Debug, PartialEq)]
struct Facts {
    deps: std::collections::BTreeSet<usize>,
    whole: std::collections::BTreeSet<usize>,
    fields: Vec<SlotField>,
    uses_locals: bool,
    refinable: bool,
}

fn facts(expr: &Expr) -> Facts {
    Facts {
        deps: expr.deps().iter().copied().collect(),
        whole: expr.whole_deps().iter().copied().collect(),
        fields: expr.field_deps().to_vec(),
        uses_locals: expr.uses_locals(),
        refinable: expr.refinable(),
    }
}

fn linked_by_visiting_every_caller_in_every_pass(exprs: &[Expr]) -> Vec<Facts> {
    let mut all: Vec<Facts> = exprs.iter().map(facts).collect();
    let callers: Vec<usize> = (0..exprs.len()).filter(|&i| !exprs[i].callees().is_empty()).collect();
    let later = callers.iter().any(|&i| exprs[i].callees().iter().any(|&(f, _)| f > i && !exprs[f].callees().is_empty()));
    let mut captured = vec![None; exprs.len()];
    for _ in 0..=loom_compiler::CALL_DEPTH_LIMIT {
        let mut changed = false;
        for &i in &callers {
            let mut merged = Facts {
                deps: all[i].deps.clone(),
                whole: all[i].whole.clone(),
                fields: all[i].fields.clone(),
                ..all[i]
            };
            let previous = captured[i].unwrap_or_else(|| exprs[i].lowest_local());
            let mut lowest = previous;
            for (f, base) in exprs[i].callees() {
                merged.deps.extend(all[f].deps.iter().copied());
                merged.whole.extend(all[f].whole.iter().copied());
                for field in &all[f].fields {
                    if !merged.fields.contains(field) {
                        merged.fields.push(field.clone());
                    }
                }
                if let Some(base) = base {
                    let local = captured[f].unwrap_or_else(|| exprs[f].lowest_local());
                    if local < base {
                        lowest = lowest.min(local);
                    }
                }
                merged.refinable |= all[f].refinable;
            }
            changed |= merged != all[i] || lowest != previous;
            if lowest != previous {
                captured[i] = Some(lowest);
            }
            merged.uses_locals |= lowest != usize::MAX;
            all[i] = merged;
        }
        if !changed || !later {
            break;
        }
    }
    all
}

#[test]
fn callers_that_are_skipped_in_a_later_pass_keep_the_same_facts() {
    let mut seed = 9_u64;
    let mut below = |limit: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % limit
    };
    let mut graphs: Vec<Vec<Vec<Instr>>> = vec![
        (0..40).map(|i| vec![Slot(i), Apply((i + 1) % 40, 0)]).collect(),
        (0..40).map(|i| if i < 39 { vec![Slot(i), Apply(i + 1, 0)] } else { vec![Slot(39)] }).collect(),
        (0..40).map(|i| if i > 0 { vec![Slot(i), Apply(i - 1, 0)] } else { vec![Slot(0)] }).collect(),
        (0..40)
            .map(|i| if i < 39 { vec![Each(Map, i + 1, 3)] } else { vec![Local(1), Slot(70), Field("a".into())] })
            .collect(),
    ];
    for _ in 0..400 {
        let count = 1 + below(24);
        let graph = (0..count)
            .map(|_| {
                (0..below(6))
                    .map(|_| match below(8) {
                        0 | 1 => Slot(if below(4) == 0 { 60 + below(80) } else { below(5) } as i32),
                        2 => Field(["a", "b", "c"][below(3)].into()),
                        3 => Local(below(4) as i32),
                        4..=6 => Apply(below(count) as i32, 0),
                        _ => Each(Map, below(count) as i32, below(4) as u8),
                    })
                    .collect()
            })
            .collect();
        graphs.push(graph);
    }
    for (place, codes) in graphs.iter().enumerate() {
        let sources: Vec<Expr> = codes.iter().cloned().map(Expr::new).collect();
        let expected = linked_by_visiting_every_caller_in_every_pass(&sources);
        let mut linked = sources.clone();
        Expr::link(&mut linked);
        assert_eq!(linked.iter().map(facts).collect::<Vec<_>>(), expected, "graph {place}");
    }
    let mut chain: Vec<Expr> = graphs[1].iter().cloned().map(Expr::new).collect();
    Expr::link(&mut chain);
    assert!(chain[0].deps().contains(&33));
    assert!(!chain[0].deps().contains(&34));
}
