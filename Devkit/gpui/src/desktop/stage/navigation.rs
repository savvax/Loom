use super::{Scene, Shape, Stage, cycle, group, stage, staged_at, text};
use gpui::{App, Bounds, EffectContents, EffectFormat, EffectImage, EffectTexture, ScaledPixels, Window};
use loom_bridge::FiniteTrack;
use loom_render::motion::pages::{StageGeometry, SwipePhase, SwipeTracker};
use loom_render::{presentation::{Motion, Sample}, runtime::PageLayout};
use safer_ffi::prelude::*;
use std::{collections::VecDeque, ops::Range, rc::Rc, sync::Arc};

const LIMIT: u64 = 48 << 20;
const MAX_TRACKS: usize = 16;

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomPageTrack {
    pub clock: u64,
    pub layer: u64,
    pub view: u64,
    pub time: f64,
    pub target: f64,
    pub base: f64,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub grip_left: f64,
    pub grip_width: f64,
    pub first: usize,
    pub end: usize,
    pub views: usize,
    pub tracks: usize,
    pub property: u8,
    pub extent: f64,
    pub distance: f64,
    pub speed: f64,
    pub depth: f64,
    pub active_x: f64,
    pub previous_x: f64,
    pub active: bool,
    pub full: bool,
    pub rtl: bool,
    pub inverted: bool,
}

impl LoomPageTrack {
    fn axis(self) -> u8 { if self.property == 3 { 1 } else { self.property } }
}

#[derive(Clone, Copy)]
struct SheetContact {
    y: f64,
    time: f64,
    sample: Sample,
}

#[derive(Clone, Copy)]
struct Track {
    spec: LoomPageTrack,
    clock: Option<FiniteTrack>,
    anchor: f64,
    continuation: Option<Motion>,
    finger: Option<SheetContact>,
}

impl Track {
    fn end(&self) -> f64 {
        if self.finger.is_some() { return self.anchor; }
        self.continuation.map_or(self.anchor + self.clock.map_or(0., |c| c.end - self.spec.time), |motion| motion.end_time())
    }

    fn position(&self, time: f64) -> f64 {
        if let Some(finger) = self.finger { return finger.sample.position; }
        match self.continuation {
            Some(motion) => motion.sample(time).position,
            None => self.clock.map_or(0., |c| c.value(self.spec.time + (time - self.anchor))) + self.spec.target,
        }
    }

    fn sample(&self, time: f64) -> Sample {
        if let Some(finger) = self.finger { return finger.sample; }
        if let Some(motion) = self.continuation { return motion.sample(time); }
        let t = self.spec.time + (time - self.anchor);
        let value = |at| self.clock.map_or(0., |c| c.value(at)) + self.spec.target;
        let finished = time >= self.end();
        let velocity = if finished { 0. } else { (value(t + 0.00001) - value(t - 0.00001)) / 0.00002 };
        Sample { position: value(t), velocity, finished }
    }

    fn catches(&self, x: f64, y: f64, time: f64) -> bool {
        let spec = self.spec;
        spec.property == 1 && spec.grip_width > 0. && time < self.end()
            && (spec.grip_left..spec.grip_left + spec.grip_width).contains(&x)
            && (0.0..32.).contains(&(y - self.position(time)))
    }

    fn drag(&mut self, phase: gpui::TouchPhase, y: f64, time: f64) {
        use gpui::TouchPhase::*;
        let Some(clock) = self.clock else { return };
        let mut finger = self.finger.unwrap_or_else(|| SheetContact { y, time, sample: self.sample(time) });
        if y != finger.y {
            let dy = y - finger.y;
            finger.sample.position += dy;
            if time > finger.time { finger.sample.velocity = (dy / (time - finger.time)).clamp(-8000., 8000.); }
            (finger.y, finger.time) = (y, time);
        }
        if matches!(phase, Started | Moved) {
            self.finger = Some(finger);
            return;
        }
        self.finger = None;
        let speed = if phase == Cancelled || time - finger.time > 0.04 { 0. } else { finger.sample.velocity };
        self.continuation = Motion::to(time, finger.sample.position, speed, self.spec.target + clock.to, clock.end - clock.start);
        self.publish();
    }

    fn publish(&self) {
        let spec = self.spec;
        if let (Some(motion), Some(clock)) = (self.continuation, self.clock) {
            loom_bridge::continue_window_track(spec.clock, spec.layer, spec.axis(), clock.start,
                self.anchor - spec.time, spec.target, motion);
        }
    }

    fn release_section(&mut self) {
        let Some(clock) = self.clock else { return };
        if self.spec.speed == 0. || self.spec.property != 0 { return; }
        let duration = clock.end - clock.start;
        if duration <= 0. || !duration.is_finite() { return; }
        let from = clock.value(clock.start);
        let distance = clock.to - from;
        let limit = 3. * distance.abs() / duration;
        let speed = self.spec.speed.clamp(-limit, limit);
        self.continuation = Motion::to(self.anchor + (clock.start - self.spec.time),
            self.spec.target + from, speed, self.spec.target + clock.to, duration);
    }

