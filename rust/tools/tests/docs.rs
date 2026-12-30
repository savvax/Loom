#![forbid(unsafe_code)]

use loom_compiler::documentation::{clip, names, section_with_limit};
use loom_tools::docs::{catalog, index_sources, lookup, page, pages, search, topics};

#[test]
fn language_headings_without_a_catalog_entry_are_searchable() {
    catalog::with(|catalog| {
        let index = catalog.index();
        for (name, id) in [
            ("onSwipeDrag", "lists/onswipedrag"),
            ("focusedField", "input/focusedfield"),
            (
                "accessibilityAdjustable",
                "accessibility/accessibilityadjustable",
            ),
        ] {
            assert_eq!(index.rank(name, None, 1)[0].section.id, id);
            assert!(index.read(id, 1).unwrap().contains(name));
        }
        for id in [
            "keyword/for",
            "lists/for",
            "library/text.measure",
            "text/text.measure",
        ] {
            assert!(index.read(id, 1).is_some(), "{id}");
        }
        for id in ["layout/padding", "lists/scrollview"] {
            assert!(index.read(id, 1).is_none(), "{id}");
        }
        assert!(index.read("lists/scrollview#2", 1).is_some());
    });
}

#[test]
fn a_shared_heading_needs_catalog_entries_for_all_its_names() {
    let page =
        "### .padding\n\nSpacing inside the view.\n\n### .padding, .inset\n\nRelated options.";
    let sections =
        index_sources::language_pages([("layout", page)].into_iter(), [".padding"].into_iter());
    assert_eq!(
        sections.map(|s| s.names).collect::<Vec<_>>(),
        ["padding inset"]
    );
}

#[test]
fn long_rows_keep_whole_characters_and_reopen_code_fences() {
    let row = "e\u{301}👩🏽‍💻".repeat(15);
    let pieces = pages(&row, 37);
    assert_eq!(pieces.concat(), row);
    assert!(pieces.iter().all(|s| !s.is_empty()
        && s.len() <= 37
        && s.replace("e\u{301}", "").replace("👩🏽‍💻", "").is_empty()));
    assert_eq!(
        pages(&format!("```loom\r\n{row}\r\n```"), 49),
        pieces
            .iter()
            .map(|s| format!("```loom\n{s}\n```"))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        pages("1234567890\n1234567\nend", 16),
        ["1234567890", "1234567\nend"]
    );
}

#[test]
fn fence_markers_do_not_hide_content_at_page_boundaries() {
    let row = format!("{} ```", "x".repeat(987));
    let parts = pages(&format!("```loom\n{row}\n```"), 1000);
    assert_eq!(parts.len(), 2);
    assert!(
        parts
            .iter()
            .all(|s| s.lines().filter(|line| line.starts_with("```")).count() == 2)
    );
    let accent = format!("e{}", "\u{301}".repeat(496));
    let block = format!("```loom\n{accent}\n```");
    let parts = pages(&block, 1000);
    assert!(parts.iter().all(|s| s.len() <= 1000));
    assert_eq!(parts.join("\n"), block);
    assert_eq!(pages(&format!("{accent}end"), 500), [accent, "end".into()]);
}

#[test]
fn a_nested_matching_section_is_printed_once() {
    let markdown = "## Stack layout\nRows.\n### Stack layout rules\nRules.\n## Other\nText.";
    let found = section_with_limit(markdown, "layout", 4000).unwrap();
    assert_eq!(found.matches("Rules.").count(), 1);
    assert!(found.contains("Rows."));
    assert!(!found.contains("Other"));
}

#[test]
fn terms_keep_synonyms_of_stemmed_words() {
    for (query, synonym) in [
        ("spacing", "padding"),
        ("morning", "every"),
        ("texted", "message"),
    ] {
        assert!(
            search::terms(query)
                .iter()
                .any(|term| term.text == search::stem(synonym)),
            "{query}"
        );
    }
    assert!(
        !search::terms("text")
            .iter()
            .any(|term| term.text == "message")
    );
}

#[test]
fn short_budgets_do_not_cut_a_grapheme() {
    let emoji = "👩🏽‍💻";
    let row = format!("{emoji}éé");
    assert_eq!(clip(&row, emoji.len() + 1), emoji);
    assert_eq!(clip(&row, emoji.len() - 1), "");
    assert_eq!(clip("ééééé", 9), "éééé");
}

#[test]
fn symbols_ignore_trailing_periods_and_periods_after_quoted_names() {
    assert_eq!(
        search::symbols("How do I use Slider. Or format.bytes."),
        search::symbols("How do I use Slider Or format.bytes")
    );
    assert!(
        search::symbols("Open the Drawer.")
            .iter()
            .any(|name| name == "drawer")
    );
    assert_eq!(
        search::symbols("What does `Slider`. or (`format.bytes`). do"),
        ["what", "does", "slider", "or", "format.bytes", "do"]
    );
}

#[test]
fn symbols_and_heading_names_lose_the_marks_around_them() {
    assert_eq!(
        search::symbols("`Text`, (.font(size:)) \"éa\" ``"),
        ["text", "font", "éa"]
    );
    assert_eq!(
        names("`.padding`, `Row` (x), two words").collect::<Vec<_>>(),
        ["padding"]
    );
    assert_eq!(
        names(" .padding`, Row (x), `é`").collect::<Vec<_>>(),
        ["padding", "Row", "é"]
    );
}

#[test]
fn search_excerpts_and_chunks_are_the_same_with_crlf() {
    let narrow = page("text").unwrap().replace("\r\n", "\n");
    let wide = narrow.replace('\n', "\r\n");
    let matched = ["kerning"].into_iter().collect();
    let excerpt = search::excerpt(&narrow, &matched, 180);
    assert!(!excerpt.is_empty());
    assert_eq!(search::excerpt(&wide, &matched, 180), excerpt);
    let chunks = index_sources::chunks(&narrow, 2000);
    assert!(chunks.len() > 1);
    assert_eq!(index_sources::chunks(&wide, 2000), chunks);
}

#[test]
fn pages_stay_within_size_and_line_budgets() {
    for topic in topics() {
        let Some(text) = page(topic) else { continue };
        assert!(text.len() <= 30_000, "{topic}: {}", text.len());
        for (at, line) in text.split('\n').enumerate() {
            let length = loom_strings::characters(line).count();
            assert!(length <= 400, "{topic}:{} is {length} characters", at + 1);
        }
        assert!(!text.contains("github.com/macosswift"), "{topic}");
        assert!(!text.contains("github.com/TelegramMessenger"), "{topic}");
        assert!(text.starts_with("# "), "{topic}");
    }
}

#[test]
fn the_first_page_is_printed_in_one_part() {
    assert_eq!(lookup("start", false).unwrap(), page("start").unwrap());
}
