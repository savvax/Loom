#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Host, Screen, at};
use loom_runtime::{
    access::Told,
    controls::{
        batch::Input as Touch,
        focus::Ring,
        input_keys::{System, code},
        typing::{Rows, Segmented, Typed},
    },
    layout::{box_model::Size, tree::Kind},
    model::Frame,
    page::Surface,
    session::{Event, Input},
};

const ID_KEY: u16 = 48;
const SLOP: f64 = 3.;

fn letters(text: &str) -> Vec<usize> {
    text.char_indices().map(|(at, letter)| at + letter.len_utf8()).collect()
}

struct FocusScreen {
    screen: Screen,
}

impl FocusScreen {
    fn open(source: &str, right_to_left: bool) -> Self {
        let surface = Surface {
            viewport: Size { width: 200., height: 100. },
            right_to_left,
            accessibility: true,
            renders_frames: true,
            ..Surface::default()
        };
        let mut screen = Screen::open(source, surface);
        screen.take();
        Self { screen }
    }

    fn focused_instance(&mut self) -> Option<u32> {
        let id = self.screen.page.focused_identity()?;
        self.screen
            .page
            .session()
            .instances()
            .iter()
            .position(|node| node.identity == id)
            .map(|i| i as u32)
    }

    fn is_input(&self, instance: u32) -> bool {
        let code = self.screen.page.session().instances()[instance as usize].kind;
        Kind::from_code(code).is_some_and(Kind::is_input)
    }

    fn editing(&mut self) -> bool {
        self.focused_instance().is_some_and(|at| self.is_input(at))
    }

    fn focused_control(&mut self) -> Option<u32> {
        self.focused_instance().filter(|&at| !self.is_input(at))
    }

    fn focused_id(&mut self) -> Option<String> {
        let at = self.focused_control()?;
        let snap = self.screen.page.snapshot().unwrap();
        let props = snap.session.instances()[at as usize]
            .properties
            .slice(snap.session.properties())
            .unwrap();
        props
            .iter()
            .rev()
            .find(|p| p.key == ID_KEY && p.action.is_none())
            .map(|p| snap.session.values().text(p.value).unwrap())
    }

    fn focus_ring(&mut self) -> Option<Ring> {
        let at = self.focused_control()?;
        self.screen.page.tab_ring(at, None)
    }

    fn type_input(&mut self, input: Typed<'_>) -> bool {
        let rules = Segmented { clusters: letters, words: letters };
        self.screen.surface.now = self.screen.now;
        let out = self
            .screen
            .page
            .type_into(input, &rules, &Rows::default(), System::Mac, self.screen.surface, &mut Host)
            .unwrap();
        self.screen.hear();
        out.handled
    }

    fn enter_text(&mut self, text: &str) {
        let _ = self.type_input(Typed::Text(text));
    }

    fn press(&mut self, keys: &[&str]) -> Vec<String> {
        self.screen.take();
        for &raw in keys {
            let (shift, name) = match raw.strip_prefix("shift+") {
                Some(rest) => (true, rest),
                None => (false, raw),
            };
            if name == "tab" {
                self.screen.input(&[Touch::Traverse { forward: !shift }, Touch::RevealFocus]);
            } else if self.editing() {
                let flags = if shift { 1 } else { 0 };
                let letter = (name.len() == 1).then_some(name);
                let _ = self.type_input(Typed::Key {
                    code: code(name).unwrap_or(0),
                    letter,
                    flags,
                });
            } else {
                let takes = self
                    .focused_control()
                    .and_then(|at| self.screen.page.focus_takes_key(at, name))
                    == Some(true);
                let taken = if shift {
                    self.screen.input(&[Touch::HoldShift, Touch::Key(name)])
                } else {
                    self.screen.input(&[Touch::Key(name)])
                };
                if !takes && !taken {
                    let doc = match name {
                        "enter" => "return",
                        other => other,
                    };
                    self.screen.surface.now = self.screen.now;
                    self.screen
                        .page
                        .step(&[Event::Handler("key", &[Input::Text(doc)])], &[], self.screen.surface, &mut Host)
                        .unwrap();
                    self.screen.hear();
                }
            }
            self.screen.frame();
        }
        self.screen.take()
    }

