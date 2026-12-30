use super::*;
use crate::desktop::stage::navigation::{self, LoomPageTrack};

thread_local! {
    static PAGES: Cell<[u64; 3]> = const { Cell::new([0; 3]) };
    static PUSH: Cell<bool> = const { Cell::new(true) };
    static DARK: Cell<bool> = const { Cell::new(false) };
    static PROGRESS: Cell<f32> = const { Cell::new(0.) };
    static GLASS: Cell<bool> = const { Cell::new(false) };
    static ANIMATED: Cell<bool> = const { Cell::new(false) };
    static CHANGED: Cell<bool> = const { Cell::new(false) };
}

fn page_slide(i: usize, time: f64) -> LoomPageTrack {
    let target = if PUSH.get() { [-40., 0.] } else { [0., 120.] };
    LoomPageTrack { view: i as u64 + 1, layer: i as u64, time, target: target[i], first: i, end: i+1,
        width: 120., height: 90., views: 2, tracks: 2, ..Default::default() }
}

extern "C" fn navigation_frame(_: f32, _: f32, scale: f32, time: f64) {
    STAGED.set(STAGED.get() + 1);
    let [root, a, b] = PAGES.get();
    for i in 0..2 {
        let track = page_slide(i, time);
        let offset = [40., 120.][i] * if PUSH.get() { 1. } else { -1. };
        if !navigation::test_track(track, offset, 0., 1.) { break; }
    }
    if root == 0 {
        for i in 0..2 {
            navigation::mark(1 << i);
            page(i, 0., time);
        }
        return;
    }
    let tick = [b"LPI0".as_slice(), &time.to_le_bytes()].concat();
    for page in [root, a, b] {
        assert_eq!(loom_bridge::loom_page_advance(page, tick.as_ptr(), tick.len()).state, 0);
    }
    loom_host_page_begin();
    assert!(loom_host_page_child(c"one".into(), a, 0, false));
    assert!(loom_host_page_child(c"two".into(), b, 0, false));
    assert!(loom_host_page_place(root, 120., 90., scale, 0., 0., 1., 1., false, 0));
}

fn page(i: usize, x: f32, time: f64) {
    let dark = DARK.get();
    let page = if dark { [0x182534ff, 0x243848ff] } else { [0xe2edfaff, 0xfff7efff] };
    for part in [
        Part::ClipOpen([x, 0., 120., 90.]),
        Part::Block([x, 0., 120., 90.], 0., page[i]),
        Part::Shadow([x+28., 18., 60., 42.], 0x30405060),
        Part::Block([x+28., 18., 60., 42.], 7., if i == 0 && CHANGED.get() { COLORS[0] } else { COLORS[2] }),
        Part::Text(i, [x+30., 40., 1.], 1., 0),
        Part::Frost([x+39., 32., 36., 16.], 5., 0.8),
    ] { show(&part, time); }
    if GLASS.get() { navigation::test_glass(x, dark, 1.); }
    if ANIMATED.get() && i == 0 { wheel(x+48., 70., time, EVERY, &COLORS); }
    loom_clip_pop();
}

fn advance(stand: &mut Stand, time: f64) {
    let before = TEST_TIME.replace(Some(time)).unwrap();
    stand.cx.advance_clock(Duration::from_secs_f64(time - before));
    stand.cx.run_until_parked();
    stand.tick(RequestFrameOptions { bypass_inactive_throttling: true, ..Default::default() });
}

#[test]
fn navigation_keeps_hosted_pages() {
    let _guard = exclusive();
    let pages = [
        r##"ZStack(alignment: .topLeading) { for id in ["one", "two"] key id { ZStack { Media(id).frame(width: 120, height: 90) }.frame(width: 120, height: 90).clip() } }.fillWidth().fillHeight()"##,
        r##"ZStack { Rect().fill("#ff0000")
}.fillWidth().fillHeight()"##,
        r##"ZStack { Rect().fill("#007aff")
}.fillWidth().fillHeight()"##,
    ].map(|s| {
        use loom_compiler::{Options, Trust, libraries::Libraries};
        let options = Options { trust: Trust::App, prelude: None, libraries: &Libraries::standard(), resolver: None, source_id: None, lints: false, pixels: false };
        let bytes = loom_compiler::compile(s, &options).unwrap().document.encoded().unwrap();
        let config = tests::page_config(1., 0, &[]);
        let page = loom_bridge::loom_page_open(bytes.as_ptr(), bytes.len(), 2, config.as_ptr(), config.len());
        assert_eq!(page.state, 0, "{s}");
        page.id
    });
    PAGES.set(pages);
    let mut stand = stand_for(navigation_frame, 1.);
    let before = stand.painted();
    let paints = painted_items();
    assert_eq!(retained().0, 2 * 120 * 90 * 4);
    for i in 1..=90 {
        advance(&mut stand, 10. + f64::from(i)/90.);
        assert_eq!(stand.painted(), (before.0, before.1+i));
        assert_eq!(painted_items(), paints);
        if i < 90 { assert_eq!(retained(), (2 * 120 * 90 * 4, 0)); }
    }
    assert_eq!(retained(), (0, 0));
    drop(stand);
    for page in PAGES.take() { assert!(loom_bridge::loom_bridge_free(page)); }
}

