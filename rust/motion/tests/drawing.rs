#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::{Curve, Point, Rect, bezier, layer_motion::*, swipe_scene::*, transforms::Matrix};

const LINE: [f64; 4] = [0., 0., 1., 1.];
const EASE: [f64; 4] = [0., 0., 0.58, 1.];

#[test]
fn testALinearMoveChangesPixelHalfwayBetweenTwoPixels() {
    let t = PixelStepTrack::new(10., 14., 1., || LINE).unwrap();
    assert_eq!(t.values, [10., 11., 12., 13., 14.]);
    assert_eq!(t.times.len(), t.values.len() + 1);
    for (a, b) in t.times.iter().zip([0., 0.125, 0.375, 0.625, 0.875, 1.]) {
        assert!((a - b).abs() < 1e-9)
    }
    assert_eq!(PixelStepTrack::new(1., -0.5, 2., || LINE).unwrap().values, [1., 0.5, 0., -0.5]);
}
#[test]
fn testStepsStartAndEndOnThePixelGrid() {
    let t = PixelStepTrack::new(0.2, 2.9, 2., || LINE).unwrap();
    assert_eq!(t.values, [0., 0.5, 1., 1.5, 2., 2.5, 3.]);
    assert!((t.times[1] - 0.05 / 2.7).abs() < 1e-9);
    assert!((t.times[6] - 2.55 / 2.7).abs() < 1e-9);
    assert_eq!(PixelStepTrack::new(0., 2., 0., || LINE).unwrap().values, [0., 1., 2.]);
}
#[test]
fn testAnEasedMoveReachesEarlyPixelsSooner() {
    let t = PixelStepTrack::new(0., 100., 2., || EASE).unwrap();
    assert!(t.times.is_sorted());
    assert!(t.times[100] < 0.35);
    assert!((bezier(EASE, PixelStepTrack::time(0.5, EASE)) - 0.5).abs() < 1e-5);
}
#[test]
fn testAMoveWithoutAStepHasNoTrack() {
    for (a, b) in [(3., 3.), (3., 3.2), (0., 4097.), (f64::NAN, 1.), (1., f64::INFINITY)] {
        assert!(PixelStepTrack::new(a, b, if a == 3. { 2. } else { 1. }, || panic!()).is_none())
    }
    assert!(PixelStepTrack::new(0., 4096., 1., || LINE).is_some());
}

