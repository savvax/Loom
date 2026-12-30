use crate::{
    desktop_input::{Host, Screen, at, near},
    picture::Picture,
    pointer::surface,
};
use loom_runtime::{
    access::{Told, ToldRole},
    controls::batch::Input as Touch,
    identity::InstanceId,
    layout::tree::Kind,
    model::{Frame, Value},
    page::Surface,
    session::{Event, Input},
};

const THREE: &str = r#"["One", "Two", "Three"]"#;
const FOLDERS: &str = r#"Segments(titles: ["Personal", "Work and projects", "Channels", "Groups", "Unread messages", "Archive"], binding: $folder).frame(width: 300)"#;

fn mirrored(surface: Surface, right_to_left: bool) -> Surface {
    Surface { right_to_left, ..surface }
}

fn show(source: &str) -> Screen {
    show_in(source, false)
}

fn show_in(source: &str, right_to_left: bool) -> Screen {
    Screen::open(source, mirrored(surface(400., 60.), right_to_left))
}

impl Screen {
    fn segments(&self) -> InstanceId {
        let mut instances = self.page.session().instances().iter();
        instances.find(|node| node.kind == Kind::Segments as u8).unwrap().identity
    }

    fn control(&mut self) -> Frame {
        let id = self.segments();
        let instance = self.page.session().instances().iter().position(|node| node.identity == id).unwrap();
        self.page.inspected_frame(instance as u32).unwrap()
    }

    fn slots(&mut self) -> Vec<Frame> {
        let id = self.segments();
        let shown = self.page.snapshot().unwrap();
        let strip = shown.display.drawing().unwrap().strip_state(id).unwrap();
        strip.layout.slots(strip.scroll_offset).collect()
    }

    fn pill(&mut self) -> Option<f64> {
        let id = self.segments();
        let shown = self.page.snapshot().unwrap();
        let scene = shown.display.drawing().unwrap();
        let (_, frame, _) = scene.strip_selection(id).unwrap();
        let (frame, slots) = (frame?, self.slots());
        let shift = match slots[..] {
            [only] => frame.x - only.x,
            _ => slots.iter().map(|slot| slot.y - frame.y).fold(0., f64::min).abs(),
        };
        let x = frame.x - shift;
        let steps = slots.windows(2).enumerate();
        let within = steps.map(|(at, pair)| (at, (x - pair[0].x) / (pair[1].x - pair[0].x)));
        Some(within.into_iter().find(|(_, part)| (-1e-9..=1. + 1e-9).contains(part)).map_or(0., |(at, part)| at as f64 + part))
    }

    fn pill_at(&mut self, time: f64) -> f64 {
        self.frame_at(time);
        self.pill().unwrap()
    }

    fn pill_slides(&self) -> bool {
        let shown = self.page.snapshot().unwrap();
        shown.display.drawing().unwrap().strip_selection(self.segments()).unwrap().2
    }

    fn moved(&self) -> f64 {
        let shown = self.page.snapshot().unwrap();
        shown.display.drawing().unwrap().strip_state(self.segments()).unwrap().scroll_offset
    }

    fn middle(&mut self, slot: usize) -> f64 {
        let slot = self.slots()[slot];
        self.control().x + slot.x + slot.width / 2.
    }

    fn call(&mut self, name: &str, arguments: &[i64]) {
        self.send(name, arguments);
        self.settle();
    }

    fn menu(&mut self, x: f64, y: f64) {
        let instances = self.page.session().instances().iter();
        let segments = instances.into_iter().position(|node| node.kind == Kind::Segments as u8);
        let place = segments.map(|instance| (instance as u32, x - self.control().x, self.slots()));
        let segments = place.as_ref().map(|(instance, x, slots)| (*instance, *x, &slots[..]));
        self.input(&[Touch::ContextMenu { point: at(x, y), segments }]);
    }

    fn buttons(&mut self) -> Vec<Told> {
        self.spoken_rows().into_iter().filter(|row| matches!(row.role, ToldRole::RadioButton | ToldRole::RadioGroup)).collect()
    }
}