    fn follow(&mut self, old: &Self) {
        let Some(clock) = self.clock else { return };
        if old.spec.layer == self.spec.layer && old.clock.is_some_and(|c| c.start == clock.start) && old.spec.target == self.spec.target {
            self.continuation = old.continuation;
            self.finger = old.finger;
        } else {
            let sample = old.sample(self.anchor);
            self.continuation = Motion::to(self.anchor, sample.position, sample.velocity, self.spec.target + clock.to, self.end() - self.anchor);
        }
    }
}

#[derive(Default)]
pub(super) struct Draft {
    tracks: Vec<Track>,
    pub(super) marks: Vec<(usize, u16)>,
    size: [u32; 2],
    pub(super) rejected: bool,
}

fn bytes([w, h]: [u32; 2], count: usize) -> Option<u64> {
    let cost = u64::from(w).checked_mul(u64::from(h))?.checked_mul(4)?.checked_mul(count as u64)?;
    (cost > 0 && cost <= LIMIT).then_some(cost)
}

pub(in crate::desktop) fn reject() {
    stage(|s| s.navigation.rejected = true);
}

pub(crate) fn offer(spec: LoomPageTrack) -> bool {
    if spec.extent != 0. { return stage(|s| s.offer(spec, None)); }
    let Some(clock) = loom_bridge::window_track(spec.clock, spec.layer, spec.axis(), spec.tracks) else {
        stage(|s| s.navigation.tracks.clear());
        return false;
    };
    stage(|s| s.offer(spec, clock))
}

impl Stage {
    pub(in crate::desktop) fn offer(&mut self, spec: LoomPageTrack, clock: impl Into<Option<FiniteTrack>>) -> bool {
        let clock = clock.into();
        let draft = &mut self.navigation;
        let size = [self.frame.viewport.size.width, self.frame.viewport.size.height].map(|side| (f32::from(side) * self.scale).ceil() as u32);
        if !self.is_painting || draft.rejected || !super::loom_glass_supported() || super::SHOWS_DAMAGE.get()
            || ![spec.time, spec.target, spec.base, spec.width, spec.height, spec.grip_left, spec.grip_width, spec.left, spec.top, spec.extent, spec.distance, spec.speed, spec.depth, spec.active_x, spec.previous_x].into_iter().all(f64::is_finite)
            || spec.width <= 0. || spec.height <= 0. || clock.is_some_and(|c| !c.end.is_finite() || c.end <= spec.time)
            || clock.is_none() && (spec.extent <= 0. || spec.depth <= 0. || spec.tracks != 2 || spec.property != 0)
            || !(1..=MAX_TRACKS).contains(&spec.tracks) || spec.first >= spec.end || spec.end > spec.views
            || draft.tracks.len() >= spec.tracks || bytes(size, 1).is_none()
        {
            draft.tracks.clear();
            return false;
        }
        draft.size = size;
        let mut track = Track { spec, clock, anchor: staged_at(), continuation: None, finger: None };
        track.release_section();
        draft.tracks.push(track);
        true
    }
}

impl Draft {
    fn mask(&self, index: usize) -> u16 {
        self.tracks.iter().enumerate().fold(0, |mask, (i, track)| {
            if (track.spec.first..track.spec.end).contains(&index) { mask | (1 << i) } else { mask }
        })
    }

    fn boundaries(&self, layout: &PageLayout, elements: impl Iterator<Item=u32>) -> Option<VecDeque<(usize, u16)>> {
        let spec = self.tracks.first()?.spec;
        let tree = &layout.layout.tree;
        let mut root = layout.root();
        for _ in 0..128 {
            if spec.views <= 1 { break; }
            let &[only] = tree.children(root) else { break };
            root = only;
        }
        let children = tree.children(root);
        if children.len() != spec.views || self.tracks.len() != spec.tracks { return None; }
        let mut masks = vec![0; tree.nodes.len()];
        for (index, &child) in children.iter().enumerate() {
            masks[child as usize] = self.mask(index);
        }
        let mut previous = 0;
        let mut cuts = VecDeque::new();
        for (at, mut e) in elements.enumerate() {
            for _ in 0..128 {
                if e == root || e == layout.root() { break; }
                let parent = tree.nodes.get(e as usize)?.parent;
                if parent == root { break; }
                e = parent;
            }
            let mask = *masks.get(e as usize)?;
            if mask != previous {
                cuts.push_back((at, mask));
                previous = mask;
            }
        }
        Some(cuts)
    }

    pub(super) fn active(&self) -> bool { !self.tracks.is_empty() }
}

