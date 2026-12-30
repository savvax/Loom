use Value::{Int, List, Record};
use loom_shader_program::*;

fn program(locals: Vec<Type>, body: Vec<Stmt>) -> Program {
    Program {
        kind: Kind::Fill,
        globals: vec![],
        global_values: vec![],
        functions: vec![Function { parameters: 0, locals, returns: Type::FLOAT4, body }],
    }
}

fn value(body: Vec<Value<'static>>, locals: usize, functions: usize) -> Value<'static> {
    let f = Record(vec![
        ("p", Int(0)),
        ("l", List(vec![Int(Type::INT.code()); locals])),
        ("r", Int(Type::FLOAT4.code())),
        ("b", List(body)),
    ]);
    Record(vec![
        ("v", Int(1)),
        ("kind", Value::String("fill")),
        ("g", List(vec![])),
        ("gv", List(vec![])),
        ("f", List(vec![f; functions])),
    ])
}

#[test]
fn type_codes_and_sizes() {
    for s in Scalar::ALL {
        for size in 0..=7 {
            for columns in 0..=7 {
                for count in [0, 1, 255, 256, 257] {
                    let t = Type { scalar: *s, size, columns, count };
                    let valid = (1..=4).contains(&size)
                        && count <= 256
                        && (columns == 1 || size >= 2 && columns == size && *s == Scalar::Float);
                    assert_eq!(Type::from_code(t.code()).ok(), valid.then_some(t))
                }
            }
        }
    }
    for code in [-1, i64::MIN, i64::MAX, 1 << 32 | 36] {
        assert!(Type::from_code(code).is_err())
    }
}

#[test]
fn counts_and_constants() {
    assert!(Program::from_value(&value(vec![], 1024, 128)).is_ok());
    for (n, f, msg) in [
        (1025, 1, "too many shader locals"),
        (0, 129, "too many shader functions"),
        (0, 0, "a shader program needs an entry function"),
    ] {
        assert_eq!(Program::from_value(&value(vec![], n, f)).unwrap_err(), msg)
    }
    let mut p = program(vec![], vec![]);
    p.globals = vec![Type::FLOAT; 1024];
    p.global_values = vec![vec![Expr::Float(1.)]; 1024];
    assert!(p.validate().is_ok());
    p.globals.push(Type::INT);
    p.global_values.push(vec![Expr::Int(1)]);
    assert_eq!(p.validate().unwrap_err(), "bad shader constants");
    p.globals = vec![Type { count: 256, ..Type::FLOAT3 }];
    p.global_values = vec![vec![Expr::Construct(Type::FLOAT3, vec![Expr::Float(1.)]); 256]];
    assert!(p.validate().is_ok());
    p.global_values[0][0] = Expr::Input(Input::SurfaceWorld);
    assert_eq!(p.validate().unwrap_err(), "bad shader constant");
}

#[test]
fn statement_expression_and_node_budgets() {
    let cond = List(vec![Int(3), Value::Bool(true)]);
    let branch = |body| List(vec![Int(1), cond.clone(), List(body), List(vec![])]);
    let mut body = vec![];
    for _ in 0..64 {
        body = vec![branch(body)]
    }
    assert!(Program::from_value(&value(body.clone(), 0, 1)).is_ok());
    assert_eq!(Program::from_value(&value(vec![branch(body)], 0, 1)).unwrap_err(), "bad shader statement");
    let mut e = List(vec![Int(1), Int(1)]);
    for _ in 0..254 {
        e = List(vec![Int(8), Int(0), e])
    }
    let assign = |v| List(vec![Int(0), Int(0), List(vec![]), v]);
    assert!(Program::from_value(&value(vec![assign(e.clone())], 1, 1)).is_ok());
    e = List(vec![Int(8), Int(0), e]);
    assert_eq!(Program::from_value(&value(vec![assign(e)], 1, 1)).unwrap_err(), "bad shader expression");
    let mut many = vec![branch(vec![]); 100_000];
    assert!(Program::from_value(&value(many.clone(), 0, 1)).is_ok());
    many.push(List(vec![Int(4)]));
    assert_eq!(Program::from_value(&value(many, 0, 1)).unwrap_err(), "shader program is too large");
}

#[test]
fn loop_bounds_slots_and_control_flow() {
    let check = |start, count, step, body| {
        program(vec![Type::INT, Type::UINT], vec![Stmt::Loop { slot: 0, start, count, step, body }]).validate()
    };
    let inner = |slot, count| Stmt::Loop { slot, start: 0, count, step: 1, body: vec![Stmt::Skip, Stmt::Exit] };
    assert!(check(-1024, 1024, 1, vec![inner(1, 64)]).is_ok());
    assert!(check(10, 0, -1, vec![]).is_ok());
    assert_eq!(check(0, 1024, 1, vec![inner(1, 65)]).unwrap_err(), "nested shader loops run at most 65536 times");
    for result in [
        check(0, 1025, 1, vec![]),
        check(0, 1, 0, vec![]),
        check(i32::MAX, 1, 1, vec![]),
        check(i32::MIN, 1, -1, vec![]),
        check(0, 1, 1, vec![inner(0, 1)]),
        check(0, 1, 1, vec![inner(3, 1)]),
    ] {
        assert_eq!(result.unwrap_err(), "bad shader loop")
    }
    assert_eq!(check(0, 1, 1, vec![Stmt::Assign(0, vec![], Expr::Int(0))]).unwrap_err(), "bad shader assignment");
    for s in [Stmt::Exit, Stmt::Skip] {
        assert_eq!(program(vec![], vec![s]).validate().unwrap_err(), "break and continue belong in a loop")
    }
}

#[test]
fn arity_paths_and_swizzles() {
    let ret = |e| List(vec![Int(3), e]);
    let literal = List(vec![Int(0), Int(1)]);
    let ctor = |n| List([Int(13), Int(Type::matrix(4).code())].into_iter().chain(vec![literal.clone(); n]).collect());
    let error = |e| Program::from_value(&value(vec![e], 1, 1)).unwrap_err();
    assert_eq!(error(ret(ctor(16))), "a return value must be float4");
    assert_eq!(error(ret(ctor(17))), "bad shader expression");
    let path =
        |n| List(vec![Int(0), Int(0), List(vec![List(vec![Int(1), List(vec![Int(1), Int(0)])]); n]), literal.clone()]);
    assert_eq!(error(path(5)), "bad shader assignment");
    for lanes in [vec![], vec![Int(4)], vec![Int(-1)], vec![Int(0); 5]] {
        assert_eq!(error(ret(List(vec![Int(15), literal.clone(), List(lanes)]))), "bad shader swizzle")
    }
    for lanes in [vec![0, 0], vec![4], vec![]] {
        let s = Stmt::Assign(0, vec![PathStep::Swizzle(lanes)], Expr::Float(0.));
        assert!(program(vec![Type::FLOAT4], vec![s]).validate().is_err())
    }
}

#[test]
fn numbers_are_checked_before_narrowing() {
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f32::MAX as f64 * 1.0001] {
        let e = List(vec![Int(3), List(vec![Int(0), Value::Double(v)])]);
        assert_eq!(Program::from_value(&value(vec![e], 0, 1)).unwrap_err(), "bad shader float")
    }
    for (tag, x) in [(1, 1 << 31), (1, -(1 << 31) - 1), (2, -1), (2, 1 << 32)] {
        let e = List(vec![Int(3), List(vec![Int(tag), Int(x)])]);
        assert_eq!(Program::from_value(&value(vec![e], 0, 1)).unwrap_err(), "bad shader integer")
    }
}

