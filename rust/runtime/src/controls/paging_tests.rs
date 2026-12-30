use super::*;
use EventPhase as Phase;

fn follow(
    state: &mut Paging,
    phase: Phase,
    momentum: Phase,
    x: f64,
    y: f64,
    time: f64,
    inverted: bool,
) -> (bool, Step) {
    state.handle(phase, momentum, Point { x, y }, time, inverted, |_| true)
}

#[test]
fn horizontal_swipe_begin_track_release_and_momentum_swallow() {
    let mut s = Paging::default();
    let z = Phase(0);
    assert!(!s.is_paging());
    assert_eq!(
        follow(&mut s, Phase::BEGAN, z, 0., 0., 1., false),
        (false, Step::None)
    );
    assert_eq!(
        follow(&mut s, Phase::CHANGED, z, -20., 2., 1.02, false),
        (true, Step::Begin(20.))
    );
    assert!(s.is_paging());
    assert_eq!(
        follow(&mut s, Phase::CHANGED, z, -10., 0., 1.04, false),
        (true, Step::Track(10.))
    );
    let (false, Step::Release(v)) = follow(&mut s, Phase::ENDED, z, 0., 0., 1.06, false) else {
        panic!()
    };
    assert!(!s.is_paging());
    assert!((v - 750.).abs() < 1e-6);
    for (phase, t, consumed) in [
        (Phase::CHANGED, 1.08, true),
        (Phase::ENDED, 1.1, true),
        (Phase::CHANGED, 1.12, false),
    ] {
        assert_eq!(
            follow(&mut s, z, phase, 0., 0., t, false),
            (consumed, Step::None)
        );
    }
}

#[test]
fn vertical_and_cancelled_gestures_and_inverted_delta() {
    assert_eq!(finger_delta(12., true), 12.);
    assert_eq!(finger_delta(12., false), -12.);
    let z = Phase(0);
    let mut s = Paging::default();
    follow(&mut s, Phase::BEGAN, z, 2., 15., 2., true);
    assert!(!s.is_paging());
    assert_eq!(
        follow(&mut s, Phase::CHANGED, z, 30., 0., 2.02, true),
        (false, Step::None)
    );
    assert_eq!(
        follow(&mut s, Phase::BEGAN, z, 15., 1., 3., true),
        (true, Step::Begin(15.))
    );
    assert_eq!(
        follow(&mut s, Phase::CANCELLED, z, 0., 0., 3.05, true),
        (true, Step::Cancel)
    );
}

#[test]
fn offset_neighbor_and_target_math() {
    assert_eq!(offset(0., 50., 0, 3, 200.), 0.);
    assert_eq!(offset(0., -250., 1, 3, 200.), -200.);
    assert_eq!(offset(0., -50., 2, 3, 200.), 0.);
    assert_eq!(
        [10., -10., 0.].map(|x| neighbor(1, x)),
        [Some(0), Some(2), None]
    );
    for (x, v, index) in [
        (0., 500., 1),
        (10., 300., 0),
        (10., -300., 1),
        (-71., 0., 2),
        (-70., 0., 1),
    ] {
        assert_eq!(target(1, x, 200., v), index);
    }
}

#[test]
fn release_respects_the_current_selection_and_page_count() {
    for (start, count, disabled, index) in [
        (Some(1), 3, false, 2),
        (Some(0), 3, false, 1),
        (None, 3, false, 1),
        (Some(1), 2, false, 1),
        (Some(1), 3, true, 1),
    ] {
        let mut state = Paging {
            selected_at_start: start,
            ..Default::default()
        };
        assert_eq!(
            state.release_target(1, count, disabled, -80., 200., 0.),
            index
        );
        assert_eq!(state.selected_at_start, None);
    }
}

struct SamplePlan {
    start: f64,
    end: f64,
    distance: f64,
}
impl Glide for SamplePlan {
    fn finish(&self) -> f64 {
        self.end
    }
    fn offset(&self, now: f64) -> f64 {
        if now >= self.end {
            self.distance
        } else if now > self.start {
            self.distance * 0.25
        } else {
            0.
        }
    }
}

fn tracked<G: Glide>(
    dx: f64,
    dy: f64,
    rate: f64,
    moves: usize,
    rest: Option<f64>,
) -> (Fling<G>, f64) {
    let mut fling = Fling::default();
    let mut now = 10.;
    for _ in 0..moves {
        now += 1. / rate;
        fling.track(
            Point {
                x: dx / rate,
                y: dy / rate,
            },
            now,
        );
    }
    now += rest.unwrap_or(1. / rate);
    (fling, now)
}