pub(in crate::desktop) fn boundaries(layout: Option<&PageLayout>, elements: impl Iterator<Item=u32>) -> VecDeque<(usize, u16)> {
    stage(|s| layout.and_then(|layout| s.navigation.boundaries(layout, elements)).unwrap_or_default())
}

pub(in crate::desktop) fn mark(mask: u16) {
    stage(|s| s.navigation.marks.push((s.frame.items.len(), mask)));
}

#[derive(Clone)]
struct Span {
    items: Range<usize>,
    tracks: u16,
    fixed: Vec<(gpui::ContentMask<gpui::Pixels>, gpui::CornerCurve, gpui::PaintQuad)>,
}

#[derive(Clone)]
struct Plan {
    tracks: Vec<Track>,
    spans: Vec<Span>,
    opaque: bool,
    size: [u32; 2],
    scale: f32,
    end: f64,
}

impl Plan {
    fn sample(&self, mask: u16, time: f64, finger: Option<Finger>) -> ([f32; 2], f32, Bounds<ScaledPixels>) {
        let (mut x, mut y) = (0., 0.);
        let mut opacity = 1.;
        let scale = f64::from(self.scale);
        let mut clip = [0., 0., f64::from(self.size[0]), f64::from(self.size[1])];
        let mut clipped = None;
        for (i, track) in self.tracks.iter().enumerate().rev() {
            if mask & (1 << i) == 0 { continue; }
            let spec = track.spec;
            let value = if let Some(finger) = finger {
                let (x, alpha) = finger.pose(spec, finger.tracker.distance);
                opacity *= f64::from(alpha);
                x
            } else { track.position(time) };
            if clipped != Some(spec.view) {
                clipped = Some(spec.view);
                clip[0] = clip[0].max((spec.left + x) * scale);
                clip[1] = clip[1].max((spec.top + y) * scale);
                clip[2] = clip[2].min((spec.left + spec.width + x) * scale);
                clip[3] = clip[3].min((spec.top + spec.height + y) * scale);
            }
            match spec.property {
                0 => x += value - spec.base,
                1 => y += value - spec.base,
                3 => clip[3] = clip[3].min((spec.base + y + value.max(0.)) * scale),
                _ => opacity *= value.clamp(0., 1.),
            }
        }
        let [l, t, r, b] = clip.map(|v| ScaledPixels::from(v.round() as f32));
        ([x, y].map(|v| (v * scale).round() as f32), opacity as f32, Bounds::from_corners(gpui::point(l, t), gpui::point(r, b)))
    }
}

fn texture(size: [u32; 2]) -> Rc<EffectImage> {
    Rc::new(EffectImage {
        texture: EffectTexture { size, format: EffectFormat::Rgba8Unorm, mip_levels: 1 },
        contents: EffectContents::Kept,
    })
}

#[derive(Clone)]
enum Layer {
    Fixed,
    Texture(Rc<EffectImage>, Bounds<ScaledPixels>),
    Dim(f32),
    Blur(gpui::Bounds<gpui::Pixels>, Box<crate::desktop::backdrop::Backdrop>),
    Glass(crate::desktop::glass::Glass),
}

impl Layer {
    fn bytes(&self) -> u64 {
        if let Self::Texture(image, _) = self { bytes(image.texture.size, 1).unwrap() } else { 0 }
    }

    fn placed(&self, by: [f32; 2], clip: Bounds<ScaledPixels>) -> ([f32; 2], Bounds<ScaledPixels>) {
        let Self::Texture(_, area) = self else { return (by, clip) };
        let moved = *area + gpui::point(ScaledPixels::from(by[0]), ScaledPixels::from(by[1]));
        ([moved.left().as_f32(), moved.top().as_f32()], clip.intersect(&moved))
    }
}

#[derive(Clone, Copy)]
struct Finger {
    tracker: SwipeTracker,
    time: f64,
}

impl Finger {
    fn begin(spec: LoomPageTrack, time: f64) -> Self {
        let mut tracker = SwipeTracker::new(1., time);
        tracker.phase = SwipePhase::Changed;
        tracker.distance = spec.distance;
        tracker.velocity = spec.speed;
        Self { tracker, time }
    }

    fn pose(self, s: LoomPageTrack, distance: f64) -> (f64, f32) {
        let stage = StageGeometry { depth: s.depth, ..StageGeometry::new(s.extent) };
        let frame = stage.swipe(distance, s.active_x, s.previous_x, s.full);
        let shift = if s.active { frame.travelled } else { frame.previous_x - s.previous_x };
        (s.target + if s.rtl { -shift } else { shift }, if s.active { frame.active_opacity } else { 1. })
    }

    fn speed(self, time: f64) -> f64 {
        if time - self.time < SwipeTracker::FLING_WINDOW { self.tracker.velocity } else { 0. }
    }