#[test]
fn entry_calls_and_resources() {
    let mut p = program(vec![], vec![]);
    for kind in Kind::ALL {
        p.kind = kind;
        p.functions[0].returns = kind.returns();
        for &i in Input::ALL {
            assert_eq!(p.type_of(&Expr::Input(i), 0).is_ok(), i.available(kind))
        }
        for &tex in Image::ALL {
            for lod in [None, Some(Box::new(Expr::Float(1.)))] {
                let valid = tex.available(kind) && (lod.is_none() || matches!(tex, Image::Input0 | Image::Input1));
                let v = Expr::Sample(tex, Box::new(Expr::Construct(Type::FLOAT2, vec![Expr::Float(0.)])), lod);
                assert_eq!(p.type_of(&v, 0).is_ok(), valid)
            }
        }
    }
    let mut p = program(vec![], vec![Stmt::Result(Some(Expr::Call(0, vec![])))]);
    assert_eq!(p.validate().unwrap_err(), "shader functions call only functions declared before them");
    p.functions.insert(0, Function { parameters: 0, locals: vec![], returns: Type::FLOAT4, body: vec![] });
    assert!(p.validate().is_ok());
    assert!(p.type_of(&Expr::Input(Input::Position), 0).is_err());
    p.functions[0].locals = vec![Type { count: 1, ..Type::INT }];
    p.functions[0].parameters = 1;
    assert_eq!(p.validate().unwrap_err(), "bad shader local")
}

