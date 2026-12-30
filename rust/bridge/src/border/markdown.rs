use super::*;

type Range = [usize; 2];
type Link = (Range, String);

#[derive(Clone, Debug, PartialEq)]
struct Run {
    range: Range,
    style: u8,
    link: Option<String>,
}

const BOLD: u8 = 1;
const ITALIC: u8 = 2;
const STRIKE: u8 = 4;
const CODE: u8 = 16;

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn byte(&mut self) -> u8 {
        let (first, rest) = self.0.split_first().unwrap();
        self.0 = rest;
        *first
    }

    fn number(&mut self) -> usize {
        let (head, rest) = self.0.split_at(4);
        self.0 = rest;
        u32::from_le_bytes(head.try_into().unwrap()) as usize
    }

    fn range(&mut self) -> Range {
        [self.number(), self.number()]
    }

    fn text(&mut self) -> String {
        let count = self.number();
        let (head, rest) = self.0.split_at(count);
        self.0 = rest;
        String::from_utf8(head.to_vec()).unwrap()
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

fn slice(text: &str, range: Range) -> String {
    let all: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&all[range[0]..range[0] + range[1]]).unwrap()
}

fn plain_with(text: &str, bold: bool, search: u64) -> (String, Vec<Range>, Vec<Link>) {
    let mut output = vec![0; 12 + text.len() * 3];
    let state = loom_markdown_parse(
        search | u64::from(bold),
        text.as_ptr(),
        text.len(),
        output.as_mut_ptr(),
        output.len(),
    );
    assert_eq!(state, DONE);
    let mut reader = Reader(&output);
    let string = reader.text();
    let bold = (0..reader.number()).map(|_| reader.range()).collect();
    let links = (0..reader.number())
        .map(|_| (reader.range(), reader.text()))
        .collect();
    (string, bold, links)
}

fn plain_marked(text: &str, bold: bool) -> (String, Vec<Range>, Vec<Link>) {
    let found = plain_with(text, bold, 0);
    assert_eq!(plain_with(text, bold, 2), found);
    assert_eq!(plain_with(text, bold, 4), found);
    found
}

fn plain(text: &str) -> (String, Vec<Range>, Vec<Link>) {
    plain_marked(text, true)
}

fn link_runs(text: &str, keep: bool) -> Vec<(String, Option<String>)> {
    let mut output = vec![0; 6 + text.len() * 3];
    let state = loom_markdown_runs(
        u64::from(keep),
        text.as_ptr(),
        text.len(),
        output.as_mut_ptr(),
        output.len(),
    );
    assert_eq!(state, DONE);
    let mut reader = Reader(&output);
    let mut runs = Vec::new();
    loop {
        let kind = reader.byte();
        if kind == 0 {
            return runs;
        }
        let piece = reader.text();
        runs.push((piece, (kind == 2).then(|| reader.text())));
    }
}

fn rich(text: &str) -> (String, Vec<Run>) {
    let answer = loom_markdown_rich(0, text.as_ptr(), text.len());
    assert_eq!(answer.state, DONE);
    let mut bytes = vec![0; answer.length];
    assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
    assert!(loom_bridge_free(answer.id));
    let mut reader = Reader(&bytes);
    let string = reader.text();
    let targets: Vec<String> = (0..reader.number()).map(|_| reader.text()).collect();
    let runs = (0..reader.number())
        .map(|_| {
            let range = reader.range();
            let style = reader.byte();
            let link = reader.number();
            Run {
                range,
                style,
                link: link.checked_sub(1).map(|index| targets[index].clone()),
            }
        })
        .collect();
    assert!(reader.0.is_empty());
    (string, runs)
}

fn links(string: &str, runs: &[Run]) -> Vec<Link> {
    let limit = units(string) as isize;
    let mut links: Vec<Link> = Vec::new();
    for run in runs {
        let Some(target) = &run.link else {
            continue;
        };
        let end = links
            .last()
            .map_or(-1, |last| (last.0[0] + last.0[1]) as isize);
        let action = loom_span_region(run.range[0] as isize, run.range[1] as isize, end, limit);
        match links.last_mut() {
            _ if action == 0 => {}
            Some(last) if action == 2 && last.1 == *target => last.0[1] += run.range[1],
            _ => links.push((run.range, target.clone())),
        }
    }
    links
}

fn targets(links: &[Link]) -> Vec<&str> {
    links.iter().map(|link| link.1.as_str()).collect()
}

fn ranges(links: &[Link]) -> Vec<Range> {
    links.iter().map(|link| link.0).collect()
}

fn styled(runs: &[Run], style: u8) -> Option<Range> {
    runs.iter()
        .find(|run| run.style & style != 0)
        .map(|run| run.range)
}