    fn click(&mut self, x: f64, y: f64) {
        let point = at(x, y);
        self.screen.input(&[Touch::Hover { point, leave_local: None, content_changed: false }]);
        self.screen.input(&[
            Touch::DragBegin { point },
            Touch::PressHandlerBegin { point, replacing: true },
            Touch::ClickPress { point, clicks: 1 },
        ]);
        self.screen.input(&[
            Touch::DragEnd { point, threshold: SLOP, modifiers: 0 },
            Touch::PressHandlerEnd { point: Some(point) },
            Touch::Release { point, window_local: None, cancelled: false },
        ]);
    }

    fn scroll_offset_y(&self) -> f64 {
        let snap = self.screen.page.snapshot().unwrap();
        let tree = &snap.layout.layout.tree;
        for e in 0..tree.nodes.len() as u32 {
            if tree.n(e).kind == Kind::Scroll {
                return tree.offset(e).y;
            }
        }
        -1.
    }

    fn told(&mut self) -> Vec<Told> {
        let area = Frame { width: 200., height: 100., ..Frame::default() };
        self.screen.page.told(&Host, area, &mut Host).unwrap().unwrap()
    }
}

#[test]
fn tab_visits_controls_and_fields_in_document_order() {
    let mut screen = FocusScreen::open(
        r#"
        state on = false
        VStack(spacing: 0) {
            Button("One") { }.id("button")
            Text("Plain").id("plain")
            TextField("Name").id("field")
            HStack { Text("Row").onTap { }.id("inner") }.onTap { }.id("row")
            Text("Off").onTap { }.disabled(true).id("off")
            Text("Skipped").onTap { }.focusable(false).id("skipped")
            Text("Hidden").onTap { }.hidden(true).id("hidden")
            Toggle(isOn: $on).id("toggle")
        }
        "#,
        false,
    );
    let mut visited = Vec::new();
    for _ in 0..6 {
        screen.press(&["tab"]);
        let item = if screen.editing() {
            Some("field".to_string())
        } else {
            screen.focused_id()
        };
        visited.push(item);
    }
    assert_eq!(
        visited,
        ["button", "field", "row", "inner", "toggle", "button"]
            .map(|s| Some(s.to_string()))
            .to_vec()
    );
    screen.press(&["shift+tab"]);
    assert_eq!(screen.focused_id().as_deref(), Some("toggle"));
    screen.press(&["shift+tab", "shift+tab", "shift+tab"]);
    assert!(screen.editing());
    assert!(screen.focused_control().is_none());
}

#[test]
fn space_and_return_activate_the_focused_control() {
    let mut screen = FocusScreen::open(
        r#"
        state on = false
        VStack(spacing: 0) {
            Button("Save") { emit("save") }
            Toggle(isOn: $on).onChange { emit("switch", newValue) }
            Rect().frame(width: 40, height: 20).onTap { emit("tap", x, y, count(modifiers)) }
        }
        on key(name) { emit("key", name) }
        "#,
        false,
    );
    assert_eq!(screen.press(&["space"]), ["key space"]);
    assert_eq!(screen.press(&["tab", "space", "enter"]), ["save", "save"]);
    assert_eq!(screen.press(&["tab", "space", "space"]), ["switch true", "switch false"]);
    assert_eq!(screen.press(&["tab", "enter"]), ["tap 20 10 0"]);
    assert_eq!(screen.press(&["escape"]), Vec::<String>::new());
    assert!(screen.focused_control().is_none());
    assert_eq!(screen.press(&["escape", "enter"]), ["key escape", "key return"]);
}

