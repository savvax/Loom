use loom_game::{Frame, MAX_HOLD, MIN_HOLD, SpriteAnimator, SpriteClip, SpriteEvent, SpriteSheet};

fn event(frame: i32, name: &str) -> SpriteEvent {
    SpriteEvent { frame, name: name.into() }
}

fn sheet() -> SpriteSheet {
    let once = |name, frames| SpriteClip { repeats: false, ..SpriteClip::new(name, frames, 10.0) };
    let clips = vec![
        SpriteClip::new("idle", &[0, 1], 2.0),
        SpriteClip { events: vec![event(1, "step"), event(3, "step")], ..SpriteClip::new("run", &[4, 5, 6, 7], 10.0) },
        SpriteClip { next: Some("idle".into()), ..once("land", &[8, 9]) },
        once("die", &[10, 11]),
    ];
    SpriteSheet::new("hero", [16, 16], 4, clips).with_gaps(1, 2)
}

fn walk(clip: SpriteClip) -> SpriteSheet {
    SpriteSheet::new("walk", [8, 8], 6, vec![clip])
}

fn held(repeats: bool, next: Option<&str>, events: Vec<SpriteEvent>) -> SpriteSheet {
    let walk = SpriteClip::new("walk", &[0, 1, 2], 10.0).with_holds(&[0.125, 0.5, 0.25]);
    let walk = SpriteClip { repeats, next: next.map(String::from), events, ..walk };
    SpriteSheet::new("walk", [8, 8], 3, vec![walk, SpriteClip::new("idle", &[2], 4.0)])
}

#[derive(Default)]
struct Heard {
    events: Vec<String>,
    ends: Vec<i64>,
}

fn advance(animator: &mut SpriteAnimator, dt: f64, sheet: &SpriteSheet, heard: &mut Heard) -> bool {
    let Heard { events, ends } = heard;
    animator.advance(dt, sheet, |_, name| events.push(name.into()), |clip| ends.push(clip))
}

fn quiet(animator: &mut SpriteAnimator, dt: f64, sheet: &SpriteSheet) -> bool {
    advance(animator, dt, sheet, &mut Heard::default())
}

fn near(a: f64, b: f64, accuracy: f64) -> bool {
    (a - b).abs() <= accuracy
}

#[test]
fn several_loops_end_exactly_on_a_frame() {
    let sheet = sheet();
    let (mut run, mut heard) = (SpriteAnimator::new(1), Heard::default());
    advance(&mut run, 1.4, &sheet, &mut heard);
    assert_eq!((run.frame(&sheet), run.time()), (6, 0.0));
    assert_eq!(heard.events, ["step"; 7]);
    let mut land = SpriteAnimator::new(2);
    quiet(&mut land, 0.75, &sheet);
    assert_eq!((land.clip(), land.index()), (0, 1));
    assert!(near(land.time(), 0.05, 1e-12));
}

#[test]
fn a_paused_sprite_keeps_its_frame_and_says_nothing() {
    let clip = SpriteClip { events: vec![event(1, "step")], ..SpriteClip::new("walk", &[4, 5], 10.0) };
    let sheet = walk(clip);
    for speed in [0.0, -1.0] {
        let mut animator = SpriteAnimator::default();
        animator.seek(0.1_f64.next_down(), &sheet);
        animator.speed = speed;
        let (frozen, mut heard) = (animator.clone(), Heard::default());
        assert!(!advance(&mut animator, 1.0 / 60.0, &sheet, &mut heard));
        assert_eq!(animator, frozen);
        assert!(heard.events.is_empty());
        animator.speed = 1.0;
        assert!(advance(&mut animator, 1.0 / 60.0, &sheet, &mut heard));
        assert_eq!(animator.frame(&sheet), 5);
        assert_eq!(heard.events, ["step"]);
    }
}

#[test]
fn a_paused_sprite_keeps_its_backlog() {
    let clip = SpriteClip { events: vec![event(1, "step")], ..SpriteClip::new("fast", &[4, 5, 6], 240.0) };
    let sheet = walk(clip);
    let mut animator = SpriteAnimator::default();
    quiet(&mut animator, 3.0, &sheet);
    assert!(animator.time() > 1.0 / 240.0);
    animator.speed = 0.0;
    let (frozen, mut heard) = (animator.clone(), Heard::default());
    assert!(!advance(&mut animator, 1.0 / 60.0, &sheet, &mut heard));
    assert_eq!(animator, frozen);
    assert!(heard.events.is_empty());
}

