use super::*;
use crate::desktop::{field, idle::loom_input_observe, media, touch::loom_host_on_finger};
use Got::{Finger, Glide, Lift, Mouse, Scroll, Start};
use gpui::TouchPhase::{Cancelled, Ended, Moved, Started};
use gpui::{AnyWindowHandle, InputHandler, PlatformInput, TestAppContext, TouchEvent, TouchId, TouchPhase};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Got {
    Finger(u32, f32),
    Mouse(u32),
    Start,
    Scroll(f32),
    Lift,
    Glide(f32),
}

const AT_ONCE: f32 = 100.;
const AFTER_HOLD: f32 = 200.;

thread_local! {
    static GOT: RefCell<Vec<Got>> = RefCell::default();
    static VELOCITY: Cell<(f64, f64)> = const { Cell::new((0., 0.)) };
    static LIFT_IS_TAKEN: Cell<bool> = const { Cell::new(false) };
    static NOTICED: Cell<usize> = const { Cell::new(0) };
}

fn got(event: Got) {
    GOT.with_borrow_mut(|got| got.push(event));
}

extern "C" fn frame(_: f32, _: f32, _: f32, _: f64) {}
extern "C" fn key(_: u32, _: u32, _: u32) {}
extern "C" fn mouse(kind: u32, _: f32, _: f32, _: u32, _: u32, _: u32) {
    got(Mouse(kind));
}
extern "C" fn scroll(_: f32, _: f32, _: f32, dy: f32, _: bool) {
    got(Scroll(dy));
}
extern "C" fn started(touch: bool) {
    assert!(touch);
    got(Start);
}
extern "C" fn lifted(x: f64, y: f64) -> bool {
    VELOCITY.set((x, y));
    got(Lift);
    LIFT_IS_TAKEN.get()
}
extern "C" fn glided(_: f32, _: f32, _: f32, dy: f32) -> bool {
    got(Glide(dy));
    if dy != 0. {
        loom_host_redraw();
    }
    dy != 0.
}
extern "C" fn finger(kind: u32, x: f32, _: f32) -> bool {
    got(Finger(kind, x));
    match kind {
        0 => x < AT_ONCE,
        1 => x < AFTER_HOLD,
        kind => kind == 2,
    }
}
extern "C" fn noticed() {
    NOTICED.set(NOTICED.get() + 1);
}
extern "C" fn unnoticed() {}
extern "C" fn nothing(_: u32, _: f32, _: f32) -> bool {
    false
}

struct Screen {
    cx: TestAppContext,
    handle: AnyWindowHandle,
    time: f64,
}

impl Screen {
    fn open() -> Self {
        install_hooks(frame, mouse, scroll, key);
        loom_host_on_scroll_start(started);
        loom_host_on_lift(lifted);
        loom_host_on_glide(glided);
        loom_host_on_finger(finger);
        loom_input_observe(noticed);
        TEST_TIME.set(Some(1.));
        let mut cx = TestAppContext::builder().with_text_system(gpui_platform::current_text_system()).build();
        let handle = cx.open_window(size(px(480.), px(320.)), screen_view).into();
        cx.update_window(handle, |_, window, cx| window.draw(cx).clear(cx)).unwrap();
        cx.run_until_parked();
        GOT.take();
        Self { cx, handle, time: 1. }
    }

    fn touch(&mut self, phase: TouchPhase, x: f32, y: f32) -> Vec<Got> {
        let event = TouchEvent { id: TouchId(1), phase, position: gpui::point(px(x), px(y)), ..Default::default() };
        self.cx.update_window(self.handle, |_, window, cx| window.dispatch_event(PlatformInput::Touch(event), cx)).unwrap();
        GOT.take()
    }

    fn wait(&mut self, milliseconds: u64) -> Vec<Got> {
        self.time += milliseconds as f64 / 1000.;
        TEST_TIME.set(Some(self.time));
        self.cx.advance_clock(Duration::from_millis(milliseconds));
        self.cx.run_until_parked();
        GOT.take()
    }

    fn frame(&mut self) -> Vec<Got> {
        self.wait(16);
        self.cx.update_window(self.handle, |_, window, cx| window.run_next_frame_callbacks(cx)).unwrap();
        GOT.take()
    }

