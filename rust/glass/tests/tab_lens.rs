#![allow(clippy::approx_constant)]

use loom_glass::tab_lens::TabLens;
use loom_glass::{Number, PyramidPlan, Rect, Size};

const CANVAS: Size = Size::new(402.0, 250.0);

fn near(actual: f64, expected: f64, accuracy: f64) {
    assert!(
        (actual - expected).abs() <= accuracy,
        "{actual} is not {expected}"
    );
}

fn tab_lens(optics: f64, progress: f64, sx: f64, sy: f64) -> TabLens {
    let size = Size::new(77.0 + 16.0 * progress, 54.0 + 16.0 * progress);
    TabLens::new(
        Rect::new(40.0, 10.0, size.width * sx, size.height * sy),
        size,
        optics,
        progress,
    )
}

#[test]
fn values_move_in_straight_lines() {
    let scene = tab_lens(0.6819989771, 0.6819989771, 1.0, 1.0)
        .scene(CANVAS, 3.0)
        .unwrap();
    let expected = [
        ("FaceOpacity", 0.682),
        ("InnerRefractionAmount", -7.16099),
        ("InnerRefractionHeight", 4.77399),
        ("KeyFillHighlightAmount", 0.4682),
        ("KeyFillHighlightEffectOffset", -0.45467),
        ("KeyFillHighlightSpread", 1.48754),
        ("KeyFillHighlightSpreadSDR", 1.84464),
        ("RingShadowBlurRadius", 2.364),
        ("RingShadowMask", 0.318),
        ("RingShadowOffset", 5.456),
        ("ShadowAmount", 11.93498),
        ("MaxHeadroom", 6819.6894),
        ("BlurDistance0", -6.81999),
    ];
    for (name, value) in expected {
        let number = Number::from_name(name).unwrap();
        near(scene.inputs.numbers.get(number).unwrap(), value, 1e-3);
    }
    near(scene.inputs.shadow_offset.unwrap().y, 7.318, 1e-3);
    let f = scene.foreground.as_ref().unwrap();
    for (value, expected) in [
        (f.aberration_amount, 2.51263),
        (f.aberration_angle, 0.32097),
        (f.aberration_height, 2.09881),
        (f.aberration_offset, 26.52218),
        (f.edge_start, -9.54799),
        (f.edge_opacity_end, 0.318),
        (f.refraction_height, 5.08802),
        (f.refraction_offset, -1.0494),
    ] {
        near(value, expected, 1e-3);
    }
    let rim = scene.rim.as_ref().unwrap();
    for (value, expected) in [
        (rim.diffuse_amount_scale, 0.1023),
        (rim.diffuse_height_scale, 5.45599),
        (rim.diffuse_spread_scale, 0.4433),
        (rim.opacity, 0.682),
    ] {
        near(value, expected, 1e-3);
    }
}

#[test]
fn icons_bend_twice_and_the_backdrop_follows_the_size() {
    let lens = tab_lens(0.7184021700, 0.5008874809, 1.0, 1.0);
    let steps = lens.icons(CANVAS, 1.0);
    assert_eq!(steps.len(), 2);
    for (step, (amount, height)) in steps
        .iter()
        .zip([(-12.572038, 11.2), (-10.05763, 8.046104)])
    {
        near(f64::from(step.amount), amount, 1e-4);
        near(step.height, height, 1e-4);
    }
    let ovals: Vec<f64> = steps
        .iter()
        .map(|step| step.scene.elements[0].gradient_ovalization)
        .collect();
    assert_eq!(ovals, [0.5, 0.0]);
    near(
        f64::from(lens.backdrop(CANVAS, 1.0).unwrap().amount),
        4.507987,
        1e-4,
    );
    assert!(tab_lens(0.0, 0.0, 1.0, 1.0).icons(CANVAS, 1.0).is_empty());
    assert_eq!(tab_lens(0.125, 0.0, 1.0, 1.0).icon_opacity(), 0.5);
    assert_eq!(tab_lens(0.4, 0.0, 1.0, 1.0).icon_opacity(), 1.0);
    let rising = tab_lens(0.5, 0.25, 1.0, 1.0);
    assert_eq!(rising.magnification(), 1.04);
    assert_eq!(rising.inner_shadow(), (3.5, 1.5, 0.03));
}

#[test]
fn a_stretched_lens_keeps_its_own_values() {
    let stretched = tab_lens(1.0, 1.0, 0.93, 1.18).scene(CANVAS, 3.0).unwrap();
    let still = tab_lens(1.0, 1.0, 1.0, 1.0).scene(CANVAS, 3.0).unwrap();
    assert_eq!(stretched.inputs, still.inputs);
    assert_eq!(stretched.elements, still.elements);
    let transform = stretched.shape_transform.unwrap();
    near(transform.scale.width, 0.93, 1e-9);
    near(transform.scale.height, 1.18, 1e-9);
}

#[test]
fn a_stretched_lens_captures_everything_behind_it() {
    for (width, height) in [(1.178, 0.835), (0.921, 1.19), (1.0, 1.0)] {
        let rect = Rect::new(100.0, 100.0, 93.0 * width, 70.0 * height);
        let scene = TabLens::new(rect, Size::new(93.0, 70.0), 1.0, 1.0)
            .scene(CANVAS, 3.0)
            .unwrap();
        let plan = PyramidPlan::new(&scene);
        let origin = plan.cap_origin_canvas();
        assert!(origin[0] as f64 <= rect.x * 3.0);
        assert!(origin[1] as f64 <= rect.y * 3.0);
        assert!((origin[0] + plan.cap_size[0]) as f64 >= (rect.x + rect.width) * 3.0);
        assert!((origin[1] + plan.cap_size[1]) as f64 >= (rect.y + rect.height) * 3.0);
    }
}

#[test]
fn the_fringes_leave_pixels_alone_whose_center_is_outside() {
    let half = 0.5;
    let lens = TabLens::new(
        Rect::new(10.0 + half * 0.6, 4.0, 90.0, 60.0 + half * 0.4),
        Size::new(90.0, 60.0),
        1.0,
        1.0,
    );
    assert_eq!(TabLens::whole_pixels(lens.rect, 2.0), [21, 8, 201, 128]);
    let edges: Vec<_> = lens.missed_edges(2.0, [0, 0], [400, 200]).collect();
    assert_eq!(
        edges,
        [
            [20, 7, 1, 122],
            [201, 7, 1, 122],
            [20, 7, 182, 1],
            [20, 128, 182, 1]
        ]
    );
    assert_eq!(lens.missed_edges(2.0, [21, 8], [180, 120]).count(), 0);
}

#[test]
fn the_lens_bends_only_whole_pixels_inside_itself() {
    let tabs = TabLens::new(
        Rect::new(10.0, 4.0, 90.0, 60.0),
        Size::new(90.0, 60.0),
        1.0,
        1.0,
    );
    let canvas = Size::new(400.0, 80.0);
    assert_eq!(tabs.backdrop(canvas, 2.0).unwrap().parameters(2.0)[7], 1.0);
    assert_eq!(tabs.icons(canvas, 2.0)[0].parameters(2.0)[7], 0.0);
}
