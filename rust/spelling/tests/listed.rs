use loom_spelling::{Listed, WordList, in_turn, typed_at, widened, words};
use std::time::Duration;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn ignored_words_are_exact_and_learned_words_also_start_with_a_capital() {
    let (ignored, learned) = (
        units("loomy"),
        [units("мошина"), units("Name"), units("cafe\u{301}"), units("istanbul")],
    );
    let listed = Listed {
        ignored: &WordList::new(vec![&ignored]),
        learned: &WordList::new(learned.iter().map(Vec::as_slice).collect()),
    };
    for word in ["loomy", "мошина", "Мошина", "Name", "café", "Café", "istanbul", "İstanbul", "Istanbul"] {
        assert!(listed.contains(&units(word)), "{word}");
    }
    for word in ["Loomy", "МОШИНА", "МОшина", "name", "NAME", "cafe", "CAFÉ", ""] {
        assert!(!listed.contains(&units(word)), "{word}");
    }
    let empty = Listed {
        ignored: &WordList::new(Vec::new()),
        learned: &WordList::new(Vec::new()),
    };
    assert!(!empty.contains(&units("Loomy")));
}

#[test]
fn a_turn_is_widened_to_words_and_cut_after_a_word() {
    let text = units("one two-three, @four five");
    assert_eq!(widened(&text, 6..6, usize::MAX), 4..14);
    assert_eq!(widened(&text, 0..text.len(), usize::MAX), 0..25);
    assert_eq!(widened(&text, 0..25, 5), 0..14);
    assert_eq!(widened(&text, 0..25, 3), 0..3);
    let found = words(&text, 0..text.len());
    assert_eq!(typed_at(&found, 3), Some(0));
    assert_eq!(typed_at(&found, 4), Some(1));
    assert_eq!(typed_at(&found, 19), None);
    let mut checked = Vec::new();
    assert_eq!(in_turn(&found, Some(0), 0, 25, Duration::MAX, |word| checked.push(word.range.clone())), 25);
    assert_eq!(checked, [4..13, 21..25]);
    let slow = |_: &_| std::thread::sleep(Duration::from_millis(1));
    assert_eq!(in_turn(&found, None, 0, 25, Duration::ZERO, slow), 3);
    assert_eq!(in_turn(&found, None, 3, 25, Duration::ZERO, slow), found[1].range.end);
    assert_eq!(in_turn(&found[2..], None, 0, 25, Duration::ZERO, slow), 25);
}

#[test]
fn a_served_word_asks_its_parts_before_itself_and_keeps_a_dotted_word_apart() {
    let asked = |text: &str, right: &[&str]| {
        let letters = units(text);
        let found = words(&letters, 0..letters.len());
        let (mut asked, mut wrong) = (Vec::new(), Vec::new());
        for word in &found {
            word.misspellings(
                &mut wrong,
                true,
                || false,
                |piece| {
                    let piece = String::from_utf16_lossy(&piece.letters);
                    let accepts = right.contains(&piece.as_str());
                    asked.push(piece);
                    accepts
                },
            );
        }
        (asked.join(" "), wrong)
    };
    assert_eq!(asked("wrold-wide", &["wide"]), ("wrold wide wrold-wide".into(), std::iter::once(0..5).collect()));
    assert_eq!(asked("wrold-wide", &["wide", "wrold-wide"]), ("wrold wide wrold-wide".into(), vec![]));
    assert_eq!(asked("well-known", &["well", "known"]), ("well known well-known".into(), std::iter::once(0..10).collect()));
    assert_eq!(asked("pel·licula", &[]).1, [0..3, 4..10]);
    assert_eq!(asked("pel·licula", &["pel·licula"]).1, []);
}