#[test]
fn navigation_slides_on_the_gpu() {
    let _guard = exclusive();
    for (glass, scale) in [(false, 1.), (false, 2.), (true, 2.)] {
        GLASS.set(glass);
        for dark in [false, true] {
            DARK.set(dark);
            for push in [true, false] {
                PUSH.set(push);
                let expected = [0., 0.25, 0.5, 0.75, 1.].map(|t| {
                    PROGRESS.set(if push { t } else { 1. - t });
                    stand_for(reference, scale).pixels()
                });
                let mut stand = stand_for(navigation_frame, scale);
                let before = stand.painted();
                assert_eq!(retained().0, 2 * (120. * 90. * 4. * scale * scale) as u64);
                for (i, pixels) in expected.into_iter().enumerate() {
                    if i > 0 { advance(&mut stand, 10. + i as f64 / 4.); }
                    let got = stand.pixels();
                    let wrong = got.chunks_exact(4).zip(pixels.chunks_exact(4)).filter(|(a, b)| a != b).count();
                    assert_eq!(wrong, 0, "{:?} {:?} {:?} push {push} night {dark} scale {scale} step {i}", &got[..4], &pixels[..4], retained());
                    assert_eq!(stand.painted().0, before.0);
                }
                assert_eq!(retained(), (0, 0));
            }
        }
    }
}

fn retained() -> (u64, usize) {
    SHOWN.with_borrow(|s| s.as_ref().unwrap().scene.layer_stats())
}

extern "C" fn reference(_: f32, _: f32, _: f32, time: f64) {
    let f = PROGRESS.get();
    page(0, -40.*f, time);
    page(1, 120.*(1.-f), time);
}

#[test]
fn a_message_replaces_just_its_layer_at_the_current_offset() {
    let _guard = exclusive();
    PROGRESS.set(0.25);
    CHANGED.set(true);
    let expected = stand_for(reference, 1.).pixels();
    CHANGED.set(false);
    let mut stand = stand_for(navigation_frame, 1.);
    let _ = stand.pixels();
    advance(&mut stand, 10.25);
    assert!(stand.pixels() != expected);
    CHANGED.set(true);
    stand.change(&[]);
    assert_eq!(retained().1, 1);
    assert!(stand.pixels() == expected);
    advance(&mut stand, 10.5);
    assert_eq!(retained().1, 0);
}

#[test]
fn a_playing_part_replaces_just_its_layer() {
    let _guard = exclusive();
    ANIMATED.set(true);
    let mut stand = stand_for(navigation_frame, 1.);
    let before = stand.painted();
    let _ = stand.pixels();
    advance(&mut stand, 10.25);
    assert_eq!(retained(), (3 * 120 * 90 * 4, 1));
    assert_eq!(stand.painted().0, before.0);
}

fn stand_for(draw: extern "C" fn(f32, f32, f32, f64), scale: f32) -> Stand {
    #[cfg(target_os = "macos")]
    return Stand::using(draw, scale, || Ok(Some(Box::new(gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?))));
    #[cfg(not(target_os = "macos"))]
    Stand::of(draw, scale)
}

