use super::*;

pub(super) fn string(value: &str) -> Vec<u8> {
    [vec![5], (value.len() as u32).to_le_bytes().to_vec(), value.as_bytes().to_vec()].concat()
}
pub(super) fn real(value: f64) -> Vec<u8> { [vec![4], value.to_le_bytes().to_vec()].concat() }
pub(super) fn flag(value: bool) -> Vec<u8> { vec![if value { 2 } else { 1 }] }

extern "C" fn measure(_: u64, kind: u32, request: u64, _: usize) {
    if !matches!(kind, 0 | 1 | 6 | 10 | 27) { return }
    let reply = packed(&[int(40), int(16)]);
    let _ = loom_page_answer(request, reply.as_ptr(), reply.len());
}

pub(super) struct Page(pub(super) u64, i64);

pub(super) const LAYERS: i64 = 0;
pub(super) const FRAMES: i64 = 4096;

impl Page {
    pub(super) fn open(source: &str, flags: i64) -> Self {
        let doc = crate::page::motion_tests::test_document(source);
        let config = packed(&[Self::surface(flags), list(&[]), list(&[]), vec![7, 0, 0, 0, 0], vec![0]]);
        let page = loom_page_open_hosted(doc.as_ptr(), doc.len(), 2, config.as_ptr(), config.len(), 1, Some(measure));
        assert_eq!(page.state, DONE);
        Self(page.id, flags)
    }
    fn surface(flags: i64) -> Vec<u8> {
        list(&[int(300), int(480), real(0.1), int(1), int(1), int(flags), vec![0], int(1)])
    }
    pub(super) fn send(&self, editor: Option<&[u8]>, event: &[Vec<u8>]) -> Option<Vec<u8>> {
        let mut place = vec![int(0), int(0), int(0), flag(true)];
        place.extend(editor.map(<[u8]>::to_vec));
        let input = packed(&[Self::surface(self.1), list(&[]), list(&place), list(&[list(event)])]);
        let result = loom_page_input(self.0, input.as_ptr(), input.len());
        (result.state == DONE).then(|| read(result))
    }
    pub(super) fn ask(&self, question: &[Vec<u8>]) -> Option<Vec<u8>> {
        let input = packed(question);
        let result = loom_page_observe(self.0, input.as_ptr(), input.len());
        (result.state == DONE).then(|| read(result))
    }
    pub(super) fn focus(&self, name: &str) -> Vec<u8> {
        assert_eq!(self.send(None, &[int(16), string(name), int(0)]).unwrap()[4] & 1, 1);
        let editor = self.ask(&[string("editing")]).unwrap();
        let number = |at: usize| u64::from_le_bytes(editor[at..at + 8].try_into().unwrap()) as i64;
        list(&[int(self.0 as i64), int(number(12)), int(number(0))])
    }
    pub(super) fn command(&self, editor: &[u8], name: &str) -> Option<Option<String>> {
        let answer = self.send(Some(editor), &[int(11), string(""), string(name), int(0)])?;
        Some((answer[4] & 2 != 0).then(|| {
            let length = u32::from_le_bytes(answer[5..9].try_into().unwrap()) as usize;
            String::from_utf8(answer[9..9 + length].to_vec()).unwrap()
        }))
    }
    pub(super) fn paste(&self, editor: &[u8], text: &str) -> Option<Vec<u8>> { self.send(Some(editor), &[int(13), string(text)]) }
    pub(super) fn allows(&self, editor: &[u8], name: &str) -> bool {
        self.ask(&[string("editing"), editor.to_vec(), string(name)]).unwrap() == [1]
    }
    pub(super) fn set(&self, slot: i64, value: Vec<u8>) {
        for command in [vec![string("send"), real(0.1), list(&[int(0), int(slot), value]), flag(false)], vec![string("render"), Self::surface(self.1), list(&[])]] {
            let command = [b"LPS1".to_vec(), packed(&command)].concat();
            let answer = loom_page_advance(self.0, command.as_ptr(), command.len());
            assert_eq!(answer.state, DONE);
            assert!(loom_bridge_free(answer.id));
        }
    }
    pub(super) fn log(&self) -> String {
        crate::with_page_snapshot(self.0, |s| s.session.values().text(s.session.state()[0]).unwrap()).unwrap()
    }
}

