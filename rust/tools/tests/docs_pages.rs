#![forbid(unsafe_code)]

use loom_compiler::{
    Builtin, Options, PropKey, Trust, documentation, fixture, libraries::Libraries,
};
use loom_tools::{
    Value,
    check::Environment,
    docs::{
        bounded, catalog, index_sources, lookup, page, pages,
        reference::VIEWS,
        search::{self, Index, Section},
        topics,
    },
    protocol::Fields,
    runner,
};
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
};

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Sources/LoomCompiler/Docs")
}

fn files() -> Vec<(String, String)> {
    let mut found: Vec<_> = fs::read_dir(folder())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "md"))
        .map(|path| {
            let id = path.file_stem().unwrap().to_str().unwrap().to_owned();
            (id, fs::read_to_string(path).unwrap())
        })
        .collect();
    found.sort();
    found
}

fn found(query: &str) -> String {
    lookup(query, false)
        .unwrap_or_else(|| panic!("nothing named {query}"))
        .into_owned()
}

fn compiled(source: &str, trust: Trust) -> Result<Vec<String>, String> {
    let options = Options {
        trust,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
        .map(|made| {
            made.warnings
                .into_iter()
                .map(|warning| warning.message)
                .collect()
        })
        .map_err(|error| error.message)
}

#[test]
fn every_page_topic_prints_text() {
    let topics = topics();
    assert_eq!(
        topics[..5],
        ["start", "state", "language", "layout", "lists"]
    );
    let (written, generated) = topics.split_at(topics.len() - 3);
    assert_eq!(generated, ["prelude", "reference", "libraries"]);
    assert!(written.iter().all(|topic| !page(topic).unwrap().is_empty()));
    assert!(
        ["reference", "libraries"]
            .iter()
            .all(|topic| lookup(topic, false).is_some())
    );
    assert!(lookup("../Package", false).is_none());
    let names: BTreeSet<_> = files().into_iter().map(|(id, _)| id).collect();
    assert_eq!(
        written
            .iter()
            .map(|topic| topic.to_string())
            .collect::<BTreeSet<_>>(),
        names
    );
}

#[test]
fn every_view_has_exactly_one_entry() {
    let entries: Vec<_> = catalog::SYMBOL_PAGES
        .iter()
        .flat_map(|topic| documentation::sections(page(topic).unwrap()))
        .filter(|section| section.level == 3)
        .collect();
    for &view in VIEWS {
        let named = entries
            .iter()
            .filter(|entry| documentation::names(entry.heading).any(|name| name == view));
        assert_eq!(named.count(), 1, "{view}");
    }
}

#[test]
fn every_property_and_function_is_documented() {
    let doc = files()
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\n");
    let undocumented: Vec<_> = PropKey::ALL
        .iter()
        .filter(|&&key| !key.is_internal() && (key as u16) < 1024)
        .map(|key| key.name())
        .filter(|name| {
            let forms = [
                format!("`{name}`"),
                format!("`{name}("),
                format!("`{name} {{"),
                format!(".{name}("),
                format!("{name}:"),
            ];
            !forms.iter().any(|form| doc.contains(form))
        })
        .collect();
    assert_eq!(undocumented, [""; 0]);
    let functions = Builtin::ALL
        .iter()
        .map(|function| function.name())
        .filter(|name| *name != "entries" && !name.starts_with('#'));
    assert_eq!(
        functions
            .filter(|name| !doc.contains(&format!("`{name}")))
            .collect::<Vec<_>>(),
        [""; 0]
    );
}

#[test]
fn whole_examples_compile_without_warnings() {
    let mut count = 0;
    for (id, text) in files() {
        let lines: Vec<_> = text.split('\n').collect();
        let mut at = 0;
        while at < lines.len() {
            if !lines[at].starts_with("```loom") {
                at += 1;
                continue;
            }
            let above = lines[..at].iter().rfind(|line| !line.trim().is_empty());
            let end = (at + 1..lines.len())
                .find(|&end| lines[end].starts_with("```"))
                .unwrap_or(lines.len());
            if above != Some(&"<!-- fragment -->") {
                let source = lines[at + 1..end].join("\n");
                assert_eq!(
                    compiled(&source, Trust::App),
                    Ok(Vec::new()),
                    "{id}:{}",
                    at + 1
                );
                count += 1;
            }
            at = end + 1;
        }
    }
    assert!(count > 20, "{count}");
}

fn anchor(heading: &str) -> String {
    let lower = heading.trim().to_lowercase();
    let kept = lower
        .chars()
        .filter(|&c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '));
    kept.map(|c| if c == ' ' { '-' } else { c }).collect()
}

fn without_code(text: &str) -> String {
    let mut out = String::new();
    for line in text.split('\n') {
        let mut rest = line;
        while let Some((before, after)) = rest.split_once('`') {
            out.push_str(before);
            match after.split_once('`') {
                Some((_, after)) => rest = after,
                None => {
                    out.push('`');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out.push('\n');
    }
    out
}

#[test]
fn relative_links_and_anchors_resolve() {
    let files = files();
    let names: HashSet<_> = files.iter().map(|(id, _)| format!("{id}.md")).collect();
    let mut count = 0;
    for (id, raw) in &files {
        let anchors: HashSet<_> = raw
            .split('\n')
            .filter_map(|line| documentation::heading(line))
            .map(|(_, heading)| anchor(heading))
            .collect();
        for link in without_code(raw).split("](").skip(1) {
            let Some(target) = link.split_once(')').map(|(target, _)| target) else {
                continue;
            };
            if target.is_empty() || target.contains(char::is_whitespace) {
                continue;
            }
            count += 1;
            if target.starts_with("../../../docs/") || target.starts_with("http") {
                continue;
            }
            if let Some(name) = target.strip_prefix('#') {
                assert!(anchors.contains(name), "{id}: {target}");
            } else {
                assert!(
                    names.contains(target.split('#').next().unwrap()),
                    "{id}: {target}"
                );
            }
        }
    }
    assert!(count > 0);
}

const RECIPES: [&str; 3] = ["chat", "media", "profile"];

#[test]
fn recipes_compile_at_every_trust_and_pass_their_tests() {
    let recipes = folder().join("recipes");
    let screens = fs::read_dir(&recipes)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let screens: BTreeSet<_> = screens
        .filter(|name| name.ends_with(".recipe.loom"))
        .collect();
    assert_eq!(
        screens,
        RECIPES.map(|name| format!("{name}.recipe.loom")).into()
    );
    for trust in [Trust::App, Trust::User, Trust::Untrusted] {
        let environment = Environment {
            trust,
            ..Environment::default()
        };
        for name in &screens {
            let source = fs::read_to_string(recipes.join(name)).unwrap();
            assert_eq!(
                compiled(&source, trust),
                Ok(Vec::new()),
                "{name} at {trust:?}"
            );
        }
        let summary = runner::run(&recipes, &environment, None, None)
            .unwrap()
            .summary();
        assert!(
            summary.starts_with("20 passed, 0 failed"),
            "{trust:?}: {summary}"
        );
    }
}

#[test]
fn the_page_of_recipes_shows_their_files_verbatim() {
    let shown = page("recipes").unwrap();
    for name in RECIPES {
        let read = |end: &str| {
            fs::read_to_string(folder().join(format!("recipes/{name}.recipe{end}"))).unwrap()
        };
        let source = read(".loom");
        assert!(
            shown.contains(&format!(
                "```loom\n{}\n```",
                source.trim_matches(['\n', '\r'])
            )),
            "{name}"
        );
        let blocks = fixture::parse(&read(".test.loom"), "test").unwrap();
        let named = blocks
            .iter()
            .filter(|block| shown.contains(&format!("test \"{}\" {{", block.name)));
        assert!(named.count() >= 2, "{name}");
    }
}

#[test]
fn new_topics_answer_the_questions_they_own() {
    for (query, expected) in [
        ("search Toggle(value:", "Toggle(value:"),
        ("search assignment targets", "state ›"),
        ("overlays Drop-down", "zIndex(1)"),
        ("search lazy viewports", "4 viewports"),
        ("on key", "on key(name, modifiers)"),
        ("keyframes", "### keyframes"),
        ("motion.reduced", "### motion.reduced"),
    ] {
        let text = found(query);
        assert!(text.contains(expected), "{query}: {text}");
    }
}

#[test]
fn a_lookup_finds_entries_sections_and_search_results() {
    let [toggle, reveal, sticky, morph] =
        ["Toggle", ".reveal", "lists sticky", "search morph"].map(found);
    assert!(toggle.contains("### Toggle"));
    assert!(reveal.starts_with("lists topic"));
    assert!(sticky.contains("### sticky"));
    assert!(morph.contains("animation ›"));
    assert!(found("formatCurrency").contains("formatCurrency("));
    assert!(
        [toggle, reveal, sticky]
            .iter()
            .all(|text| text.len() < 4_100)
    );
    assert!(morph.len() < 6_200);
    assert!(lookup("NoSuchSymbol", false).is_none());
    assert_eq!(found("start"), bounded("start", page("start").unwrap(), 1));
}

#[test]
fn definitions_keep_inflections_and_the_heads_of_tables() {
    let definitions = |term: &str, limit| {
        let pages = topics()
            .into_iter()
            .filter_map(|id| page(id).map(|text| (id, text)));
        documentation::lookup::definitions(term, pages, limit)
    };
    for (term, limit, expected) in [
        ("CLIPPINGS", 4, "- **Clipping.**"),
        (
            "POINTERS",
            20,
            "| Not observable | Test this instead |\n|---|---|\n| Pointer drags",
        ),
        ("BUTTON", 20, "| Buttons, switches, sliders"),
    ] {
        let hits = definitions(term, limit);
        assert!(
            hits.iter().any(|hit| hit.contains(expected)),
            "{term}: {hits:?}"
        );
    }
}

#[test]
fn a_grep_matches_every_word_in_any_order_and_says_when_nothing_matches() {
    let both = found("grep bottom anchor");
    assert!(both.contains("anchor: .bottom"), "{both}");
    for line in both.split('\n').filter(|line| !line.starts_with('…')) {
        let line = line.to_lowercase();
        assert!(line.contains("bottom") && line.contains("anchor"), "{line}");
    }
    let none = found("grep zzqx anchor");
    assert!(
        none.starts_with("No line or section of the docs mentions all of zzqx, anchor."),
        "{none}"
    );
    assert!(none.contains("- zzqx: no lines"), "{none}");
    assert!(lookup("search formatCurrency", false).is_some());
}

#[test]
fn an_index_keeps_paragraphs_links_and_headings_across_line_endings() {
    let split = |text| documentation::lines(text).collect::<Vec<_>>();
    assert_eq!(split(""), [""]);
    assert_eq!(split("\r\nA\r\r\n\nB\rC\n"), ["", "A\r", "", "B\rC", ""]);
    let lines = [
        "# Guide",
        "## Toggle",
        "",
        "Choose the default value.",
        "",
        "A second paragraph.",
        "",
        "### Detail",
        "",
        "```loom",
        "## Not a heading",
        "```",
        "",
    ];
    let index = |source: &str| -> Vec<_> {
        let sections =
            index_sources::markdown(source, "guide", "guide", "topic", 40, 1.).into_iter();
        sections
            .map(|s| (s.id, s.title, s.names, s.keywords, s.text))
            .collect()
    };
    let headings = |source: &str| -> Vec<_> {
        let sections = documentation::sections(source).into_iter();
        sections
            .map(|s| {
                (
                    s.level,
                    s.heading.to_owned(),
                    s.body
                        .iter()
                        .map(|line| line.to_string())
                        .collect::<Vec<_>>(),
                )
            })
            .collect()
    };
    let lf = lines.join("\n");
    let (expected, titles) = (index(&lf), headings(&lf));
    assert!(expected.iter().any(|(id, ..)| id == "guide/toggle#2"));
    assert_eq!(
        documentation::names(&titles[0].1).collect::<Vec<_>>(),
        ["Toggle"]
    );
    assert_eq!(headings("## Label\r\nBody\r")[0].2, ["Body\r"]);
    let repeated = index("## Detail\r\nKeep\r\r\nNext");
    assert!(repeated[0].4.contains("Keep\r\n"));
    assert_eq!(
        search::excerpt(&repeated[0].4, &HashSet::from(["keep"]), 180),
        "Keep"
    );
    for text in [lines.join("\r\n"), lf.replace("\n\n", "\r\n\n")] {
        assert_eq!(index(&text), expected);
        assert_eq!(headings(&text), titles);
    }
}

#[test]
fn pages_are_the_same_with_every_line_ending() {
    let mut lines: Vec<_> = [
        "## Widget sizing",
        "",
        "```loom",
        "## Inside code",
        "Text(\"café\")",
        "```",
    ]
    .map(String::from)
    .into();
    lines.extend((1..=80).map(|line| format!("Documentation line {line}")));
    lines.extend(["", "### Last heading", ""].map(String::from));
    let (lf, crlf) = (lines.join("\n"), lines.join("\r\n"));
    let parts = pages(&lf, 500);
    assert!(parts.len() > 1);
    assert_eq!(parts.join("\n"), lf);
    assert_eq!(pages(&crlf, 500), parts);
    assert_eq!(pages(&crlf.replace("sizing\r\n", "sizing\n"), 500), parts);
    assert_eq!(index_sources::clipped(&crlf, 18), "## Widget sizing\n");
    let (last, next) = search::contents(&crlf, "widget", 2, 1500);
    assert!(
        last.contains("Contents:\n- Widget sizing\n  - Last heading\n"),
        "{last}"
    );
    assert!(
        last.ends_with("Documentation line 80\n\n### Last heading\n"),
        "{last}"
    );
    assert_eq!(next, 0);
}

#[test]
fn a_page_that_ends_inside_code_closes_and_opens_it_again() {
    for separator in ["\n", "\r\n"] {
        let text = ["```loom", "alpha one", "bravo two", "```"].join(separator);
        assert_eq!(
            pages(&text, 24),
            ["```loom\nalpha one\n```", "```loom\nbravo two\n```"]
        );
    }
}

#[test]
fn a_ranked_search_forgives_a_few_wrong_letters() {
    let section = |id: &str, title: &str| Section {
        id: format!("topic/{id}"),
        title: title.into(),
        kind: "topic".into(),
        names: String::new(),
        keywords: String::new(),
        text: format!("{title} description."),
        prior: 1.,
    };
    let index = Index::new(vec![
        section("flower", "Chrysanthemum"),
        section("bounds", "Bounds"),
    ]);
    for query in [
        "chrsanthemum",
        "chrysanxthemum",
        "chrxxanthemum",
        "chrysantheum",
        "boumd",
    ] {
        assert!(!index.rank(query, None, 10).is_empty(), "{query}");
    }
    for query in ["chxxxanthemum", "boqmd"] {
        assert!(index.rank(query, None, 10).is_empty(), "{query}");
    }
}

#[test]
fn words_keep_camel_case_hyphens_and_their_spelling() {
    let mut raw = Vec::new();
    search::scan(
        "PinnedHeaders bindings resizing twenty-four café cafe\u{301}",
        |word| raw.push(word.to_owned()),
    );
    assert_eq!(
        raw,
        [
            "pinned",
            "headers",
            "bindings",
            "resizing",
            "twenty",
            "four",
            "twentyfour",
            "café",
            "cafe\u{301}"
        ]
    );
    let stems: Vec<_> = raw.iter().map(|word| search::stem(word)).collect();
    assert_eq!(
        stems,
        [
            "pin",
            "header",
            "binding",
            "resiz",
            "twenty",
            "four",
            "twentyfour",
            "café",
            "cafe\u{301}"
        ]
    );
}

#[test]
fn a_ranked_search_finds_sections_by_meaning_and_reads_them_in_bounded_parts() {
    catalog::with(|catalog| {
        let index = catalog.index();
        for (query, expected) in [
            ("how to animate a list row", "animation"),
            ("keep scroll position at the bottom of a chat", "ScrollView"),
            ("Toggle", "view/Toggle"),
            ("formatCurrency", "function/formatCurrency"),
            ("paddng", "padding"),
            ("two way binding of a text field", "state"),
            ("keyboard shortcut", "input"),
        ] {
            let hits: Vec<_> = index
                .rank(query, None, 3)
                .into_iter()
                .map(|hit| hit.section.id.as_str())
                .collect();
            assert!(
                hits.iter().any(|id| id.contains(expected)),
                "{query}: {hits:?}"
            );
        }
        let text = found("search animate a list row");
        assert!(text.len() <= 6_200, "{text}");
        let id = &index.rank("animate a list row", None, 1)[0].section.id;
        assert!(text.contains(id.as_str()));
        assert!(found(id).len() <= 8_000);
        for section in &index.sections {
            assert!(section.text.len() <= 8_200, "{}", section.id);
        }
    });
    let first = bounded("metrics", page("metrics").unwrap(), 1);
    assert!(first.len() <= 12_200);
    assert!(
        first.contains("Contents:") && first.contains("`loom docs metrics 2`"),
        "{first}"
    );
    assert!(found("metrics 2").contains("part 2 of"));
}

#[test]
fn hover_texts_and_their_places_come_from_the_pages() {
    let views = VIEWS.iter().copied().collect();
    let texts = catalog::SYMBOL_PAGES
        .iter()
        .filter_map(|&topic| page(topic).map(|text| (topic, text)));
    let symbols = documentation::descriptions(&views, texts);
    catalog::with(|catalog| {
        for (kind, name, topic) in [
            ("view", "Toggle", "controls"),
            ("modifier", "reveal", "lists"),
        ] {
            let symbol = &symbols[name];
            assert_eq!(
                (symbol.topic, symbol.heading.trim_matches(['.', '`'])),
                (topic, name)
            );
            let is_it = |entry: &&Value| {
                entry.string("kind") == Some(kind)
                    && entry
                        .string("name")
                        .is_some_and(|found| found.trim_start_matches('.') == name)
            };
            let detail = catalog
                .entries
                .iter()
                .find(is_it)
                .unwrap()
                .string("detail")
                .unwrap();
            assert!(!detail.is_empty());
            assert!(name != "Toggle" || detail.contains("44x24"), "{detail}");
        }
    });
}
