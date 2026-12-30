#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use loom_compiler::shader::compile;
use loom_shader_program::{Coverage, Input, Machine, PlacedLayer, Placement, Quad, Target};

fn machine(source: &str) -> Machine<4> {
    Machine::<4>::new(&compile(source, "s").unwrap()).unwrap()
}

fn run_one(m: &mut Machine<4>) -> [f32; 4] {
    let out = m.run(1);
    [out[0][0], out[1][0], out[2][0], out[3][0]]
}

fn four(m: &mut Machine<4>, p: [[f32; 2]; 4], mask: u32) -> [[f32; 4]; 4] {
    m.set_lanes(
        Input::Position,
        &[[p[0][0], p[1][0], p[2][0], p[3][0]], [p[0][1], p[1][1], p[2][1], p[3][1]]],
    );
    let c = m.run(mask);
    std::array::from_fn(|i| [c[0][i], c[1][i], c[2][i], c[3][i]])
}

fn assert_same(a: f32, b: f32, message: &str) {
    assert!(a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()), "{message}: {a} is not {b}");
}

fn whole(v: f32) -> i32 {
    if v.is_nan() { 0 } else { v.clamp(-2_147_483_648.0, 2_147_483_520.0) as i32 }
}

fn positive(v: f32) -> u32 {
    if v.is_nan() { 0 } else { v.clamp(0.0, 4_294_967_040.0) as u32 }
}

fn check(text: &str, expected: impl Fn(f32, f32) -> f32) {
    let values: [f32; 16] = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.0,
        -0.0,
        0.5,
        -0.5,
        1.5,
        -2.5,
        3e9,
        -3e9,
        1e-40,
        4_294_967_296.0,
        7.0,
        -7.0,
        33.0,
    ];
    let mut m = machine(&format!("LOOM_FILL(s) {{ float a = position.x, b = position.y; return half4({text}, 0, 0, 1); }}"));
    for b in values {
        for at in (0..values.len()).step_by(4) {
            let p = [
                [values[at], b],
                [values[at + 1], values[(at + 1) % 5]],
                [values[at + 2], b],
                [values[at + 3], values[(at + 3) % 5]],
            ];
            let colors = four(&mut m, p, 15);
            for i in 0..4 {
                assert_same(colors[i][0], expected(p[i][0], p[i][1]), &format!("{text} for {:?}", p[i]));
            }
            m.set(Input::Position, &[p[2][0], p[2][1]]);
            assert_same(run_one(&mut m)[0], expected(p[2][0], p[2][1]), &format!("{text} alone for {:?}", p[2]));
        }
    }
}

fn built_in_corpus() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join("Sources/LoomUI/Shaders/LoomShaders.metal")).unwrap();
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut depth: isize = 0;
    for line in text.replace("\r\n", "\n").split('\n') {
        if depth == 0 && current.is_empty() && (line.starts_with('#') || line.trim().is_empty()) {
            continue;
        }
        current.push_str(line);
        current.push('\n');
        depth += line.bytes().filter(|&b| b == b'{').count() as isize;
        depth -= line.bytes().filter(|&b| b == b'}').count() as isize;
        if depth == 0 && (line.contains('}') || line.ends_with(';')) {
            chunks.push(std::mem::take(&mut current));
        }
    }
    let helpers: Vec<&String> = chunks
        .iter()
        .filter(|c| c.starts_with("static ") || c.starts_with("constant "))
        .collect();
    chunks
        .iter()
        .filter_map(|chunk| {
            if !chunk.starts_with("LOOM_") {
                return None;
            }
            let open = chunk.find('(')?;
            let close = chunk.find(')')?;
            let name = chunk[open + 1..close].to_owned();
            let mut source = String::new();
            for &h in &helpers {
                let delim = if h.starts_with("constant ") { '[' } else { '(' };
                let Some(paren) = h.find(delim) else { continue };
                let used = if h.starts_with("constant ") {
                    let helper_name = h[..paren].split(' ').rfind(|s| !s.is_empty()).unwrap_or("_");
                    chunk.contains(helper_name)
                } else {
                    let helper_name = h[..paren].split(' ').rfind(|s| !s.is_empty()).unwrap_or("");
                    let needle = format!("{helper_name}(");
                    chunk.contains(&needle)
                        || helpers.iter().any(|&other| {
                            if other == h || !other.contains(&needle) {
                                return false;
                            }
                            let end = other.find('(').unwrap_or(other.len());
                            let other_name = other[..end].split(' ').rfind(|s| !s.is_empty()).unwrap_or("_");
                            chunk.contains(&format!("{other_name}("))
                        })
                };
                if used {
                    source.push_str(h);
                }
            }
            source.push_str(chunk);
            Some((name, source))
        })
        .collect()
}

#[test]
fn the_cost_counts_every_statement_and_call() {
    let cost = |body: &str| {
        machine(&format!(
            "static float4 keep(float4 v) {{ return v; }} LOOM_FILL(s) {{ float4 a = 1, b = 0; bool on = true; {body} return half4(a); }}"
        ))
        .cost()
    };
    let empty = cost("");
    let line = "a = b; b = a; if (on) { a = b; } ";
    assert!(cost(line) - empty >= 16.0);
    assert!(cost(&format!("for (int i = 0; i < 1000; i++) {{ {line} }}")) - empty >= 16_000.0);
    assert!(cost("for (int i = 0; i < 1000; i++) { a = keep(b); }") - empty >= 10_000.0);
    let identity = "float4x4 m = float4x4(float4(1, 0, 0, 0), float4(0, 1, 0, 0), float4(0, 0, 1, 0), float4(0, 0, 0, 1)); ";
    let made = cost(identity);
    assert!(cost(&format!("{identity}m = m * m;")) - made >= 64.0);
    assert!(cost(&format!("{identity}a.x = determinant(m);")) - made >= 100.0);
}

