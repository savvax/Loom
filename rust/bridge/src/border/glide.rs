use super::{loom_glide_frame, loom_wheel_distance};

#[test]
fn a_late_frame_target_steps_past_now_by_whole_periods() {
    assert!((loom_glide_frame(1.5, 1.2, 0.016) - 1.5).abs() <= 1e-9);
    assert!((loom_glide_frame(1.0, 1.05, 0.02) - 1.06).abs() <= 1e-9);
    assert!((loom_glide_frame(0.0, 0.01, 0.) - 1.0 / 60.).abs() <= 1e-9);
}

#[test]
fn a_coarse_wheel_counts_lines_and_a_sideways_move_is_no_distance() {
    assert_eq!(
        loom_wheel_distance(0., -2., true, false, 0., 0., false, false, false, false),
        2.
    );
    assert_eq!(
        loom_wheel_distance(0., -2., false, false, 0., 0., false, false, false, false),
        48.
    );
    assert_eq!(
        loom_wheel_distance(-7., 0., true, false, 0., 0., false, false, false, false),
        0.
    );
}