    fn release(self, old: LoomPageTrack, track: &mut Track) {
        let Some(clock) = track.clock else { return };
        let position = self.pose(old, self.tracker.distance).0;
        let scale = if old.active || old.full { 1. } else { old.depth };
        let speed = self.speed(track.anchor) / scale * if old.rtl { -1. } else { 1. };
        track.continuation = Motion::to(track.anchor, position, speed, track.spec.target + clock.to, track.end() - track.anchor);
    }
}

#[derive(Clone)]
pub(super) struct Navigation {
    finger: Option<Finger>,
    plan: Arc<Plan>,
    layers: Vec<Layer>,
    changed: Vec<usize>,
}

impl Scene {
    pub(in crate::desktop) fn presented_layers(&mut self) {
        if let Some(n) = &mut self.navigation && !n.changed.is_empty() { Rc::make_mut(n).changed.clear(); }
    }

    pub(in crate::desktop) fn held_by_finger(&self) -> bool {
        self.navigation.as_ref().is_some_and(|n| n.plan.tracks.iter().any(|t| t.finger.is_some()))
    }

    pub(in crate::desktop) fn drag_sheet(&mut self, phase: gpui::TouchPhase, x: f64, y: f64, time: f64) -> Option<()> {
        if ![x, y, time].into_iter().all(f64::is_finite) { return None; }
        let n = self.navigation.as_ref()?;
        let index = n.plan.tracks.iter().rposition(|track| {
            if phase == gpui::TouchPhase::Started { track.catches(x, y, time) } else { track.finger.is_some() }
        })?;
        let plan = Arc::make_mut(&mut Rc::make_mut(self.navigation.as_mut()?).plan);
        plan.tracks[index].drag(phase, y, time);
        plan.end = plan.tracks.iter().map(Track::end).fold(time, f64::max);
        Some(())
    }

    pub(in crate::desktop) fn finish_navigation(&mut self) { self.navigation = None; }

    pub(in crate::desktop) fn handing_over(&self) -> bool { self.navigation.is_some() }