    fn flick(&mut self, pause: u64) -> Vec<Got> {
        let mut seen = self.touch(Started, 300., 300.);
        for y in [280., 260., 240., 220.] {
            self.wait(10);
            seen.extend(self.touch(Moved, 300., y));
        }
        self.wait(pause);
        seen.extend(self.touch(Ended, 300., 220.));
        seen
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        loom_host_on_finger(nothing);
        loom_input_observe(unnoticed);
        SCROLL_START.set(None);
        LIFT.set(None);
        STEP.set(None);
        TEST_TIME.set(None);
        LIFT_IS_TAKEN.set(false);
        forget();
    }
}

#[test]
fn a_finger_drags_what_the_screen_claims_and_scrolls_the_rest() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    NOTICED.set(0);
    assert_eq!(screen.touch(Started, 50., 50.), [Finger(0, 50.)]);
    assert_eq!(screen.touch(Moved, 80., 90.), [Finger(2, 80.)]);
    assert_eq!(NOTICED.get(), 2);
    assert_eq!(screen.wait(600), []);
    assert_eq!(screen.touch(Ended, 90., 90.), [Finger(3, 90.)]);

    assert_eq!(screen.touch(Started, 50., 50.), [Finger(0, 50.)]);
    assert_eq!(screen.touch(Cancelled, 50., 50.), [Finger(4, 50.)]);

    assert_eq!(screen.touch(Started, 150., 50.), [Finger(0, 150.)]);
    assert_eq!(screen.wait(500), [Finger(1, 150.)]);
    assert_eq!(screen.touch(Moved, 150., 90.), [Finger(2, 150.)]);
    assert_eq!(screen.touch(Ended, 150., 90.), [Finger(3, 150.)]);

    assert_eq!(screen.touch(Started, 150., 50.), [Finger(0, 150.)]);
    assert_eq!(screen.touch(Moved, 150., 90.), [Start, Scroll(32.)]);
    assert_eq!(screen.touch(Ended, 150., 90.), [Lift]);

    assert_eq!(screen.touch(Started, 300., 50.), [Finger(0, 300.)]);
    assert_eq!(screen.touch(Ended, 300., 50.), [Mouse(1), Mouse(2)]);
    assert_eq!(screen.touch(Started, 300., 50.), [Finger(0, 300.)]);
    assert_eq!(screen.wait(500), [Finger(1, 300.)]);
    assert_eq!(screen.touch(Ended, 300., 50.), [Mouse(1), Mouse(2)]);
}

#[test]
fn a_finger_turns_the_input_method_of_an_offered_field_off() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    let accepts = |screen: &mut Screen| screen.cx.update_window(screen.handle, |_, window, cx| field::Session(7).accepts_text_input(window, cx)).unwrap();
    field::loom_host_offer_field(7);
    assert!(accepts(&mut screen));
    screen.touch(Started, 300., 50.);
    screen.touch(Ended, 300., 50.);
    assert!(!accepts(&mut screen));
    field::loom_host_field(7, c"a".into(), false, 1, 1, u32::MAX, u32::MAX, 0., 0., 1., 16.);
    assert!(accepts(&mut screen), "the field took the keyboard");
    field::loom_host_offer_field(7);
    let moved = MouseMoveEvent { position: gpui::point(px(20.), px(20.)), pressed_button: None, modifiers: Modifiers::default() };
    screen.cx.update_window(screen.handle, |_, window, cx| window.dispatch_event(PlatformInput::MouseMove(moved), cx)).unwrap();
    assert!(accepts(&mut screen), "a mouse came");
    field::reset();
}

#[test]
fn a_flick_of_a_finger_glides_once() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    let pan = [Finger(0, 300.), Start, Scroll(-12.), Scroll(-20.), Scroll(-20.), Scroll(-20.), Lift];
    assert_eq!(screen.flick(0), pan);
    let mut travelled = 0.;
    let mut rests = false;
    for _ in 0..600 {
        match screen.frame()[..] {
            [Glide(dy)] if dy < 0. => travelled += dy,
            [Glide(last), Glide(0.)] if last < 0. => rests = true,
            [Glide(0.)] => rests = true,
            [] if rests => break,
            ref other => panic!("{other:?} after {travelled}"),
        }
    }
    assert!(rests);
    assert!(travelled < -300., "{travelled}");
}

#[test]
fn a_finger_that_rested_before_it_left_does_not_glide() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    assert_eq!(screen.flick(45).last(), Some(&Lift));
    for _ in 0..4 {
        assert_eq!(screen.frame(), []);
    }
}

#[test]
fn a_finger_that_catches_a_glide_ends_it() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    screen.flick(0);
    assert!(matches!(screen.frame()[..], [Glide(dy)] if dy < 0.));
    assert_eq!(screen.touch(Started, 50., 50.), [Glide(0.), Start]);
    assert_eq!(screen.frame(), []);
    assert_eq!(screen.touch(Moved, 50., 60.), [Scroll(10.)]);
    assert_eq!(screen.touch(Ended, 50., 60.), [Lift]);
}