fn picks(modifier: &str, right_to_left: bool, positions: &[f64]) -> Vec<String> {
    let source = format!(r#"Segments(titles: {THREE}, selected: -1).fillWidth(){modifier}.onChange {{ emit("pick", newValue) }}"#);
    let mut screen = Screen::open(&source, mirrored(surface(306., 40.), right_to_left));
    let mut pick = |&x: &f64| {
        screen.click(x, 20.);
        screen.picked().pop().unwrap_or("none".to_owned())
    };
    positions.iter().map(&mut pick).collect()
}

fn shot(body: &str) -> Picture {
    Screen::open(body, surface(200., 60.)).picture()
}

#[test]
fn a_menu_reports_the_segment_under_the_pointer_in_both_directions() {
    let source = r#"Segments(titles: ["All", "Missed", "Outgoing"], selected: 0).fillWidth().onMenu { emit("menu", segment) }"#;
    for (right_to_left, expected) in [(false, ["-1", "0", "1", "2", "-1"]), (true, ["-1", "2", "1", "0", "-1"])] {
        let mut screen = Screen::open(source, mirrored(surface(306., 40.), right_to_left));
        for x in [1., 3., 103., 203., 303.] {
            screen.menu(x, 20.);
        }
        assert_eq!(screen.take(), expected.map(|segment| format!("menu {segment}")));
    }
}

#[test]
fn a_menu_without_segments_keeps_its_place_and_reports_no_segment() {
    let source = r#"Rect().frame(width: 40, height: 30).margin(leading: 20, top: 10).onMenu { emit("menu", x, y, segment) }"#;
    let mut screen = Screen::open(source, surface(100., 60.));
    screen.menu(25., 15.);
    assert_eq!(screen.take(), ["menu 5 5 -1"]);
}

#[test]
fn a_value_outside_the_titles_selects_the_nearest_segment() {
    let values = [1., -1., 2., 1e300, -3.];
    let cases = [("", [Some(1), None, Some(1), Some(1), Some(0)]), (", overlapping: true", [Some(1), None, None, None, None])];
    for (options, selected) in cases {
        for (value, index) in values.into_iter().zip(selected) {
            let source = format!(
                r#"
                state tab = 0.0
                ZStack {{ Segments(titles: ["One", "Two"], selected: tab{options}).accessibilityLabel("Tabs") }}"#
            );
            let mut screen = show(&source);
            screen.set("tab", Input::Double(value));
            screen.frame_at(1.);
            screen.frame_at(2.);
            let told = screen.buttons();
            let on: Vec<_> = told.iter().map(|row| row.on).collect();
            assert_eq!(on, [None, Some(index == Some(0)), Some(index == Some(1))], "{value}{options}");
            assert_eq!(told[0].value, index.map_or("", |index| ["One", "Two"][index]), "{value}{options}");
            assert_eq!(screen.pill(), index.map(|index| index as f64), "{value}{options}");
        }
    }
}

#[test]
fn padding_insets_the_control_and_its_clicks() {
    let padding = ".padding(leading: 40, trailing: 20)";
    let left = picks(padding, false, &[20., 39., 42., 122., 124., 202., 204., 282., 290.]);
    assert_eq!(left, ["none", "none", "0", "0", "1", "1", "2", "2", "none"]);
    let right = picks(padding, true, &[286., 264., 184., 182., 104., 102., 24., 18.]);
    assert_eq!(right, ["none", "0", "0", "1", "1", "2", "2", "none"]);
    let mut tapped = show(r#"ZStack { Segments(titles: ["One", "Two"], selected: 0).padding(leading: 30).onTap { emit("pick", "tap") } }"#);
    let left = tapped.control().x;
    tapped.click(left + 15., 30.);
    assert!(tapped.picked().is_empty());
    tapped.click(left + 60., 30.);
    assert_eq!(tapped.picked(), ["tap"]);
    let mut screen = show(r#"ZStack { Segments(titles: ["One", "Two"], selected: 0).padding(leading: 30, top: 8, bottom: 2) }"#);
    let control = screen.control();
    let shown: Vec<_> = screen.buttons().iter().map(|row| Frame { x: row.frame.x, y: row.frame.y, ..row.frame }).collect();
    let (x, y) = ((400. - 172.) / 2., (60. - 50.) / 2.);
    assert_eq!((control.width, control.height), (172., 50.));
    let slot = |left| Frame { x: x + left, y: y + 11., width: 68., height: 34. };
    assert_eq!(shown, [slot(33.), slot(101.)]);
}

#[test]
fn a_press_on_the_title_that_is_shown_is_no_change() {
    for (value, index, expected) in [("1.0", 1, &["tap"][..]), ("5.0", 2, &["tap"]), ("-3.0", 0, &["tap"]), ("-1.0", 0, &["0", "tap"])] {
        let source = format!(
            r#"ZStack {{ Segments(titles: {THREE}, selected: {value}).onChange {{ emit("pick", newValue) }}.onTap {{ emit("pick", "tap") }} }}"#
        );
        let mut screen = show(&source);
        let x = screen.middle(index);
        screen.click(x, 30.);
        assert_eq!(screen.picked(), expected, "{value}");
    }
}

#[test]
fn a_press_in_the_padding_picks_nothing_before_the_release() {
    let picked = picks(".padding(leading: 40, trailing: 20).tapOnPress()", false, &[20., 42., 290.]);
    assert_eq!(picked, ["none", "0", "none"]);
}

#[test]
fn overlapping_slots_are_as_wide_as_their_titles() {
    let source = r#"ZStack { Segments(titles: ["Emoji", "Stickers", "GIFs"], selected: 1, overlapping: true).onChange { emit("pick", newValue) } }"#;
    let mut screen = show(source);
    let slots = screen.slots();
    let end = |slot: Frame| slot.x + slot.width;
    assert_eq!(slots.iter().map(|slot| slot.width).collect::<Vec<_>>(), [5., 8., 4.].map(|letters| letters * 7. + 24.));
    assert_eq!([slots[1].x, slots[2].x], [end(slots[0]) - 8., end(slots[1]) - 8.]);
    let control = screen.control();
    assert_eq!((control.width, control.height), (end(slots[2]), 40.));
    let mirrored: Vec<_> = show_in(source, true).slots().iter().map(|slot| slot.x).collect();
    assert_eq!(mirrored, slots.iter().map(|&slot| control.width - end(slot)).collect::<Vec<_>>());
    let middle = |slot: Frame| slot.x + slot.width / 2.;
    for x in [middle(slots[0]), end(slots[0]) + 3., middle(slots[2])] {
        screen.click(control.x + x, 30.);
    }
    assert_eq!(screen.picked(), ["0", "2"]);
}

#[test]
fn the_titles_set_the_width_and_a_compact_control_uses_a_smaller_font() {
    for (option, size, height) in [("", 14., 40.), (", compact: true", 13., 30.)] {
        let source = format!(r#"ZStack {{ Segments(titles: ["Notifications", "Data and storage"], selected: 0{option}).font(size: 9) }}"#);
        let control = show(&source).control();
        let needed = [13., 16.].iter().fold(6., |sum, letters| sum + (letters * size / 2_f64).ceil() + 32.);
        assert_eq!((control.width, control.height), (needed, height));
    }
}

#[test]
fn titles_that_do_not_fit_scroll_to_the_selection() {
    for right_to_left in [false, true] {
        let mut screen = show_in(&format!("state folder = 5\non pick(i) {{ folder = i }}\nZStack {{ {FOLDERS} }}"), right_to_left);
        let slots = screen.slots();
        assert!(slots.iter().map(|slot| slot.width).sum::<f64>() > 500.);
        let last = slots[5];
        let (edge, expected) = if right_to_left { (last.x, 3.) } else { (last.x + last.width, 297.) };
        assert!(near(edge, expected, 0.001), "{edge}");
        screen.call("pick", &[0]);
        screen.frame_at(1.);
        let first = screen.slots()[0];
        let (edge, expected) = if right_to_left { (first.x + first.width, 297.) } else { (first.x, 3.) };
        assert!(near(edge, expected, 0.001), "{edge}");
    }
}

#[test]
fn the_wheel_and_a_drag_scroll_the_titles_without_picking_one() {
    for (right_to_left, to_end) in [(false, -1.), (true, 1.)] {
        let source = format!("state folder = 0\nZStack {{ {FOLDERS}.onChange {{ emit(\"pick\", newValue) }} }}");
        let mut screen = show_in(&source, right_to_left);
        assert!(screen.scrolls(at(200., 30.), to_end * 40., 0., false));
        assert_eq!(screen.moved(), 40.);
        assert!(!screen.scrolls(at(200., 30.), 0., -40., false));
        assert_eq!(screen.moved(), 40.);
        screen.down(200., 30.);
        screen.drag_to(200. + to_end * 60., 30.);
        screen.up(200. + to_end * 60., 30.);
        assert_eq!(screen.moved(), 100.);
        assert!(screen.picked().is_empty());
        screen.scroll(at(200., 30.), to_end * 5000., 0., false);
        let shown = screen.page.snapshot().unwrap();
        let limit = shown.display.drawing().unwrap().strip_limit(screen.segments()).unwrap();
        assert_eq!(screen.moved(), limit);
        screen.click(200., 30.);
        let picked = screen.picked();
        assert_eq!(picked.len(), 1);
        assert_ne!(picked, ["0"]);
    }
}

fn over_a_page() -> Screen {
    let source = format!("state folder = 0\nScrollView {{ VStack {{ {FOLDERS}; Rect().frame(width: 10, height: 900) }} }}.id(\"page\")");
    Screen::open(&source, surface(400., 200.))
}

#[test]
fn a_vertical_scroll_over_the_titles_reaches_the_page_behind() {
    let mut screen = over_a_page();
    let shown = screen.page.snapshot().unwrap();
    assert!(shown.display.drawing().unwrap().strip_limit(screen.segments()).unwrap() > 0.);
    screen.scroll(at(200., 20.), 0., -30., true);
    assert_eq!(screen.moved(), 0.);
    assert_eq!(screen.offset("page").y, 30.);
}

#[test]
fn a_trackpad_gesture_over_the_titles_keeps_the_axis_it_chose() {
    let mut screen = over_a_page();
    let point = at(200., 20.);
    let offsets = |screen: &Screen| [screen.moved(), screen.offset("page").y];
    assert!(screen.scrolls(point, -1., -2., true));
    assert_eq!(offsets(&screen), [0., 0.]);
    screen.scroll(point, -5., 0., true);
    assert_eq!(offsets(&screen), [6., 0.]);
    assert!(screen.scrolls(point, 0., -40., true));
    assert_eq!(offsets(&screen), [6., 0.]);
    screen.lift();
    assert!(screen.scrolls(point, -2., -1., true));
    screen.scroll(point, 0., -5., true);
    assert_eq!(offsets(&screen), [6., 6.]);
    screen.scroll(point, -30., -1., true);
    assert_eq!(offsets(&screen), [6., 7.]);
}

#[test]
fn a_short_gesture_over_the_titles_counts_when_the_fingers_lift() {
    let mut screen = show(&format!("state folder = 0\nZStack {{ {FOLDERS} }}"));
    screen.scroll(at(200., 30.), -3., 0., true);
    assert_eq!(screen.moved(), 0.);
    for _ in 0..2 {
        screen.lift();
        assert_eq!(screen.moved(), 3.);
    }
    screen.scroll(at(200., 30.), -3., 0., true);
    screen.input(&[Touch::CancelScroll]);
    screen.lift();
    assert_eq!(screen.moved(), 3.);
}

#[test]
fn titles_at_their_end_keep_a_horizontal_gesture() {
    let mut screen = show(&format!("state folder = 0\nZStack {{ {FOLDERS} }}"));
    assert!(screen.scrolls(at(200., 30.), 50., 0., true));
    assert_eq!(screen.moved(), 0.);
}

#[test]
fn icons_follow_their_titles_and_widen_the_slot() {
    let source = r#"ZStack { Segments(titles: [["id": "a", "title": "Stars", "icon": "star"], ["id": "b", "title": "TON", "icons": ["ton", "new"]], "All"], selected: 0) }"#;
    let text = [35., 21., 21.];
    for right_to_left in [false, true] {
        let mut screen = show_in(source, right_to_left);
        let slots = screen.slots();
        assert_eq!(slots.iter().map(|slot| slot.width).collect::<Vec<_>>(), [text[0] + 52., text[1] + 71., text[2] + 32.]);
        let control = screen.control();
        assert_eq!(control.width, slots.iter().map(|slot| slot.width).sum::<f64>() + 6.);
        let icons = screen.icons();
        assert_eq!(icons.len(), 3);
        for (name, slot, x) in [("star", 0, text[0] + 18.), ("ton", 1, text[1] + 18.), ("new", 1, text[1] + 37.)] {
            let slot = slots[slot];
            let left = if right_to_left { slot.x + slot.width - x - 18. } else { slot.x + x };
            let icon = icons.iter().find(|icon| icon.0 == name).unwrap();
            let place = Frame { x: control.x + left, y: control.y + 11., width: 18., height: 18. };
            assert_eq!((icon.1, icon.2), (place, 1.), "{name}");
        }
    }
}

#[test]
fn an_icon_that_joins_or_leaves_a_title_fades_and_grows() {
    let titles = |icons: &str| format!(r#"[["id": "a", "title": "Stars", "icons": [{icons}]], "All"]"#);
    let source = format!(
        "state tab = 0\nstate both = false\nZStack {{ Segments(titles: both ? {} : {}, selected: tab) }}",
        titles(r#""star", "new""#),
        titles(r#""star""#)
    );
    let mut screen = show(&source);
    let drawn = |screen: &mut Screen, name: &str| screen.icons().into_iter().find(|icon| icon.0 == name).map(|icon| (icon.1.width, icon.2));
    screen.frame_at(1.);
    assert_eq!(drawn(&mut screen, "star"), Some((18., 1.)));
    screen.set_at(2., "both", Input::Bool(true));
    screen.frame_at(2.1);
    assert_eq!(drawn(&mut screen, "star"), Some((18., 1.)));
    let (width, alpha) = drawn(&mut screen, "new").unwrap();
    assert!(near(f64::from(alpha), 0.5, 0.001) && near(width, 18. * 0.505, 0.001), "{width} {alpha}");
    assert!(screen.wakes());
    screen.frame_at(2.3);
    assert_eq!(drawn(&mut screen, "new"), Some((18., 1.)));
    screen.set_at(3., "both", Input::Bool(false));
    screen.frame_at(3.125);
    assert!(near(f64::from(drawn(&mut screen, "new").unwrap().1), 0.5, 0.001));
    screen.frame_at(3.3);
    assert_eq!(drawn(&mut screen, "new"), None);
    assert!(!screen.wakes());
}

#[test]
fn the_pill_follows_a_fractional_position_and_slides_to_a_new_selection() {
    let source = format!("state tab = 0\nstate place = 0.0\nZStack {{ Segments(titles: {THREE}, selected: tab, position: place) }}");
    let mut screen = show(&source);
    assert_eq!(screen.pill_at(1.), 0.);
    screen.set("place", Input::Double(0.4));
    assert!(near(screen.pill_at(2.), 0.4, 0.0001));
    assert!(!screen.pill_slides());
    let [place, tab] = ["place", "tab"].map(|name| screen.slot(name));
    let events = [Event::Set(place, Input::Double(1.)), Event::Set(tab, Input::Int(1))];
    screen.page.step(&events, &[], Surface { now: 3., ..screen.surface }, &mut Host).unwrap();
    assert!(near(screen.pill_at(3.), 0.4, 0.0001));
    assert!(screen.pill_slides());
    let middle = screen.pill_at(3.05);
    assert!(middle > 0.4 && middle < 1., "{middle}");
    assert_eq!(screen.pill_at(3.5), 1.);
    assert!(!screen.pill_slides());
    screen.set_at(4., "tab", Input::Int(2));
    screen.pill_at(4.);
    assert_eq!(screen.pill_at(5.), 2.);
}

#[test]
fn a_drag_moves_the_pill_and_picks_the_nearest_segment_on_release() {
    for (accepts, rests) in [("; tab = newValue", 2.), ("", 0.)] {
        let source = format!(r#"state tab = 0
            ZStack {{ Segments(titles: {THREE}, selected: tab).onChange {{ emit("pick", newValue){accepts} }} }}"#);
        let mut screen = show(&source);
        let [first, second, third] = [0, 1, 2].map(|slot| screen.middle(slot));
        screen.down(first, 30.);
        screen.drag_to((first + second) / 2., 30.);
        assert!(near(screen.pill_at(1.), 0.5, 0.05));
        screen.drag_to(third - 10., 150.);
        assert!(screen.picked().is_empty());
        screen.up(third - 10., 150.);
        assert_eq!(screen.picked(), ["2"]);
        screen.pill_at(2.);
        assert_eq!(screen.pill_at(3.), rests);
    }
}

#[test]
fn a_press_moves_the_pill_and_a_release_outside_puts_it_back() {
    let mut screen = show("state tab = 0\nZStack { Segments(titles: [\"One\", \"Two\"], binding: $tab) }");
    let x = screen.middle(1);
    screen.down(x, 30.);
    assert_eq!(screen.pill_at(1.), 1.);
    assert_eq!(screen.value("tab"), Value::Int(0));
    screen.up(x, 58.);
    screen.pill_at(2.);
    assert_eq!(screen.pill_at(3.), 0.);
    assert_eq!(screen.value("tab"), Value::Int(0));
}

#[test]
fn an_ordinary_control_shows_the_pill_again_after_no_selection() {
    let titles = format!("names = {THREE}");
    for (hidden, place, shown) in [("tab = -1", None, "tab = 1"), (r#"names = ["One"]"#, Some(0.), &titles), ("names = []", None, &titles)] {
        let source = format!(
            "state tab = 1\nstate names = {THREE}\non hide() {{ {hidden} }}\non show() {{ {shown} }}\nZStack {{ Segments(titles: names, selected: tab) }}"
        );
        let mut screen = show(&source);
        assert_eq!(screen.pill_at(1.), 1.);
        screen.call("hide", &[]);
        screen.frame_at(2.);
        screen.frame_at(3.);
        assert_eq!(screen.pill(), place, "{hidden}");
        screen.call("show", &[]);
        screen.pill_at(4.);
        assert_eq!(screen.pill_at(5.), 1., "{hidden}");
    }
}

#[test]
fn a_release_on_the_held_title_leaves_the_pill_there() {
    let mut screen = show(&format!("state tab = 0\nZStack {{ Segments(titles: {THREE}, binding: $tab) }}"));
    let mut frame = 0;
    let mut step = |screen: &mut Screen| {
        frame += 1;
        screen.pill_at(f64::from(frame) / 60.)
    };
    step(&mut screen);
    let x = screen.middle(2);
    screen.down(x, 30.);
    for _ in 0..60 {
        step(&mut screen);
    }
    assert_eq!(step(&mut screen), 2.);
    screen.now += 0.01;
    screen.up(x, 30.);
    for _ in 0..30 {
        assert_eq!(step(&mut screen), 2.);
    }
    assert_eq!(screen.value("tab"), Value::Int(2));
}

#[test]
fn a_release_picks_nothing_when_the_control_is_gone_or_disabled() {
    for (change, expected) in [("", &["2", "tap"][..]), ("shown = false", &[]), ("off = true", &[])] {
        for drags in [true, false] {
            let source = format!(
                r#"
                state tab = 0
                state shown = true
                state off = false
                on alter() {{ {change} }}
                ZStack {{ if shown {{ Segments(titles: {THREE}, selected: tab).disabled(off).onChange {{ emit("pick", newValue) }}.onTap {{ emit("pick", "tap") }} }} }}"#
            );
            let mut screen = show(&source);
            let (start, end) = (screen.middle(0), screen.middle(2));
            screen.down(if drags { start } else { end }, 30.);
            if drags {
                screen.drag_to(end, 30.);
            }
            screen.call("alter", &[]);
            screen.frame_at(1.);
            screen.up(end, 30.);
            assert_eq!(screen.picked(), expected, "{change} {drags}");
        }
    }
}

#[test]
fn a_press_outlives_new_titles_unless_a_segment_goes_away() {
    let renamed = r#"["One", "Two", "Three new"]"#;
    let cases = [
        (renamed, "", &["1"][..], 1.),
        (r#"["One", "Two", "Three", "Four"]"#, "", &["1"], 1.),
        (r#"["One", "Two"]"#, "", &[], 0.),
        (THREE, ", overlapping: true", &["1"], 1.),
        (renamed, ", overlapping: true", &[], 0.),
    ];
    for (titles, options, picks, rests) in cases {
        let source = format!(
            r#"
            state tab = 0
            state names = {THREE}
            on rename() {{ names = {titles} }}
            ZStack {{ Segments(titles: names, selected: tab{options}).onChange {{ emit("pick", newValue); tab = newValue }} }}"#
        );
        let mut screen = show(&source);
        let x = screen.middle(1);
        screen.down(x, 30.);
        assert_eq!(screen.pill_at(1.), 1.);
        screen.call("rename", &[]);
        screen.pill_at(2.);
        assert_eq!(screen.pill_at(3.), rests, "{titles}{options}");
        screen.up(x, 30.);
        assert_eq!(screen.picked(), picks, "{titles}{options}");
        screen.pill_at(4.);
        assert_eq!(screen.pill_at(5.), rests, "{titles}{options}");
    }
}

#[test]
fn new_overlapping_titles_take_the_pill_back_to_the_selection() {
    let mut screen = show(
        r#"
        state names = ["One", "Two"]
        on rename() { names = ["One", "Second"] }
        ZStack { Segments(titles: names, selected: 0, overlapping: true, position: 0.5) }"#,
    );
    assert_eq!(screen.pill_at(1.), 0.5);
    screen.call("rename", &[]);
    screen.pill_at(2.);
    assert_eq!(screen.pill_at(3.), 0.);
}

#[test]
fn a_press_on_a_control_that_becomes_busy_puts_the_pill_back() {
    for options in ["", ", overlapping: true"] {
        let source = format!(
            r#"
            state tab = 0
            state loads = false
            on load() {{ loads = true }}
            ZStack {{ Segments(titles: ["One", "Two"], selected: tab{options}).busy(loads).onChange {{ emit("pick", newValue) }} }}"#
        );
        let mut screen = show(&source);
        let x = screen.middle(1);
        screen.down(x, 30.);
        screen.call("load", &[]);
        assert_eq!(screen.pill_at(1.), 1.);
        screen.up(x, 30.);
        assert!(screen.picked().is_empty(), "{options}");
        screen.pill_at(2.);
        assert_eq!(screen.pill_at(3.), 0., "{options}");
    }
}

#[test]
fn a_control_that_picks_on_press_does_not_pick_again_on_release() {
    let mut screen = show(&format!(r#"ZStack {{ Segments(titles: {THREE}, selected: 0).tapOnPress().onTap {{ emit("tap") }} }}"#));
    let (start, end) = (screen.middle(0), screen.middle(2));
    screen.down(start, 30.);
    assert_eq!(screen.take(), ["tap"]);
    screen.drag_to(end, 30.);
    screen.up(end, 30.);
    assert!(screen.take().is_empty());
}

#[test]
fn the_pill_is_a_translucent_layer_of_the_title_color() {
    let cases = [
        ("", "\"text@0.075\""),
        (".glass()", "\"text@0.075\""),
        (".glass(appearance: \"dark\")", "\"white@0.1\""),
        (".glass(tint: .accent)", "\"white@0.15\""),
    ];
    for (modifiers, color) in cases {
        let page = |selected, over: &str| {
            shot(&format!("ZStack(alignment: .topLeading) {{ Segments(titles: [\" \", \" \"], selected: {selected}){modifiers} {over} }}"))
        };
        let drawn = format!("Rect().fill({color}).frame(width: 68, height: 34).cornerRadius(17).offset(x: 3, y: 3)");
        let expected = page(-1, &drawn);
        assert_eq!(page(0, ""), expected, "{modifiers}");
        assert_ne!(page(-1, ""), expected, "{modifiers}");
    }
}

#[test]
fn titles_on_tinted_glass_are_white() {
    let shown = |titles: &str, modifiers: &str| {
        shot(&format!("ZStack(alignment: .topLeading) {{ Segments(titles: [\"{titles}\", \" \"], selected: -1){modifiers} }}"))
    };
    let blank = shown(" ", r#".glass(tint: .white, tintAlpha: 1, appearance: "light")"#);
    assert_eq!(shown(" ", r#".glass(tint: [1, 1, 1], tintAlpha: 1, appearance: "light")"#), blank);
    let dark = r#".glass(appearance: "dark")"#;
    assert_ne!(shown("One", dark), shown(" ", dark));
    assert_eq!(shown("One", ".glass(tint: .accent).color(.red)"), shown("One", ".glass(tint: .accent)"));
}

#[test]
fn a_disabled_control_is_dimmed() {
    let segments = r#"ZStack { Segments(titles: ["Off", "On"], selected: 1)"#;
    let dimmed = shot(&format!("{segments}.disabled(true) }}"));
    assert_eq!(dimmed, shot(&format!("{segments}.opacity(0.45) }}")));
    assert_ne!(dimmed, shot(&format!("{segments} }}")));
}

#[test]
fn segments_start_where_the_text_starts() {
    let left = [1., 4., 102., 104., 202., 204., 302., 305.];
    let expected = ["0", "0", "0", "1", "1", "2", "2", "2"];
    assert_eq!(picks("", false, &left), expected);
    assert_eq!(picks("", true, &[305., 302., 204., 202., 104., 102., 4., 1.]), expected);
    assert_eq!(picks(".layoutDirection(.leftToRight)", true, &left), expected);
}

fn control(titles: &str, options: &str, width: f64, right_to_left: bool) -> (f64, Vec<Frame>, Vec<(String, Frame)>) {
    let source = format!("ZStack {{ Segments(titles: [{titles}], selected: 0{options}) }}");
    let mut screen = Screen::open(&source, mirrored(surface(width, 60.), right_to_left));
    let slots = screen.buttons().into_iter().map(|row| row.frame).collect();
    (screen.control().width, slots, screen.icons().into_iter().map(|(name, frame, _)| (name, frame)).collect())
}

#[test]
fn icons_follow_the_title_and_widen_their_segment() {
    let plain = control(r#"["id": "mail", "title": "Mail"], "All""#, ", fit: true", 400., false);
    let one = control(r#"["id": "mail", "title": "Mail", "icon": "star"], "All""#, "", 400., false);
    let two = control(r#"["id": "mail", "title": "Mail", "icons": ["star", "", "lock"]], "All""#, "", 400., false);
    assert!(plain.2.is_empty());
    assert_eq!((one.0 - plain.0, two.0 - plain.0), (20., 39.));
    assert!(near(two.1[0].width - plain.1[0].width, 39., 1e-6));
    let [(star, first), (lock, second)] = &two.2[..] else { panic!() };
    assert_eq!((star.as_str(), lock.as_str()), ("star", "lock"));
    assert_eq!((first.width, first.height), (18., 18.));
    assert!(near(first.y + first.height / 2., 30., 1e-6));
    assert!(near(second.x - first.x - first.width, 1., 1e-6));
    let slot = two.1[0];
    assert!(near(slot.x + slot.width - second.x - second.width, 16., 1e-6));
    let title = plain.1[0].width - 32.;
    assert!(near(first.x - slot.x, 16. + title + 2., 1e-6));
}

#[test]
fn icons_come_before_the_title_from_right_to_left() {
    let titles = r#"["id": "mail", "title": "Mail", "icons": ["star", "lock"]], "All""#;
    let crowded = r#"["id": "mail", "title": "Mail", "icons": ["a", "b", "c", "d"]], "All""#;
    for (titles, width, count) in [(titles, 400., 2), (crowded, 60., 4)] {
        let (left, right) = (control(titles, "", width, false), control(titles, "", width, true));
        assert_eq!((left.2.len(), right.2.len()), (count, count));
        for ((name, icon), (other, mirrored)) in left.2.iter().zip(&right.2) {
            assert_eq!(name, other);
            assert!(near(icon.x, width - mirrored.x - mirrored.width, 1e-6));
        }
    }
    assert_eq!(control(crowded, "", 60., false).0, 60.);
}

#[test]
fn a_pick_may_take_elements_off_the_page() {
    let source = r#"
state tool = 0
HStack(spacing: 0) {
    if tool == 0 { for i in range(20) { Rect().frame(width: 1, height: 10) } }
    Segments(titles: ["Crop", "Blur"], selected: tool).frame(width: 200).onChange { tool = newValue }
}
"#;
    let mut screen = show(source);
    let (x, strip) = (screen.middle(1), screen.segments());
    screen.click(x, 30.);
    assert_eq!(screen.value("tool"), Value::Int(1));
    assert!(!screen.page.session().instances().iter().any(|node| node.kind == Kind::Rect as u8));
    assert_eq!(screen.segments(), strip);
    assert_eq!(screen.pill_at(5.), 1.);
}

type Look = (Vec<String>, Vec<Vec<String>>, bool, [f64; 2]);

fn look(titles: Input<'_>, backdrop: Input<'_>) -> Look {
    let mut screen = show("state titles = []\nstate look = nil\nZStack { Segments(titles: titles, selected: 0).backdrop(look).id(\"tabs\") }");
    screen.set("titles", titles);
    screen.set("look", backdrop);
    let element = screen.element("tabs");
    let (titles, _) = screen.page.snapshot().unwrap().layout.segment_titles(element).unwrap();
    (titles.labels.clone(), titles.icons.clone(), titles.white, [false, true].map(|dark| titles.pill_alpha(dark)))
}

#[test]
fn segments_read_titles_and_records() {
    use Input::{Int, List, Null, Record, Text};
    fn read(titles: Input<'_>) -> (Vec<String>, Vec<Vec<String>>) {
        let (labels, icons, ..) = look(titles, Null);
        (labels, icons)
    }
    let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    let gifts = [("id", Text("gifts")), ("title", Text("Gifts")), ("icon", Text("icon:gift"))];
    let posts = [("id", Text("posts")), ("title", Text("Posts")), ("icon", Text(""))];
    let (labels, icons) = read(List(&[Text("All"), Int(7), Record(&gifts), Record(&posts)]));
    assert_eq!(labels, ["All", "7", "Gifts", "Posts"]);
    assert_eq!(icons, [vec![], vec![], owned(&["icon:gift"]), vec![]]);
    for nothing in [Null, Text("All")] {
        assert_eq!(read(nothing), (vec![], vec![]));
    }

    let several = [("id", Text("a")), ("title", Text("A")), ("icon", Text("single")), ("icons", List(&[Text("first"), Text(""), Int(3), Text("second")]))];
    let none = [("id", Text("b")), ("title", Text("B")), ("icon", Text("single")), ("icons", List(&[]))];
    assert_eq!(read(List(&[Record(&several), Record(&none)])).1, [owned(&["first", "second"]), vec![]]);

    let untitled = [("title", Text("All")), ("icon", Text("icon:all"))];
    let numbered = [("id", Int(4)), ("title", Text("Missed"))];
    let mut texts = show("state one = nil\nstate other = nil\nText(str(one) + str(other))");
    let written = [("one", Record(&untitled)), ("other", Record(&numbered))].map(|(name, record)| {
        texts.set(name, record);
        texts.page.session().values().text(texts.value(name)).unwrap()
    });
    assert_eq!(read(List(&[Record(&untitled), Record(&numbered)])), (written.to_vec(), vec![vec![], vec![]]));
}

#[test]
fn the_tint_of_the_glass_wins_over_its_appearance_and_both_over_the_theme() {
    use Input::{Null, Record, Text};
    fn inks(backdrop: Input<'_>) -> (bool, [f64; 2]) {
        let (_, _, white, alpha) = look(Input::List(&[]), backdrop);
        (white, alpha)
    }
    let (tint, dark, light) = (("tint", Text("accent")), ("appearance", Text("dark")), ("appearance", Text("light")));
    let plain = (false, [0.075, 0.1]);
    assert_eq!(inks(Null), plain);
    assert_eq!(inks(Record(&[light])), plain);
    assert_eq!(inks(Record(&[("tint", Null)])), plain);
    assert_eq!(inks(Record(&[dark])), (true, [0.1, 0.1]));
    assert_eq!(inks(Record(&[tint])), (true, [0.15, 0.15]));
    assert_eq!(inks(Record(&[tint, dark])), (true, [0.15, 0.15]));
}
