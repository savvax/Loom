use super::*;
use crate::free;

fn edges(limit: f64, bounces: bool) -> ScrollEdges {
    ScrollEdges {
        limit,
        length: 600.,
        top: bounces,
        bottom: bounces,
    }
}

fn plan(velocity: f64, limit: f64, bounces: bool) -> GlideResult {
    glide(
        10.,
        500.,
        velocity,
        edges(limit, bounces),
        2.,
        10.,
        1. / 120.,
    )
}

fn offset(plan: &GlideResult, time: f64) -> f64 {
    with::<GlidePlan, _>(plan.plan.id, |p| p.offset(time)).unwrap_or_default()
}

fn moments(plan: &GlideResult, rate: f64) -> impl Iterator<Item = f64> {
    let finish = plan.finish;
    (0..)
        .map(move |frame| 10. + f64::from(frame) * (1. / rate))
        .take_while(move |time| *time <= finish)
}

#[test]
fn a_bridge_glide_moves_one_way_and_rests() {
    let plan = plan(3000., 100_000., false);
    assert!((offset(&plan, 10.) - 500.).abs() <= 0.001);
    let offsets: Vec<f64> = moments(&plan, 60.)
        .map(|time| offset(&plan, time))
        .collect();
    assert!(offsets.len() > 10);
    assert!(offsets.is_sorted());
    assert_eq!(offset(&plan, plan.finish), plan.rest);
    let speed = with::<GlidePlan, _>(plan.plan.id, |p| p.speed(plan.finish));
    assert_eq!(speed, Some(0.));
    free(plan.plan.id);
}

#[test]
fn a_stiff_edge_stops_a_bridge_glide() {
    let stopped = plan(6000., 700., false);
    let free_run = plan(6000., 100_000., false);
    assert_eq!(stopped.rest, 700.);
    assert!(offset(&stopped, stopped.finish - 0.001) <= 700.);
    assert!(stopped.finish < free_run.finish);
    free(stopped.plan.id);
    free(free_run.plan.id);
}

#[test]
fn a_bouncing_edge_carries_a_bridge_glide_over_and_back() {
    let plan = plan(6000., 700., true);
    let peak = moments(&plan, 120.)
        .map(|time| offset(&plan, time))
        .fold(0., f64::max);
    assert!(peak > 700.);
    assert_eq!(plan.rest, 700.);
    let bouncing = with::<GlidePlan, _>(plan.plan.id, |p| p.is_bouncing(plan.finish));
    assert_eq!(bouncing, Some(true));
    free(plan.plan.id);
}

#[test]
fn a_moved_bridge_glide_keeps_its_course() {
    let first = plan(3000., 100_000., false);
    let moved = translate(first.plan.id, 300., 100_300.);
    assert_eq!(moved.finish, first.finish);
    assert_eq!(moved.rest, first.rest + 300.);
    let times: Vec<f64> = moments(&first, 120.).collect();
    assert!(times.len() > 10);
    for time in times {
        assert_eq!(offset(&moved, time), offset(&first, time) + 300.);
    }
    free(first.plan.id);
    free(moved.plan.id);
}

#[test]
fn a_bridge_glide_with_broken_numbers_ends() {
    for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let still = plan(broken, 100_000., false);
        assert_eq!(
            [still.finish, offset(&still, 10.), offset(&still, 20.)],
            [10., 500., 500.]
        );
        let bounded = plan(3000., broken, true);
        assert!(bounded.finish.is_finite());
        free(still.plan.id);
        free(bounded.plan.id);
    }
    let endless = glide(
        f64::INFINITY,
        500.,
        3000.,
        edges(100_000., false),
        2.,
        10.,
        1. / 120.,
    );
    let keys = samples(endless.plan.id, 10., endless.finish);
    let times = find::<GlideSamples>(keys.id).map(|s| s.times.clone());
    assert_eq!(times, Some(vec![10., f64::INFINITY]));
    free(keys.id);
    free(endless.plan.id);
}