#[test]
fn wire_limits_and_eof() {
    let p = program(vec![], vec![Stmt::Result(Some(Expr::Construct(Type::FLOAT4, vec![Expr::Float(-0.)])))]);
    let bytes = p.encode().unwrap();
    for n in 0..bytes.len() {
        assert!(Program::decode(&bytes[..n]).is_err())
    }
    assert_eq!(Program::decode(&bytes).unwrap().encode().unwrap(), bytes);
    for (data, message) in [
        (vec![0xff; 10], "varint overflow"),
        (vec![0, 0, 4, 1], "unexpected end"),
        (vec![0, 0, 255], "bad value tag"),
        (vec![0, 1, 0], "bad shape"),
        (vec![0, 0, 8, 0], "shape index 0"),
        (vec![1, 1, 255], "bad utf8"),
        (vec![0, 0, 5, 0], "string index 0"),
        (vec![0, 0, 0, 0], "trailing bytes"),
        (vec![0xc1, 0x9a, 12], "value 200001 over limit 200000"),
        (vec![0, 0x81, 0x80, 1], "value 16385 over limit 16384"),
        (vec![0, 0, 6, 0xa1, 0x8d, 6], "value 100001 over limit 100000"),
        (vec![0; 16 * 1024 * 1024 + 1], "too large"),
    ] {
        assert!(Program::decode(&data).unwrap_err().ends_with(message), "{message}")
    }
    let mut nested = vec![0, 0];
    nested.extend([6, 1].repeat(64));
    nested.push(0);
    assert!(Program::decode(&nested).unwrap_err().ends_with("value too deep"));
    assert_eq!(Program::decode_bundled(&nested).unwrap_err(), "not a Loom shader program");
}

#[test]
fn budgets_for_shared_tables_and_nested_lists() {
    let mut bytes = vec![0, 0, 6, 11];
    for _ in 0..11 {
        bytes.extend([6, 0xa0, 0x8d, 6]);
        bytes.resize(bytes.len() + 100_000, 0);
    }
    assert!(Program::decode(&bytes).unwrap_err().ends_with("too many constant values"));
    let mut text = vec![1, 0x81, 0x80, 0x40];
    text.resize((1 << 20) + 10, b'x');
    assert!(Program::decode(&text).unwrap_err().ends_with("value 1048577 over limit 1048576"));
    assert!(Program::decode(&[1, 1, b'a', 1, 2, 0, 0]).unwrap_err().ends_with("shape keys not sorted"));
    let mut deep = vec![0, 0];
    deep.extend([6, 1].repeat(128));
    deep.push(0);
    assert!(Program::decode_bundled(&deep).unwrap_err().ends_with("value too deep"));
}

#[test]
fn a_complete_value_can_be_embedded_in_metadata() {
    let p = program(vec![], vec![Stmt::Result(Some(Expr::Construct(Type::FLOAT4, vec![Expr::Float(1.)])))]);
    let encoded = p.value().unwrap();
    assert_eq!(Program::from_value(&encoded).unwrap(), p);
    let Record(fields) = encoded else { panic!() };
    assert_eq!(fields.iter().map(|(key, _)| *key).collect::<Vec<_>>(), ["f", "g", "gv", "kind", "v"]);
    assert_eq!(p.work().unwrap(), 3.);
}

#[test]
fn long_number_texts_are_refused() {
    let decode = |text| {
        let e = List(vec![Int(3), List(vec![Int(0), Value::String(text)])]);
        Program::from_value(&value(vec![e], 0, 1)).map(drop)
    };
    let longest = format!("1.{}", "0".repeat(16_382));
    let too_long = format!("{longest}0");
    for (text, accepted) in [("0x1", true), ("0X1", true), (&longest, true), (&too_long, false)] {
        let answer = decode(text.to_string().leak());
        assert_eq!(answer.err().as_deref() == Some("bad shader float"), !accepted, "{}", text.len())
    }
}

#[test]
fn a_byte_order_mark_is_dropped_from_texts() {
    let bytes = program(vec![], vec![]).encode().unwrap();
    let at = bytes.windows(5).position(|w| w == b"\x04fill").unwrap();
    let marked = [&bytes[..at], b"\x07\xef\xbb\xbffill", &bytes[at + 5..]].concat();
    assert_eq!(Program::decode(&marked).unwrap(), program(vec![], vec![]));
}