fn place(i: f64) -> MatchedPlace {
    MatchedPlace { frame: Rect::new(i, i, i, i), corner: i, retiring: Some(i as u64) }
}
#[test]
fn testALeftViewPairsOnceWithItsID() {
    let mut v = MatchedViews::default();
    v.begin(false);
    v.note("m", 7, place(1.));
    v.begin(false);
    assert_eq!(v.take("m", |_| false), Some(place(1.)));
    assert!(v.is_taken(7));
    assert_eq!(v.take("m", |_| false), None);
}
#[test]
fn canonically_equivalent_matched_ids_share_one_source() {
    let mut views = MatchedViews::default();
    views.note("caf\u{e9}", 1, place(1.));
    views.note("cafe\u{301}", 2, place(2.));
    views.begin(false);
    assert_eq!(views.take("caf\u{e9}", |_| false), Some(place(2.)));
    assert_eq!(views.take("cafe\u{301}", |_| false), None);
    views.clear();
    views.add_left("cafe\u{301}", 3, place(3.));
    assert_eq!(views.take("caf\u{e9}", |_| false), Some(place(3.)));
}
#[test]
fn testAnAttachedViewIsNotALeftSource() {
    let mut v = MatchedViews::default();
    v.note("m", 7, place(1.));
    v.begin(false);
    assert_eq!(v.take("m", |_| true), None);
    assert!(!v.is_taken(7));
}
#[test]
fn testOnlyTheLastViewWithTheSameIDIsTaken() {
    let mut v = MatchedViews::default();
    v.note("m", 1, place(1.));
    v.note("m", 2, place(2.));
    v.begin(false);
    assert_eq!(v.take("m", |_| false), Some(place(2.)));
    assert_eq!(v.take("m", |_| false), None);
    assert!(!v.is_taken(1));
}
#[test]
fn testAnEmptyIDIsNeverTakenAndLeavingKeepsTakenViews() {
    let mut v = MatchedViews::default();
    v.note("", 1, place(1.));
    v.note("m", 2, place(2.));
    v.begin(false);
    assert_eq!(v.take("", |_| false), None);
    assert_eq!(v.take("m", |_| false), Some(place(2.)));
    v.begin(true);
    assert!(v.is_taken(2));
    v.begin(false);
    assert!(!v.is_taken(2));
}
#[test]
fn testCollectedLeftViewsSkipEmptyIDsAndClear() {
    let mut v = MatchedViews::default();
    v.add_left("m", 1, place(1.));
    v.add_left("", 3, place(3.));
    v.add_left("m", 2, place(2.));
    assert!(!v.is_empty());
    assert_eq!(v.take("m", |_| false), Some(place(2.)));
    assert_eq!(v.take("", |_| false), None);
    assert!(v.take("m", |_| false).is_none());
    v.clear();
    assert!(v.is_empty());
    assert!(!v.is_taken(2));
    assert!(v.take("m", |_| false).is_none());
}
#[test]
fn scale_axis_and_matched_placement() {
    let a = Matrix::IDENTITY;
    let mut b = a;
    b.0[5] = 2.;
    assert_eq!(scale_axis(a, b), Some(("transform.scale.y", 1.)));
    b.0[12] = 1.;
    assert_eq!(scale_axis(a, b), None);
    let m = place(5.).movement(Rect::new(10., 20., 4., 10.), Point { x: 0.25, y: 0.5 }, 3., true);
    assert_eq!(m.position, Point { x: 11., y: 25. });
    assert_eq!(m.shadow_radius, Some(2.));
    let curve = Curve::named("easeIn", 1., 0.);
    assert_eq!(matched_curve(Some(curve), 2., 3., None, 1.), curve);
}
fn track(values: &[f64]) -> Track {
    let value = |v| Value::new(Kind::Number, v, 0.);
    let mut t = Track::new(Part::Row, Property::Opacity, value(values[0]));
    for &v in &values[1..] {
        t.feed(value(v))
    }
    t
}
#[test]
fn testAStraightTrackKeepsOnlyItsEnds() {
    let t = track(&(0..=50).map(|i| i as f64 * 0.02).collect::<Vec<_>>());
    assert!(t.animates());
    assert_eq!(t.key_times(50).collect::<Vec<_>>(), [0., 1.]);
    assert_eq!(t.keyframes().map(|p| p.0).collect::<Vec<_>>(), [0, 50]);
}
#[test]
fn testACornerIsKeptAndAConstantTrackDoesNotAnimate() {
    let t = track(&[0., 1., 2., 3., 2., 1., 0.]);
    assert_eq!(t.keyframes().map(|p| p.0).collect::<Vec<_>>(), [0, 3, 6]);
    assert_eq!(t.keyframes().map(|p| p.1.components[0]).collect::<Vec<_>>(), [0., 3., 0.]);
    assert!(!track(&[4.; 3]).animates());
}
#[test]
fn testReducedTracksStayWithinTheToleranceOfEveryFrame() {
    let src = (0..=240).map(|i| (i as f64 / 120.).sin()).collect::<Vec<_>>();
    let frames = track(&src).keyframes().collect::<Vec<_>>();
    assert!(frames.len() < src.len() / 2);
    for pair in frames.windows(2) {
        let [(a, x), (b, y)] = [pair[0], pair[1]];
        for (i, v) in src[a..=b].iter().enumerate() {
            assert!(
                (x.components[0] + (y.components[0] - x.components[0]) * (i as f64 / (b - a) as f64) - v).abs()
                    < 0.0011
            );
        }
    }
}
#[test]
fn testATrackThatMovesOnOneAxisUsesTheScalarKeyPath() {
    let mut t = Track::new(Part::Strip, Property::Position, Value::new(Kind::Point, 0., 4.));
    t.feed(Value::new(Kind::Point, 3., 4.));
    assert_eq!(t.key_path(), "position.x");
    t.feed(Value::new(Kind::Point, 3., 9.));
    assert_eq!(t.key_path(), "position");
    for (kind, key, path, seconds) in [
        (Kind::Size, Property::Bounds, "bounds.size.width", &[1.][..]),
        (Kind::Translation, Property::Transform, "transform.translation.x", &[1., 0.][..]),
        (Kind::Scale, Property::ContentScale, "sublayerTransform.scale", &[1., 0.][..]),
    ] {
        for &second in seconds {
            assert_eq!(Track::new(Part::Strip, key, Value::new(kind, 1., second)).key_path(), path);
        }
    }
}

