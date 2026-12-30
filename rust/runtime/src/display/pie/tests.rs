use super::*;
use crate::{binary::Constants, layout::page::STEPS, session::Input, values::Arena};

#[test]
fn a_stopped_drift_goes_on_where_it_stopped() {
    let mut drift = Drift::default();
    assert_eq!(drift.time(100., true), 100.);
    assert_eq!(drift.time(101., true), 101.);
    assert_eq!(drift.time(160., false), 101.);
    assert_eq!(drift.time(161., true), 101.);
    assert_eq!(drift.time(150., true), 101.);
    assert_eq!(drift.time(152., true), 103.);
}

#[test]
fn a_chart_that_opens_in_an_inactive_window_stands_still() {
    let mut drift = Drift::default();
    assert_eq!(drift.time(5., false), 5.);
    assert_eq!(drift.time(9., false), 5.);
}

fn read(items: Input<'_>) -> Pie {
    let constants = &Constants::default();
    let mut arena = Arena::default();
    let value = items.value(constants, &mut arena).unwrap();
    let props = [EvaluatedProperty {
        key: STEPS,
        value,
        action: None,
        binding: None,
    }];
    Pie::read(
        Values {
            constants,
            arena: &arena,
        },
        &props,
        &mut Theme::standard(false),
    )
    .unwrap()
}

