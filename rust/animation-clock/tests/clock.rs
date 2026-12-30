use loom_animation_clock::{
    Change, Completion, Curve, Easing, FrameClockRegistry, FramePacer, Frames, Key, Keyframe, Kind, LayerId, LayerState, Output, Preset, Property,
    Reason, ResidualMotion, ScalarTrack, Segment, StrokeKeyframes, Timeline, Timing, Update, Values, bezier, residual_spring,
};
use std::sync::Arc;

fn linear(duration: f64) -> Timing {
    Timing::new(Kind::Timing(Preset::Linear), duration, 0.0)
}

fn move_to(layer: LayerId, destination: f64, timing: Timing, token: u64) -> Change {
    Change {
        layer,
        property: Property::PositionX,
        destination,
        timing: Some(timing),
        frames: None,
        token: Some(token),
    }
}

#[test]
fn spring_response_and_bounce_stay_inside_their_limits() {
    let slow = Timing::spring(1e9, 0.0, 0.0);
    let capped = Timing::spring(Timing::MAXIMUM_RESPONSE, 0.0, 0.0);
    assert_eq!(slow.kind, capped.kind);
    assert_eq!(Timing::spring(1.0, 5.0, -3.0).delay, 0.0);
    assert!(!Timing::spring(f64::NAN, 0.0, 0.0).is_playable());
}

#[test]
fn timings_that_cannot_play_are_refused() {
    assert!(linear(1.0).is_playable());
    assert!(!Timing::new(Kind::Timing(Preset::Linear), 1.0, -0.5).is_playable());
    assert!(!Timing::new(Kind::Bezier(1.5, 0.0, 0.5, 1.0), 1.0, 0.0).is_playable());
    let spring = Kind::Spring { mass: 0.0, stiffness: 1.0, damping: 1.0, spring_duration: 0.0 };
    assert!(!Timing::new(spring, 1.0, 0.0).is_playable());
    assert_eq!(linear(2.0).progress(1.0), 0.5);
    assert_eq!(linear(2.0).progress(3.0), 1.0);
}

#[test]
fn remapped_overdamped_spring_matches_core_animation_samples() {
    let timing = Timing::new(
        Kind::Spring {
            mass: 3.0,
            stiffness: 1000.0,
            damping: 500.0,
            spring_duration: 0.5,
        },
        0.3,
        0.0,
    );
    for (elapsed, expected) in [(0.06, 0.5448), (0.12, 0.8793), (0.29, 0.9986)] {
        assert!(
            near(timing.progress(elapsed), expected, 0.0001),
            "{elapsed}"
        );
    }
}

#[test]
fn unscaled_overdamped_spring_keeps_critical_response() {
    let timing = Timing::new(
        Kind::Spring {
            mass: 1.0,
            stiffness: 4.0,
            damping: 5.0,
            spring_duration: 0.0,
        },
        3.0,
        0.0,
    );
    assert!(near(timing.progress(0.4), 0.1912, 0.0001));
}

#[test]
fn stroke_keyframes_need_both_ends_and_rising_times() {
    let segments = vec![Segment::Hold, Segment::Eased(Easing::EASE_OUT)];
    let values = vec![1.0, 2.0, 3.0];
    assert!(StrokeKeyframes::new(vec![0.0, 0.5, 1.0], values.clone(), segments.clone()).is_some());
    assert!(StrokeKeyframes::new(vec![0.0, 0.5, 0.5], values.clone(), segments.clone()).is_none());
    assert!(StrokeKeyframes::new(vec![0.1, 0.5, 1.0], values.clone(), segments.clone()).is_none());
    assert!(StrokeKeyframes::new(vec![0.0, 1.0], vec![1.0, f64::NAN], vec![Segment::Linear]).is_none());
    assert!(Easing::new(1.5, 0.0, 0.5, 1.0).is_none());
    let keys = StrokeKeyframes::new(vec![0.0, 0.5, 1.0], values, segments).unwrap();
    assert_eq!(keys.value(0.25), Some(1.0));
    assert_eq!(keys.value(0.5), Some(2.0));
    assert_eq!(keys.value(f64::NAN), None);
}

#[test]
fn a_pacer_halves_under_load_and_returns_when_calm() {
    let (period, mut now, mut pacer) = (1.0 / 120.0, 1.0, FramePacer::default());
    for _ in 0..40 {
        now += period;
        pacer.frame(now, period, now + period, period * 0.3, period);
    }
    assert_eq!(pacer.divisor, 1);
    for _ in 0..40 {
        now += period * 2.0;
        pacer.frame(now, period, now + period, period * 1.5, period);
    }
    assert!(pacer.divisor > 1);
    for _ in 0..2000 {
        let paced = period * pacer.divisor as f64;
        now += paced;
        pacer.frame(now, paced, now + paced, period * 0.1, period);
    }
    assert_eq!(pacer.divisor, 1);
}

const PACED: f64 = 1.0 / 60.0;
const NATIVE: f64 = 1.0 / 120.0;

fn feed(pacer: &mut FramePacer, frames: usize, work: f64, start: f64) -> f64 {
    let mut time = start;
    for _ in 0..frames {
        time += PACED;
        pacer.frame(time, PACED, time, work, NATIVE);
    }
    time
}

#[test]
fn light_load_keeps_the_native_rate() {
    let mut pacer = FramePacer::default();
    let mut time = feed(&mut pacer, 240, 0.004, 0.0);
    assert_eq!(pacer.divisor, 1);
    assert_eq!(pacer.transitions, 0);
    assert_eq!(pacer.reason, Reason::None as u8);
    assert_eq!(pacer.missed_frames(), 0);
    time = feed(&mut pacer, 60, 0.010, time);
    assert!(time > 4.0);
    assert_eq!(pacer.divisor, 1);
}

#[test]
fn sustained_overrun_steps_down_the_rate() {
    let mut pacer = FramePacer::default();
    feed(&mut pacer, 12, 0.030, 0.0);
    assert!(pacer.divisor >= 2);
    assert!(pacer.transitions > 0);
    assert_ne!(pacer.reason, Reason::None as u8);
}

#[test]
fn recovery_returns_to_the_native_rate_after_calm_frames() {
    let mut pacer = FramePacer::default();
    let mut time = feed(&mut pacer, 12, 0.030, 0.0);
    assert!(pacer.divisor >= 2);
    let stepped = pacer.divisor;
    time = feed(&mut pacer, 1200, 0.001, time);
    assert!(time > 8.0);
    assert!(pacer.divisor < stepped);
    assert_eq!(pacer.divisor, 1);
}

#[test]
fn fitting_grows_with_the_peak_demand() {
    let pacer = FramePacer::default();
    assert_eq!(pacer.fitting(0.001, NATIVE), 2);
    assert_eq!(pacer.fitting(0.050, NATIVE), FramePacer::LOWEST);
}

#[test]
fn stale_history_is_forgotten_on_resume() {
    let mut pacer = FramePacer::default();
    let time = feed(&mut pacer, 30, 0.004, 0.0);
    assert!(pacer.level > 0.0);
    pacer.resume(time + 5.0);
    assert_eq!(pacer.level, 0.0);
    assert_eq!(pacer.trend, 0.0);
    assert_eq!(pacer.peak, 0.0);
}

fn near(left: f64, right: f64, accuracy: f64) -> bool {
    (left - right).abs() <= accuracy
}