impl Drop for Page {
    fn drop(&mut self) { assert!(loom_bridge_free(self.0)); }
}

const FIELD: &str = r#"state log = ""
state text = "12345"
state marks = [1, 3]
state locked = false
state shown = true
state busy = false
VStack {
    if shown { VStack { KeyEntry(text: text, selection: marks).id("one").disabled(locked).frame(width: 100, height: 20)
        .onChange { log = log + newValue.kind + ":" + (newValue.name ?? newValue.text ?? newValue.focused ?? "") + " " }.onTap { log = log + "submit " } }.busy(busy) }
}"#;

fn copied(text: &str) -> Option<Option<String>> { Some(Some(text.to_owned())) }

#[test]
fn copy_and_cut_return_the_selection_and_paste_is_reported_whole() {
    let page = Page::open(FIELD, LAYERS);
    let field = page.focus("one");
    assert_eq!(page.command(&field, "copy:"), copied("23"));
    assert_eq!(page.log(), "focus:true ");
    page.paste(&field, "7\n25").unwrap();
    assert_eq!(page.command(&field, "cut:"), copied("23"));
    page.paste(&field, "").unwrap();
    assert_eq!(page.log(), "focus:true paste:7\n25 command:cut paste: ");
}

#[test]
fn a_field_that_may_not_copy_returns_no_text() {
    let page = Page::open(&FIELD.replace("[1, 3]", "[2, 2]"), LAYERS);
    let field = page.focus("one");
    for command in ["copy:", "cut:"] {
        assert!(!page.allows(&field, command));
        assert_eq!(page.command(&field, command), Some(None), "{command}");
    }
    assert_eq!(page.log(), "focus:true ");
    let page = Page::open(FIELD, LAYERS);
    let field = page.focus("one");
    for (slot, name) in [(3, "locked"), (5, "busy")] {
        page.set(slot, flag(true));
        let answer = page.send(Some(&field), &[int(11), string(""), string("cut:"), int(0)]).unwrap();
        assert!(!answer.windows(2).any(|part| part == b"23"), "{name}");
        page.set(slot, flag(false));
    }
}

#[test]
fn a_locked_or_busy_field_is_only_copied() {
    let page = Page::open(FIELD, LAYERS);
    let field = page.focus("one");
    for command in ["copy:", "cut:", "paste:", "selectAll:", "undo:"] { assert!(page.allows(&field, command), "{command}"); }
    for command in ["moveLeft:", "deleteBackward:", "insertNewline:", "selectAll:", "noop:"] { assert_eq!(page.command(&field, command), Some(None), "{command}"); }
    page.send(Some(&field), &[int(12), string("8")]).unwrap();
    assert_eq!(page.log(), "focus:true command:left command:deleteBackward submit command:selectAll insert:8 ");
    for (slot, name) in [(3, "locked"), (5, "busy")] {
        page.set(slot, flag(true));
        for (command, allowed) in [("copy:", true), ("cut:", false), ("paste:", false), ("selectAll:", false), ("undo:", true)] {
            assert_eq!(page.allows(&field, command), allowed, "{name} {command}");
        }
        let before = page.log();
        for command in ["cut:", "selectAll:", "insertNewline:"] { assert_eq!(page.command(&field, command), Some(None), "{name} {command}"); }
        page.paste(&field, "7").unwrap();
        assert_eq!(page.log(), before, "{name}");
        assert_eq!(page.command(&field, "copy:"), copied("23"), "{name}");
        page.set(slot, flag(false));
    }
}

#[test]
fn a_field_that_left_the_page_gives_no_text_and_takes_none() {
    let page = Page::open(FIELD, LAYERS);
    let field = page.focus("one");
    page.set(4, flag(false));
    let before = page.log();
    for command in ["copy:", "cut:"] { assert_eq!(page.command(&field, command), None, "{command}"); }
    assert_eq!((page.paste(&field, "7"), page.ask(&[string("editing"), field, string("paste:")])), (None, None));
    assert_eq!(page.log(), before);
}