#[test]
fn pixel_cache_keeps_64_successful_tracks_and_handles_a_nondiscrete_transform() {
    use std::sync::Arc;
    let mut cache = PixelSteps::default();
    let curve = Curve::named("easeOut", 0.2, 0.);
    let a = cache.track(PixelAxis::PositionX, 0., 2., 2., curve).unwrap();
    assert!(Arc::ptr_eq(&a, &cache.track(PixelAxis::PositionX, 0., 2., 2., curve).unwrap()));
    for i in 1..64 {
        cache.track(PixelAxis::PositionX, i as f64, i as f64 + 1., 1., curve);
    }
    assert!(cache.track(PixelAxis::PositionX, 0., 0., 1., curve).is_none());
    assert!(Arc::ptr_eq(&a, &cache.track(PixelAxis::PositionX, 0., 2., 2., curve).unwrap()));
    cache.track(PixelAxis::TranslationX, 1., 3., 1., curve);
    assert!(!Arc::ptr_eq(&a, &cache.track(PixelAxis::PositionX, 0., 2., 2., curve).unwrap()));
    let mut to = Matrix::IDENTITY;
    to.0[0] = 2.;
    let mut fallback = false;
    cache.transform(Matrix::IDENTITY, to, 1., curve, |action| {
        fallback = matches!(action, PixelAction::Transform(Matrix::IDENTITY))
    });
    assert!(fallback);
}

#[test]
fn swipe_attachments_and_native_children_follow_the_row_once() {
    let origin = Point { x: 9., y: 12. };
    let size = loom_motion::Size { width: 31., height: 22. };
    for masked in [false, true] {
        for contents in [false, true] {
            let a = Attachments::new(masked, contents, origin, size, 2.);
            assert_eq!(a.strip, if masked { Attachment::AboveRow } else { Attachment::RowFront });
            let follows = !masked && !contents;
            assert_eq!(a.surface, if follows { Attachment::RowBack } else { Attachment::BelowRow });
            assert_eq!(a.surface_frame.min_x(), if follows { 2. } else { 11. });
            assert_eq!(a.surface_frame.size, loom_motion::Size { width: 27., height: 18. });
        }
    }
    let mut p = NativePlacements::default();
    assert!(p.sync(&[(1, 10.), (2, 20.)], 3., |_| panic!()));
    assert!(!p.sync(&[(1, 11.), (2, 21.)], 4., |_| panic!()));
    let mut places = Vec::new();
    p.place(7., |id| (id == 1).then_some(5.), |k, v| places.push((k, v)));
    assert_eq!(places, [(1, Point { x: 14., y: 5. })]);
    let mut removed = Vec::new();
    assert!(p.sync(&[], 0., |k| removed.push(k)));
    assert_eq!(removed, [1, 2]);
}

#[test]
fn a_constant_track_retains_the_last_signed_zero() {
    let t = track(&[0., -0.]);
    assert!(!t.animates());
    assert_eq!(t.final_value().components[0].to_bits(), (-0.0_f64).to_bits());
}

