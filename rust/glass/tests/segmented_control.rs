use loom_glass::frame_grid::FrameGrid;
use loom_glass::lens::{InputTime, LensState, SegmentedLens};
use loom_glass::rect_ops;
use loom_glass::segments::{SegmentSize, SegmentedLayout};
use loom_glass::spring::{Spring, SpringValue};

struct Watched {
    lens: SegmentedLens,
    picked: Vec<usize>,
}

impl Watched {
    fn advance(&mut self, time: f64) -> InputTime {
        self.lens.advance(time);
        self.picked.extend(self.lens.take_selection_changes().pop());
        loop {
            self.lens.advance_pending(time);
            let Some(change) = self.lens.take_selection_changes().pop() else {
                break;
            };
            self.picked.push(change);
        }
        InputTime {
            time,
            advanced: true,
        }
    }

    fn down(&mut self, x: f64, time: f64) {
        let input = self.advance(time);
        if let Some(release) = self.lens.release_time() {
            self.advance(release);
        }
        self.lens.mouse_down(x, 0.0, input);
        drop(self.lens.take_selection_changes());
    }

    fn dragged(&mut self, x: f64, time: f64) {
        let input = self.advance(time);
        self.lens.mouse_dragged(x, 0.0, input);
        drop(self.lens.take_selection_changes());
    }

    fn up(&mut self, x: f64, time: f64) {
        let input = self.advance(time);
        self.lens.mouse_up(x, 0.0, input);
        drop(self.lens.take_selection_changes());
    }

    fn state(&mut self, time: f64) -> LensState {
        let input = self.advance(time);
        let state = self.lens.state(input);
        drop(self.lens.take_selection_changes());
        state
    }
}

fn three() -> SegmentedLayout {
    SegmentedLayout::new(&[24.0, 25.0, 36.0], SegmentSize::ExtraLarge)
}

#[test]
fn a_spring_settles_and_retargets_from_its_velocity() {
    let mut v = SpringValue::new(0.0, Spring::DROP);
    v.retarget(1.0, Spring::MOVE, 0.0, 0.0);
    assert_eq!(v.value(0.0), 0.0);
    assert!(v.velocity(0.05) > 0.0);
    assert!((v.value(2.0) - 1.0).abs() <= 1e-6);
    let mid = v.value(0.1);
    let velocity = v.velocity(0.1);
    v.retarget(0.0, Spring::DROP, 0.1, 0.0);
    assert!((v.value(0.1) - mid).abs() <= 1e-12);
    assert!((v.velocity(0.1) - velocity).abs() <= 1e-9);
    let mut u = SpringValue::new(1.0, Spring::DROP);
    u.retarget(0.0, Spring::FLEX_PRESS, 0.0, 0.0);
    let lowest = (0..200)
        .map(|i| u.value(f64::from(i) / 400.0))
        .fold(f64::INFINITY, f64::min);
    assert!(lowest < 0.0);
}

#[test]
fn a_segmented_layout_follows_the_native_rules() {
    let l = SegmentedLayout::new(&[8.6, 49.4, 117.2], SegmentSize::ExtraLarge);
    assert_eq!(l.pill_frames[0].width, 28.0);
    assert_eq!(l.text_widths[1], 51.5);
    assert_eq!(l.pill_frames[1].x, 4.0 + 28.0 + 5.0);
    assert_eq!(l.control_size.height, 36.0);
    assert_eq!(l.pressed_frame(0, 1).x, l.pill_frames[0].x - 1.0);
    let last = l.pill_frames[2];
    let pressed = l.pressed_frame(2, 1);
    assert_eq!(pressed.x + pressed.width, last.x + last.width + 2.0);
    assert!((l.lifted(l.pill_frames[1]).height - (28.0 * 1.5 + 2.0)).abs() <= 1e-12);
    assert_eq!(SegmentSize::from_name("large"), Some(SegmentSize::Large));
    assert_eq!(SegmentSize::from_name("huge"), None);
}

#[test]
fn a_selected_segment_stops_on_its_frame() {
    let layout = SegmentedLayout::new(&[40.0, 90.0, 55.0], SegmentSize::Large);
    let target = layout.pill_frames[1];
    let mut lens = SegmentedLens::new(layout, 0);
    lens.set_selected(1, true, 1.0, None);
    assert_ne!(lens.state(1.1).rect, target);
    assert_eq!(lens.state(3.0).rect, target);
    assert!(!lens.state(3.0).animating);
}

