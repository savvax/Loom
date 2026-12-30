use loom_compiler::{ActionOp, Document, PropValue, Value};
use std::ops::Range;

pub const SPACER: u8 = 5;
pub const SPACER_ROOT: [u8; 6] = [1, SPACER, 0, 0, 0, 0];
pub const STACK_AND_SPACER: [u8; 11] = [2, 0, 0, 0, 1, 1, SPACER, 0, 0, 0, 0];
pub const TITLE_AND_EMPTY_TABLES: [u8; 5] = [0; 5];
pub const NO_HANDLERS_SOURCES_OR_META: [u8; 4] = [0, 0, 7, 0];

pub fn header(version: u8) -> Vec<u8> {
    [b"LOOM", &[version, 0][..]].concat()
}

pub fn uint(value: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut value = value as u64;
    while value >= 128 {
        bytes.push(value as u8 | 128);
        value >>= 7;
    }
    bytes.push(value as u8);
    bytes
}

pub fn sint(value: i64) -> Vec<u8> {
    uint(((value << 1) ^ (value >> 63)) as usize)
}

#[derive(Clone, Copy, Debug)]
pub enum End {
    Text,
    Bytes,
    Fixed(&'static str),
}

impl End {
    fn failure(self, bytes: &Range<usize>, length: usize) -> (String, usize) {
        match self {
            End::Text if bytes.len() > length => (
                format!("value {} over limit {length}", bytes.len()),
                bytes.start,
            ),
            End::Text => ("string past end".into(), bytes.start),
            End::Bytes => ("unexpected end".into(), length),
            End::Fixed(message) => (message.into(), bytes.start),
        }
    }
}

#[derive(Default)]
pub struct Fixture {
    pub bytes: Vec<u8>,
    fields: Vec<(String, Range<usize>, End)>,
}

pub struct VectorCounts {
    pub nodes: usize,
    pub points: usize,
    pub stops: usize,
    pub gradients: usize,
    pub clips: usize,
    pub dash: usize,
}

impl Fixture {
    pub fn payload(&mut self, field: &str, end: End, bytes: &[u8]) -> Range<usize> {
        let start = self.bytes.len();
        self.bytes.extend(bytes);
        let range = start..self.bytes.len();
        self.fields.push((field.into(), range.clone(), end));
        range
    }

    pub fn fields(&mut self, field: &str, bytes: &[u8]) -> Range<usize> {
        self.payload(field, End::Bytes, bytes)
    }

    pub fn uint(&mut self, field: &str, value: usize) -> usize {
        self.fields(field, &uint(value)).end
    }

    fn float(&mut self, field: &str, value: f32) {
        self.payload(field, End::Fixed("unexpected end"), &value.to_le_bytes());
    }

    fn floats(&mut self, field: &str, values: &[f32]) -> usize {
        let count = self.uint(&format!("{field} count"), values.len());
        let bytes: Vec<u8> = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        self.payload(field, End::Fixed("floats past end"), &bytes);
        count
    }

    pub fn truncated(&self, length: usize) -> (String, usize, &str) {
        let (field, bytes, end) = self
            .fields
            .iter()
            .find(|(_, bytes, _)| bytes.contains(&length))
            .unwrap_or_else(|| panic!("no wire field at {length}"));
        let (message, offset) = end.failure(bytes, length);
        (message, offset, field)
    }

    pub fn tables(version: u8, strings: &[&str], shapes: Option<&[Vec<usize>]>) -> Fixture {
        let mut fixture = Fixture {
            bytes: header(version),
            ..Fixture::default()
        };
        fixture.uint("string count", strings.len());
        for (index, string) in strings.iter().enumerate() {
            let field = format!("string table entry {index}");
            fixture.uint(&format!("{field} length"), string.len());
            fixture.payload(&field, End::Text, string.as_bytes());
        }
        let Some(shapes) = shapes else {
            return fixture;
        };
        fixture.uint("shape count", shapes.len());
        for (index, keys) in shapes.iter().enumerate() {
            let ids = keys.iter().flat_map(|&key| uint(key));
            let bytes: Vec<u8> = uint(keys.len()).into_iter().chain(ids).collect();
            fixture.fields(&format!("shape {index} keys"), &bytes);
        }
        fixture
    }

