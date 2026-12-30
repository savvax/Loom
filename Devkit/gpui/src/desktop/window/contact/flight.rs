use super::{NEXT, SHOWN, follows, stage, step};
use super::super::{GLIDE_GENERATION, LIFT, STEP, now};
use gpui::{Pixels, Point, TouchEvent, TouchPhase, Window, App};
use loom_render::{motion::Edges, presentation::{FlingCurve, Motion}};
use std::{cell::{Cell, RefCell}, time::Instant};

mod samples;

thread_local! {
    pub(in super::super) static INPUT: RefCell<Input> = RefCell::default();
    pub(in super::super) static FLIGHT: Cell<Option<Flight>> = const { Cell::new(None) };
    pub(in super::super) static CATCH: Cell<Option<Catch>> = const { Cell::new(None) };
}

#[derive(Default)]
pub(in super::super) struct Input {
    samples: samples::Samples,
    release: Option<(Flight, stage::Scene, f32)>,
}

#[derive(Clone, Copy)]
pub(in super::super) struct Flight {
    at: Point<Pixels>,
    pub(in super::super) generation: u64,
    position: f64,
    limit: f64,
    motion: Motion,
    curve: FlingCurve,
}

#[derive(Clone, Copy)]
pub(in super::super) struct Catch {
    last: Point<Pixels>,
    vertical: Option<bool>,
}

fn launch(at: Point<Pixels>, speed: f64, dy: f32, time: f64, curve: FlingCurve) -> Option<(Flight, stage::Scene, f32)> {
    if STEP.get().is_none() || LIFT.get().is_none() { return None; }
    let generation = GLIDE_GENERATION.get().wrapping_add(1).max(1);
    let mut shown = NEXT.with_borrow(Option::clone).or_else(|| SHOWN.with_borrow(Option::clone))
        .filter(|s| !s.waits && !s.private_scene && s.private_page.is_none())?;
    let limit = shown.scene.scroll_limit()?;
    let mut position = 0.;
    let band = shown.scene.strip(at, generation, |start| {
        position = start - f64::from(dy);
        let edges = Edges { furthest: limit, length: f64::from(f32::from(shown.viewport.height)), bounces_at_start: false, bounces_at_end: false };
        Motion::fling(time, position, speed, edges, f64::from(shown.scale), curve)
    })?;
    if (curve == FlingCurve::Android && !follows(at, &band)) || position <= 0. || position >= limit || band.motion.target() <= 0. || band.motion.target() >= limit { return None; }
    let motion = band.motion;
    shown.scene.carry(band, time)?;
    Some((Flight { at, generation, position, limit, motion, curve }, shown.scene, dy))
}

pub(in super::super) fn observe(event: &mut TouchEvent) {
    INPUT.with_borrow_mut(|input| input.release = None);
    if event.phase == TouchPhase::Started { super::ROUTE.take(); }
    let speed = INPUT.with_borrow_mut(|input| input.samples.push(event, Instant::now()).zip(input.samples.at));
    let Some(((speed, dy), at)) = speed else { return };
    if let Some(release) = launch(at, speed, dy, now(), FlingCurve::Android) {
        INPUT.with_borrow_mut(|input| input.release = Some(release));
        if CATCH.get().is_none() {
            event.phase = TouchPhase::Cancelled;
        }
    }
}

pub(in super::super) fn pan(event: &gpui::ScrollEvent, cx: &App) -> bool {
    if event.source != gpui::ScrollSource::Touch {
        interrupt();
        return false;
    }
    if event.touch_phase == TouchPhase::Started {
        interrupt();
    } else if FLIGHT.get().is_some() {
        return true;
    }
    if let Some((speed, dy)) = INPUT.with_borrow_mut(|input| input.samples.pan(event, cx.background_executor().now())) {
        let release = launch(event.position, speed, dy, super::frame_time(cx), FlingCurve::Android);
        INPUT.with_borrow_mut(|input| input.release = release);
    }
    false
}

pub(in super::super) fn released(at: Point<Pixels>) -> bool {
    let Some((flight, scene, dy)) = INPUT.with_borrow_mut(|input| input.release.take()).filter(|(flight, ..)| flight.at == at) else { return false };
    if dy != 0. {
        super::input(|h| (h.scroll)(at.x.into(), at.y.into(), 0., dy, true));
    }
    super::super::TRACKPAD_FLING.with_borrow_mut(|fling| fling.stop(false));
    if LIFT.get().is_some_and(|lift| lift(0., flight.motion.sample(now()).velocity)) { return true; }
    present(flight, scene);
    true
}