#[test]
fn a_click_lifts_moves_and_selects_on_release() {
    let l = SegmentedLayout::new(&[24.0, 25.0, 36.0], SegmentSize::ExtraLarge);
    let third = l.pill_frames[2];
    let x = third.x + third.width / 2.0;
    let mut m = Watched {
        lens: SegmentedLens::new(l, 0),
        picked: Vec::new(),
    };
    m.down(x, 10.0);
    assert_eq!(m.state(10.01).p, 0.0);
    assert!(m.state(10.2).p > 0.5);
    assert!(m.state(10.2).lifted);
    m.up(x, 10.3);
    assert_eq!(m.lens.released_selection(), Some(2));
    assert_eq!(m.state(10.303).selected, 0);
    let end = m.state(12.0);
    assert_eq!(end.selected, 2);
    assert_eq!(m.picked, [2]);
    assert_eq!(end.p, 0.0);
    assert!(!end.lifted);
    assert!(!end.animating);
    assert_eq!(end.rect, third);
}

#[test]
fn a_live_press_waits_for_delivered_frames_across_a_stall() {
    let layout = SegmentedLayout::new(&[20.0, 40.0], SegmentSize::Large);
    let mut lens = SegmentedLens::new(layout, 0);
    let mut grid = FrameGrid::new(0.0, 0.01);
    grid.note_frame(0.01, 0.009, None, 512);
    lens.set_frame_grid(Some(grid.clone()));
    lens.mouse_down(5.0, 0.0, 0.001);
    grid.note_frame(0.05, 0.049, None, 512);
    lens.set_frame_grid(Some(grid.clone()));
    assert_eq!(lens.state(0.05).p, 0.0);
    grid.note_frame(0.09, 0.089, None, 512);
    lens.set_frame_grid(Some(grid.clone()));
    assert_eq!(lens.state(0.08).p, 0.0);
    grid.note_frame(0.10, 0.099, None, 512);
    lens.set_frame_grid(Some(grid));
    assert!(lens.state(0.10).p > 0.0);
}

#[test]
fn a_press_right_after_a_release_lifts_the_lens_again() {
    let l = three();
    let centers: Vec<f64> = l.pill_frames.iter().map(|&f| rect_ops::mid_x(f)).collect();
    for grid in [None, Some(FrameGrid::new(0.0, 1.0 / 60.0))] {
        for held in [0.1, 0.7, 1.0] {
            for pause in [0.0, 0.003, 0.015] {
                for next in 0..3 {
                    let mut m = Watched {
                        lens: SegmentedLens::new(l.clone(), 0),
                        picked: Vec::new(),
                    };
                    m.lens.set_frame_grid(grid.clone());
                    m.down(centers[2], 0.0);
                    m.up(centers[2], held);
                    m.down(centers[next], held + pause);
                    let gesture = format!(
                        "segment {next} pressed {pause} s after a click of {held} s, {} frames",
                        if grid.is_some() { "60 Hz" } else { "no" }
                    );
                    let pressed = m.state(held + 1.0);
                    assert!(pressed.p > 0.99, "{gesture}");
                    assert_eq!(
                        pressed.rect,
                        l.lifted(l.pressed_frame(next, 2)),
                        "{gesture}"
                    );
                    m.up(centers[next], held + 1.0);
                    assert_eq!(m.state(held + 3.0).rect, l.pill_frames[next], "{gesture}");
                    let expected = if next == 2 { vec![2] } else { vec![2, next] };
                    assert_eq!(m.picked, expected, "{gesture}");
                }
            }
        }
    }
}

#[test]
fn a_selection_set_right_after_a_release_or_a_cancel_stays() {
    let l = three();
    let x2 = rect_ops::mid_x(l.pill_frames[2]);
    for held in [0.1, 0.7, 1.0] {
        for animated in [true, false] {
            for cancels in [false, true] {
                let mut m = SegmentedLens::new(l.clone(), 0);
                m.mouse_down(x2, 0.0, 0.0);
                if cancels {
                    m.cancel(held);
                } else {
                    m.mouse_up(x2, 0.0, held);
                }
                m.set_selected(1, animated, held + 0.001, None);
                let end = m.state(held + 2.0);
                let change = format!("held {held} s, animated {animated}, cancelled {cancels}");
                assert_eq!(end.selected, 1, "{change}");
                assert_eq!(end.rect, l.pill_frames[1], "{change}");
                assert!(!end.lifted, "{change}");
            }
        }
    }
}

