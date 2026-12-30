use crate::{LoomBridgeAnswer, find, keep, scroll::ControlRect};
use loom_glass::{
    Rect, frame_grid::FrameTimes,
    lens_motion::{self, LensSprings},
    rect_ops,
};
use std::sync::Mutex;

fn rect(frame: ControlRect) -> Rect {
    Rect::new(frame.x, frame.y, frame.width, frame.height)
}

fn frame(r: Rect) -> ControlRect {
    ControlRect { x: r.x, y: r.y, width: r.width, height: r.height }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct Clock {
    origin: f64,
    period: f64,
    window: f64,
    offset: f64,
    present: bool,
    live: bool,
}

impl Clock {
    fn times<'a>(self, known: &'a [f64], links: &'a [f64]) -> Option<FrameTimes<'a>> {
        self.present.then_some(FrameTimes {
            origin: self.origin,
            period: self.period,
            callback_window: self.window,
            start_offset: self.offset,
            known,
            link_times: links,
            live: self.live,
        })
    }
}

pub(crate) fn new(tabs: bool) -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(LensSprings::new(tabs))))
}

pub(crate) fn copy(id: u64) -> LoomBridgeAnswer {
    keep(|_| 0, || {
        let handle = find::<Mutex<LensSprings>>(id)?;
        let model = handle.lock().ok()?;
        Some(Mutex::new(model.clone()))
    })
}

pub(crate) fn with<T: Default>(id: u64, work: impl FnOnce(&mut LensSprings) -> T) -> T {
    let Some(handle) = find::<Mutex<LensSprings>>(id) else {
        return T::default();
    };
    let Ok(mut model) = handle.lock() else {
        return T::default();
    };
    work(&mut model)
}

pub(crate) fn place(id: u64, target: ControlRect, progress: f64) {
    with(id, |s| s.place(rect(target), progress));
}

pub(crate) fn move_to(id: u64, target: ControlRect, progress: f64, receipt: f64) {
    with(id, |s| s.move_to(rect(target), progress, receipt));
}

#[repr(C)]
pub(crate) struct Start {
    receipt: f64,
    timer: f64,
    replaying: bool,
    has_timer: bool,
}

#[derive(Default)]
#[repr(C)]
pub(crate) struct Queue {
    time: f64,
    started: bool,
    pending: bool,
}

pub(crate) fn start(id: u64, event: Start, clock: Clock, known: &[f64]) -> Queue {
    let times = clock.times(known, &[]);
    let timer = || event.has_timer.then_some(event.timer);
    if id == 0 {
        let time = lens_motion::start_on(event.receipt, event.replaying, times, timer);
        return Queue { time: time.unwrap_or_default(), started: time.is_some(), pending: false };
    }
    with(id, |s| {
        let started = s.start_next(event.replaying, times, timer);
        Queue { time: 0.0, started, pending: s.has_queued() }
    })
}

#[derive(Default)]
#[repr(C)]
pub(crate) struct Sample {
    plain: ControlRect,
    shown: ControlRect,
    goal: ControlRect,
    progress: f64,
    optics: f64,
    settled: bool,
}

const FRAME: u32 = 0;
const PROGRESS: u32 = 1;
const OPTICS: u32 = 2;
const FLEX: u32 = 3;
const STILL: u32 = 4;
const SHEET: u32 = 5;
const DESKTOP: u32 = 6;

pub(crate) fn sample(
    id: u64,
    mode: u32,
    time: f64,
    input: ControlRect,
    clock: Clock,
    known: &[f64],
    links: &[f64],
) -> Sample {
    let grid = clock.times(known, links);
    with(id, |s| {
        let mut out = Sample::default();
        match mode {
            FRAME => out.plain = frame(s.frame_on(time, grid)),
            PROGRESS => out.progress = s.progress_on(time, grid),
            OPTICS => out.optics = s.optics_on(time, grid),
            FLEX | STILL | SHEET | DESKTOP => {
                let plain = if mode == FLEX { rect(input) } else { s.frame_on(time, grid) };
                out.plain = frame(plain);
                out.progress = s.progress_on(time, grid);
                if mode != FLEX {
                    out.optics = s.optics_on(time, grid);
                }
                out.shown = out.plain;
                if mode != STILL && s.follows_tabs {
                    let shown = s.flex().apply(plain, time);
                    out.shown = frame(shown);
                    if mode == DESKTOP {
                        s.follow_centers(rect_ops::mid_x(shown), rect_ops::mid_x(s.goal()), out.progress, time, None);
                    } else {
                        out.goal = frame(s.goal());
                    }
                }
                if mode == DESKTOP {
                    out.settled = s.is_settled(time);
                }
            }
            _ => {}
        }
        out
    })
}