#[test]
fn constant_vectors_stay_the_same_while_their_copies_change() {
    let mut m = machine(
        r#"static float4 mixed(float2 p) {
            float4 v = float4(1, 2, 3, 4);
            v.x = v.w;
            v.w = p.y;
            v.yz = v.zy * float2(2, 0.5);
            return v;
        }
        LOOM_FILL(s) {
            float4 sum = 0;
            for (int i = 0; i < 3; i++) {
                float3 step = float3(0.5);
                step.y += position.x;
                step.x = step.y;
                sum += float4(step, 1) + mixed(position.yx);
            }
            return half4(sum);
        }"#,
    );
    m.set_lanes(Input::Position, &[[0.0, 1.0, 2.0, 3.0], [9.0; 4]]);
    for _ in 0..2 {
        let made = m.run(15);
        assert_eq!(made[0], [13.5, 16.5, 19.5, 22.5]);
        assert_eq!(made[1], [19.5, 22.5, 25.5, 28.5]);
        assert_eq!(made[2], [4.5; 4]);
        assert_eq!(made[3], [3.0, 6.0, 9.0, 12.0]);
    }
}

#[test]
fn the_determinant_of_four_columns() {
    let mut m = machine("LOOM_FILL(s) { return half4(determinant(float4x4(u.args[0], u.args[1], u.args[2], u.args[3]))); }");
    let cases = [
        ([[1.0, 2.0, 3.0, 4.0], [5.0, 6.0, 7.0, 8.0], [2.0, 6.0, 4.0, 8.0], [3.0, 1.0, 1.0, 2.0]], 72.0_f32),
        ([[2.0, 0.0, 0.0, 0.0], [0.0, 3.0, 0.0, 0.0], [0.0, 0.0, 4.0, 0.0], [0.0, 0.0, 0.0, 5.0]], 120.0),
        ([[0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]], -1.0),
    ];
    for (columns, expected) in cases {
        for (i, col) in columns.into_iter().enumerate() {
            m.set_argument(i, col);
        }
        assert!((run_one(&mut m)[0] - expected).abs() <= 0.001);
    }
}

#[test]
fn control_flow_calls_and_arrays() {
    let mut m = machine(
        r#"constant float weights[4] = {1, 2, 3, 4};
        static float twice(float x) { return x * 2; }
        static float pick(int i) { const float local[3] = {10, 20, 30}; return local[i]; }
        LOOM_FILL(s) {
            float sum = 0;
            for (int i = 0; i < 10; i++) {
                if (i == 1) { continue; }
                if (i == 4) { break; }
                sum += weights[i];
            }
            float3 v = float3(1, 2, 3);
            v.zx = v.xz;
            float2x2 m = float2x2(float2(1, 2), float2(3, 4));
            float2 w = m * float2(1, 1);
            return half4(sum, twice(twice(v.x)) + pick(7), w.x + w.y, position.x + u.args[1].y);
        }"#,
    );
    m.set(Input::Position, &[5.0, 6.0]);
    m.set_argument(1, [0.0, 0.5, 0.0, 0.0]);
    assert_eq!(run_one(&mut m), [8.0, 42.0, 10.0, 5.5]);
}

#[test]
fn work_counts_loops_calls_and_the_costlier_branch() {
    let work = |source: &str| compile(source, "s").unwrap().work().unwrap();
    let looped = |count: usize, body: &str| {
        format!("LOOM_FILL(s) {{ float sum = 0; for (int i = 0; i < {count}; i++) {{ {body} }} return half4(sum); }}")
    };
    let one = work(&looped(1, "sum += 1;"));
    let ten = work(&looped(10, "sum += 1;"));
    let more = work(&looped(100, "sum += 1;"));
    assert!(ten > one);
    assert!(((more - ten) - 10.0 * (ten - one)).abs() <= 0.001);
    let inside = "if (sum > 1.0) { sum += sin(sum) * cos(sum); } else { sum += 1; }";
    assert_eq!(
        work(&looped(8, inside)),
        work(&looped(8, &inside.replace("sum += 1;", "sum += 2 * sum;")))
    );
    let called = "static float wave(float x) { float sum = 0; for (int i = 0; i < 1000; i++) { sum += sin(x); } return sum; }\n";
    assert!(work(&format!("{called}{}", looped(1000, "sum += wave(sum);"))) > 1e6);
}

#[test]
fn open_loops_stop_at_their_bound_or_the_limit() {
    let cases: &[(&str, &[(f32, f32)])] = &[
        ("for (int i = 0; i < n; i++) { a += 1; }", &[(0.0, 0.0), (-3.0, 0.0), (5.0, 5.0), (1024.0, 1024.0), (5000.0, 1024.0)]),
        ("for (int i = -n; i <= n; i++) { if (i == 0) { continue; } a += 1; }", &[(0.0, 0.0), (4.0, 8.0), (-1.0, 0.0)]),
        ("for (int i = n; i > 0; i -= 3) { a += float(i); }", &[(10.0, 22.0), (0.0, 0.0)]),
        ("for (int i = 0; i < 20 && a < float(n); i += 2) { a += float(i); }", &[(5.0, 6.0), (1000.0, 90.0)]),
        ("for (uint i = 7u; i < uint(n); i++) { if (i == 9u) { break; } a += float(i); }", &[(8.0, 7.0), (100.0, 15.0), (3.0, 0.0)]),
        ("for (int i = 0; i < min(n, 6); i++) { for (int k = i; k < min(n, 90); k++) { a += 1; } }", &[(3.0, 6.0), (6.0, 21.0)]),
        ("int r = n > 4 ? -1 : 4; for (int y = -r; y <= r; y++) { for (int x = -r; x <= r; x++) { a += 1; } }", &[(3.0, 81.0), (9.0, 0.0)]),
        ("for (int i = 0; i < 9; i++) { for (int k = 0; k < i + 1; k++) { a += 1; } }", &[(0.0, 45.0)]),
        ("int i = 4; for (int i = 0; i < 5 - i; i++) { a += 1; }", &[(0.0, 3.0)]),
    ];
    for &(loop_code, values) in cases {
        let mut m = machine(&format!("LOOM_FILL(s) {{ float a = 0; int n = int(u.args[0].x); {loop_code} return half4(a); }}"));
        for &(n, expected) in values {
            m.set_argument(0, [n, 0.0, 0.0, 0.0]);
            assert_eq!(run_one(&mut m)[0], expected, "{loop_code} {n}");
        }
    }
}

