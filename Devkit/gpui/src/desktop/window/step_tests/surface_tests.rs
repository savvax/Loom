use super::*;
use loom_animation_clock::{Kind, Preset, Timing};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Surface { Modal, Sheet, Alert, Popover, Toast, Menu, Input, Keyboard }

use Surface::*;

thread_local! {
    static SURFACE: Cell<Surface> = const { Cell::new(Modal) };
    static CLOSING: Cell<bool> = const { Cell::new(false) };
    static REFERENCE: Cell<Option<f64>> = const { Cell::new(None) };
}

fn tracks(surface: Surface, closing: bool) -> Vec<(u8, f64, f64, Timing)> {
    let ease = |d| Timing::new(Kind::Timing(Preset::EaseOut), d, 0.);
    let linear = |d| Timing::new(Kind::Timing(Preset::Linear), d, 0.);
    let spring = |d| Timing::new(Kind::Spring { mass: 3., stiffness: 1000., damping: 500., spring_duration: 0.5 }, d, 0.);
    let fade = |t| if closing { (2, 1., 0., t) } else { (2, 0., 1., t) };
    let slide = |y, t| if closing { (1, 0., y, t) } else { (1, y, 0., t) };
    match surface {
        Modal | Alert if closing => vec![fade(ease(0.25))],
        Modal => vec![fade(ease(0.15)), (2, 0.1, 1., spring(0.25)), slide(100., spring(0.2))],
        Alert => vec![fade(ease(0.15)), (2, 0.1, 1., spring(0.25))],
        Sheet => vec![fade(ease(0.2)), slide(44., ease(0.2))],
        Popover => vec![fade(ease(0.2))],
        Toast => vec![fade(linear(0.2))],
        Menu => vec![fade(if closing { linear(0.2) } else { ease(0.2) })],
        Input => vec![if closing { (3, 28., 12., ease(0.2)) } else { (3, 12., 28., ease(0.2)) }, slide(16., ease(0.2))],
        Keyboard => vec![slide(36., ease(0.25))],
    }
}

extern "C" fn overlay(w: f32, h: f32, scale: f32, time: f64) {
    STAGED.set(STAGED.get() + 1);
    let surface = SURFACE.get();
    let tracks = tracks(surface, CLOSING.get());
    let dim = matches!(surface, Modal | Alert | Sheet);
    let reference = REFERENCE.get();
    let (mut y, mut alpha, mut shade) = (0., 1., 1.);
    let mut height = 28.;
    let mut mask = 0;
    for (index, &(property, from, to, timing)) in tracks.iter().enumerate() {
        let first = if dim && index > 0 { 2 } else { 1 };
        let end = if dim && index == 0 && tracks.len() > 1 { 2 } else { 3 };
        if end == 3 { mask |= 1 << index; }
        if let Some(t) = reference {
            let fraction = if t >= timing.duration { 1. } else { timing.progress(t) };
            let value = (from + (to-from) * fraction) as f32;
            if property == 1 { y = (value * scale).round() / scale; }
            else if property == 3 { height = (value * scale).round() / scale; }
            else if end == 2 { shade = value; }
            else { alpha = value; }
        } else {
            let mut track = LoomPageTrack { time, property, first, end, view: first as u64, layer: index as u64, base: if property == 3 { 60. } else { 0. },
                width: w.into(), height: h.into(), views: 3, tracks: tracks.len(), ..Default::default() };
            if surface == Sheet && property == 1 {
                (track.grip_left, track.grip_width, track.base, track.target) = (16., 88., 46., 46.);
            }
            if !navigation::test_timing(track, from, to, timing) { return; }
        }
    }
    let dark = DARK.get();
    loom_quad(0., 0., w, h, 0., 0., 0., 0., if dark { 0x132337ff } else { 0xdce8f4ff }, 0., 0);
    for row in 0..5 {
        let top = 3. + row as f32 * 18.;
        block(2., top, 13., 13., COLORS[row]);
        show(&Part::Text(row, [19., top+9., 1.], 1., 0), time);
    }
    let group = dim && tracks.len() == 1 && alpha > 0. && alpha < 1.;
    if alpha <= 0. && tracks.len() == 1 { return; }
    if group { assert!(loom_fade_begin()); }
    if dim {
        if reference.is_none() { navigation::mark(1); }
        loom_quad(0., 0., w, h, 0., 0., 0., 0., (102. * shade).round() as u32, 0., 0);
    }
    if reference.is_none() && (!dim || mask != 1) { navigation::mark(mask); }
    if alpha <= 0. { return; }
    if surface == Menu {
        navigation::test_glass(0., dark, alpha);
        return;
    }
    let top = y + match surface { Sheet => 46., Input => 60., Keyboard => 34., Toast => 55., _ => 20. };
    if top >= h { return; }
    if !group && alpha < 1. { assert!(loom_fade_begin()); }
    if surface == Input { loom_clip_push(0., top, w, height); }
    block(16., top, 88., 44., if dark { 0x273b50ff } else { 0xfff4ebff });
    block(22., top+6., 60., 10., if CHANGED.get() { COLORS[0] } else { COLORS[2] });
    show(&Part::Text(2, [25., top+14., 1.], 1., 0), time);
    if surface == Input { loom_clip_pop(); }
    if alpha < 1. { assert!(loom_fade_end(alpha)); }
}