#[test]
fn link_run_boundaries_with_escapes_and_unmatched_brackets() {
    let input = "📚[broken] [e\u{301}\\]🐾](m\\)p)\r\n[](empty)[\u{301}]()[";
    let labels = ["e\u{301}]🐾", "\r\n", "", "\u{301}"];
    for keep in [true, false] {
        let found = link_runs(input, keep);
        let mut expected = if keep {
            vec!["📚[broken] "]
        } else {
            vec!["📚", "broken] "]
        };
        expected.extend(labels);
        if keep {
            expected.push("[");
        }
        let runs: Vec<&[u8]> = found.iter().map(|run| run.0.as_bytes()).collect();
        let wanted: Vec<&[u8]> = expected.iter().map(|text| text.as_bytes()).collect();
        assert_eq!(runs, wanted);
        let targets: Vec<Option<&str>> = found.iter().map(|run| run.1.as_deref()).collect();
        let wanted = if keep {
            vec![None, Some("m)p"), None, Some("empty"), Some(""), None]
        } else {
            vec![None, None, Some("m)p"), None, Some("empty"), Some("")]
        };
        assert_eq!(targets, wanted);
    }
}

#[test]
fn link_runs_keep_scalar_boundaries_and_literal_text() {
    let prefix = "旅📚\r\n".repeat(128);
    let mut found = link_runs(&prefix, true);
    let input = format!("{prefix}[\u{301}x\\\\\\]y](地\\\\\\)図)");
    found.extend(link_runs(&input, true));
    let labels: Vec<&str> = found.iter().map(|run| run.0.as_str()).collect();
    assert_eq!(labels, [prefix.as_str(), prefix.as_str(), "\u{301}x\\]y"]);
    let targets: Vec<Option<&str>> = found.iter().map(|run| run.1.as_deref()).collect();
    assert_eq!(targets, [None, None, Some("地\\)図")]);
}

#[test]
fn no_link_separator_preserves_the_requested_bracket_policy() {
    let input = "旅[unfinished] 🥾[";
    for keep in [true, false] {
        let found = link_runs(input, keep);
        assert!(found.iter().all(|run| run.1.is_none()));
        let runs: Vec<&str> = found.iter().map(|run| run.0.as_str()).collect();
        let wanted = if keep {
            vec![input]
        } else {
            vec!["旅", "unfinished] 🥾"]
        };
        assert_eq!(runs, wanted);
        assert!(link_runs("", keep).is_empty());
    }
}

#[test]
fn repeated_unmatched_link_starts_still_find_the_last_label() {
    let prefix = "[x]".repeat(10_000);
    let (string, _, links) = plain(&format!("{prefix}[🎨](paint)"));
    assert_eq!(string, format!("{prefix}🎨"));
    assert_eq!(targets(&links), ["paint"]);
    assert_eq!(ranges(&links), [[units(&prefix), 2]]);
}

#[test]
fn link_targets_keep_balanced_parentheses() {
    let wiki = "https://en.wikipedia.org/wiki/Swift_(programming_language)";
    let first = format!("[a]({wiki}) b");
    let cases = [
        (first.as_str(), "a b", wiki),
        ("[a](x((y)z)) b", "a b", "x((y)z)"),
        ("[a](x(y) b", "a b", "x(y"),
        ("[a](x( y) :)", "a :)", "x( y"),
    ];
    for (source, string, target) in cases {
        let (text, _, found) = plain(source);
        assert_eq!(text, string);
        assert_eq!(targets(&found), [target]);
        let (text, runs) = rich(source);
        assert_eq!(text, string);
        assert_eq!(targets(&links(&text, &runs)), [target]);
    }
}

#[test]
fn unterminated_link_runs_remain_literal() {
    let text = "[".repeat(50_000);
    let (string, runs) = rich(&text);
    assert_eq!(string, text);
    assert!(links(&string, &runs).is_empty());
}

#[test]
fn plain_rich_markdown_preserves_utf16_ranges_and_text() {
    assert_eq!(rich(""), (String::new(), Vec::new()));
    assert_eq!(plain(""), (String::new(), Vec::new(), Vec::new()));
    assert!(!loom_markdown_needs("".as_ptr(), 0, true));
    for (text, count) in [
        ("Plain label", 11),
        ("Cafe\u{301} 👩🏽‍💻", 13),
        ("line one\n行二", 11),
        ("left\u{0}right", 10),
    ] {
        assert!(!text.bytes().any(|byte| loom_markdown_marker(byte)));
        assert!(!loom_markdown_needs(text.as_ptr(), text.len(), true));
        let (string, runs) = rich(text);
        assert_eq!(string.as_bytes(), text.as_bytes());
        let whole = Run {
            range: [0, count],
            style: 0,
            link: None,
        };
        assert_eq!(runs, [whole]);
        assert_eq!(plain(text), (text.to_string(), Vec::new(), Vec::new()));
        for keep in [true, false] {
            assert_eq!(link_runs(text, keep), [(text.to_string(), None)]);
        }
    }
}