#[test]
fn bezier_holds_its_ends_and_the_linear_diagonal() {
    assert_eq!(bezier(0.42, 0.0, 0.58, 1.0, -1.0), 0.0);
    assert_eq!(bezier(0.42, 0.0, 0.58, 1.0, 2.0), 1.0);
    assert!(near(bezier(0.42, 0.0, 0.58, 1.0, 0.5), 0.5, 1e-6));
    for step in 0..9 {
        let x = 0.1 + f64::from(step) * 0.1;
        assert!(near(bezier(1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, x), x, 1e-6), "{x}");
    }
}

#[test]
fn a_residual_spring_solves_its_equation_of_motion() {
    let (m, k, v0, h) = (1.0, 170.0f64, 3.0, 1e-4);
    for c in [12.0, 2.0 * k.sqrt()] {
        let left = |t: f64| 1.0 - residual_spring(m, k, c, v0, t);
        assert!(near(left(0.0), 1.0, 1e-12));
        assert!(near((left(h) - left(0.0)) / h, -v0, 0.05));
        for t in [0.05, 0.2, 0.5] {
            let speed = (left(t + h) - left(t - h)) / (2.0 * h);
            let acceleration = (left(t + h) - 2.0 * left(t) + left(t - h)) / (h * h);
            assert!(near(m * acceleration + c * speed + k * left(t), 0.0, 1e-2), "{c} {t}");
        }
    }
}

#[test]
fn a_residual_spring_without_mass_or_stiffness_is_settled() {
    assert_eq!(residual_spring(0.0, 170.0, 12.0, 0.0, 0.1), 1.0);
    assert_eq!(residual_spring(1.0, 0.0, 12.0, 0.0, 0.1), 1.0);
}

#[test]
fn a_timeline_finishes_replaces_and_cancels() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    timeline.commit(0.0, &[move_to(layer, 100.0, linear(1.0), 1)], &mut out);
    assert!(timeline.has_animations());
    out.clear();
    timeline.advance(0.5, &mut out);
    assert_eq!(out.updates.len(), 1);
    assert!((timeline.presentation(layer, Property::PositionX).unwrap() - 50.0).abs() < 1e-9);
    out.clear();
    timeline.commit(0.5, &[move_to(layer, 0.0, linear(1.0), 2)], &mut out);
    assert_eq!(out.completions, [Completion { token: 1, finished: false }]);
    out.clear();
    timeline.advance(2.0, &mut out);
    assert_eq!(out.completions, [Completion { token: 2, finished: true }]);
    assert!(!timeline.has_animations());
    assert_eq!(timeline.presentation(layer, Property::PositionX), Some(0.0));
    out.clear();
    timeline.advance(3.0, &mut out);
    assert!(out.updates.is_empty() && out.completions.is_empty());
}

#[test]
fn a_timeline_refuses_what_cannot_play() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { position_x: f64::NAN, ..LayerState::default() });
    assert_eq!(timeline.presentation(layer, Property::PositionX), Some(0.0));
    let mut out = Output::default();
    timeline.commit(f64::NAN, &[move_to(layer, 1.0, linear(1.0), 7)], &mut out);
    assert_eq!(out.completions, [Completion { token: 7, finished: false }]);
    out.clear();
    let keyframes = vec![Keyframe { time: 0.6, value: 1.0 }, Keyframe { time: 0.4, value: 2.0 }];
    let change = Change { frames: Some(Arc::new(Frames { keyframes, segments: None })), ..move_to(layer, 1.0, linear(1.0), 8) };
    timeline.commit(0.0, &[change], &mut out);
    assert_eq!(out.completions, [Completion { token: 8, finished: false }]);
    assert!(!timeline.has_animations());
    timeline.remove(layer, &mut out);
    assert!(!timeline.is_attached(layer));
}

#[test]
fn a_subscriber_removed_during_a_delivery_still_gets_its_turn() {
    let mut registry = FrameClockRegistry::new();
    let (first, second) = (registry.add(0.0, false, None), registry.add(0.0, false, None));
    let ids = registry.begin_delivery();
    registry.remove(second);
    assert_eq!(registry.count(), 1);
    let ticked: Vec<usize> = ids.into_iter().filter(|&id| registry.notify(id, 5.0).is_some()).collect();
    registry.end_delivery();
    assert_eq!(ticked, [first, second]);
    assert!(registry.notify(second, 6.0).is_none());
}

fn short_keyframe_move(layer: LayerId, token: u64) -> Change {
    let keyframes = vec![Keyframe { time: 0.5, value: 3.0 }];
    let segments = Some(vec![Segment::Linear, Segment::Hold]);
    Change { frames: Some(Arc::new(Frames { keyframes, segments })), ..move_to(layer, 10.0, linear(0.01), token) }
}

#[test]
fn a_long_animation_does_not_make_the_lists_of_short_ones_grow() {
    let mut timeline = Timeline::new();
    let (long, short) = (timeline.make_layer(LayerState::default()), timeline.make_layer(LayerState::default()));
    let mut out = Output::default();
    timeline.commit(0.0, &[move_to(long, 1.0, linear(1e9), 0)], &mut out);
    let mut now = 0.0;
    let mut held = Vec::new();
    for round in 0..6000 {
        now += 0.02;
        out.clear();
        timeline.commit(now, &[short_keyframe_move(short, round)], &mut out);
        now += 0.02;
        timeline.advance(now, &mut out);
        if round == 1000 || round == 5999 {
            held.push(timeline.footprint());
        }
    }
    assert_eq!(timeline.running(), 1);
    assert_eq!(held[0], held[1]);
    assert!(held[1] < 4096);
}

#[test]
fn removed_layers_give_their_place_back_and_old_ids_stay_dead() {
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    let first = timeline.make_layer(LayerState::default());
    timeline.remove(first, &mut out);
    for _ in 0..10_000 {
        let layer = timeline.make_layer(LayerState::default());
        timeline.remove(layer, &mut out);
    }
    let reused = timeline.make_layer(LayerState { position_x: 5.0, ..LayerState::default() });
    assert!(timeline.footprint() < 4096);
    assert!(!timeline.is_attached(first));
    assert_eq!(timeline.presentation(first, Property::PositionX), None);
    timeline.commit(0.0, &[move_to(first, 9.0, linear(1.0), 3)], &mut out);
    assert_eq!(out.completions, [Completion { token: 3, finished: false }]);
    assert_eq!(timeline.presentation(reused, Property::PositionX), Some(5.0));
    assert!(!timeline.has_animations());
}

#[test]
fn a_big_input_runs_on_a_small_stack() {
    let run = std::thread::Builder::new().stack_size(512 * 1024).spawn(|| {
        let mut timeline = Timeline::new();
        let layers: Vec<LayerId> = (0..20_000).map(|_| timeline.make_layer(LayerState::default())).collect();
        let changes: Vec<Change> = layers.iter().map(|&layer| short_keyframe_move(layer, 0)).collect();
        let mut out = Output::default();
        timeline.commit(0.0, &changes, &mut out);
        timeline.advance(1.0, &mut out);
        timeline.running()
    });
    assert_eq!(run.unwrap().join().unwrap(), 0);
}

