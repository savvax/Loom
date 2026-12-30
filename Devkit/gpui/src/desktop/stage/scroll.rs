use super::{PAINTED, Scene, Shape, part::TimedQuad, text};
use gpui::{App, Bounds, ContentMask, CornerCurve, Pixels, Point, Window, point, px};
use loom_render::presentation::{Motion, Sample};
use std::{ops::{Range, RangeInclusive}, sync::Arc};

#[derive(Clone)]
pub(super) struct Strip {
    pub items: Range<usize>,
    pub viewport: Bounds<Pixels>,
    pub above: f64,
    pub below: f64,
    clips: Vec<(usize, Bounds<Pixels>)>,
}

impl super::Stage {
    pub(super) fn begin_strip(&mut self, top: f64, bottom: f64) -> Option<Strip> {
        let viewport = *self.clips.last()?;
        let above = f64::from(f32::from(viewport.top())) - top;
        let below = bottom - f64::from(f32::from(viewport.bottom()));
        if self.preparing.is_some() || self.is_layered() || above < 0. || below < 0. { return None; }
        let mut full = viewport;
        full.origin.y = px(top as f32);
        full.size.height = px((bottom - top) as f32);
        self.preparing = Some((viewport, full));
        Some(Strip { items: self.frame.items.len()..0, viewport, above, below, clips: Vec::new() })
    }

    pub(super) fn end_strip(&mut self, mut strip: Strip) {
        self.preparing = None;
        strip.items.end = self.frame.items.len();
        if strip.items.is_empty() { return; }
        for (index, item) in self.frame.items[strip.items.clone()].iter_mut().enumerate() {
            if !item.clip.is_contained_within(&strip.viewport) {
                strip.clips.push((index, item.clip));
                item.clip = item.clip.intersect(&strip.viewport);
                if let Shape::Group(_, bounds) = &mut item.shape { *bounds = item.clip; }
            }
        }
        self.frame.strip = Some(strip);
    }
}

impl Strip {
    pub(super) fn placed(&self, first: usize, by: Point<Pixels>) -> Self {
        let mut placed = self.clone();
        placed.viewport = self.viewport + by;
        placed.items = first + self.items.start..first + self.items.end;
        for (_, clip) in &mut placed.clips { *clip = *clip + by; }
        placed
    }
}

pub struct ScrollBand {
    pub generation: u64,
    pub items: Range<usize>,
    pub viewport: Bounds<Pixels>,
    pub prepared: RangeInclusive<f64>,
    pub origin: f64,
    pub motion: Motion,
}

#[derive(Clone)]
pub(super) struct Scroll {
    pub band: Arc<ScrollBand>,
    pub sample: Sample,
    thumb: Option<Arc<TimedQuad>>,
    held: Option<(f64, f64)>,
}

impl Scroll {
    pub(super) fn range(&self) -> Range<usize> {
        self.band.items.start..self.band.items.end + usize::from(self.thumb.is_some())
    }

    pub(super) fn advance(&mut self, time: f64) -> Option<()> {
        if self.held.is_some() { return Some(()); }
        let sample = self.band.motion.sample(time);
        if !self.band.prepared.contains(&sample.position) { return None; }
        self.sample = sample;
        Some(())
    }

    fn elapsed(&self, time: f64) -> f64 {
        time - self.held.map_or_else(|| self.band.motion.end_time(), |(at, _)| at)
    }
}

pub(super) fn moves(item: &super::Item) -> bool {
    matches!(item.shape, Shape::Quad(..) | Shape::Image(_) | Shape::Row(..)
        | Shape::Group(..) | Shape::Path(..) | Shape::Blend(..) | Shape::Turned(..) | Shape::Specks(..)
        | Shape::Shadow(..) | Shape::Text(_, _, _, _, 1., false, ..))
}