#[test]
fn rich_markdown_parses_link_labels() {
    let cases = [
        ("[**bold**](u)", "bold"),
        ("[Read [part 2]](u)", "Read [part 2]"),
        ("[a\\_b](u)", "a_b"),
        ("[x\\]y](u)", "x]y"),
    ];
    for (source, label) in cases {
        let (string, runs) = rich(source);
        assert_eq!(string, label);
        let found = links(&string, &runs);
        assert_eq!(targets(&found), ["u"]);
        assert_eq!(ranges(&found).first(), Some(&[0, units(label)]));
    }
    let (string, runs) = rich("[x](a\\)b)");
    assert_eq!(targets(&links(&string, &runs)), ["a)b"]);
    let (string, runs) = rich("~~old [**new** `c`](u)~~");
    assert_eq!(string, "old new c");
    assert!(runs.iter().all(|run| run.style & STRIKE != 0));
    assert_eq!(styled(&runs, BOLD), Some([4, 3]));
    assert_eq!(styled(&runs, CODE), Some([8, 1]));
}

#[test]
fn rich_markdown_keeps_asterisks_next_to_spaces() {
    for text in [
        "* one\n* two",
        "Delete *.swift and *.loom files",
        "5 * 3 * 2",
        "2 ** 3 ** 4",
    ] {
        let (string, runs) = rich(text);
        assert_eq!(string, text);
        let whole = Run {
            range: [0, units(text)],
            style: 0,
            link: None,
        };
        assert_eq!(runs, [whole]);
    }
    assert_eq!(rich("*.swift in **src**").0, "*.swift in src");
    let globs = "*.o ".repeat(40);
    assert_eq!(rich(&format!("{globs}`a`")).0, format!("{globs}a"));
    let (string, runs) = rich("*a * b* **c ** d**");
    assert_eq!(string, "a * b c ** d");
    assert_eq!(styled(&runs, ITALIC), Some([0, 5]));
    assert_eq!(styled(&runs, BOLD), Some([6, 6]));
}

#[test]
fn rich_markdown_code_span_closes_after_a_trailing_backslash() {
    let cases = [
        ("`C:\\`", "C:\\", vec!["C:\\"]),
        ("`C:\\` and `D:\\`", "C:\\ and D:\\", vec!["C:\\", "D:\\"]),
    ];
    for (text, wanted, code) in cases {
        let (string, runs) = rich(text);
        assert_eq!(string, wanted);
        let found: Vec<String> = runs
            .iter()
            .filter(|run| run.style & CODE != 0)
            .map(|run| slice(&string, run.range))
            .collect();
        assert_eq!(found, code);
    }
}

#[test]
fn bold_ranges_count_utf16_and_merge_adjacent_runs() {
    let (string, bold, links) = plain("📌 **Cafe\u{301}****🇫🇷** then **完了**.");
    assert_eq!(string.as_bytes(), "📌 Cafe\u{301}🇫🇷 then 完了.".as_bytes());
    assert_eq!(bold, [[3, 9], [18, 2]]);
    assert!(links.is_empty());
}

#[test]
fn bold_markers_keep_unpaired_text_and_skip_empty_runs() {
    let (string, bold, _) = plain("****one **two** and **three");
    assert_eq!(string, "one two and three");
    assert_eq!(bold, [[4, 3]]);
    assert_eq!(plain("******").0, "");
    assert!(!loom_markdown_needs("**x**".as_ptr(), 5, false));
    assert_eq!(
        plain_marked("**x**", false),
        ("**x**".to_string(), Vec::new(), Vec::new())
    );
}

#[test]
fn links_use_rendered_utf16_offsets() {
    let (string, bold, links) = plain("**[😀](go)**[x](go) [change]() [unfinished]");
    assert_eq!(string, "😀x change [unfinished]");
    assert_eq!(bold, [[0, 2]]);
    assert_eq!(ranges(&links), [[0, 3], [4, 6]]);
    assert_eq!(targets(&links), ["go", ""]);
}

#[test]
fn bold_and_link_starting_with_a_combining_mark() {
    let (string, bold, links) = plain("[\u{301}](guide) **go**");
    assert_eq!(string.as_bytes(), "\u{301} go".as_bytes());
    assert_eq!(bold, [[2, 2]]);
    assert_eq!(ranges(&links), [[0, 1]]);
    assert_eq!(targets(&links), ["guide"]);
}

#[test]
fn bold_across_link_labels_keeps_the_link_range() {
    let (string, bold, links) = plain("**See [this](guide)** now");
    assert_eq!(string, "See this now");
    assert_eq!(bold, [[0, 8]]);
    assert_eq!(ranges(&links), [[4, 4]]);
    assert_eq!(targets(&links), ["guide"]);
}
