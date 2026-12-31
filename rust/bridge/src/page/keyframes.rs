use super::frame::Writer;
use crate::clock::ParsedCurve;
use loom_runtime::{
    display::{
        frame_plan::{Plan, with_plan},
        layer_tracks::{self, LayerSurface, LayerTrack},
    },
    model::Value,
    session::packet,
    values::Values,
};

pub(crate) fn tracks(data: &[u8], surface: LayerSurface) -> Option<Vec<u8>> {
    let (shown, tracks) = packet::page(data, |input| layer_tracks::tracks(input, surface))??;
    let mut w = Writer(Vec::with_capacity(256));
    w.count(shown)?;
    w.count(tracks.len())?;
    for track in &tracks {
        w.layer_track(track)?;
    }
    Some(w.0)
}

pub(crate) fn frames(data: &[u8]) -> Option<Vec<u8>> {
    packet::page(data, |input| {
        with_plan(input, encode)
    })??
}

fn encode(values: Values<'_>, plan: Plan<'_>) -> Option<Vec<u8>> {
    let mut w = Writer(Vec::with_capacity(256));
    if plan.numeric {
        w.byte(2)?;
        let o = plan.options;
        w.floats(&[o.duration, o.delay])?;
        w.byte(o.autoreverse as u8)?;
        w.frame_timing(o.timing)?;
        w.series(o.times.as_deref().unwrap_or_default())?;
        w.frame_numbers(plan.numbers)?;
        return Some(w.0);
    }
    w.byte(plan.copies.is_some() as u8)?;
    if let Some(c) = plan.copies {
        w.count(c.count)?;
        w.series(&c.spacing)?;
        w.series(&c.counts)?;
        w.series(&c.alpha)?;
        w.count(c.weights.len())?;
        for row in c.weights {
            w.series(&row)?;
        }
        if let Some(color) = c.color {
            w.value(values, color, 0)?;
        } else {
            w.byte(5)?;
            w.string("secondary")?;
        }
    }
    for tracks in [plan.numbers, plan.params] {
        w.frame_numbers(tracks)?;
    }
    for tracks in [plan.colors, plan.lists] {
        w.count(tracks.len())?;
        for (name, items) in tracks {
            w.string(name)?;
            w.frame_items(values, &items)?;
        }
    }
    w.count(plan.texts.len())?;
    for text in plan.texts {
        w.string(&text)?;
    }
    w.count(plan.events.len())?;
    for e in plan.events {
        w.floats(&[e.at])?;
        w.string(e.name)?;
        w.frame_items(values, e.arguments)?;
    }
    w.value(values, plan.restart.unwrap_or(Value::Null), 0)?;
    w.byte(plan.timeline.is_some() as u8)?;
    if let Some((since, t)) = plan.timeline {
        w.floats(&[since, t.from, t.to, t.duration])?;
        w.frame_timing(t.curve)?;
    }
    let o = plan.options;
    w.floats(&[
        o.duration,
        o.repeat_count as f64,
        o.delay,
        o.since.unwrap_or(0.),
        o.offset,
        plan.settle,
    ])?;
    for flag in [
        o.autoreverse,
        o.is_global,
        plan.continuous,
        plan.circular,
        plan.invert,
        plan.sampled,
        o.times.is_some(),
    ] {
        w.byte(flag as u8)?;
    }
    if let Some(times) = o.times {
        w.series(&times)?;
    }
    w.frame_timing(o.timing)?;
    w.count(o.curves.len())?;
    for timing in o.curves {
        w.frame_timing(timing)?;
    }
    w.count(plan.timing.len())?;
    for (name, timing) in plan.timing {
        w.string(name)?;
        w.frame_timing(timing)?;
    }
    Some(w.0)
}

impl Writer {
    fn layer_track(&mut self, track: &LayerTrack) -> Option<()> {
        self.string(track.name)?;
        self.string(track.path)?;
        self.floats(&[track.duration, track.delay, track.offset])?;
        for flag in [
            track.additive,
            track.fills_before,
            track.fills_after,
            track.stays,
            track.repeats,
            track.discrete,
            track.since.is_some(),
            track.whole.is_some(),
        ] {
            self.byte(flag as u8)?;
        }
        self.floats(track.since.as_slice())?;
        self.floats(track.whole.as_ref().map_or(&[], |curve| curve))?;
        self.series(&track.times)?;
        self.count(track.curves.len())?;
        self.floats(track.curves.as_flattened())?;
        self.count(track.width)?;
        self.series(&track.values)
    }

    fn frame_numbers(&mut self, tracks: Vec<(&str, Vec<f64>)>) -> Option<()> {
        self.count(tracks.len())?;
        for (name, numbers) in tracks {
            self.string(name)?;
            self.series(&numbers)?;
        }
        Some(())
    }

    fn frame_items(&mut self, values: Values<'_>, items: &[Value]) -> Option<()> {
        self.count(items.len())?;
        for &item in items {
            self.value(values, item, 0)?;
        }
        Some(())
    }
    fn series(&mut self, items: &[f64]) -> Option<()> {
        self.count(items.len())?;
        self.floats(items)
    }
    fn frame_timing(&mut self, timing: loom_motion::Timing) -> Option<()> {
        let parsed = ParsedCurve::timing(timing);
        self.u32(parsed.kind)?;
        if parsed.kind == 6 {
            self.floats(&parsed.points)?;
        }
        Some(())
    }
}