#[test]
fn animations_sharing_a_timing_and_a_start_show_what_each_would_alone() {
    let spring = Timing::spring(0.8, 0.3, 0.05);
    let curve = Timing::new(Kind::Bezier(0.2, 0.9, 0.3, 1.2), 1.5, 0.0);
    let timings = [spring, spring, spring, curve, curve, linear(2.0), curve, spring];
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    let layers: Vec<LayerId> = timings.iter().map(|_| timeline.make_layer(LayerState::default())).collect();
    let starts = [0.0, 0.0, 0.1, 0.1, 0.1, 0.1, 0.0, 0.1];
    for start in [0.0, 0.1] {
        let changes: Vec<Change> = (0..timings.len()).filter(|&at| starts[at] == start).map(|at| move_to(layers[at], 1.0, timings[at], 0)).collect();
        timeline.commit(start, &changes, &mut out);
    }
    for step in 1..60 {
        let now = 0.1 + step as f64 * 0.05;
        timeline.advance(now, &mut out);
        for (at, layer) in layers.iter().enumerate() {
            let shown = timeline.presentation(*layer, Property::PositionX).unwrap();
            assert_eq!(shown.to_bits(), timings[at].progress(now - starts[at]).to_bits());
        }
    }
}

#[test]
fn invalid_single_replacement_advances_the_original_and_preserves_completion_order() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    timeline.commit(0.0, &[move_to(layer, 10.0, linear(1.0), 1)], &mut out);
    assert!(out.updates.is_empty());
    assert_eq!(out.models.len(), 1);
    let held = timeline.footprint();
    out.clear();
    timeline.commit(0.5, &[move_to(layer, f64::NAN, linear(1.0), 2)], &mut out);
    assert_eq!(timeline.presentation(layer, Property::PositionX), Some(5.0));
    assert_eq!(timeline.model(layer, Property::PositionX), Some(10.0));
    assert!(out.models.is_empty());
    assert_eq!(out.completions, [Completion { token: 2, finished: false }]);
    out.clear();
    timeline.commit(1.0, &[move_to(layer, 3.0, linear(f64::INFINITY), 3)], &mut out);
    assert_eq!(out.completions, [Completion { token: 1, finished: true }, Completion { token: 3, finished: false }]);
    assert_eq!(timeline.footprint(), held);
    assert!(!timeline.has_animations());
}

#[test]
fn registry_finds_live_ids_across_gaps() {
    let mut registry = FrameClockRegistry::new();
    let ids: Vec<_> = (0..6).map(|i| registry.add(0.0, i == 4, None)).collect();
    registry.remove(ids[0]);
    registry.remove(ids[2]);
    assert_eq!(registry.begin_delivery(), [ids[1], ids[3], ids[4], ids[5]]);
    assert!(registry.notify(ids[0], 1.0).is_none());
    assert!(registry.notify(ids[2], 1.0).is_none());
    assert!(registry.notify(ids[4], 1.0).unwrap().fast);
    assert!(!registry.notify(ids[5], 1.0).unwrap().fast);
    registry.end_delivery();
}

#[test]
fn scalar_easing_matches_bisection_at_and_around_cell_boundaries() {
    let step = 1.0 / (1 << 24) as f64;
    for (curve, x1) in [(Curve::EaseOut, 0.0), (Curve::EaseInOut, 0.42)] {
        let track = ScalarTrack::new(Values::Tween(0.0, 1.0), 1.0, curve, false);
        for cell in [1, 2, 31, 123456, 1 << 23, (1 << 24) - 1] {
            let t = cell as f64 * step;
            let u = 1.0 - t;
            let x = 3.0 * u * t * (u * x1 + t * 0.58) + t * t * t;
            for phase in [x.next_down(), x, x.next_up()] {
                let mid = if phase <= x { t - step * 0.5 } else { t + step * 0.5 };
                let expected = mid * mid * (3.0 - 2.0 * mid);
                assert_eq!(track.sample(phase).unwrap().to_bits(), expected.to_bits());
            }
        }
    }
}

fn keyframed(layer: LayerId, property: Property, destination: f64, timing: Timing, keyframes: Vec<Keyframe>, segments: Option<Vec<Segment>>) -> Change {
    Change {
        layer,
        property,
        destination,
        timing: Some(timing),
        frames: Some(Arc::new(Frames { keyframes, segments })),
        token: None,
    }
}

#[test]
fn uneven_keys_and_both_implicit_endpoints() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { position_x: -2.0, ..LayerState::default() });
    let keys: Vec<Keyframe> = (1..=63).map(|i| Keyframe { time: f64::from(i * i) / 4096.0, value: f64::from(i % 7) }).collect();
    let mut out = Output::default();
    timeline.commit(0.0, &[keyframed(layer, Property::PositionX, 8.0, linear(1.0), keys.clone(), None)], &mut out);
    let mut previous = Keyframe { time: 0.0, value: -2.0 };
    for key in keys.into_iter().chain([Keyframe { time: 1.0, value: 8.0 }]) {
        timeline.advance((previous.time + key.time) / 2.0, &mut out);
        assert_eq!(timeline.presentation(layer, Property::PositionX), Some((previous.value + key.value) / 2.0));
        timeline.advance(key.time, &mut out);
        assert_eq!(timeline.presentation(layer, Property::PositionX), Some(key.value));
        previous = key;
    }
    assert!(!timeline.has_animations());
}

#[test]
fn a_spring_can_overshoot_and_return_to_earlier_segments() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let timing = Timing::new(Kind::Spring { mass: 1.0, stiffness: 100.0, damping: 0.0, spring_duration: 0.0 }, 1.0, 0.0);
    let keys: Vec<Keyframe> = (1..=15).map(|i| Keyframe { time: f64::from(i) / 16.0, value: f64::from(i * i) }).collect();
    let mut out = Output::default();
    timeline.commit(0.0, &[keyframed(layer, Property::PositionX, 256.0, timing, keys, None)], &mut out);
    for i in 1..=90 {
        let time = f64::from(i) / 100.0;
        let x = timing.progress(time) * 16.0;
        let start = x.floor().min(15.0);
        let expected = start * start + (x - start) * (2.0 * start + 1.0);
        timeline.advance(time, &mut out);
        assert!(near(timeline.presentation(layer, Property::PositionX).unwrap(), expected, 1e-10));
    }
}

fn x(timeline: &Timeline, layer: LayerId) -> Option<f64> {
    timeline.presentation(layer, Property::PositionX)
}

#[test]
fn a_basic_track_interpolates_opposite_finite_extremes() {
    let mut timeline = Timeline::new();
    let limit = f64::MAX;
    let layer = timeline.make_layer(LayerState { position_x: -limit, ..LayerState::default() });
    let mut out = Output::default();
    let change = Change { layer, property: Property::PositionX, destination: limit, timing: Some(linear(1.0)), frames: None, token: None };
    timeline.commit(0.0, &[change], &mut out);
    timeline.advance(0.5, &mut out);
    assert_eq!(x(&timeline, layer), Some(0.0));
    timeline.advance(1.0, &mut out);
    assert_eq!(x(&timeline, layer), Some(limit));
}

#[test]
fn keyframes_return_to_the_starting_value_through_unequal_segments() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { position_x: 2.0, ..LayerState::default() });
    let mut out = Output::default();
    let keys = vec![Keyframe { time: 0.25, value: 12.0 }, Keyframe { time: 0.75, value: -4.0 }];
    let mut change = keyframed(layer, Property::PositionX, 2.0, linear(1.0), keys, None);
    change.token = Some(1);
    timeline.commit(0.0, &[change], &mut out);
    for (time, value) in [(0.125, 7.0), (0.25, 12.0), (0.5, 4.0), (0.75, -4.0), (0.875, -1.0)] {
        timeline.advance(time, &mut out);
        assert_eq!(x(&timeline, layer), Some(value), "time {time}");
        assert_eq!(timeline.model(layer, Property::PositionX), Some(2.0));
        assert!(out.completions.is_empty());
    }
    timeline.advance(1.0, &mut out);
    assert_eq!(x(&timeline, layer), Some(2.0));
    assert_eq!(out.completions, [Completion { token: 1, finished: true }]);
}