#[test]
fn overlays_keep_the_underlying_page_and_present_without_host_work() {
    let _guard = exclusive();
    for surface in [Sheet, Modal, Popover, Toast, Alert, Input, Keyboard, Menu] {
        SURFACE.set(surface);
        for closing in [false, true] {
            CLOSING.set(closing);
            let duration = tracks(surface, closing).iter().map(|t| t.3.duration).fold(0., f64::max);
            for dark in [false, true] {
                DARK.set(dark);
                let pictures = [0., 0.5, 1.].map(|fraction| {
                    REFERENCE.set(Some(duration * fraction));
                    stand_for(overlay, 2.).pixels()
                });
                REFERENCE.set(None);
                let mut stand = stand_for(overlay, 2.);
                let before = stand.painted();
                let paints = painted_items();
                assert!(retained().0 > 0, "{surface:?}");
                for tick in 0..=18 {
                    if tick > 0 {
                        advance(&mut stand, 10. + duration * f64::from(tick) / 18.);
                        assert_eq!(stand.painted(), (before.0, before.1 + tick));
                        assert_eq!(painted_items(), paints);
                        assert_eq!(retained().1, 0);
                    }
                    if tick % 9 == 0 {
                        let got = stand.pixels();
                        let expected = &pictures[tick as usize / 9];
                        let difference = got.iter().zip(expected).map(|(a, b)| a.abs_diff(*b)).max();
                        assert_eq!(got.len(), expected.len());
                        assert!(matches!(difference, Some(0..=1)), "{surface:?} close {closing} dark {dark} tick {tick}: {difference:?}");
                    }
                }
                assert_eq!(retained(), (0, 0));
            }
        }
    }
}

#[test]
fn a_sheet_captures_just_its_rectangle_and_the_page_without_a_dimming_texture() {
    extern "C" fn sheet(w: f32, h: f32, _: f32, time: f64) {
        for (index, property) in [2, 1].into_iter().enumerate() {
            let track = LoomPageTrack { time, property, first: index + 1, end: index + 2, view: index as u64,
                width: w.into(), height: h.into(), views: 3, tracks: 2, ..Default::default() };
            if !navigation::test_track(track, 0., 1., 1.) { return; }
        }
        loom_quad(0., 0., w, h, 0., 0., 0., 0., 0xffffffff, 0., 0);
        for row in 0..4 { block(2., 2. + 8. * row as f32, 6., 6., 0xffffffff); }
        navigation::mark(1);
        loom_quad(0., 0., w, h, 0., 0., 0., 0., 0x00000066, 0., 0);
        navigation::mark(2);
        block(16., 46., 88., 44., 0x00ff00ff);
    }
    let _guard = exclusive();
    let mut stand = stand_for(sheet, 2.);
    let cost = (120 * 90 + 92 * 46) * 4 * 4;
    assert_eq!(retained(), (cost, 2));
    assert!(cost < 240 * 180 * 6);
    let first = stand.pixels();
    advance(&mut stand, 10.5);
    assert_eq!(retained(), (cost, 0));
    let halfway = stand.pixels();
    assert_ne!(&first[..4], &halfway[..4]);
    assert_eq!(&halfway[240 * 130 * 4..][400..404], &[0, 255, 0, 255]);
}