extern "C" fn layered(width: f32, height: f32, _: f32, time: f64) {
    STAGED.set(STAGED.get() + 1);
    let mut offered = true;
    for (i, first, end, fades, from, to, target) in [
        (0, 1, 2, true, 0., 0.5, 0.),
        (1, 0, 2, false, 120., 0., -120.),
        (2, 2, 3, false, 360., 0., 0.),
    ] {
        let spec = LoomPageTrack { view: i, layer: i, time, first, end, property: if fades { 2 } else { 0 }, target, views: 3, tracks: 3,
            width: width.into(), height: height.into(), ..Default::default() };
        if !navigation::test_track(spec, from, to, 1.) {
            offered = false;
            break;
        }
    }
    block(0., 0., width, height, 0xffffffff);
    for (i, mask) in [2, 3, 4].into_iter().enumerate() {
        if offered { navigation::mark(mask); }
        block(0., 0., width, height, [0x142235ff, 0x000000ff, 0xf6f7f8ff][i]);
        if i != 1 {
            for row in 0..12 {
                let y = row as f32 * 62.;
                show(&Part::Block([8., y+4., 48., 48.], 24., COLORS[row % COLORS.len()]), time);
                show(&Part::Text(row % 4, [64., y+12., 1.], 1., 0), time);
            }
        }
    }
}

#[test]
fn nested_pages_hold_only_moving_textures_and_let_go_at_the_end() {
    let _guard = exclusive();
    let mut stand = stand_for(layered, 3.);
    stand.cx.platform().window(stand.window).unwrap().simulate_resize(size(px(360.), px(800.)));
    stand.repaint();
    let before = stand.painted();
    let paints = painted_items();
    let peak = retained().0;
    assert_eq!(peak, 31_104_000);
    for tick in 1..=90 {
        advance(&mut stand, 10. + f64::from(tick) / 90.);
        assert_eq!(stand.painted(), (before.0, before.1 + tick));
        assert_eq!(painted_items(), paints);
        assert_eq!(retained(), (if tick == 90 { 0 } else { peak }, 0));
    }
    stand.cx.platform().window(stand.window).unwrap().simulate_resize(size(px(720.), px(1600.)));
    TEST_TIME.set(Some(10.));
    stand.repaint();
    assert_eq!(retained(), (0, 0));
    assert!(painted_items() > paints);
}

extern "C" fn dragging(_: f32, _: f32, _: f32, time: f64) {
    STAGED.set(STAGED.get() + 1);
    for i in 0..2 {
        let track = LoomPageTrack { extent: 120., active: i == 1, depth: 3., inverted: true, previous_x: -40.,
            target: [-40., 0.][i], ..page_slide(i, time) };
        assert!(navigation::offer(track));
        navigation::mark(1 << i);
        page(i, 0., time);
    }
}

#[test]
fn the_finger_drives_the_pages_until_lift_without_repainting() {
    let _guard = exclusive();
    for night in [false, true] {
        DARK.set(night);
        let mut stand = stand_for(dragging, 2.);
        let before = stand.painted();
        let paints = painted_items();
        let start = stand.pixels();
        let mut distance = 0.;
        for frame in 1..=90 {
            let delta = if frame <= 65 { 1. } else { -0.75 };
            distance += delta;
            TEST_TIME.set(Some(10. + f64::from(frame)/90.));
            frame_log::system::open(true);
            stand.cx.update_window(stand.window, |_, window, cx| {
                let event = ScrollEvent { position: gpui::point(px(42.), px(48.)), touch_phase: gpui::TouchPhase::Moved,
                    source: gpui::ScrollSource::Touch, delta: ScrollDelta::Pixels(gpui::point(px(delta), px(0.))), ..Default::default() };
                scroll_event(&event, window, cx);
            }).unwrap();
            stand.cx.run_until_parked();
            stand.tick(RequestFrameOptions { bypass_inactive_throttling: true, ..Default::default() });
            assert_eq!(frame_log::system::lines(), ["[Scroll] measured=0 arranged=0 recorded=0 replayed=0 placed=0 painted=0"]);
            frame_log::system::open(false);
            let sample = loom_host_scroll_modifiers();
            assert!(sample.tracked);
            assert_eq!(sample.distance, f64::from(distance));
            assert_eq!(stand.painted(), (before.0, before.1 + frame));
            assert_eq!(painted_items(), paints);
            assert_eq!(retained(), (2 * 240 * 180 * 4, 0));
            if frame == 60 { assert!((sample.velocity - 90.).abs() < 0.001); }
        }
        assert!((loom_host_scroll_modifiers().velocity + 67.5).abs() < 0.001);
        assert!(stand.pixels() != start);
        let stopped = stand.painted();
        for _ in 0..5 { stand.tick(RequestFrameOptions::default()); }
        assert_eq!(stand.painted(), stopped);
    }
}

#[path = "surface_tests.rs"]
mod surface_tests;
