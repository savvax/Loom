use super::super::field::tests::FixtureCharacters;
use super::*;
use Action::*;
use std::cell::RefCell;

fn make(text: &str, a: i64, b: i64) -> Entry {
    let mut entry = Entry::default();
    entry
        .show(
            &FixtureCharacters,
            Style {
                text,
                markers: [a, b],
                ..Style::default()
            },
        )
        .unwrap();
    entry
}

#[test]
fn selection_orders_and_clips_markers() {
    for (a, b, r) in [
        (1, 3, 1..3),
        (3, 1, 1..3),
        (-4, 99, 0..4),
        (7, 9, 4..4),
        (2, 2, 2..2),
    ] {
        assert_eq!(make("12.5", a, b).selection(), r)
    }
}
#[test]
fn markers_are_whole_numbers_and_the_first_one_counts_for_both() {
    use Input::{Int, List, Null, Text};
    let (constants, mut arena) = (
        crate::binary::Constants::default(),
        crate::values::Arena::default(),
    );
    for (given, expected) in [
        (List(&[Int(1), Int(3)]), [1, 3]),
        (List(&[Int(2)]), [2, 2]),
        (List(&[Int(2), Text("x")]), [2, 2]),
        (Null, [0, 0]),
        (List(&[]), [0, 0]),
        (List(&[Text("x"), Int(2)]), [0, 0]),
        (Int(3), [0, 0]),
    ] {
        let value = given.value(&constants, &mut arena).unwrap();
        assert_eq!(
            markers(
                Values {
                    constants: &constants,
                    arena: &arena
                },
                value
            ),
            Ok(expected),
            "{given:?}"
        );
    }
}
#[test]
fn offsets_count_characters_and_ranges_count_utf16() {
    let f = make("1🇫🇷e\u{301}5", 1, 3);
    assert_eq!(f.selected(), "🇫🇷e\u{301}");
    assert_eq!(f.units(f.selection()), 1..7);
    for r in [4..4, 9..12] {
        assert_eq!(f.units(r), 8..8)
    }
    for (a, b, r) in [(1, 6, 1..3), (5, 99, 2..4), (-3, 4, 0..1), (40, 2, 4..4)] {
        assert_eq!(f.character_range(a, b), r)
    }
    assert_eq!(make("", 0, 0).selected(), "");
}
#[test]
fn largest_lengths_and_partial_surrogates() {
    let f = make("12.5", 0, 0);
    assert_eq!(f.character_range(1, i64::MAX), 1..4);
    assert_eq!(f.character_range(i64::MAX, i64::MAX), 4..4);
    assert_eq!(f.character_range(-2, i64::MIN), 0..0);
    let f = make("🙂🙂", 0, 0);
    for (a, b, r) in [(1, 1, 0..1), (2, 1, 1..2), (3, 0, 0..2)] {
        assert_eq!(f.character_range(a, b), r)
    }
}
#[test]
fn bindings_are_actions() {
    for name in [
        "insertNewline:",
        "insertLineBreak:",
        "insertNewlineIgnoringFieldEditor:",
    ] {
        assert_eq!(binding(name), Submit)
    }
    for (name, action) in [
        ("insertTab:", MoveFocus(true)),
        ("insertTabIgnoringFieldEditor:", MoveFocus(true)),
        ("insertBacktab:", MoveFocus(false)),
        ("selectAll:", Command("selectAll", false)),
        ("cancelOperation:", Pass),
        ("deleteWordBackward:", Command("deleteToStart", false)),
        ("moveUp:", Command("home", false)),
        ("moveWordRightAndModifySelection:", Command("end", true)),
        ("noop:", Ignored),
    ] {
        assert_eq!(binding(name), action)
    }
}
#[test]
fn records_carry_document_fields() {
    for (a, keys) in [
        (Command("left", true), "kind name shift"),
        (Command("cut", false), "kind name shift"),
        (Text("insert", "5"), "kind text"),
        (Focus(true), "kind focused"),
        (Select(1, 4), "kind start end"),
        (pointer(), "kind x y clicks shift wasFocused"),
    ] {
        a.with_record(|v| {
            let Input::Record(items) = v else { panic!() };
            assert!(items.iter().map(|v| v.0).eq(keys.split_whitespace()));
        })
        .unwrap();
    }
    assert!(matches!(
        pointer().with_record(|v| matches!(
            v,
            Input::Record([
                (_, Input::Text("click")),
                (_, Input::Double(3.)),
                (_, Input::Double(4.)),
                (_, Input::Int(2)),
                (_, Input::Bool(true)),
                (_, Input::Bool(false))
            ])
        )),
        Some(true)
    ));
}
#[test]
fn records_carry_the_values_of_the_event() {
    use Input::{Bool, Double, Int, Text as Word};
    let click = Pointer {
        kind: "click",
        at: Point { x: 30., y: 10. },
        clicks: 2,
        shift: true,
        was_focused: false,
    };
    let checks: [(Action<'_>, &[(&str, Input<'_>)]); 6] = [
        (
            Command("cut", false),
            &[
                ("kind", Word("command")),
                ("name", Word("cut")),
                ("shift", Bool(false)),
            ],
        ),
        (
            Command("left", true),
            &[
                ("kind", Word("command")),
                ("name", Word("left")),
                ("shift", Bool(true)),
            ],
        ),
        (
            Text("insert", "5"),
            &[("kind", Word("insert")), ("text", Word("5"))],
        ),
        (
            Focus(true),
            &[("kind", Word("focus")), ("focused", Bool(true))],
        ),
        (
            Select(1, 4),
            &[("kind", Word("select")), ("start", Int(1)), ("end", Int(4))],
        ),
        (
            click,
            &[
                ("kind", Word("click")),
                ("x", Double(30.)),
                ("y", Double(10.)),
                ("clicks", Int(2)),
                ("shift", Bool(true)),
                ("wasFocused", Bool(false)),
            ],
        ),
    ];
    for (action, fields) in checks {
        action
            .with_record(|record| {
                assert_eq!(
                    format!("{record:?}"),
                    format!("{:?}", Input::Record(fields))
                )
            })
            .unwrap();
    }
}
fn pointer() -> Action<'static> {
    Pointer {
        kind: "click",
        at: Point { x: 3., y: 4. },
        clicks: 2,
        shift: true,
        was_focused: false,
    }
}