fn flick(dx: f64, dy: f64, rate: f64, moves: usize, rest: Option<f64>) -> (Fling<SamplePlan>, f64) {
    let (mut fling, now) = tracked(dx, dy, rate, moves, rest);
    fling.lift(now, 1., |t, v, scale| {
        assert_eq!(scale, 1.);
        if rest.is_none() {
            assert!((v - dx.hypot(dy)).abs() < 1e-6);
        }
        SamplePlan {
            start: t,
            end: t + 1.,
            distance: 1000.,
        }
    });
    (fling, now)
}

#[test]
fn fingers_that_rest_or_move_once_do_not_fling() {
    assert!(!flick(0., 2000., 125., 12, Some(0.06)).0.moving());
    assert!(flick(0., 2000., 125., 12, Some(0.04)).0.moving());
    assert!(!flick(0., 2000., 125., 1, None).0.moving());
    assert!(!flick(0., 0., 125., 12, None).0.moving());
    assert_eq!(flick(0., 2000., 125., 12, None).0.velocity(11.).y, 0.);
}

#[test]
fn only_the_last_tenth_of_a_second_counts() {
    let mut fling = Fling::<SamplePlan>::default();
    let mut now = 0.;
    for speed in [-6000., 1000.] {
        for _ in 0..13 {
            now += 0.01;
            fling.track(
                Point {
                    x: 0.,
                    y: speed / 100.,
                },
                now,
            );
        }
    }
    assert!((fling.velocity(now + 0.01).y - 1000.).abs() < 1.);
    for time in [now + 1., now + 1.01] {
        fling.track(Point { x: 0., y: -5. }, time);
    }
    assert!((fling.velocity(now + 1.02).y + 500.).abs() < 1.);
}

#[test]
fn the_next_touch_and_a_stop_end_the_fling() {
    let (mut touched, at) = flick(0., 2000., 125., 12, None);
    assert!(touched.step(at + 0.02).is_some());
    touched.track(Point { x: 0., y: -4. }, at + 0.03);
    assert_eq!(touched.step(at + 0.04), None);
    let (mut stopped, at) = flick(0., 2000., 125., 12, None);
    stopped.stop();
    assert!(!stopped.moving());
    assert_eq!(stopped.step(at + 0.02), None);
    stopped.lift(at + 0.02, 1., |_, _, _| unreachable!());
    assert!(!stopped.moving());
}

#[test]
fn fallback_requires_a_handled_sample_in_the_release_window() {
    let mut fling = Fling::default();
    let delta = Point { x: 16., y: -32. };
    let cases = [(0.01, false, false), (0., true, false), (0.01, true, true)];
    for (first, handled, expected) in cases {
        fling.track_sample(delta, first, handled);
        fling.track_sample(delta, 0.09, false);
        let velocity = fling.velocity(0.105);
        assert!(velocity.x > 0. && velocity.y < 0.);
        fling.start(0.105, 1.);
        assert_eq!(fling.moving(), expected, "first={first}, handled={handled}");
    }
}

#[test]
fn rejected_samples_still_contribute_to_mixed_release_velocity() {
    let mut mixed = Fling::default();
    let mut handled = Fling::default();
    for (index, time) in [0.01, 0.04, 0.07].into_iter().enumerate() {
        let delta = Point { x: 16., y: -32. };
        mixed.track_sample(delta, time, index == 0);
        handled.track(delta, time);
    }
    assert_eq!(mixed.velocity(0.08), handled.velocity(0.08));
    mixed.start(0.08, 1.);
    handled.start(0.08, 1.);
    let step = mixed.step(0.10);
    assert!(step.is_some());
    assert_eq!(step, handled.step(0.10));
}

#[test]
fn stopping_before_release_discards_the_pending_gesture() {
    let mut fling = Fling::default();
    let delta = Point { x: 16., y: -32. };
    fling.track(delta, 0.01);
    fling.track(delta, 0.04);
    assert!(!fling.moving());
    fling.stop();
    fling.track_sample(delta, 0.07, false);
    fling.track_sample(delta, 0.08, false);
    fling.start(0.09, 1.);
    assert!(!fling.moving());
}

#[test]
fn a_frame_that_comes_late_lands_at_the_end() {
    let (mut f, t) = flick(0., 4000., 125., 12, None);
    assert_eq!(f.step(t + 5.).unwrap().y, 1000.);
    assert!(!f.moving());
}

