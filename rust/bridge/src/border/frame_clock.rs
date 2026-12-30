mod follow;
mod menu_panel;
mod navigation;
mod roll;
mod swipe;
mod text_path;

use super::{Number, guard, lend, lend_written};
use loom_animation_clock::{
    self as clock, FramePacer, Kind, Preset, RatePreference, ResidualMotion, Timing,
};
use loom_motion::{
    Rect,
    modal::{self, ModalMotion},
};

impl Number for FramePacer {}

#[repr(C)]
#[derive(Default)]
struct RateChoice {
    minimum: f32,
    maximum: f32,
    preferred: f32,
    valid: bool,
}

impl From<Option<RatePreference>> for RateChoice {
    fn from(choice: Option<RatePreference>) -> Self {
        choice.map_or_else(Self::default, |r| Self { minimum: r.minimum, maximum: r.maximum, preferred: r.preferred, valid: true })
    }
}

#[repr(C)]
#[derive(Default)]
struct Schedule {
    choice: RateChoice,
    timer: f64,
    divisor: i64,
    native_rate: f32,
    pace: bool,
}

#[repr(C)]
#[derive(Default)]
struct SpringResponse {
    duration: f64,
    delay: f64,
    stiffness: f64,
    damping: f64,
}

#[repr(C)]
#[derive(Default)]
struct Sample {
    rect: Rect,
    fraction: f64,
}

#[repr(C)]
#[derive(Default)]
struct Playback {
    duration: f64,
    count: usize,
}

