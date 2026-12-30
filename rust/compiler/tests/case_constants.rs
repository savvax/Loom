#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, Value, compile, libraries::Libraries};

fn compiled_case(function: &str, input: &str) -> Value {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let source = format!("state n = {function}(\"{input}\")\nText(n)\n");
    compile(&source, &options).unwrap().document.state[0].initial.clone()
}

#[test]
fn platform_invariant_case_constants_follow_the_runtime() {
    for (function, input, expected) in [
        ("upper", "ɷ ꭋ 𝽁", "ɷ ꭋ 𝽁"),
        ("lower", "꟝ ꭬ 𝽀", "꟝ ꭬ 𝽀"),
        ("upper", "abc Straße привет", "ABC STRASSE ПРИВЕТ"),
        ("lower", "ABC İ ПРИВЕТ", "abc i\u{307} привет"),
    ] {
        assert_eq!(compiled_case(function, input), Value::string(expected), "{function}({input})");
    }
}

#[test]
fn platform_sensitive_case_constants_keep_the_existing_result_on_every_host() {
    for (function, input, expected) in [("upper", "꟏", "꟎"), ("lower", "꟎", "꟏")] {
        assert_eq!(compiled_case(function, input), Value::string(expected), "{function}({input})");
    }
}

#[test]
fn mixed_case_constants_correct_invariant_scalars_independently() {
    assert_eq!(compiled_case("upper", "꟏ ɷ"), Value::string("꟎ ɷ"));
    assert_eq!(compiled_case("lower", "꟎ ꟝"), Value::string("꟏ ꟝"));
}

