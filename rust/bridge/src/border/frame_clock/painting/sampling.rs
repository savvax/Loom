use crate::border::{Number, guard, lend, lend_written};
use loom_motion::{Property, Rect, KeyframeClock, KeyframeOptions, KeyframeTimeline, KeyframeWarp, Segments, Timing, Track};

impl Number for KeyframeWarp {}

#[repr(C)]
#[derive(Default)]
struct Part {
    from: usize,
    to: usize,
    fraction: f64,
    value: f64,
}

control_calls! {
    fn loom_sampling_property(name:*const u8,length:usize,samples:isize,matrices:isize) -> u8 = 0,
        lend(name, length, |bytes| {
            let Some(name) = bytes.and_then(|b| str::from_utf8(b).ok()) else { return 0 };
            if samples >= 0 && loom_motion::folds_offset(name, samples as usize, matrices.try_into().ok()) { return 0; }
            match Property::named(name) {
                Property::Other | Property::DashPhase => 1,
                Property::Blur => 2,
                Property::LineWidth => 3,
                Property::Trim => 4,
            }
        });
    fn loom_sampling_played(kind:u8,values:*mut f64,count:usize,limit:f64) -> () = (),
        lend_written(values, count, |values| {
            let Some(values) = values else { return };
            let property = match kind {
                2 => Property::Blur,
                3 => Property::LineWidth,
                4 => Property::Trim,
                _ => return,
            };
            for value in values { *value = property.played(*value, limit); }
        });
    fn loom_sampling_discrete(count:usize,progress:f64) -> usize = 0,
        ((progress.clamp(0., 1.) * count as f64) as usize).min(count.saturating_sub(1));
    fn loom_sampling_rect(x:f64,y:f64,w:f64,h:f64,u:f64,v:f64,width:f64,height:f64,progress:f64) -> Rect = Rect::ZERO, {
        let mix = |a: f64, b: f64| a + (b - a) * progress;
        Rect::new(mix(x, u), mix(y, v), mix(w, width), mix(h, height))
    };
    fn loom_sampling_clock(start:f64,duration:f64,offset:f64,repeats:f32,reverse:bool,phase:f64) -> KeyframeClock =
        KeyframeClock::starting(&KeyframeOptions::default(), 0.), {
            let options = KeyframeOptions {
                duration, offset, repeat_count: repeats, autoreverse: reverse, is_global: phase.is_finite(),
                ..KeyframeOptions::default()
            };
            KeyframeClock::new(&options, phase, 0., |_| start)
        };
    fn loom_sampling_elapsed(clock:KeyframeClock,now:f64) -> f64 = 0., clock.elapsed(now);
    fn loom_sampling_progress(clock:KeyframeClock,now:f64) -> f64 = f64::NAN, clock.progress(now).unwrap_or(f64::NAN);
    fn loom_sampling_wait(clock:KeyframeClock,progress:f64,now:f64) -> f64 = f64::NAN, clock.wait(progress, now).unwrap_or(f64::NAN);
    fn loom_sampling_warp(from:f64,to:f64,length:f64,a:f64,b:f64,c:f64,d:f64,named:bool,since:f64,duration:f64,now:f64) -> KeyframeWarp =
        KeyframeWarp::finished(), {
            let points = [a, b, c, d];
            let curve = if named && points == [0., 0., 1., 1.] {
                Timing::LINEAR
            } else if named {
                Timing::Bezier(points.map(|v| f64::from(v as f32)))
            } else {
                Timing::Bezier(points)
            };
            let timeline = KeyframeTimeline { from, to, duration: length, curve };
            KeyframeWarp::new(&timeline, since, duration, now).unwrap_or_else(KeyframeWarp::finished)
        };
    fn loom_sampling_keys(keys:*mut f64,count:usize,supplied:bool,curves:*const f32,length:usize) -> u8 = 0, {
        let linear = !supplied && lend(curves, length, |curves| {
            curves.is_some_and(|v| v.chunks_exact(4).all(|points| points == [0., 0., 1., 1.]))
        });
        lend_written(keys, count, |keys| {
            let Some(keys) = keys else { return 0 };
            if supplied { return u8::from(keys.is_sorted()); }
            Segments::space(keys);
            if linear { 2 } else { 1 }
        })
    };
    fn loom_sampling_linear(values:*const f64,count:usize,progress:f64) -> f64 = 0.,
        lend(values, count, |values| Track::uniform(values.unwrap_or_default(), progress));
    fn loom_sampling_part(keys:*const f64,count:usize,ordered:bool,curves:*const f32,length:usize,values:*const f64,size:usize,
        progress:f64,warp:*const KeyframeWarp) -> Part = Part::default(),
        lend(keys, count, |keys| lend(curves, length, |curves| lend(values, size, |values| lend(warp, 1, |warp| {
            let curves = curves?.as_chunks::<4>().0;
            let part = Segments::sample_keys(keys?, ordered, curves, progress, warp.and_then(|w| w.first()))?;
            let value = Track::interpolate(values?, Some(part));
            Some(Part { from: part.from, to: part.to, fraction: part.fraction, value })
        })))).unwrap_or_default();
    fn loom_sampling_rest(keys:*const f64,count:usize,values:*const f64,size:usize,progress:f64) -> f64 = f64::NAN,
        lend(keys, count, |keys| lend(values, size, |values| Track::rest_on(keys?, values?, progress))).unwrap_or(f64::NAN);
}