#[test]
fn a_bezier_maps_elapsed_time_before_selecting_the_keyframe_segment() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let curve = Timing::new(Kind::Bezier(0.0, 0.0, 0.0, 1.0), 1.0, 0.0);
    let mut out = Output::default();
    timeline.commit(0.0, &[keyframed(layer, Property::PositionY, 10.0, curve, vec![Keyframe { time: 0.25, value: 4.0 }], None)], &mut out);
    timeline.advance(0.125, &mut out);
    assert!(near(timeline.presentation(layer, Property::PositionY).unwrap(), 6.0, 0.001));
    timeline.advance(0.421875, &mut out);
    assert!(near(timeline.presentation(layer, Property::PositionY).unwrap(), 8.75, 0.001));
}

#[test]
fn a_spring_first_peak_overshoots_position_and_clamps_opacity() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { opacity: 0.0, ..LayerState::default() });
    let spring = Timing::new(Kind::Spring { mass: 1.0, stiffness: 25.0, damping: 6.0, spring_duration: 0.0 }, 2.0, 0.0);
    let mut out = Output::default();
    let changes = [
        Change { layer, property: Property::PositionX, destination: 1.0, timing: Some(spring), frames: None, token: None },
        Change { layer, property: Property::Opacity, destination: 1.0, timing: Some(spring), frames: None, token: None },
    ];
    timeline.commit(0.0, &changes, &mut out);
    timeline.advance(std::f64::consts::FRAC_PI_4, &mut out);
    assert!(near(x(&timeline, layer).unwrap(), 1.094780224842155, 1e-12));
    assert_eq!(timeline.presentation(layer, Property::Opacity), Some(1.0));
    timeline.advance(2.0, &mut out);
    assert_eq!(x(&timeline, layer), Some(1.0));
    assert_eq!(timeline.presentation(layer, Property::PositionY), Some(0.0));
    assert_eq!(timeline.presentation(layer, Property::Opacity), Some(1.0));
    assert!(!timeline.has_animations());
}

#[test]
fn opacity_clamps_the_model_and_the_presented_keyframes() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { opacity: 0.5, ..LayerState::default() });
    let mut out = Output::default();
    timeline.commit(0.0, &[keyframed(layer, Property::Opacity, 2.0, linear(1.0), vec![Keyframe { time: 0.5, value: -1.0 }], None)], &mut out);
    assert_eq!(timeline.model(layer, Property::Opacity), Some(1.0));
    timeline.advance(0.5, &mut out);
    assert_eq!(timeline.presentation(layer, Property::Opacity), Some(0.0));
    timeline.advance(1.0, &mut out);
    assert_eq!(timeline.presentation(layer, Property::Opacity), Some(1.0));
}

#[test]
fn invalid_writes_leave_a_running_animation_intact() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    timeline.commit(0.0, &[move_to(layer, 8.0, linear(1.0), 1)], &mut out);
    let middle = Keyframe { time: 0.5, value: 3.0 };
    let invalid = [
        (f64::NAN, vec![]),
        (f64::INFINITY, vec![]),
        (9.0, vec![Keyframe { time: 0.0, value: 2.0 }]),
        (9.0, vec![Keyframe { time: 1.0, value: 2.0 }]),
        (9.0, vec![Keyframe { time: f64::NAN, value: 2.0 }]),
        (9.0, vec![Keyframe { time: 0.4, value: f64::NEG_INFINITY }]),
        (9.0, vec![middle, middle]),
        (9.0, vec![middle, Keyframe { time: 0.25, value: 4.0 }]),
    ];
    for (value, frames) in invalid {
        out.clear();
        let mut change = move_to(layer, value, linear(1.0), 2);
        if !frames.is_empty() {
            change.frames = Some(Arc::new(Frames { keyframes: frames.clone(), segments: None }));
        }
        timeline.commit(0.25, &[change], &mut out);
        assert_eq!(out.completions, [Completion { token: 2, finished: false }], "value {value}, frames {frames:?}");
        assert_eq!(timeline.model(layer, Property::PositionX), Some(8.0));
        assert_eq!(x(&timeline, layer), Some(2.0));
    }
    timeline.advance(1.0, &mut out);
    assert_eq!(x(&timeline, layer), Some(8.0));
}

#[test]
fn invalid_spring_parameters_do_not_cancel_active_motion() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    timeline.commit(0.0, &[move_to(layer, 8.0, linear(1.0), 1)], &mut out);
    let invalid = [Timing::spring(0.5, f64::INFINITY, 0.0), Timing::spring(f64::NAN, 0.0, 0.0), Timing::spring(0.5, 0.0, f64::NEG_INFINITY)];
    for (timing, token) in invalid.into_iter().zip(2..) {
        timeline.commit(0.25, &[move_to(layer, 9.0, timing, token)], &mut out);
        assert_eq!(timeline.model(layer, Property::PositionX), Some(8.0));
        assert_eq!(x(&timeline, layer), Some(2.0));
    }
    let refused = [2, 3, 4].map(|token| Completion { token, finished: false });
    assert_eq!(out.completions, refused);
    timeline.advance(1.0, &mut out);
    assert_eq!(x(&timeline, layer), Some(8.0));
}

#[test]
fn a_layer_starts_from_the_state_it_was_made_with() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { position_x: 20.0, position_y: 3.0, opacity: 0.5 });
    let mut out = Output::default();
    let change = Change { layer, property: Property::PositionX, destination: 40.0, timing: Some(linear(1.0)), frames: None, token: None };
    timeline.commit(0.0, &[change], &mut out);
    timeline.advance(0.5, &mut out);
    assert_eq!(x(&timeline, layer), Some(30.0));
    assert_eq!(timeline.presentation(layer, Property::PositionY), Some(3.0));
    assert_eq!(timeline.presentation(layer, Property::Opacity), Some(0.5));
}

#[test]
fn completions_of_one_frame_come_in_the_order_their_changes_were_made() {
    let mut timeline = Timeline::new();
    let layers = [0, 1, 2].map(|_| timeline.make_layer(LayerState::default()));
    let mut out = Output::default();
    let changes = [0, 1, 2].map(|index| move_to(layers[index], 10.0, linear(1.0), index as u64));
    timeline.commit(0.0, &changes, &mut out);
    timeline.advance(2.0, &mut out);
    assert_eq!(out.completions, [0, 1, 2].map(|token| Completion { token, finished: true }));
}