#[test]
fn items_read_records_with_defaults() {
    use Input::{Double, List, Null, Record, Text};
    let pie = read(List(&[
        Record(&[
            ("id", Text("a")),
            ("count", Double(5.)),
            ("badge", Text("A")),
            ("particle", Text("dot")),
        ]),
        Text("skipped"),
        Record(&[("count", Double(-3.)), ("particle", Text(""))]),
        Record(&[("count", Double(f64::INFINITY))]),
    ]));
    let items = pie
        .items
        .iter()
        .map(|item| {
            let color = if item.look.ink.is_none() { 7 } else { 1 };
            let badge = item.look.badge.as_ref().map(|b| b.text.as_str());
            let particle = item.look.particle.as_deref().map(str::len);
            (item.id.as_str(), item.count, color, badge, particle)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        items,
        [
            ("a", 5, 7, Some("A"), Some(3)),
            ("2", 0, 7, None, None),
            ("3", 0, 7, None, None),
        ]
    );
    assert_eq!(pie.items[0].look.particle.as_deref(), Some("dot"));
    assert!(read(Null).items.is_empty());
}

const FRAME: Frame = Frame {
    x: 0.,
    y: 0.,
    width: 300.,
    height: 200.,
};

fn photos() -> Arc<Pie> {
    let mut pie = sample_pie(
        &[
            ("a", 50, Some("Photos"), None),
            ("b", 30, None, None),
            ("c", 20, Some("Files"), None),
        ],
        "",
    );
    let mut theme = Theme::standard(false);
    let items = &mut Arc::get_mut(&mut pie).unwrap().items;
    for (item, color) in items.iter_mut().zip(["#000001", "#000002", "#000003"]) {
        item.look.ink = theme.ink(color, false);
    }
    pie
}

fn point(angle: f64, radius: f64) -> [f64; 2] {
    [150. + angle.cos() * radius, 100. + angle.sin() * radius]
}

fn sample(
    motion: &mut Motion,
    pie: &Arc<Pie>,
    time: f64,
    pointer: Option<[f64; 2]>,
) -> (Vec<Sector>, bool) {
    motion.sample(pie, INKS, FRAME, pointer, Some(time), true)
}

fn settled() -> (Motion, Arc<Pie>, [[f64; 2]; 3]) {
    let mut motion = Motion::default();
    let pie = photos();
    sample(&mut motion, &pie, 0., None);
    let (sectors, _) = sample(&mut motion, &pie, 4., None);
    let points = [0, 1, 2].map(|i| point(sectors[i].middle(), 65.));
    (motion, pie, points)
}

fn origin(pie: &Pie, sector: &Sector) -> [f64; 2] {
    let point = pie.layout(FRAME).tooltip_origin(sector);
    [point.x, point.y]
}

fn radii(sectors: &[Sector]) -> Vec<f64> {
    sectors.iter().map(|s| s.radius).collect()
}

fn counts(sectors: &[Sector]) -> Vec<i64> {
    sectors.iter().map(|s| s.count).collect()
}

#[test]
fn slices_count_up_from_their_mean_and_land() {
    let mut motion = Motion::default();
    assert!(!motion.count.is_running());
    assert!(!motion.hover.is_running(0.));
    let pie = photos();
    let (initial, moving) = sample(&mut motion, &pie, 0., None);
    assert_eq!(counts(&initial), [34, 32, 32]);
    assert!(moving);
    assert!(motion.count.is_running());
    let (middle, _) = sample(&mut motion, &pie, 0.25, None);
    assert!((35..50).contains(&middle[0].count));
    let (landed, moving) = sample(&mut motion, &pie, 4., None);
    assert_eq!(counts(&landed), [50, 30, 20]);
    assert_eq!(motion.lay(&pie, FRAME, 4.).1, 100.);
    assert!(!moving);
    assert!(!motion.count.is_running());
    assert!(!motion.hover.is_running(4.));
    let mut next = photos();
    Arc::get_mut(&mut next).unwrap().items[0].count = 10;
    for _ in 0..2 {
        let (changed, _) = sample(&mut motion, &next, 4., None);
        assert_eq!(counts(&changed), [49, 30, 20]);
    }
}

#[test]
fn a_still_chart_has_its_numbers_at_once() {
    let mut motion = Motion::default();
    let (initial, moving) = motion.sample(&photos(), INKS, FRAME, None, None, true);
    assert_eq!(counts(&initial), [50, 30, 20]);
    assert!(!moving);
    assert!(!motion.count.is_running());
    assert!(!motion.hover.is_running(0.));
    let mut next = photos();
    let items = &mut Arc::get_mut(&mut next).unwrap().items;
    items.truncate(1);
    items[0].count = 10;
    items[0].look.badge = None;
    assert!(sample(&mut motion, &next, 1., None).1);
    assert!(motion.count.is_running());
    let (still, moving) = motion.sample(&next, INKS, FRAME, None, None, true);
    assert_eq!(counts(&still), [10]);
    assert!(!moving);
    assert!(!motion.count.is_running());
    assert!(!motion.hover.is_running(1.1));
}

#[test]
fn the_slice_under_the_pointer_stays_large_and_the_others_shrink() {
    for outside in [None, Some(point(0., 0.)), Some(point(0., 140.))] {
        let (mut motion, pie, points) = settled();
        let (initial, moving) = sample(&mut motion, &pie, 4., Some(points[0]));
        assert_eq!(motion.hovered.as_deref(), Some("a"));
        assert_eq!(radii(&initial), [91., 91., 91.]);
        assert!(moving);
        assert!(motion.hover.is_running(4.));
        let (middle, _) = sample(&mut motion, &pie, 4.05, Some(points[0]));
        assert!(middle[1].radius > 86. && middle[1].radius < 91.);
        let (end, moving) = sample(&mut motion, &pie, 5., Some(points[0]));
        assert_eq!(radii(&end), [91., 86., 86.]);
        assert!(!moving);
        assert!(!motion.count.is_running());
        assert!(!motion.hover.is_running(5.));
        sample(&mut motion, &pie, 5., Some(points[1]));
        assert_eq!(motion.hovered.as_deref(), Some("b"));
        let (second, _) = sample(&mut motion, &pie, 6., Some(points[1]));
        assert_eq!(radii(&second), [86., 91., 86.]);
        sample(&mut motion, &pie, 6., outside);
        assert!(motion.hovered.is_none());
        let (released, _) = sample(&mut motion, &pie, 7., outside);
        assert_eq!(radii(&released), [91., 91., 91.]);
    }
}

#[test]
fn the_bubble_fades_in_at_its_slice_and_out_where_it_was() {
    let (mut motion, pie, points) = settled();
    let (sectors, _) = sample(&mut motion, &pie, 4., Some(points[0]));
    let first = motion.bubble.clone().unwrap();
    assert_eq!(first.badge.text, "Photos");
    assert_eq!(first.origin, origin(&pie, &sectors[0]));
    assert_eq!(first.opacity(4.), 0.);
    assert!(first.opacity(4.1) > 0.5);
    assert!((first.opacity(4.2) - 1.).abs() <= 1e-9);
    assert!(first.is_fading(4.1));
    assert!(!first.is_fading(4.21));
    assert!(motion.leaving.is_none());
    sample(&mut motion, &pie, 4.1, Some(points[1]));
    assert!(motion.bubble.is_none());
    let old = motion.leaving.as_ref().unwrap();
    assert_eq!(old.badge.text, "Photos");
    assert_eq!(old.origin, first.origin);
    assert_eq!(old.opacity(4.1), first.opacity(4.1));
    assert_eq!(old.opacity(4.31), 0.);
    sample(&mut motion, &pie, 4.15, Some(points[2]));
    let current = motion.bubble.as_ref().unwrap();
    assert_eq!(current.badge.text, "Files");
    assert_eq!(current.opacity(4.15), 0.);
    assert_eq!(motion.leaving.as_ref().unwrap().origin, first.origin);
    sample(&mut motion, &pie, 4.31, Some(points[2]));
    assert!(motion.leaving.is_none());
    let current = motion.bubble.as_ref().unwrap();
    assert!(current.is_fading(4.31));
    assert!(!current.is_fading(4.36));
}

#[test]
fn a_bubble_moves_from_slice_to_slice_without_a_fade() {
    let (mut motion, pie, points) = settled();
    sample(&mut motion, &pie, 4., Some(points[0]));
    let (sectors, _) = sample(&mut motion, &pie, 5., Some(points[2]));
    let bubble = motion.bubble.as_ref().unwrap();
    assert_eq!(bubble.badge.text, "Files");
    assert_eq!(bubble.origin, origin(&pie, &sectors[2]));
    assert_eq!(bubble.opacity(5.), 1.);
    assert!(motion.leaving.is_none());
}

#[test]
fn a_bubble_that_a_new_model_brings_is_there_at_once() {
    let (mut motion, pie, points) = settled();
    sample(&mut motion, &pie, 4., Some(points[1]));
    assert!(motion.bubble.is_none());
    let mut music = photos();
    Arc::get_mut(&mut music).unwrap().items[1].look.badge = Some(Arc::new(Badge {
        text: "Music".into(),
        ..Badge::default()
    }));
    sample(&mut motion, &music, 5., Some(points[1]));
    let bubble = motion.bubble.as_ref().unwrap();
    assert_eq!(bubble.badge.text, "Music");
    assert_eq!(bubble.opacity(5.), 1.);
    assert!(!bubble.is_fading(5.));
    assert!(motion.leaving.is_none());
    let (sectors, _) = sample(&mut motion, &pie, 6., Some(points[1]));
    let leaving = motion.leaving.as_ref().unwrap();
    assert_eq!(leaving.opacity(6.), 1.);
    assert!(leaving.is_fading(6.));
    sample(
        &mut motion,
        &music,
        7.,
        Some(point(sectors[1].middle(), 60.)),
    );
    assert_eq!(motion.bubble.as_ref().unwrap().opacity(7.), 0.);
}

#[test]
fn a_bubble_that_a_new_size_brings_is_there_at_once() {
    for x in [300., 299.] {
        let (mut motion, pie, _) = settled();
        let outside = Some([x, 100.]);
        sample(&mut motion, &pie, 4., outside);
        assert!(motion.hovered.is_none());
        let wide = Frame {
            width: 460.,
            ..FRAME
        };
        motion.sample(&pie, INKS, wide, outside, Some(5.), true);
        assert!(motion.hovered.is_some());
        assert_eq!(motion.bubble.as_ref().unwrap().opacity(5.), 1.);
    }
}

#[test]
fn slices_that_grow_under_a_still_pointer_take_the_hover_and_the_bubble() {
    let mut motion = Motion::default();
    let pie = photos();
    let pointer = Some(point(PI / 3. + 2. * PI * 0.4, 65.));
    let (mut sectors, _) = sample(&mut motion, &pie, 0., pointer);
    assert_eq!(motion.hovered.as_deref(), Some("b"));
    assert!(motion.bubble.is_none());
    let mut start = None;
    for frame in 1..=240 {
        let time = f64::from(frame) / 60.;
        (sectors, _) = sample(&mut motion, &pie, time, pointer);
        if let Some(bubble) = &motion.bubble
            && start.is_none()
        {
            start = Some(bubble.origin);
            assert_eq!(bubble.opacity(time), 0.);
        }
    }
    assert_eq!(motion.hovered.as_deref(), Some("a"));
    assert_eq!(radii(&sectors), [91., 86., 86.]);
    let bubble = motion.bubble.as_ref().unwrap();
    assert_eq!(bubble.origin, origin(&pie, &sectors[0]));
    assert_ne!(bubble.origin, start.unwrap());
    assert_eq!(bubble.opacity(4.), 1.);
}

#[test]
fn a_pie_without_slices_has_no_hover() {
    let (mut motion, pie, points) = settled();
    sample(&mut motion, &pie, 4., Some(points[0]));
    let empty = sample_pie(&[], "");
    let (sectors, _) = sample(&mut motion, &empty, 5., Some(points[0]));
    assert!(sectors.is_empty());
    assert!(motion.hovered.is_none());
    assert!(motion.bubble.is_none());
    assert!(motion.leaving.is_some());
    assert!(motion.click(&empty, FRAME, points[0], 5.).is_none());
}

#[test]
fn the_shade_darkens_both_edges_of_the_ring() {
    let bands = super::bands(91.);
    assert_eq!(bands.first().unwrap().0, 91.);
    assert!((bands.first().unwrap().1 - 0.325).abs() <= 1e-9);
    assert!(bands.windows(2).all(|pair| pair[0].0 >= pair[1].0));
    assert_eq!(bands.last().unwrap(), &(50., 1.));
    assert!(bands.iter().any(|band| band.1 == 0.));
}

#[test]
fn particles_stay_inside_their_slice() {
    use std::f64::consts::PI;
    let sector = Sector { index: 0, count: 1, start: PI / 3., end: PI, radius: 90. };
    assert!(super::shade_holds(sector, 2., 60., 4.));
    assert!(!super::shade_holds(sector, 2., 88., 4.));
    assert!(!super::shade_holds(sector, PI / 3. + 0.01, 60., 4.));
    assert!(!super::shade_holds(sector, 5., 60., 4.));
    let wrapped = Sector { index: 0, count: 1, start: 6., end: 7.2, radius: 90. };
    assert!(super::shade_holds(wrapped, 0.3, 60., 4.));
}

#[test]
fn a_reorder_under_a_still_pointer_keeps_the_picked_slice_large_in_a_still_chart() {
    let (mut motion, pie, points) = settled();
    sample(&mut motion, &pie, 4., Some(points[0]));
    sample(&mut motion, &pie, 5., Some(points[0]));
    assert_eq!(motion.click(&pie, FRAME, points[0], 5.).as_deref(), Some("a"));
    sample(&mut motion, &pie, 5., Some(points[0]));
    let mut next = photos();
    Arc::get_mut(&mut next).unwrap().items.reverse();
    let (sectors, moving) = motion.sample(&next, INKS, FRAME, Some(points[0]), None, true);
    assert_eq!(motion.hovered.as_deref(), Some("a"));
    assert_eq!(radii(&sectors), [86., 86., 91.]);
    assert!(!moving);
}

#[test]
fn a_still_chart_shows_the_slices_of_a_new_model_at_once() {
    let (mut motion, pie, points) = settled();
    sample(&mut motion, &pie, 4., Some(points[0]));
    sample(&mut motion, &pie, 5., Some(points[0]));
    let mut next = sample_pie(&[("a", 50, Some("Photos"), None), ("b", 30, None, None), ("c", 20, None, None), ("d", 10, None, None)], "");
    let mut theme = Theme::standard(false);
    for item in &mut Arc::get_mut(&mut next).unwrap().items {
        item.look.ink = theme.ink("#000001", false);
    }
    let (sectors, moving) = motion.sample(&next, INKS, FRAME, Some(points[0]), None, true);
    assert_eq!(motion.hovered.as_deref(), Some("a"));
    assert_eq!(radii(&sectors), [91., 86., 86., 86.]);
    assert!(!moving);
}
