use crate::number::{max, min};
use crate::{Point, Rect, SwipeLayout, SwipeMotion, icon_plays_in};

pub const FRAME_RATE: f64 = 120.;
pub const HORIZON: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Row,
    Strip,
    Surface,
    Slot(usize),
    Background(usize),
    Icon(usize),
    Title(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    Position,
    Bounds,
    Opacity,
    CornerRadius,
    Transform,
    ContentScale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Point,
    Size,
    Number,
    Translation,
    Scale,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub kind: Kind,
    pub components: [f64; 3],
}

impl Value {
    pub fn new(kind: Kind, a: f64, b: f64) -> Self {
        Self { kind, components: [a, b, 0.] }
    }
    fn tolerance(self) -> f64 {
        match self.kind {
            Kind::Number => 0.001,
            Kind::Scale => 0.0001,
            _ => 0.02,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    pub part: Part,
    pub property: Property,
    first: Value,
    last: Value,
    origin: Value,
    count: usize,
    anchor: usize,
    constant: bool,
    scalar: bool,
    low: [f64; 3],
    high: [f64; 3],
    kept: Vec<(usize, Value)>,
}

impl Track {
    pub fn new(part: Part, property: Property, first: Value) -> Self {
        Self {
            part,
            property,
            first,
            last: first,
            origin: first,
            count: 1,
            anchor: 0,
            constant: true,
            scalar: true,
            low: [f64::NEG_INFINITY; 3],
            high: [f64::INFINITY; 3],
            kept: Vec::new(),
        }
    }
    pub fn final_value(&self) -> Value {
        self.last
    }
    pub fn samples(&self) -> usize {
        self.count
    }
    pub fn animates(&self) -> bool {
        !self.constant
    }
    pub fn keyframes(&self) -> impl Iterator<Item = (usize, Value)> + '_ {
        std::iter::once((0, self.first))
            .chain(self.kept.iter().copied())
            .chain(std::iter::once((self.count - 1, self.last)))
    }
    pub fn key_times(&self, duration: usize) -> impl Iterator<Item = f64> + '_ {
        self.timed_values(duration).map(|(time, _)| time)
    }
    pub fn timed_values(&self, duration: usize) -> impl Iterator<Item = (f64, Value)> + '_ {
        let duration = duration.max(1) as f64;
        self.keyframes().map(move |(step, value)| (step as f64 / duration, value))
    }
    pub fn key_path(&self) -> &'static str {
        if self.scalar {
            match (self.first.kind, self.property) {
                (Kind::Point, Property::Position) => return "position.x",
                (Kind::Size, _) => return "bounds.size.width",
                (Kind::Translation, _) => return "transform.translation.x",
                _ => (),
            }
        }
        match self.property {
            Property::Position => "position",
            Property::Bounds => "bounds",
            Property::Opacity => "opacity",
            Property::CornerRadius => "cornerRadius",
            Property::Transform => "transform",
            Property::ContentScale => "sublayerTransform.scale",
        }
    }
    pub fn feed(&mut self, value: Value) {
        self.feed_components::<3>(value)
    }
    fn feed_components<const N: usize>(&mut self, value: Value) {
        let step = self.count;
        self.count = self.count.saturating_add(1);
        if self.constant && value == self.first {
            self.last = value;
            return;
        }
        self.constant = false;
        self.scalar &= value.components[1..] == self.first.components[1..];
        let prev = step - 1;
        let tolerance = self.first.tolerance();
        let mut fits = true;
        for j in 0..N {
            let origin = self.origin.components[j];
            if prev > self.anchor {
                let span = (prev - self.anchor) as f64;
                self.low[j] = max(self.low[j], (self.last.components[j] - tolerance - origin) / span);
                self.high[j] = min(self.high[j], (self.last.components[j] + tolerance - origin) / span);
            }
            let slope = (value.components[j] - origin) / (step - self.anchor) as f64;
            fits &= slope >= self.low[j] && slope <= self.high[j];
        }
        if !fits {
            self.anchor = prev;
            self.origin = self.last;
            self.kept.push((prev, self.last));
            self.low = [f64::NEG_INFINITY; 3];
            self.high = [f64::INFINITY; 3];
        }
        self.last = value;
    }
}

pub struct Scene<'a> {
    pub layout: &'a SwipeLayout,
    pub row: bool,
    pub surface: bool,
    pub strip_follows: bool,
    pub surface_follows: bool,
    pub origin: Point,
}