#[test]
fn an_immediate_replacement_cancels_the_running_animation_once() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    timeline.commit(0.0, &[move_to(layer, 20.0, linear(1.0), 1)], &mut out);
    timeline.advance(0.5, &mut out);
    assert!(out.completions.is_empty());
    let replacement = Change { layer, property: Property::PositionX, destination: 3.0, timing: None, frames: None, token: Some(2) };
    timeline.commit(0.5, &[replacement], &mut out);
    let expected = [Completion { token: 1, finished: false }, Completion { token: 2, finished: true }];
    assert_eq!(out.completions.len(), 2);
    assert!(expected.iter().all(|completion| out.completions.contains(completion)));
    assert!(!timeline.has_animations());
    assert_eq!(x(&timeline, layer), Some(3.0));
    timeline.advance(2.0, &mut out);
    assert_eq!(out.completions.len(), 2);
    assert!(expected.iter().all(|completion| out.completions.contains(completion)));
    assert_eq!(timeline.model(layer, Property::PositionX), Some(3.0));
    for property in [Property::PositionX, Property::PositionY, Property::Opacity] {
        assert_eq!(timeline.presentation(layer, property), timeline.model(layer, property));
    }
}

fn cube() -> Easing {
    Easing::new(1.0 / 3.0, 0.0, 2.0 / 3.0, 0.0).unwrap()
}

fn values(out: &Output) -> Vec<f64> {
    out.updates.iter().map(|update| update.value).collect()
}

#[test]
fn hold_jumps_at_keys_and_does_not_render_during_plateaus() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    let keys = vec![Keyframe { time: 0.25, value: 8.0 }, Keyframe { time: 0.75, value: -4.0 }];
    let mut change = keyframed(layer, Property::PositionX, 0.0, linear(1.0), keys, Some(vec![Segment::Hold, Segment::Hold, Segment::Hold]));
    change.token = Some(1);
    timeline.commit(0.0, &[change], &mut out);
    timeline.advance(0.25_f64.next_down(), &mut out);
    assert!(out.updates.is_empty());
    timeline.advance(0.25, &mut out);
    timeline.advance(0.75_f64.next_down(), &mut out);
    assert_eq!(values(&out), [8.0]);
    timeline.advance(0.75, &mut out);
    timeline.advance(0.99, &mut out);
    assert_eq!(values(&out), [8.0, -4.0]);
    assert!(out.completions.is_empty());
    timeline.advance(1.0, &mut out);
    assert_eq!(values(&out), [8.0, -4.0, 0.0]);
    assert_eq!(out.completions, [Completion { token: 1, finished: true }]);
}

#[test]
fn a_delayed_global_curve_selects_the_interval_before_local_easing() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let timing = Timing::new(Kind::Bezier(0.0, 0.0, 0.0, 1.0), 8.0, 2.0);
    let mut out = Output::default();
    let keys = vec![Keyframe { time: 0.25, value: 8.0 }, Keyframe { time: 0.75, value: 24.0 }];
    let segments = vec![Segment::Hold, Segment::Eased(cube()), Segment::Linear];
    timeline.commit(4.0, &[keyframed(layer, Property::PositionY, 32.0, timing, keys, Some(segments))], &mut out);
    timeline.advance(6.0, &mut out);
    assert_eq!(timeline.presentation(layer, Property::PositionY), Some(0.0));
    timeline.advance(7.0, &mut out);
    assert!(near(timeline.presentation(layer, Property::PositionY).unwrap(), 10.0, 1e-10));
    timeline.advance(9.375, &mut out);
    assert!(near(timeline.presentation(layer, Property::PositionY).unwrap(), 27.0, 1e-10));
}

#[test]
fn a_spring_revisits_mixed_segments_against_a_piecewise_reference() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let spring = Timing::new(Kind::Spring { mass: 1.0, stiffness: 100.0, damping: 0.0, spring_duration: 0.0 }, 2.0, 0.0);
    let times: Vec<f64> = (0..=32).map(|i| f64::from(i * i) / 1024.0).collect();
    let frames: Vec<Keyframe> = (1..32).map(|i| Keyframe { time: times[i], value: i as f64 }).collect();
    let modes = [Segment::Hold, Segment::Eased(cube()), Segment::Linear];
    let mut out = Output::default();
    let changes = [
        keyframed(layer, Property::PositionX, 32.0, spring, frames.clone(), Some((0..32).map(|i| modes[i % 3]).collect())),
        keyframed(layer, Property::PositionY, 32.0, spring, frames, Some(vec![Segment::Linear; 32])),
    ];
    timeline.commit(0.0, &changes, &mut out);
    for tick in 1..1000 {
        let time = f64::from(tick) / 500.0;
        let x = 1.0 - (10.0 * time).cos();
        let i = times.iter().rposition(|&start| start <= x && start < 1.0).unwrap_or(0);
        let u = (x - times[i]) / (times[i + 1] - times[i]);
        let expected = match i % 3 {
            0 => 0.0,
            1 => (u * u * u).min(1.0),
            _ => u,
        };
        timeline.advance(time, &mut out);
        assert!(near(timeline.presentation(layer, Property::PositionX).unwrap(), i as f64 + expected, 1e-10));
        assert!(near(timeline.presentation(layer, Property::PositionY).unwrap(), i as f64 + u, 1e-10));
    }
}

#[test]
fn skipped_frames_retarget_from_the_eased_value_into_a_single_hold() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    let segments = vec![Segment::Linear, Segment::Eased(cube())];
    let mut first = keyframed(layer, Property::PositionX, 40.0, linear(1.0), vec![Keyframe { time: 0.5, value: 8.0 }], Some(segments));
    first.token = Some(1);
    timeline.commit(0.0, &[first], &mut out);
    let mut second = keyframed(layer, Property::PositionX, -10.0, linear(1.0), vec![], Some(vec![Segment::Hold]));
    second.token = Some(2);
    timeline.commit(0.75, &[second], &mut out);
    assert_eq!(out.completions, [Completion { token: 1, finished: false }]);
    assert_eq!(timeline.model(layer, Property::PositionX), Some(-10.0));
    assert!(near(x(&timeline, layer).unwrap(), 12.0, 1e-12));
    timeline.advance(1.5, &mut out);
    assert!(near(x(&timeline, layer).unwrap(), 12.0, 1e-12));
    timeline.advance(1.75, &mut out);
    assert_eq!(x(&timeline, layer), Some(-10.0));
    assert_eq!(out.completions, [Completion { token: 1, finished: false }, Completion { token: 2, finished: true }]);
}

#[test]
fn malformed_segment_counts_cannot_displace_the_active_track() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    let mut first = keyframed(layer, Property::PositionX, 64.0, linear(1.0), vec![], Some(vec![Segment::Eased(cube())]));
    first.token = Some(1);
    timeline.commit(0.0, &[first], &mut out);
    for (count, token) in [0, 1, 3].into_iter().zip(2..) {
        let mut change = keyframed(layer, Property::PositionX, 99.0, linear(1.0), vec![Keyframe { time: 0.5, value: 3.0 }], Some(vec![Segment::Hold; count]));
        change.token = Some(token);
        timeline.commit(0.5, &[change], &mut out);
    }
    let refused = [2, 3, 4].map(|token| Completion { token, finished: false });
    assert_eq!(out.completions, refused);
    assert_eq!(timeline.model(layer, Property::PositionX), Some(64.0));
    assert!(near(x(&timeline, layer).unwrap(), 8.0, 1e-12));
    timeline.advance(1.0, &mut out);
    assert_eq!(out.completions[..3], refused);
    assert_eq!(out.completions[3..], [Completion { token: 1, finished: true }]);
}

