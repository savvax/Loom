use loom_motion::{Curve, PRESS_DURATION, press_remaining};

#[derive(Default)]
pub(super) struct Checkmark {
    pub drawn: bool,
    pub pose: [f64; 2],
    from: [f64; 2],
    start: Option<f64>,
    on: bool,
}

impl Checkmark {
    fn sample(&self, elapsed: f64) -> [f64; 2] {
        let alpha = if self.on { 1. } else { 0. };
        let scale = if self.on { 1. } else { 0.2 };
        let fade = Curve::named("easeOut", 0.2, 0.).progress(elapsed);
        [
            self.from[0] + (alpha - self.from[0]) * fade,
            scale + (self.from[1] - scale) * press_remaining(elapsed),
        ]
    }

    pub fn playback(&self, time: f64) -> Option<super::Loop> {
        let start = self.start?;
        if self.from == [0., 0.] || time >= start + PRESS_DURATION { return None; }
        let mut tracks = super::finite::Tracks::default();
        tracks.scalar(0, start, 0.2, 255., |elapsed| self.sample(elapsed)[0]);
        tracks.scalar(1, start, PRESS_DURATION, 128., |elapsed| self.sample(elapsed)[1]);
        Some(tracks.play(super::LoopPart::Turn))
    }

    pub fn update(&mut self, on: bool, now: Option<f64>) -> bool {
        self.drawn = true;
        let Some(time) = now.filter(|t| t.is_finite()) else {
            self.start = None;
            self.on = on;
            self.pose = self.sample(PRESS_DURATION);
            return false;
        };
        let mut elapsed = self
            .start
            .map_or(PRESS_DURATION, |start| (time - start).max(0.));
        if self.start.is_none() {
            self.on = on;
            self.start = Some(time - PRESS_DURATION);
        } else if self.on != on {
            self.from = self.sample(elapsed);
            self.on = on;
            self.start = Some(time);
            elapsed = 0.;
        }
        self.pose = self.sample(elapsed);
        elapsed < if on { PRESS_DURATION } else { 0.2 }
    }
}

#[test]
fn checkmark_reverses_from_its_current_pose() {
    let mut mark = Checkmark::default();
    assert!(!mark.update(false, Some(0.)));
    assert_eq!(mark.pose, [0., 0.2]);
    assert!(mark.update(true, Some(1.)));
    assert_eq!(mark.pose[0], 0.);
    assert!(mark.update(true, Some(1.1)));
    let middle = mark.pose;
    assert!(middle[0] > 0. && middle[0] < 1.);
    assert!(mark.update(false, Some(1.1)));
    assert_eq!(mark.pose[0], middle[0]);
    assert!((mark.pose[1] - middle[1]).abs() <= f64::EPSILON);
    assert!(!mark.update(false, Some(1.5)));
    assert_eq!(mark.pose, [0., 0.2]);
}

#[test]
fn checkmark_is_immediate_on_first_draw_and_without_motion() {
    let mut mark = Checkmark::default();
    assert!(!mark.update(true, Some(0.)));
    assert_eq!(mark.pose, [1., 1.]);
    assert!(!mark.update(false, None));
    assert_eq!(mark.pose, [0., 0.2]);
}

#[test]
fn a_change_plays_one_fade_and_one_spring_from_end_to_end() {
    let fade = Curve::named("easeOut", 0.2, 0.);
    let spring = loom_motion::SpringCurve::settling_in(5., 900., 88., 0.3);
    for (on, from, to) in [(true, [0., 0.2], [1., 1.]), (false, [1., 1.], [0., 0.2])] {
        let mut mark = Checkmark::default();
        for time in [1., 1.1] {
            assert!(!mark.update(!on, Some(time)));
            assert_eq!(mark.pose, from);
            assert!(mark.playback(time).is_none());
        }
        assert!(mark.update(on, Some(3.)));
        let rows = mark.playback(3.).unwrap().rows(super::LoopPart::Turn);
        let (fades, scales) = rows.split_at(rows[0][2] as usize + 1);
        assert_eq!([fades[0][1], fades[0][3], fades[0][4]], [0., 3., 0.2]);
        assert_eq!([scales[0][1], scales[0][3], scales[0][4]], [1., 3., 0.3]);
        assert_eq!(scales.len(), scales[0][2] as usize + 1);
        for row in &fades[1..] {
            let value = from[0] + (to[0] - from[0]) * fade.progress(row[1] * 0.2);
            assert!((row[2] - value).abs() < 1e-9, "{on} {row:?} {value}");
        }
        for row in &scales[1..scales.len() - 1] {
            let value = to[1] + (from[1] - to[1]) * spring.remaining(row[1] * 0.3);
            assert!((row[2] - value).abs() < 1e-9, "{on} {row:?} {value}");
        }
        assert_eq!(scales.last().unwrap()[2], to[1]);
        assert!(!mark.update(on, Some(3.5)));
        assert_eq!(mark.pose, to);
        assert!(mark.playback(3.5).is_none());
    }
}