#[test]
fn vectors_are_compared_by_component() {
    let cases = [
        ("float4(any(p < 0.0) ? 1 : 0, all(p < 9.0) ? 1 : 0, any(p.xy > p.yx) ? 1 : 0, all(p == p) ? 1 : 0)", [1.0, 1.0, 1.0, 1.0]),
        ("float4(any(p > 9.0) ? 1 : 0, all(p >= 0.0) ? 1 : 0, all(p.xy != p.xy) ? 1 : 0, any(!(p < 9.0)) ? 1 : 0)", [0.0, 0.0, 0.0, 0.0]),
        ("select(p, -p, p < 0.0)", [3.0, 2.0, 7.0, 0.5]),
        ("select(p, 1.0, p > 2.5 || p < -1.0)", [1.0, 2.0, 1.0, 0.5]),
        ("select(p, float4(8), p.x > p.y && true)", [8.0, 8.0, 8.0, 8.0]),
        ("float4(p.xy * float2x2(p.xy, p.zw), float2x2(p.xy, p.zw) * p.xy)", [13.0, -20.0, -5.0, 7.0]),
        ("float4(uint4(17, 18, 19, 20) % 5u)", [2.0, 3.0, 4.0, 0.0]),
        ("float4(7 - int4(1, 2, 3, 4) * 2)", [5.0, 3.0, 1.0, -1.0]),
        ("float4(int4(3) << 2)", [12.0, 12.0, 12.0, 12.0]),
        ("float4(int4(-7, 7, -8, 5) % 5)", [-2.0, 2.0, -3.0, 0.0]),
        ("float4(-17 % int4(5, -5, 3, 17))", [-2.0, -2.0, -2.0, 0.0]),
        ("select(float4(1), float4(2), p / 0.0 * 0.0 == p / 0.0 * 0.0)", [1.0, 1.0, 1.0, 1.0]),
        ("select(float4(1), float4(2), p / 0.0 * 0.0 != p)", [2.0, 2.0, 2.0, 2.0]),
        ("float4(any(p / 0.0 * 0.0 < 1.0) ? 1 : 0, all(!(p / 0.0 * 0.0 >= 1.0)) ? 1 : 0, 0, 0)", [0.0, 1.0, 0.0, 0.0]),
        ("float4(any(int2(position) % 2 == 1) ? 1 : 0, all(int2(position) % 2 == 1) ? 1 : 0, any(true) ? 1 : 0, all(false) ? 1 : 0)", [1.0, 0.0, 1.0, 0.0]),
    ];
    for (value, expected) in cases {
        let mut m = machine(&format!("LOOM_FILL(s) {{ float4 p = float4(3, 2, -7, 0.5); return half4({value}); }}"));
        m.set(Input::Position, &[5.0, 6.0]);
        assert_eq!(run_one(&mut m), expected, "{value}");
    }
}

#[test]
fn integers_wrap_like_the_gpu() {
    let mut m = machine(
        r#"LOOM_FILL(s) {
            uint h = 4000000000u * 3u;
            int d = 7 / (int(position.x) - 5);
            int r = -7 % 3;
            uint shifted = 1u << 33;
            return half4(float(h % 1000u), float(d), float(r), float(shifted));
        }"#,
    );
    m.set(Input::Position, &[5.0, 0.0]);
    let out = run_one(&mut m);
    assert_eq!(out[0], (4_000_000_000_u32.wrapping_mul(3) % 1000) as f32);
    assert_eq!(out[1], 7.0);
    assert_eq!(out[2], -1.0);
    assert_eq!(out[3], 2.0);
}

#[test]
fn four_points_that_take_different_ways_match_the_plain_algorithm() {
    let mut m = machine(
        r#"static float climb(float x) {
            if (x > 5) { return 100; }
            for (int i = 0; i < 8; i++) { if (i == int(x)) { return float(i) * 10; } }
            return -1;
        }
        LOOM_FILL(s) {
            float sum = 0;
            int last = -1;
            for (int i = 0; i < 40; i++) {
                if (i % 3 == int(position.x) % 3) { continue; }
                if (float(i) > position.y) { break; }
                for (int k = 0; k < 4; k++) { if (k > i || sum > 60) { break; } sum += 1; }
                last = i;
            }
            float list[4] = {1, 2, 3, 4};
            list[int(position.x) - 1] = sum;
            float2 turned = position;
            turned.yx = turned;
            float4 v = float4(list[0], list[1], list[2], list[3]);
            if (position.y > 20 && position.x < 3) { v.zyx = v.xyz; } else if (last < 0) { return half4(-5); }
            return half4(sum, climb(position.x) + turned.x * 0.5, v[int(position.y) - 2], sum > 30 ? float(last) : v.x);
        }"#,
    );
    let plain = |p: [f32; 2]| -> [f32; 4] {
        let mut sum = 0.0_f32;
        let mut last = -1_i32;
        for i in 0..40_i32 {
            if i % 3 == (p[0] as i32) % 3 {
                continue;
            }
            if i as f32 > p[1] {
                break;
            }
            for k in 0..4_i32 {
                if k > i || sum > 60.0 {
                    break;
                }
                sum += 1.0;
            }
            last = i;
        }
        let mut list = [1.0_f32, 2.0, 3.0, 4.0];
        list[(p[0] as i32 - 1).clamp(0, 3) as usize] = sum;
        let mut v = list;
        if p[1] > 20.0 && p[0] < 3.0 {
            v = [v[2], v[1], v[0], v[3]];
        } else if last < 0 {
            return [-5.0; 4];
        }
        let climbed = if p[0] > 5.0 { 100.0 } else { (p[0] as i32) as f32 * 10.0 };
        let end = if sum > 30.0 { last as f32 } else { v[0] };
        [sum, climbed + p[1] * 0.5, v[(p[1] as i32 - 2).clamp(0, 3) as usize], end]
    };
    let points: Vec<[f32; 2]> = (0..400)
        .map(|i| [(i * 7 % 13) as f32 * 0.5, (i * 11 % 83) as f32 * 0.5])
        .collect();
    for at in (0..points.len()).step_by(4) {
        let p = [points[at], points[at + 1], points[at + 2], points[at + 3]];
        let mask = if at % 16 == 0 { ((at / 16) % 16) as u32 } else { 15 };
        let colors = four(&mut m, p, mask);
        for i in 0..4 {
            if mask & (1 << i) != 0 {
                assert_eq!(colors[i], plain(p[i]), "{:?}", p[i]);
            }
        }
        m.set(Input::Position, &[p[1][0], p[1][1]]);
        assert_eq!(run_one(&mut m), plain(p[1]));
    }
}

