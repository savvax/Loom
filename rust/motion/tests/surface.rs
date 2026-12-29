#![forbid(unsafe_code)]

use Step::*;
use loom_motion::{Point, Rect, Size, surface::*};

#[derive(Clone, Copy)]
enum Step {
    Down(f64, f64),
    Move(f64, f64),
    Up(f64, f64),
    Wait(f64),
    Open,
    Dismiss,
    Toggle,
}

const SOURCE: Rect = Rect::new(314., 278., 54., 54.);
const DESTINATION: Rect = Rect::new(118., 278., 250., 230.);
const PRESS: Step = Down(341., 305.);
const RELEASE: Step = Up(341., 305.);

type Event = (bool, isize, bool);
const OPENED: Event = (true, -1, false);
const DISMISSED: Event = (false, -1, true);
const fn selected(row: isize) -> Event {
    (false, row, true)
}

struct Live {
    menu: Menu,
    events: Vec<Event>,
}

impl Live {
    fn new(presented: bool, reduced: bool) -> Self {
        Self { menu: Menu::new(morph(presented), 5, reduced, MenuSettings::default()), events: vec![] }
    }
    fn after(presented: bool, steps: &[Step]) -> Self {
        let mut live = Self::new(presented, false);
        live.run(steps);
        live
    }
    fn run(&mut self, steps: &[Step]) {
        for step in steps {
            let (action, x, y, delta) = match *step {
                Open => (0, 0., 0., 0.),
                Dismiss => (1, 0., 0., 0.),
                Toggle => (2, 0., 0., 0.),
                Down(x, y) => (4, x, y, 0.),
                Move(x, y) => (5, x, y, 0.),
                Up(x, y) => (6, x, y, 0.),
                Wait(delta) => (8, 0., 0., delta),
            };
            self.menu.act(action, Point { x, y }, -1, delta);
            let event = (self.menu.opened, self.menu.selection, self.menu.dismissed);
            if event != (false, -1, false) {
                self.events.push(event);
            }
        }
    }
    fn frame(&self) -> MenuFrame {
        self.menu.frame()
    }
    fn source(&self) -> Shape {
        self.frame().morph.source
    }
    fn shape(&self) -> Shape {
        self.frame().morph.shape
    }
}

fn morph(presented: bool) -> Morph {
    Morph::new(SOURCE, DESTINATION, 32., MorphSettings::default(), presented)
}

fn turn(morph: &mut Morph, presented: bool, delta: f64) -> MorphFrame {
    morph.present(presented);
    morph.advance(delta);
    shown(morph)
}

fn shown(morph: &Morph) -> MorphFrame {
    morph.frame(morph.destination)
}