impl Scene {
    fn indicator(&self) -> Option<&super::part::Part> {
        let mut parts = self.visible_parts().filter(|p| p.scroll_offset().is_some());
        let part = parts.next()?;
        parts.next().is_none().then_some(part)
    }

    #[cfg(all(test, feature = "capture"))]
    pub(in crate::desktop) fn shares_strip(&self, other: &Self) -> bool {
        self.scroll.as_ref().zip(other.scroll.as_ref()).is_some_and(|(a, b)| Arc::ptr_eq(&a.band, &b.band))
    }

    pub(in crate::desktop) fn shift_by(&mut self, at: Point<Pixels>, time: f64, dy: f64) -> Option<()> {
        let scroll = self.scroll.as_mut().filter(|s| s.held.is_some() && s.band.viewport.contains(&at))?;
        let position = scroll.sample.position - dy;
        if !scroll.band.prepared.contains(&position) { return None; }
        scroll.sample.position = position;
        scroll.held = Some((time, -dy));
        self.time = time;
        Some(())
    }

    pub(in crate::desktop) fn hold(&mut self, band: ScrollBand, time: f64) -> Option<()> {
        self.release(band)?;
        let scroll = self.scroll.as_mut()?;
        scroll.held = Some((time, scroll.sample.position - scroll.band.origin));
        self.time = time;
        Some(())
    }

    pub(in crate::desktop) fn indicator_offset(&self) -> Option<f64> {
        if let Some(scroll) = &self.scroll { return Some(scroll.sample.position); }
        self.indicator()?.scroll_offset()
    }

    pub(in crate::desktop) fn strip(&self, at: Point<Pixels>, generation: u64, launch: impl FnOnce(f64) -> Option<Motion>) -> Option<ScrollBand> {
        if let Some(scroll) = &self.scroll {
            let old = &scroll.band;
            if !old.viewport.contains(&at) || scroll.thumb.is_none() { return None; }
            return Some(ScrollBand {
                generation, items: old.items.clone(), viewport: old.viewport, prepared: old.prepared.clone(),
                origin: old.origin, motion: launch(scroll.sample.position)?,
            });
        }
        let part = self.indicator()?;
        self.rows(at, generation, part.items.start, part.scroll_offset()?, launch)
    }

    #[cfg(feature = "desktop")]
    pub(in crate::desktop) fn start_wheel(&self, at: Point<Pixels>, time: f64, dy: f64) -> Option<ScrollBand> {
        if self.parts.iter().any(|part| !part.is_loop()) || self.scroll.is_some() { return None; }
        let end = self.items().iter().rposition(|item| matches!(item.shape, Shape::Row(..)) && item.clip.contains(&at))?;
        let (handle, point, _, false) = self.target(at)? else { return None };
        let (offset, frame) = loom_bridge::window_scroll(handle, point, dy)?;
        let viewport = super::rect(f32::from(at.x) + (frame.x - point.x) as f32, f32::from(at.y) + (frame.y - point.y) as f32,
            frame.width as f32, frame.height as f32);
        if viewport != self.items()[end].clip { return None; }
        self.rows(at, 0, end + 1, offset, |y| Motion::hold(time, y - dy))
    }

