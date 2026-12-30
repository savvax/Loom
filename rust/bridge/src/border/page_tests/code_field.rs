use super::{key_entry::*, *};

const EMPTY: u8 = u8::MAX;

fn source(field: &str) -> String {
    format!(r#"state log = ""
state code = ""
state locked = false
state busy = false
state shown = true
state fails = false
state shuts = 0
VStack {{
    if shown {{ VStack {{ CodeField(count: 4{field}.disabled(locked).id("code")
        .onChange {{ log = log + newValue.kind + " "; if fails {{ code = "" }}; if shuts == 2 {{ locked = true }}; if shuts == 3 {{ busy = true }}; if shuts == 4 {{ shown = false }} }}.onTap {{ log = log + "submit " }} }}.busy(busy) }}
}}"#)
}

const BOUND: &str = ", code: $code)";
const SECRET: &str = ").secretField(\"pin\")";
const LOOSE: &str = ")";

struct Field {
    page: Page,
    editor: Vec<u8>,
    id: i64,
}

impl Field {
    fn open(field: &str, flags: i64) -> Self {
        let page = Page::open(&source(field), flags);
        let editor = page.focus("code");
        let id = i64::from_le_bytes(page.ask(&[string("editing")]).unwrap()[12..20].try_into().unwrap());
        Self { page, editor, id }
    }
    fn send(&self, event: &[Vec<u8>]) -> Vec<u8> { self.page.send(Some(&self.editor), event).unwrap() }
    fn type_digits(&self, digits: &str) {
        for digit in digits.chars() { self.send(&[int(12), string(&digit.to_string())]); }
    }
    fn press(&self, code: i64) -> Vec<u8> { self.send(&[int(11), int(code), vec![0], int(0)]) }
    fn state(&self) -> Option<(Vec<u8>, Option<u8>, bool)> {
        let state = self.page.ask(&[string("codeField"), int(self.id)])?;
        assert_eq!(&state[..4], &4u32.to_le_bytes());
        Some((state[4..8].to_vec(), Some(state[8]).filter(|&cell| cell != EMPTY), state[9] != EMPTY))
    }
    fn cells(&self) -> Vec<u8> { self.state().unwrap().0 }
    fn focused(&self) -> Option<u8> { self.state().unwrap().1 }
    fn secret(&self) -> Option<String> {
        let text = self.page.ask(&[string("secretField"), string("pin")])?;
        Some(String::from_utf8(text[4..].to_vec()).unwrap())
    }
    fn select(&self, cell: i64) { self.send(&[int(18), int(cell), int(cell + 1)]); }
}

const BLANK: [u8; 4] = [EMPTY; 4];

#[cfg(target_os = "macos")]
#[test]
fn digits_fill_the_cells_and_the_last_one_submits() {
    for field in [BOUND, SECRET] {
        let field = Field::open(field, LAYERS);
        assert_eq!(field.state(), Some((BLANK.to_vec(), Some(0), false)));
        field.type_digits("12");
        assert_eq!(field.state(), Some((vec![1, 2, EMPTY, EMPTY], Some(2), false)));
        field.press(51);
        assert_eq!((field.cells(), field.focused()), (vec![1, 2, EMPTY, EMPTY], Some(1)));
        field.select(3);
        field.type_digits("4");
        assert_eq!((field.cells(), field.focused()), (vec![1, 2, EMPTY, 4], Some(2)));
        field.type_digits("3");
        field.select(3);
        field.type_digits("5");
        assert_eq!(field.cells(), [1, 2, 3, 5]);
        assert_eq!(field.page.log(), "type type type type type ");
    }
}

fn sent(answer: &[u8]) -> Vec<String> {
    let found = answer.windows(4).filter(|part| part.iter().all(u8::is_ascii_digit));
    found.map(|part| String::from_utf8(part.to_vec()).unwrap()).collect()
}

#[cfg(target_os = "macos")]
#[test]
fn a_finished_code_is_handed_to_the_host_once_and_a_secret_enters_no_state() {
    for (kind, is_secret) in [(BOUND, false), (SECRET, true)] {
        let field = Field::open(kind, LAYERS);
        field.type_digits("123");
        assert_eq!(sent(&field.send(&[int(12), string("4")])), ["1234"]);
        for (text, codes) in [("12", vec![]), ("12345", vec![]), ("9876", vec!["9876"])] {
            assert_eq!(sent(&field.send(&[int(13), string(text)])), codes);
        }
        assert_eq!(sent(&field.press(36)), ["9876"]);
        assert_eq!(field.page.log(), "type type type type paste ");
        let state = crate::with_page_snapshot(field.page.0, |s| {
            s.session.state().iter().filter_map(|&value| s.session.values().text(value).ok()).collect::<Vec<_>>().join("|")
        }).unwrap();
        assert_eq!(["1234", "9876"].map(|code| state.contains(code)), [false, !is_secret]);
    }
    let desktop = Page::open(&source(SECRET), FRAMES);
    let editor = desktop.focus("code");
    desktop.paste(&editor, "1234").unwrap();
    assert_eq!(desktop.log(), "paste submit ");
}

#[cfg(target_os = "macos")]
#[test]
fn a_finished_code_is_sent_even_when_its_change_shuts_the_field() {
    for kind in [BOUND, SECRET] {
        for slot in [2, 3, 4] {
            for pastes in [false, true] {
                let field = Field::open(kind, LAYERS);
                field.type_digits(if pastes { "" } else { "123" });
                field.page.set(6, int(slot));
                let event = if pastes { [int(13), string("1234")] } else { [int(12), string("4")] };
                assert_eq!(sent(&field.send(&event)), ["1234"], "{kind} {slot} {pastes}");
            }
        }
    }
}

#[test]
fn only_a_page_drawn_by_the_mac_tells_its_cells() {
    for (flags, tells) in [(FRAMES, false), (LAYERS, IS_MAC)] {
        let field = Field::open(BOUND, flags);
        assert_eq!(field.state().is_some(), tells);
        field.type_digits("1");
        field.select(3);
        assert_eq!(field.page.ask(&[string("forgetCode"), int(field.id)]).unwrap(), [u8::from(tells)]);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_paste_needs_one_digit_for_every_cell() {
    let field = Field::open(BOUND, LAYERS);
    for text in ["", "12", "12345", "abcd"] {
        field.send(&[int(13), string(text)]);
        assert_eq!((field.cells(), field.page.log()), (BLANK.to_vec(), String::new()), "{text}");
    }
    for slot in [2, 3] {
        field.page.set(slot, flag(true));
        field.send(&[int(13), string("1234")]);
        assert_eq!(field.cells(), BLANK);
        field.page.set(slot, flag(false));
    }
    field.send(&[int(13), string("1234")]);
    assert_eq!((field.cells(), field.focused(), field.page.log()), (vec![1, 2, 3, 4], Some(3), "paste ".to_owned()));
}

#[cfg(target_os = "macos")]
#[test]
fn a_wrong_code_that_the_page_clears_is_gone() {
    let field = Field::open(BOUND, LAYERS);
    field.type_digits("123");
    field.page.set(5, flag(true));
    field.type_digits("4");
    assert_eq!((field.cells(), field.focused()), (BLANK.to_vec(), Some(0)));
    field.page.set(5, flag(false));
    field.type_digits("12");
    field.page.set(1, string(""));
    assert_eq!((field.cells(), field.focused()), (BLANK.to_vec(), Some(0)));
}

#[cfg(target_os = "macos")]
#[test]
fn a_wrong_secret_that_the_host_clears_is_gone() {
    for has_focus in [true, false] {
        let field = Field::open(SECRET, LAYERS);
        field.type_digits("1234");
        if !has_focus { field.send(&[int(16), int(-1)]); }
        assert_eq!(field.secret().as_deref(), Some("1234"));
        assert_eq!(field.page.ask(&[string("secretField"), string("pin"), string("")]).unwrap(), [1]);
        assert_eq!((field.secret().as_deref(), field.cells(), field.focused()), (Some(""), BLANK.to_vec(), has_focus.then_some(0)));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_locked_or_busy_field_keeps_its_digits_and_takes_none() {
    for (kind, secret) in [(BOUND, None), (SECRET, Some("12"))] {
        let field = Field::open(kind, LAYERS);
        field.type_digits("12");
        for slot in [2, 3] {
            field.page.set(slot, flag(true));
            field.type_digits("3");
            assert_eq!((field.cells(), field.focused()), (vec![1, 2, EMPTY, EMPTY], Some(2)));
            assert_eq!(field.secret().as_deref(), secret);
            field.page.set(slot, flag(false));
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_field_that_loses_the_focus_keeps_its_digits_but_takes_no_more() {
    for kind in [BOUND, SECRET] {
        let field = Field::open(kind, LAYERS);
        field.type_digits("12");
        field.send(&[int(16), int(-1)]);
        assert_eq!((field.cells(), field.focused()), (vec![1, 2, EMPTY, EMPTY], None));
        assert_eq!(field.page.send(Some(&field.editor), &[int(12), string("3")]), None);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_removed_or_forgotten_secret_is_gone_when_the_field_comes_back() {
    let field = Field::open(SECRET, LAYERS);
    field.type_digits("12");
    assert_eq!(field.page.ask(&[string("forgetCode"), int(field.id)]).unwrap(), [1]);
    assert_eq!((field.secret().as_deref(), field.cells()), (Some(""), BLANK.to_vec()));
    assert_eq!(field.focused(), Some(0));
    field.type_digits("34");
    field.page.set(4, flag(false));
    assert_eq!((field.secret(), field.state()), (None, None));
    assert_eq!(field.page.send(Some(&field.editor), &[int(12), string("5")]), None);
    field.page.set(4, flag(true));
    assert_eq!(field.secret().as_deref(), Some(""));
}

#[test]
fn a_closed_page_tells_no_code() {
    let field = Field::open(SECRET, LAYERS);
    field.type_digits("1234");
    let id = field.page.0;
    let Field { page, editor, id: field } = field;
    drop(page);
    let ask = |question: &[Vec<u8>]| {
        let input = packed(question);
        loom_page_observe(id, input.as_ptr(), input.len()).state
    };
    assert_ne!(ask(&[string("secretField"), string("pin")]), DONE);
    assert_ne!(ask(&[string("codeField"), int(field)]), DONE);
    let input = packed(&[list(&[]), list(&[]), list(&[int(0), int(0), int(0), flag(true), editor]), list(&[list(&[int(12), string("5")])])]);
    assert_ne!(loom_page_input(id, input.as_ptr(), input.len()).state, DONE);
}

#[cfg(target_os = "macos")]
#[test]
fn a_field_without_a_code_of_its_own_forgets_its_digits_with_the_next_update_of_the_host() {
    let field = Field::open(LOOSE, LAYERS);
    field.type_digits("123");
    assert_eq!(sent(&field.send(&[int(12), string("4")])), ["1234"]);
    assert_eq!(field.cells(), [1, 2, 3, 4]);
    assert_eq!(field.page.ask(&[string("forgetCode"), int(field.id)]).unwrap(), [1]);
    assert_eq!((field.cells(), field.focused()), (BLANK.to_vec(), Some(0)));
    field.type_digits("5");
    field.page.set(4, flag(false));
    field.page.set(4, flag(true));
    let editor = field.page.focus("code");
    let id = i64::from_le_bytes(field.page.ask(&[string("editing")]).unwrap()[12..20].try_into().unwrap());
    assert_eq!(Field { page: field.page, editor, id }.cells(), BLANK);
}

#[cfg(target_os = "macos")]
#[test]
fn a_refused_key_and_an_unfinished_code_shake_a_cell_but_only_the_key_beeps() {
    let field = Field::open(BOUND, LAYERS);
    field.type_digits("1");
    let answer = field.send(&[int(11), string(""), vec![0], int(0)]);
    assert_eq!((answer[4] & 64, field.state().unwrap().2), (64, true));
    let field = Field::open(BOUND, LAYERS);
    field.type_digits("1");
    field.select(3);
    let answer = field.press(36);
    assert_eq!((answer[4] & 64, field.state()), (0, Some((vec![1, EMPTY, EMPTY, EMPTY], Some(1), true))));
    assert_eq!(field.page.log(), "type ");
}

#[cfg(target_os = "macos")]
#[test]
fn tab_from_the_last_cell_submits_a_full_code_even_while_busy() {
    let field = Field::open(BOUND, LAYERS);
    field.send(&[int(13), string("1234")]);
    field.page.set(3, flag(true));
    assert_eq!(sent(&field.press(48)), ["1234"]);
    assert_eq!((field.cells(), field.focused()), (vec![1, 2, 3, 4], Some(0)));
}