#[test]
fn points_return_from_nested_loops_at_different_times() {
    let mut m = machine(
        r#"LOOM_FILL(s) {
            for (int i = 0; i < 6; i++) {
                for (int k = 0; k < 5; k++) {
                    if (k > int(position.x)) { return half4(float(i), float(k), 0, 1); }
                    if (i * 5 + k > int(position.y)) { return half4(float(i), float(k), 1, 1); }
                }
            }
            return half4(-1);
        }"#,
    );
    let colors = four(&mut m, [[1.0, 90.0], [9.0, 13.0], [9.0, 90.0], [3.0, 2.0]], 15);
    assert_eq!(colors, [[0.0, 2.0, 0.0, 1.0], [2.0, 4.0, 1.0, 1.0], [-1.0; 4], [0.0, 3.0, 1.0, 1.0]]);
}

#[test]
fn calls_in_conditions_run_for_the_points_that_need_them() {
    let mut m = machine(
        r#"static float half_of(float x) { if (x < 0) { return -1; } for (int i = 0; i < 9; i++) { if (float(i) * 2 >= x) { return float(i); } } return 9; }
        LOOM_FILL(s) {
            float x = position.x;
            bool both = x > 2 && half_of(x) > 2;
            bool one = x > 6 || half_of(x) == 1;
            return half4(both ? half_of(x) : half_of(-x), one ? 1.0 : 0.0, half_of(both ? 4.0 : x), 1);
        }"#,
    );
    let colors = four(&mut m, [[1.0, 0.0], [3.0, 0.0], [5.0, 0.0], [30.0, 0.0]], 15);
    assert_eq!(colors, [[-1.0, 1.0, 1.0, 1.0], [-1.0, 0.0, 2.0, 1.0], [3.0, 0.0, 2.0, 1.0], [9.0, 1.0, 2.0, 1.0]]);
}

#[test]
fn a_placed_sprite_covers_exactly_its_pixels() {
    let mut fragment = Machine::<8>::new(&compile(
        "LOOM_INSTANCE(dot) { return half4(instance.uv.x, instance.uv.y, position.x * 0.1, 1); }",
        "dot",
    ).unwrap()).unwrap();
    let mut placer = Machine::<8>::new(&compile(
        "LOOM_PLACE(spot) { return float4x4(float4(u.args[0].xy, u.args[0].z, 0), float4(0), float4(0), float4(1, 0, 0, 0)); }",
        "spot",
    ).unwrap()).unwrap();
    for (x, y, side) in [
        (8.3_f32, 3.0_f32, 7.0_f32),
        (0.2, 5.6, 5.0),
        (5.0, 3.0, 1.2),
        (5.0, 3.0, 40.0),
        (5.0, 3.0, 3.0),
        (1e20, 3.0, 7.0),
        (-1e20, 3.0, 7.0),
        (3e38, 3.0, 3e38),
        (5.0, 3.0, 1e30),
    ] {
        let mut color = vec![[0.0_f32; 4]; 60];
        let arguments = [[x, y, side, 0.0]];
        let batch = Placement { width: 10, height: 6, size: [10.0, 6.0], time: 0.0, arguments: &arguments, count: 1 };
        batch.draw(&mut fragment, &mut placer, Target::Dense(&mut color), &mut |_, _, _| [0.0; 4]);
        for row in 0..6 {
            for column in 0..10 {
                let px = column as f32 + 0.5;
                let u = (px - x) / side + 0.5;
                let v = (row as f32 + 0.5 - y) / side + 0.5;
                let is_inside = u >= 0.0 && u < 1.0 && v >= 0.0 && v < 1.0;
                assert_eq!(
                    color[row * 10 + column],
                    if is_inside { [u, v, px * 0.1, 1.0] } else { [0.0; 4] },
                    "{column}, {row}, side {side}"
                );
            }
        }
    }
}

#[test]
fn every_point_keeps_special_values() {
    let fmin = |a: f32, b: f32| if b < a { b } else { a };
    let fmax = |a: f32, b: f32| if b >= a { b } else { a };
    check("-a", |a, _| -a);
    check("a - b", |a, b| a - b);
    check("a / b", |a, b| a / b);
    check("abs(a)", |a, _| a.abs());
    check("min(a, b)", fmin);
    check("max(a, b)", fmax);
    check("clamp(a, b, 2.0)", |a, b| fmin(fmax(a, b), 2.0));
    check("saturate(a)", |a, _| fmin(fmax(a, 0.0), 1.0));
    check("sign(a)", |a, _| if a > 0.0 { 1.0 } else if a < 0.0 { -1.0 } else { 0.0 });
    check("floor(a)", |a, _| a.floor());
    check("ceil(a)", |a, _| a.ceil());
    check("trunc(a)", |a, _| a.trunc());
    check("round(a)", |a, _| a.round());
    check("fract(a)", |a, _| a - a.floor());
    check("sqrt(a)", |a, _| a.sqrt());
    check("step(a, b)", |a, b| if b < a { 0.0 } else { 1.0 });
    check("mix(a, b, 0.25)", |a, b| a + (b - a) * 0.25);
    check("fmod(a, b)", |a, b| a - b * (a / b).trunc());
    check("sin(a)", |a, _| a.sin());
    check("pow(a, b)", |a, b| a.powf(b));
    check("atan2(a, b)", |a, b| a.atan2(b));
    check("smoothstep(a, b, 1.0)", |a, b| {
        let t = fmin(fmax((1.0 - a) / (b - a), 0.0), 1.0);
        t * t * (3.0 - 2.0 * t)
    });
    check("a < b ? a : b", |a, b| if a < b { a } else { b });
    check("a >= b ? 1.0 : 0.0", |a, b| if a >= b { 1.0 } else { 0.0 });
    check("a != b ? 1.0 : 0.0", |a, b| if a != b { 1.0 } else { 0.0 });
    check("a > 0 && b > 0 ? 1.0 : 0.0", |a, b| if a > 0.0 && b > 0.0 { 1.0 } else { 0.0 });
    check("a > 0 || b > 0 ? 1.0 : 0.0", |a, b| if a > 0.0 || b > 0.0 { 1.0 } else { 0.0 });
}

