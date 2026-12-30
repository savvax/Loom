use crate::border::{Number, guard, lend, lend_written, overlaps};
use loom_motion::follow::{followed_turn, followed_turn_size};

impl Number for [f64; 4] {}

control_calls! {
    fn loom_follow_turn(stops:*const f64,count:usize,times:*const f64,keys:usize,rest:f64,curves:*const [f64;4],segments:usize,angles:*mut f64,moments:*mut f64,length:usize) -> usize = 0, {
        if length == 0 {
            return lend(stops, count, |stops| lend(curves, segments, |curves| {
                let curves = if segments == 0 { &[] } else { curves? };
                Some(followed_turn_size(stops?, curves))
            })).unwrap_or_default();
        }
        let overlaps_input = |output| overlaps(stops, count, output, length)
            || overlaps(times, keys, output, length) || overlaps(curves, segments, output, length);
        if overlaps(angles, length, moments, length) || overlaps_input(angles) || overlaps_input(moments) { return 0 }
        lend(stops, count, |stops| lend(times, keys, |times| lend(curves, segments, |curves| {
            let curves = if segments == 0 { &[] } else { curves? };
            let times = if keys == 0 { None } else { Some(times?) };
            let samples = followed_turn(stops?, times, rest, curves)?;
            lend_written(angles, length, |angles| lend_written(moments, length, |moments| {
                let mut out = angles?.iter_mut().zip(moments?);
                for (angle, time) in samples {
                    let (a, t) = out.next()?;
                    *a = angle;
                    *t = time;
                }
                out.next().is_none().then_some(length)
            }))
        }))).unwrap_or_default()
    };
}

#[test]
fn follow_turn_uses_the_shared_sample_count_and_only_distinct_outputs() {
    let stops = [0., 0.1, 0.1, 0.];
    let curves = [[0.42, 0., 0.58, 1.]];
    let fill_of = |count, a, t, n| {
        loom_follow_turn(
            stops.as_ptr(),
            count,
            std::ptr::null(),
            0,
            0.2,
            curves.as_ptr(),
            curves.len(),
            a,
            t,
            n,
        )
    };
    let fill = |a, t, n| fill_of(stops.len(), a, t, n);
    let size = fill(std::ptr::null_mut(), std::ptr::null_mut(), 0);
    assert_eq!(size, 18);
    let (mut angles, mut moments) = (vec![0.; size], vec![0.; size]);
    assert_eq!(fill(angles.as_mut_ptr(), angles.as_mut_ptr(), size), 0);
    assert_eq!(fill(angles.as_mut_ptr(), moments.as_mut_ptr(), size - 1), 0);
    assert_eq!(fill(angles.as_mut_ptr(), moments.as_mut_ptr(), size), size);
    assert_eq!(
        angles.into_iter().zip(moments).collect::<Vec<_>>(),
        followed_turn(&stops, None, 0.2, &curves)
            .unwrap()
            .collect::<Vec<_>>()
    );
    assert_eq!(
        fill_of(1, std::ptr::null_mut(), std::ptr::null_mut(), 0),
        0
    );
}