use loom_runtime::display::Endless;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Ramp {
    from: f64,
    to: f64,
    begin: f64,
    duration: f64,
}

impl Ramp {
    fn new(from: f64, to: f64, begin: f64) -> Self {
        Self { from, to, begin, duration: Endless::duration(from, to) }
    }

    fn values(self) -> [f64; 4] {
        [self.from, self.to, self.begin, self.duration]
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RingState {
    turning: f64,
    cycling: f64,
    sweep: Ramp,
}

#[repr(C)]
#[derive(Default)]
struct RingArc {
    start: f64,
    end: f64,
    turn: f64,
    wait: f64,
}

#[repr(C)]
#[derive(Default)]
struct RingSize {
    radius: f64,
    width: f64,
}

control_calls! {
    fn loom_infinite_size(width:f64,line:f64,inset:f64) -> RingSize = RingSize::default(), {
        let [radius, width] = Endless::circle(width, (!line.is_nan()).then_some(line), inset);
        RingSize { radius, width }
    };
    fn loom_infinite_move(state:RingState,time:f64,target:f64,moving:bool) -> RingState = state, {
        let was = state.sweep;
        let sweep = if target.is_nan() {
            Ramp::default()
        } else {
            let shown = if moving && was.duration > 0. { Endless::fraction(was.values(), time) } else { was.to };
            Ramp::new(shown, target, time)
        };
        let begin = if moving || sweep.duration > 0. { time } else { time - Endless::PAUSED };
        let turning = if state.turning.is_nan() { begin } else { state.turning };
        let cycling = if sweep.duration > 0. { f64::NAN } else if state.cycling.is_nan() { begin } else { state.cycling };
        RingState { turning, cycling, sweep }
    };
    fn loom_infinite_land(state:RingState) -> RingState = state, {
        let s = state.sweep;
        if s.duration > 0. { RingState { sweep: Ramp::new(s.to, s.to, s.begin), ..state } } else { state }
    };
    fn loom_infinite_arc(state:RingState,time:f64) -> RingArc = RingArc::default(), {
        let s = state.sweep;
        let sweep = (s.duration > 0.).then(|| s.values());
        let [start, end, turn] = Endless::sample(state.turning, state.cycling, sweep, time);
        let wait = if state.turning.is_nan() { -1. }
            else if s.from != s.to && time < s.begin + s.duration { 0. }
            else if sweep.is_none() || s.to > 0. && s.to < 1. { Endless::EVERY }
            else { -1. };
        RingArc { start, end, turn, wait }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_vectors::keyframe_mask::Planar;

    fn close(matrix: Planar, expected: [f64; 9]) {
        let found = [
            matrix.m11, matrix.m12, matrix.m14, matrix.m21, matrix.m22, matrix.m24, matrix.m41,
            matrix.m42, matrix.m44,
        ];
        for (found, expected) in found.into_iter().zip(expected) {
            assert!((found - expected).abs() <= 1e-9, "{found} {expected}");
        }
    }

    fn planar(m: [f64; 9]) -> Planar {
        Planar {
            m11: m[0],
            m12: m[1],
            m14: m[2],
            m21: m[3],
            m22: m[4],
            m24: m[5],
            m41: m[6],
            m42: m[7],
            m44: m[8],
        }
    }

    #[test]
    fn an_offset_folds_only_with_as_many_samples_as_matrices() {
        let property = |name: &str, samples| loom_sampling_property(name.as_ptr(), name.len(), samples, 2);
        assert_eq!(property("x", 2), 0);
        assert_ne!(property("y", 1), 0);
        assert_ne!(property("scale", -1), 0);
    }

    #[test]
    fn a_conjugated_matrix_scales_and_conjugates_around_the_pivot() {
        let identity = planar([1., 0., 0., 0., 1., 0., 0., 0., 1.]).conjugated([10., 20.], [2., 4.]);
        assert!((identity.m11 - 1.).abs() <= 1e-9);
        assert!((identity.m22 - 1.).abs() <= 1e-9);
        assert!(identity.m41.abs() <= 1e-9);
        assert!(identity.m42.abs() <= 1e-9);
        assert!((identity.m44 - 1.).abs() <= 1e-9);
        let scaled = planar([1., 0., 0., 0., 1., 0., 5., 3., 1.]).conjugated([10., 20.], [2., 4.]);
        assert!((scaled.m41 - 10.).abs() <= 1e-9);
        assert!((scaled.m42 - 12.).abs() <= 1e-9);
        let around = planar([2., 0., 0., 0., 2., 0., 0., 0., 1.]).conjugated([10., 20.], [0., 0.]);
        assert!((around.m11 - 2.).abs() <= 1e-9);
        assert!((around.m22 - 2.).abs() <= 1e-9);
        assert!((around.m41 + 10.).abs() <= 1e-9);
        assert!((around.m42 + 20.).abs() <= 1e-9);
    }

    #[test]
    fn a_conjugated_matrix_handles_shear_perspective_and_negative_scale() {
        let matrix = planar([1.5, 0.25, 0.002, -0.5, 2.0, -0.004, 8.0, -12.0, 1.25]);
        close(
            matrix.conjugated([10., -5.], [-2., 4.]),
            [1.49, -0.495, -0.001, 0.24, 2.005, -0.001, -17.2, -39.275, 1.255],
        );
    }
}