    pub(in crate::desktop) fn hand_over(&mut self, previous: Option<&Self>, scale: f32) -> bool {
        let mut draft = stage(|s| std::mem::take(&mut s.navigation));
        if !draft.active() { return true; }
        if self.scroll.is_some() || self.next_thumb().is_some() || !self.arcs().is_empty()
            || draft.marks.is_empty() || draft.tracks.len() != draft.tracks[0].spec.tracks { return false; }
        let mut spans = Vec::new();
        let (mut first, mut tracks) = (0, 0);
        for (end, next) in draft.marks.into_iter().chain([(self.items().len(), 0)]) {
            if first != end {
                let Some(items) = self.items().get(first..end) else { return false };
                if cycle::depth_after(items, 0) != 0 { return false; }
                let mut fixed = Vec::new();
                if tracks == 0 && items.len() <= 4 && !self.has_animation_in(&(first..end))
                    && items.iter().all(|item| matches!(item.shape, Shape::Quad(_, _, super::Fill::Solid(_), ..))) {
                    for item in items {
                        let Shape::Quad(bounds, radii, super::Fill::Solid(color), edges, border) = &item.shape else { return false };
                        let bounds = super::settled(super::keep_thin(*bounds, scale), scale);
                        fixed.push((gpui::ContentMask { bounds: item.clip }, item.curve,
                            gpui::quad(bounds, radii.clamp_radii_for_quad_size(bounds.size), *color, *edges, *border, gpui::BorderStyle::Solid)));
                    }
                }
                if fixed.is_empty() && (tracks != 0 || first != 0) {
                    let mut depth = 0;
                    for (at, item) in (first..end).zip(items) {
                        depth = cycle::depth_after(std::slice::from_ref(item), depth);
                        if depth == 0 && matches!(item.shape, Shape::Backdrop(_) | Shape::Glass(_)) {
                            if first < at { spans.push(Span { items: first..at, tracks, fixed: Vec::new() }); }
                            spans.push(Span { items: at..at+1, tracks, fixed: Vec::new() });
                            first = at + 1;
                        }
                    }
                }
                if first < end { spans.push(Span { items: first..end, tracks, fixed }); }
            }
            (first, tracks) = (end, next);
        }
        if self.parts.iter().any(|part| !spans.iter().any(|s| s.fixed.is_empty() && s.items.start <= part.items.start && s.items.end >= part.items.end)) { return false; }
        let old = previous.and_then(|scene| scene.navigation.as_deref().map(|n| (n, scene)))
            .filter(|(n, _)| n.plan.size == draft.size && n.plan.scale == scale);
        let finger = if draft.tracks.iter().any(|t| t.clock.is_none()) {
            if draft.tracks.iter().any(|t| t.clock.is_some()) || draft.tracks.iter().filter(|t| t.spec.active).count() != 1 { return false; }
            let active = draft.tracks.iter().find(|t| t.spec.active).unwrap();
            let previous = old.and_then(|(n, _)| n.finger.filter(|_| n.plan.tracks.iter().any(|t| t.spec.view == active.spec.view && t.spec.active)));
            Some(previous.unwrap_or_else(|| Finger::begin(active.spec, active.anchor)))
        } else { None };
        if finger.is_none() && let Some((n, _)) = old {
            for track in &mut draft.tracks {
                if let Some(before) = n.plan.tracks.iter().find(|t| t.spec.view == track.spec.view && t.spec.property == track.spec.property) {
                    if let Some(finger) = n.finger {
                        finger.release(before.spec, track);
                    } else { track.follow(before); }
                }
            }
        }
        let end = draft.tracks.iter().map(Track::end).fold(self.time, f64::max);
        let screen = group::full(draft.size);
        let viewport = screen.map(|v| gpui::px(v.as_f32() / scale));
        let opaque = spans.first().is_some_and(|s| s.tracks == 0 && s.fixed.is_empty()
            && self.items()[s.items.start].covers_viewport(viewport, scale));
        let plan = Plan { tracks: draft.tracks, spans, opaque, size: draft.size, scale, end };
        let mut layers = Vec::new();
        let mut fresh = 0;
        let mut changed = Vec::new();
        for (i, span) in plan.spans.iter().enumerate() {
            if !span.fixed.is_empty() {
                layers.push(Layer::Fixed);
                continue;
            }
            let item = &self.items()[span.items.start];
            match &item.shape {
                Shape::Backdrop(blur) if span.items.len() == 1 => {
                    layers.push(Layer::Blur(item.clip, blur.clone()));
                    continue;
                }
                Shape::Glass(glass) if span.items.len() == 1 => {
                    if plan.tracks.iter().enumerate().any(|(i,t)| t.spec.property == 3 && span.tracks & (1 << i) != 0) { return false; }
                    if plan.tracks.iter().enumerate().any(|(i,t)| t.spec.property == 2 && span.tracks & (1 << i) != 0)
                        && !super::replay::fade_glass(&mut glass.clone(), 0.5) { return false; }
                    layers.push(Layer::Glass(glass.clone()));
                    continue;
                }
                _ => {}
            }
            if i == 1 && opaque && plan.spans.len() == 3 && span.items.len() == 1
                && let Shape::Quad(bounds, radii, super::Fill::Solid(color), edges, _) = &item.shape
                && color.l == 0. && *radii == Default::default() && *edges == Default::default()
                && bounds.intersect(&item.clip).intersect(&viewport) == viewport
                && !self.has_animation_in(&span.items)
                && plan.tracks.iter().enumerate().all(|(index, t)| span.tracks & (1 << index) == 0 ||
                    t.spec.property == 2 && t.spec.left <= 0. && t.spec.top <= 0.
                    && t.spec.left + t.spec.width >= f64::from(viewport.size.width)
                    && t.spec.top + t.spec.height >= f64::from(viewport.size.height)) {
                layers.push(Layer::Dim(color.a));
                continue;
            }
            let area = if span.tracks == 0 || self.has_animation_in(&span.items) {
                screen
            } else {
                self.items()[span.items.clone()].iter().map(|item| super::damage::covered(item, scale))
                    .filter(|b| !b.is_empty()).reduce(|a, b| a.union(&b))
                    .and_then(|b| group::area(b.dilate(gpui::px(2.)), scale))
                    .map(|b| b.intersect(&screen)).filter(|b| !b.is_empty()).unwrap_or(screen)
            };
            let size = [area.size.width, area.size.height].map(|v| v.as_f32() as u32);
            let reused = old.and_then(|(n, scene)| {
                let before = n.plan.spans.get(i)?;
                if n.changed.contains(&i) { return None; }
                if scene.has_animation_in(&before.items) || self.has_animation_in(&span.items)
                    || scene.stops() != self.stops()
                    || !super::retained::same_layer(&scene.items()[before.items.clone()], &self.items()[span.items.clone()]) { return None; }
                matches!(n.layers[i], Layer::Texture(_, bounds) if bounds == area).then(|| n.layers[i].clone())
            });
            if let Some(layer) = reused {
                layers.push(layer);
            } else {
                let Some(cost) = bytes(size, 1) else { return false };
                fresh += cost;
                if fresh > LIMIT { return false; }
                changed.push(i);
                layers.push(Layer::Texture(texture(size), area));
            }
        }
        if previous.and_then(|scene| scene.navigation.as_ref()).is_some_and(|old| old.bytes() + fresh > LIMIT) { return false; }
        for track in &plan.tracks { track.publish(); }
        self.navigation = Some(Rc::new(Navigation { finger, plan: Arc::new(plan), layers, changed }));
        true
    }

    fn has_animation_in(&self, items: &Range<usize>) -> bool {
        !self.cycles_in(items).is_empty() || self.parts.iter().any(|part| items.contains(&part.items.start))
    }