#[test]
fn a_button_that_fades_away_returns_the_keys_to_the_document() {
    for opacity in ["button", "parent"] {
        let mut screen = FocusScreen::open(
            r#"
            state button = 1
            state parent = 1
            VStack { Button("Save") { emit("save") }.opacity(button) }.opacity(parent)
            on key(name) { emit("key", name) }
            "#,
            false,
        );
        screen.press(&["tab"]);
        screen.screen.set(opacity, Input::Double(0.001));
        assert_eq!(screen.press(&["space"]), ["save"]);
        screen.screen.set(opacity, Input::Int(0));
        assert_eq!(screen.press(&["space", "enter"]), ["key space", "key return"], "{opacity}");
        assert!(screen.focused_control().is_none());
        screen.screen.set(opacity, Input::Int(1));
        assert_eq!(screen.press(&["space", "tab", "enter"]), ["key space", "save"]);
    }
}

#[test]
fn a_host_cannot_restore_focus_to_a_button_under_a_transparent_parent() {
    let mut screen = FocusScreen::open(
        r#"
        state fade = 1
        VStack {
            VStack { Button("Save") { emit("save") } }.opacity(fade)
            Button("Next") { emit("next") }
        }
        "#,
        false,
    );
    let at = screen.screen.page.tab_stop(None, true).unwrap().unwrap();
    let id = screen.screen.page.session().instances()[at as usize].identity;
    assert!(screen.screen.page.ring(Some(id)).unwrap());
    screen.screen.frame();
    assert_eq!(screen.screen.page.focus_takes_key(at, "space"), Some(true));
    screen.screen.set("fade", Input::Int(0));
    assert_eq!(screen.screen.page.focus_takes_key(at, "space"), None);
    assert!(!screen.screen.page.ring(Some(id)).unwrap());
    assert!(screen.focused_control().is_none());
    assert_eq!(screen.press(&["tab", "space"]), ["next"]);
}

#[test]
fn a_field_that_fades_out_with_its_parent_is_no_longer_edited() {
    let mut screen = FocusScreen::open(
        r#"
        state fade = 1
        VStack { TextField("Name") }.opacity(fade)
        "#,
        false,
    );
    let field = screen.screen.page.first_editor(None).unwrap().unwrap();
    screen.screen.input(&[Touch::Focus(Some(field))]);
    assert!(screen.editing());
    for value in [0, 1] {
        screen.screen.set("fade", Input::Int(value));
        assert!(!screen.editing());
        assert!(screen.screen.page.snapshot().unwrap().layout.active_field(field).is_none());
    }
}

#[test]
fn busy_and_disabled_controls_ignore_the_keyboard() {
    for modifier in ["busy", "disabled"] {
        let mut screen = FocusScreen::open(
            &format!(
                r#"
                state off = false
                Button("Save") {{ emit("save") }}.{modifier}(off)
                "#
            ),
            false,
        );
        assert_eq!(screen.press(&["tab", "space"]), ["save"]);
        screen.screen.set("off", Input::Bool(true));
        screen.screen.frame();
        assert_eq!(screen.press(&["space", "enter"]), Vec::<String>::new(), "{modifier}");
    }
}

