use loom_compiler::{
    Action, ActionOp, BinaryOp, Builtin, Document, EachOp, Expr, Handler, Instr, Node, NodeKind,
    Prop, PropKey, PropValue, Record, Shape, Source, StateSlot, UnaryOp, Value,
};
use loom_runtime::{
    document as wire,
    model::{PropertyValue, StringId, TableRange, Value as WireValue},
};
use std::collections::BTreeSet;
use std::rc::Rc;

pub fn document(nodes: Vec<Node>, root: usize) -> Document {
    Document {
        title: "".into(),
        state: Vec::new(),
        exprs: Vec::new(),
        actions: Vec::new(),
        nodes,
        root: root as i32,
        functions: Vec::new(),
        handlers: Vec::new(),
        sources: Box::new([]),
        meta: Record::empty(),
        extra: None,
    }
}

pub fn node(kind: NodeKind, props: Vec<Prop>) -> Node {
    Node::new(kind, props, Vec::new())
}

pub fn parent(kind: NodeKind, children: impl IntoIterator<Item = usize>) -> Node {
    let children = children.into_iter().map(|child| child as i32).collect();
    Node::new(kind, Vec::new(), children)
}

pub fn spacer() -> Node {
    node(NodeKind::Spacer, Vec::new())
}

pub fn constant(key: PropKey, value: Value) -> Prop {
    Prop::new(key, PropValue::Constant(value))
}

pub fn int(key: PropKey, value: i64) -> Prop {
    constant(key, Value::Int(value))
}

pub fn text(value: &str) -> Prop {
    constant(PropKey::Text, Value::string(value))
}

pub fn record(fields: &[(&str, Value)]) -> Value {
    Value::Record(Record::from_pairs(
        fields
            .iter()
            .map(|(key, value)| (Rc::from(*key), value.clone())),
    ))
}

pub fn slot(name: &str, initial: Value) -> StateSlot {
    StateSlot {
        name: name.into(),
        initial,
    }
}

pub fn property_lists(lists: &[Vec<Prop>]) -> Document {
    let mut nodes = vec![parent(NodeKind::Vstack, 1..=lists.len())];
    nodes.extend(lists.iter().map(|list| node(NodeKind::Rect, list.clone())));
    document(nodes, 0)
}

pub fn assert_same(found: &Document, expected: &Document, context: &str) {
    assert_eq!(found.title, expected.title, "{context}");
    assert_eq!(found.state, expected.state, "{context}");
    assert_eq!(found.exprs, expected.exprs, "{context}");
    assert_eq!(found.actions, expected.actions, "{context}");
    assert_eq!(found.nodes, expected.nodes, "{context}");
    assert_eq!(found.root, expected.root, "{context}");
    assert_eq!(found.functions, expected.functions, "{context}");
    assert_eq!(found.handlers, expected.handlers, "{context}");
    assert_eq!(found.sources, expected.sources, "{context}");
    assert_eq!(found.meta, expected.meta, "{context}");
}

pub fn shared_lists(decoded: &wire::Document<'_>) -> usize {
    let lists = decoded.tree.nodes.iter().map(|node| node.properties);
    let starts: BTreeSet<_> = lists
        .filter(|list| list.count > 0)
        .map(|list| list.start)
        .collect();
    starts.len()
}

struct Reader<'d, 'a>(&'d wire::Document<'a>);

pub fn read(decoded: &wire::Document<'_>) -> Document {
    let reader = Reader(decoded);
    let program = &decoded.program;
    let list = |range: TableRange| range.slice(&decoded.tree.children).unwrap();
    Document {
        title: reader.text(decoded.title),
        state: decoded
            .slots
            .iter()
            .map(|slot| StateSlot {
                name: reader.text(slot.name),
                initial: reader.value(slot.initial),
            })
            .collect(),
        exprs: program
            .expressions
            .iter()
            .map(|code| code.slice(&program.instructions).unwrap())
            .map(|code| Expr::new(code.iter().map(|op| reader.instruction(op)).collect()))
            .collect(),
        actions: program
            .actions
            .iter()
            .map(|action| {
                assert!(!action.exclusive);
                Action {
                    ops: reader.operations(action.ops),
                    overlap: Default::default(),
                }
            })
            .collect(),
        nodes: decoded
            .tree
            .nodes
            .iter()
            .map(|node| Node {
                kind: *NodeKind::ALL
                    .iter()
                    .find(|&&kind| kind as u8 == node.kind)
                    .unwrap(),
                locals: node.locals,
                props: reader.properties(node.properties),
                children: list(node.children)
                    .iter()
                    .map(|child| child.0 as i32)
                    .collect(),
            })
            .collect(),
        root: decoded.root.0 as i32,
        functions: decoded
            .functions
            .iter()
            .map(|&name| reader.text(name))
            .collect(),
        handlers: decoded
            .handlers
            .iter()
            .map(|handler| Handler {
                name: reader.text(handler.name),
                parameters: handler.parameters.into(),
                action: handler.action.0 as i32,
            })
            .collect(),
        sources: decoded
            .sources
            .iter()
            .map(|source| Source {
                slot: source.slot.0 as i32,
                function: source.call.function as i32,
                args: reader.arguments(source.call.arguments),
            })
            .collect(),
        meta: match decoded.meta.map(|meta| reader.value(meta)) {
            Some(Value::Record(meta)) => meta,
            None => Record::empty(),
            other => panic!("{other:?}"),
        },
        extra: None,
    }
}