#[test]
fn every_point_keeps_special_integers() {
    check("float(int(a))", |a, _| whole(a) as f32);
    check("float(uint(a))", |a, _| positive(a) as f32);
    check("float(int(a) / int(b))", |a, b| {
        let (x, y) = (whole(a), whole(b));
        (if y == 0 || (y == -1 && x == i32::MIN) { x } else { x / y }) as f32
    });
    check("float(int(a) % int(b))", |a, b| {
        let (x, y) = (whole(a), whole(b));
        (if y == 0 || y == -1 { 0 } else { x % y }) as f32
    });
    check("float(uint(a) / uint(b))", |a, b| {
        let (x, y) = (positive(a), positive(b));
        (if y == 0 { x } else { x / y }) as f32
    });
    check("float(int(a) * int(b))", |a, b| whole(a).wrapping_mul(whole(b)) as f32);
    check("float(int(a) + int(b))", |a, b| whole(a).wrapping_add(whole(b)) as f32);
    check("float(int(a) >> int(b))", |a, b| (whole(a) >> (whole(b) & 31)) as f32);
    check("float(uint(a) << uint(b))", |a, b| (positive(a) << (positive(b) & 31)) as f32);
    check("float(abs(int(a)))", |a, _| whole(a).wrapping_abs() as f32);
    check("float(max(uint(a), uint(b)))", |a, b| positive(a).max(positive(b)) as f32);
}

#[test]
fn pictures_are_read_only_for_points_that_need_them() {
    let mut m = machine(
        r#"LOOM_FILL(s) {
            half4 c = half4(0);
            if (position.x > 1) { c = inputs.sample0(position); }
            return c;
        }"#,
    );
    let p = [[0.0, 9.0], [5.0, 1.0], [6.0, 2.0], [7.0, 3.0]];
    m.set_lanes(Input::Position, &[[0.0, 5.0, 6.0, 7.0], [9.0, 1.0, 2.0, 3.0]]);
    let mut read = Vec::new();
    let out = m.run_with(0b1011, &mut |_, uv, _| {
        read.push(uv);
        [uv[0], uv[1], 3.0, 4.0]
    });
    let colors: [[f32; 4]; 4] = std::array::from_fn(|i| [out[0][i], out[1][i], out[2][i], out[3][i]]);
    assert_eq!(read, [p[1], p[3]]);
    assert_eq!(colors[0], [0.0; 4]);
    assert_eq!([colors[1], colors[3]], [[5.0, 1.0, 3.0, 4.0], [7.0, 3.0, 3.0, 4.0]]);
}

#[test]
fn built_in_corpus_runs_on_the_cpu() {
    for (name, source) in built_in_corpus() {
        let Ok(program) = compile(&source, &name) else { continue };
        let mut m = Machine::<8>::new(&program).unwrap();
        m.set(Input::Size, &[64.0, 32.0]);
        m.set(Input::Scale, &[2.0]);
        m.set(Input::Time, &[0.5]);
        for i in 0..8 {
            m.set_argument(i, [0.3, 0.6, 0.9, 1.0]);
        }
        for y in (0..32).step_by(7) {
            for x in (0..64).step_by(9) {
                m.set(Input::Position, &[x as f32, y as f32]);
                m.set(Input::Color, &[0.2, 0.4, 0.6, 1.0]);
                let out = m.run_with(1, &mut |_, uv, _| [uv[0], uv[1], 0.0, 1.0]);
                assert!(!out[0][0].is_nan() && !out[3][0].is_nan(), "{name} {x},{y}");
            }
        }
    }
}

#[test]
fn work_without_end_is_never_counted_as_none() {
    let loops = "for (int i = 0; i < 1024; i++) { for (int j = 0; j < 64; j++) {";
    let call = "sum += wave51(1);";
    let waves = (0..52)
        .map(|n| {
            let step = if n == 0 { "sum = x; ".to_owned() } else { format!("sum = wave{}(x); ", n - 1) };
            format!("static float wave{n}(float x) {{ float sum = 0; {loops} {} }} }} return sum; }}", step.repeat(16))
        })
        .collect::<Vec<_>>()
        .join("\n");
    for body in [
        call.to_owned(),
        format!("for (int i = 0; i < 0; i++) {{ {call} }} {call}"),
        format!("{call} for (int i = 0; i < 2; i++) {{ sum += 1; }}"),
    ] {
        let program = compile(&format!("{waves}\nLOOM_FILL(s) {{ float sum = 0; {body} return half4(sum); }}"), "s").unwrap();
        assert_eq!(program.work().unwrap(), f64::INFINITY, "{body}");
        assert_eq!(Machine::<8>::new(&program).unwrap().cost(), f64::INFINITY, "{body}");
    }
}

fn sprite_pair(fragment_source: &str) -> (Machine<8>, Machine<8>) {
    let placer_source = r#"
    LOOM_PLACE(spot) {
        float4 at = u.args[0];
        float4 step = u.args[2];
        float i = instance.index;
        return float4x4(float4(at.xy + step.xy * i, at.z, at.w + step.z * i),
                        u.args[1], float4(0), float4(step.w, 0, 0, 0));
    }"#;
    (
        Machine::<8>::new(&compile(fragment_source, "dot").unwrap()).unwrap(),
        Machine::<8>::new(&compile(placer_source, "spot").unwrap()).unwrap(),
    )
}

