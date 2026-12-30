#![forbid(unsafe_code)]

use crate::{DONE, LoomBridgeAnswer, REFUSED_ANSWER, bytes, find, keep};
use loom_spelling::{Checker, Dictionary, Listed, QuoteMarks, Script, Word, WordList};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

pub(crate) struct Reading<'a> {
    pub(crate) dictionaries: Option<&'a [u64]>,
    pub(crate) scripts: Option<&'a [u8]>,
    pub(crate) served: u32,
    pub(crate) text: Option<&'a [u16]>,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) most: usize,
    pub(crate) caret: usize,
    pub(crate) longest_ns: u64,
    pub(crate) ignored: Option<&'a [u16]>,
    pub(crate) learned: Option<&'a [u16]>,
    pub(crate) refused: Option<&'a [u16]>,
}

pub(crate) fn open(affixes: Option<&[u8]>, words: Option<&[u8]>) -> LoomBridgeAnswer {
    keep(Dictionary::word_count, || {
        Dictionary::read(affixes?, words?)
    })
}

pub(crate) fn misspellings(reading: Reading<'_>) -> LoomBridgeAnswer {
    bytes_or_empty(|| {
        let (dictionaries, scripts) = (reading.dictionaries?, reading.scripts?);
        let text = reading.text.filter(|text| u32::try_from(text.len()).is_ok())?;
        let (ignored, learned) = (word_list(0, reading.ignored?)?, word_list(1, reading.learned?)?);
        let listed = Listed {
            ignored: &ignored,
            learned: &learned,
        };
        let refused = word_list(2, reading.refused?)?;
        if dictionaries.len() != scripts.len() {
            return None;
        }
        let kept: Vec<_> = dictionaries
            .iter()
            .zip(scripts)
            .map(|(&id, &code)| Some((script_from_code(code)?, find::<Dictionary>(id)?)))
            .collect::<Option<_>>()?;
        let mut by_script: [Vec<Lazy<'_>>; 17] = std::array::from_fn(|_| Vec::new());
        for (script, dictionary) in &kept {
            by_script[usize::from(script_code(*script))].push((dictionary, None));
        }
        let is_served = |script| reading.served & (1 << script_code(script)) != 0;
        let range = loom_spelling::widened(text, reading.start..reading.end, reading.most);
        let words = loom_spelling::words(text, range.clone());
        let typed = loom_spelling::typed_at(&words, reading.caret);
        let mut known: HashMap<&[u16], bool> = HashMap::with_capacity(words.len().min(2048));
        let (mut ranges, mut asked) = (Vec::new(), Vec::new());
        let longest = Duration::from_nanos(reading.longest_ns);
        let end = loom_spelling::in_turn(&words, typed, reading.start, range.end, longest, |word| {
            let dotted = || {
                kept.iter().any(|(script, dictionary)| {
                    *script == word.script && dictionary.uses_middle_dot()
                })
            };
            word.misspellings(&mut ranges, is_served(word.script), dotted, |piece| {
                if is_served(piece.script) {
                    if listed.contains(&piece.letters) {
                        return true;
                    }
                    asked.push(piece);
                    return !refused.contains(&piece.letters);
                }
                let checkers = &mut by_script[usize::from(script_code(piece.script))];
                checkers.is_empty()
                    || accepts_cached(&piece.letters, checkers, &mut known)
                    || listed.contains(&piece.letters)
            });
        });
        let mut out = Vec::with_capacity(32 + ranges.len() * 8 + words.len() * 24);
        push_number(range.start, &mut out);
        push_number(end, &mut out);
        let none = u32::MAX as usize;
        let typed_range = typed.map_or(none..none, |at| words[at].range.clone());
        push_number(typed_range.start, &mut out);
        push_number(typed_range.end, &mut out);
        let present = words.iter().enumerate().filter(|(at, word)| Some(*at) != typed && word.range.start < end);
        push_number(present.fold(0, |mask, (_, word)| mask | 1 << script_code(word.script)), &mut out);
        push_number(ranges.len(), &mut out);
        for range in ranges {
            push_number(range.start, &mut out);
            push_number(range.end, &mut out);
        }
        push_number(asked.len(), &mut out);
        for piece in asked {
            out.push(script_code(piece.script));
            push_utf8_u32(&piece.letters, &mut out);
        }
        let finished = (reading.start >= text.len()).then(|| loom_spelling::finished(text)).flatten();
        out.push(u8::from(finished.is_some()));
        if let Some(finished) = finished {
            out.push(u8::from(finished.starts_sentence));
            push_word(&finished.word, &mut out);
        }
        let listed_words: &[Word] = if reading.dictionaries.is_some_and(<[u64]>::is_empty) && reading.served == 0 { &words } else { &[] };
        push_number(listed_words.len(), &mut out);
        for word in listed_words {
            push_word(word, &mut out);
        }
        Some(out)
    })
}

pub(crate) fn suggestions(dictionary: u64, word: Option<&[u16]>, limit: usize) -> LoomBridgeAnswer {
    bytes_or_empty(|| {
        let (dictionary, word) = (find::<Dictionary>(dictionary)?, word?);
        let found = dictionary.suggestions_utf16(word, limit);
        let mut out = Vec::new();
        for item in found {
            push_utf8_u32(&item, &mut out);
        }
        Some(out)
    })
}

pub(crate) fn choice(word: Option<&[u16]>, candidates: Option<&[u16]>) -> LoomBridgeAnswer {
    bytes_or_empty(|| {
        let (word, candidates) = (word?, unpack(candidates?)?);
        let mut out = Vec::new();
        if let Some(chosen) = loom_spelling::choice_utf16(word, &candidates) {
            append_utf8(&chosen, &mut out);
        }
        Some(out)
    })
}

pub(crate) fn substitutions(letters: Option<&[u16]>, shift: usize, quotes: bool, dashes: bool, marks: Option<&[u16]>) -> LoomBridgeAnswer {
    bytes_or_empty(|| {
        let letters = letters.filter(|letters| u32::try_from(letters.len()).is_ok())?;
        let table = quote_marks(marks?)?;
        let marks = |script: Option<Script>| {
            let code = script.map_or(0, |script| u16::from(script_code(script)) + 1);
            table.iter().find(|entry| entry.0 == code).or(table.first()).map_or(PLAIN_MARKS, |entry| entry.1)
        };
        let mut found = if quotes { loom_spelling::quotes(letters, marks) } else { Vec::new() };
        if dashes {
            found.extend(loom_spelling::dashes(letters));
        }
        let mut out = Vec::new();
        for change in found.iter().filter(|change| change.location >= shift) {
            let head = [change.is_dash.into(), change.location as u32, change.length as u32, change.replacement.len() as u32];
            let units = change.replacement.iter().map(|&unit| u32::from(unit));
            out.extend(head.into_iter().chain(units).flat_map(u32::to_le_bytes));
        }
        Some(out)
    })
}

const PLAIN_MARKS: QuoteMarks<'static> = QuoteMarks { open: &[0x201C], close: &[0x201D], inner_open: &[0x2018], inner_close: &[0x2019] };

fn quote_marks(mut data: &[u16]) -> Option<Vec<(u16, QuoteMarks<'_>)>> {
    let mut table = Vec::new();
    while let Some((&code, rest)) = data.split_first() {
        data = rest;
        let mut next = || {
            let (&count, rest) = data.split_first()?;
            let (mark, rest) = rest.split_at_checked(count.into())?;
            data = rest;
            Some(mark)
        };
        table.push((code, QuoteMarks { open: next()?, close: next()?, inner_open: next()?, inner_close: next()? }));
    }
    Some(table)
}

fn bytes_or_empty(work: impl FnOnce() -> Option<Vec<u8>>) -> LoomBridgeAnswer {
    let Some(data) = work() else {
        return REFUSED_ANSWER;
    };
    if data.is_empty() {
        return LoomBridgeAnswer {
            id: 0,
            length: 0,
            state: DONE,
            reason: 0,
        };
    }
    bytes(|| Some(data))
}

type Lazy<'a> = (&'a Dictionary, Option<Checker<'a>>);

fn accepts_cached<'a>(
    word: &'a [u16],
    checkers: &mut [Lazy<'_>],
    known: &mut HashMap<&'a [u16], bool>,
) -> bool {
    if let Some(&answer) = known.get(word) {
        return answer;
    }
    let answer = checkers.iter_mut().any(|(dictionary, checker)| checker.get_or_insert_with(|| dictionary.checker()).accepts(word));
    known.insert(word, answer);
    answer
}

type Kept = Option<([u16; 4], Rc<WordList>)>;

thread_local! {
    static WORD_LISTS: RefCell<[Kept; 3]> = const { RefCell::new([None, None, None]) };
}

fn word_list(slot: usize, data: &[u16]) -> Option<Rc<WordList>> {
    if data.is_empty() {
        return Some(Rc::new(WordList::new(Vec::new())));
    }
    let (&stamp, packed) = data.split_first_chunk::<4>()?;
    WORD_LISTS.with_borrow_mut(|kept| {
        if let Some((known, list)) = &kept[slot]
            && *known == stamp
        {
            return Some(list.clone());
        }
        let list = Rc::new(WordList::new(unpack(packed)?));
        kept[slot] = Some((stamp, list.clone()));
        Some(list)
    })
}

fn unpack(mut data: &[u16]) -> Option<Vec<&[u16]>> {
    let mut result = Vec::new();
    while !data.is_empty() {
        if data.len() < 2 {
            return None;
        }
        let len = usize::try_from(u32::from(data[0]) | u32::from(data[1]) << 16).ok()?;
        let rest = &data[2..];
        if len > rest.len() {
            return None;
        }
        result.push(&rest[..len]);
        data = &rest[len..];
    }
    Some(result)
}

fn append_utf8(units: &[u16], out: &mut Vec<u8>) {
    let mut encoded = [0u8; 4];
    for ch in char::decode_utf16(units.iter().copied()) {
        let ch = ch.unwrap_or(char::REPLACEMENT_CHARACTER);
        if ch.is_ascii() {
            out.push(ch as u8);
        } else {
            out.extend_from_slice(ch.encode_utf8(&mut encoded).as_bytes());
        }
    }
}

fn push_utf8_u32(units: &[u16], out: &mut Vec<u8>) {
    let pos = out.len();
    out.extend_from_slice(&[0u8; 4]);
    let start = out.len();
    append_utf8(units, out);
    let len = (out.len() - start) as u32;
    out[pos..pos + 4].copy_from_slice(&len.to_le_bytes());
}

fn push_number(number: usize, out: &mut Vec<u8>) {
    out.extend_from_slice(&(number as u32).to_le_bytes());
}

fn push_word(word: &Word, out: &mut Vec<u8>) {
    push_number(word.range.start, out);
    push_number(word.range.end, out);
    out.push(script_code(word.script));
    out.push(if loom_spelling::may_change_utf16(&word.letters, false) {
        2
    } else {
        u8::from(loom_spelling::may_change_utf16(&word.letters, true))
    });
    push_utf8_u32(&word.letters, out);
}

fn script_code(script: Script) -> u8 {
    match script {
        Script::Latin => 0,
        Script::Greek => 1,
        Script::Cyrillic => 2,
        Script::Armenian => 3,
        Script::Hebrew => 4,
        Script::Arabic => 5,
        Script::Devanagari => 6,
        Script::Bengali => 7,
        Script::Gurmukhi => 8,
        Script::Gujarati => 9,
        Script::Tamil => 10,
        Script::Telugu => 11,
        Script::Kannada => 12,
        Script::Malayalam => 13,
        Script::Sinhala => 14,
        Script::Georgian => 15,
        Script::Hangul => 16,
    }
}

fn script_from_code(code: u8) -> Option<Script> {
    Some(match code {
        0 => Script::Latin,
        1 => Script::Greek,
        2 => Script::Cyrillic,
        3 => Script::Armenian,
        4 => Script::Hebrew,
        5 => Script::Arabic,
        6 => Script::Devanagari,
        7 => Script::Bengali,
        8 => Script::Gurmukhi,
        9 => Script::Gujarati,
        10 => Script::Tamil,
        11 => Script::Telugu,
        12 => Script::Kannada,
        13 => Script::Malayalam,
        14 => Script::Sinhala,
        15 => Script::Georgian,
        16 => Script::Hangul,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DONE, REFUSED, free};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn pack(words: &[&str]) -> Vec<u16> {
        let mut out = Vec::new();
        for word in words {
            let u = units(word);
            let len = u.len() as u32;
            out.push(len as u16);
            out.push((len >> 16) as u16);
            out.extend_from_slice(&u);
        }
        out
    }

    fn stamped(words: &[&str]) -> Vec<u16> {
        static STAMP: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(1);
        let stamp = STAMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        [vec![stamp, 0, 0, 0], pack(words)].concat()
    }

    fn take_bytes(answer: LoomBridgeAnswer) -> Vec<u8> {
        assert_eq!(answer.state, DONE);
        if answer.id == 0 {
            assert_eq!(answer.length, 0);
            return Vec::new();
        }
        let kept = find::<Vec<u8>>(answer.id).unwrap();
        let data = kept.as_slice().to_vec();
        assert_eq!(data.len(), answer.length);
        assert!(free(answer.id));
        data
    }

    #[derive(Debug, PartialEq)]
    struct Read {
        checked: (usize, usize),
        typed: Option<(usize, usize)>,
        present: usize,
        ranges: Vec<(usize, usize)>,
        asked: Vec<(u8, String)>,
        finished: Option<(bool, Shown)>,
        words: Vec<Shown>,
    }

    type Shown = (usize, usize, u8, u8, String);

    fn number(data: &mut &[u8]) -> usize {
        let (head, rest) = data.split_at(4);
        *data = rest;
        u32::from_le_bytes(head.try_into().unwrap()) as usize
    }

    fn byte(data: &mut &[u8]) -> u8 {
        let first = data[0];
        *data = &data[1..];
        first
    }

    fn text_of(data: &mut &[u8]) -> String {
        let length = number(data);
        let (head, rest) = data.split_at(length);
        *data = rest;
        String::from_utf8(head.to_vec()).unwrap()
    }

    fn word(data: &mut &[u8]) -> Shown {
        (number(data), number(data), byte(data), byte(data), text_of(data))
    }

    fn read(answer: LoomBridgeAnswer) -> Read {
        let bytes = take_bytes(answer);
        let data = &mut bytes.as_slice();
        let checked = (number(data), number(data));
        let typed = Some((number(data), number(data))).filter(|&(start, _)| start != u32::MAX as usize);
        let present = number(data);
        let ranges = (0..number(data)).map(|_| (number(data), number(data))).collect();
        let asked = (0..number(data)).map(|_| (byte(data), text_of(data))).collect();
        let finished = (byte(data) != 0).then(|| (byte(data) != 0, word(data)));
        let words = (0..number(data)).map(|_| word(data)).collect();
        assert!(data.is_empty());
        Read { checked, typed, present, ranges, asked, finished, words }
    }

    struct Given<'a> {
        dictionaries: &'a [u64],
        scripts: &'a [u8],
        served: u32,
        text: &'a [u16],
    }

    fn given<'a>(given: &Given<'a>) -> Reading<'a> {
        Reading {
            dictionaries: Some(given.dictionaries),
            scripts: Some(given.scripts),
            served: given.served,
            text: Some(given.text),
            start: 0,
            end: given.text.len(),
            most: usize::MAX,
            caret: usize::MAX,
            longest_ns: u64::MAX,
            ignored: Some(&[]),
            learned: Some(&[]),
            refused: Some(&[]),
        }
    }

    fn at_end<'a>(of: &Given<'a>) -> Reading<'a> {
        Reading { start: usize::MAX, end: usize::MAX, ..given(of) }
    }

    fn opened(affixes: &[u8], words: &[u8]) -> LoomBridgeAnswer {
        open(Some(affixes), Some(words))
    }

    #[test]
    fn dictionary_open_check_and_suggestions_round_trip() {
        let aff = b"SET UTF-8\nTRY aehlorstw\nSFX S Y 1\nSFX S 0 s .\n";
        let dic = b"3\nhello\nworld/S\nthe\n";
        let opened = opened(aff, dic);
        assert_eq!((opened.state, opened.length), (DONE, 3));
        assert_eq!(open(Some(b"SET KLINGON\n"), Some(dic)).state, REFUSED);
        assert_eq!(open(None, Some(dic)).state, REFUSED);

        let ids = [opened.id];
        let latin = [script_code(Script::Latin)];
        let text = units("hello worlds wrold world-wrold привет");
        let found = read(misspellings(given(&Given {
            dictionaries: &ids,
            scripts: &latin,
            served: 0,
            text: &text,
        })));
        assert_eq!(found.checked, (0, text.len()));
        assert_eq!(found.ranges, [(13, 18), (25, 30)]);
        assert!(found.words.is_empty());
        assert_eq!(found.present, 0b101);
        let listed = read(misspellings(given(&Given { dictionaries: &[], scripts: &[], served: 0, text: &text })));
        assert_eq!(listed.words.len(), 5);
        assert_eq!(listed.words[4], (31, 37, 2, 2, "привет".into()));
        assert!(found.asked.is_empty() && found.typed.is_none() && found.finished.is_none());

        let refuses = |reading: Reading<'_>| assert_eq!(misspellings(reading).state, REFUSED);
        let base = Given { dictionaries: &ids, scripts: &latin, served: 0, text: &text };
        refuses(Reading { scripts: Some(&[99]), ..given(&base) });
        refuses(Reading { scripts: Some(&[]), ..given(&base) });
        refuses(Reading { dictionaries: Some(&[999_999]), ..given(&base) });
        refuses(Reading { text: None, ..given(&base) });
        refuses(Reading { ignored: Some(&[5]), ..given(&base) });
        refuses(Reading { learned: Some(&[5, 0, 1]), ..given(&base) });
        refuses(Reading { refused: None, ..given(&base) });

        let sug = take_bytes(suggestions(opened.id, Some(&units("wrold")), 4));
        let len = u32::from_le_bytes([sug[0], sug[1], sug[2], sug[3]]) as usize;
        assert_eq!(std::str::from_utf8(&sug[4..4 + len]).unwrap(), "world");
        assert!(take_bytes(suggestions(opened.id, Some(&[]), 4)).is_empty());
        assert_eq!(
            suggestions(999_999, Some(&units("wrold")), 4).state,
            REFUSED
        );

        assert!(free(opened.id));

        let mut at_limit = vec![b' '; Dictionary::LARGEST_WORD_FILE];
        at_limit[..7].copy_from_slice(b"1\nhello");
        let big = open(Some(aff), Some(&at_limit));
        assert_eq!((big.state, big.length), (DONE, 1));
        let hello = units("hello wrold");
        let checked = read(misspellings(given(&Given {
            dictionaries: &[big.id],
            scripts: &latin,
            served: 0,
            text: &hello,
        })));
        assert_eq!(checked.ranges, [(6, 11)]);
        assert!(free(big.id));
        at_limit.push(b' ');
        assert_eq!(open(Some(aff), Some(&at_limit)).state, REFUSED);
    }

    #[test]
    fn dots_follow_any_dictionary_of_the_same_script() {
        let plain = opened(b"SET UTF-8\n", b"1\npel\n");
        let ca = opened("SET UTF-8\nTRY ·\n".as_bytes(), "1\npel·lícula\n".as_bytes());
        assert!(find::<Dictionary>(ca.id).unwrap().uses_middle_dot());
        assert!(!find::<Dictionary>(plain.id).unwrap().uses_middle_dot());
        let text = units("pel·lícula xpel·licula2 pel·licula-pelk");
        let ids = [plain.id, ca.id];
        let check = |other| {
            let scripts = [0, script_code(other)];
            read(misspellings(given(&Given {
                dictionaries: &ids,
                scripts: &scripts,
                served: 0,
                text: &text,
            })))
            .ranges
        };
        assert_eq!(check(Script::Hebrew), [(4, 10), (11, 15), (28, 34), (35, 39)]);
        assert_eq!(check(Script::Latin), [(11, 22), (24, 34), (35, 39)]);
        assert!(free(plain.id) && free(ca.id));
    }

    #[test]
    fn listed_served_and_typed_words_of_a_part_of_a_text() {
        let words = opened(b"SET UTF-8\n", b"2\nhello\nthe\n");
        let ids = [words.id];
        let latin = [script_code(Script::Latin)];
        let text = units("Teh loomy wrold, привет мри hello ");
        let base = Given {
            dictionaries: &ids,
            scripts: &latin,
            served: 1 << script_code(Script::Cyrillic),
            text: &text,
        };
        let found = read(misspellings(given(&base)));
        assert_eq!(found.ranges, [(0, 3), (4, 9), (10, 15)]);
        assert_eq!(found.asked, [(2, "привет".into()), (2, "мри".into())]);
        let bare = Given { dictionaries: &[], scripts: &[], served: 0, text: &text };
        let listed = read(misspellings(given(&bare)));
        assert_eq!(listed.words[0], (0, 3, 0, 1, "Teh".into()));
        assert_eq!(found.finished, None);
        let ended = read(misspellings(at_end(&base)));
        assert_eq!(ended.finished, Some((false, (28, 33, 0, 2, "hello".into()))));
        assert!(ended.ranges.is_empty() && ended.words.is_empty());

        let (ignored, learned, refused) = (stamped(&["loomy"]), stamped(&["teh", "мри"]), stamped(&["привет", "мри"]));
        let filtered = read(misspellings(Reading {
            ignored: Some(&ignored),
            learned: Some(&learned),
            refused: Some(&refused),
            ..given(&base)
        }));
        assert_eq!(filtered.ranges, [(10, 15), (17, 23)]);
        assert_eq!(filtered.asked, [(2, "привет".into())]);
        let relearned = stamped(&["loomy"]);
        let again = read(misspellings(Reading { learned: Some(&relearned), ..given(&base) }));
        assert_eq!(again.ranges, [(0, 3), (10, 15)]);

        let typed = read(misspellings(Reading { caret: 20, ..given(&base) }));
        assert_eq!((typed.typed, typed.ranges.len()), (Some((listed.words[3].0, listed.words[3].1)), 3));
        assert_eq!(typed.asked, [(2, "мри".into())]);

        let part = read(misspellings(Reading { start: 6, end: 6, ..given(&base) }));
        assert_eq!((part.checked, part.ranges), ((4, 9), vec![(4, 9)]));
        let cut = read(misspellings(Reading { most: 5, ..given(&base) }));
        let few = read(misspellings(Reading { most: 5, ..given(&bare) }));
        assert_eq!((cut.checked, few.words.len()), ((0, 9), 2));
        let one = read(misspellings(Reading { longest_ns: 0, ..given(&base) }));
        assert_eq!(one.checked.0, 0);
        assert!(one.checked.1 == 3 || one.checked.1 == text.len());
        assert_eq!(listed.words.len(), 6);

        let names = units("One. Wrold ");
        let finished = read(misspellings(at_end(&Given { dictionaries: &[], scripts: &[], served: 0, text: &names })));
        assert_eq!(finished.finished, Some((true, (5, 10, 0, 1, "Wrold".into()))));
        assert!(free(words.id));
    }

    #[test]
    fn choice_round_trip() {
        let picked = take_bytes(choice(
            Some(&units("teh")),
            Some(&pack(&["tech", "the", "eh"])),
        ));
        assert_eq!(std::str::from_utf8(&picked).unwrap(), "the");
        assert!(take_bytes(choice(Some(&units("teh")), Some(&pack(&[])))).is_empty());
        assert_eq!(choice(Some(&units("teh")), Some(&[3])).state, REFUSED);
    }
}