#[test]
fn seeking_the_end_of_a_clip_matches_its_playback_boundary() {
    let end = 29.0 / 25.0;
    for repeats in [false, true] {
        let frames: Vec<i32> = (0..29).collect();
        let clip = SpriteClip { repeats, ..SpriteClip::new("walk", &frames, 25.0) };
        let sheet = SpriteSheet::new("walk", [8, 8], 29, vec![clip]);
        let mut player = SpriteAnimator::default();
        player.seek((5.0_f64 / 25.0).next_down(), &sheet);
        assert_eq!(player.frame(&sheet), 4);
        assert!(player.time() > 0.0 && player.time() < 1.0 / 25.0);
        player.seek(f64::next_down(end), &sheet);
        assert_eq!(player.frame(&sheet), 28);
        assert!(!player.finished());
        player.seek(end, &sheet);
        assert_eq!(player.frame(&sheet), if repeats { 0 } else { 28 });
        assert_eq!(player.finished(), !repeats);
        assert_eq!(player.time(), 0.0);
    }
}

#[test]
fn advance_and_seek_agree_on_a_frame_boundary() {
    let sheet = sheet();
    let (mut run, mut reference, mut heard) = (SpriteAnimator::new(1), SpriteAnimator::new(1), Heard::default());
    reference.seek(0.3, &sheet);
    advance(&mut run, 0.3, &sheet, &mut heard);
    assert_eq!(run.frame(&sheet), reference.frame(&sheet));
    assert_eq!(heard.events, ["step", "step"]);
    quiet(&mut run, 0.09999, &sheet);
    assert_eq!(run.frame(&sheet), 7);
}

#[test]
fn seek_keeps_the_frame_for_its_full_time() {
    let sheet = sheet();
    let mut run = SpriteAnimator::new(1);
    run.seek(0.3, &sheet);
    assert_eq!(run.frame(&sheet), 7);
    quiet(&mut run, 0.05, &sheet);
    assert_eq!(run.frame(&sheet), 7);
    let (mut land, mut heard) = (SpriteAnimator::new(2), Heard::default());
    land.seek(0.15, &sheet);
    assert!(!land.finished());
    advance(&mut land, 0.06, &sheet, &mut heard);
    assert_eq!((heard.ends, land.clip()), (vec![2], 0));
    let mut die = SpriteAnimator::new(3);
    die.seek(0.2, &sheet);
    assert_eq!((die.finished(), die.frame(&sheet)), (true, 11));
}

#[test]
fn clips_events_and_switching() {
    let sheet = sheet();
    assert_eq!(sheet.source_rect(5), Frame { x: 19, y: 19, width: 16, height: 16 });
    let (mut animator, mut heard) = (SpriteAnimator::default(), Heard::default());
    animator.play(1, false);
    assert_eq!(animator.frame(&sheet), 4);
    (0..40).for_each(|_| _ = advance(&mut animator, 1.0 / 120.0, &sheet, &mut heard));
    assert_eq!(animator.frame(&sheet), 7);
    assert_eq!(heard.events, ["step", "step"]);
    advance(&mut animator, 0.1, &sheet, &mut heard);
    assert_eq!(animator.frame(&sheet), 4);
    animator.play(2, false);
    advance(&mut animator, 0.25, &sheet, &mut heard);
    assert_eq!((&heard.ends, animator.clip()), (&vec![2], 0));
    animator.play(3, false);
    advance(&mut animator, 1.0, &sheet, &mut heard);
    assert_eq!((animator.finished(), animator.frame(&sheet)), (true, 11));
    assert!(!quiet(&mut animator, 1.0, &sheet));
    animator.play(3, false);
    assert!(animator.finished());
    animator.play(3, true);
    assert!(!animator.finished());
    let mut fast = SpriteAnimator::new(1);
    fast.speed = 2.0;
    quiet(&mut fast, 0.1, &sheet);
    assert_eq!(fast.frame(&sheet), 6);
    fast.seek(0.35, &sheet);
    assert_eq!(fast.frame(&sheet), 7);
    let (mut at60, mut at120) = (SpriteAnimator::new(1), SpriteAnimator::new(1));
    (0..61).for_each(|_| _ = quiet(&mut at60, 1.0 / 60.0, &sheet));
    (0..122).for_each(|_| _ = quiet(&mut at120, 1.0 / 120.0, &sheet));
    assert_eq!(at60.frame(&sheet), at120.frame(&sheet));
}