#[test]
fn a_refresh_after_the_first_draw_reuses_the_page_and_the_sheet() {
    let _guard = exclusive();
    SURFACE.set(Sheet);
    let mut stand = stand_for(overlay, 2.);
    let initial = stand.pixels();
    assert_eq!(retained().1, 2);
    let paints = painted_items();
    stand.change(&[]);
    assert_eq!(retained().1, 0);
    assert_eq!(painted_items(), paints);
    assert!(stand.pixels() == initial);
    advance(&mut stand, 10.1);
    assert!(stand.pixels() != initial);
}

#[test]
fn new_sheet_content_replaces_one_texture_without_restarting_the_slide() {
    let _guard = exclusive();
    SURFACE.set(Sheet);
    CHANGED.set(true);
    REFERENCE.set(Some(0.1));
    let expected = stand_for(overlay, 2.).pixels();
    REFERENCE.set(None);
    CHANGED.set(false);
    let mut stand = stand_for(overlay, 2.);
    let _ = stand.pixels();
    advance(&mut stand, 10.05);
    let before_update = stand.pixels();
    CHANGED.set(true);
    stand.change(&[]);
    assert_eq!(retained().1, 1);
    assert!(stand.pixels() != before_update);
    let before = stand.painted();
    advance(&mut stand, 10.1);
    assert_eq!(stand.painted().0, before.0);
    assert_eq!(retained().1, 0);
    let got = stand.pixels();
    assert_eq!(got.len(), expected.len());
    assert!(got.iter().zip(&expected).all(|(a,b)| a.abs_diff(*b) <= 1));
}

#[test]
fn a_drag_can_outlive_the_entrance_and_settle_without_host_frames() {
    use gpui::TouchPhase::*;
    let _guard = exclusive();
    SURFACE.set(Sheet);
    let mut stand = stand_for(overlay, 2.);
    let _ = stand.pixels();
    advance(&mut stand, 10.1);
    let before = stand.painted();
    let paints = painted_items();
    let start_position = gpui::point(px(50.), px(70.));
    let drag = |stand: &mut Stand, phase, y, at| {
        let event = gpui::TouchDragEvent { phase, start_position, position: gpui::point(px(50.), px(y)) };
        TEST_TIME.set(Some(at));
        frame_log::system::open(true);
        stand.cx.update_window(stand.window, |_, window, cx| assert!(contact::drag_sheet(&event, window, cx))).unwrap();
        stand.tick(RequestFrameOptions { bypass_inactive_throttling: true, ..Default::default() });
        assert_eq!(frame_log::system::lines(), ["[Scroll] measured=0 arranged=0 recorded=0 replayed=0 placed=0 painted=0"]);
        frame_log::system::open(false);
        assert_eq!(retained().1, 0);
        assert_eq!(stand.painted().0, before.0);
        assert_eq!(painted_items(), paints);
        stand.pixels()
    };
    let first = drag(&mut stand, Started, 70., 10.1);
    let moved = drag(&mut stand, Moved, 76., 10.12);
    assert!(moved != first);
    advance(&mut stand, 10.3);
    assert!(next_look().is_none());
    let held = stand.pixels();
    assert!(drag(&mut stand, Moved, 79., 10.32) != held);
    drag(&mut stand, Ended, 79., 10.33);
    for i in 1..=10 {
        advance(&mut stand, 10.33 + f64::from(i) * 0.02);
        assert_eq!(stand.painted().0, before.0);
        assert_eq!(painted_items(), paints);
    }
    assert_eq!(retained(), (0, 0));
}