    fn rows(&self, at: Point<Pixels>, generation: u64, end: usize, origin: f64, launch: impl FnOnce(f64) -> Option<Motion>) -> Option<ScrollBand> {
        if let Some(strip) = self.frame.as_ref()?.strip.as_ref().filter(|s| s.items.end == end && s.viewport.contains(&at)) {
            let prepared = (origin - strip.above).max(0.)..=origin + strip.below;
            return Some(ScrollBand {
                generation, items: strip.items.clone(), viewport: strip.viewport, prepared, origin, motion: launch(origin)?,
            });
        }
        let items = self.items().get(..end)?;
        let viewport = items.last()?.clip;
        if !viewport.contains(&at) { return None; }
        let mut span = None::<Bounds<Pixels>>;
        let mut first = end;
        for item in items.iter().rev() {
            let Shape::Row(row, by) = &item.shape else { break };
            if item.clip != viewport { break; }
            let Some(area) = row.extent(*by, viewport) else { break };
            if span.is_some_and(|next| (f32::from(next.top()) - f32::from(area.bottom())).abs() > 1. / 1024.) { break; }
            span = Some(span.map_or(area, |next| next.union(&area)));
            first -= 1;
        }
        let all = span?;
        if !viewport.is_contained_within(&all) || end - first < 2 { return None; }
        let above = f64::from(f32::from(viewport.top() - all.top()));
        let below = f64::from(f32::from(all.bottom() - viewport.bottom()));
        let prepared = (origin - above).max(0.)..=origin + below;
        Some(ScrollBand { generation, items: first..end, viewport, prepared, origin, motion: launch(origin)? })
    }

    pub(in crate::desktop) fn release(&mut self, band: ScrollBand) -> Option<()> {
        if !band.prepared.contains(&band.motion.target()) { return None; }
        self.carry(band, self.time)
    }

    pub(in crate::desktop) fn stop(&mut self, generation: u64, time: f64) -> Option<Sample> {
        let scroll = self.scroll.as_mut().filter(|s| s.band.generation == generation)?;
        scroll.sample.velocity = 0.;
        scroll.sample.finished = true;
        scroll.held = Some((time, 0.));
        Some(scroll.sample)
    }

    pub(in crate::desktop) fn refill_at(&self, generation: u64, interval: f64) -> Option<f64> {
        let scroll = self.scroll.as_ref().filter(|s| s.band.generation == generation)?;
        let band = &scroll.band;
        let y = scroll.sample.position;
        let stride = if let Some((_, stride)) = scroll.held {
            if stride == 0. { return None; }
            stride * 2.
        } else {
            if scroll.sample.finished || band.prepared.contains(&band.motion.target()) || y == band.origin { return None; }
            scroll.sample.velocity * interval * 2.
        };
        let Some(thumb) = &scroll.thumb else { return Some(self.time) };
        let left = if stride > 0. {
            let end = *band.prepared.end();
            if end >= thumb.scroll_limit()? { return None; }
            end - y
        } else {
            let start = *band.prepared.start();
            if start <= 0. { return None; }
            y - start
        };
        (left <= stride.abs().max(64.)).then_some(self.time)
    }

    pub(in crate::desktop) fn scroll_limit(&self) -> Option<f64> {
        if let Some(scroll) = &self.scroll { return scroll.thumb.as_ref()?.scroll_limit(); }
        self.indicator()?.scroll_limit()
    }

    pub(in crate::desktop) fn carry(&mut self, band: ScrollBand, time: f64) -> Option<()> {
        let items = self.items().get(band.items.clone())?;
        if items.is_empty() || band.viewport.is_empty() || band.items.start < self.hidden()
            || !self.arcs().is_empty() || !self.cycles_in(&band.items).is_empty()
            || !band.prepared.contains(&band.origin)
            || !band.origin.is_finite() || !items.iter().all(moves)
            || !self.parts.iter().all(|part| part.can_move_in(&band.items))
        {
            return None;
        }
        let sample = band.motion.sample(time);
        if !band.prepared.contains(&sample.position) { return None; }
        let thumb = if let Some(old) = &self.scroll {
            if old.band.items != band.items || old.band.origin != band.origin { return None; }
            old.thumb.clone()
        } else if let Some(i) = self.parts.iter().position(|p| p.items.start == band.items.end && p.scroll_offset().is_some()) {
            let thumb = self.parts[i].thumb(band.items.end, band.origin)?;
            self.parts.remove(i);
            Some(Arc::new(thumb))
        } else {
            None
        };
        self.scroll = Some(Scroll { band: Arc::new(band), sample, thumb, held: None });
        Some(())
    }