#[test]
fn the_plan_speed_uses_both_axes_and_deltas_keep_the_direction() {
    for rate in [125., 240.] {
        let (mut f, t) = flick(1800., -2400., rate, 12, None);
        let first = f.step(t + 0.01).unwrap();
        let rest = f.step(t + 2.).unwrap();
        assert!((first.x - 150.).abs() < 1e-9 && (first.y + 200.).abs() < 1e-9);
        assert!((rest.x - 450.).abs() < 1e-9 && (rest.y + 600.).abs() < 1e-9);
    }
}

fn start_flick(dx: f64, dy: f64, rate: f64, moves: usize, rest: Option<f64>) -> (Fling, f64) {
    let (mut fling, lifted) = tracked(dx, dy, rate, moves, rest);
    fling.start(lifted, 1.);
    (fling, lifted)
}

fn glide((mut fling, lifted): (Fling, f64), rate: f64) -> (Point, f64, Vec<f64>) {
    let mut now = lifted;
    let mut way = Point::default();
    let mut steps = Vec::new();
    while let Some(delta) = fling.step(now + 1. / rate) {
        now += 1. / rate;
        way.x += delta.x;
        way.y += delta.y;
        steps.push(delta.x.hypot(delta.y));
    }
    (way, now - lifted, steps)
}

#[test]
fn a_flick_travels_the_mac_distance_at_each_input_and_frame_rate() {
    for speed in [500_f64, 1000., 3000., 8000.] {
        let distance = 1000. * (speed / 4000.).powf(4. / 3.);
        for (moves, frames) in [(125., 60.), (125., 144.), (240., 60.)] {
            let (way, time, _) = glide(start_flick(0., -speed, moves, 12, None), frames);
            assert!(
                (way.y + distance).abs() <= 1.5,
                "{speed} pt/s, {moves} moves, {frames} frames"
            );
            assert!(way.x.abs() <= 1e-9);
            assert!((time - (distance / 1000.).powf(0.25)).abs() <= 1.1 / frames);
        }
    }
}

#[test]
fn a_flick_slows_to_a_stop() {
    let (_, _, steps) = glide(start_flick(0., 4000., 125., 12, None), 60.);
    assert!(steps[0] > 50.);
    assert!(steps.windows(2).all(|pair| pair[1] <= pair[0] + 1.));
    assert!(steps[steps.len() - 2] <= 1.);
}

#[test]
fn a_diagonal_flick_keeps_its_direction() {
    let (way, _, _) = glide(start_flick(1800., -2400., 125., 12, None), 60.);
    let distance = 1000. * 0.75_f64.powf(4. / 3.);
    assert!((way.x - 0.6 * distance).abs() <= 1.);
    assert!((way.y + 0.8 * distance).abs() <= 1.);
}

#[test]
fn a_real_glide_needs_recent_movement() {
    assert!(!start_flick(0., 2000., 125., 12, Some(0.06)).0.moving());
    assert!(start_flick(0., 2000., 125., 12, Some(0.04)).0.moving());
    assert!(!start_flick(0., 2000., 125., 1, None).0.moving());
    assert!(!start_flick(0., 0., 125., 12, None).0.moving());
    assert_eq!(start_flick(0., 2000., 125., 12, None).0.velocity(11.).y, 0.);
}

#[test]
fn a_new_touch_or_stop_ends_a_real_glide() {
    let (mut touched, at) = start_flick(0., 2000., 125., 12, None);
    assert!(touched.step(at + 0.02).is_some());
    touched.track(Point { x: 0., y: -4. }, at + 0.03);
    assert!(touched.step(at + 0.04).is_none());
    let (mut stopped, at) = start_flick(0., 2000., 125., 12, None);
    stopped.stop();
    assert!(!stopped.moving());
    assert!(stopped.step(at + 0.02).is_none());
    stopped.start(at + 0.02, 1.);
    assert!(!stopped.moving());
}

#[test]
fn a_late_frame_finishes_the_real_glide() {
    let (mut fling, lifted) = start_flick(0., 4000., 125., 12, None);
    assert!((fling.step(lifted + 5.).unwrap().y - 1000.).abs() <= 1.5);
    assert!(!fling.moving());
}

#[test]
fn a_copy_does_not_advance_the_original_fling() {
    let mut first = Fling::default();
    for i in 0..12 {
        first.track(Point { x: 0., y: 16. }, f64::from(i) / 125.);
    }
    let lift = 12. / 125.;
    first.start(lift, 1.);
    let mut second = first.clone();
    let distance = first.step(lift + 0.02).unwrap().y;
    assert!(distance > 0.);
    assert_eq!(second.step(lift + 0.02).unwrap().y, distance);
}