    pub(in crate::desktop) fn finger_sample(&self) -> Option<(f64, f64, f64)> {
        let finger = self.navigation.as_ref()?.finger?;
        Some((finger.tracker.distance, finger.tracker.velocity, finger.time))
    }

    pub(in crate::desktop) fn drag_page(&mut self, delta: f64, time: f64, pending: bool) -> Option<()> {
        let navigation = self.navigation.as_mut()?;
        let mut finger = navigation.finger?;
        let spec = navigation.plan.tracks.iter().find(|t| t.spec.active)?.spec;
        if !delta.is_finite() || !time.is_finite() { return None; }
        finger.tracker.track(SwipeTracker::finger_delta(delta, spec.inverted, spec.rtl), time);
        finger.tracker.settle(finger.tracker.distance.clamp(0., (spec.extent - spec.active_x).max(0.)));
        finger.time = time;
        let next = Rc::make_mut(navigation);
        next.finger = Some(finger);
        if !pending { next.changed.clear(); }
        Some(())
    }

    pub(in crate::desktop) fn advancing(&self) -> bool {
        self.navigation.as_ref().is_some_and(|n| self.time < n.plan.end)
    }

    pub(in crate::desktop) fn compose(&self, window: &mut Window, cx: &mut App) {
        let navigation = self.navigation.as_ref().unwrap();
        let plan = &navigation.plan;
        self.show_cursor(window);
        if !navigation.changed.is_empty() {
            let mut letters = text::Letters::default();
            group::begin_frame();
            group::erase(plan.size, window);
            for &i in &navigation.changed {
                self.paint_items(plan.spans[i].items.clone(), &mut letters, window, cx);
                if let Layer::Texture(image, area) = &navigation.layers[i] { group::capture(image.clone(), *area, window); }
            }
        }
        navigation.present(self.time, window);
        crate::desktop::frame_log::motion(|| plan.tracks.iter().any(|track| {
            self.time > track.anchor && track.position(self.time) != track.position(track.anchor)
        }));
    }

    pub(super) fn reuse_layers(&mut self, before: f64) -> Option<()> {
        let Some(n) = &self.navigation else { return Some(()) };
        if n.changed.is_empty() && self.parts.is_empty() && self.visible_cycles().next().is_none() { return Some(()); }
        let mut changed = Vec::new();
        let mut layers = n.layers.clone();
        for (i, span) in n.plan.spans.iter().enumerate() {
            if self.parts.iter().any(|part| span.items.contains(&part.items.start) && part.due <= self.time)
                || self.cycles_in(&span.items).iter().any(|c| c.color(self.colors(), self.time) != c.color(self.colors(), before)) {
                changed.push(i);
                let Layer::Texture(image, _) = &mut layers[i] else { return None };
                *image = texture(image.texture.size);
            }
        }
        if n.bytes() + changed.iter().map(|&i| layers[i].bytes()).sum::<u64>() > LIMIT { return None; }
        self.navigation = Some(Rc::new(Navigation { finger: n.finger, plan: n.plan.clone(), layers, changed }));
        Some(())
    }

    #[cfg(test)]
    pub(in crate::desktop) fn layer_stats(&self) -> (u64, usize) {
        self.navigation.as_ref().map_or((0, 0), |n| (n.bytes(), n.changed.len()))
    }
}

impl Navigation {
    fn bytes(&self) -> u64 {
        self.layers.iter().map(Layer::bytes).sum()
    }

