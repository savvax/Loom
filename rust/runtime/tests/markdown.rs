use loom_runtime::span_storage::{RichMarkdown, inline_style, rich_markdown as rich};
use loom_text_tools::{Markdown, parse};
use std::ops::Range;

fn basic_targets<'a>(parsed: &'a Markdown<'_>) -> Vec<&'a str> {
    parsed
        .links
        .iter()
        .map(|link| link.target.as_ref())
        .collect()
}

fn link_ranges(parsed: &Markdown<'_>) -> Vec<Range<usize>> {
    parsed.links.iter().map(|link| link.range.clone()).collect()
}

fn styled_ranges(parsed: &RichMarkdown, selected: impl Fn(u8) -> bool) -> Vec<Range<u32>> {
    parsed
        .runs()
        .filter_map(|(range, style, _)| selected(style).then_some(range))
        .collect()
}

fn linked_runs(parsed: &RichMarkdown) -> Vec<(Range<u32>, &str)> {
    parsed
        .runs()
        .filter_map(|(range, _, index)| Some((range, parsed.links[index? as usize].as_str())))
        .collect()
}

fn rich_targets(parsed: &RichMarkdown) -> Vec<&str> {
    linked_runs(parsed)
        .into_iter()
        .map(|(_, target)| target)
        .collect()
}

fn shown(source: &str) -> String {
    let parsed = rich(source).unwrap();
    let units: Vec<_> = parsed.text.encode_utf16().collect();
    let mut out = String::new();
    for (range, style, link) in parsed.runs() {
        let text = String::from_utf16_lossy(&units[range.start as usize..range.end as usize]);
        let (bold, italic, strike, spoiler, code) = inline_style(style);
        let styles: String = [
            (bold, 'b'),
            (italic, 'i'),
            (strike, 's'),
            (spoiler, 'h'),
            (code, 'c'),
        ]
        .into_iter()
        .filter_map(|(on, c)| on.then_some(c))
        .collect();
        let target = link
            .map(|i| format!("->{}", parsed.links[i as usize]))
            .unwrap_or_default();
        if styles.is_empty() && target.is_empty() {
            out.push_str(&text);
        } else {
            out.push_str(&format!("{{{styles}{target}|{text}}}"));
        }
    }
    out
}

#[test]
fn marks_with_nothing_inside_stay_visible() {
    for (source, expected) in [
        ("Card ****1234", "Card ****1234"),
        ("Card **** 1234", "Card **** 1234"),
        ("Rating: *****", "Rating: *****"),
        ("****", "****"),
        ("a ~~~~ b", "a ~~~~ b"),
        ("not ~~~struck~~~ out", "not ~~~struck~~~ out"),
        ("a |||| b", "a |||| b"),
        ("~~~~ then ~~old~~", "~~~~ then {s|old}"),
        ("|||| then ||secret||", "|||| then {h|secret}"),
    ] {
        assert_eq!(shown(source), expected, "{source}");
    }
}

#[test]
fn brackets_keep_python_arguments_apart() {
    for (source, expected) in [
        ("f(*args) and g(*rest)", "f(*args) and g(*rest)"),
        ("f(**kw) and g(**rest)", "f(**kw) and g(**rest)"),
        ("(*really*) and [**now**]", "({i|really}) and [{b|now}]"),
        ("**Sorry :(**", "{b|Sorry :(}"),
        ("**Sorry :(** *[* {*{*", "{b|Sorry :(} {i|[} {{i|{}"),
        ("**) or** *]*", "{b|) or} {i|]}"),
    ] {
        assert_eq!(shown(source), expected, "{source}");
    }
}

#[test]
fn bold_text_may_touch_letters_and_quotes() {
    for (source, expected) in [
        ("これは**「重要」**です", "これは{b|「重要」}です"),
        ("**Note:**text", "{b|Note:}text"),
        ("слово**«Важно»**слово", "слово{b|«Важно»}слово"),
    ] {
        assert_eq!(shown(source), expected, "{source}");
    }
}