#[test]
fn show_reports_changes() {
    let mut f = Entry::default();
    assert_eq!((f.label(), f.spoken()), (None, None));
    let mut style = Style {
        text: "12.5",
        markers: [1, 3],
        label: "Amount",
        spoken: "12.5 TON",
        locked: false,
    };
    assert_eq!(
        f.show(&FixtureCharacters, style).unwrap(),
        Change {
            text: true,
            selection: true
        }
    );
    assert_eq!((f.label(), f.spoken()), (Some("Amount"), Some("12.5 TON")));
    assert_eq!(f.units(f.selection()), 1..3);
    assert!(!f.locked);
    style.locked = true;
    style.label = "";
    assert_eq!(
        f.show(&FixtureCharacters, style).unwrap(),
        Change::default()
    );
    assert!(f.locked && f.label().is_none());
    style.text = "12.7";
    assert_eq!(
        f.show(&FixtureCharacters, style).unwrap(),
        Change {
            text: true,
            selection: false
        }
    );
    style.markers = [2, 2];
    assert_eq!(
        f.show(&FixtureCharacters, style).unwrap(),
        Change {
            text: false,
            selection: true
        }
    );
}
#[test]
fn tab_moves_focus_when_busy_or_locked() {
    let mut f = make("1", 1, 1);
    for (locked, busy) in [(false, false), (true, false), (false, true)] {
        f.locked = locked;
        for shift in [false, true] {
            assert_eq!(f.key(48, shift, busy), MoveFocus(!shift))
        }
        assert_eq!(
            f.key(18, false, busy),
            if locked || busy { Ignored } else { Interpret }
        );
    }
}
#[test]
fn home_end_and_arrows() {
    let mut f = make("12", 1, 1);
    assert_eq!(f.key(115, false, false), Command("home", false));
    assert_eq!(f.key(119, true, false), Command("end", true));
    for code in [36, 51, 53, 123, 124, 125, 126] {
        assert_eq!(f.key(code, false, false), Interpret)
    }
    f.locked = true;
    assert_eq!(f.key(115, false, false), Ignored);
}
#[test]
fn blocked_edits_and_clipboard_queries() {
    let mut f = make("1234.5", 1, 3);
    for (locked, busy) in [(true, false), (false, true), (false, false)] {
        f.locked = locked;
        let blocked = locked || busy;
        for action in [
            Text("insert", "7"),
            Command("selectAll", false),
            Command("cut", false),
            Text("set", ""),
            pointer(),
            Pointer {
                kind: "drag",
                at: Point::default(),
                clicks: 1,
                shift: false,
                was_focused: true,
            },
            Submit,
            Command("deleteBackward", false),
        ] {
            assert_eq!(
                f.action(action, busy),
                if blocked { Ignored } else { action }
            );
        }
        assert_eq!(f.action(binding("insertTab:"), busy), MoveFocus(true));
        assert_eq!(
            f.select(1, 99, busy),
            if blocked { Ignored } else { Select(1, 6) }
        );
        assert_eq!(
            f.paste(busy, || {
                assert!(!blocked);
                Some("7,25")
            }),
            if blocked {
                Ignored
            } else {
                Text("paste", "7,25")
            }
        );
        for name in ["cut:", "paste:", "selectAll:"] {
            assert_eq!(
                f.validates(name, busy, || {
                    assert!(!blocked);
                    true
                }),
                !blocked
            )
        }
        assert!(f.validates("copy:", busy, || false));
    }
    assert_eq!(f.paste(false, || None), Ignored);
    assert_eq!(f.action(Text("insert", ""), false), Ignored);
    assert_eq!(
        make("1234.5", 2, 2).action(Command("cut", false), false),
        Ignored
    );
}
#[test]
fn menu_items() {
    let caret = make("12", 1, 1);
    let empty = make("", 0, 0);
    let marked = make("12", 0, 1);
    for name in ["copy:", "cut:"] {
        assert!(!caret.validates(name, false, || true));
        assert!(marked.validates(name, false, || false))
    }
    for present in [false, true] {
        assert_eq!(caret.validates("paste:", false, || present), present)
    }
    assert!(caret.validates("selectAll:", false, || false));
    assert!(!empty.validates("selectAll:", false, || false));
    for name in ["", "undo:"] {
        assert!(empty.validates(name, false, || false))
    }
}
#[test]
fn accessible_ranges_stay_in_text() {
    let f = make("1🇫🇷5", 1, 2);
    assert_eq!(f.full_range(), 0..6);
    assert_eq!(f.units(f.selection()), 1..5);
    assert_eq!(f.substring(5..45), "5");
    assert_eq!(f.substring(1..5), "🇫🇷");
    assert_eq!(f.substring(40..42), "");
}
#[test]
fn preview_and_refused_commands() {
    assert!(can_focus(true, false));
    assert!(!can_focus(true, true));
    assert!(!can_focus(false, false));
    let calls = RefCell::new(vec![]);
    for name in ["deleteBackward:", "moveUp:"] {
        route(
            name,
            |s| {
                calls.borrow_mut().push(s.to_string());
                s == "deleteBackward:"
            },
            || calls.borrow_mut().push("next".into()),
        );
    }
    assert_eq!(calls.into_inner(), ["deleteBackward:", "moveUp:", "next"]);
}
#[test]
fn cut_copies_before_finishing() {
    let mut f = make("a👍b", 1, 2);
    f.locked = true;
    f.copy(|s| assert_eq!(s, "👍"));
    f.cut(false, |_| panic!(), |_| panic!());
    assert_eq!(f.selected(), "👍");
    f.locked = false;
    let calls = RefCell::new(Vec::new());
    f.cut(
        false,
        |s| calls.borrow_mut().push(s.to_owned()),
        |_| calls.borrow_mut().push("finish".into()),
    );
    assert_eq!(calls.into_inner(), ["👍", "finish"]);
    make("", 0, 0).copy(|_| panic!());
}
#[test]
fn value_also_announces_selection_once() {
    for (text, selection, expected) in [
        (false, false, vec![]),
        (false, true, vec!["selection"]),
        (true, false, vec!["value", "selection"]),
        (true, true, vec!["value", "selection"]),
    ] {
        let mut actual = Vec::new();
        Change { text, selection }.post(|s| actual.push(s));
        assert_eq!(actual, expected);
    }
}