#[test]
fn a_locked_field_takes_the_focus_of_the_mac_and_is_copied() {
    for (flags, focuses) in [(FRAMES, false), (LAYERS, IS_MAC)] {
        let page = Page::open(FIELD, flags);
        let identity = u64::from_le_bytes({ page.focus("one"); page.ask(&[string("editing")]).unwrap()[12..20].try_into().unwrap() }) as i64;
        page.send(None, &[int(16), int(-1)]).unwrap();
        page.set(3, flag(true));
        for (target, takes) in [(string("one"), false), (int(identity), focuses)] {
            assert_eq!(page.send(None, &[int(16), target, int(0)]).unwrap()[4] & 1 != 0, takes, "{flags}");
        }
    }
}

#[test]
fn text_the_page_clears_is_gone_for_the_next_copy() {
    let page = Page::open(FIELD, LAYERS);
    let field = page.focus("one");
    page.set(1, string("987"));
    assert_eq!(page.command(&field, "copy:"), copied("87"));
    page.set(1, string(""));
    assert!(!page.allows(&field, "copy:"));
    for command in ["copy:", "cut:"] { assert_eq!(page.command(&field, command), Some(None), "{command}"); }
}

#[test]
fn a_closed_page_gives_no_text_and_takes_none() {
    let page = Page::open(FIELD, LAYERS);
    let field = page.focus("one");
    let id = page.0;
    drop(page);
    let closed = std::mem::ManuallyDrop::new(Page(id, LAYERS));
    for command in ["copy:", "cut:"] { assert_eq!(closed.command(&field, command), None, "{command}"); }
    assert_eq!(closed.paste(&field, "7"), None);
}

#[test]
fn a_field_without_focus_gives_no_text_until_it_is_focused_again() {
    let page = Page::open(FIELD, LAYERS);
    let field = page.focus("one");
    page.send(Some(&field), &[int(16), int(-1)]).unwrap();
    for command in ["copy:", "cut:"] { assert_eq!(page.command(&field, command), None, "{command}"); }
    assert_eq!(page.paste(&field, "7"), None);
    assert_eq!(page.log(), "focus:true focus:false ");
    let again = page.focus("one");
    assert_ne!(again, field);
    assert_eq!(page.command(&again, "copy:"), copied("23"));
}

pub(super) const IS_MAC: bool = cfg!(target_os = "macos");

#[test]
fn a_field_nobody_listens_to_taps_the_box_around_it_only_on_the_mac() {
    let source = r#"state log = ""
VStack { VStack { KeyEntry(text: "12", selection: [2, 2]).frame(width: 100, height: 30).id("one") }.padding(20).onTap { log = log + "box " } }.onTap { log = log + "outer " }"#;
    for (flags, log) in [(FRAMES, ""), (LAYERS, if IS_MAC { "box box " } else { "" })] {
        let page = Page::open(source, flags);
        let field = page.focus("one");
        page.send(Some(&field), &[int(12), string("3")]).unwrap();
        assert_eq!(page.log(), log, "{flags}");
    }
}

#[test]
fn only_a_key_entry_on_the_mac_keeps_its_focus_while_it_is_hidden() {
    let source = r#"state away = false
state name = ""
VStack { VStack { KeyEntry(text: "12", selection: [2, 2]).frame(width: 100, height: 30).id("one"); TextField("Name", text: $name).id("name") }.hidden(away) }"#;
    for flags in [FRAMES, LAYERS] {
        for (name, keeps) in [("one", IS_MAC && flags == LAYERS), ("name", false)] {
            let page = Page::open(source, flags);
            let field = page.focus(name);
            page.set(0, flag(true));
            assert_eq!(page.ask(&[string("editing"), field, string("owner")]).is_some(), keeps, "{name} {flags}");
        }
    }
}