#[test]
fn local_overshoot_is_constrained_only_for_opacity() {
    let curve = Easing::new(0.0, 2.0, 1.0, 2.0).unwrap();
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { opacity: 0.0, ..LayerState::default() });
    let mut out = Output::default();
    let changes = [Property::PositionX, Property::Opacity].map(|property| keyframed(layer, property, 1.0, linear(1.0), vec![], Some(vec![Segment::Eased(curve)])));
    timeline.commit(0.0, &changes, &mut out);
    timeline.advance(0.5, &mut out);
    assert_eq!(x(&timeline, layer), Some(1.625));
    assert_eq!(timeline.presentation(layer, Property::Opacity), Some(1.0));
}

const RESIDUAL_SIZE: (f64, f64) = (100.0, 40.0);

fn residual(from: (f64, f64), to: (f64, f64), old: Option<(f64, f64)>) -> Option<ResidualMotion> {
    ResidualMotion::new(from, to, old.unwrap_or(RESIDUAL_SIZE), RESIDUAL_SIZE)
}

#[test]
fn only_a_change_starts_a_move() {
    assert_eq!(residual((0.0, 0.0), (0.0, 0.0), None), None);
    assert_eq!(residual((0.001, -0.001), (0.0, 0.0), None), None);
    let slide = residual((3.0, 10.0), (3.0, 30.0), None).unwrap();
    assert_eq!((slide.x, slide.y), (0.0, -20.0));
    assert_eq!([slide.moves(), slide.changes_height(), slide.changes_width()], [true, false, false]);
    let grown = residual((0.0, 0.0), (0.0, 0.0), Some((90.0, 40.0005))).unwrap();
    assert_eq!([grown.moves(), grown.changes_height(), grown.changes_width()], [false, false, true]);
    assert_eq!(grown.width, -10.0);
}

#[test]
fn a_new_move_takes_over_the_rest_of_the_earlier_ones_without_a_jump() {
    let first = (0.0, 100.0);
    let second = (8.0, 160.0);
    let third = (8.0, 90.0);
    let running = [((-4.0, 60.0), 0.25), ((first.0 - second.0, first.1 - second.1), 0.75)];
    let shown = running.iter().fold(second, |at: (f64, f64), (offset, left)| (at.0 + offset.0 * left, at.1 + offset.1 * left));
    let mut motion = residual(second, third, None).unwrap();
    for (offset, left) in running {
        motion.fold_offset(offset, left);
    }
    assert!((third.0 + motion.x - shown.0).abs() <= 1e-12);
    assert!((third.1 + motion.y - shown.1).abs() <= 1e-12);
}

#[test]
fn a_running_resize_adds_to_its_own_side() {
    let mut motion = residual((0.0, 0.0), (0.0, 0.0), Some((100.0, 60.0))).unwrap();
    motion.fold_height(-30.0, 0.5);
    motion.fold_width(8.0, 0.25);
    assert_eq!((motion.width, motion.height), (2.0, 5.0));
    motion.fold_height(-5.0, 1.0);
    assert_eq!([motion.moves(), motion.changes_height(), motion.changes_width()], [false, false, true]);
}

#[test]
fn a_move_that_has_not_started_has_no_elapsed_time() {
    assert_eq!(ResidualMotion::elapsed(0.0, 12.0), 0.0);
    assert_eq!(ResidualMotion::elapsed(10.0, 12.0), 2.0);
}

#[test]
fn only_moves_of_place_or_size_disturb_the_fold() {
    let paths: [Option<&[u8]>; 6] =
        [Some(b"position"), Some(b"position.y"), Some(b"bounds.size.height"), Some(b"opacity"), Some(b"transform"), None];
    assert_eq!(paths.map(ResidualMotion::disturbs), [true, true, true, false, false, false]);
}

#[test]
fn settling_duration_uses_core_animation_defaults_for_rejected_values() {
    for (mass, stiffness, damping, seconds) in [
        (0., 25., 6., 2.4891236889725197),
        (-3., 25., 6., 2.4891236889725197),
        (2., 0., 8., 3.583088163555722),
        (2., -1., 8., 3.583088163555722),
        (3., 1000., -1., 4.197278265093181),
        (0., 0., -1., 1.4727003346780927),
        (1., 100., 0., f32::MAX as f64),
    ] {
        let duration = Timing::settling_duration(mass, stiffness, damping);
        assert!((duration / seconds - 1.).abs() < 1e-12, "{mass} {stiffness} {damping}: {duration}");
    }
}

#[test]
fn delayed_copies_sample_the_same_repeating_track() {
    let keys = vec![Key { at: 0., value: 0. }, Key { at: 0.5, value: 1. }, Key { at: 1., value: 0. }];
    let track = ScalarTrack::new(Values::Keyframes(keys), 2., Curve::Linear, true);
    assert_eq!(track.sample(2.25), Some(0.25));
    assert_eq!(track.sample(0.75), Some(0.75));
    assert_eq!(track.sample(-1.), Some(0.));
    assert_eq!(track.sample(2.), Some(0.));
}

#[test]
fn easing_and_invalid_tracks() {
    let fade = ScalarTrack::new(Values::Tween(1., 0.), 1., Curve::EaseOut, false);
    assert!((fade.sample(0.5).unwrap() - 0.31536).abs() <= 0.00001);
    assert_eq!(fade.sample(3.), Some(0.));
    let trim = ScalarTrack::new(Values::Tween(0., 1.), 2., Curve::EaseInOut, false);
    assert!((trim.sample(1.).unwrap() - 0.5).abs() <= 0.000001);
    assert_eq!(trim.sample(f64::NAN), None);
    assert!(!ScalarTrack::new(Values::Tween(0., 1.), 0., Curve::Linear, false).is_valid());
    let keys = vec![Key { at: 0., value: 0. }, Key { at: 0., value: 1. }, Key { at: 1., value: 1. }];
    assert!(!ScalarTrack::new(Values::Keyframes(keys), 1., Curve::Linear, false).is_valid());
}

#[test]
fn repeating_track_wraps_only_at_the_boundary() {
    let duration = 0.1;
    let track = ScalarTrack::new(Values::Tween(0., 1.), duration, Curve::Linear, true);
    let boundary = 5. * duration;
    assert!(track.sample(boundary.next_down()).unwrap() > 0.99);
    assert_eq!(track.sample(boundary), Some(0.));
    assert!(track.sample(boundary.next_up()).unwrap() < 0.01);
}

fn set(layer: LayerId, property: Property, destination: f64, timing: Option<Timing>, token: u64) -> Change {
    Change { layer, property, destination, timing, frames: None, token: Some(token) }
}

fn ended(token: u64) -> Completion {
    Completion { token, finished: true }
}

fn cancelled(token: u64) -> Completion {
    Completion { token, finished: false }
}

#[test]
fn springs_settle_and_move_as_in_core_animation() {
    for (mass, stiffness, damping, duration) in [
        (1., 100., 10., 1.4727003346780927),
        (1., 157.9, 25.13, 0.9062537844901495),
        (3., 1000., 500., 0.6),
        (1., 100., 1., 13.91321015404625),
        (1., 100., 20., 1.),
        (1., 100., 40., 1.),
        (2., 50., 5., 5.709949219777522),
        (1., 1000., 5., 2.7936290965492487),
        (1., 1., 2., 9.3),
        (1., 157.9, 20., 0.7746818360646033),
        (10000., 1., 1., 138254.8576536679),
        (1., 100., 0., 3.4028234663852886e38),
    ] {
        let own = Timing::settling_duration(mass, stiffness, damping);
        assert!(near(own / duration, 1., 1e-9), "{mass} {stiffness} {damping}: {own}");
    }
    let spring = |mass, stiffness, damping, spring_duration| {
        let mut timing = Timing::new(Kind::Spring { mass, stiffness, damping, spring_duration }, 0.5, 0.);
        timing.duration = timing.playing_duration();
        timing
    };
    for (timing, expected) in [
        (spring(3., 1000., 500., 0.), 54.47784066200256),
        (spring(1., 100., 10., 0.), 34.02998447418213),
    ] {
        let mut timeline = Timeline::new();
        let layer = timeline.make_layer(LayerState::default());
        let mut out = Output::default();
        timeline.commit(0., &[move_to(layer, 100., timing, 1)], &mut out);
        timeline.advance(0.1, &mut out);
        let shown = x(&timeline, layer).unwrap();
        assert!(near(shown, expected, 1e-3), "{shown} {expected}");
    }
    assert_eq!(spring(1., 1., 1., 3.).duration, 0.5);
}