#[test]
fn a_flick_that_the_screen_carries_on_gets_no_glide_of_gpui() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    LIFT_IS_TAKEN.set(true);
    assert_eq!(screen.flick(0).last(), Some(&Lift));
    for _ in 0..600 {
        assert_eq!(screen.frame(), []);
    }
}

impl Screen {
    fn scroll_event(&mut self, delta: ScrollDelta, touch_phase: TouchPhase) -> Vec<Got> {
        let event = ScrollEvent {
            position: gpui::point(px(100.), px(50.)),
            delta,
            touch_phase,
            ..Default::default()
        };
        self.cx.update_window(self.handle, |_, window, cx| window.dispatch_event(PlatformInput::Scroll(event), cx)).unwrap();
        GOT.take()
    }

    fn trackpad_move(&mut self, dy: f32, times: usize) -> Vec<Got> {
        let mut seen = Vec::new();
        for _ in 0..times {
            self.wait(8);
            seen.extend(self.scroll_event(ScrollDelta::Pixels(gpui::point(px(0.), px(dy))), Moved));
        }
        self.wait(8);
        seen
    }

    fn trackpad_lift(&mut self) -> Vec<Got> {
        self.scroll_event(ScrollDelta::Pixels(gpui::point(px(0.), px(0.))), Ended)
    }

    fn trackpad_flick(&mut self, dy: f32) -> Vec<Got> {
        let mut seen = self.trackpad_move(dy, 12);
        seen.extend(self.trackpad_lift());
        seen
    }

    fn run_frames(&mut self, frames: usize) -> Vec<Got> {
        let mut seen = Vec::new();
        for _ in 0..frames {
            seen.extend(self.frame());
        }
        seen
    }
}

fn glide_travel(events: &[Got]) -> f32 {
    events.iter().filter_map(|event| match *event {
        Glide(dy) => Some(dy),
        _ => None,
    }).sum()
}

#[test]
fn a_fast_lift_carries_velocity_to_the_edge_and_a_still_lift_does_not() {
    let _guard = media::tests::exclusive();
    for synthetic in [false, true] {
        let mut screen = Screen::open();
        GLIDES_AFTER_LIFT.set(Some(synthetic));
        LIFT_IS_TAKEN.set(true);
        assert_eq!(screen.trackpad_flick(-16.).last(), Some(&Lift));
        let (x, y) = VELOCITY.get();
        assert_eq!(x, 0.);
        assert!(y > 1000., "{y}");
        assert_eq!(screen.run_frames(20), []);
        screen.trackpad_move(-16., 12);
        screen.wait(100);
        assert_eq!(screen.trackpad_lift(), [Lift]);
        assert_eq!(VELOCITY.get(), (0., 0.));
        assert_eq!(screen.run_frames(20), []);
        LIFT_IS_TAKEN.set(false);
        screen.trackpad_flick(-16.);
        if synthetic {
            assert!(glide_travel(&screen.run_frames(2)) < 0.);
        } else {
            assert_eq!(screen.run_frames(2), []);
            assert_eq!(screen.trackpad_move(-4., 1), [Glide(-4.)]);
        }
    }
}

#[test]
fn a_wheel_does_not_glide() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    GLIDES_AFTER_LIFT.set(Some(true));
    let mut scrolled = 0.;
    for _ in 0..5 {
        screen.wait(16);
        for event in screen.scroll_event(ScrollDelta::Lines(gpui::point(0., -1.)), Moved) {
            if let Scroll(dy) = event {
                scrolled += dy;
            }
        }
    }
    assert_eq!(scrolled, -200.);
    assert_eq!(screen.run_frames(90), []);
    let moved = screen.trackpad_move(-16., 12);
    assert_eq!(moved.iter().filter(|e| matches!(e, Scroll(dy) if *dy == -16.)).count(), 12);
    assert_eq!(screen.run_frames(90), []);
    assert_eq!(screen.trackpad_lift(), [Lift]);
    assert_eq!(screen.run_frames(90), []);
}