#[test]
fn return_and_space_tap_the_focused_slider() {
    let sliders = [
        r#"Slider(value: $level, min: 0, max: 1)"#,
        r#"StepSlider(value: 1, steps: ["S", "M", "L"]).onChange { }"#,
    ];
    for slider in sliders {
        let mut screen = FocusScreen::open(
            &format!(r#"state level = 0.5\n{slider}.frame(width: 100, height: 40).onTap {{ emit("tap") }}"#).replace("\\n", "\n"),
            false,
        );
        assert_eq!(screen.press(&["tab"]), Vec::<String>::new(), "{slider}");
        assert_eq!(screen.press(&["enter", "space"]), ["tap", "tap"], "{slider}");
        let mut disabled = FocusScreen::open(
            &format!(r#"state level = 0.5\n{slider}.frame(width: 100, height: 40).onTap {{ emit("tap") }}.disabled(true)"#).replace("\\n", "\n"),
            false,
        );
        let taps: Vec<_> = disabled.press(&["tab", "enter"]).into_iter().filter(|e| e == "tap").collect();
        assert_eq!(taps, Vec::<String>::new(), "{slider}");
    }
}

#[test]
fn arrows_move_the_focused_slider() {
    let mut screen = FocusScreen::open(
        r#"
        state volume = 50
        state size = 1
        VStack(spacing: 0) {
            Slider(value: $volume, min: 0, max: 100).onChange { emit("volume", newValue) }
            StepSlider(value: size, steps: ["S", "M", "L"]).onChange { size = newValue; emit("size", newValue) }
        }
        on key(name) { emit("key", name) }
        "#,
        false,
    );
    assert_eq!(
        screen.press(&["tab", "right", "left", "left", "up"]),
        ["volume 55", "volume 50", "volume 45", "key up"]
    );
    assert_eq!(screen.press(&["tab", "right", "right", "left"]), ["size 2", "size 1"]);
}

#[test]
fn the_focus_ring_follows_the_control_and_stays_in_its_scroll_view() {
    let mut screen = FocusScreen::open(
        r#"
        ScrollView { VStack(spacing: 0) {
            Rect().frame(width: 100, height: 40).cornerRadius(6).onTap { }.id("first")
            Rect().frame(width: 100, height: 400)
            Rect().frame(width: 100, height: 40).onTap { }.id("last")
        } }.frame(width: 200, height: 100)
        "#,
        false,
    );
    assert!(screen.focus_ring().is_none());
    screen.press(&["tab"]);
    let first = screen.focus_ring().unwrap();
    assert_eq!(first.frame.height, 46.);
    assert_eq!(first.frame.width, 106.);
    assert_eq!(first.radius, 9.);
    screen.press(&["tab"]);
    assert_eq!(screen.focused_id().as_deref(), Some("last"));
    let last_ring = screen.focus_ring().unwrap();
    assert_eq!(last_ring.frame.y + last_ring.frame.height, 103.);
    screen.screen.scroll(at(50., 50.), 0., 300., false);
    assert!(screen.focus_ring().is_none());
    assert_eq!(screen.focused_id().as_deref(), Some("last"));
    let last = screen.screen.page.focused_identity().unwrap();
    assert!(screen.screen.page.ring(None).unwrap());
    assert!(screen.screen.page.ring(Some(last)).unwrap());
    screen.screen.input(&[Touch::RevealFocus]);
    assert_eq!(screen.focus_ring().unwrap().frame, last_ring.frame);
}

#[test]
fn a_click_and_a_removed_control_end_the_focus() {
    let mut screen = FocusScreen::open(
        r#"
        state shown = true
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 50).onTap { }
            if shown { Rect().frame(width: 200, height: 50).onTap { }.id("gone") }
        }
        "#,
        false,
    );
    screen.press(&["tab"]);
    assert!(screen.focused_control().is_some());
    screen.click(100., 25.);
    assert!(screen.focused_control().is_none());
    screen.press(&["tab", "tab"]);
    assert_eq!(screen.focused_id().as_deref(), Some("gone"));
    screen.screen.set("shown", Input::Bool(false));
    screen.screen.frame();
    assert!(screen.focused_control().is_none());
}

#[test]
fn tab_stays_on_the_selected_page() {
    let mut screen = FocusScreen::open(
        r#"
        state page = 0
        Pager(selection: $page) {
            Rect().fillWidth().fillHeight().onTap { }.id("first")
            Rect().fillWidth().fillHeight().onTap { }.id("second")
        }.frame(width: 200, height: 100)
        "#,
        false,
    );
    screen.press(&["tab", "tab"]);
    assert_eq!(screen.focused_id().as_deref(), Some("first"));
    screen.screen.set("page", Input::Int(1));
    screen.screen.frame_at(1.);
    assert!(screen.focused_control().is_none());
    screen.press(&["tab"]);
    assert_eq!(screen.focused_id().as_deref(), Some("second"));
}

#[test]
fn space_scrolls_a_page_without_a_focused_control() {
    let mut screen = FocusScreen::open(
        r#"ScrollView { VStack(spacing: 0) { Rect().frame(width: 100, height: 40).id("top"); Rect().frame(width: 100, height: 600) } }.frame(width: 200, height: 100)"#,
        false,
    );
    let settle = |s: &mut FocusScreen| {
        for _ in 0..2 {
            s.screen.now += 1.;
            s.screen.frame();
        }
    };
    screen.press(&["space"]);
    settle(&mut screen);
    assert_eq!(screen.scroll_offset_y(), 76.);
    screen.press(&["shift+space"]);
    settle(&mut screen);
    assert_eq!(screen.scroll_offset_y(), 0.);
}