#[test]
fn every_part_of_a_property_moves_halfway() {
    for (from, to, half) in [
        (0., 3., 1.5), (1., 2., 1.5), (0., 2., 1.), (4., 0., 2.), (2., 4., 3.), (0., 6., 3.), (0., 4., 2.),
        (-10., 10., 0.), (0., 8., 4.), (0., 10., 5.), (0., 1., 0.5), (1., 1., 1.),
    ] {
        let mut timeline = Timeline::new();
        let layer = timeline.make_layer(LayerState { position_x: from, position_y: from, ..LayerState::default() });
        let mut out = Output::default();
        let changes = [Property::PositionX, Property::PositionY].map(|property| set(layer, property, to, Some(linear(1.)), 1));
        timeline.commit(0., &changes, &mut out);
        timeline.advance(0.5, &mut out);
        for property in [Property::PositionX, Property::PositionY] {
            assert_eq!(timeline.presentation(layer, property), Some(half), "{from} {to}");
        }
    }
}

#[test]
fn an_interrupted_spring_goes_on_from_where_it_is() {
    let spring = Timing::spring(0.4, 0.3, 0.);
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    timeline.commit(0., &[move_to(layer, 100., spring, 1)], &mut out);
    timeline.advance(0.1, &mut out);
    let before = x(&timeline, layer).unwrap();
    assert!((10. ..=95.).contains(&before), "{before}");
    timeline.commit(0.1, &[move_to(layer, 0., spring, 2)], &mut out);
    assert_eq!(x(&timeline, layer), Some(before));
    timeline.advance(0.101, &mut out);
    assert!(near(x(&timeline, layer).unwrap(), before, 0.5));
    timeline.advance(60., &mut out);
    assert_eq!(out.completions, [cancelled(1), ended(2)]);
    assert!(!timeline.has_animations());
}

#[test]
fn completions_come_once_with_the_right_flag() {
    let mut timeline = Timeline::new();
    let [a, c] = [0; 2].map(|_| timeline.make_layer(LayerState { opacity: 0., ..LayerState::default() }));
    let mut out = Output::default();
    let fade = |layer, to, token| set(layer, Property::Opacity, to, Some(linear(1.)), token);
    timeline.commit(0., &[fade(a, 1., 1)], &mut out);
    timeline.commit(0., &[fade(c, 1., 2)], &mut out);
    timeline.commit(0.5, &[fade(c, 1., 3)], &mut out);
    assert_eq!(out.completions, [cancelled(2)]);
    timeline.advance(1., &mut out);
    timeline.advance(1., &mut out);
    assert_eq!(out.completions, [cancelled(2), ended(1)]);
    timeline.remove(c, &mut out);
    timeline.remove(c, &mut out);
    assert_eq!(out.completions, [cancelled(2), ended(1), cancelled(3)]);
    timeline.advance(5., &mut out);
    assert_eq!(timeline.presentation(a, Property::Opacity), Some(1.));
    assert!(!timeline.has_animations());
    timeline.remove(a, &mut out);
    assert_eq!(out.completions.len(), 3);
    assert_eq!(timeline.presentation(a, Property::Opacity), None);
}

#[test]
fn a_late_move_shows_its_first_value_until_it_begins() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { position_x: 2., ..LayerState::default() });
    let mut out = Output::default();
    let late = Timing::new(Kind::Timing(Preset::Linear), 1., 0.5);
    timeline.commit(10., &[move_to(layer, 4., late, 1)], &mut out);
    for (now, shown) in [(10., 2.), (10.5, 2.), (11., 3.), (11.4, 3.8)] {
        timeline.advance(now, &mut out);
        assert!(near(x(&timeline, layer).unwrap(), shown, 1e-9), "{now}");
        assert!(timeline.has_animations() && out.completions.is_empty(), "{now}");
    }
    timeline.advance(11.5, &mut out);
    assert_eq!(out.completions, [ended(1)]);
    assert!(!timeline.has_animations());
}

#[test]
fn what_cannot_be_played_ends_at_once() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState { opacity: 0., ..LayerState::default() });
    let mut out = Output::default();
    let fade = |to, timing| set(layer, Property::Opacity, to, Some(timing), 1);
    timeline.commit(0., &[fade(0.5, linear(0.))], &mut out);
    assert_eq!(out.completions, [ended(1)]);
    timeline.advance(1., &mut out);
    assert_eq!(timeline.presentation(layer, Property::Opacity), Some(0.5));
    out.clear();
    let massless = Kind::Spring { mass: 0., stiffness: 1., damping: 1., spring_duration: 0. };
    let broken = [
        (f64::NAN, linear(1.)),
        (f64::INFINITY, linear(1.)),
        (1., linear(f64::NAN)),
        (1., linear(f64::INFINITY)),
        (1., Timing::new(Kind::Bezier(2., 0., 0., 1.), 1., 0.)),
        (1., Timing::new(massless, 1., 0.)),
        (1., Timing::spring(f64::NAN, 0., 0.)),
    ];
    for (to, timing) in broken {
        timeline.commit(1., &[fade(to, timing)], &mut out);
    }
    assert_eq!(out.completions, [cancelled(1); 7]);
    assert!(out.updates.is_empty() && !timeline.has_animations());
    assert_eq!(timeline.model(layer, Property::Opacity), Some(0.5));
}

#[test]
fn extreme_times_stay_within_the_values() {
    let extremes = [1e-310, f64::from_bits(1), 1., 1e300, f64::MAX];
    for duration in extremes {
        for keyframes in [vec![], vec![Keyframe { time: 0.5, value: 1. }]] {
            for hold in [false, true] {
                let segments = hold.then(|| vec![Segment::Hold; keyframes.len() + 1]);
                let mut timeline = Timeline::new();
                let layer = timeline.make_layer(LayerState::default());
                let mut out = Output::default();
                let frames = Some(Arc::new(Frames { keyframes: keyframes.clone(), segments }));
                timeline.commit(0., &[Change { frames, ..move_to(layer, 2., linear(duration), 1) }], &mut out);
                for now in [0., 0.5, 1e9, f64::MAX] {
                    timeline.advance(now, &mut out);
                    let shown = x(&timeline, layer).unwrap();
                    assert!((0. ..=2.).contains(&shown), "{duration} {now} {shown}");
                }
                assert_eq!(out.completions, [ended(1)], "{duration}");
                assert_eq!(x(&timeline, layer), Some(2.), "{duration}");
            }
        }
    }
}