#[test]
fn sparse_tiles_match_dense_float_bits_for_overlapping_rotated_clipped_sprites() {
    let (width, height, size) = (67, 35, [67.0_f32, 35.0]);
    let mut layer = PlacedLayer::new(width, height).unwrap();
    let mut dense = vec![[0.0_f32; 4]; width * height];
    let paint = "LOOM_INSTANCE(dot) { return half4(instance.args); }";
    let uv = "LOOM_INSTANCE(dot) { return half4(instance.args.rgb + float3(instance.uv.x, instance.uv.y, instance.index * 0.125), instance.args.w); }";
    let cases = [
        (paint, [[33.0, 17.0, 100.0, 0.0], [0.125, -0.25, 0.5, 0.25], [0.0, 0.0, 0.0, 1.0]], 1),
        (uv, [[31.0, 31.0, 26.0, 0.7], [0.75, 0.25, 2.0, 0.6], [4.0, -7.0, 0.15, 1.0]], 4),
        (paint, [[66.2, 34.0, 17.0, 0.3], [3.0, 0.75, -0.5, 1.5], [-2.0, -1.0, 0.2, 2.0]], 3),
        (uv, [[-2.0, 4.0, 17.0, -0.4], [0.25, 0.125, 0.75, -0.5], [5.0, 1.0, 0.2, 1.0]], 2),
    ];
    for (shader, args, count) in cases {
        let (mut f, mut p) = sprite_pair(shader);
        let (mut g, mut q) = sprite_pair(shader);
        let batch = Placement { width, height, size, time: 0.25, arguments: &args, count };
        batch.draw(&mut f, &mut p, Target::Dense(&mut dense), &mut |_, _, _| [0.0; 4]);
        batch.draw(&mut g, &mut q, Target::Layer(&mut layer), &mut |_, _, _| [0.0; 4]);
    }
    let mut sparse = vec![[0.0_f32; 4]; dense.len()];
    let mut seen = std::collections::HashSet::new();
    layer.for_each_pixel(|at, value| {
        assert!(seen.insert(at));
        sparse[at] = value;
    });
    assert_eq!(seen.len(), dense.len());
    let bits = |v: &[f32; 4]| v.map(f32::to_bits);
    assert_eq!(sparse.iter().map(bits).collect::<Vec<_>>(), dense.iter().map(bits).collect::<Vec<_>>());
}

#[test]
fn sparse_tile_keeps_source_over_encounter_order_past_the_tile_edges() {
    let mut layer = PlacedLayer::new(65, 33).unwrap();
    let (mut f, mut p) = sprite_pair("LOOM_INSTANCE(dot) { return half4(instance.args); }");
    let red = [0.5_f32, 0.0, 0.0, 0.5];
    let blue = [0.0_f32, 0.0, 0.5, 0.5];
    for color in [red, blue] {
        let args = [[32.5, 31.5, 7.0, 0.0], color, [0.0, 0.0, 0.0, 1.0]];
        let batch = Placement { width: 65, height: 33, size: [65.0, 33.0], time: 0.0, arguments: &args, count: 1 };
        batch.draw(&mut f, &mut p, Target::Layer(&mut layer), &mut |_, _, _| [0.0; 4]);
    }
    let mut found = std::collections::HashMap::new();
    layer.for_each_pixel(|at, value| { found.insert(at, value); });
    let expected: [f32; 4] = std::array::from_fn(|i| blue[i] + red[i] * (1.0 - blue[3]));
    assert_eq!(found.get(&(31 * 65 + 31)), Some(&expected));
    assert_eq!(found.get(&(32 * 65 + 32)), Some(&expected));
    assert!(!found.contains_key(&0));
}

#[test]
fn shaders_read_target_size_in_pixels_and_opacity_stops_at_one() {
    let mut fragment = Machine::<8>::new(&compile(
        "LOOM_INSTANCE(dot) { return half4(u.targetSize.x, u.targetSize.y, 0, instance.opacity); }",
        "dot",
    ).unwrap()).unwrap();
    let mut placer = Machine::<8>::new(&compile(
        "LOOM_PLACE(spot) { return float4x4(float4(u.size * 0.5, u.targetSize.x * 0.25, 0), float4(0), float4(0), float4(2, 0, 0, 0)); }",
        "spot",
    ).unwrap()).unwrap();
    let mut coverage = Coverage::<8>::new(32, 32, [16.0, 16.0]).unwrap();
    assert!(!coverage.add(&mut placer, 1, 0.0, &[[0.0; 4]; 8]));
    let mut color = vec![[0.0_f32; 4]; 256];
    let batch = Placement { width: 16, height: 16, size: [4.0, 4.0], time: 0.0, arguments: &[], count: 1 };
    batch.draw(&mut fragment, &mut placer, Target::Dense(&mut color), &mut |_, _, _| [0.0; 4]);
    assert_eq!(color, vec![[16.0, 16.0, 0.0, 1.0]; 256]);
}

#[test]
fn stacked_bright_sprites_stay_finite() {
    let (mut fragment, mut placer) = sprite_pair("LOOM_INSTANCE(dot) { return half4(FLT_MAX, 0, 0, instance.index < 2 ? 0 : 1); }");
    let mut color = vec![[0.0_f32; 4]; 16];
    let args = [[2.0, 2.0, 8.0, 0.0], [1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]];
    let batch = Placement { width: 4, height: 4, size: [4.0, 4.0], time: 0.0, arguments: &args, count: 3 };
    batch.draw(&mut fragment, &mut placer, Target::Dense(&mut color), &mut |_, _, _| [0.0; 4]);
    assert_eq!(color, vec![[65_504.0, 0.0, 0.0, 1.0]; 16]);
}

#[test]
fn coverage_restores_time_and_instance_index_registers() {
    let source = "LOOM_PLACE(p) { return float4x4(u.args[0], float4(u.time), float4(instance.index), float4(1)); }";
    let mut m = Machine::<8>::new(&compile(source, "p").unwrap()).unwrap();
    m.set_argument(0, [7.0, 9.0, 3.0, 0.1]);
    m.set(Input::Time, &[23.0]);
    m.set(Input::InstanceIndex, &[33.0]);
    let saved = m.place().unwrap();
    assert_eq!(saved[4], 23.0);
    assert_eq!(saved[8], 33.0);
    let mut check = Coverage::<8>::new(64, 64, [64.0, 64.0]).unwrap();
    let mut args = [[0.0_f32; 4]; 8];
    args[0] = [16.0, 16.0, 2.0, 0.0];
    assert!(check.add(&mut m, 1, 2.0, &args));
    assert_eq!(m.place().unwrap(), saved);
    args[0] = [32.0, 32.0, 64.0, 0.0];
    assert!(!check.add(&mut m, 1, 3.0, &args));
    assert_eq!(m.place().unwrap(), saved);
}