#[test]
fn tab_stops_at_a_color_picker_with_a_handler_as_on_the_mac() {
    let mut screen = FocusScreen::open(
        r##"
        state tint = "#ff0000"
        VStack(spacing: 0) {
            ColorPicker(color: tint).frame(width: 100, height: 40).id("plain")
            ColorPicker(color: tint).frame(width: 100, height: 40).onTap { emit("tap") }.id("tapped")
        }
        "##,
        false,
    );
    screen.press(&["tab"]);
    assert_eq!(screen.focused_id().as_deref(), Some("tapped"));
    assert_eq!(screen.press(&["space"]), ["tap"]);
}

#[test]
fn the_focused_control_is_brought_into_sight_with_the_margin_of_the_mac() {
    let mut screen = FocusScreen::open(
        r#"ScrollView { VStack(spacing: 0) { for i in range(10) { Rect().frame(width: 100, height: 40).onTap { } } } }.frame(width: 200, height: 100)"#,
        false,
    );
    screen.press(&["tab", "tab"]);
    assert_eq!(screen.scroll_offset_y(), 0.);
    screen.press(&["tab"]);
    assert_eq!(screen.scroll_offset_y(), 28.);
    screen.press(&["tab", "tab", "tab"]);
    assert_eq!(screen.scroll_offset_y(), 148.);
    screen.press(&["shift+tab", "shift+tab"]);
    assert_eq!(screen.scroll_offset_y(), 112.);
}