#[test]
fn a_loop_of_no_rounds_never_hides_the_work_of_the_other_branch() {
    let call = |i| Stmt::Result(Some(Expr::Call(i, vec![])));
    let run = |count, body| Stmt::Loop { slot: 0, start: 0, count, step: 1, body };
    let cost = |yes: Vec<Stmt>, no: Vec<Stmt>| {
        let mut p = program(vec![], vec![]);
        p.functions = (0..127)
            .map(|i| Function {
                parameters: 0,
                locals: vec![Type::INT],
                returns: Type::FLOAT4,
                body: vec![run(1024, if i == 0 { vec![] } else { vec![call(i - 1)] })],
            })
            .collect();
        p.functions.push(Function {
            parameters: 0,
            locals: vec![Type::INT],
            returns: Type::FLOAT4,
            body: vec![Stmt::Branch(Expr::Bool(true), yes, no)],
        });
        p.work().unwrap()
    };
    let never = || vec![run(0, vec![call(126)])];
    assert!(cost(never(), vec![Stmt::Result(Some(Expr::Call(0, vec![])))]) > 1000.);
    assert!(cost(vec![Stmt::Result(Some(Expr::Call(0, vec![])))], never()) > 1000.);
}

#[test]
fn a_shape_orders_keys_by_their_composed_text() {
    let mut bytes = b"\x02\x03e\xcc\x81\x01f\x01\x02\x00\x01\x00".to_vec();
    assert!(Program::decode(&bytes).unwrap_err().ends_with("shape keys not sorted"));
    bytes.swap(9, 10);
    assert_eq!(Program::decode(&bytes).unwrap_err(), "not a Loom shader program");
}

#[test]
fn swizzles_check_indices_and_unique_destinations_even_when_types_match() {
    let rhs = Expr::Construct(Type::FLOAT2, vec![Expr::Float(0.)]);
    let assign = |lanes| Stmt::Assign(0, vec![PathStep::Swizzle(lanes)], rhs.clone());
    let test = |s| program(vec![Type::FLOAT4], vec![s]).validate();
    assert!(test(assign(vec![0, 1])).is_ok());
    assert_eq!(test(assign(vec![0, 0])).unwrap_err(), "bad shader assignment");
    let p = program(vec![], vec![]);
    let read = |i| p.type_of(&Expr::Swizzle(Box::new(rhs.clone()), vec![i]), 0);
    assert_eq!(read(1), Ok(Type::FLOAT));
    assert_eq!(read(2).unwrap_err(), "bad shader expression");
}

#[test]
fn the_last_bit_of_a_limit_is_checked_before_conversion() {
    let mut bytes = vec![0x80; 9];
    bytes.push(2);
    assert_eq!(Program::decode(&bytes).unwrap_err(), "loom decode error at 10: varint overflow");
    let biggest = f32::MAX as f64;
    for n in [biggest.next_up(), -biggest.next_up()] {
        let e = List(vec![Int(3), List(vec![Int(0), Value::Double(n)])]);
        assert_eq!(Program::from_value(&value(vec![e], 0, 1)).unwrap_err(), "bad shader float");
    }
}

fn branch_call_chain(branches: &[usize]) -> Program {
    let functions = branches
        .iter()
        .enumerate()
        .map(|(i, &count)| {
            let one = Expr::Construct(Type::FLOAT4, vec![Expr::Float(1.)]);
            let mut body = vec![Stmt::Result(Some(if i == 0 {
                one.clone()
            } else {
                Expr::Call(i - 1, vec![])
            }))];
            for _ in 0..count {
                body = vec![Stmt::Branch(Expr::Bool(true), body, vec![]), Stmt::Result(Some(one.clone()))];
            }
            Function { parameters: 0, locals: vec![], returns: Type::FLOAT4, body }
        })
        .collect();
    Program { kind: Kind::Fill, globals: vec![], global_values: vec![], functions }
}

#[test]
fn a_chain_of_calls_inside_branches_is_refused() {
    let long = branch_call_chain(&[40; 128]);
    assert!(long.validate().is_ok());
    assert!(Machine::<8>::new(&long).is_err());
}

#[test]
fn the_deepest_program_runs_in_the_stack_of_a_worker() {
    let mut branches = vec![40];
    while Machine::<8>::new(&branch_call_chain(&[&branches[..], &[0]].concat())).is_ok() {
        branches.push(0);
    }
    assert!(branches.len() > 80);
    let program = branch_call_chain(&branches);
    let out = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            let mut machine = Machine::<8>::new(&program).unwrap();
            machine.run(1).map(|v| v[0])
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(out, [1., 1., 1., 1.]);
}