impl Reader<'_, '_> {
    fn text(&self, id: StringId) -> Rc<str> {
        self.0.constants.string(id).unwrap().into()
    }

    fn value(&self, value: WireValue) -> Value {
        match value {
            WireValue::Null => Value::Null,
            WireValue::Bool(value) => Value::Bool(value),
            WireValue::Int(value) => Value::Int(value),
            WireValue::Double(value) => Value::Double(value),
            WireValue::String(id) => Value::String(self.text(id)),
            WireValue::List(range) => {
                let items = self.0.constants.list(range).unwrap();
                Value::list(items.iter().map(|&item| self.value(item)).collect())
            }
            WireValue::Record(id) => {
                let (keys, values) = self.0.constants.record(id).unwrap();
                Value::Record(Record::new(
                    Shape::of_sorted(keys.iter().map(|&key| self.text(key)).collect()),
                    values.iter().map(|&value| self.value(value)).collect(),
                ))
            }
            WireValue::Spans(_) => panic!("spans in a document"),
        }
    }

    fn properties(&self, range: TableRange) -> Vec<Prop> {
        let list = range.slice(&self.0.tree.properties).unwrap();
        list.iter()
            .map(|property| Prop {
                key: *PropKey::ALL
                    .iter()
                    .find(|&&key| key as u16 == property.key)
                    .unwrap(),
                value: match property.value {
                    PropertyValue::Constant(value) => PropValue::Constant(self.value(value)),
                    PropertyValue::Expression(id) => PropValue::Expr(id.0 as i32),
                    PropertyValue::Binding(id) => PropValue::Binding(id.0 as i32),
                    PropertyValue::Action(id) => PropValue::Action(id.0 as i32),
                },
            })
            .collect()
    }

    fn instruction(&self, instruction: &wire::Instruction) -> Instr {
        use wire::Instruction as Op;
        match *instruction {
            Op::Push(value) => Instr::Push(self.value(value)),
            Op::Slot(slot) => Instr::Slot(slot.0 as i32),
            Op::Local(local) => Instr::Local(local.into()),
            Op::Field(name) => Instr::Field(self.text(name)),
            Op::Index => Instr::Index,
            Op::Unary(op) => Instr::Unary([UnaryOp::Not, UnaryOp::Neg][usize::from(op)]),
            Op::Binary(op) => Instr::Binary(BinaryOp::ALL[usize::from(op)]),
            Op::Jump(to) => Instr::Jump(to as i32),
            Op::JumpIfFalse(to) => Instr::JumpIfFalse(to as i32),
            Op::Call(function, count) => Instr::Call(Builtin::ALL[usize::from(function)], count),
            Op::Concat(count) => Instr::Concat(count as u16),
            Op::List(count) => Instr::MakeList(count as u16),
            Op::Record(keys) => {
                let keys = keys.slice(&self.0.program.literal_keys).unwrap();
                Instr::MakeRecord(keys.iter().map(|&key| self.text(key)).collect())
            }
            Op::Host(function, count) => Instr::Host(function as i32, count),
            Op::Apply(function, count) => Instr::Apply(function.0 as i32, count),
            Op::Each(op, function, base) => {
                let op = match op {
                    0 => EachOp::Map,
                    1 => EachOp::Filter,
                    _ => panic!("each {op}"),
                };
                Instr::Each(op, function.0 as i32, base)
            }
            Op::Frame(count) => Instr::Frame(count),
            Op::Store(local) => Instr::Store(local),
            Op::ShortCircuit(op, to) => {
                Instr::ShortCircuit(BinaryOp::ALL[usize::from(op)], to as i32)
            }
        }
    }

    fn operations(&self, range: TableRange) -> Vec<ActionOp> {
        let list = range.slice(&self.0.program.operations).unwrap();
        list.iter()
            .map(|op| match *op {
                wire::ActionOp::Set(slot, expr) => ActionOp::Set {
                    slot: slot.0 as i32,
                    expr: expr.0 as i32,
                },
                wire::ActionOp::Animate(duration, ops) => ActionOp::Animate {
                    duration: duration as i32,
                    curve: None,
                    ops: self.operations(ops),
                },
                ref other => panic!("{other:?}"),
            })
            .collect()
    }

    fn arguments(&self, range: TableRange) -> Vec<i32> {
        let list = range.slice(&self.0.program.arguments).unwrap();
        list.iter().map(|id| id.0 as i32).collect()
    }
}