    fn present(&self, time: f64, window: &mut Window) {
        let pose = |i: usize| {
            let (by, opacity, clip) = self.plan.sample(self.plan.spans[i].tracks, time, self.finger);
            let (origin, visible) = self.layers[i].placed(by, clip);
            (origin, opacity, visible)
        };
        if self.plan.opaque && let [Layer::Texture(base, _), middle @ .., Layer::Texture(image, _)] = self.layers.as_slice()
            && matches!(middle, [] | [Layer::Dim(_)]) {
            let dim = if let [Layer::Dim(alpha)] = middle { alpha * pose(1).1 } else { 0. };
            let (by, opacity, clip) = pose(self.layers.len() - 1);
            return group::panel(base, image, by, opacity, dim, clip, window);
        }
        for (i, layer) in self.layers.iter().enumerate() {
            let (by, opacity, clip) = pose(i);
            if clip.is_empty() || opacity <= 0. { continue; }
            match layer {
                Layer::Texture(image, _) => group::show(image.clone(), by, opacity, clip, i == 0 && self.plan.opaque, window),
                Layer::Dim(alpha) => {
                    let bounds = clip.map(|v| gpui::px(v.as_f32() / self.plan.scale));
                    window.paint_quad(gpui::fill(bounds, gpui::black().opacity(alpha * opacity)));
                }
                Layer::Fixed => {
                    for (mask, curve, quad) in &self.plan.spans[i].fixed {
                        window.with_content_mask(Some(*mask), |window| window.with_corner_curve(*curve, |window| window.paint_quad(quad.clone())));
                    }
                }
                Layer::Blur(mask, blur) => {
                    let offset = gpui::point(gpui::px(by[0] / self.plan.scale), gpui::px(by[1] / self.plan.scale));
                    let bounds = (*mask + offset).intersect(&clip.map(|v| gpui::px(v.as_f32() / self.plan.scale)));
                    let mut live = blur.as_ref().clone();
                    live.place(live.bounds + offset, 1., opacity);
                    window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| live.paint(window));
                }
                Layer::Glass(glass) => {
                    let offset = gpui::point(gpui::px(by[0]), gpui::px(by[1]));
                    if let Some(mut placed) = super::replay::place_glass(glass, offset, 1.)
                        && super::replay::fade_glass(&mut placed, opacity.into()) {
                        window.paint_backdrop_effect(placed.effect);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(in crate::desktop) fn test_track(spec: LoomPageTrack, from: f64, to: f64, duration: f64) -> bool {
    use loom_animation_clock::{Kind, Preset, Timing};
    test_timing(spec, from, to, Timing::new(Kind::Timing(Preset::Linear), duration, 0.))
}

#[cfg(test)]
pub(in crate::desktop) fn test_timing(spec: LoomPageTrack, from: f64, to: f64, timing: loom_animation_clock::Timing) -> bool {
    use loom_animation_clock::{Change, LayerState, Output, Property, Timeline};
    let mut timeline = Timeline::new();
    let id = timeline.make_layer(LayerState { position_x: from, position_y: from, opacity: from, ..Default::default() });
    let property = [Property::PositionX, Property::PositionY, Property::Opacity][spec.axis() as usize];
    timeline.commit(10., &[Change { layer: id, property, destination: to, timing: Some(timing), frames: None, token: None }], &mut Output::default());
    let Some(clock) = timeline.finite_track(id, property) else { return false };
    stage(|s| s.offer(spec, clock))
}

#[cfg(test)]
pub(in crate::desktop) fn test_glass(x: f32, dark: bool, opacity: f32) {
    let program = if dark { include_bytes!("../../glass/fixtures/regular-pill-night-0.bin").as_slice() }
        else { include_bytes!("../../glass/fixtures/regular-pill-day-0.bin").as_slice() };
    let glass = crate::desktop::glass::Glass::with_content(program).unwrap();
    let mut placed = super::replay::place_glass(&glass, gpui::point(gpui::px(x), gpui::px(-30.)), 2.).unwrap();
    assert!(super::replay::fade_glass(&mut placed, opacity.into()));
    super::glass(placed);
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    use loom_animation_clock::{Change, Kind, LayerState, Output, Preset, Property, Timeline, Timing};

    fn track(from: f64, target: f64, timing: Timing) -> Track {
        let mut clock = Timeline::new();
        let layer = clock.make_layer(LayerState { position_x: from, ..Default::default() });
        let property = Property::PositionX;
        let mut out = Output::default();
        clock.commit(5., &[Change { layer, property, destination: 0., timing: Some(timing), frames: None, token: None }], &mut out);
        let curve = clock.finite_track(layer, property).unwrap();
        let spec = LoomPageTrack { target, time: 5., width: 120., height: 90., ..Default::default() };
        let track = Track { clock: Some(curve), spec, anchor: 10., continuation: None, finger: None };
        for tick in 0..=90 {
            let time = f64::from(tick) / 90.;
            clock.advance(5. + time, &mut out);
            assert!((track.position(10. + time) - target - clock.presentation(layer, property).unwrap()).abs() < 1e-8);
        }
        track
    }

    #[test]
    fn a_reversal_and_a_second_target_keep_position_and_velocity() {
        for timing in [Timing::new(Kind::Timing(Preset::EaseInOut), 1., 0.), Timing::spring(1., 0.25, 0.)] {
            let mut page = track(120., 0., timing);
            for (at, target) in [(10.5, 120.), (10.6, -40.)] {
                let mut next = track(-120., target, timing);
                next.anchor = at;
                let before = page.sample(at);
                assert!(before.velocity.abs() > 0.01);
                next.follow(&page);
                let after = next.sample(at);
                assert_eq!(before.position, after.position);
                assert_eq!(before.velocity, after.velocity);
                assert_eq!(next.sample(next.end()).position, target);
                page = next;
            }
        }
    }

    #[test]
    fn paging_lifts_the_two_lists_together_and_stays_inside_their_edges() {
        let timing = Timing::new(Kind::Spring { mass: 3., stiffness: 1000., damping: 500., spring_duration: 0.5 }, 0.4, 0.);
        for sign in [-1., 1.] {
            for velocity in [240., 18000.] {
                let mut outgoing = track(90. * sign, -120. * sign, timing);
                let mut incoming = track(90. * sign, 0., timing);
                for page in [&mut outgoing, &mut incoming] {
                    page.spec.speed = -velocity * sign;
                    page.release_section();
                }
                assert_eq!(incoming.sample(10.).position, 90. * sign);
                if velocity == 240. { assert_eq!(outgoing.sample(10.).velocity, -velocity * sign); }
                for n in 0..=40 {
                    let time = 10. + f64::from(n) / 100.;
                    let x = incoming.position(time) * sign;
                    assert!((-1e-9..=90.000000001).contains(&x));
                    assert!((x - outgoing.position(time) * sign - 120.).abs() < 1e-9);
                }
                assert_eq!(incoming.sample(incoming.end()).position, 0.);
            }
        }
    }

    #[test]
    fn lift_continues_both_pages_from_the_finger_in_either_direction() {
        for rtl in [false, true] {
            for active in [false, true] {
                for full in [false, true] {
                    let width = 360.;
                    let sign = if rtl { -1. } else { 1. };
                    let start = if full { -width } else { -width / 3. };
                    let old = LoomPageTrack { active, extent: width, depth: 3., rtl, full, previous_x: start,
                        target: if active { 0. } else { start * sign }, distance: 90., speed: 720., ..Default::default() };
                    let finger = Finger::begin(old, 10.);
                    let factor = if full || active { 1. } else { 3. };
                    let position = old.target + sign * 90. / factor;
                    for target in [old.target, if active { width * sign } else { 0. }] {
                        for age in [0.01, 0.3] {
                            let mut next = track(position - target, target, Timing::spring(1., 0.25, 0.));
                            next.anchor += age;
                            finger.release(old, &mut next);
                            let first = next.sample(next.anchor);
                            assert_eq!(first.position, position);
                            assert_eq!(first.velocity, if age < 0.08 { sign * 720. / factor } else { 0. });
                            assert_eq!(next.sample(next.end()).position, target);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn catching_a_sheet_and_letting_go_preserves_position_and_speed() {
        use gpui::TouchPhase::*;
        let mut sheet = track(44., 46., Timing::new(Kind::Timing(Preset::EaseOut), 0.2, 0.));
        sheet.spec.property = 1;
        sheet.spec.grip_left = 16.;
        sheet.spec.grip_width = 88.;
        let before = sheet.sample(10.1);
        let y = before.position + 5.;
        assert!(!sheet.catches(0., y, 10.1));
        assert!(!sheet.catches(32., y + 40., 10.1));
        assert!(sheet.catches(32., y, 10.1));
        sheet.drag(Started, y, 10.1);
        assert_eq!(sheet.sample(10.3), before);
        sheet.drag(Moved, y + 8., 10.32);
        sheet.drag(Moved, y + 12., 10.34);
        sheet.drag(Ended, y + 12., 10.35);
        let release = sheet.sample(10.35);
        assert!((release.position - before.position - 12.).abs() < 1e-8);
        assert!((release.velocity - 200.).abs() < 1e-8);
        assert!(sheet.position(10.351) > release.position);
        assert_eq!(sheet.position(10.56), 46.);
        let caught = sheet.sample(10.385);
        sheet.drag(Started, y, 10.385);
        sheet.drag(Cancelled, y, 10.39);
        assert_eq!(sheet.position(10.39), caught.position);
        assert_eq!(sheet.sample(10.39).velocity, 0.);
    }

    #[test]
    fn a_parent_moves_the_clip_and_the_child_moves_inside_it() {
        fn shareable<T: Send + Sync>() {}
        shareable::<Plan>();
        let linear = Timing::new(Kind::Timing(Preset::Linear), 1., 0.);
        let parent = track(40., 0., linear);
        let mut child = track(-10., 0., linear);
        child.spec.view = 1;
        child.spec.left = 4.;
        child.spec.width = 30.;
        let mut fade = track(1., 0., linear);
        fade.spec.property = 2;
        let plan = Plan { tracks: vec![fade, child, parent], spans: Vec::new(), opaque: false, size: [240, 180], scale: 2., end: 11. };
        let (by, alpha, clip) = plan.sample(7, 10.5, None);
        assert_eq!(by, [30., 0.]);
        assert_eq!(alpha, 0.5);
        assert_eq!([clip.left().as_f32(), clip.right().as_f32()], [48., 108.]);
        assert_eq!(plan.sample(4, 10.5, None).0, [40., 0.]);
    }

    #[test]
    fn oversized_windows_decline_before_allocating() {
        assert_eq!(bytes([1080, 2400], 3), Some(31_104_000));
        assert_eq!(bytes([1080, 2400], 5), None);
        assert_eq!(bytes([u32::MAX; 2], 1), None);
        assert_eq!(bytes([0, 120], 2), None);
    }
}