#[track_caller]
fn near<const N: usize>(values: [f64; N], expected: [f64; N], tolerance: f64) {
    assert!(values.iter().zip(expected).all(|(a, b)| (a - b).abs() <= tolerance), "{values:?} is not {expected:?}");
}
#[test]
fn a_quick_tap_opens_on_release_at_the_unpressed_anchor() {
    let mut live = Live::after(false, &[PRESS, Wait(0.059), RELEASE]);
    assert_eq!(live.events, [OPENED]);
    live.run(&[Wait(3.)]);
    assert!(live.menu.at_rest());
    near([live.shape().rect().min_x(), live.shape().rect().min_y()], [118., 278.], 0.01);
}
#[test]
fn the_press_starts_25_milliseconds_after_the_touch() {
    let mut live = Live::after(false, &[PRESS, Wait(0.024)]);
    assert_eq!(live.source().scale, 1.);
    live.run(&[Wait(0.036)]);
    assert!(live.source().scale > 1.01);
}
#[test]
fn the_press_stops_growing_when_the_menu_is_requested() {
    let mut live = Live::after(false, &[PRESS, Wait(0.059), RELEASE]);
    let requested = live.source().scale;
    live.run(&[Wait(0.039)]);
    assert!(requested > 1.01);
    near([live.source().scale], [requested], 0.001);
}
#[test]
fn the_touch_glow_widens_only_after_the_finger_leaves_the_slop() {
    for (y, size, opacity) in [(393., 160., 0.5), (404., 320., 0.25)] {
        let frame = Live::after(true, &[Down(243., 393.), Wait(0.1), Move(243., y), Wait(3.)]).frame();
        near([frame.touch_glow_size], [size], 0.5);
        near([frame.touch_glow_opacity], [opacity], 0.005);
    }
}
#[test]
fn reopening_keeps_the_closing_kick_running() {
    let kick = |steps: &[Step]| Live::after(true, steps).frame().morph.kick;
    let closed = kick(&[Dismiss, Wait(0.12), Wait(0.04), Wait(0.1)]);
    let reopened = kick(&[Dismiss, Wait(0.12), Open, Wait(0.04), Wait(0.1)]);
    let settings = MorphSettings::default();
    let opening = settings.kick_ejectee.offset(0.1, settings.speed);
    assert!(opening.abs() > 5.);
    near([reopened], [closed + opening], 0.5);
}
#[test]
fn a_hold_opens_at_150_milliseconds_at_the_pressed_anchor() {
    let mut live = Live::after(false, &[PRESS, Wait(0.149)]);
    assert!(!live.menu.presented);
    live.run(&[Wait(0.002)]);
    assert_eq!(live.events, [OPENED]);
    live.run(&[Wait(0.04)]);
    near([live.source().scale], [1.29], 0.03);
    live.run(&[Wait(3.), RELEASE, Wait(3.)]);
    assert!(live.menu.presented);
    assert_eq!(live.events, [OPENED]);
    near([live.shape().rect().min_x(), live.shape().rect().min_y()], [126., 270.], 0.01);
}
#[test]
fn a_release_opens_only_within_the_slop() {
    let mut outside = Live::after(false, &[PRESS, Wait(0.1), Up(100., 700.), Wait(3.)]);
    assert!(!outside.menu.presented && outside.events.is_empty());
    near([outside.source().size.width], [54.], 0.01);

    outside = Live::after(false, &[PRESS, Wait(0.033), Move(325., 305.), Wait(1.)]);
    assert!(!outside.menu.presented);
    outside.run(&[Up(325., 305.), Wait(3.)]);
    assert!(!outside.menu.presented && outside.events.is_empty());
    near([outside.source().size.width], [54.], 0.1);

    let mut back = Live::after(false, &[PRESS, Wait(0.033), Move(325., 305.), Wait(0.033), Move(341., 305.), Wait(1.)]);
    assert!(!back.menu.presented);
    back.run(&[RELEASE]);
    assert_eq!(back.events, [OPENED]);

    assert_eq!(Live::after(false, &[Down(366., 305.), Wait(0.033), Up(374., 305.)]).events, [OPENED]);
}
#[test]
fn the_slop_is_a_square() {
    for (x, y, opens) in [
        (351., 305., true),
        (351., 315., true),
        (332., 314., true),
        (352., 305., false),
        (341., 316., false),
        (352., 316., false),
    ] {
        let live = Live::after(false, &[PRESS, Wait(0.033), Move(x, y), Wait(0.5)]);
        assert_eq!(live.menu.presented, opens, "{x} {y}");
    }
}
#[test]
fn the_held_button_stretches_toward_a_finger_that_moved_away() {
    for (x, y, width, height, center_x, center_y) in [
        (341., 605., 62.45, 77.55, 341., 315.85),
        (181., 305., 73.77, 66.23, 335.85, 305.),
        (341., 225., 68.39, 71.61, 341., 302.86),
    ] {
        let mut live = Live::after(false, &[PRESS, Wait(0.033), Move(x, y), Wait(2.)]);
        let shape = live.source();
        near([shape.size.width, shape.size.height, shape.center.x], [width, height, center_x], 0.2);
        near([shape.center.y], [center_y], 0.2);
        live.run(&[Up(x, y), Wait(3.)]);
        assert!(live.menu.at_rest());
        near([live.source().size.height, live.source().center.y], [54., 305.], 0.1);
    }
    let shape = Live::after(false, &[Down(320., 305.), Wait(0.033), Move(300., 305.), Wait(2.)]).source();
    near([shape.center.x, shape.size.width], [340.5, 70.4], 0.2);
}
#[test]
fn the_menu_gives_to_a_drag_by_its_distance_from_the_start_and_past_the_edge() {
    for (start, x, y, width, height, shift_x, shift_y) in [
        (309., 243., 477., 0.9951, 1.0049, 0., 1.14),
        (309., 243., 600., 0.9788, 1.0212, 0., 4.97),
        (477., 243., 600., 0.9837, 1.0163, 0., 3.81),
        (477., 243., 309., 0.9953, 1.0048, 0., -1.14),
        (393., 40., 393., 1.0158, 0.984, -4.15, 0.),
    ] {
        let frame = Live::after(true, &[Down(243., start), Move(x, y), Wait(3.)]).frame();
        near([frame.stretch.width, frame.stretch.height], [width, height], 6e-4);
        near([frame.morph.shape.center.x - 243., frame.morph.shape.center.y - 393.], [shift_x, shift_y], 0.15);
    }
}
#[test]
fn a_fast_drag_across_rows_gives_as_much_as_native_does() {
    for (step, interval, peak) in
        [(6., 0.0327, 1.0082), (14., 0.0394, 1.0114), (28., 0.0433, 1.0172), (56., 0.0417, 1.0219)]
    {
        let mut live = Live::after(true, &[Down(243., 309.), Wait(0.6)]);
        let (mut y, mut highest) = (309., 1.);
        let mut watch = |live: &mut Live, duration: f64| {
            for _ in 0..(duration * 1000.).round() as usize {
                live.run(&[Wait(0.001)]);
                highest = f64::max(highest, live.frame().stretch.height);
            }
        };
        while y + step <= 477. {
            y += step;
            live.run(&[Move(243., y)]);
            watch(&mut live, interval);
        }
        watch(&mut live, 0.4);
        near([highest], [peak], 0.0012);
        live.run(&[Wait(2.)]);
        near([live.frame().stretch.height], [1. + (y - 309.) / (148. * 230.)], 2e-4);
    }
}
#[test]
fn the_highlight_slides_through_a_fast_drag_and_the_release_row_wins() {
    let mut live = Live::after(true, &[Down(243., 309.), Wait(0.5)]);
    for (y, native) in [(365., 39.4), (421., 70.5), (477., 114.4)] {
        live.run(&[Move(243., y), Wait(1. / 60.)]);
        near([live.frame().highlight.mid_y()], [native], 2.);
    }
    live.events.clear();
    live.run(&[Up(243., 477.)]);
    assert_eq!(live.events, [selected(4)]);
}
#[test]
fn rows_wait_while_the_finger_stays_within_the_slop() {
    let mut live = Live::after(true, &[Down(243., 309.), Move(251., 317.)]);
    assert_eq!(live.menu.highlighted_row, -1);
    live.run(&[Move(243., 321.)]);
    assert_eq!(live.menu.highlighted_row, 0);

    live = Live::after(false, &[PRESS, Wait(0.5), Move(333., 313.)]);
    assert_eq!(live.menu.highlighted_row, -1);
    live.run(&[Move(325., 305.)]);
    assert_eq!(live.menu.highlighted_row, 0);
    live.events.clear();
    live.run(&[Up(325., 305.)]);
    assert_eq!(live.events, [selected(0)]);
}
#[test]
fn a_touch_outside_the_open_menu_dismisses_as_soon_as_it_moves() {
    for (still, moved) in [(Move(60., 690.), Move(60., 688.)), (Move(67., 707.), Move(69., 709.))] {
        let mut live = Live::after(true, &[Down(60., 700.), Wait(0.4), still]);
        assert!(live.menu.presented);
        live.run(&[moved]);
        assert!(!live.menu.presented);
        assert_eq!(live.events, [DISMISSED]);
        live.run(&[Move(243., 393.), Up(243., 393.)]);
        assert_eq!(live.menu.highlighted_row, -1);
        assert_eq!(live.events, [DISMISSED]);
    }
}
#[test]
fn a_still_press_outside_stops_being_a_tap_after_a_while() {
    for (duration, dismisses) in [(1.4, true), (1.65, false)] {
        let live = Live::after(true, &[Down(60., 700.), Wait(duration), Up(60., 700.)]);
        assert_eq!(live.menu.presented, !dismisses, "held {duration} s");
    }
}
#[test]
fn dragging_from_the_button_highlights_and_selects_a_row() {
    let mut live = Live::after(false, &[PRESS, Wait(0.5), Move(340., 304.)]);
    assert_eq!(live.menu.highlighted_row, -1);
    live.run(&[Move(240., 301.)]);
    assert_eq!(live.menu.highlighted_row, 0);
    live.run(&[Wait(1.)]);
    near([live.frame().highlight_opacity, live.frame().highlight.min_y()], [1., 10.], 0.01);
    live.run(&[Move(240., 370.), Wait(1.)]);
    assert_eq!(live.menu.highlighted_row, 2);
    near([live.frame().highlight.min_y()], [94.], 0.01);
    live.events.clear();
    live.run(&[Up(240., 370.)]);
    assert_eq!(live.events, [selected(2)]);
    assert_eq!(live.frame().highlight_opacity, 0.);
}
#[test]
fn a_quick_tap_on_a_row_selects_it_without_showing_the_highlight() {
    let mut live = Live::after(true, &[Down(243., 393.), Wait(0.08)]);
    assert_eq!(live.frame().highlight_opacity, 0.);
    live.run(&[Up(243., 393.)]);
    assert_eq!(live.events, [selected(2)]);
}
#[test]
fn a_release_outside_keeps_the_menu_and_a_tap_outside_dismisses_it() {
    let mut live = Live::after(true, &[Down(243., 393.), Move(243., 800.)]);
    assert_eq!(live.menu.highlighted_row, -1);
    for (step, presented) in [(Up(243., 800.), true), (Down(60., 700.), true), (Up(60., 700.), false)] {
        live.run(&[step]);
        assert_eq!(live.menu.presented, presented);
    }
}
#[test]
fn the_stretch_follows_the_finger_and_settles_back() {
    let mut live = Live::after(true, &[Down(243., 393.), Move(243., 908.), Wait(1.)]);
    let pull = 420. / 6000.;
    near([live.frame().stretch.height, live.frame().stretch.width], [1. + pull, 1. - pull], 1e-3);
    near([live.shape().center.y], [393. + 230. * pull * (1. + pull)], 0.1);
    live.run(&[Up(243., 908.), Wait(3.)]);
    assert!(live.menu.at_rest());
    near([live.frame().stretch.height], [1.], 1e-3);
    near([live.shape().center.y], [393.], 0.1);
}
#[test]
fn dismissing_mid_open_keeps_value_and_velocity() {
    let mut live = Live::after(false, &[Open]);
    let mut progress = |steps: &[Step]| {
        live.run(steps);
        live.frame().morph.progress
    };
    assert!(progress(&[Wait(0.14)]) < progress(&[Wait(0.001)]));
    assert!(progress(&[Dismiss, Wait(0.039)]) < progress(&[Wait(0.002)]));
}
#[test]
fn one_large_step_ends_where_many_small_steps_do() {
    let once = Live::after(false, &[PRESS, Wait(0.3)]).frame().morph;
    let mut often = Live::after(false, &[PRESS]);
    often.run(&[Wait(0.001); 300]);
    near([once.progress, once.source.scale], [often.frame().morph.progress, often.source().scale], 1e-6);

    let (mut once, mut often) = (morph(false), morph(false));
    let values = |f: MorphFrame| [f.progress, f.shape.radius, f.outline_blur, f.lens_depth];
    let once = turn(&mut once, true, 0.25);
    often.present(true);
    (0..250).for_each(|_| often.advance(0.001));
    near(values(once), values(shown(&often)), 1e-9);
}
#[test]
fn the_caption_never_jumps_when_the_direction_reverses() {
    let mut reversals = 0;
    for opening in [true, false] {
        for milliseconds in 1..=600 {
            let mut live = Live::after(!opening, &[Toggle, Wait(milliseconds as f64 / 1000.)]);
            if !(0.75..=1.).contains(&live.frame().morph.progress) {
                continue;
            }
            reversals += 1;
            live.run(&[Toggle]);
            let mut caption = live.frame().caption_opacity;
            for _ in 0..90 {
                live.run(&[Wait(1. / 60.)]);
                let next = live.frame().caption_opacity;
                assert!((next - caption).abs() <= 0.2 + 1e-9, "opening {opening} after {milliseconds} ms");
                caption = next;
            }
        }
    }
    assert!(reversals > 100);
}
#[test]
fn the_caption_follows_the_measured_fades_when_uninterrupted() {
    for opening in [true, false] {
        let mut live = Live::after(!opening, &[Toggle]);
        for _ in 0..90 {
            live.run(&[Wait(1. / 60.)]);
            let frame = live.frame();
            let (from, span) = if live.menu.morph.presented { (0.94, 0.06) } else { (0.97, 0.19) };
            if frame.shows_menu {
                near([frame.caption_opacity], [((from - frame.morph.progress) / span).clamp(0., 1.)], 1e-9);
            }
        }
    }
}
#[test]
fn reduced_motion_fades_in_place_without_scaling() {
    let mut live = Live::new(false, true);
    live.run(&[PRESS, Wait(0.1)]);
    near([live.source().size.width], [54.], 1e-9);
    live.run(&[Wait(0.2)]);
    let frame = live.frame();
    assert_eq!(frame.morph.shape.rect(), DESTINATION);
    assert!(frame.menu_opacity > 0. && frame.menu_opacity < 1.);
    live.run(&[RELEASE, Wait(3.)]);
    near([live.frame().menu_opacity], [1.], 0.01);
    assert!(!live.frame().shows_source);
    live.run(&[Dismiss, Wait(3.)]);
    assert!(!live.frame().shows_menu);
    near([live.frame().source_opacity], [1.], 0.01);
}
#[test]
fn opening_and_closing_rest_on_the_destination_and_the_source() {
    let mut value = morph(false);
    let frame = turn(&mut value, true, 3.);
    assert!(value.at_rest());
    near([frame.shape.rect().min_x(), frame.shape.size.height, frame.shape.radius], [118., 230., 32.], 0.01);
    near([frame.outline_blur], [0.], 0.01);
    let frame = turn(&mut value, false, 3.);
    assert!(value.at_rest());
    near([frame.shape.size.width, frame.source.rect().min_x(), frame.source.size.width], [27., 314., 54.], 0.01);
}
#[test]
fn elevation_is_full_while_presented_and_fades_on_dismiss() {
    let mut value = morph(false);
    assert_eq!(shown(&value).elevation, 0.);
    value.present(true);
    assert_eq!(shown(&value).elevation, 1.);
    value.advance(2.);
    value.present(false);
    near([shown(&value).elevation], [1.], 1e-9);
    for (delta, elevation, tolerance) in [(0.09, 0.5, 0.15), (1., 0., 0.01)] {
        value.advance(delta);
        near([shown(&value).elevation], [elevation], tolerance);
    }
}
#[test]
fn content_is_pinned_to_the_top_of_its_shape_and_magnified_about_its_center() {
    let mut value = morph(false);
    let MorphFrame { shape, lens_scale: lens, .. } = turn(&mut value, true, 0.1);
    assert!(lens > 1.2);
    let center = shape.content(230., lens);
    assert_eq!(center.x, shape.center.x);
    near([center.y - 230. * shape.scale * lens / 2.], [shape.center.y - shape.size.height / 2. * lens], 1e-9);
    value.advance(3.);
    let frame = shown(&value);
    near([frame.shape.content(230., frame.lens_scale).y], [frame.shape.center.y], 0.01);
}
#[test]
fn a_reversal_continues_from_the_shown_shape() {
    let mut value = morph(false);
    let before = turn(&mut value, true, 0.1).shape;
    value.present(false);
    let after = shown(&value).shape;
    near([after.center.x, after.size.width, after.radius], [before.center.x, before.size.width, before.radius], 1e-9);
}
#[test]
fn reopening_mid_close_goes_back_to_a_circle_without_a_jump() {
    for closed in [0.114, 0.171, 0.25] {
        let mut value = morph(false);
        turn(&mut value, true, 3.);
        let before = turn(&mut value, false, closed).shape.radius;
        value.present(true);
        near([shown(&value).shape.radius], [before], 1e-9);
        value.advance(0.1);
        let Shape { size: Size { width, height }, radius, .. } = shown(&value).shape;
        near([radius], [width.min(height) / 2.], 0.5);
    }
}
