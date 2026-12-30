use crate::*;
use Value::{Bool, Double, Int, List, Record};

#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
    String(&'a str),
    List(Vec<Self>),
    Record(Vec<(&'a str, Self)>),
}

impl Value<'_> {
    fn field(&self, key: &str) -> Option<&Self> {
        if let Record(fields) = self { fields.iter().rev().find(|(k, _)| *k == key).map(|(_, v)| v) } else { None }
    }
    fn list(&self) -> Option<&[Self]> {
        if let List(l) = self { Some(l) } else { None }
    }
    fn int(&self) -> Result<i64> {
        if let Int(i) = self { Ok(*i) } else { Err("bad shader program".into()) }
    }
    fn index(&self) -> Result<usize> {
        Ok(usize::try_from(self.int()?).unwrap_or(usize::MAX))
    }
    fn int32(&self) -> Result<i32> {
        i32::try_from(self.int()?).map_err(|_| "bad shader integer".into())
    }
    fn as_int(&self) -> Option<i64> {
        match self {
            Int(i) => Some(*i),
            Double(x) if x.abs() < 9.2e18 => Some(*x as i64),
            Bool(v) => Some(*v as i64),
            Self::String(s) => s.parse().ok(),
            _ => None,
        }
    }
    fn float(&self) -> Result<f32> {
        let x = match self {
            Int(i) => Some(*i as f64),
            Double(d) => Some(*d),
            Bool(b) => Some(*b as u8 as f64),
            Self::String(s) => double(s),
            _ => None,
        };
        x.filter(|x| x.abs() <= f32::MAX as f64).map(|x| x as f32).ok_or_else(|| "bad shader float".into())
    }
    fn components(&self) -> Result<Vec<u8>> {
        let bad = "bad shader swizzle";
        let list = self.list().filter(|l| (1..=4).contains(&l.len())).ok_or(bad)?;
        list.iter()
            .map(|v| match v.int()? {
                c @ 0..=3 => Ok(c as u8),
                _ => Err(bad.into()),
            })
            .collect()
    }
}

fn types(l: &[Value<'_>]) -> Result<Vec<Type>> {
    l.iter().map(|v| Type::from_code(v.int()?)).collect()
}

impl Program {
    pub const VERSION: i64 = 1;
    pub fn from_value(v: &Value<'_>) -> Result<Self> {
        let bad = "not a Loom shader program";
        let (Some(Self::VERSION), Some(Value::String(name)), Some(List(g)), Some(List(gv)), Some(List(fs))) =
            (v.field("v").and_then(Value::as_int), v.field("kind"), v.field("g"), v.field("gv"), v.field("f"))
        else {
            return Err(bad.into());
        };
        let kind = Kind::ALL.into_iter().find(|k| k.name() == *name).ok_or(bad)?;
        let mut decoder = Decoder { nodes: 0 };
        let globals = types(g)?;
        let mut global_values = Vec::new();
        for item in gv {
            let list = item.list().ok_or("bad shader constant")?;
            let values = list.iter().map(|v| decoder.expr(v, 0)).collect::<Result<_>>()?;
            global_values.push(values);
        }
        if fs.len() > limits::FUNCTIONS {
            return Err("too many shader functions".into());
        }
        let mut functions = Vec::with_capacity(fs.len());
        for item in fs {
            let (Some(p), Some(List(l)), Some(r), Some(List(b))) = (
                item.field("p").and_then(Value::as_int),
                item.field("l"),
                item.field("r").and_then(Value::as_int),
                item.field("b"),
            ) else {
                return Err("bad shader function".into());
            };
            if l.len() > limits::LOCALS {
                return Err("too many shader locals".into());
            }
            functions.push(Function {
                parameters: usize::try_from(p).unwrap_or(usize::MAX),
                locals: types(l)?,
                returns: Type::from_code(r)?,
                body: decoder.block(b, 0)?,
            })
        }
        let p = Self { kind, globals, global_values, functions };
        p.validate()?;
        Ok(p)
    }

    pub fn value(&self) -> Result<Value<'static>> {
        self.validate()?;
        let functions = self
            .functions
            .iter()
            .map(|f| {
                Record(vec![
                    ("b", block(&f.body)),
                    ("l", codes(&f.locals)),
                    ("p", Int(f.parameters as i64)),
                    ("r", Int(f.returns.code())),
                ])
            })
            .collect();
        Ok(Record(vec![
            ("f", List(functions)),
            ("g", codes(&self.globals)),
            ("gv", List(self.global_values.iter().map(|v| List(v.iter().map(expr).collect())).collect())),
            ("kind", Value::String(self.kind.name())),
            ("v", Int(Self::VERSION)),
        ]))
    }
}

fn codes(ts: &[Type]) -> Value<'static> {
    List(ts.iter().map(|t| Int(t.code())).collect())
}
fn lanes(c: &[u8]) -> Value<'static> {
    List(c.iter().map(|&k| Int(k as i64)).collect())
}
fn expr(e: &Expr) -> Value<'static> {
    let args = |tag, i, a: &[Expr]| [Int(tag), Int(i)].into_iter().chain(a.iter().map(expr)).collect();
    List(match e {
        Expr::Float(x) => vec![Int(0), Double(*x as f64)],
        Expr::Int(i) => vec![Int(1), Int(*i as i64)],
        Expr::Uint(i) => vec![Int(2), Int(*i as i64)],
        Expr::Bool(b) => vec![Int(3), Bool(*b)],
        Expr::Local(i) => vec![Int(4), Int(*i as i64)],
        Expr::Global(i) => vec![Int(5), Int(*i as i64)],
        Expr::Input(i) => vec![Int(6), Int(*i as i64)],
        Expr::Argument(i) => vec![Int(7), expr(i)],
        Expr::Unary(op, a) => vec![Int(8), Int(*op as i64), expr(a)],
        Expr::Binary(op, a, b) => vec![Int(9), Int(*op as i64), expr(a), expr(b)],
        Expr::Select(c, a, b) => vec![Int(10), expr(c), expr(a), expr(b)],
        Expr::Call(i, a) => args(11, *i as i64, a),
        Expr::Intrinsic(k, a) => args(12, *k as i64, a),
        Expr::Construct(t, a) => args(13, t.code(), a),
        Expr::Convert(s, a) => vec![Int(14), Int(*s as i64), expr(a)],
        Expr::Swizzle(a, c) => vec![Int(15), expr(a), lanes(c)],
        Expr::Index(a, i) => vec![Int(16), expr(a), expr(i)],
        Expr::Sample(tex, uv, lod) => {
            [Int(17), Int(*tex as i64), expr(uv)].into_iter().chain(lod.as_deref().map(expr)).collect()
        }
    })
}
fn block(body: &[Stmt]) -> Value<'static> {
    List(
        body.iter()
            .map(|s| {
                List(match s {
                    Stmt::Assign(slot, path, e) => {
                        let steps = path
                            .iter()
                            .map(|step| {
                                List(match step {
                                    PathStep::Swizzle(c) => vec![Int(0), lanes(c)],
                                    PathStep::Index(i) => vec![Int(1), expr(i)],
                                })
                            })
                            .collect();
                        vec![Int(0), Int(*slot as i64), List(steps), expr(e)]
                    }
                    Stmt::Branch(c, a, b) => vec![Int(1), expr(c), block(a), block(b)],
                    Stmt::Loop { slot, start, count, step, body } => vec![
                        Int(2),
                        Int(*slot as i64),
                        Int(*start as i64),
                        Int(*count as i64),
                        Int(*step as i64),
                        block(body),
                    ],
                    Stmt::Result(e) => [Int(3)].into_iter().chain(e.as_ref().map(expr)).collect(),
                    Stmt::Exit => vec![Int(4)],
                    Stmt::Skip => vec![Int(5)],
                })
            })
            .collect(),
    )
}