#[test]
fn code_ends_at_as_many_backticks_as_it_starts_with() {
    for (source, expected) in [
        ("Use ``a`b`` here", "Use {c|a`b} here"),
        ("`` `x` ``", "{c|`x`}"),
        ("```\nlet a = 1\n```", "{c|let a = 1}"),
        ("` a `", "{c|a}"),
        ("`  `", "{c|  }"),
        ("`a``b` c", "{c|a``b} c"),
        ("``a` b", "``a` b"),
        (r#"\``a`"#, "`{c|a}"),
        ("``**a** [b](c)``", "{c|**a** [b](c)}"),
    ] {
        assert_eq!(shown(source), expected, "{source}");
    }
}

#[test]
fn code_in_several_backticks_hides_brackets_from_links() {
    for (source, expected) in [
        ("[``]`(`` x](u)", "{c->u|]`(}{->u| x}"),
        ("``[a](`b`)`` [c](d)", "{c|[a](`b`)} {->d|c}"),
    ] {
        assert_eq!(shown(source), expected, "{source}");
    }
}

#[test]
fn a_target_that_only_looks_like_a_title_is_kept() {
    for (source, expected) in [
        ("[a](two words)", "two words"),
        (r#"[a](say "one" two)"#, r#"say "one" two"#),
        (r#"[a](b"c")"#, r#"b"c""#),
        ("[a](<b)", "<b"),
    ] {
        let basic = parse(source, true);
        let parsed = rich(source).unwrap();
        assert_eq!(basic_targets(&basic), [expected], "{source}");
        assert_eq!(rich_targets(&parsed), [expected], "{source}");
    }
}

#[test]
fn long_texts_of_open_marks_are_read_to_the_end() {
    for unit in [
        "*a ", "**a ", "***a** ", "*(", "`", "` ``", "[a](b \"", "[a](b '", "[a]((", "[a](()",
        "[a](<b ",
    ] {
        let source = unit.repeat(20_000) + " **end**";
        let parsed = rich(&source).unwrap();
        assert!(parsed.text.ends_with("end"), "{unit}");
        assert!(inline_style(parsed.runs().last().unwrap().1).0, "{unit}");
    }
}

#[test]
fn escaped_stars_match_the_rich_parser() {
    let source = r"[\*\*kwargs](python)";
    let basic = parse(source, true);
    let parsed = rich(source).unwrap();
    assert_eq!(basic.text, "**kwargs");
    assert_eq!(basic.text, parsed.text);
    assert_eq!(
        link_ranges(&basic),
        linked_runs(&parsed)
            .into_iter()
            .map(|(r, _)| r.start as usize..r.end as usize)
            .collect::<Vec<_>>()
    );
    assert!(basic.bold.is_empty());
}

#[test]
fn an_escaped_backtick_does_not_hide_a_later_rich_link() {
    let later = rich(r"Close it with \` first, see [docs](https://example.com) or `help`").unwrap();
    assert_eq!(later.text, "Close it with ` first, see docs or help");
    assert_eq!(linked_runs(&later), [(27..31, "https://example.com")]);
    assert_eq!(
        styled_ranges(&later, |style| inline_style(style).4)
            .iter()
            .map(Range::len)
            .collect::<Vec<_>>(),
        [4]
    );
    let label = rich(r"[a \` b](u) `y`").unwrap();
    assert_eq!(label.text, "a ` b y");
    assert_eq!(linked_runs(&label), [(0..5, "u")]);
    let escaped = rich(r"\\`[a](u)` [b](v)").unwrap();
    assert_eq!(escaped.text, r"\[a](u) b");
    assert_eq!(rich_targets(&escaped), ["v"]);
}

#[test]
fn escaped_leading_bracket_does_not_start_link_or_swallow_later_links() {
    let plain = parse(r"\[foo](bar)", true);
    assert_eq!(plain.text, r"\[foo](bar)");
    assert!(plain.links.is_empty());
    let even = parse(r"\\[foo](bar)", true);
    assert_eq!(even.text, r"\\foo");
    assert_eq!(basic_targets(&even), ["bar"]);
    let parsed = rich(r"\[a](x [b](c))").unwrap();
    assert_eq!(parsed.text, "[a](x b)");
    assert_eq!(rich_targets(&parsed), ["c"]);
}

fn has_outer_style(style: u8) -> bool {
    let (bold, italic, strike, spoiler, _) = inline_style(style);
    bold || italic || strike || spoiler
}

#[test]
fn markers_inside_code_and_links_do_not_close_outer_formatting() {
    for marker in ["*", "**", "~~", "||"] {
        let width = marker.len() as u32;
        let code = rich(&format!("a {marker}b `{marker}` c")).unwrap();
        assert_eq!(code.text, format!("a {marker}b {marker} c"));
        let start = 4 + width;
        assert_eq!(
            styled_ranges(&code, |style| inline_style(style).4),
            [start..start + width]
        );
        assert!(
            code.runs().all(|(_, style, _)| !has_outer_style(style)),
            "{marker}"
        );
        let link = rich(&format!("a {marker}b [c](u/{marker}) d")).unwrap();
        assert_eq!(link.text, format!("a {marker}b c d"));
        assert_eq!(rich_targets(&link), [format!("u/{marker}")]);
        assert!(
            link.runs().all(|(_, style, _)| !has_outer_style(style)),
            "{marker}"
        );
        let closed = rich(&format!("{marker}b `{marker}` [c](u/{marker}) d{marker} e")).unwrap();
        assert_eq!(closed.text, format!("b {marker} c d e"));
        let ranges = styled_ranges(&closed, has_outer_style);
        assert_eq!(
            ranges.iter().map(|r| r.len()).sum::<usize>(),
            6 + marker.len()
        );
        assert_eq!(ranges.first().unwrap().start, 0);
    }
}

#[test]
fn keycap_asterisks_are_not_formatting_markers() {
    let keycap = "*\u{FE0F}\u{20E3}";
    for source in [
        format!("{keycap}100{keycap}"),
        format!("dial {keycap}{keycap}21#"),
        "*\u{20E3} or *\u{20E3}".into(),
        format!("*{keycap} x"),
    ] {
        let parsed = rich(&source).unwrap();
        assert!(
            parsed.text.encode_utf16().eq(source.encode_utf16()),
            "{source}"
        );
        assert!(
            parsed.runs().all(|(_, style, _)| {
                let (bold, italic, _, _, _) = inline_style(style);
                !bold && !italic
            }),
            "{source}"
        );
    }
    let italic = rich(&format!("*press {keycap} now* please")).unwrap();
    assert!(
        italic
            .text
            .encode_utf16()
            .eq(format!("press {keycap} now please").encode_utf16())
    );
    assert_eq!(
        styled_ranges(&italic, |style| inline_style(style).1),
        [0..13]
    );
    let bold = rich(&format!("**{keycap}** and *{keycap}*")).unwrap();
    assert!(
        bold.text
            .encode_utf16()
            .eq(format!("{keycap} and {keycap}").encode_utf16())
    );
    assert_eq!(styled_ranges(&bold, |style| inline_style(style).0), [0..3]);
    assert_eq!(styled_ranges(&bold, |style| inline_style(style).1), [8..11]);
}

#[test]
fn unmatched_brackets_keep_later_spoilers_hidden() {
    for marker in ["[", "[a](", "`", "]", ")"] {
        for count in [1, 9, 2_000] {
            let source = marker.repeat(count) + " nobody saw this ending coming at all: ||secret||";
            let parsed = rich(&source).unwrap();
            let units = parsed.text.encode_utf16().collect::<Vec<_>>();
            let hidden = parsed
                .runs()
                .filter(|r| inline_style(r.1).3)
                .map(|(r, _, _)| String::from_utf16_lossy(&units[r.start as usize..r.end as usize]))
                .collect::<Vec<_>>();
            assert_eq!(hidden, ["secret"], "{count} of {marker}");
        }
    }
}

#[test]
fn rich_markdown_keeps_every_script() {
    let parsed =
        rich("**Привет** 👍🏽 [今日 `é`](https://example.org/страница) e\u{301} *שלום*").unwrap();
    assert_eq!(
        parsed.text.as_bytes(),
        "Привет 👍🏽 今日 é e\u{301} שלום".as_bytes()
    );
    assert_eq!(parsed.links, ["https://example.org/страница"]);
}