#[test]
fn hover_over_the_selected_segment_doubles_the_pill() {
    let l = three();
    let x0 = rect_ops::mid_x(l.pill_frames[0]);
    let x2 = rect_ops::mid_x(l.pill_frames[2]);
    let mut m = SegmentedLens::new(l, 0);
    assert_eq!(m.state(0.9).pill_layers, 1);
    assert!(m.pointer_moved(x0, 1.0));
    assert!(!m.pointer_moved(x0 + 1.0, 1.01));
    assert_eq!(m.state(1.1).pill_layers, 2);
    assert!(!m.state(1.1).lifted);
    assert!(!m.state(1.1).animating);
    assert!(m.pointer_moved(x2, 1.2));
    assert_eq!(m.state(1.3).pill_layers, 1);
    m.mouse_down(x2, 0.0, 2.0);
    assert_eq!(m.state(2.5).pill_layers, 1);
    m.mouse_up(x2, 0.0, 3.0);
    assert_eq!(m.state(4.0).pill_layers, 2);
    assert!(m.pointer_exited(4.1));
    assert_eq!(m.state(4.2).pill_layers, 1);
    m.mouse_down(x2, 0.0, 5.0);
    assert_eq!(m.state(5.5).pill_layers, 2);
    m.mouse_up(x2, 0.0, 6.0);
    assert_eq!(m.state(7.0).pill_layers, 1);
}

#[test]
fn a_drag_tracks_the_pointer_and_picks_the_segment_under_the_lens() {
    let l = three();
    let x0 = rect_ops::mid_x(l.pill_frames[0]);
    let x2 = rect_ops::mid_x(l.pill_frames[2]);
    let mut m = SegmentedLens::new(l.clone(), 0);
    m.mouse_down(x0, 0.0, 0.0);
    for i in 1..=20 {
        let step = f64::from(i);
        m.mouse_dragged(x0 + (x2 - x0) * step / 20.0, 0.0, 0.3 + step * 0.01);
    }
    let reached = rect_ops::mid_x(m.state(0.52).rect);
    let expected = rect_ops::mid_x(l.lifted(l.pill_frames[0])) + x2 - x0;
    assert!((reached - expected).abs() <= 1.0);
    m.mouse_up(x2, 0.0, 0.55);
    assert_eq!(m.state(3.0).selected, 2);
}

#[test]
fn a_release_right_after_a_drag_picks_the_segment_the_drag_reached() {
    let l = three();
    let x0 = rect_ops::mid_x(l.pill_frames[0]);
    let x2 = rect_ops::mid_x(l.pill_frames[2]);
    for (press_x, drag_time) in [(x2, 0.01), (x2, 0.1), (x0, 0.5)] {
        for wait in [0.0, 0.0005, 0.05] {
            let mut m = Watched {
                lens: SegmentedLens::new(l.clone(), 0),
                picked: Vec::new(),
            };
            m.down(press_x, 0.0);
            m.dragged(x2 + 0.5, drag_time);
            m.up(x2 + 0.5, drag_time + wait);
            let gesture = format!(
                "pressed at x {press_x}, dragged after {drag_time} s, released {wait} s later"
            );
            assert_eq!(m.lens.released_selection(), Some(2), "{gesture}");
            assert_eq!(m.state(3.0).rect, l.pill_frames[2], "{gesture}");
            assert_eq!(m.picked, [2], "{gesture}");
        }
    }
}

#[test]
fn a_drag_held_while_the_lens_grows_picks_the_segment_under_the_pointer() {
    let l = three();
    let x = rect_ops::max_x(l.pill_frames[1]) - 7.0;
    let start = rect_ops::mid_x(l.pill_frames[2]);
    let mut m = SegmentedLens::new(l, 0);
    m.mouse_down(start, 0.0, 0.0);
    m.mouse_dragged(x, 0.0, 0.05);
    m.mouse_up(x, 0.0, 0.5);
    assert_eq!(m.state(3.0).selected, 1);
}

#[test]
fn a_stepped_spring_clock_reads_the_middle_of_each_300_hz_step() {
    let mut v = SpringValue::new(0.0, Spring::MOVE);
    v.retarget(10.0, Spring::MOVE, 1.0, 1.0 / 300.0);
    let mut c = SpringValue::new(0.0, Spring::MOVE);
    c.retarget(10.0, Spring::MOVE, 1.0, 0.0);
    assert!((v.value(1.001) - c.value(1.0 + 0.5 / 300.0)).abs() <= 1e-12);
    assert!((v.value(1.003) - c.value(1.0 + 0.5 / 300.0)).abs() <= 1e-12);
    assert!((v.value(1.004) - c.value(1.0 + 1.5 / 300.0)).abs() <= 1e-12);
    let mid = v.value(1.05);
    v.retarget(0.0, Spring::MOVE, 1.05, 1.0 / 300.0);
    assert!((v.value(1.05) - c.value(1.05)).abs() <= 1e-12);
    assert_ne!(mid, c.value(1.05));
}