#[test]
fn a_screen_reader_sees_the_focused_control() {
    let mut screen = FocusScreen::open(r#"VStack { Button("One") { }; Button("Two") { } }"#, false);
    screen.press(&["tab", "tab"]);
    let focused: Vec<_> = screen.told().into_iter().filter(|n| n.is_focused).map(|n| n.label).collect();
    assert_eq!(focused, ["Two"]);
}

#[test]
fn a_screen_reader_hears_the_selected_segment() {
    let mut screen = FocusScreen::open(
        r#"
        state tab = 1
        Segments(titles: ["All", "Missed", "Outgoing"], selected: tab).frame(width: 200, height: 40)
        "#,
        false,
    );
    let heard = |s: &mut FocusScreen| -> Vec<String> {
        s.told().into_iter().filter(|n| n.is_focused).map(|n| n.label).collect()
    };
    assert_eq!(heard(&mut screen), Vec::<String>::new());
    screen.press(&["tab"]);
    assert_eq!(heard(&mut screen), ["Missed"]);
    screen.screen.set("tab", Input::Int(-1));
    screen.screen.frame_at(1.);
    assert_eq!(heard(&mut screen), ["All"]);
}

#[test]
fn tab_moves_between_controls_and_a_time_picker() {
    let mut screen = FocusScreen::open(
        r#"
        VStack(spacing: 0) {
            Button("One") { }.id("button")
            TimePicker(time: ["hours": 9, "minutes": 5]).frame(width: 120, height: 30).id("time").onChange { emit("time", newValue.hours) }
        }
        "#,
        false,
    );
    screen.press(&["tab"]);
    assert_eq!(screen.focused_id().as_deref(), Some("button"));
    screen.press(&["tab"]);
    assert!(screen.focused_control().is_none());
    assert!(screen.editing());
    screen.screen.take();
    screen.enter_text("1");
    assert_eq!(screen.screen.take(), ["time 1"]);
    screen.press(&["escape"]);
    assert!(!screen.editing());
    assert!(screen.focus_ring().is_none());
}

#[test]
fn tab_leaves_a_time_picker_after_its_last_part_and_before_its_first() {
    let mut screen = FocusScreen::open(
        r#"
        VStack(spacing: 0) {
            Button("One") { }.id("before")
            TimePicker(time: ["hours": 9, "minutes": 5]).frame(width: 120, height: 30).onChange { emit("time", newValue.hours, newValue.minutes) }
            Button("Two") { }.id("after")
        }
        "#,
        false,
    );
    screen.press(&["tab", "tab", "tab"]);
    assert!(screen.editing());
    screen.screen.take();
    screen.enter_text("1");
    assert_eq!(screen.screen.take(), ["time 9 1"]);
    screen.press(&["tab"]);
    assert!(!screen.editing());
    assert_eq!(screen.focused_id().as_deref(), Some("after"));
    screen.press(&["shift+tab"]);
    assert!(screen.editing());
    screen.press(&["shift+tab"]);
    assert!(!screen.editing());
    assert_eq!(screen.focused_id().as_deref(), Some("before"));
}

#[test]
fn left_and_right_choose_a_segment_and_stop_at_the_ends() {
    for right_to_left in [false, true] {
        let mut screen = FocusScreen::open(
            r#"
            state tab = 0
            Segments(titles: ["One", "Two", "Three"], binding: $tab).onChange { emit("pick", newValue) }
            on key(name) { emit("shortcut", name) }
            "#,
            right_to_left,
        );
        let (forward, back) = if right_to_left { ("left", "right") } else { ("right", "left") };
        assert_eq!(screen.press(&["tab", back]), Vec::<String>::new(), "{right_to_left}");
        assert_eq!(screen.press(&[forward, forward, forward]), ["pick 1", "pick 2"], "{right_to_left}");
        assert_eq!(screen.press(&[back]), ["pick 1"], "{right_to_left}");
        assert_eq!(screen.press(&["up"]), ["shortcut up"], "{right_to_left}");
    }
}

#[test]
fn a_busy_or_disabled_segments_keeps_its_choice() {
    let mut screen = FocusScreen::open(
        r#"
        state on = true
        state tab = 0
        Segments(titles: ["One", "Two"], binding: $tab).busy(on).onChange { emit("pick", newValue) }
        "#,
        false,
    );
    assert_eq!(screen.press(&["tab", "right"]), Vec::<String>::new());
}

#[test]
fn a_field_focused_by_its_host_keeps_the_keyboard_as_its_page_fades_in() {
    use loom_runtime::controls::typing::{Found, InputTarget};
    for field in [
        r#"TextField("Message").lineLimit(4)"#,
        r#"TextField("Name")"#,
        r#"SearchField("Search")"#,
        r#"TextField("Password").secure(true)"#,
    ] {
        let mut screen = FocusScreen::open(
            &format!(r#"state fade = 0
                VStack {{ {field} }}.opacity(fade)"#),
            false,
        );
        let id = screen.screen.page.session().instances().iter()
            .find(|node| Kind::from_code(node.kind).is_some_and(Kind::is_input))
            .unwrap().identity;
        assert!(screen.type_input(Typed::Find(InputTarget::Mounted(id), Found::Caret)), "{field}");
        screen.screen.set("fade", Input::Double(0.01));
        assert!(screen.editing(), "{field}");
        screen.enter_text("a");
        screen.screen.set("fade", Input::Int(1));
        assert!(screen.editing(), "{field}");
        assert_eq!(screen.screen.page.field_edit().unwrap().length(), 1, "{field}");
        screen.screen.set("fade", Input::Int(0));
        assert!(!screen.editing(), "{field}");
        screen.screen.set("fade", Input::Int(1));
        assert!(!screen.editing(), "{field}");
    }
}

#[test]
fn an_opening_field_still_loses_focus_when_hidden_or_disabled() {
    use loom_runtime::controls::typing::{Found, InputTarget};
    for modifier in ["hidden", "disabled"] {
        let mut screen = FocusScreen::open(
            &format!(r#"state off = false
                TextField("Name").id("name").opacity(0).{modifier}(off)"#),
            false,
        );
        assert!(screen.type_input(Typed::Find(InputTarget::Name("name"), Found::Caret)));
        assert!(screen.editing());
        screen.screen.set("off", Input::Bool(true));
        assert!(!screen.editing(), "{modifier}");
    }
}