#[test]
fn case_conversion_remains_available_to_compile_time_lets_and_inline_lists() {
    use loom_compiler::{PropKey, PropValue};
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let source = r#"let title = upper("ɷ")
Text(title)
inline for label in [lower("꟝"), upper("꟏ ɷ")] { Text(label) }"#;
    let result = compile(source, &options).unwrap();
    assert_eq!(result.document.state[0].initial, Value::string("ɷ"));
    let texts = result
        .document
        .nodes
        .iter()
        .filter_map(|node| match node.prop(PropKey::Text) {
            Some(PropValue::Constant(Value::String(text))) => Some(text.as_ref()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(texts, ["꟝", "꟎ ɷ"]);
}

#[test]
fn all_41_platform_invariant_corrections_compile_to_runtime_values() {
    for (function, input, expected) in [
        ("upper", "\u{277}", "\u{277}"),
        ("upper", "\u{27c}", "\u{27c}"),
        ("lower", "\u{a7dd}", "\u{a7dd}"),
        ("lower", "\u{a7e2}", "\u{a7e2}"),
        ("upper", "\u{ab4b}", "\u{ab4b}"),
        ("upper", "\u{ab4c}", "\u{ab4c}"),
        ("lower", "\u{ab6c}", "\u{ab6c}"),
        ("lower", "\u{ab6d}", "\u{ab6d}"),
        ("lower", "\u{1df40}", "\u{1df40}"),
        ("upper", "\u{1df41}", "\u{1df41}"),
        ("lower", "\u{1df48}", "\u{1df48}"),
        ("upper", "\u{1df49}", "\u{1df49}"),
        ("lower", "\u{1df4a}", "\u{1df4a}"),
        ("upper", "\u{1df4b}", "\u{1df4b}"),
        ("lower", "\u{1df4d}", "\u{1df4d}"),
        ("upper", "\u{1df4e}", "\u{1df4e}"),
        ("lower", "\u{1df51}", "\u{1df51}"),
        ("upper", "\u{1df52}", "\u{1df52}"),
        ("lower", "\u{1df68}", "\u{1df68}"),
        ("upper", "\u{1df69}", "\u{1df69}"),
        ("lower", "\u{1df6a}", "\u{1df6a}"),
        ("upper", "\u{1df6b}", "\u{1df6b}"),
        ("lower", "\u{1df6c}", "\u{1df6c}"),
        ("upper", "\u{1df6d}", "\u{1df6d}"),
        ("lower", "\u{1df6e}", "\u{1df6e}"),
        ("upper", "\u{1df6f}", "\u{1df6f}"),
        ("lower", "\u{1df72}", "\u{1df72}"),
        ("upper", "\u{1df73}", "\u{1df73}"),
        ("lower", "\u{1df74}", "\u{1df74}"),
        ("upper", "\u{1df75}", "\u{1df75}"),
        ("lower", "\u{1df76}", "\u{1df76}"),
        ("upper", "\u{1df77}", "\u{1df77}"),
        ("lower", "\u{1df78}", "\u{1df78}"),
        ("upper", "\u{1df79}", "\u{1df79}"),
        ("lower", "\u{1df7a}", "\u{1df7a}"),
        ("upper", "\u{1df7b}", "\u{1df7b}"),
        ("lower", "\u{1df7c}", "\u{1df7c}"),
        ("upper", "\u{1df7d}", "\u{1df7d}"),
        ("lower", "\u{1df7e}", "\u{1df7e}"),
        ("upper", "\u{1df7f}", "\u{1df7f}"),
        ("upper", "\u{1df95}", "\u{1df95}"),
    ] {
        assert_eq!(
            compiled_case(function, input),
            Value::string(expected),
            "Both runtime platforms agree: {function}({input})"
        );
    }
}

#[test]
fn all_56_darwin_only_mappings_preserve_the_old_host_independent_constant() {
    for (function, input, expected) in [
        ("lower", "\u{a7ce}", "\u{a7cf}"),
        ("upper", "\u{a7cf}", "\u{a7ce}"),
        ("lower", "\u{a7d2}", "\u{a7d3}"),
        ("upper", "\u{a7d3}", "\u{a7d2}"),
        ("lower", "\u{a7d4}", "\u{a7d5}"),
        ("upper", "\u{a7d5}", "\u{a7d4}"),
        ("lower", "\u{16ea0}", "\u{16ebb}"),
        ("lower", "\u{16ea1}", "\u{16ebc}"),
        ("lower", "\u{16ea2}", "\u{16ebd}"),
        ("lower", "\u{16ea3}", "\u{16ebe}"),
        ("lower", "\u{16ea4}", "\u{16ebf}"),
        ("lower", "\u{16ea5}", "\u{16ec0}"),
        ("lower", "\u{16ea6}", "\u{16ec1}"),
        ("lower", "\u{16ea7}", "\u{16ec2}"),
        ("lower", "\u{16ea8}", "\u{16ec3}"),
        ("lower", "\u{16ea9}", "\u{16ec4}"),
        ("lower", "\u{16eaa}", "\u{16ec5}"),
        ("lower", "\u{16eab}", "\u{16ec6}"),
        ("lower", "\u{16eac}", "\u{16ec7}"),
        ("lower", "\u{16ead}", "\u{16ec8}"),
        ("lower", "\u{16eae}", "\u{16ec9}"),
        ("lower", "\u{16eaf}", "\u{16eca}"),
        ("lower", "\u{16eb0}", "\u{16ecb}"),
        ("lower", "\u{16eb1}", "\u{16ecc}"),
        ("lower", "\u{16eb2}", "\u{16ecd}"),
        ("lower", "\u{16eb3}", "\u{16ece}"),
        ("lower", "\u{16eb4}", "\u{16ecf}"),
        ("lower", "\u{16eb5}", "\u{16ed0}"),
        ("lower", "\u{16eb6}", "\u{16ed1}"),
        ("lower", "\u{16eb7}", "\u{16ed2}"),
        ("lower", "\u{16eb8}", "\u{16ed3}"),
        ("upper", "\u{16ebb}", "\u{16ea0}"),
        ("upper", "\u{16ebc}", "\u{16ea1}"),
        ("upper", "\u{16ebd}", "\u{16ea2}"),
        ("upper", "\u{16ebe}", "\u{16ea3}"),
        ("upper", "\u{16ebf}", "\u{16ea4}"),
        ("upper", "\u{16ec0}", "\u{16ea5}"),
        ("upper", "\u{16ec1}", "\u{16ea6}"),
        ("upper", "\u{16ec2}", "\u{16ea7}"),
        ("upper", "\u{16ec3}", "\u{16ea8}"),
        ("upper", "\u{16ec4}", "\u{16ea9}"),
        ("upper", "\u{16ec5}", "\u{16eaa}"),
        ("upper", "\u{16ec6}", "\u{16eab}"),
        ("upper", "\u{16ec7}", "\u{16eac}"),
        ("upper", "\u{16ec8}", "\u{16ead}"),
        ("upper", "\u{16ec9}", "\u{16eae}"),
        ("upper", "\u{16eca}", "\u{16eaf}"),
        ("upper", "\u{16ecb}", "\u{16eb0}"),
        ("upper", "\u{16ecc}", "\u{16eb1}"),
        ("upper", "\u{16ecd}", "\u{16eb2}"),
        ("upper", "\u{16ece}", "\u{16eb3}"),
        ("upper", "\u{16ecf}", "\u{16eb4}"),
        ("upper", "\u{16ed0}", "\u{16eb5}"),
        ("upper", "\u{16ed1}", "\u{16eb6}"),
        ("upper", "\u{16ed2}", "\u{16eb7}"),
        ("upper", "\u{16ed3}", "\u{16eb8}"),
    ] {
        assert_eq!(
            compiled_case(function, input),
            Value::string(expected),
            "Runtime casing tables differ between Darwin and portable; compiled bytes must remain host-independent: {function}({input})"
        );
    }
}