    pub fn vector(&mut self) -> VectorCounts {
        self.fields("vector format", &[0]);
        self.float("vector width", 2.);
        self.float("vector height", 2.);
        let corners = [0., 0., 2., 2.];
        for (index, value) in corners.into_iter().enumerate() {
            self.float(&format!("view box coordinate {index}"), value);
        }
        self.fields("vector alignment and slice", &[5, 0]);
        self.uint("vector verb count", 2);
        self.payload("vector verbs", End::Fixed("verbs past end"), &[0, 1]);
        let points = self.floats("vector points", &corners);
        self.floats("vector transforms", &[]);
        let dash = self.floats("vector dashes", &[1.]);

        let gradients = self.uint("vector gradient count", 1);
        self.fields("linear gradient flags and transform", &[0, 0]);
        for (index, value) in corners.into_iter().enumerate() {
            self.float(&format!("gradient coordinate {index}"), value);
        }
        let stops = self.uint("gradient stop count", 2);
        for (index, (offset, color)) in [(0., 0x0000_00ff_u32), (1., 0xffff_ffff)]
            .into_iter()
            .enumerate()
        {
            self.float(&format!("gradient stop {index} offset"), offset);
            let end = End::Fixed("unexpected end");
            self.payload(
                &format!("gradient stop {index} color"),
                end,
                &color.to_be_bytes(),
            );
        }

        let clips = self.uint("vector clip count", 1);
        self.fields("empty user-space clip", &[1, 0, 0, 0]);
        self.uint("clip node count", 0);
        let nodes = self.uint("vector node count", 2);
        self.fields("group flags and transform", &[1, 0]);
        self.float("group opacity", 1.);
        self.fields("group clip and end", &[0, 2]);
        self.fields("shape flags and transform", &[0, 0]);
        self.float("shape opacity", 1.);
        self.fields("shape clip and path range", &[1, 0, 2, 0]);
        self.fields("gradient fill", &[3, 0]);
        self.float("fill opacity", 1.);
        self.fields("current-color stroke", &[2]);
        self.float("stroke opacity", 1.);
        self.float("stroke width", 1.);
        self.fields("stroke cap and join", &[0]);
        self.float("stroke miter", 4.);
        self.fields("stroke dash range", &[0, 1]);
        self.float("stroke dash offset", 0.);
        VectorCounts {
            nodes,
            points,
            stops,
            gradients,
            clips,
            dash,
        }
    }
}

#[derive(Default)]
struct Writer {
    body: Vec<u8>,
    strings: Vec<String>,
    shapes: Vec<Vec<usize>>,
    has_shapes: bool,
}

impl Writer {
    fn intern(&mut self, text: &str) -> usize {
        self.strings
            .iter()
            .position(|known| known == text)
            .unwrap_or_else(|| {
                self.strings.push(text.into());
                self.strings.len() - 1
            })
    }

    fn uint(&mut self, value: usize) {
        self.body.extend(uint(value));
    }

    fn string(&mut self, text: &str) {
        let id = self.intern(text);
        self.uint(id);
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Null => self.body.push(0),
            Value::Bool(value) => self.body.push(1 + u8::from(*value)),
            Value::Int(value) => {
                self.body.push(3);
                self.body.extend(sint(*value));
            }
            Value::Double(value) => {
                self.body.push(4);
                self.body.extend(value.to_le_bytes());
            }
            Value::String(text) => {
                self.body.push(5);
                self.string(text);
            }
            Value::List(items) => {
                self.body.push(6);
                self.uint(items.len());
                items.iter().for_each(|item| self.value(item));
            }
            Value::Record(fields) if self.has_shapes && !fields.is_empty() => {
                self.body.push(8);
                let keys: Vec<usize> = fields.iter().map(|(key, _)| self.intern(key)).collect();
                let known = self.shapes.iter().position(|shape| *shape == keys);
                let id = known.unwrap_or_else(|| {
                    self.shapes.push(keys);
                    self.shapes.len() - 1
                });
                self.uint(id);
                fields.values().iter().for_each(|value| self.value(value));
            }
            Value::Record(fields) => {
                self.body.push(7);
                self.uint(fields.len());
                for (key, value) in fields.iter() {
                    self.string(key);
                    self.value(value);
                }
            }
            Value::LongList(_) => panic!("a runtime list"),
        }
    }
}

pub fn constant_nodes(document: &Document, version: u8) -> Vec<u8> {
    let mut writer = Writer {
        has_shapes: version >= 6,
        ..Writer::default()
    };
    writer.string(&document.title);
    writer.body.extend([0; 4]);
    writer.uint(document.nodes.len());
    for node in &document.nodes {
        writer.body.extend([node.kind as u8, node.locals]);
        writer.uint(node.props.len());
        for prop in &node.props {
            let PropValue::Constant(value) = &prop.value else {
                panic!("{prop:?}")
            };
            writer
                .body
                .extend([u8::try_from(prop.key as u16).unwrap(), 0]);
            writer.value(value);
        }
        writer.uint(node.children.len());
        node.children
            .iter()
            .for_each(|&child| writer.uint(child as usize));
    }
    writer.uint(document.root as usize);
    writer.body.extend(NO_HANDLERS_SOURCES_OR_META);
    if version >= 5 {
        writer.uint(0);
    }
    let strings: Vec<&str> = writer.strings.iter().map(String::as_str).collect();
    let shapes = writer.has_shapes.then_some(writer.shapes.as_slice());
    [
        Fixture::tables(version, &strings, shapes).bytes,
        writer.body,
    ]
    .concat()
}

pub fn operations(ops: &[ActionOp]) -> Vec<u8> {
    let mut bytes = uint(ops.len());
    for op in ops {
        match op {
            ActionOp::Set { slot, expr } => {
                bytes.push(0);
                bytes.extend([uint(*slot as usize), uint(*expr as usize)].concat());
            }
            ActionOp::Animate {
                duration,
                curve: None,
                ops,
            } => {
                bytes.push(6);
                bytes.extend([uint(*duration as usize), operations(ops)].concat());
            }
            other => panic!("{other:?}"),
        }
    }
    bytes
}
