mod common;

use common::assert_near;
use loom_motion::*;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, PI};

const HALF: FireTimerEvents = FireTimerEvents { half: true, timeout: false };
const TIMEOUT: FireTimerEvents = FireTimerEvents { half: false, timeout: true };
const NOTHING: FireTimerEvents = FireTimerEvents { half: false, timeout: false };

fn geometry(width: f64, height: f64) -> FireTimerGeometry {
    FireTimerGeometry::new(Size { width, height }, 2.0)
}

fn pace(remaining: f64, timeout: f64) -> PaceInput {
    PaceInput { remaining, timeout, radius: 20.0, scale: 2.0, wall: 0.0, color_count: 1, per_second_step: 0.0 }
}

fn wake(now: f64, remaining: f64) -> FireTimerWake {
    FireTimerWake { now, deadline: 30.0, timeout: 20.0, remaining, has_events: true, sent: NOTHING, paused: false }
}

#[test]
fn the_palette_step_uses_only_neighbours() {
    let (a, b) = (Some([0.0, 0.0, 0.0, 1.0]), Some([0.25, 0.5, 0.125, 0.0]));
    let step = |colors: &[Option<[f64; 4]>]| FireTimerBlend::new(colors.to_vec()).per_second_step();
    assert_eq!([step(&[]), step(&[a]), step(&[a, None, b]), step(&[a, b, a])], [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn opacity_can_wake_the_timer_while_the_arc_is_held() {
    let red = Some([1.0, 0.0, 0.0, 1.0]);
    let clear = Some([1.0, 0.0, 0.0, 0.0]);
    let blend = |colors: &[Option<[f64; 4]>]| FireTimerBlend::new(colors.to_vec());
    let delay = |blend: &FireTimerBlend| {
        let input = PaceInput {
            wall: 1000.25,
            color_count: blend.count(),
            per_second_step: blend.redraw_step(),
            ..pace(199.75, 200.0)
        };
        fire_delay(&input).unwrap()
    };
    assert_eq!(blend(&[red, clear]).per_second_step(), 0.0);
    assert_near(delay(&blend(&[red, clear])), 0.751, 0.000001);
    assert_near(delay(&blend(&[red, red])), 1.75, 0.000001);
    assert_eq!(blend(&[red, None, clear]).redraw_step(), 0.0);
    assert_eq!(blend(&[red, Some([0.0, 0.0, 0.0, 0.9]), red]).redraw_step(), 2.0);
}

#[test]
fn sparks_survive_times_that_no_integer_holds() {
    let (nan, endless) = (f64::NAN, f64::INFINITY);
    let mut list = Vec::new();
    for timeout in [1e17, 1e18, 1e30, 1e300, f64::MAX, endless, nan] {
        for remaining in [0.0, 10.0, 0.5 * timeout, 0.99 * timeout, timeout, endless, nan] {
            sparks(&geometry(40.0, 40.0), timeout, remaining, &mut list);
            assert!(list.len() < 1000, "{timeout} {remaining}");
        }
    }
}

#[test]
fn a_blend_survives_progress_that_is_not_finite() {
    let (black, white) = (Some([0.0, 0.0, 0.0, 1.0]), Some([1.0; 4]));
    let blend = FireTimerBlend::new(vec![black, white, black]);
    for progress in [f64::NEG_INFINITY, f64::INFINITY, f64::NAN, -1e300, 1e300] {
        assert!(blend.at(progress).0 <= 1, "{progress}");
    }
}

#[test]
fn geometry_and_angles_match_the_drawing_of_the_host() {
    let geometry = geometry(50.0, 30.0);
    assert_eq!((geometry.side, geometry.origin), (49.0, Point { x: 1.0, y: -10.0 }));
    assert_eq!((geometry.radius, geometry.center()), (20.5, Point { x: 24.5, y: 24.5 }));
    let head = geometry.head(FRAC_PI_2);
    assert_near(head.x, 24.5, 0.000001);
    assert_near(head.y, 45.0, 0.000001);
    assert_near(fire_share(8.0, 10.0), 0.8, 0.000001);
    assert_near(fire_share(11.0, 10.0), 0.99, 0.000001);
    assert_near(fire_angle(1.0), -FRAC_PI_2, 0.000001);
    assert_near(fire_longitude(0.0), -FRAC_PI_3, 0.000001);
}

#[test]
fn a_countdown_pauses_and_goes_on_without_moving_its_deadline() {
    let mut countdown = Countdown::default();
    countdown.retime(false, 10.0);
    assert_eq!(countdown.remaining(30.0, 20.0, 15.0), 15.0);
    countdown.set_paused(true, 15.0);
    assert_eq!(countdown.remaining(30.0, 20.0, 25.0), 15.0);
    countdown.set_paused(false, 25.0);
    assert_eq!(countdown.remaining(30.0, 20.0, 30.0), 10.0);
    countdown.retime(true, 30.0);
    assert_eq!(countdown.remaining(50.0, 20.0, 40.0), 20.0);
    assert_eq!(Countdown::default().remaining(f64::INFINITY, 7.0, 100.0), 7.0);
}

#[test]
fn the_pace_waits_through_the_first_hold_and_then_follows_pixels() {
    assert_eq!(fire_delay(&pace(0.0, 10.0)), None);
    assert_near(fire_delay(&pace(10.0, 10.0)).unwrap(), 0.1, 0.000001);
    assert_near(fire_delay(&pace(8.0, 10.0)).unwrap(), 0.5 / (8.0 * PI), 0.000001);
    let colored = PaceInput { wall: 4.25, color_count: 2, per_second_step: 2.0, ..pace(100.0, 100.0) };
    assert_near(fire_delay(&colored).unwrap(), 0.751, 0.000001);
}

#[test]
fn a_wake_separates_the_half_and_a_paused_timeout() {
    assert_near(wake(10.0, 15.0).due().unwrap(), 20.0, 0.000001);
    let after_half = FireTimerWake { sent: HALF, ..wake(21.0, 15.0) };
    assert_near(after_half.due().unwrap(), 36.0, 0.000001);
    assert_eq!(FireTimerWake { paused: true, ..after_half }.due(), None);
    assert_eq!(FireTimerWake { has_events: false, ..wake(21.0, 15.0) }.due(), None);
}

#[test]
fn wake_events_use_the_limits_of_the_host() {
    assert_eq!(wake(19.998, 10.0).events(), NOTHING);
    assert_eq!(wake(20.0, 10.0).events(), HALF);
    assert_eq!(FireTimerWake { sent: HALF, ..wake(30.0, 0.001) }.events(), TIMEOUT);
    assert_eq!(FireTimerWake { sent: HALF, paused: true, ..wake(30.0, 0.0) }.events(), NOTHING);
}

#[test]
fn a_timer_starts_again_on_a_new_deadline_and_keeps_pauses_otherwise() {
    let mut timer = FireTimer::default();
    assert!(timer.set(110.0, 20.0, false, false, 100.0));
    assert!(!timer.set(110.0, 20.0, false, false, 101.0));
    assert!(timer.set(110.0, 20.0, true, false, 102.0));
    assert_eq!(timer.remaining(105.0), 8.0);
    assert!(timer.set(110.0, 20.0, false, false, 106.0));
    assert_eq!(timer.remaining(107.0), 7.0);
    assert!(timer.set(120.0, 20.0, false, false, 107.0));
    assert_eq!(timer.remaining(107.0), 13.0);
}

#[test]
fn a_timer_sends_each_event_once_until_it_starts_again() {
    let mut timer = FireTimer::default();
    timer.set(110.0, 20.0, false, false, 95.0);
    assert_eq!(timer.due(95.0, true), Some(100.0));
    let sent = [95.0, 100.0, 101.0].map(|now| timer.events(now, true));
    assert_eq!(sent, [NOTHING, HALF, NOTHING]);
    assert_eq!(timer.due(101.0, true), Some(110.0));
    assert_eq!(timer.events(110.0, true), TIMEOUT);
    assert_eq!(timer.due(110.0, true), None);
    timer.set(110.0, 20.0, false, true, 111.0);
    assert_eq!(timer.events(111.0, true), FireTimerEvents { half: true, timeout: true });
}

#[test]
fn a_timer_without_a_deadline_never_counts() {
    let mut timer = FireTimer::default();
    timer.set(0.0, 20.0, false, false, 1.0);
    assert!(!timer.is_timed());
    assert_eq!(timer.remaining(1.0), 0.0);
    timer.set(f64::INFINITY, 20.0, false, false, 1.0);
    assert!(timer.is_timed() && !timer.is_counting());
    assert_eq!(timer.due(1.0, true), None);
}

#[test]
fn a_blend_steps_on_whole_seconds_between_neighbours() {
    let colors = [[0.0, 0.0, 0.0, 1.0], [1.0, 0.5, 0.0, 1.0], [1.0, 1.0, 1.0, 0.0]];
    let blend = FireTimerBlend::new(colors.map(Some).to_vec());
    assert_eq!(FireTimerBlend::progress(f64::INFINITY, 10.0, 0.0), None);
    assert_eq!(FireTimerBlend::progress(0.0, 10.0, 0.0), None);
    assert_eq!(FireTimerBlend::progress(110.9, 10.0, 105.9), Some(0.5));
    assert_eq!(blend.at(-1.0).1, Some(colors[0]));
    assert_eq!(blend.at(0.25).1, Some([0.5, 0.25, 0.0, 1.0]));
    assert_eq!(blend.at(2.0).1, Some(colors[2]));
    assert_eq!(blend.per_second_step(), 2.0);
    assert_eq!(FireTimerBlend::new(vec![None, Some([1.0; 4])]).at(0.5).1, None);
}

#[test]
fn sparks_leave_the_head_and_fade() {
    let geometry = geometry(50.0, 50.0);
    let (mut list, mut again) = (Vec::new(), Vec::new());
    for remaining in [9.95, 0.0] {
        sparks(&geometry, 10.0, remaining, &mut list);
        assert!(list.is_empty());
    }
    sparks(&geometry, 10.0, 5.0, &mut list);
    sparks(&geometry, 10.0, 5.0, &mut again);
    assert_eq!(list, again);
    assert!((30..=54).contains(&list.len()));
    let center = geometry.center();
    for Spark { position, opacity } in list {
        assert!(opacity > 0.0 && opacity <= 1.0);
        assert_near((position.x - center.x).hypot(position.y - center.y), geometry.radius, 6.5);
    }
    assert_near(spark_diameter(2.0), 1.15, 1e-12);
}

#[test]
fn a_spark_fades_by_the_square_of_the_life_it_has_left() {
    let spark = FireTimerSpark { position: Point::default(), velocity: Point::default(), birth: 0.0, lifetime: 2.0 };
    assert_near(spark.opacity(0.0), 1.0, 0.0001);
    assert_near(spark.opacity(1.0), 0.25, 0.0001);
    assert_near(spark.opacity(3.0), 0.0, 0.0001);
}

#[test]
fn initial_advance_spawns_one_particle_and_opacity_decays_quadratically() {
    let mut simulation = FireTimerSparksSimulation::default();
    simulation.advance(1.0, Point { x: 10.0, y: 20.0 }, FRAC_PI_2, |_| 40, || 0);
    assert_eq!(simulation.particles.len(), 1);
    let spark = simulation.particles[0];
    assert_eq!(spark.position, Point { x: 10.0, y: 20.0 });
    assert_near(spark.velocity.x, 6.0, 1e-6);
    assert_near(spark.velocity.y, 0.0, 1e-6);
    assert_near(spark.lifetime, 0.8, 1e-6);
    assert_near(spark.opacity(1.0), 1.0, 1e-6);
    assert_near(spark.opacity(1.4), 0.25, 1e-6);
    assert_near(spark.opacity(2.0), 0.0, 1e-6);
}

#[test]
fn sparks_simulation_clamps_steps_and_expires_old_particles() {
    let mut simulation = FireTimerSparksSimulation::default();
    simulation.advance(0.0, Point { x: 0.0, y: 0.0 }, FRAC_PI_2, |_| 40, || 0);
    assert_eq!(simulation.particles.len(), 1);
    simulation.advance(0.5, Point { x: 5.0, y: 5.0 }, FRAC_PI_2, |_| 40, || 0);
    assert_eq!(simulation.particles.len(), 4);
    simulation.advance(2.0, Point { x: 0.0, y: 0.0 }, FRAC_PI_2, |_| 40, || 0);
    assert_eq!(simulation.particles.len(), 3);
    for spark in &simulation.particles {
        assert_eq!(spark.birth, 2.0);
    }
}

#[test]
fn a_spark_keeps_the_velocity_lifetime_and_end_of_the_host() {
    assert_eq!(FireTimerGeometry::new(Size { width: 250.0, height: 250.0 }, 4.0).radius, 120.0);
    assert_near(fire_longitude(0.0), -FRAC_PI_3, 0.0001);

    let mut sparks = FireTimerSparksSimulation::default();
    let head = Point { x: 10.0, y: 10.0 };
    let random = |bound| if bound == 140 { 40 } else { 60 };
    sparks.advance(1000.0, head, 0.0, random, || 0);
    let first = sparks.particles[0];
    assert_eq!(first.position, head);
    assert_near(first.velocity.x, 0.0, 0.0001);
    assert_near(first.velocity.y, -6.0, 0.0001);
    assert_eq!(first.lifetime, 1.0);
    assert_eq!(first.opacity(1000.25), 0.5625);
    assert_eq!(first.opacity(1000.5), 0.25);

    sparks.advance(1000.05, head, 0.0, random, || u32::MAX);
    assert_near(sparks.particles[0].position.y, 9.7, 0.0001);
    assert_near(sparks.particles.last().unwrap().velocity.y, -7.2, 0.0001);

    sparks.advance(1001.01, head, 0.0, random, || 0);
    assert!(!sparks.particles.iter().any(|spark| spark.birth == first.birth));
}
