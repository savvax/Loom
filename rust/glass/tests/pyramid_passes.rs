use loom_glass::builder::{Builder, Frame, Glass};
use loom_glass::plan::Plan;
use loom_glass::program::{Entry, Target};
use loom_glass::{PyramidPlan, Recipe, Rect, Scene, Size};

const FRAME: Rect = Rect {
    x: 100.0,
    y: 100.0,
    width: 120.0,
    height: 80.0,
};

fn scene(recipe: Recipe) -> Scene {
    recipe.scene("glass", Size::new(400.0, 300.0), 2.0, &[(FRAME, 24.0)], 1.0)
}

fn plan(no_base_mip: bool, mips: i64, y_up: bool) -> PyramidPlan {
    PyramidPlan {
        cpx: 2.0,
        downsample_capture: true,
        y_up,
        window_texels: [400, 300],
        cap_origin: [40, 60],
        cap_size: [160, 96],
        l0_origin: [32, 48],
        dst0: [256, 128],
        no_base_mip,
        mips,
        capture_half: false,
        extent: [160.0, 96.0],
        grid: 8,
        ..PyramidPlan::new(&scene(Recipe::default()))
    }
}

fn levels(pyramid: PyramidPlan) -> Vec<(Entry, i64)> {
    let mut glass = Plan::new(
        &scene(Recipe {
            dark: true,
            ..Recipe::default()
        }),
        8.0,
    )
    .unwrap();
    glass.pyramid = pyramid;
    let mut builder = Builder::new(Frame::window(glass.root_pixels));
    assert!(builder.glass(&Glass::new(glass), None));
    let program = builder.finish().unwrap();
    let passes = program
        .steps
        .iter()
        .filter_map(|step| match (step.entry, step.target) {
            (
                entry @ (Entry::CopyBase | Entry::CopyBlur | Entry::Downsample),
                Target::Texture(_, level),
            ) => Some((entry, level)),
            _ => None,
        });
    passes.collect()
}

#[test]
fn the_levels_follow_the_base_level() {
    let full = plan(false, 4, false);
    assert_eq!((full.blurred_level(), full.downsampled_levels()), (1, 2..4));
    let short = plan(true, 3, false);
    assert_eq!(
        (short.blurred_level(), short.downsampled_levels()),
        (0, 1..3)
    );
    assert!(plan(false, 2, false).downsampled_levels().is_empty());
    assert!(plan(false, 1, false).downsampled_levels().is_empty());
    let (base, blur, down) = (Entry::CopyBase, Entry::CopyBlur, Entry::Downsample);
    assert_eq!(levels(full), [(base, 0), (blur, 1), (down, 2), (down, 3)]);
    assert_eq!(levels(short), [(blur, 0), (down, 1), (down, 2)]);
    assert_eq!(levels(plan(false, 1, false)), [(base, 0)]);
}

#[test]
fn sizes_halve_from_the_stored_level() {
    let (full, short) = (plan(false, 4, false), plan(true, 4, false));
    assert_eq!(
        [0, 1, 2, 3].map(|level| full.level_size(level)),
        [(256, 128), (128, 64), (64, 32), (32, 16)]
    );
    assert_eq!(
        [0, 1, 2].map(|level| short.level_size(level).0),
        [128, 64, 32]
    );
    for plan in [&full, &short] {
        let [width, height] = plan.stored_size();
        assert_eq!(plan.level_size(0), (width, height));
        assert_eq!(plan.blurred_size(), (128, 64));
    }
    assert_eq!(full.level_size(20), (1, 1));
}

#[test]
fn every_kind_of_pass_has_its_own_numbers() {
    let (down, up) = (plan(false, 4, false), plan(false, 4, true));
    let capture = |plan: &PyramidPlan| plan.capture_parameters([800, 600], [12, 34]);
    assert_eq!(
        capture(&down),
        [
            40.0, 60.0, 160.0, 96.0, 2.0, 1.0, 800.0, 600.0, 0.0, 12.0, 34.0
        ]
    );
    assert_eq!(
        capture(&up),
        [
            40.0, 144.0, 160.0, 96.0, 2.0, 1.0, 800.0, 600.0, 1.0, 12.0, 34.0
        ]
    );
    assert_eq!(
        down.copy_values(128, 64, 2),
        [-8, -12, 159, 95, 128, 64, 2, 0, 96]
    );
    assert_eq!(
        up.copy_values(128, 64, 1),
        [-8, -12, 159, 95, 128, 64, 1, 1, 96]
    );
    assert_eq!(
        down.downsample_parameters(64, 32),
        [64.0, 32.0, 0.015625, 0.03125, 0.0]
    );
    assert_eq!(
        up.downsample_parameters(64, 32),
        [64.0, 32.0, 0.015625, 0.03125, 1.0]
    );
    assert_eq!(
        capture(&PyramidPlan {
            downsample_capture: false,
            ..down
        })[5],
        0.0
    );
}

#[test]
fn compression_follows_the_bounds() {
    let even = plan(false, 4, true);
    assert!(even.capture_lossy_by_rule() && even.pyramid_lossy_by_rule());
    let half = PyramidPlan {
        capture_half: true,
        ..even.clone()
    };
    assert!(!half.capture_lossy_by_rule());
    let odd = PyramidPlan {
        cap_size: [161, 96],
        extent: [161.0, 96.0],
        grid: 1,
        ..even
    };
    assert!(!odd.capture_lossy_by_rule() && !odd.pyramid_lossy_by_rule());
}

#[test]
fn a_glass_program_fills_every_level_once_and_in_order() {
    let pyramid = Plan::new(
        &scene(Recipe {
            dark: true,
            ..Recipe::default()
        }),
        8.0,
    )
    .unwrap()
    .pyramid;
    let passes = levels(pyramid.clone());
    assert_eq!(
        passes.iter().map(|(_, level)| *level).collect::<Vec<_>>(),
        (0..pyramid.mips).collect::<Vec<_>>()
    );
    let down = passes
        .iter()
        .filter(|(entry, _)| *entry == Entry::Downsample)
        .count() as i64;
    let levels = pyramid.downsampled_levels();
    assert_eq!(down, levels.end - levels.start);
}