impl Scene<'_> {
    pub fn emit(&self, motion: &SwipeMotion, mut put: impl FnMut(Part, Property, Value)) {
        use Property::*;
        let h = self.layout.header(motion);
        let number = |v| Value::new(Kind::Number, v, 0.);
        let translation = |v| Value::new(Kind::Translation, v, 0.);
        let point = |x, y| Value::new(Kind::Point, x, y);
        let size = |r: Rect| Value::new(Kind::Size, r.width(), r.height());
        if self.row {
            put(Part::Row, Transform, translation(h.offset))
        }
        let (x, y) = if self.strip_follows {
            (h.strip.min_x() - h.offset, h.strip.min_y())
        } else {
            (self.origin.x + h.strip.min_x(), self.origin.y + h.strip.min_y())
        };
        put(Part::Strip, Position, point(x, y));
        put(Part::Strip, Bounds, size(h.strip));
        if self.surface {
            put(Part::Surface, Opacity, number(h.surface_opacity));
            if !self.surface_follows {
                put(Part::Surface, Transform, translation(h.offset))
            }
        }
        for (i, g) in self.layout.button_frames(motion, h.distance).enumerate() {
            put(Part::Slot(i), Position, point(g.slot.mid_x(), g.slot.mid_y()));
            put(Part::Slot(i), Bounds, size(g.slot));
            put(Part::Slot(i), Opacity, number(g.opacity));
            put(Part::Slot(i), ContentScale, Value::new(Kind::Scale, if g.scale >= 0.999 { 1. } else { g.scale }, 0.));
            put(Part::Background(i), Position, point(g.background.min_x(), g.background.min_y()));
            put(Part::Background(i), Bounds, size(g.background));
            put(Part::Background(i), CornerRadius, number(g.radius));
            put(Part::Icon(i), Position, point(g.icon.min_x(), g.icon.min_y()));
            put(Part::Icon(i), Bounds, size(g.icon));
            put(Part::Title(i), Position, point(g.title.min_x(), g.title.min_y()));
            put(Part::Title(i), Bounds, size(g.title));
            put(Part::Title(i), Opacity, number(g.title_opacity));
        }
    }
    pub fn max_tracks(buttons: usize) -> usize {
        5 + 12 * buttons
    }

    pub fn simulate(&self, motion: SwipeMotion, horizon: usize, icons: &[usize], playing: &[bool]) -> Simulation {
        self.simulate_with(motion, horizon, icons, playing, Vec::new())
    }

    pub fn simulate_with(
        &self,
        mut motion: SwipeMotion,
        horizon: usize,
        icons: &[usize],
        playing: &[bool],
        mut tracks: Vec<Track>,
    ) -> Simulation {
        let mut count = 0;
        if tracks.is_empty() {
            tracks.reserve(Self::max_tracks(self.layout.buttons.len()));
        }
        self.emit(&motion, |p, k, v| {
            let mut track = Track::new(p, k, v);
            if let Some(old) = tracks.get_mut(count) {
                old.kept.clear();
                track.kept = std::mem::take(&mut old.kept);
                *old = track;
            } else {
                tracks.push(track);
            }
            count += 1;
        });
        tracks.truncate(count);
        let mut playing = playing.to_vec();
        let mut changes = Vec::new();
        let mut steps = 0;
        let mut springs = crate::swipe::Steps::new(1. / FRAME_RATE);
        while !motion.is_at_rest() && steps < horizon.min(HORIZON) {
            motion.advance_in(&mut springs);
            steps += 1;
            let mut targets = tracks.iter_mut();
            self.emit(&motion, |_, _, v| {
                if let Some(track) = targets.next() {
                    match v.kind {
                        Kind::Point | Kind::Size => track.feed_components::<2>(v),
                        Kind::Number | Kind::Scale | Kind::Translation => track.feed_components::<1>(v),
                    }
                }
            });
            for &i in icons {
                if i >= self.layout.buttons.len() {
                    continue;
                }
                if let Some(old) = playing.get_mut(i) {
                    let next = icon_plays_in(&motion, i, self.layout, *old);
                    if next != *old {
                        *old = next;
                        changes.push((steps, i, next));
                    }
                }
            }
        }
        Simulation { motion, tracks, steps, changes }
    }
}