struct Decoder {
    nodes: usize,
}
impl Decoder {
    fn count(&mut self) -> Result<()> {
        self.nodes += 1;
        if self.nodes > limits::NODES {
            return Err("shader program is too large".into());
        }
        Ok(())
    }
    fn block(&mut self, l: &[Value<'_>], depth: usize) -> Result<Vec<Stmt>> {
        l.iter().map(|s| self.stmt(s, depth + 1)).collect()
    }
    fn stmt(&mut self, v: &Value<'_>, depth: usize) -> Result<Stmt> {
        self.count()?;
        let bad = "bad shader statement";
        let l = v.list().filter(|_| depth <= limits::DEPTH).ok_or(bad)?;
        let d = depth + 1;
        Ok(match l {
            [Int(0), slot, steps, e] => {
                let err = "bad shader assignment";
                let steps = steps.list().filter(|s| s.len() <= 4).ok_or(err)?;
                let mut path = Vec::new();
                for step in steps {
                    let Some([tag, item]) = step.list() else { return Err(err.into()) };
                    path.push(match tag.int()? {
                        0 => PathStep::Swizzle(item.components()?),
                        1 => PathStep::Index(self.expr(item, d)?),
                        _ => return Err(err.into()),
                    });
                }
                Stmt::Assign(slot.index()?, path, self.expr(e, d)?)
            }
            [Int(1), c, a, b] => {
                let (List(a), List(b)) = (a, b) else { return Err("bad shader branch".into()) };
                Stmt::Branch(self.expr(c, d)?, self.block(a, depth)?, self.block(b, depth)?)
            }
            [Int(2), slot, start, count, step, body] => {
                let body = body.list().ok_or("bad shader loop")?;
                Stmt::Loop {
                    slot: slot.index()?,
                    start: start.int32()?,
                    count: count.index()?,
                    step: step.int32()?,
                    body: self.block(body, depth)?,
                }
            }
            [Int(3)] => Stmt::Result(None),
            [Int(3), e] => Stmt::Result(Some(self.expr(e, d)?)),
            [Int(4)] => Stmt::Exit,
            [Int(5)] => Stmt::Skip,
            _ => return Err(bad.into()),
        })
    }
    fn args(&mut self, values: &[Value<'_>], depth: usize) -> Result<Vec<Expr>> {
        if values.len() > 16 {
            return Err("bad shader expression".into());
        }
        values.iter().map(|v| self.expr(v, depth)).collect()
    }
    fn child(&mut self, v: &Value<'_>, d: usize) -> Result<Box<Expr>> {
        self.expr(v, d).map(Box::new)
    }
    fn expr(&mut self, v: &Value<'_>, depth: usize) -> Result<Expr> {
        self.count()?;
        let bad = "bad shader expression";
        let l = v.list().filter(|_| depth <= limits::DEPTH * 4).ok_or(bad)?;
        let d = depth + 1;
        Ok(match l {
            [Int(0), v] => Expr::Float(v.float()?),
            [Int(1), v] => Expr::Int(v.int32()?),
            [Int(2), v] => Expr::Uint(u32::try_from(v.int()?).map_err(|_| "bad shader integer")?),
            [Int(3), Bool(b)] => Expr::Bool(*b),
            [Int(3), _] => return Err("bad shader bool".into()),
            [Int(4), i] => Expr::Local(i.index()?),
            [Int(5), i] => Expr::Global(i.index()?),
            [Int(6), i] => Expr::Input(Input::decode(i.int()?, "bad shader input")?),
            [Int(7), i] => Expr::Argument(self.child(i, d)?),
            [Int(8), op, a] => Expr::Unary(Unary::decode(op.int()?, "bad shader operator")?, self.child(a, d)?),
            [Int(9), op, a, b] => {
                Expr::Binary(Binary::decode(op.int()?, "bad shader operator")?, self.child(a, d)?, self.child(b, d)?)
            }
            [Int(10), c, a, b] => Expr::Select(self.child(c, d)?, self.child(a, d)?, self.child(b, d)?),
            [Int(11), i, args @ ..] => Expr::Call(i.index()?, self.args(args, d)?),
            [Int(12), k, args @ ..] => {
                Expr::Intrinsic(Intrinsic::decode(k.int()?, "bad shader function")?, self.args(args, d)?)
            }
            [Int(13), t, args @ ..] => Expr::Construct(Type::from_code(t.int()?)?, self.args(args, d)?),
            [Int(14), s, a] => Expr::Convert(Scalar::decode(s.int()?, "bad shader conversion")?, self.child(a, d)?),
            [Int(15), a, c] => Expr::Swizzle(self.child(a, d)?, c.components()?),
            [Int(16), a, i] => Expr::Index(self.child(a, d)?, self.child(i, d)?),
            [Int(17), tex, uv, lod @ ..] if lod.len() <= 1 => Expr::Sample(
                Image::decode(tex.int()?, "bad shader texture")?,
                self.child(uv, d)?,
                lod.first().map(|v| self.child(v, d)).transpose()?,
            ),
            _ => return Err(bad.into()),
        })
    }
}

const LONGEST_NUMBER: usize = 16_384;

fn double(s: &str) -> Option<f64> {
    if s.len() > LONGEST_NUMBER {
        return None;
    }
    let unsigned = s.strip_prefix(['+', '-']).unwrap_or(s);
    let Some(hex) = unsigned.strip_prefix("0x").or_else(|| unsigned.strip_prefix("0X")) else { return s.parse().ok() };
    let (digits, mut power) = if let Some((digits, e)) = hex.split_once(['p', 'P']) {
        let abs = e.strip_prefix(['+', '-']).unwrap_or(e);
        if abs.is_empty() || !abs.bytes().all(|x| x.is_ascii_digit()) {
            return None;
        }
        let n = abs.parse::<i64>().unwrap_or(i64::MAX).min(1 << 32);
        (digits, if e.starts_with('-') { -n } else { n })
    } else {
        (hex, 0)
    };
    let (whole, frac) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    power -= 4 * frac.len() as i64;
    let mut bits = 0u64;
    let mut sticky = false;
    for c in whole.chars().chain(frac.chars()) {
        let nibble = c.to_digit(16)? as u64;
        if bits >> 60 == 0 {
            bits = (bits << 4) | nibble
        } else {
            power += 4;
            sticky |= nibble != 0
        }
    }
    let mantissa = (bits | sticky as u64) as f64;
    let x = if bits == 0 { 0. } else { mantissa * 2f64.powi(power.clamp(-512, 512) as i32) };
    Some(if s.starts_with('-') { -x } else { x })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_conversion_stops_at_both_endpoints() {
        let limit: f64 = 9.2e18;
        for sign in [-1., 1.] {
            assert_eq!(Double(sign * limit).as_int(), None);
            assert_eq!(Double(sign * limit.next_down()).as_int(), Some((sign * limit.next_down()) as i64));
        }
    }
}