#[test]
fn a_drag_stretches_the_lens_about_its_leading_side_and_releases_from_rest() {
    let mut m = SegmentedLens::new(three(), 0);
    m.mouse_down(30.0, 0.0, 0.0);
    assert!(!m.state(0.3).clones_grouped);
    let mut widest = 1.0_f64;
    let mut t = 0.3;
    while t < 0.5 {
        m.mouse_dragged(30.0 + (t - 0.3) * 600.0, 0.0, t);
        let st = m.state(t + 0.004);
        widest = widest.max(st.lens_scale.width);
        assert!(st.clones_grouped);
        t += 1.0 / 120.0;
    }
    assert!(widest > 1.05);
    let st = m.state(0.5);
    assert!(st.lens_scale.height < 1.0);
    m.mouse_up(150.0, 0.0, 0.5);
    let rest = m.state(2.0);
    assert_eq!(rest.lens_scale.width, 1.0);
    assert!(!rest.lifted);
    assert!(!rest.clones_grouped);
    assert_eq!(rest.selected, 2);
}

#[test]
fn the_pressed_frame_moves_the_other_way_below_extra_large() {
    for (size, sign) in [
        (SegmentSize::ExtraLarge, 1.0),
        (SegmentSize::Large, -1.0),
        (SegmentSize::Regular, -1.0),
    ] {
        let l = SegmentedLayout::new(&[24.0, 25.0, 36.0], size);
        let shift = |i: usize, selected: usize| {
            let r = l.pressed_frame(i, selected);
            let f = l.pill_frames[i];
            [
                rect_ops::min_x(r) - rect_ops::min_x(f),
                rect_ops::max_x(r) - rect_ops::max_x(f),
            ]
        };
        let end = if size == SegmentSize::ExtraLarge {
            2.0
        } else {
            0.0
        };
        assert_eq!(shift(1, 0), [sign, 0.0]);
        assert_eq!(shift(2, 0), [sign, end]);
        assert_eq!(shift(0, 1), [-sign, 0.0]);
        assert_eq!(shift(2, 1), [0.0, end]);
        assert_eq!(shift(0, 2), [-sign, -end]);
        assert_eq!(shift(1, 2), [0.0, -end]);
        assert_eq!(shift(1, 1), [0.0, 0.0]);
    }
}

#[test]
fn a_drag_stretch_scales_the_pressed_slot_by_one_amount() {
    for (size, height) in [
        (SegmentSize::ExtraLarge, 36.0),
        (SegmentSize::Large, 28.0),
        (SegmentSize::Regular, 25.0),
    ] {
        let l = SegmentedLayout::new(&[24.0, 25.0, 36.0], size);
        let x = rect_ops::mid_x(l.pill_frames[1]);
        let slot = l.slot_frame(1);
        let rest = l.lifted(l.pill_frames[1]);
        let mut m = SegmentedLens::new(l, 1);
        m.mouse_down(x, 0.0, 0.0);
        let _ = m.state(0.5);
        let mut widest = 0.0_f64;
        for i in 1..=10 {
            let step = f64::from(i);
            let t = 0.5 + step * 0.00625;
            m.mouse_dragged(x + step * 2.0, 0.0, t);
            let st = m.state(t + 0.002);
            let dx = (st.lens_scale.width - 1.0) * slot.width;
            let dy = (1.0 - st.lens_scale.height) * height;
            assert!((dx - dy).abs() <= 1e-9);
            widest = widest.max(dx);
            let reach = rect_ops::max_x(slot) - rect_ops::min_x(rest);
            let right = rect_ops::min_x(st.rect) + reach * st.lens_scale.width;
            assert!((right - (rect_ops::max_x(slot) + step * 2.0)).abs() <= 0.3);
        }
        assert!(widest > 0.5);
        assert!(widest < 4.3);
    }
}

#[test]
fn the_drag_centre_snaps_to_half_points_and_clamps_hard_to_the_end_segments() {
    let l = three();
    let mut m = SegmentedLens::new(l.clone(), 0);
    m.stretch_enabled = false;
    m.mouse_down(30.0, 0.0, 0.0);
    m.mouse_dragged(l.control_size.width + 9.0, 0.0, 0.4);
    let st = m.state(0.41);
    let hi = rect_ops::max_x(l.lifted(l.pressed_frame(l.count() - 1, 0)));
    assert!((rect_ops::max_x(st.rect) - hi).abs() <= 0.05);
}

#[test]
fn segment_queries_respect_edited_frames_and_the_segment_count() {
    let mut layout = SegmentedLayout::new(&[12.0, 14.0, 16.0], SegmentSize::ExtraLarge);
    layout.pill_frames.truncate(2);
    layout.text_widths.truncate(2);
    layout.pill_frames[1] = loom_glass::Rect::new(55.0, 6.0, 39.0, 22.0);
    layout.control_size.width = 120.0;
    layout.text_widths[1] = 15.0;
    assert_eq!(rect_ops::max_x(layout.slot_frame(1)), 120.0);
}