#[test]
fn small_steps_bring_the_same_event() {
    let sheet = walk(SpriteClip { events: vec![event(1, "step")], ..SpriteClip::new("walk", &[4, 5], 10.0) });
    let (mut split, mut single, mut heard) = (SpriteAnimator::default(), SpriteAnimator::default(), Heard::default());
    (0..6).for_each(|_| _ = advance(&mut split, 1.0 / 60.0, &sheet, &mut heard));
    quiet(&mut single, 0.1, &sheet);
    assert_eq!(split, single);
    assert_eq!((split.frame(&sheet), split.time()), (5, 0.0));
    assert_eq!(heard.events, ["step"]);
}

#[test]
fn frames_and_events_at_common_display_rates() {
    for (fps, hz) in [(5, 90), (25, 120), (30, 144)] {
        let clip = SpriteClip::new("walk", &[4, 5, 6], fps as f32);
        let sheet = walk(SpriteClip { events: vec![event(1, "step")], ..clip });
        let mut animator = SpriteAnimator::default();
        for tick in 1..=2 * hz {
            let mut heard = Heard::default();
            advance(&mut animator, 1.0 / f64::from(hz), &sheet, &mut heard);
            let (frame, previous) = (tick * fps / hz, (tick - 1) * fps / hz);
            assert_eq!(animator.frame(&sheet), 4 + frame % 3, "{fps} fps at {hz} Hz, tick {tick}");
            assert_eq!(heard.events.len(), usize::from(frame != previous && frame % 3 == 1));
        }
    }
}

#[test]
fn a_new_rate_and_seeking_start_a_new_clock() {
    let mut sheet = walk(SpriteClip::new("walk", &[0, 1, 2], 5.0));
    let (mut animator, mut reference) = (SpriteAnimator::default(), SpriteAnimator::default());
    quiet(&mut animator, 0.25, &sheet);
    reference.seek(0.25, &sheet);
    assert_eq!(animator, reference);
    sheet.clips[0].fps = 10.0;
    for (dt, index) in [(0.04, 1), (0.02, 2)] {
        quiet(&mut animator, dt, &sheet);
        assert_eq!(animator.index(), index);
    }
    animator.seek(0.0, &sheet);
    quiet(&mut animator, 0.09999, &sheet);
    assert_eq!(animator.index(), 0);
    animator.play(0, true);
    for (dt, index) in [(0.09999, 0), (0.00002, 1)] {
        quiet(&mut animator, dt, &sheet);
        assert_eq!(animator.index(), index);
    }
}

#[test]
fn a_single_run_ends_only_at_the_boundary() {
    let sheet = walk(SpriteClip { repeats: false, ..SpriteClip::new("flash", &[0], 10.0) });
    let (mut animator, mut heard) = (SpriteAnimator::default(), Heard::default());
    (0..5).for_each(|_| _ = advance(&mut animator, 1.0 / 60.0, &sheet, &mut heard));
    assert!(!animator.finished() && heard.ends.is_empty());
    advance(&mut animator, 1.0 / 60.0, &sheet, &mut heard);
    assert!(animator.finished());
    assert_eq!(heard.ends, [0]);
}

#[test]
fn each_frame_keeps_its_own_hold() {
    let sheet = held(true, None, vec![]);
    let mut animator = SpriteAnimator::default();
    for tick in 1..=16 {
        quiet(&mut animator, 0.0625, &sheet);
        let entered = match tick {
            2 | 16 => 1,
            10 => 2,
            14 => 0,
            _ => continue,
        };
        assert_eq!(animator.index(), entered, "tick {tick}");
        assert!(near(animator.time(), 0.0, 1e-15), "tick {tick}");
    }
    let mut probe = SpriteAnimator::default();
    for (dt, index, time) in [(0.0625, 0, 0.0625), (0.0625, 1, 0.0), (0.25, 1, 0.25)] {
        quiet(&mut probe, dt, &sheet);
        assert_eq!(probe.index(), index);
        assert!(near(probe.time(), time, 1e-15));
    }
}

#[test]
fn holds_in_small_steps_match_one_big_step() {
    let sheet = held(true, None, vec![]);
    let (mut split, mut single) = (SpriteAnimator::default(), SpriteAnimator::default());
    (0..14).for_each(|_| _ = quiet(&mut split, 0.0625, &sheet));
    quiet(&mut single, 0.875, &sheet);
    assert_eq!(split, single);
    assert_eq!((split.index(), split.time()), (0, 0.0));
    let (mut ragged, mut reference) = (SpriteAnimator::default(), SpriteAnimator::default());
    (0..60).for_each(|_| _ = quiet(&mut ragged, 1.0 / 60.0, &sheet));
    quiet(&mut reference, 1.0, &sheet);
    assert_eq!(ragged.index(), reference.index());
    assert!(near(ragged.time(), reference.time(), 1e-12));
}