    pub(in crate::desktop) fn scroll_sample(&self, generation: u64) -> Option<Sample> {
        self.scroll.as_ref().filter(|scroll| scroll.band.generation == generation).map(|scroll| scroll.sample)
    }

    pub(super) fn scroll_alike(&self, other: &Self) -> bool {
        match (&self.scroll, &other.scroll) {
            (Some(a), Some(b)) => Arc::ptr_eq(&a.band, &b.band) && a.sample == b.sample && (a.thumb.is_none() || self.time == other.time),
            (None, None) => true,
            _ => false,
        }
    }

    pub(super) fn scrolling(&self) -> bool {
        self.scroll.as_ref().is_some_and(|scroll| !scroll.sample.finished)
    }

    pub(super) fn next_thumb(&self) -> Option<f64> {
        let scroll = self.scroll.as_ref().filter(|scroll| scroll.sample.finished)?;
        let (_, wait) = scroll.thumb.as_ref()?.following(scroll.sample.position, scroll.elapsed(self.time));
        wait.is_finite().then_some(self.time + wait)
    }

    pub(super) fn paint_scroll(&self, scroll: &Scroll, range: Range<usize>, letters: &mut text::Letters, window: &mut Window, cx: &mut App) {
        let scale = f64::from(window.scale_factor());
        let offset = |y: f64| if scroll.thumb.is_some() { (y * scale).round() / scale } else { y };
        let by = point(px(0.), px((offset(scroll.band.origin) - offset(scroll.sample.position)) as f32));
        letters.lead = scroll.held.map_or_else(|| scroll.sample.velocity / 30., |(_, stride)| stride * 2.).clamp(-160., 160.) as f32;
        let mut start = range.start;
        for (items, shown) in self.parts_in(&range) {
            self.paint_shifted(scroll, start..items.start, by, letters, window, cx);
            shown.paint_shifted(scroll, 0..shown.items().len(), by, letters, window, cx);
            start = items.end;
        }
        self.paint_shifted(scroll, start..range.end, by, letters, window, cx);
    }

    fn paint_shifted(&self, scroll: &Scroll, range: Range<usize>, by: Point<Pixels>, letters: &mut text::Letters, window: &mut Window, cx: &mut App) {
        if range.is_empty() { return; }
        let thumb = self.scroll.is_some().then_some(scroll.band.items.end);
        let mut clips = self.frame.as_ref().and_then(|frame| frame.strip.as_ref())
            .filter(|strip| strip.items == scroll.band.items)
            .map(|strip| {
                let start = range.start.saturating_sub(strip.items.start);
                let first = if start == 0 { 0 } else { strip.clips.partition_point(|(i, _)| *i < start) };
                &strip.clips[first..]
            }).unwrap_or_default().iter().peekable();
        let mut last = None;
        let viewport = scroll.band.viewport;
        let mut painted = 0;
        for index in range {
            let knob;
            let item = if Some(index) == thumb {
                let thumb = scroll.thumb.as_ref().unwrap();
                let Some(item) = thumb.following(scroll.sample.position, scroll.elapsed(self.time)).0 else { continue };
                knob = item;
                &knob
            } else {
                &self.items()[index]
            };
            let by = if Some(index) == thumb { Default::default() } else { by };
            let clip = clips.next_if(|(i, _)| scroll.band.items.start + i == index).map_or(item.clip, |(_, clip)| *clip);
            let bounds = if clip == viewport { viewport } else { (clip + by).intersect(&viewport) };
            if bounds.is_empty() { continue; }
            painted += item.drawings();
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                if let Shape::Group(group, _) = item.shape { return group.paint(bounds, window); }
                let mut paint = |window: &mut Window| item.shape.paint_at(by, self.stops(), window, cx, &mut last, letters);
                match item.curve {
                    CornerCurve::Circular => paint(window),
                    curve => window.with_corner_curve(curve, paint),
                }
            });
        }
        PAINTED.set(PAINTED.get() + painted);
    }
}