pub struct Simulation {
    pub motion: SwipeMotion,
    pub tracks: Vec<Track>,
    pub steps: usize,
    pub changes: Vec<(usize, usize, bool)>,
}

#[derive(Default)]
pub struct Applied {
    slots: Vec<(Part, Property, Value, bool)>,
}

pub enum Change<'a> {
    Set(Part, Property, Value),
    Remove(Part, Property),
    Animate(&'a Track),
}

impl Applied {
    pub fn clear(&mut self) {
        self.slots.clear();
    }

    fn apply<'a>(
        &mut self,
        index: usize,
        target: (Part, Property),
        value: Value,
        track: Option<&'a Track>,
        row_translation: f64,
        put: &mut impl FnMut(Change<'a>),
    ) {
        let (part, key) = target;
        let slot = self.slots.get(index).filter(|s| (s.0, s.1) == (part, key));
        let was_animated = slot.is_some_and(|s| s.3);
        if track.is_none() && was_animated {
            put(Change::Remove(part, key));
        }
        if slot.is_none_or(|s| s.2 != value)
            || track.is_none() && was_animated
            || part == Part::Row && row_translation != value.components[0]
        {
            put(Change::Set(part, key, value));
        }
        if let Some(track) = track {
            put(Change::Animate(track));
        }
        let entry = (part, key, value, track.is_some());
        if let Some(existing) = self.slots.get_mut(index) { *existing = entry } else { self.slots.push(entry) }
    }

    pub fn current(
        &mut self,
        scene: &Scene<'_>,
        motion: &SwipeMotion,
        row_translation: f64,
        mut put: impl FnMut(Change<'_>),
    ) {
        let mut i = 0;
        scene.emit(motion, |part, key, value| {
            self.apply(i, (part, key), value, None, row_translation, &mut put);
            i += 1;
        });
        self.slots.truncate(i);
    }

    pub fn settling<'a>(&mut self, sim: &'a Simulation, row_translation: f64, mut put: impl FnMut(Change<'a>)) {
        for (i, track) in sim.tracks.iter().enumerate() {
            self.apply(
                i,
                (track.part, track.property),
                track.last,
                track.animates().then_some(track),
                row_translation,
                &mut put,
            );
        }
        self.slots.truncate(sim.tracks.len());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attachment {
    RowFront,
    RowBack,
    AboveRow,
    BelowRow,
}

pub struct Attachments {
    pub strip: Attachment,
    pub surface: Attachment,
    pub surface_frame: Rect,
}

impl Attachments {
    pub fn new(
        masked_row: bool,
        has_contents: bool,
        origin: Point,
        size: crate::Size,
        inset: f64,
    ) -> Self {
        let follows = !masked_row && !has_contents;
        let base = if follows { Point::default() } else { origin };
        Self {
            strip: if masked_row { Attachment::AboveRow } else { Attachment::RowFront },
            surface: if follows { Attachment::RowBack } else { Attachment::BelowRow },
            surface_frame: Rect::new(
                base.x + inset,
                base.y + inset,
                max(0., size.width - 2. * inset),
                max(0., size.height - 2. * inset),
            ),
        }
    }

    pub fn scene<'a>(&self, layout: &'a SwipeLayout, origin: Point, surface: bool) -> Scene<'a> {
        Scene {
            layout,
            row: true,
            surface,
            strip_follows: self.strip == Attachment::RowFront,
            surface_follows: self.surface == Attachment::RowBack,
            origin,
        }
    }
}

#[derive(Default)]
pub struct NativePlacements {
    positions: Vec<(u64, f64)>,
}

impl NativePlacements {
    pub fn sync(&mut self, views: &[(u64, f64)], offset: f64, mut remove_animation: impl FnMut(u64)) -> bool {
        let changed = !self.positions.iter().map(|v| v.0).eq(views.iter().map(|v| v.0));
        if changed {
            for &(id, _) in &self.positions {
                if !views.iter().any(|v| v.0 == id) {
                    remove_animation(id);
                }
            }
        }
        self.positions.clear();
        self.positions.extend(views.iter().map(|&(id, x)| (id, x - offset)));
        changed
    }

    pub fn place(&self, offset: f64, mut placed_y: impl FnMut(u64) -> Option<f64>, mut put: impl FnMut(u64, Point)) {
        for &(id, base) in &self.positions {
            if let Some(y) = placed_y(id) {
                put(id, Point { x: base + offset, y });
            }
        }
    }
}