control_calls! {
    fn loom_pacer_new() -> FramePacer = FramePacer::default(), FramePacer::default();
    fn loom_pacer_resume(state:*mut FramePacer, now:f64) -> () = (), {
        lend_written(state, 1, |states| {
            if let Some([pacer]) = states { pacer.resume(now) }
        });
    };
    fn loom_pacer_step(state:*mut FramePacer, timestamp:f64, period:f64, end:f64, work:f64, native_period:f64) -> bool = false,
        lend_written(state, 1, |states| {
            let Some([pacer]) = states else { return false };
            pacer.frame(timestamp, period, end, work, native_period)
        });
    fn loom_clock_rate(fast:bool, paced:bool, rate:f32, limit:f32, screen:f32, low_power:bool) -> RateChoice = RateChoice::default(), {
        RatePreference::resolve(fast, paced.then_some(rate), limit, screen, low_power).into()
    };
    fn loom_clock_schedule(screen:f32, cap:f32, threshold:f32, automatic:bool, rate:f64, capped:bool, divisor:i64, fast:bool,
                           intervals:*const f64, count:usize, low_power:bool, scroll:bool) -> Schedule = Schedule::default(), {
        let top = clock::top_rate(cap, screen);
        let fixed = if automatic { None } else { clock::RateMode::Fixed(rate).divisor(f64::from(top)) };
        let limit = lend(intervals, count, |values| clock::FrameClockRegistry::rate_limit(values.unwrap_or_default().iter().copied()));
        let native = scroll && fast && !low_power;
        let requested = clock::FrameClockRegistry::request(fast, limit, screen);
        let divisor = clock::divisor(screen, threshold, fixed, capped, if native { 1 } else { divisor });
        let rate = clock::paced_rate(divisor, top, requested);
        Schedule {
            choice: RatePreference::resolve(fast, rate, limit, screen, low_power).into(),
            timer: clock::desired_timer_rate(fast, screen, limit, rate),
            divisor: if rate.is_some() { divisor } else { 1 },
            native_rate: top,
            pace: clock::should_pace(automatic && !native, screen, threshold, requested, top),
        }
    };
    fn loom_clock_clamp_period(delta:f64) -> f64 = 0., clock::clamped_frame_period(delta);
    fn loom_clock_requested_fps(rate:f64, untrusted:bool) -> f64 = 0., clock::clamped_requested_fps(rate, untrusted);
    fn loom_clock_bench_rate(requested:i64) -> i64 = 1, clock::clamped_bench_rate(requested);
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ResidualShift {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    starts: bool,
    moves: bool,
    changes_height: bool,
    changes_width: bool,
}

impl ResidualShift {
    fn of(motion: ResidualMotion, starts: bool) -> Self {
        Self {
            x: motion.x,
            y: motion.y,
            width: motion.width,
            height: motion.height,
            starts,
            moves: motion.moves(),
            changes_height: motion.changes_height(),
            changes_width: motion.changes_width(),
        }
    }

    fn folded(self, side: u8, first: f64, second: f64, left: f64) -> Self {
        let mut motion = ResidualMotion { x: self.x, y: self.y, width: self.width, height: self.height };
        match side {
            0 => motion.fold_offset((first, second), left),
            1 => motion.fold_height(first, left),
            2 => motion.fold_width(first, left),
            _ => {}
        }
        Self::of(motion, self.starts)
    }
}

control_calls! {
    fn loom_residual_motion(fx:f64, fy:f64, tx:f64, ty:f64, ow:f64, oh:f64, nw:f64, nh:f64) -> ResidualShift = ResidualShift::default(),
        ResidualMotion::new((fx, fy), (tx, ty), (ow, oh), (nw, nh)).map(|motion| ResidualShift::of(motion, true)).unwrap_or_default();
    fn loom_residual_fold(motion:ResidualShift, side:u8, first:f64, second:f64, left:f64) -> ResidualShift = motion,
        motion.folded(side, first, second, left);
    fn loom_residual_elapsed(begin:f64, now:f64) -> f64 = 0., ResidualMotion::elapsed(begin, now);
    fn loom_residual_disturbs(path:*const u8, length:usize) -> bool = false, lend(path, length, ResidualMotion::disturbs);
    fn loom_clock_spring(response:f64, bounce:f64, delay:f64) -> SpringResponse = SpringResponse::default(), {
        let timing = Timing::spring(response, bounce, delay);
        let Kind::Spring { stiffness, damping, .. } = timing.kind else { return SpringResponse::default() };
        SpringResponse { duration: timing.duration, delay: timing.delay, stiffness, damping }
    };
    fn loom_clock_settling(mass:f64, stiffness:f64, damping:f64) -> f64 = 0., Timing::settling(mass, stiffness, damping);
    fn loom_clock_settling_duration(mass:f64, stiffness:f64, damping:f64) -> f64 = 0.,
        Timing::settling_duration(mass, stiffness, damping);
    fn loom_clock_bezier(a:f64, b:f64, c:f64, d:f64, progress:f64) -> f64 = 0., clock::bezier(a, b, c, d, progress);
    fn loom_clock_residual(mass:f64, stiffness:f64, damping:f64, velocity:f64, time:f64) -> f64 = 0.,
        clock::residual_spring(mass, stiffness, damping, velocity, time);
    fn loom_clock_spring_progress(mass:f64, stiffness:f64, damping:f64, span:f64, duration:f64, time:f64) -> f64 = 0.,
        Timing::new(Kind::Spring { mass, stiffness, damping, spring_duration: span }, duration, 0.).progress(time);
    fn loom_clock_preset(preset:u8, duration:f64, time:f64) -> f64 = 0., {
        let kind = match preset {
            0 => Preset::Linear,
            1 => Preset::EaseIn,
            2 => Preset::EaseOut,
            3 => Preset::EaseInOut,
            _ => Preset::Default,
        };
        Timing::new(Kind::Timing(kind), duration, 0.).progress(time)
    };
}

control_calls! {
    fn loom_modal_motion(control:Rect, modal:Rect, opening:bool, start:Rect) -> ModalMotion = ModalMotion::default(),
        ModalMotion::transition(control, modal, opening, Some(start));
    fn loom_modal_sample(motion:ModalMotion, fraction:f64) -> Sample = Sample::default(), {
        let (rect, fraction) = motion.sample(fraction);
        Sample { rect, fraction }
    };
}

use loom_motion::{Point, Size, modal::{Corners, Landing, ModalMorphFrame, ModalMorphPlayer, ModalMorphStyle, Morph, PlayerConfig}};
use std::sync::Mutex;

#[repr(C)]
struct Style {
    radius: f64,
    control_radius: f64,
    border: f64,
    alpha: f64,
    shadow: f64,
    corners: u8,
    has_control: bool,
}

impl From<Style> for ModalMorphStyle {
    fn from(s: Style) -> Self {
        Self {
            corner_radius: s.radius,
            control_corner_radius: s.control_radius,
            control_corners: Corners::mask(s.corners),
            border_width: s.border,
            background_alpha: Some(s.alpha),
            has_control: s.has_control,
            shadow_opacity: s.shadow,
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct Frame {
    fraction: f64,
    rect: Rect,
    radius: f64,
    radii: [f64; 4],
    shadow: f64,
    border: f64,
    background: f64,
    dim: f64,
    control_size: Size,
    control_opacity: f64,
    position: Point,
    content: Size,
    scale: f64,
    opacity: f64,
    offset: Point,
    landed: bool,
    valid: bool,
}

impl From<ModalMorphFrame> for Frame {
    fn from(f: ModalMorphFrame) -> Self {
        let r = f.radii;
        Self {
            fraction: f.fraction,
            rect: f.rect,
            radius: f.radius,
            radii: [r.bottom_left, r.bottom_right, r.top_right, r.top_left],
            shadow: f.shadow_opacity,
            border: f.border_width,
            background: f.background_opacity,
            dim: f.dim_opacity,
            control_size: f.control_size,
            control_opacity: f.control_opacity,
            position: f.content_position,
            content: f.content_size,
            scale: f.content_scale,
            opacity: f.content_opacity,
            offset: f.landing_offset.unwrap_or_default(),
            landed: f.landing_offset.is_some(),
            valid: true,
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct Ending {
    restore: bool,
    show: bool,
    remove: bool,
    outdated: bool,
}

impl From<Option<modal::Finish>> for Ending {
    fn from(finish: Option<modal::Finish>) -> Self {
        finish.map_or_else(Self::default, |f| Self { restore: true, show: f.shows_modal, remove: f.removes_bubble, outdated: false })
    }
}

use modal::presentation;

control_calls! {
    fn loom_modal_presentation(effect:bool,below:bool,redirects:bool,passive:bool,full:bool,sheet:bool) -> presentation::Presentation = Default::default(),
        presentation::presentation(effect, below, redirects, passive, full, sheet);
    fn loom_modal_events(bound:bool,overlay:bool,window:bool,passive:bool,redirects:bool) -> presentation::Events = Default::default(),
        presentation::events(bound, overlay, window, passive, redirects);
    fn loom_modal_visibility(attached:bool,closing:bool,passive:bool,common:bool) -> presentation::Visibility = Default::default(),
        presentation::visibility(attached, closing, passive, common);
    fn loom_modal_source(started:bool,view:bool,region:bool) -> presentation::Source = Default::default(),
        presentation::source(started, view, region);
    fn loom_modal_delays_close(duration:f64) -> bool = false, duration > 0.;
}

use modal::ModalMorphRun;

impl Number for ModalMorphRun {}

control_calls! {
    fn loom_modal_run(opening:bool,lands:bool) -> ModalMorphRun = ModalMorphRun::default(), ModalMorphRun::new(opening, lands);
    fn loom_modal_retarget(run:ModalMorphRun, modal:Rect, now:f64, begin:f64, scale:f64) -> ModalMotion = refused_motion(),
        run.retargeted(modal, modal::springs(true), || modal::elapsed(now, begin, scale)).unwrap_or_else(refused_motion);
    fn loom_modal_run_play(run:*mut ModalMorphRun,motion:ModalMotion,scale:f64) -> Playback = Playback::default(),
        lend_written(run, 1, |runs| runs.and_then(|r| r.first_mut()).map_or_else(Playback::default, |r| {
            let (duration, count) = r.play_segment(motion, scale);
            Playback { duration, count }
        }));
    fn loom_modal_run_finish(run:*mut ModalMorphRun,generation:u64,cancel:bool) -> Ending = Ending::default(), {
        lend_written(run, 1, |runs| {
            let Some(run) = runs.and_then(|r| r.first_mut()) else { return Ending::default() };
            if cancel {
                return run.cancel().into();
            }
            match run.stopped(generation) {
                modal::Stop::Outdated => Ending { outdated: true, ..Ending::default() },
                modal::Stop::Waits => Ending::default(),
                modal::Stop::Finishes => run.finish().into(),
            }
        })
    };
}

fn refused_motion() -> ModalMotion {
    let mut motion = ModalMotion::default();
    motion.duration = -1.;
    motion
}

#[repr(C)]
#[derive(Default)]
struct Tick {
    frame: Frame,
    finish: Ending,
    completed: bool,
}

fn player<T: Default>(id: u64, sample: impl FnOnce(&mut ModalMorphPlayer) -> T) -> T {
    crate::with(id, |p: &Mutex<ModalMorphPlayer>| {
        sample(&mut p.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }).unwrap_or_default()
}

control_calls! {
    fn loom_modal_frame(style:Style, control:Rect, modal:Rect, content_size:Size, anchor:Point, landing:Rect, viewport:Rect, live:bool, center:Point, fraction:f64, sample:Sample) -> Frame = Frame::default(), {
        let landing = live.then(|| Landing::new(landing, viewport));
        let morph = Morph { control, style: style.into(), content_size, anchor, landing };
        morph.sampled_frame(modal, fraction, sample.rect, sample.fraction, |_| center).into()
    };
    fn loom_modal_displayed(bounds:Rect, layer:Size, anchor:Point, a:f64, b:f64, c:f64, d:f64, tx:f64, ty:f64) -> Rect = bounds,
        modal::displayed_bounds(bounds, layer, anchor, [a, b, c, d, tx, ty]);
    fn loom_modal_content(size:Size) -> Size = Size::default(), modal::content_size(size);
    fn loom_modal_player(style:Style, control:Rect, modal:Rect, opening:bool, start:Rect, starting:bool, size:Size, viewport:Rect, live:bool, reduced:bool) -> crate::LoomBridgeAnswer = crate::FAILED_ANSWER, {
        let config = PlayerConfig { opening, control, modal, starting: starting.then_some(start), size, style: style.into(), viewport: live.then_some(viewport), reduced };
        crate::keep(|_| 0, || ModalMorphPlayer::new(config).map(Mutex::new))
    };
    fn loom_modal_redirect(id:u64, modal:Rect, size:Size, now:f64, shadow:f64) -> Frame = Frame::default(), player(id, |p| {
        p.set_shadow_opacity(shadow);
        p.retarget(modal, size, now).map(Frame::from).unwrap_or_default()
    });
    fn loom_modal_advance(id:u64, now:f64, running:bool, shadow:f64) -> Tick = Tick::default(), player(id, |p| {
        p.set_shadow_opacity(shadow);
        if !running {
            return Tick { frame: p.first().map(Frame::from).unwrap_or_default(), ..Tick::default() };
        }
        let Some(tick) = p.advance(now) else { return Tick::default() };
        Tick { frame: tick.frame.into(), finish: tick.finish.into(), completed: tick.completed }
    });
    fn loom_modal_cancel(id:u64) -> Ending = Ending::default(), player(id, |p| Ending::from(p.cancel()));
}

#[derive(Default)]
#[repr(C)]
struct Pixels {
    width: isize,
    height: isize,
}

control_calls! {
    fn loom_modal_screen_rect(rect:Rect,known:bool,height:f64) -> Rect = Rect::ZERO,
        modal::cg_screen_rect(rect, known.then_some(height));
    fn loom_modal_pixels(width:f64,height:f64,scale:f64) -> Pixels = Pixels::default(),
        modal::snapshot_pixel_size(loom_motion::Size { width, height }, scale)
            .map(|(width, height)| Pixels { width: width as isize, height: height as isize }).unwrap_or_default();
    fn loom_modal_blank(pixels:*const u8,count:usize,width:isize,height:isize,stride:isize,threshold:u8) -> bool = false,
        width > 0 && height > 0 && stride > 0 && super::lend(pixels, count, |input| input.is_some_and(|data|
            modal::is_mostly_blank(data, width as usize, height as usize, stride as usize, threshold)));
}

impl Number for clock::Subscriber {}

#[repr(C)]
#[derive(Default)]
struct ClockStep {
    dt: f64,
    due: bool,
}

control_calls! {
    fn loom_clock_subscriber(id:usize, fps:f64, fast:bool, started:bool, time:f64) -> clock::Subscriber = clock::Subscriber::default(),
        clock::Subscriber::new(id, fps, fast, started.then_some(time));
    fn loom_clock_reset(mut_state:clock::Subscriber,started:bool,time:f64) -> clock::Subscriber = mut_state, {
        let mut state = mut_state;
        state.set_last(started.then_some(time));
        state
    };
    fn loom_clock_pause(mut_state:clock::Subscriber,seconds:f64) -> clock::Subscriber = mut_state, {
        let mut state = mut_state;
        state.pause(seconds);
        state
    };
    fn loom_clock_next(state:clock::Subscriber, now:f64) -> f64 = now, state.next_tick(now);
    fn loom_clock_notify(state:*mut clock::Subscriber, now:f64) -> ClockStep = ClockStep::default(), {
        let mut result = ClockStep::default();
        lend_written(state, 1, |states| {
            if let Some([subscriber]) = states
                && let Some(due) = subscriber.notify(now)
            {
                result = ClockStep { dt: due.dt, due: true };
            }
        });
        result
    };
}

mod painting;

#[cfg(test)]
mod modal_policy;

#[cfg(test)]
#[test]
fn display_schedule_agrees_with_the_rate_policy() {
    use clock::{FrameClockRegistry, RateMode};
    for screen in [48., 60., 80., 90., 120., 144.] {
        for mode in [RateMode::Auto, RateMode::Native, RateMode::Fixed(40.), RateMode::Fixed(1e-320)] {
            let rate = match mode {
                RateMode::Auto => 0.,
                RateMode::Native => 120.,
                RateMode::Fixed(hz) => hz,
            };
            for flags in 0..16 {
                let (fast, low, scroll, capped) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0, flags & 8 != 0);
                for intervals in [&[][..], &[0.], &[1. / 30., 1. / 90.]] {
                    let plan = loom_clock_schedule(screen, 120., 80., mode == RateMode::Auto, rate, capped, 3, fast,
                                                   intervals.as_ptr(), intervals.len(), low, scroll);
                    let top = clock::top_rate(120., screen);
                    let fixed = mode.divisor(f64::from(top));
                    let limit = FrameClockRegistry::rate_limit(intervals.iter().copied());
                    let requested = FrameClockRegistry::request(fast, limit, screen);
                    let native = scroll && fast && !low;
                    let divisor = clock::divisor(screen, 80., fixed, capped, if native { 1 } else { 3 });
                    let pace = clock::paced_rate(divisor, top, requested);
                    let choice = RatePreference::resolve(fast, pace, limit, screen, low);
                    assert_eq!(plan.native_rate, top);
                    assert_eq!(plan.divisor, if pace.is_some() { divisor } else { 1 });
                    assert_eq!(plan.pace, clock::should_pace(fixed.is_none() && !native, screen, 80., requested, top));
                    assert_eq!(plan.timer, clock::desired_timer_rate(fast, screen, limit, pace));
                    assert_eq!(plan.choice.valid, choice.is_some());
                    if let Some(r) = choice {
                        assert_eq!((plan.choice.minimum, plan.choice.maximum, plan.choice.preferred), (r.minimum, r.maximum, r.preferred));
                    }
                }
            }
        }
    }
}