#[test]
fn overlapping_sprites_remain_visible_when_movement_stops() {
    let mut f = Machine::<8>::new(&compile("LOOM_INSTANCE(s) { return half4(1, 0, 0, 1); }", "s").unwrap()).unwrap();
    let mut p = Machine::<8>::new(&compile(
        "LOOM_PLACE(p) { return float4x4(float4(u.size * 0.5, u.size.x, 0), float4(0), float4(0), float4(1)); }",
        "p",
    ).unwrap()).unwrap();
    for side in [128, 384] {
        let mut pixels = vec![[0.0_f32; 4]; side * side];
        let batch = Placement { width: side, height: side, size: [384.0, 384.0], time: 0.0, arguments: &[], count: 114 };
        batch.draw(&mut f, &mut p, Target::Dense(&mut pixels), &mut |_, _, _| [0.0; 4]);
        assert!(pixels.iter().all(|&px| px == [1.0, 0.0, 0.0, 1.0]));
    }
}

#[test]
fn packed_instances_use_cell_uv_and_blend_in_order() {
    let mut m = Machine::<8>::new(&compile("LOOM_INSTANCE(s) { return half4(instance.cellUV, instance.index, 0.5); }", "s").unwrap()).unwrap();
    let quad: [f32; 20] = [1.0, 0.5, 2.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.25, 0.0, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let packed = [quad, quad].concat();
    let mut pixels = [[0.0_f32; 4]; 2];
    let batch = Placement { width: 2, height: 1, size: [2.0, 1.0], time: 0.0, arguments: &[], count: 2 };
    assert!(batch.draw_records(&mut m, &packed, &mut pixels, &mut |_, _, _| [0.0; 4], false));
    assert_eq!(pixels, [[0.5625, 0.75, 1.0, 0.75], [0.9375, 0.75, 1.0, 0.75]]);
}

#[test]
fn packed_instance_blends_over_picture_and_leaves_neighbour_alone() {
    let mut m = Machine::<8>::new(&compile("LOOM_INSTANCE(s) { return half4(0.5, 0, 0, 0.5); }", "s").unwrap()).unwrap();
    let quad: [f32; 20] = [0.5, 0.5, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut pixels = [[0.0, 0.0, 1.0, 1.0]; 2];
    let batch = Placement { width: 2, height: 1, size: [2.0, 1.0], time: 0.0, arguments: &[], count: 1 };
    assert!(batch.draw_records(&mut m, &quad, &mut pixels, &mut |_, _, _| [0.0; 4], false));
    assert_eq!(pixels, [[0.5, 0.0, 0.5, 1.0], [0.0, 0.0, 1.0, 1.0]]);
}

#[test]
fn thin_turned_instance_pays_for_its_area_and_not_the_whole_box() {
    let mut m = Machine::<8>::new(&compile(
        "LOOM_INSTANCE(s) { float a = 0; for (int i = 0; i < 455; i++) { a += 1; } return half4(a, 0, 0, 1); }",
        "s",
    ).unwrap()).unwrap();
    let quad: [f32; 20] = [
        256.0, 256.0, 724.0, 0.5, 1.0, std::f32::consts::FRAC_PI_4, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0,
        0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    ];
    let (count, _, covered) = Quad::workload(Quad::record(&quad, 0, false).into_iter(), 512, 512, [512.0, 512.0]);
    assert_eq!(count, 1);
    assert!(m.cost() * (512 * 512) as f64 > 600_000_000.0);
    assert!(m.cost() * covered <= 600_000_000.0);
    let mut pixels = vec![[0.0_f32; 4]; 512 * 512];
    let batch = Placement { width: 512, height: 512, size: [512.0, 512.0], time: 0.0, arguments: &[], count: 1 };
    assert!(batch.draw_records(&mut m, &quad, &mut pixels, &mut |_, _, _| [0.0; 4], false));
    assert_eq!(pixels.iter().filter(|&&px| px == [1.0, 0.0, 0.0, 1.0]).count(), 512);
}

#[test]
fn a_frame_writes_every_pixel_of_every_row() {
    let mut m = Machine::<8>::new(&compile("LOOM_FILL(s) { return half4(position, u.time, u.args[0].x); }", "s").unwrap()).unwrap();
    m.set(Input::Time, &[7.0]);
    m.set_argument(0, [0.25, 0.0, 0.0, 0.0]);
    let mut pixels = vec![[0.0_f32; 4]; 33];
    for (y, row) in pixels.chunks_exact_mut(11).enumerate() {
        m.row(0.5, y as f32 + 0.5, 1.0, row, &mut |_, _, _| [0.0; 4]);
    }
    for (i, pixel) in pixels.iter().enumerate() {
        assert_eq!(*pixel, [(i % 11) as f32 + 0.5, (i / 11) as f32 + 0.5, 7.0, 0.25]);
    }
}

#[test]
fn a_placement_of_a_document_shader_runs_on_the_cpu() {
    let source = r#"LOOM_PLACE(dotsPlace) {
        float i = instance.index;
        float x = 4.0 + i * 8.0 + u.args[0].x;
        float4 look = i < 1.0 ? float4(1, 0, 0, 1) : float4(0, 0, 1, 1);
        return float4x4(float4(x, 4, 4, 0), look, float4(0), float4(i < 2.0 ? 1.0 : 0.0, 0, 0, 0));
    }"#;
    let mut m = Machine::<8>::new(&compile(source, "dotsPlace").unwrap()).unwrap();
    m.set(Input::InstanceIndex, &[1.0]);
    m.set_argument(0, [2.0, 0.0, 0.0, 0.0]);
    assert_eq!(m.place(), Some([14.0, 4.0, 4.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]));
}

fn painted_placer() -> Machine<8> {
    sprite_pair("LOOM_INSTANCE(dot) { return half4(instance.args); }").1
}

fn painted(center: [f32; 2], side: f32, turn: f32, opacity: f32) -> [[f32; 4]; 8] {
    let mut args = [[0.0; 4]; 8];
    args[0] = [center[0], center[1], side, turn];
    args[1] = [1.0, 0.0, 0.0, 1.0];
    args[2] = [0.0, 0.0, 0.0, opacity];
    args
}

#[test]
fn coverage_admits_small_sprites_across_batches_and_leaves_large_ones_to_the_dense_picture() {
    let mut placer = painted_placer();
    let size = [128.0, 128.0];
    let coverage = || Coverage::<8>::new(128, 128, size).unwrap();
    let small = painted([64.0, 64.0], 16.0, 0.0, 1.0);
    let mut sparse = coverage();
    assert!(sparse.add(&mut placer, 4, 0.0, &small));
    assert!(sparse.add(&mut placer, 4, 0.0, &small));
    assert!(!sparse.add(&mut placer, 1, 0.0, &small));
    assert!(!coverage().add(&mut placer, 1, 0.0, &painted([64.0, 64.0], 64.0, 0.0, 1.0)));
    assert!(!coverage().add(&mut placer, 1, 0.0, &painted([64.0, 64.0], 40.0, std::f32::consts::FRAC_PI_4, 1.0)));
}

#[test]
fn coverage_clips_bounds_the_preflight_and_restores_the_placer() {
    let mut placer = painted_placer();
    let size = [128.0, 64.0];
    let coverage = || Coverage::<8>::new(128, 64, size).unwrap();
    let outside = painted([-300.0, -300.0], 16.0, 0.0, 1.0);
    let clipped = painted([-24.0, 32.0], 64.0, 0.0, 1.0);
    let hidden = painted([64.0, 32.0], 120.0, 0.0, 0.0);
    placer.set(Input::InstanceIndex, &[33.0]);
    placer.set_argument(0, [7.0, 9.0, 3.0, 0.1]);
    let saved = placer.place().unwrap();
    let mut check = coverage();
    assert!(check.add(&mut placer, 1, 3.0, &outside));
    assert!(check.add(&mut placer, 1, 4.0, &hidden));
    assert!(check.add(&mut placer, 2, 5.0, &clipped));
    assert!(!check.add(&mut placer, 1, 6.0, &clipped));
    assert_eq!(placer.place().unwrap(), saved);
    let mut bounded = coverage();
    assert!(bounded.add(&mut placer, 512, 0.0, &outside));
    assert!(!bounded.add(&mut placer, 1, 0.0, &outside));
    let mut unknown = coverage();
    assert!(!unknown.add(&mut placer, 1, 0.0, &[]));
    assert!(!unknown.add(&mut placer, usize::MAX, 0.0, &outside));
    assert!(unknown.add(&mut placer, 1, 0.0, &painted([3e38, 32.0], 3e38, 0.0, 1.0)));
    assert!(Coverage::<8>::new(16_385, 1, size).is_none());
    assert!(Coverage::<8>::new(1, 1, [f32::INFINITY, 1.0]).is_none());
}

fn placed(fragment: &mut Machine<8>, placer: &mut Machine<8>, size: [usize; 2], points: [f32; 2], args: &[[f32; 4]], target: Target<'_>) {
    let batch = Placement { width: size[0], height: size[1], size: points, time: 0.0, arguments: args, count: 1 };
    batch.draw(fragment, placer, target, &mut |_, _, _| [0.0; 4]);
}

fn colored(layer: &PlacedLayer) -> std::collections::HashMap<usize, [f32; 4]> {
    let mut found = std::collections::HashMap::new();
    layer.for_each_pixel(|at, value| {
        if value.iter().any(|&v| v > 0.0) {
            found.insert(at, value);
        }
    });
    found
}

#[test]
fn a_layer_refuses_invalid_sizes_and_takes_the_exact_limit() {
    for invalid in [usize::MAX, 0, 16_385, i32::MAX as usize, isize::MAX as usize] {
        assert!(PlacedLayer::new(invalid, 1).is_none());
        assert!(PlacedLayer::new(1, invalid).is_none());
    }
    let edge = 16_384;
    let mut layer = PlacedLayer::new(edge, edge).unwrap();
    let (mut f, mut p) = sprite_pair("LOOM_INSTANCE(dot) { return half4(instance.args); }");
    let point = edge as f32 - 0.5;
    let args = painted([point, point], 1.0, 0.0, 1.0);
    placed(&mut f, &mut p, [edge, edge], [edge as f32; 2], &args[..3], Target::Layer(&mut layer));
    assert_eq!(colored(&layer), [(edge * edge - 1, [1.0, 0.0, 0.0, 1.0])].into());
}

#[test]
fn empty_and_clipped_sprites_leave_nothing_and_an_extreme_edge_stays_sparse() {
    let (width, height) = (16_383, 16_384);
    let points = [width as f32, height as f32];
    let mut layer = PlacedLayer::new(width, height).unwrap();
    let nothing = "LOOM_INSTANCE(dot) { return half4(-0.0, 0, -0.0, 0); }";
    let (mut zero, mut place) = sprite_pair(nothing);
    let (mut color, mut other) = sprite_pair("LOOM_INSTANCE(dot) { return half4(instance.args); }");
    let far = painted([-1e20, 1e20], 1.0, 0.0, 1.0);
    placed(&mut color, &mut other, [width, height], points, &far[..3], Target::Layer(&mut layer));
    let mut near = painted([100.0, 100.0], 4.0, 0.0, 1.0);
    near[1] = [0.0; 4];
    placed(&mut zero, &mut place, [width, height], points, &near[..3], Target::Layer(&mut layer));
    assert!(colored(&layer).is_empty());

    let mut dense = [[0.0_f32; 4]; 16];
    let (mut zero, mut place) = sprite_pair(nothing);
    let mut wide = painted([2.0, 2.0], 8.0, 0.0, 1.0);
    wide[1] = [0.0; 4];
    placed(&mut zero, &mut place, [4, 4], [4.0, 4.0], &wide[..3], Target::Dense(&mut dense));
    assert_eq!(dense.map(|pixel| pixel.map(f32::to_bits)), [[0; 4]; 16]);

    let corner = painted([points[0] - 0.5, points[1] - 0.5], 1.0, 0.0, 1.0);
    placed(&mut color, &mut other, [width, height], points, &corner[..3], Target::Layer(&mut layer));
    assert_eq!(colored(&layer), [(width * height - 1, [1.0, 0.0, 0.0, 1.0])].into());
}