#[test]
fn a_frame_shows_its_values_before_it_reports_every_end() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    let update = |property, value| Update { layer, property, value };
    timeline.commit(0., &[set(layer, Property::PositionX, 1., None, 1), set(layer, Property::Opacity, 0., None, 2)], &mut out);
    assert_eq!(out.updates, [update(Property::PositionX, 1.), update(Property::Opacity, 0.)]);
    assert_eq!(out.completions, [ended(1), ended(2)]);
    for (now, to) in [(1., 2.), (2., 3.)] {
        out.clear();
        timeline.commit(now, &[set(layer, Property::PositionX, to, None, 3)], &mut out);
        assert_eq!(out.updates, [update(Property::PositionX, to)]);
        assert_eq!(out.completions, [ended(3)]);
    }
    assert_eq!(timeline.model(layer, Property::PositionX), Some(3.));
}

#[test]
fn a_removed_layer_cancels_each_move_once_and_refuses_later_ones() {
    let mut timeline = Timeline::new();
    let [old, fresh] = [0; 2].map(|_| timeline.make_layer(LayerState::default()));
    let mut out = Output::default();
    let moves = [Property::PositionX, Property::PositionY].map(|property| set(old, property, 10., Some(linear(1.)), 1 + property as u64));
    timeline.commit(0., &moves, &mut out);
    assert!(out.updates.is_empty());
    timeline.remove(old, &mut out);
    timeline.remove(old, &mut out);
    assert!(!timeline.is_attached(old) && !timeline.has_animations());
    timeline.commit(1., &[set(old, Property::PositionX, 99., None, 3)], &mut out);
    assert_eq!(out.completions, [cancelled(1), cancelled(2), cancelled(3)]);
    timeline.commit(1., &[set(fresh, Property::PositionX, 20., None, 4)], &mut out);
    timeline.advance(2., &mut out);
    assert_eq!(out.updates, [Update { layer: fresh, property: Property::PositionX, value: 20. }]);
    assert_eq!(x(&timeline, fresh), Some(20.));
    assert_eq!(x(&timeline, old), None);
}

#[test]
fn a_new_target_waits_for_its_own_end_when_the_old_one_is_cancelled() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    timeline.commit(0., &[move_to(layer, 10., linear(1.), 1)], &mut out);
    timeline.commit(0.5, &[move_to(layer, 20., linear(1.), 2), set(layer, Property::Opacity, 1., None, 3)], &mut out);
    assert_eq!(out.completions, [cancelled(1), ended(3)]);
    assert_eq!(timeline.model(layer, Property::PositionX), Some(20.));
    assert_eq!(x(&timeline, layer), Some(5.));
    timeline.advance(1.5, &mut out);
    assert_eq!(out.completions, [cancelled(1), ended(3), ended(2)]);
    assert_eq!(x(&timeline, layer), Some(20.));
    assert!(!timeline.has_animations());
}

#[test]
fn unchanged_and_refused_writes_report_once_each() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    for index in 0..=10_000 {
        let valid = index % 2 == 0;
        timeline.commit(if valid { 0. } else { f64::NAN }, &[set(layer, Property::Opacity, 1., None, index)], &mut out);
        assert_eq!(out.completions.last(), Some(&Completion { token: index, finished: valid }));
    }
    assert_eq!(out.completions.len(), 10_001);
    assert!(out.updates.is_empty());
}

#[test]
fn a_dropped_layer_gives_its_place_to_the_next_one() {
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    for step in 0..100 {
        let layer = timeline.make_layer(LayerState::default());
        assert_eq!(layer.index(), 0, "{step}");
        timeline.commit(f64::from(step), &[set(layer, Property::Opacity, 0.5, None, 1)], &mut out);
        timeline.remove(layer, &mut out);
    }
    let layers: Vec<_> = (0..2000).map(|_| timeline.make_layer(LayerState::default())).collect();
    let changes: Vec<_> = layers.iter().map(|&layer| set(layer, Property::Opacity, 0.5, None, 1)).collect();
    timeline.commit(100., &changes, &mut out);
    for layer in layers {
        timeline.remove(layer, &mut out);
    }
    let next = timeline.make_layer(LayerState::default());
    timeline.commit(101., &[set(next, Property::Opacity, 0.5, None, 1)], &mut out);
    assert!(next.index() < 2000);
}

#[test]
fn a_removed_layer_stays_silent_after_its_place_is_taken() {
    let mut timeline = Timeline::new();
    let old = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    timeline.commit(0., &[set(old, Property::PositionY, 10., Some(linear(1.)), 1)], &mut out);
    timeline.remove(old, &mut out);
    assert!(!timeline.is_attached(old) && !timeline.has_animations());
    assert_eq!(out.completions, [cancelled(1)]);
    let fresh = timeline.make_layer(LayerState::default());
    assert_ne!(old, fresh);
    out.clear();
    timeline.commit(0., &[set(fresh, Property::PositionY, 5., Some(linear(1.)), 2), set(old, Property::PositionY, 99., None, 3)], &mut out);
    timeline.remove(old, &mut out);
    assert_eq!(out.completions, [cancelled(3)]);
    timeline.advance(2., &mut out);
    assert_eq!(out.completions, [cancelled(3), ended(2)]);
    assert_eq!(timeline.presentation(old, Property::PositionY), None);
    assert!(timeline.is_attached(fresh));
    assert_eq!(out.updates, [Update { layer: fresh, property: Property::PositionY, value: 5. }]);
}

#[test]
fn a_move_that_starts_at_the_end_of_another_goes_on_from_there() {
    let mut timeline = Timeline::new();
    let layer = timeline.make_layer(LayerState::default());
    let mut out = Output::default();
    let shown = |value| Update { layer, property: Property::PositionX, value };
    timeline.commit(0., &[move_to(layer, 4., linear(1.), 1)], &mut out);
    timeline.advance(1., &mut out);
    assert_eq!((&out.updates[..], &out.completions[..]), (&[shown(4.)][..], &[ended(1)][..]));
    timeline.commit(1., &[move_to(layer, 8., linear(1.), 2)], &mut out);
    assert_eq!(timeline.model(layer, Property::PositionX), Some(8.));
    assert_eq!(x(&timeline, layer), Some(4.));
    assert!(timeline.has_animations());
    timeline.advance(2., &mut out);
    assert_eq!((&out.updates[..], &out.completions[..]), (&[shown(4.), shown(8.)][..], &[ended(1), ended(2)][..]));
    assert!(!timeline.has_animations());
}

#[test]
fn a_layer_without_a_place_is_refused_and_changes_nothing() {
    let mut owner = Timeline::new();
    let mut foreign = Timeline::new();
    let layer = owner.make_layer(LayerState::default());
    let mut out = Output::default();
    owner.commit(0., &[set(layer, Property::Opacity, 0., Some(linear(1.)), 1)], &mut out);
    let mut refused = Output::default();
    foreign.commit(0., &[set(LayerId::new(u32::MAX, u32::MAX), Property::Opacity, 0.25, None, 2)], &mut refused);
    foreign.remove(LayerId::new(u32::MAX, u32::MAX), &mut refused);
    assert_eq!(refused.completions, [cancelled(2)]);
    assert!(refused.updates.is_empty());
    assert!(owner.is_attached(layer));
    assert_eq!(owner.model(layer, Property::Opacity), Some(0.));
    assert_eq!(owner.presentation(layer, Property::Opacity), Some(1.));
    owner.advance(1., &mut out);
    assert_eq!(owner.presentation(layer, Property::Opacity), Some(0.));
}