fn swipe_layout(direction: f64) -> loom_motion::SwipeLayout {
    use loom_motion::{ButtonLabel, Size, SwipeIcon, SwipeLayout, SwipeMetrics};
    let buttons = vec![
        ButtonLabel {
            title: Size { width: 30., height: 13. },
            icon: Some(SwipeIcon { size: Size { width: 24., height: 24. }, offset: 0., fits: true })
        };
        2
    ];
    SwipeLayout {
        metrics: SwipeMetrics::fitting(70., &buttons, false, 14.),
        buttons,
        direction,
        size: Size { width: 400., height: 70. },
        scale: 2.,
    }
}
fn opening(layout: &loom_motion::SwipeLayout) -> loom_motion::SwipeMotion {
    let mut motion = loom_motion::SwipeMotion::default();
    motion.configure(layout.parameters(false));
    motion.settle(motion.parameters().open_distance(), 0., true, false);
    motion
}
fn scene(layout: &loom_motion::SwipeLayout, surface: bool, follows: bool) -> Scene<'_> {
    Scene {
        layout,
        row: true,
        surface,
        strip_follows: follows,
        surface_follows: follows,
        origin: Point { x: 5., y: 7. },
    }
}
#[test]
fn testTheStripIsPlacedInTheRowOrBesideIt() {
    let layout = swipe_layout(-1.);
    for follows in [true, false] {
        let scene = scene(&layout, true, follows);
        let mut motion = opening(&layout);
        motion.snap_to_targets();
        let open = motion.parameters().open_distance();
        let mut values = Vec::new();
        scene.emit(&motion, |p, k, v| values.push((p, k, v)));
        let value = |p, k| values.iter().find(|(part, key, _)| (*part, *key) == (p, k)).map(|v| v.2.components);
        assert_eq!(value(Part::Row, Property::Transform).unwrap()[0], -open);
        let xy = value(Part::Strip, Property::Position).unwrap();
        assert!((xy[0] - if follows { 400. } else { 405. - open }).abs() <= 0.001);
        assert_eq!(xy[1], if follows { 0. } else { 7. });
        assert_eq!(value(Part::Strip, Property::Bounds).unwrap()[0], open);
        assert_eq!(value(Part::Surface, Property::Transform).is_none(), follows);
    }
}
#[test]
fn testASimulationRunsToRestAndHasATrackForEveryValue() {
    let layout = swipe_layout(-1.);
    let scene = scene(&layout, true, false);
    let motion = opening(&layout);
    let mut emitted = 0;
    scene.emit(&motion, |_, _, _| emitted += 1);
    let result = scene.simulate(motion.clone(), 600, &[], &[false; 2]);
    assert_eq!(result.tracks.len(), emitted);
    assert_eq!(result.motion.state(), loom_motion::SwipeState::Open);
    assert!(result.motion.is_at_rest());
    assert!(result.tracks.iter().all(|t| t.samples() == result.steps + 1));
    assert!((result.tracks[0].final_value().components[0] + motion.parameters().open_distance()).abs() <= 0.01);
    assert_eq!(scene.simulate(motion, 10, &[], &[false; 2]).steps, 10);
}
#[test]
fn testIconsStartWhenShownAndStopWhenHidden() {
    for direction in [1., -1.] {
        let layout = swipe_layout(direction);
        let scene = scene(&layout, false, true);
        let shown = scene.simulate(opening(&layout), 600, &[0, 1], &[false; 2]);
        assert_eq!(shown.changes.iter().map(|v| v.2).collect::<Vec<_>>(), [true, true]);
        let mut ids = shown.changes.iter().map(|v| v.1).collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, [0, 1]);
        let mut motion = shown.motion;
        motion.settle(0., 0., true, false);
        let hidden = scene.simulate(motion.clone(), 600, &[0], &[true; 2]);
        assert_eq!(hidden.changes.last().map(|v| v.2), Some(false));
        assert!(hidden.changes.iter().all(|v| v.1 == 0));
        for _ in 0..600 {
            if motion.buttons()[0].scale.value <= 0.05 {
                break;
            }
            motion.advance(1. / 120.);
        }
        let scale = motion.buttons()[0].scale.value;
        let primary = usize::from(direction < 0.);
        assert!(scale > 0.01 && scale <= 0.05);
        assert!(loom_motion::icon_plays_in(&motion, primary, &layout, true));
        assert!(!loom_motion::icon_plays_in(&motion, primary, &layout, false));
    }
    assert!(loom_motion::icon_plays(0.05, 1., true));
    assert!(!loom_motion::icon_plays(0.05, 1., false));
}