#[test]
fn holds_bring_events_and_the_next_clip() {
    let sheet = held(false, Some("idle"), vec![event(1, "step"), event(2, "land")]);
    let (mut animator, mut heard) = (SpriteAnimator::default(), Heard::default());
    (0..7).for_each(|_| _ = advance(&mut animator, 0.0625, &sheet, &mut heard));
    assert_eq!(heard.events, ["step"]);
    assert!(heard.ends.is_empty());
    (0..7).for_each(|_| _ = advance(&mut animator, 0.0625, &sheet, &mut heard));
    assert_eq!(heard.events, ["step", "land"]);
    assert_eq!(heard.ends, [0]);
    assert_eq!((animator.clip(), animator.index(), animator.time()), (1, 0, 0.0));
    assert!(!animator.finished());
}

#[test]
fn seek_uses_the_hold_of_every_frame() {
    let mut animator = SpriteAnimator::default();
    let looped = [(0.0625, 0, 0.0625), (0.125, 1, 0.0), (0.625, 2, 0.0), (0.875, 0, 0.0), (1.0625, 1, 0.0625)];
    let single = [(0.8125, 2, 0.1875), (0.875, 2, 0.0)];
    for (repeats, places) in [(true, &looped[..]), (false, &single)] {
        let sheet = held(repeats, None, vec![]);
        for &(seconds, index, time) in places {
            animator.seek(seconds, &sheet);
            assert_eq!(animator.index(), index, "{seconds} s");
            assert!(near(animator.time(), time, 1e-15), "{seconds} s");
            assert_eq!(animator.finished(), !repeats && seconds == 0.875);
        }
    }
}

#[test]
fn seek_and_playback_agree_with_holds() {
    let sheet = held(true, None, vec![]);
    for seconds in [0.0, 0.0625, 0.125, 0.5, 0.625, 0.8125, 0.875, 1.0625] {
        let (mut played, mut sought) = (SpriteAnimator::default(), SpriteAnimator::default());
        quiet(&mut played, seconds, &sheet);
        sought.seek(seconds, &sheet);
        assert_eq!(played.index(), sought.index(), "{seconds} s");
        assert!(near(played.time(), sought.time(), 1e-12), "{seconds} s");
    }
}

#[test]
fn holds_that_do_not_fit_fall_back_to_the_rate() {
    let holds = |frames: &[i32], holds: &[f64]| SpriteClip::new("a", frames, 8.0).with_holds(holds).holds.to_vec();
    assert!(holds(&[0, 1, 2], &[0.1, 0.2]).is_empty());
    for broken in [[0.1, 0.0], [-0.1, 0.2], [f64::NAN, 0.2]] {
        assert!(holds(&[0, 1], &broken).is_empty());
    }
    assert_eq!(holds(&[0], &[0.00001]), [MIN_HOLD]);
    assert_eq!(holds(&[0], &[10000.0]), [MAX_HOLD]);
    assert!(!SpriteClip::new("a", &[0], 0.0).is_animated());
    assert!(SpriteClip::new("a", &[0], 0.0).with_holds(&[0.5]).is_animated());
    let sheet = walk(SpriteClip::new("a", &[0, 1], 8.0).with_holds(&[0.1]));
    let mut animator = SpriteAnimator::default();
    quiet(&mut animator, 0.125, &sheet);
    assert_eq!(animator.index(), 1);
    assert!(near(animator.time(), 0.0, 1e-15));
}

#[test]
fn numbers_at_the_limits() {
    let sides = [i64::MIN, -1, 0, 1, i64::MAX];
    for (width, columns) in sides.into_iter().flat_map(|width| sides.map(|columns| (width, columns))) {
        let sheet = SpriteSheet::new("s", [width, width], columns, sheet().clips).with_gaps(columns, width);
        let frame = sheet.source_rect(i32::MAX);
        assert!(frame.width >= 0 && frame.height >= 0);
        for clip in [i64::MIN, -1, 1, 9, i64::MAX] {
            let mut animator = SpriteAnimator::new(clip);
            for seconds in [f64::NAN, f64::INFINITY, -1.0, 1e300, 1e-300] {
                animator.seek(seconds, &sheet);
                quiet(&mut animator, seconds, &sheet);
                animator.frame(&sheet);
            }
        }
    }
}