#[test]
fn a_change_during_either_motion_starts_from_what_is_shown() {
    let mut mark = Checkmark { from: [0.4, 0.7], pose: [0.4, 0.7], start: Some(1.), ..Default::default() };
    assert!(mark.update(true, Some(1.)));
    let shown = [mark.from[0], mark.from[1]];
    assert!((shown[0] - 0.4).abs() < 1e-9 && (shown[1] - 0.7).abs() < 1e-9, "{shown:?}");
    let rows = mark.playback(1.).unwrap().rows(super::LoopPart::Turn);
    let scales = &rows[rows[0][2] as usize + 1..];
    assert_eq!([rows[1][2], scales[1][2]], shown);
    assert_eq!([rows[rows[0][2] as usize][2], scales.last().unwrap()[2]], [1., 1.]);
    mark.update(true, Some(1.25));
    let late = mark.pose;
    assert!(late[0] == 1. && late[1] != 1.);
    assert!(mark.update(false, Some(1.25)));
    assert_eq!(mark.from, late);
}

#[test]
fn a_change_without_motion_stops_a_running_one() {
    let mut mark = Checkmark::default();
    mark.update(false, Some(1.));
    assert!(mark.update(true, Some(2.)) && mark.playback(2.1).is_some());
    for (on, pose) in [(true, [1., 1.]), (false, [0., 0.2]), (true, [1., 1.])] {
        assert!(!mark.update(on, None));
        assert_eq!(mark.pose, pose);
        assert!(mark.playback(2.1).is_none());
    }
}

#[cfg(test)]
fn turned(on: bool) -> Checkmark {
    let mut mark = Checkmark::default();
    mark.update(!on, Some(-10.));
    mark.update(on, Some(0.));
    mark
}

#[cfg(test)]
fn fade(elapsed: f64) -> f64 {
    Curve::named("easeOut", 0.2, 0.).progress(elapsed)
}

#[test]
fn a_checkmark_moves_until_its_fade_or_its_spring_has_ended() {
    assert_eq!((fade(0.), fade(0.2)), (0., 1.));
    assert!(fade(0.1) > 0.5 && fade(0.1) < 1.);
    for (on, elapsed, moves) in [
        (false, -0.05, true),
        (false, 0., true),
        (false, 0.199, true),
        (false, 0.2, false),
        (false, 0.25, false),
        (false, f64::INFINITY, false),
        (true, -0.05, true),
        (true, 0.2, true),
        (true, 0.299, true),
        (true, 0.3, false),
        (true, f64::INFINITY, false),
        (true, f64::NAN, false),
    ] {
        assert_eq!(turned(on).update(on, Some(elapsed)), moves, "{on} {elapsed}");
    }
}

#[test]
fn a_checkmark_goes_from_what_is_shown_to_its_new_value() {
    let near = |pose: [f64; 2], expected: [f64; 2]| {
        assert!(pose.iter().zip(expected).all(|(a, b)| (a - b).abs() <= 1e-9), "{pose:?} {expected:?}");
    };
    let at = |on: bool, elapsed: f64| {
        let mut mark = turned(on);
        mark.update(on, Some(elapsed));
        mark.pose
    };
    for (elapsed, pose) in [
        (-0.1, [0., 0.2]),
        (0., [0., 0.2]),
        (0.05, [fade(0.05), 1. - 0.8 * press_remaining(0.05)]),
        (0.2, [1., 1. - 0.8 * press_remaining(0.2)]),
        (0.3, [1., 1.]),
        (f64::INFINITY, [1., 1.]),
    ] {
        near(at(true, elapsed), pose);
    }
    let middle = at(true, 0.05);
    assert!(middle[0] > 0. && middle[0] < 1. && middle[1] > 0.2);
    for (elapsed, pose) in [(0., [1., 1.]), (0.1, [1. - fade(0.1), 0.2 + 0.8 * press_remaining(0.1)]), (0.3, [0., 0.2])] {
        near(at(false, elapsed), pose);
    }
    let mut mark = turned(true);
    mark.update(false, Some(0.05));
    near(mark.pose, middle);
    mark.update(false, Some(0.1));
    near(mark.pose, [middle[0] * (1. - fade(0.05)), 0.2 + (middle[1] - 0.2) * press_remaining(0.05)]);
    assert!(mark.pose[0] < middle[0] && mark.pose[1] < middle[1]);
}
