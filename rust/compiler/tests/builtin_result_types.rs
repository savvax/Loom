#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, compile, libraries::Libraries};

fn message(source: &str) -> Option<String> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).err().map(|error| error.message)
}

#[test]
fn every_builtin_function_tells_the_type_of_its_result() {
    let cases = [
        ("oklch([1, 0, 0])", "[double]?"),
        ("oklchToRGB([1, 0, 0])", "[double]?"),
        ("luma(\"#ffffff\")", "double?"),
        ("log(2)", "double?"),
        ("darker(\"red\")", "string?"),
        ("lighter(\"red\")", "string?"),
        ("mix(\"red\", \"blue\")", "string?"),
        ("mixColors(\"red\", \"blue\", 0.5)", "string?"),
        ("textRuns(\"a\", [], [])", "[record]?"),
        ("bitAnd(1, 2)", "int?"),
        ("bitOr(1, 2)", "int?"),
        ("bitXor(1, 2)", "int?"),
        ("shiftLeft(1, 2)", "int?"),
        ("shiftRight(1, 2)", "int?"),
        ("wrapMul(1, 2)", "int?"),
        ("hash32(1, 2)", "int?"),
        ("percentEncode(\"a b\")", "string?"),
        ("placeDisc([\"size\": [1, 1]])", "[double]?"),
        ("capitalize(\"a\")", "string"),
        ("symbolAvailable(\"star\")", "bool"),
        ("imageSize(\"star\")", "[double]?"),
        ("splitWhitespace(\"a b\")", "[string]"),
        ("codepoints(\"a\")", "[int]"),
        ("fromCodepoints([97])", "string?"),
        ("emojiStripSkinTone(\"a\")", "string"),
        ("emojiWithSkinTone(\"a\", \"b\")", "string"),
        ("emojiNormalize(\"a\")", "string"),
        ("keyLabel(\"a\")", "string"),
        ("dateParts(0)", "record?"),
        ("uses12HourClock()", "bool?"),
        ("shortTime(1, 2)", "string?"),
        ("datePattern(\"jm\")", "string?"),
        ("formatPercent(0.5)", "string?"),
        ("currencyName(\"USD\")", "string?"),
        ("formatUnits(1, 2)", "string?"),
        ("formatCompactNumber(1)", "string?"),
        ("formatDatePattern(0, \"y\")", "string?"),
    ];
    for (call, result) in cases {
        let page = format!("type Never {{ a: int }}\nfunc f(x) -> Never = {call}\nText(\"x\")");
        assert_eq!(message(&page), Some(format!("expected Never, got {result}")), "{call}");
    }
}

#[test]
fn a_result_that_may_be_missing_needs_a_fallback() {
    let page = |body: &str| format!("func f(x) -> string = {body}\nText(\"x\")");
    assert_eq!(message(&page("formatPercent(x)")).as_deref(), Some("expected string, got string?"));
    assert_eq!(message(&page("formatPercent(x) ?? \"\"")), None);
}

#[test]
fn a_function_of_the_page_keeps_its_own_type_under_a_builtin_name() {
    let page = "func capitalize(x) = 1\nfunc f(x) -> string = capitalize(\"a\")\nText(\"x\")";
    assert_eq!(message(page), None);
}