#[test]
fn a_trackpad_glide_that_is_caught_or_turned_stays_there() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    GLIDES_AFTER_LIFT.set(Some(true));
    assert_eq!(screen.trackpad_flick(-32.).last(), Some(&Lift));
    let first = screen.run_frames(6);
    assert!(glide_travel(&first) < -200., "{first:?}");
    let click = MouseDownEvent {
        button: MouseButton::Left,
        position: gpui::point(px(100.), px(50.)),
        click_count: 1,
        ..Default::default()
    };
    screen.cx.update_window(screen.handle, |_, window, cx| window.dispatch_event(PlatformInput::MouseDown(click), cx)).unwrap();
    assert_eq!(GOT.take(), [Glide(0.), Mouse(1)]);
    assert_eq!(screen.run_frames(90), []);
    assert_eq!(screen.trackpad_flick(-32.).last(), Some(&Lift));
    assert!(glide_travel(&screen.run_frames(6)) < -200.);
    let turned = screen.trackpad_move(4., 6);
    assert_eq!(turned, [Glide(0.), Scroll(4.), Scroll(4.), Scroll(4.), Scroll(4.), Scroll(4.), Scroll(4.)]);
    assert_eq!(screen.trackpad_lift(), [Lift]);
    let reverse = screen.run_frames(90);
    assert!(glide_travel(&reverse) > 50., "{reverse:?}");
    assert_eq!(reverse.last(), Some(&Glide(0.)));
}

#[test]
fn a_trackpad_flick_tells_the_screen_its_momentum_and_its_end() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    GLIDES_AFTER_LIFT.set(Some(true));
    let initial = screen.trackpad_flick(-16.);
    assert_eq!(initial.iter().filter(|e| **e == Lift).count(), 1);
    let glided = screen.run_frames(90);
    let steps = glided.iter().filter(|e| matches!(e, Glide(dy) if *dy < 0.)).count();
    assert!(steps > 20, "{glided:?}");
    assert_eq!(glided.last(), Some(&Glide(0.)));
    assert_eq!(screen.run_frames(10), []);
}

#[test]
fn a_finger_ends_a_trackpad_glide_that_runs() {
    let _guard = media::tests::exclusive();
    for touches in [false, true] {
        let mut screen = Screen::open();
        GLIDES_AFTER_LIFT.set(Some(true));
        assert_eq!(screen.trackpad_flick(-16.).last(), Some(&Lift));
        if touches {
            assert_eq!(screen.touch(Started, 100., 100.), [Glide(0.), Finger(0, 100.)]);
        }
        let glided = screen.run_frames(30);
        assert_eq!(glide_travel(&glided) < -50., !touches, "touches={touches} {glided:?}");
    }
}

#[test]
fn a_trackpad_glide_stops_on_key_wheel_cancel_resize_and_taken_lift() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    GLIDES_AFTER_LIFT.set(Some(true));

    screen.trackpad_flick(-32.);
    assert!(glide_travel(&screen.run_frames(2)) < 0.);
    let press = KeyDownEvent { keystroke: Keystroke::parse("a").unwrap(), is_held: false, prefer_character_input: false };
    screen.cx.update_window(screen.handle, |_, window, cx| window.dispatch_event(PlatformInput::KeyDown(press), cx)).unwrap();
    assert!(GOT.take().contains(&Glide(0.)));
    assert_eq!(screen.run_frames(10), []);

    screen.trackpad_flick(-32.);
    assert!(glide_travel(&screen.run_frames(2)) < 0.);
    assert_eq!(screen.scroll_event(ScrollDelta::Lines(gpui::point(0., -1.)), Moved), [Glide(0.), Scroll(-40.)]);
    assert_eq!(screen.run_frames(10), []);

    screen.trackpad_flick(-32.);
    assert!(glide_travel(&screen.run_frames(2)) < 0.);
    assert_eq!(screen.scroll_event(ScrollDelta::Pixels(gpui::point(px(0.), px(0.))), Cancelled), [Glide(0.)]);
    assert_eq!(screen.run_frames(10), []);

    screen.trackpad_flick(-32.);
    assert!(glide_travel(&screen.run_frames(2)) < 0.);
    screen.cx.platform().window(screen.handle).unwrap().simulate_resize(size(px(520.), px(360.)));
    assert_eq!(GOT.take(), [Glide(0.)]);
    assert_eq!(screen.run_frames(10), []);

    LIFT_IS_TAKEN.set(true);
    assert_eq!(screen.trackpad_flick(-32.).last(), Some(&Lift));
    assert_eq!(screen.run_frames(10), []);
    LIFT_IS_TAKEN.set(false);

    GLIDES_AFTER_LIFT.set(Some(false));
    assert_eq!(screen.trackpad_flick(-32.).last(), Some(&Lift));
    assert_eq!(screen.run_frames(10), []);
}