#[test]
fn testTheStyleCurveWinsBeforeEverythingElse() {
    let update = Some(Curve::named("easeIn", 0.4, 0.));
    for duration in [0.2, 0.] {
        let style = Curve::named("linear", duration, 0.);
        assert_eq!(matched_curve(Some(style), duration, 0.1, update, 0.4), style);
    }
    assert_eq!(matched_curve(None, 0.2, f64::INFINITY, update, 0.4), Curve::named("default", 0.2, 0.));
}
#[test]
fn testTheStyleDurationIsLimitedForTheDefaultTiming() {
    assert_eq!(matched_curve(None, 0.3, f64::INFINITY, None, 0.4), Curve::named("default", 0.3, 0.));
    assert_eq!(matched_curve(None, 0.3, 0.1, None, 0.4), Curve::named("default", 0.1, 0.));
}
#[test]
fn testTheUpdateCurveThenEaseOutTakeOverWithoutAStyleDuration() {
    let update = Curve::named("easeIn", 0.4, 0.);
    assert_eq!(matched_curve(None, 0., f64::INFINITY, Some(update), 0.7), update);
    assert_eq!(matched_curve(None, 0., f64::INFINITY, None, 0.7), Curve::named("easeOut", 0.7, 0.));
}

#[test]
fn plain_origins_require_an_untransformed_chain_reaching_the_ancestor() {
    let bounds = Rect::new(0., 0., 20., 12.);
    let node = LayerGeometry {
        bounds,
        transform: false,
        children_transformed: false,
        placement: Placement::Model { position: Point { x: 10., y: 20. }, anchor: Point { x: 0.25, y: 0.5 } },
    };
    let parent = LayerGeometry { placement: Placement::Native(Rect::new(3., 6., 40., 50.)), ..node };
    assert_eq!(plain_origin(&[node, parent], Some(Point::default())), Some(Point { x: 8., y: 20. }));
    assert!(plain_origin(&[LayerGeometry { transform: true, ..node }], Some(Point::default())).is_none());
    assert!(plain_origin(&[], None).is_none());
    assert!(plain_origin(&[node], Some(Point { x: 1., y: 0. })).is_none());
}
#[test]
fn interrupted_reveal_uses_the_moving_position_and_masks_take_their_own_bounds_action() {
    assert_eq!(RevealMove::new(10.25, 20., -20., 2., None, 1.).start, -10.5);
    let motion = RevealMove::new(10.25, 20., -20., 2., Some(-14.), 2.);
    assert_eq!((motion.start, motion.follow_shift), (-16., -4.));
    assert_eq!(curved_action("bounds", false, false, true), LayerAction::MaskedBounds);
    assert_eq!(curved_action("position", false, false, false), LayerAction::SharedPosition);
    assert_eq!(curved_action("position", false, true, false), LayerAction::Interpolate);
    assert_eq!(curved_action("transform", true, true, false), LayerAction::Transform);
    assert_eq!(curved_action("hidden", false, false, false), LayerAction::None);
    let base = Some(Curve::named("easeIn", 0.5, 0.));
    assert_eq!(tint_curve(true, false, true, None, base), None);
    assert_eq!(tint_curve(true, false, true, base, None), base);
    assert_eq!(tint_curve(true, true, false, base, base), None);
    assert_eq!(mirror_sign("scaleX", -1., 1., -1., 1.), 1.);
    assert_eq!(mirror_sign("rotation", -1., 1., -1., 1.), -1.);
    let candidate = ZoomCandidate {
        animated: true,
        created: false,
        grouped: false,
        lazy_grid_cell: true,
        has_children: false,
        has_sublayers: true,
        pressed: false,
        has_keyframes: false,
        rotation_3d: false,
        custom_transform: false,
        rotation: 0.,
        scale: [1.; 3],
        offset: Point::default(),
    };
    assert!(candidate.eligible());
    assert!(!ZoomCandidate { has_keyframes: true, ..candidate }.eligible());
}