pub(in super::super) fn trackpad(at: Point<Pixels>, speed: f64, time: f64) -> bool {
    let Some((flight, scene, _)) = launch(at, speed, 0., time, FlingCurve::Loom) else { return false };
    present(flight, scene);
    true
}

pub(in super::super) fn stop_trackpad() -> bool {
    FLIGHT.get().is_some_and(|flight| flight.curve == FlingCurve::Loom) && interrupt()
}

fn present(flight: Flight, scene: stage::Scene) {
    super::frame_log::moving(super::frame_log::Work::Retained);
    GLIDE_GENERATION.set(flight.generation);
    FLIGHT.set(Some(flight));
    let queued = NEXT.with_borrow(Option::is_some);
    let target = if queued { &NEXT } else { &SHOWN };
    target.with_borrow_mut(|slot| {
        if let Some(shown) = slot {
            shown.steps = None;
            shown.scene = scene;
        }
    });
}

pub(in super::super) fn attach(scene: &mut stage::Scene, time: f64) {
    let Some(flight) = FLIGHT.get() else { return };
    if scene.scroll_limit().is_some_and(|limit| limit != flight.limit)
        || scene.indicator_offset().is_some_and(|position| (position - flight.position).abs() > 0.5)
    {
        end(flight);
        return;
    }
    if scene.strip(flight.at, flight.generation, |_| Some(flight.motion))
        .and_then(|band| scene.carry(band, time)).is_none()
    {
        end(flight);
    }
}

fn end(flight: Flight) {
    FLIGHT.take();
    super::frame_log::rested();
    step(flight.at.x.into(), flight.at.y.into(), 0., 0.);
}

fn update(mut flight: Flight, position: f64, finished: bool) {
    FLIGHT.take();
    let dy = (flight.position - position) as f32;
    if dy != 0. && !step(flight.at.x.into(), flight.at.y.into(), 0., dy) { return super::frame_log::rested(); }
    if finished { return end(flight); }
    flight.position = position;
    FLIGHT.set(Some(flight));
}

pub(in super::super) fn restage(time: f64) {
    if let Some(flight) = FLIGHT.get() {
        let sample = flight.motion.sample(time);
        let pending = super::super::PENDING.with_borrow(|p| (p.redraw, p.redraw_alone));
        update(flight, sample.position, sample.finished);
        super::super::PENDING.with_borrow_mut(|p| (p.redraw, p.redraw_alone) = pending);
    }
}

pub(super) fn stationary(at: Point<Pixels>) -> bool {
    FLIGHT.get().is_some_and(|flight| flight.at == at)
}

pub(in super::super) fn presented() {
    let Some(flight) = FLIGHT.get() else { return };
    if let Some(sample) = super::super::scroll_sample(flight.generation).filter(|s| s.finished) {
        update(flight, sample.position, true);
    }
}

pub(in super::super) fn interrupt() -> bool {
    let Some(flight) = FLIGHT.take() else { return false };
    NEXT.with_borrow_mut(|next| { next.take_if(|s| s.scene.scroll_sample(flight.generation).is_some()); });
    let sample = SHOWN.with_borrow_mut(|shown| shown.as_mut()?.scene.stop(flight.generation, now()));
    update(flight, sample.map_or(flight.position, |s| s.position), true);
    true
}

pub(in crate::desktop) fn catch(event: &gpui::TouchDragEvent, window: &mut Window, cx: &mut App) -> bool {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource};
    if event.phase == TouchPhase::Started {
        CATCH.take();
        if !interrupt() { return false; }
        CATCH.set(Some(Catch { last: event.position, vertical: None }));
        window.prevent_default();
    }
    let Some(mut caught) = CATCH.take() else { return false };
    let mut delta = event.position - caught.last;
    if delta != Point::default() {
        if *caught.vertical.get_or_insert_with(|| delta.y.abs() >= delta.x.abs()) {
            delta.x = Pixels::ZERO;
        } else {
            delta.y = Pixels::ZERO;
        }
    }
    if matches!(event.phase, TouchPhase::Started | TouchPhase::Moved) {
        caught.last = event.position;
        CATCH.set(Some(caught));
    }
    super::super::scroll_event(&ScrollEvent {
        position: event.start_position,
        source: ScrollSource::Touch,
        touch_phase: event.phase,
        delta: ScrollDelta::Pixels(delta),
        ..Default::default()
    }, window, cx);
    true
}

#[cfg(all(test, feature = "capture"))]
impl Flight {
    pub(super) fn position_at(self, time: f64) -> f64 { self.motion.sample(time).position }
}
