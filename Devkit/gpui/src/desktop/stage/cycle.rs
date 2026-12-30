use super::{Fill, Frame, Group, Item, Outline, Scene, Shape, Stage, Stop, damage, stage, visible_tail};
use crate::desktop::{group::{self, Held}, panes, text::{Letters, ShownLines}, window::staged_at};
use gpui::{AnyElement, App, AppContext, Bounds, Context, Entity, Hsla, IntoElement, Pixels, Render, StyleRefinement, Styled, Window, canvas, rgba};
use safer_ffi::prelude::*;
use std::{cell::{Cell, RefCell}, collections::VecDeque, ops::Range, rc::Rc, sync::Arc};

const LONGEST: usize = 64;
const MAX_SHIFT: usize = 8;
const NEAR: usize = 16;
const MIN_STILL: usize = 4;
const MAX_BUCKET: u32 = 8;
const NONE_U32: u32 = u32::MAX;
const STRIDE: usize = MIN_STILL;
const MAX_SCRATCH_ITEMS: usize = 4096;
const MAX_SCRATCH_SLOTS: usize = 8192;

#[derive(Default)]
struct AnchorScratch {
    sample_hashes: Vec<u64>,
    slots: Vec<Slot>,
    next: Vec<u32>,
    found: Vec<Run>,
}

impl AnchorScratch {
    fn trim(&mut self) {
        if self.sample_hashes.capacity() > MAX_SCRATCH_ITEMS {
            self.sample_hashes = Vec::new();
        }
        if self.slots.capacity() > MAX_SCRATCH_SLOTS {
            self.slots = Vec::new();
        }
        if self.next.capacity() > MAX_SCRATCH_ITEMS {
            self.next = Vec::new();
        }
        if self.found.capacity() > MAX_SCRATCH_ITEMS {
            self.found = Vec::new();
        }
    }
}

thread_local! {
    static ANCHOR_SCRATCH: RefCell<AnchorScratch> = RefCell::default();
}
const MIN_TEXTS: usize = 8;
const TEXT_WORK: usize = 4;
const PIECE_WORK: usize = 64;
const SMALL_PIECE_WORK: usize = 16;
const MAX_CUTS: usize = 16;
const MAX_PIECES: usize = 64;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Cycle {
    start: usize,
    len: usize,
    ahead: f64,
    every: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Cycling {
    pub(super) item: usize,
    key: u64,
    pub(super) shown: Bounds<Pixels>,
    cycle: Cycle,
}

impl Cycle {
    fn turn(&self, time: f64) -> f64 {
        ((time + self.ahead) / self.every).floor()
    }

    fn color(&self, colors: &[u32], time: f64) -> u32 {
        colors[self.start..][..self.len][self.turn(time).rem_euclid(self.len as f64) as usize]
    }
}

impl Cycling {
    pub(super) fn items(&self) -> Range<usize> {
        self.item..self.item.saturating_add(1)
    }

    pub(super) fn color(&self, colors: &[u32], time: f64) -> Hsla {
        rgba(self.cycle.color(colors, time)).into()
    }
}

impl Stage {
    pub(super) fn push_path(&mut self, outline: Outline, fill: Fill) {
        let (at, key, area, cycle) = (self.frame.items.len(), outline.key, outline.area, self.cycle.take());
        let style = outline.contours.style;
        self.push(None, Shape::Path(outline, fill));
        self.keep_arc(at, key, style, fill);
        if let Some(cycle) = cycle && let Some(item) = self.frame.items.get(at) {
            self.frame.cycles.push(Cycling { item: at, key, shown: area.intersect(&item.clip), cycle });
        }
    }

    fn plays(&self) -> bool {
        let Frame { items, colors, cycles, .. } = &self.frame;
        let (mut at, mut depth) = (0, 0);
        cycles.iter().all(|cycling| {
            depth = depth_after(items.get(at..cycling.item).unwrap_or_default(), depth);
            at = cycling.item;
            match items.get(at) {
                Some(Item { clip, shape: Shape::Path(outline, Fill::Solid(color)), .. }) => {
                    let is_whole = cycling.shown.intersect(clip) == cycling.shown;
                    depth == 0 && is_whole && outline.key == cycling.key && *color == cycling.color(colors, staged_at()) && !self.layers.reads_item(at, &outline.area)
                }
                _ => false,
            }
        })
    }

    pub(super) fn take_turns(&mut self, is_refused: bool) -> bool {
        if is_refused {
            self.frame.cycles.clear();
            self.frame.arcs.clear();
        }
        !(self.frame.cycles.is_empty() && self.frame.arcs.is_empty())
    }

    pub(super) fn put_cycles(&mut self, scene: &Scene) -> Option<f64> {
        let (first, colors, time) = (self.frame.items.len() - scene.items().len(), self.frame.colors.len(), staged_at());
        let is_free = !self.parts.is_open() && !self.layers.is_open();
        self.frame.colors.extend_from_slice(scene.colors());
        for cycling in scene.cycles() {
            let item = first + cycling.item;
            if let Some(Item { clip, shape: Shape::Path(outline, fill), .. }) = self.frame.items.get_mut(item) {
                let cycle = Cycle { start: colors + cycling.cycle.start, ..cycling.cycle };
                let turned = Cycling { item, key: outline.key, shown: outline.area.intersect(clip), cycle };
                *fill = Fill::Solid(turned.color(&self.frame.colors, time));
                self.frame.cycles.extend(is_free.then_some(turned));
            }
        }
        next_turn(scene.cycles(), time).filter(|_| !is_free).map(|at| (at - time).max(0.001))
    }

    pub(super) fn end_cycles(&mut self) -> Option<f64> {
        self.cycle = None;
        if self.plays() {
            return None;
        }
        let cycles = self.frame.cycles.iter().filter(|cycle| {
            !self.frame.is_behind(&cycle.items())
                || !matches!(self.frame.items.get(cycle.item), Some(Item { shape: Shape::Path(path, _), .. }) if path.key == cycle.key)
        });
        let next = next_turn(cycles, staged_at());
        self.frame.cycles.clear();
        self.frame.arcs.clear();
        next
    }
}

pub(super) fn depth_after(items: &[Item], depth: usize) -> usize {
    items.iter().fold(depth, |depth, item| match item.shape {
        Shape::Group(Group::Keep { .. }, _) => depth + 1,
        Shape::Group(group, _) => depth.saturating_sub(group.reads()),
        _ => depth,
    })
}

fn next_turn<'a>(cycles: impl IntoIterator<Item = &'a Cycling>, time: f64) -> Option<f64> {
    cycles.into_iter().map(|Cycling { cycle, .. }| (cycle.turn(time) + 1.) * cycle.every - cycle.ahead).reduce(f64::min)
}

impl Frame {
    pub(super) fn covered_prefix(&self, parts: &[super::part::Part], scale: f32) -> usize {
        if self.cycles.is_empty() && self.arcs.is_empty() && parts.is_empty() && !damage::SHOWS_DAMAGE.get() {
            return 0;
        }
        let shown = visible_tail(&self.items, self.viewport, scale);
        let start = self.items.len() - shown.len();
        if start == 0 || !shown[0].covers_viewport(self.viewport, scale) || parts.iter().any(|part| part.items.contains(&start)) {
            return 0;
        }
        start
    }
}

impl Scene {
    pub(super) fn now(&self) -> Self {
        let mut scene = self.clone();
        scene.time = staged_at();
        scene
    }

    fn cycles(&self) -> &[Cycling] {
        self.frame.as_deref().map_or(&[], |f| f.cycles.as_slice())
    }

    pub(super) fn colors(&self) -> &[u32] {
        self.frame.as_deref().map_or(&[], |f| f.colors.as_slice())
    }

    pub(super) fn cycles_in(&self, range: &Range<usize>) -> &[Cycling] {
        let at = |item| self.cycles().partition_point(|cycling| cycling.item < item);
        &self.cycles()[at(range.start)..at(range.end)]
    }

    pub(super) fn items_alike(&self, other: &Self) -> bool {
        let (items, others) = (self.items(), other.items());
        if self.cycles().is_empty() {
            return items == others;
        }
        let mut turning = self.cycles().iter().peekable();
        items.len() == others.len()
            && items.iter().zip(others).enumerate().all(|(at, (a, b))| match (&a.shape, &b.shape) {
                (Shape::Path(line, _), Shape::Path(other, _)) if turning.next_if(|cycling| cycling.item == at).is_some() => {
                    a.clip == b.clip && a.curve == b.curve && line == other
                }
                _ => a == b,
            })
    }

    pub(super) fn cycles_alike(&self, other: &Self) -> bool {
        self.cycles() == other.cycles()
            && self.colors() == other.colors()
            && self.cycles().iter().all(|Cycling { cycle, .. }| cycle.turn(self.time) == cycle.turn(other.time))
    }

    pub(super) fn hidden(&self) -> usize {
        self.frame.as_deref().map_or(0, |frame| frame.hidden)
    }

    pub(super) fn visible_cycles(&self) -> impl Iterator<Item = &Cycling> {
        self.cycles().iter().filter(|cycling| !self.is_behind(&cycling.items()))
    }

    pub fn is_still(&self) -> bool {
        !self.handing_over() && !self.scrolling() && self.next_thumb().is_none() && self.visible_cycles().next().is_none() && self.arcs().iter().all(|arc| self.is_behind(&(arc.item..arc.item + 1))) && !self.has_parts()
    }

    pub fn next_turn(&self) -> Option<f64> {
        next_turn(self.visible_cycles(), self.time).into_iter().chain(self.next_part(false)).chain(self.next_thumb()).reduce(f64::min)
    }

    pub fn turns_by(&self, time: f64) -> bool {
        self.advancing() || self.scrolling() || self.next_thumb().is_some_and(|due| due <= time) || self.visible_cycles().any(|Cycling { cycle, .. }| cycle.turn(time) > cycle.turn(self.time))
            || [true, false].into_iter().filter_map(|follows| self.next_part(follows)).any(|due| due <= time)
    }

    fn visible_start(&self, scale: f32) -> usize {
        self.frame.as_deref().map_or(0, |frame| frame.items.len() - visible_tail(&frame.items, frame.viewport, scale).len())
    }

    fn turning(&self) -> Vec<Range<usize>> {
        let mut turning: Vec<Range<usize>> = Vec::new();
        let mut moving: Vec<_> = self.visible_cycles().map(Cycling::items).chain(self.visible_parts().map(|part| part.items.clone())).collect();
        if let Some(scroll) = &self.scroll { moving.push(scroll.range()); }
        moving.sort_by_key(|items| items.start);
        for items in moving {
            match turning.last_mut() {
                Some(last) if items.start < last.end + MIN_STILL && self.items().get(last.end..items.start).is_none_or(|between| between.iter().all(is_plain)) => {
                    last.end = last.end.max(items.end);
                }
                _ => turning.push(items),
            }
        }
        turning
    }
}

fn is_plain_shape(shape: &Shape) -> bool {
    match shape {
        Shape::Quad(..) | Shape::Shadow(..) | Shape::Path(..) | Shape::Text(..) | Shape::Image(_) | Shape::Specks(_) | Shape::Turned(_) => true,
        Shape::Glass(_) | Shape::Blend(..) | Shape::Pattern(_) | Shape::Backdrop(_) => true,
        Shape::Masked(inner, _) => is_plain_shape(inner),
        _ => false,
    }
}

fn is_plain(item: &Item) -> bool {
    is_plain_shape(&item.shape)
}

fn has_groups(items: &[Item]) -> bool {
    items.iter().any(|item| matches!(item.shape, Shape::Group(..)))
}

fn group_pairs(items: &[Item]) -> Vec<(usize, usize)> {
    let (mut open, mut pairs) = (Vec::new(), Vec::new());
    for (at, item) in items.iter().enumerate() {
        match &item.shape {
            Shape::Group(Group::Keep { .. }, _) => open.push(at),
            Shape::Group(group, _) => {
                let from = open.len().saturating_sub(group.reads());
                pairs.extend(open.drain(from..).map(|open| (open, at)));
            }
            _ => {}
        }
    }
    pairs
}

fn is_outer_shadow(item: &Item) -> bool {
    matches!(&item.shape, Shape::Shadow(_, _, shadow) if !shadow.inset)
}

fn is_wide(item: &Item, viewport: Bounds<Pixels>, scale: f32) -> bool {
    let is_large = |bounds: Bounds<Pixels>| f32::from(bounds.size.width) * f32::from(bounds.size.height) * 2. >= f32::from(viewport.size.width) * f32::from(viewport.size.height);
    let may_be_large = match &item.shape {
        Shape::Text(..) | Shape::Group(..) => false,
        Shape::Quad(bounds, ..) => is_large(*bounds),
        _ => is_large(item.clip),
    };
    may_be_large && is_plain(item) && !is_outer_shadow(item) && is_large(damage::covered(item, scale))
}

fn work(item: &Item) -> usize {
    match &item.shape {
        Shape::Text(..) => TEXT_WORK,
        Shape::Row(row, _) => row.len() + row.texts * (TEXT_WORK - 1),
        _ => 1,
    }
}

fn has_many_texts(items: &[Item]) -> bool {
    let mut texts = 0;
    items.iter().any(|item| {
        texts += match &item.shape {
            Shape::Text(..) => 1,
            Shape::Row(row, _) => row.texts,
            _ => 0,
        };
        texts >= MIN_TEXTS
    })
}

#[derive(Clone, Copy)]
struct Diff<'a> {
    old: &'a [Item],
    old_stops: &'a [Stop],
    new: &'a [Item],
    new_stops: &'a [Stop],
    same_stops: bool,
}

impl<'a> Diff<'a> {
    fn new(shown: &'a Scene, scene: &'a Scene) -> Self {
        let (old_stops, new_stops) = (shown.stops(), scene.stops());
        Self { old: shown.items(), old_stops, new: scene.items(), new_stops, same_stops: old_stops == new_stops }
    }

    fn fill_eq(self, a: &Fill, b: &Fill) -> bool {
        match (a, b) {
            (Fill::Gradient { angle: a1, start: s1, len: l1 }, Fill::Gradient { angle: a2, start: s2, len: l2 }) => {
                a1 == a2
                    && l1 == l2
                    && self.old_stops.get(*s1 as usize..*s1 as usize + usize::from(*l1))
                        == self.new_stops.get(*s2 as usize..*s2 as usize + usize::from(*l2))
            }
            _ => a == b,
        }
    }

    fn shape_eq(self, a: &Shape, b: &Shape) -> bool {
        match (a, b) {
            (Shape::Quad(b1, r1, f1, e1, c1), Shape::Quad(b2, r2, f2, e2, c2)) => {
                b1 == b2 && r1 == r2 && e1 == e2 && c1 == c2 && self.fill_eq(f1, f2)
            }
            (Shape::Path(o1, f1), Shape::Path(o2, f2)) => o1 == o2 && self.fill_eq(f1, f2),
            (Shape::Blend(m1, b1, r1, f1), Shape::Blend(m2, b2, r2, f2)) => {
                m1 == m2 && b1 == b2 && r1 == r2 && self.fill_eq(f1, f2)
            }
            (Shape::Masked(s1, m1), Shape::Masked(s2, m2)) => m1 == m2 && self.shape_eq(s1, s2),
            _ => a == b,
        }
    }

    fn items_eq(self, a: &Item, b: &Item) -> bool {
        if self.same_stops {
            a == b
        } else {
            a.clip == b.clip && a.curve == b.curve && self.shape_eq(&a.shape, &b.shape)
        }
    }

    fn eq(self, i: usize, j: usize) -> bool {
        self.items_eq(&self.old[i], &self.new[j])
    }

    fn matches_run(self, so: usize, sn: usize, old_end: usize, new_end: usize) -> bool {
        so + MIN_STILL <= old_end
            && sn + MIN_STILL <= new_end
            && (0..MIN_STILL).all(|k| self.eq(so + k, sn + k))
    }

    fn alike(self, old: Range<usize>, new: Range<usize>) -> usize {
        old.zip(new).take_while(|&(i, j)| self.eq(i, j)).count()
    }

    fn find_local_sync(self, old_rem: Range<usize>, new_rem: Range<usize>, allow_from_end: bool) -> Option<(usize, usize)> {
        let from_end = |sn: usize| allow_from_end.then(|| (sn + self.old.len()).checked_sub(self.new.len())).flatten();
        let limit = (new_rem.start + MAX_SHIFT + 1).min(new_rem.end);
        (new_rem.start..limit).find_map(|sn| {
            let step = sn - new_rem.start;
            let base = old_rem.start + step;
            let is_alike = |&so: &usize| {
                old_rem.contains(&so)
                    && !(so > old_rem.start && self.eq(so - 1, sn))
                    && if so == base && step <= MIN_STILL {
                        self.eq(so, sn)
                    } else {
                        self.matches_run(so, sn, old_rem.end, new_rem.end)
                    }
            };
            nearby(base, MAX_SHIFT).chain(from_end(sn)).find(is_alike).map(|so| (so, sn))
        })
    }

    fn fill_local_runs(self, old_rem: Range<usize>, new_rem: Range<usize>, allow_from_end: bool, runs: &mut Vec<Run>) {
        let (mut old, mut new) = (old_rem.start, new_rem.start);
        while old < old_rem.end && new < new_rem.end {
            let Some((so, sn)) = self.find_local_sync(old..old_rem.end, new..new_rem.end, allow_from_end) else {
                break;
            };
            let len = self.alike(so..old_rem.end, sn..new_rem.end);
            if len == 0 {
                break;
            }
            push_run(runs, Run { old: so..so + len, new: sn });
            (old, new) = (so + len, sn + len);
        }
    }

    fn append_anchored_runs(self, old_rem: Range<usize>, new_rem: Range<usize>, pieces: &[Piece], runs: &mut Vec<Run>) {
        let (old_start, old_end) = (old_rem.start, old_rem.end);
        let (new_start, new_end) = (new_rem.start, new_rem.end);
        let (m, n) = (old_end - old_start, new_end - new_start);
        if m < MIN_STILL || n < MIN_STILL || m > u32::MAX as usize {
            return;
        }
        let n_samp = (m - 1) / STRIDE + 1;
        let cap = (n_samp.saturating_mul(2)).next_power_of_two().max(16);
        let mask = cap - 1;
        let mut scratch = ANCHOR_SCRATCH.take();
        scratch.sample_hashes.clear();
        scratch.sample_hashes.extend(
            (0..n_samp).map(|k| hash_item(&self.old[old_start + k * STRIDE], self.old_stops)),
        );
        scratch.slots.clear();
        scratch.slots.resize(cap, Slot::EMPTY);
        scratch.next.clear();
        scratch.next.resize(n_samp, NONE_U32);
        scratch.found.clear();

        let (sample_hashes, slots, next, found) =
            (&scratch.sample_hashes, &mut scratch.slots, &mut scratch.next, &mut scratch.found);
        let mut has_overflow = false;
        for k in (0..n_samp).rev() {
            let h = sample_hashes[k];
            let mut idx = (h as usize) & mask;
            loop {
                let slot = &mut slots[idx];
                if slot.hash == 0 {
                    *slot = Slot { hash: h, head: k as u32, count: 1 };
                    break;
                }
                if slot.hash == h {
                    next[k] = slot.head;
                    slot.head = k as u32;
                    slot.count = slot.count.saturating_add(1);
                    if slot.count == MAX_BUCKET + 1 {
                        has_overflow = true;
                    }
                    break;
                }
                idx = (idx + 1) & mask;
            }
        }
        let lookup = |h: u64| -> Option<Slot> {
            let mut idx = (h as usize) & mask;
            loop {
                let slot = slots[idx];
                if slot.hash == 0 {
                    return None;
                }
                if slot.hash == h {
                    return Some(slot);
                }
                idx = (idx + 1) & mask;
            }
        };
        let overflow_pieces: Vec<(u64, usize)> = if has_overflow {
            let from = pieces.partition_point(|piece| piece.items.start < old_start);
            pieces[from..]
                .iter()
                .take_while(|piece| piece.items.end <= old_end)
                .filter(|piece| piece.items.len() >= MIN_STILL)
                .filter_map(|piece| {
                    let k = (piece.items.start - old_start).div_ceil(STRIDE);
                    let h = *sample_hashes.get(k)?;
                    lookup(h).filter(|slot| slot.count > MAX_BUCKET && slot.head as usize != k).map(|_| (h, old_start + k * STRIDE))
                })
                .collect()
        } else {
            Vec::new()
        };

        let mut overflow_budget = n.saturating_mul(MAX_BUCKET as usize);
        let mut prev_h = 0u64;
        for sn in new_start..new_end {
            let h = hash_item(&self.new[sn], self.new_stops);
            if let Some(slot) = lookup(h) {
                if slot.count <= MAX_BUCKET {
                    let mut cur = slot.head;
                    while cur != NONE_U32 {
                        let k = cur as usize;
                        let so = old_start + k * STRIDE;
                        cur = next[k];
                        if let Some(last) = found.last()
                            && sn < last.shown().end
                            && so >= last.old.start
                            && so - last.old.start == sn - last.new
                        {
                            continue;
                        }
                        if !self.eq(so, sn) {
                            continue;
                        }
                        let mut back = 0usize;
                        while back < STRIDE
                            && so > old_start + back
                            && sn > new_start + back
                            && self.eq(so - 1 - back, sn - 1 - back)
                        {
                            back += 1;
                        }
                        if back == STRIDE {
                            if has_overflow && lookup(sample_hashes[k - 1]).is_some_and(|prev| prev.count > MAX_BUCKET) {
                                let (mut bo, mut bn) = (so - STRIDE, sn - STRIDE);
                                let mut already = false;
                                while bo > old_start && bn > new_start && self.eq(bo - 1, bn - 1) {
                                    bo -= 1;
                                    bn -= 1;
                                    if (bo - old_start).is_multiple_of(STRIDE)
                                        && lookup(sample_hashes[(bo - old_start) / STRIDE]).is_none_or(|prev| prev.count <= MAX_BUCKET)
                                    {
                                        already = true;
                                        break;
                                    }
                                }
                                if !already {
                                    let fwd = self.alike(so + 1..old_end, sn + 1..new_end);
                                    let len = (so - bo) + 1 + fwd;
                                    if len >= MIN_STILL {
                                        found.push(Run { old: bo..bo + len, new: bn });
                                    }
                                }
                            }
                        } else {
                            let fwd = self.alike(so + 1..old_end, sn + 1..new_end);
                            let len = back + 1 + fwd;
                            if len >= MIN_STILL {
                                found.push(Run { old: so - back..so + 1 + fwd, new: sn - back });
                            }
                        }
                    }
                } else if overflow_budget > 0 && (sn == new_start || h != prev_h) {
                    let first_so = old_start + slot.head as usize * STRIDE;
                    let candidates = std::iter::once(first_so)
                        .chain(overflow_pieces.iter().filter_map(|&(ph, pso)| (ph == h).then_some(pso)));
                    for so in candidates {
                        if overflow_budget == 0 {
                            break;
                        }
                        overflow_budget -= 1;
                        if let Some(last) = found.last()
                            && sn < last.shown().end
                            && so >= last.old.start
                            && so - last.old.start == sn - last.new
                        {
                            continue;
                        }
                        if !self.eq(so, sn) {
                            continue;
                        }
                        let mut back = 0usize;
                        while back < STRIDE - 1
                            && so > old_start + back
                            && sn > new_start + back
                            && self.eq(so - 1 - back, sn - 1 - back)
                        {
                            back += 1;
                        }
                        let fwd = self.alike(so + 1..old_end, sn + 1..new_end);
                        let len = back + 1 + fwd;
                        overflow_budget = overflow_budget.saturating_sub(back + fwd);
                        if len >= MIN_STILL {
                            found.push(Run { old: so - back..so + 1 + fwd, new: sn - back });
                        }
                    }
                }
            }
            prev_h = h;
        }
        let chain = if found.is_empty() {
            Vec::new()
        } else {
            select_best_chain(found, old_start, m)
        };
        scratch.trim();
        ANCHOR_SCRATCH.set(scratch);
        if chain.is_empty() {
            return;
        }
        let (mut cur_old, mut cur_new) = (old_start, new_start);
        for run in chain {
            if cur_old < run.old.start && cur_new < run.new
                && (run.old.start - cur_old == run.new - cur_new || run.new - cur_new <= NEAR)
            {
                self.fill_local_runs(cur_old..run.old.start, cur_new..run.new, false, runs);
            }
            cur_old = run.old.end;
            cur_new = run.shown().end;
            push_run(runs, run);
        }
        if cur_old < old_end && cur_new < new_end
            && (old_end - cur_old == new_end - cur_new || new_end - cur_new <= NEAR)
        {
            self.fill_local_runs(cur_old..old_end, cur_new..new_end, false, runs);
        }
    }

    fn runs(self, pieces: &[Piece]) -> Vec<Run> {
        let (old_len, new_len) = (self.old.len(), self.new.len());
        let head = self.alike(0..old_len, 0..new_len);
        let tail = (1..=old_len.min(new_len) - head).take_while(|&k| self.eq(old_len - k, new_len - k)).count();
        let (old_end, new_end) = (old_len - tail, new_len - tail);
        let mut runs = vec![Run { old: 0..head, new: 0 }];
        let (mut old, mut new) = (head, head);
        while old < old_end && new < new_end {
            if let Some((so, sn)) = self.find_local_sync(old..old_end, new..new_end, true) {
                let len = self.alike(so..old_end, sn..new_end);
                if len == 0 {
                    break;
                }
                push_run(&mut runs, Run { old: so..so + len, new: sn });
                (old, new) = (so + len, sn + len);
            } else {
                self.append_anchored_runs(old..old_end, new..new_end, pieces, &mut runs);
                break;
            }
        }
        runs.push(Run { old: old_end..old_len, new: new_end });
        runs
    }
}

#[derive(Clone, Copy)]
struct Slot {
    hash: u64,
    head: u32,
    count: u32,
}

impl Slot {
    const EMPTY: Self = Self { hash: 0, head: NONE_U32, count: 0 };
}

fn push_run(runs: &mut Vec<Run>, run: Run) {
    if run.old.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut()
        && !last.old.is_empty()
        && last.old.end == run.old.start
        && last.shown().end == run.new
    {
        last.old.end = run.old.end;
    } else {
        runs.push(run);
    }
}

fn select_best_chain(found: &[Run], old_start: usize, old_span: usize) -> Vec<Run> {
    if found.len() <= 1 {
        return found.iter().map(|r| Run { old: r.old.clone(), new: r.new }).collect();
    }
    let k = found.len();
    let mut events: Vec<(usize, u8, u32)> = Vec::with_capacity(k * 2);
    for (idx, run) in found.iter().enumerate() {
        events.push((run.shown().end, 0, idx as u32));
        events.push((run.new, 1, idx as u32));
    }
    events.sort_unstable();
    let mut bit = vec![(0usize, NONE_U32); old_span + 2];
    let mut dp = vec![0usize; k];
    let mut prev = vec![NONE_U32; k];
    let mut trim = vec![0usize; k];
    let mut recent: Vec<u32> = Vec::with_capacity(8);
    let mut best_end = 0usize;
    let mut best_weight = 0usize;

    for (_, kind, idx_u32) in events {
        let j = idx_u32 as usize;
        if kind == 0 {
            let mut i = (found[j].old.end - old_start) + 1;
            let val = (dp[j], idx_u32);
            while i < bit.len() {
                if val.0 > bit[i].0 {
                    bit[i] = val;
                }
                i += 1usize << i.trailing_zeros();
            }
        } else {
            let rj = &found[j];
            let rj_len = rj.old.len();
            let mut i = (rj.old.start - old_start) + 1;
            let mut best = (0usize, NONE_U32);
            while i > 0 {
                if bit[i].0 > best.0 {
                    best = bit[i];
                }
                i -= 1usize << i.trailing_zeros();
            }
            let (mut total, mut pred, mut cut) = (best.0 + rj_len, best.1, 0usize);
            for &pi in &recent {
                let ri = &found[pi as usize];
                if ri.old.start < rj.old.start
                    && ri.new < rj.new
                    && ri.old.end < rj.old.end
                    && ri.shown().end < rj.shown().end
                {
                    let ov = ri.old.end.saturating_sub(rj.old.start).max(ri.shown().end.saturating_sub(rj.new));
                    if ov > 0 && ov < rj_len {
                        let cand = dp[pi as usize] + (rj_len - ov);
                        if cand > total {
                            (total, pred, cut) = (cand, pi, ov);
                        }
                    }
                }
            }
            dp[j] = total;
            prev[j] = pred;
            trim[j] = cut;
            let shift_j = rj.old.start.abs_diff(rj.new);
            let shift_best = found[best_end].old.start.abs_diff(found[best_end].new);
            if total > best_weight || (total == best_weight && shift_j < shift_best) {
                best_weight = total;
                best_end = j;
            }
            if recent.len() == 8 {
                recent.remove(0);
            }
            recent.push(idx_u32);
        }
    }

    let mut chosen = Vec::new();
    let mut cur = best_end as u32;
    while cur != NONE_U32 {
        let idx = cur as usize;
        let cut = trim[idx];
        let run = &found[idx];
        chosen.push(Run { old: run.old.start + cut..run.old.end, new: run.new + cut });
        cur = prev[idx];
    }
    chosen.reverse();
    chosen
}

#[inline]
fn f32_bits(v: f32) -> u32 {
    if v == 0. { 0 } else { v.to_bits() }
}

#[inline]
fn pack2(a: f32, b: f32) -> u64 {
    (u64::from(f32_bits(a)) << 32) | u64::from(f32_bits(b))
}

#[inline]
fn mix64(a: u64, b: u64) -> u64 {
    (a ^ b).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

#[inline]
fn hash_fill(fill: &Fill, stops: &[Stop]) -> u64 {
    match fill {
        Fill::Solid(c) => mix64(pack2(c.h, c.s), pack2(c.l, c.a)),
        Fill::FadeSheet { color: c, children } => mix64(pack2(c.h, c.a), u64::from(*children) ^ 0x2000_0001),
        Fill::Gradient { angle, start, len } => {
            let mut h = mix64(u64::from(f32_bits(*angle)), u64::from(*len) ^ 0x3000_0003);
            if let Some(first) = stops.get(*start as usize) {
                h = mix64(h, pack2(first.0, first.1.h) ^ pack2(first.1.l, first.1.a));
            }
            h
        }
    }
}

#[inline]
fn hash_shape(shape: &Shape, stops: &[Stop]) -> u64 {
    match shape {
        Shape::Row(row, offset) => mix64(
            Rc::as_ptr(row) as usize as u64 ^ 14,
            pack2(f32::from(offset.x), f32::from(offset.y)),
        ),
        Shape::Quad(b, _, fill, _, _) => {
            let p0 = pack2(f32::from(b.origin.x), f32::from(b.origin.y));
            let p1 = pack2(f32::from(b.size.width), f32::from(b.size.height));
            mix64(mix64(p0 ^ 1, p1), hash_fill(fill, stops))
        }
        Shape::Text(id, line, x, y, ..) => {
            mix64((u64::from(*id) << 32) | u64::from(*line), pack2(*x, *y) ^ 2)
        }
        Shape::Path(outline, fill) => mix64(outline.key ^ 3, hash_fill(fill, stops)),
        Shape::Shadow(b, _, s) => {
            let p0 = pack2(f32::from(b.origin.x), f32::from(b.origin.y));
            let p1 = pack2(f32::from(b.size.width), f32::from(b.size.height));
            mix64(mix64(p0 ^ 4, p1), pack2(f32::from(s.blur_radius), s.color.a))
        }
        Shape::Image(d) => {
            let p0 = pack2(f32::from(d.bounds.origin.x), f32::from(d.bounds.origin.y));
            mix64(p0 ^ 5, Arc::as_ptr(&d.data) as usize as u64)
        }
        Shape::Group(g, b) => {
            let p0 = pack2(f32::from(b.origin.x), f32::from(b.origin.y));
            let p1 = pack2(f32::from(b.size.width), f32::from(b.size.height));
            let tag = match *g {
                Group::Keep { clears } => 10 + u64::from(clears),
                Group::Mask => 12,
                Group::Over(o) => 13 ^ (u64::from(f32_bits(o)) << 8),
                Group::Cross(o) => 14 ^ (u64::from(f32_bits(o)) << 8),
                Group::Erase => 15,
                Group::Outside => 16,
                Group::Mix(_, o) => 17 ^ (u64::from(f32_bits(o)) << 8),
                Group::Blur(s) => 18 ^ (u64::from(f32_bits(s)) << 8),
            };
            mix64(mix64(p0 ^ 6, p1), tag)
        }
        Shape::Blend(_, b, _, fill) => {
            let p0 = pack2(f32::from(b.origin.x), f32::from(b.origin.y));
            mix64(p0 ^ 7, hash_fill(fill, stops))
        }
        Shape::Backdrop(bd) => {
            let p0 = pack2(f32::from(bd.bounds.origin.x), f32::from(bd.bounds.origin.y));
            let p1 = pack2(f32::from(bd.bounds.size.width), f32::from(bd.bounds.size.height));
            mix64(p0 ^ 8, p1)
        }
        Shape::Glass(g) => {
            let b = &g.effect.bounds;
            let p0 = pack2(b.origin.x.as_f32(), b.origin.y.as_f32());
            let p1 = pack2(b.size.width.as_f32(), b.size.height.as_f32());
            mix64(p0 ^ 9, p1)
        }
        Shape::Pattern(p) => {
            let p0 = pack2(f32::from(p.bounds.origin.x), f32::from(p.bounds.origin.y));
            mix64(p0 ^ 10, Rc::as_ptr(&p.picture) as usize as u64)
        }
        Shape::Turned(t) => mix64(t.id ^ 11, Rc::as_ptr(&t.picture) as usize as u64),
        Shape::Masked(inner, bands) => mix64(bands.len() as u64 ^ 12, hash_shape(inner, stops)),
        Shape::Specks(s) => {
            let first = s.first().map_or(0, |sp| pack2(sp.x, sp.y) ^ u64::from(sp.color));
            mix64(s.len() as u64 ^ 13, first)
        }
    }
}

#[inline]
fn hash_item(item: &Item, stops: &[Stop]) -> u64 {
    let h = hash_shape(&item.shape, stops);
    let x = h ^ (h >> 32);
    if x == 0 { 1 } else { x }
}

fn nearby(base: usize, most: usize) -> impl Iterator<Item = usize> {
    std::iter::once(base).chain((1..=most).flat_map(move |by| [Some(base + by), base.checked_sub(by)]).flatten())
}

struct Run {
    old: Range<usize>,
    new: usize,
}

impl Run {
    fn place(&self, items: &Range<usize>) -> Option<Range<usize>> {
        let is_inside = items.start >= self.old.start && items.end <= self.old.end;
        is_inside.then(|| self.new + items.start - self.old.start..self.new + items.end - self.old.start)
    }

    fn shown(&self) -> Range<usize> {
        self.new..self.new + self.old.len()
    }
}

struct Still {
    scene: Rc<Scene>,
    items: Range<usize>,
    letters: Rc<RefCell<Letters>>,
    held: Held,
}

impl Render for Still {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (scene, items, letters, held) = (self.scene.clone(), self.items.clone(), self.letters.clone(), self.held.clone());
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                panes::enter(window);
                damage::painted(&items);
                let mut letters = letters.borrow_mut();
                letters.begin_frame();
                group::hold(&held, || scene.paint_items(items, &mut letters, window, cx));
                letters.end_frame();
            },
        )
        .size_full()
    }
}

struct Piece {
    items: Range<usize>,
    hidden: usize,
    view: Option<Entity<Still>>,
    letters: Rc<RefCell<Letters>>,
    held: Held,
    is_kept: bool,
}

impl Piece {
    fn visible(&self) -> Range<usize> {
        self.items.start + self.hidden..self.items.end
    }
}

fn lines_of(pieces: &[Piece]) -> Option<Rc<ShownLines>> {
    Letters::shown(pieces.iter().map(|piece| &*piece.letters))
}

struct Cutter<'a> {
    scene: Rc<Scene>,
    start: usize,
    scale: f32,
    moving: &'a [Range<usize>],
    pieces: Vec<Piece>,
    lines: Option<Rc<ShownLines>>,
    views: VecDeque<Entity<Still>>,
}

impl<'a> Cutter<'a> {
    fn new(scene: &Scene, moving: &'a [Range<usize>], scale: f32) -> Self {
        let mut still = scene.clone();
        still.parts.clear();
        Self { scene: Rc::new(still), start: scene.visible_start(scale), scale, moving, pieces: Vec::new(), lines: None, views: VecDeque::new() }
    }

    fn hidden(&self, items: &Range<usize>) -> usize {
        self.start.clamp(items.start, items.end) - items.start
    }

    fn view(&mut self, items: Range<usize>, cx: &mut App) {
        if items.is_empty() {
            return;
        }
        let hidden = self.hidden(&items);
        let letters: Rc<RefCell<_>> = Rc::new(self.lines.clone().map_or_else(Letters::default, Letters::after).into());
        let held = Held::default();
        let still = Still { scene: self.scene.clone(), items: items.start + hidden..items.end, letters: letters.clone(), held: held.clone() };
        let view = match self.views.pop_front() {
            Some(view) => {
                view.update(cx, |shown, cx| {
                    *shown = still;
                    cx.notify();
                });
                view
            }
            None => cx.new(|_| still),
        };
        self.pieces.push(Piece { items, hidden, view: Some(view), letters, held, is_kept: false });
    }

    fn follow(&mut self, gone: &[Piece]) {
        self.lines = lines_of(gone);
        self.views = gone.iter().filter_map(|piece| piece.view.clone()).collect();
    }

    fn keep(&mut self, piece: &Piece, items: Range<usize>, cx: &mut App) {
        let kept = Piece { items, hidden: piece.hidden, view: piece.view.clone(), letters: piece.letters.clone(), held: piece.held.clone(), is_kept: true };
        if let Some(view) = &kept.view {
            view.update(cx, |still, _| (still.scene, still.items) = (self.scene.clone(), kept.visible()));
        }
        self.pieces.push(kept);
    }

    fn split(&mut self, items: Range<usize>, most: usize, cx: &mut App) {
        let scene = self.scene.clone();
        let all = scene.items();
        let most = most.max(all[items.clone()].iter().map(work).sum::<usize>().div_ceil(MAX_CUTS));
        let (mut start, mut held) = (items.start, 0);
        let viewport = scene.frame.as_deref().map(|frame| frame.viewport).unwrap_or_default();
        for at in items.clone() {
            let is_wide = all.len() > PIECE_WORK && is_wide(&all[at], viewport, self.scale);
            if is_wide && at > start && !is_outer_shadow(&all[at - 1]) {
                self.view(start..at, cx);
                (start, held) = (at, 0);
            }
            held += work(&all[at]);
            if (is_wide || held >= most) && !is_outer_shadow(&all[at]) {
                self.view(start..at + 1, cx);
                (start, held) = (at + 1, 0);
            }
        }
        self.view(start..items.end, cx);
    }

    fn cut(&mut self, items: Range<usize>, runs: &[Run], cx: &mut App) {
        let mut start = items.start;
        let from_run = runs.partition_point(|run| run.shown().end < items.start);
        for run in runs[from_run..].iter().map(Run::shown).take_while(|run| run.start <= items.end) {
            let mut end = run.end.min(items.end);
            if end > run.start && end < items.end && is_outer_shadow(&self.scene.items()[end - 1]) {
                end -= 1;
            }
            let from = run.start.clamp(start, items.end);
            self.split(start..from, PIECE_WORK, cx);
            self.split(from..end.max(from), SMALL_PIECE_WORK, cx);
            start = end.max(from);
        }
        self.split(start..items.end, PIECE_WORK, cx);
    }

    fn fill(&mut self, items: Range<usize>, runs: &[Run], gone: &[Piece], cx: &mut App) {
        self.follow(gone);
        if self.lines.is_none() && has_many_texts(&self.scene.items()[items.clone()]) {
            self.lines = Some(Rc::default());
        }
        let mut start = items.start;
        for moving in self.moving.iter().filter(|moving| moving.start >= items.start && moving.end <= items.end) {
            self.cut(start..moving.start, runs, cx);
            let lines = self.lines.clone().filter(|_| self.scene.scroll.is_some());
            let letters = Rc::new(RefCell::new(lines.map_or_else(Letters::default, Letters::after)));
            self.pieces.push(Piece { items: moving.clone(), hidden: self.hidden(moving), view: None, letters, held: Held::default(), is_kept: false });
            start = moving.end;
        }
        self.cut(start..items.end, runs, cx);
    }

    fn join(&mut self, cx: &mut App) {
        let scene = self.scene.clone();
        let is_even = |piece: &Piece| piece.view.is_some() && (!piece.is_kept || !has_groups(&scene.items()[piece.items.clone()]));
        while self.pieces.len() > MAX_PIECES {
            let pairs = self.pieces.windows(2).enumerate().filter(|(_, pair)| pair.iter().all(is_even));
            let size = |pair: &[Piece]| (!pair.iter().all(|piece| piece.is_kept), pair[1].items.end - pair[0].items.start);
            let Some((at, _)) = pairs.min_by_key(|(_, pair)| size(pair)) else { return };
            let items = self.pieces[at].items.start..self.pieces[at + 1].items.end;
            self.lines = lines_of(&self.pieces[at..at + 2]);
            self.views.clear();
            self.view(items, cx);
            let joined = self.pieces.pop();
            self.pieces.splice(at..at + 2, joined);
        }
    }

    fn steps(self, gone: Vec<Held>, left: Vec<Bounds<Pixels>>) -> Steps {
        Steps { pieces: self.pieces, left: left.into(), gone: gone.into(), is_whole: false }
    }
}

fn prune_torn_groups_active(
    shown_pairs: &[(usize, usize)],
    pairs: &[(usize, usize)],
    active: &[(Range<usize>, usize, usize)],
    places: &mut [Option<Range<usize>>],
) {
    if pairs.is_empty() || active.is_empty() {
        return;
    }
    let locate = |places: &[Option<Range<usize>>], at: usize| -> Option<(usize, usize)> {
        let pos = active.partition_point(|(range, _, _)| range.end <= at);
        let (range, old_start, idx) = active.get(pos)?;
        (places[*idx].is_some() && range.contains(&at)).then(|| (*idx, old_start + at - range.start))
    };
    loop {
        let mut changed = false;
        for &(open, close) in pairs {
            let (a, b) = (locate(places, open), locate(places, close));
            let torn = match (a, b) {
                (None, None) => false,
                (Some((_, so)), Some((_, sc))) => shown_pairs.binary_search_by_key(&(sc, so), |&(o, c)| (c, o)).is_err(),
                _ => true,
            };
            if torn {
                if let Some((idx, _)) = a {
                    places[idx] = None;
                    changed = true;
                }
                if let Some((idx, _)) = b {
                    places[idx] = None;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
fn prune_torn_groups_pairs(
    shown_pairs: &[(usize, usize)],
    pairs: &[(usize, usize)],
    kept_starts: &[usize],
    places: &mut [Option<Range<usize>>],
) {
    let active: Vec<(Range<usize>, usize, usize)> = kept_starts
        .iter()
        .zip(places.iter())
        .enumerate()
        .filter_map(|(idx, (&old_start, place))| Some((place.clone()?, old_start, idx)))
        .collect();
    prune_torn_groups_active(shown_pairs, pairs, &active, places);
}

fn prune_torn_groups(shown: &[Item], items: &[Item], kept_pieces: &[Piece], places: &mut [Option<Range<usize>>]) {
    if !places.iter().any(Option::is_some) {
        return;
    }
    let pairs = group_pairs(items);
    if pairs.is_empty() {
        return;
    }
    let shown_pairs = group_pairs(shown);
    let active: Vec<(Range<usize>, usize, usize)> = kept_pieces
        .iter()
        .zip(places.iter())
        .enumerate()
        .filter_map(|(idx, (piece, place))| Some((place.clone()?, piece.items.start, idx)))
        .collect();
    prune_torn_groups_active(&shown_pairs, &pairs, &active, places);
}

pub struct Steps {
    pieces: Vec<Piece>,
    left: Cell<Vec<Bounds<Pixels>>>,
    gone: Cell<Vec<Held>>,
    is_whole: bool,
}

impl Steps {
    pub fn new(scene: &Scene, scale: f32, cx: &mut App) -> Self {
        Self::continuing(scene, None, scale, cx)
    }

    pub fn continuing(scene: &Scene, previous: Option<&Self>, scale: f32, cx: &mut App) -> Self {
        let moving = scene.turning();
        let mut cutter = Cutter::new(scene, &moving, scale);
        cutter.fill(0..scene.items().len(), &[], &[], cx);
        if let Some(lines) = previous.and_then(|steps| lines_of(&steps.pieces)) {
            for piece in cutter.pieces.iter().filter(|piece| piece.view.is_none()) {
                *piece.letters.borrow_mut() = Letters::after(lines.clone());
            }
        }
        cutter.steps(Vec::new(), Vec::new())
    }

    pub fn between(shown: &Scene, scene: &Scene, kept: Option<&Self>, scale: f32, cx: &mut App) -> Option<Self> {
        let items = scene.items();
        if items.is_empty() {
            return None;
        }
        let kept_pieces = kept.map_or(&[][..], |kept| &kept.pieces);
        let runs = Diff::new(shown, scene).runs(kept_pieces);
        let moving = scene.turning();
        let mut cutter = Cutter::new(scene, &moving, scale);
        let mut places: Vec<Option<Range<usize>>> = {
            let mut runs = runs.iter().peekable();
            kept_pieces.iter().map(|piece| {
                while runs.next_if(|run| run.old.end < piece.items.end).is_some() {}
                let place = runs.peek().filter(|_| piece.view.is_some())?.place(&piece.items)?;
                let is_still = moving.iter().all(|moving| moving.end <= place.start || moving.start >= place.end);
                (is_still && cutter.hidden(&place) == piece.hidden).then_some(place)
            }).collect()
        };
        prune_torn_groups(shown.items(), items, kept_pieces, &mut places);
        let gone_pictures = kept_pieces.iter().zip(&places).filter(|(_, place)| place.is_none()).map(|(piece, _)| piece.held.clone()).collect();
        let (mut start, mut gone) = (0, 0);
        for (at, place) in places.into_iter().enumerate() {
            let Some(place) = place else { continue };
            let piece = &kept_pieces[at];
            cutter.fill(start..place.start, &runs, &kept_pieces[gone..at], cx);
            (start, gone) = (place.end, at + 1);
            cutter.keep(piece, place, cx);
        }
        cutter.fill(start..items.len(), &runs, &kept_pieces[gone..], cx);
        cutter.join(cx);
        let mut left = kept.map(|kept| kept.left.take()).unwrap_or_default();
        left.extend(shown.places_outside(runs.iter().map(|run| run.old.clone())));
        Some(cutter.steps(gone_pictures, left))
    }

    pub fn whole(scene: &Scene, kept: Option<&Self>, scale: f32, cx: &mut App) -> Option<Self> {
        let (items, hidden) = (0..scene.items().len(), scene.visible_start(scale));
        has_many_texts(scene.items()).then(|| {
            let lines = kept.and_then(|kept| lines_of(&kept.pieces)).unwrap_or_default();
            let letters = Rc::new(RefCell::new(Letters::after(lines)));
            let held = Held::default();
            let still = Still { scene: Rc::new(scene.clone()), items: hidden..items.end, letters: letters.clone(), held: held.clone() };
            let piece = Piece { items, hidden, view: Some(cx.new(|_| still)), letters, held, is_kept: false };
            let gone: Vec<_> = kept.iter().flat_map(|kept| &kept.pieces).map(|piece| piece.held.clone()).collect();
            Self { pieces: vec![piece], left: Cell::default(), gone: gone.into(), is_whole: true }
        })
    }

    pub fn is_whole(&self) -> bool {
        self.is_whole
    }

    #[cfg(test)]
    pub fn shows_like_a_whole_frame(&self, scene: &Scene, scale: f32) -> bool {
        let shown = self.pieces.iter().flat_map(Piece::visible);
        shown.eq(scene.visible_start(scale)..scene.items().len())
    }

    pub fn prepaint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Vec<Option<AnyElement>> {
        self.pieces.iter().map(|piece| {
            let mut element = piece.view.clone()?.cached(StyleRefinement::default().size_full()).into_any_element();
            element.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
            Some(element)
        }).collect()
    }

    pub fn paint(&self, scene: &Scene, views: Vec<Option<AnyElement>>, window: &mut Window, cx: &mut App) {
        scene.show_cursor(window);
        group::begin_steps(self.gone.take().into_iter());
        for (piece, view) in self.pieces.iter().zip(views) {
            match view {
                Some(mut view) => view.paint(window, cx),
                None => {
                    let mut letters = piece.letters.borrow_mut();
                    letters.begin_frame();
                    group::hold(&piece.held, || scene.paint_items(piece.visible(), &mut letters, window, cx));
                    letters.end_frame();
                }
            }
        }
        let still = self.pieces.iter().filter(|piece| piece.view.is_some()).map(|piece| piece.visible().len()).sum();
        let moving = self.pieces.iter().filter(|piece| piece.view.is_none()).map(|piece| piece.items.clone());
        scene.mark_parts(still, moving, &self.left, window);
    }
}

#[ffi_export]
pub fn loom_path_cycle(colors: c_slice::Ref<'_, u32>, time: f64, every: f64) -> bool {
    cycle_path(&colors, time - staged_at(), every).is_some()
}

#[cfg(test)]
thread_local!(pub static REFUSES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

pub(super) fn cycle_path(colors: &[u32], ahead: f64, every: f64) -> Option<u32> {
    #[cfg(test)]
    if REFUSES.get() {
        return None;
    }
    stage(|s| {
        if s.parts.is_open()
            || s.layers.is_open()
            || s.blend.is_some()
            || !s.stops.is_empty()
            || !(1..=LONGEST).contains(&colors.len())
            || !ahead.is_finite()
            || !every.is_finite()
            || !(every > 0.)
        {
            return None;
        }
        let start = s.frame.colors.len();
        s.frame.colors.extend_from_slice(colors);
        let cycle = Cycle { start, len: colors.len(), ahead, every };
        s.cycle = Some(cycle);
        Some(cycle.color(&s.frame.colors, staged_at()))
    })
}

#[cfg(all(test, feature = "capture"))]
mod covers {
    use super::super::*;
    use crate::desktop::media::tests::exclusive;

    #[test]
    fn non_finite_period_is_rejected() {
        let _guard = exclusive();
        reset();
        begin(rect(0., 0., 120., 90.), 1.);
        loom_path_begin();
        loom_path_move(2., 2.);
        loom_path_line(12., 12.);
        let colors = [0xff0000ff, 0x00ff00ff];
        for every in [f64::NEG_INFINITY, f64::NAN, 0., -1., f64::INFINITY] {
            assert_eq!(super::cycle_path(&colors, 0., every), None);
        }
        loom_path_stroke(colors[0], 2., 1, 1);
        let scene = end();
        assert_eq!(scene.next_turn(), None);
        assert!(scene.is_still());
    }

    fn start() {
        begin(rect(0., 0., 120., 90.), 1.);
        loom_path_begin();
        loom_path_move(2., 2.);
        loom_path_line(12., 12.);
        let colors = [0xff0000ff, 0x00ff00ff, 0x0000ffff];
        assert!(loom_path_cycle(colors.as_slice().into(), 0., 0.125));
        loom_path_stroke(colors[0], 2., 1, 1);
    }

    fn cover(width: f32, radius: f32, color: u32) {
        loom_quad(0., 0., width, 90., radius, radius, radius, radius, color, 0., 0);
    }

    #[test]
    fn covered_cycle_needs_no_frame() {
        let _guard = exclusive();
        reset();
        start();
        cover(120., 0., 0x203040ff);
        let scene = end();
        assert_eq!(scene.next_turn(), None);
        assert!(scene.is_still());
        assert!(!scene.turns_by(scene.time + 1.));
    }

    extern "C" fn stop(_: u32, _: f64) -> f64 {
        -1.
    }

    #[test]
    fn only_motion_above_the_cover_runs() {
        let _guard = exclusive();
        reset();
        start();
        loom_part_begin();
        cover(20., 0., 0xffffffff);
        assert_ne!(loom_part_end(0., stop), 0);
        cover(120., 0., 0x203040ff);
        loom_part_begin();
        cover(10., 0., 0xffffffff);
        assert_ne!(loom_part_end(1., stop), 0);
        let scene = end();
        assert_eq!(scene.next_look(), None);
        assert_eq!(scene.next_turn(), Some(scene.time + 1.));
        assert!(!scene.turns_by(scene.time + 0.5));
        assert!(scene.step(scene.time + 0.5).is_some());
        assert!(scene.turns_by(scene.time + 1.));
    }

    #[test]
    fn an_uncovered_cycle_uses_the_elapsed_time() {
        let _guard = exclusive();
        reset();
        start();
        cover(120., 0., 0x203040ff);
        let covered = end();
        let later = covered.time + 0.625;
        assert!(!covered.turns_by(later));
        start();
        let shown = end().step(later).unwrap();
        assert_eq!(shown.cycles()[0].color(shown.colors(), later), rgba(0x0000ffff).into());
        assert_eq!(shown.next_turn(), Some(later + 0.125));
    }

    #[test]
    fn a_cover_that_can_show_the_cycle_keeps_it_running() {
        let _guard = exclusive();
        reset();
        for draw in [
            (|| cover(120., 24., 0x203040ff)) as fn(),
            || cover(120., 0., 0x203040aa),
            || cover(114., 0., 0x203040ff),
            || {
                assert!(loom_fade_begin());
                cover(120., 0., 0x203040ff);
                cover(15., 0., 0xffffff88);
                assert!(loom_fade_end(0.5));
            },
            || {
                assert!(loom_group_begin(0., 0., 120., 90., true));
                cover(120., 0., 0x203040ff);
                assert!(loom_group_end(1, 0.5));
            },
            || {
                loom_clip_push(8., 0., 112., 90.);
                cover(120., 0., 0x203040ff);
                loom_clip_pop();
            },
            || {
                assert!(soft::loom_turn_begin());
                cover(120., 0., 0x203040ff);
                assert!(soft::loom_turn_end(1., 0., 0., 1., 8., 0., 1.));
            },
            || {
                loom_part_begin();
                cover(120., 0., 0x203040ff);
                assert_ne!(loom_part_end(1., stop), 0);
            },
        ] {
            start();
            draw();
            let scene = end();
            assert!(scene.turns_by(scene.time + 0.125));
        }
    }

    #[test]
    fn a_removed_item_below_the_cover_leaves_no_mark() {
        let _guard = exclusive();
        reset();
        let old = SHOWS_DAMAGE.replace(true);
        begin(rect(0., 0., 120., 90.), 1.);
        cover(16., 0., 0xabcdefff);
        cover(120., 0., 0x203040ff);
        let scene = end();
        let gone = scene.places_outside(std::iter::once(1..2));
        let visible = scene.places_outside(std::iter::once(0..1));
        SHOWS_DAMAGE.set(old);
        assert!(gone.is_empty());
        assert_eq!(visible.len(), 1);
    }
}

#[cfg(all(test, feature = "capture"))]
mod diff_tests {
    use super::super::*;
    use super::{Diff, Steps, hash_item, prune_torn_groups_pairs};
    use crate::desktop::{group, media::tests::exclusive, stage::soft::{loom_turn_begin, loom_turn_end}};
    use gpui::{AnyWindowHandle, AppContext, Context, Entity, IntoElement, Render, Styled, TestAppContext, Window, canvas, px, size};
    use std::rc::Rc;

    const WIDE: f32 = 120.;
    const HIGH: f32 = 90.;

    #[derive(Clone, Copy)]
    enum Elem {
        Quad([f32; 4], f32, u32),
        Grad([f32; 4], f32, u32, u32, Option<u32>),
        Shadow([f32; 4], u32),
        Line([f32; 4], u32),
        ClipOpen([f32; 4]),
        ClipClose,
        FadeOpen,
        FadeClose(f32),
        GroupOpen([f32; 4]),
        GroupClose(f32),
        RoundOpen,
        RoundClose([f32; 4], f32),
        Turned([f32; 4], f32, u32),
        Speck(f32, f32, u32),
    }

    fn emit(elem: Elem) {
        match elem {
            Elem::Quad([x, y, w, h], r, color) => loom_quad(x, y, w, h, r, r, r, r, color, 0., 0),
            Elem::Grad([x, y, w, h], angle, a, b, mid) => {
                loom_gradient(angle);
                loom_gradient_stop(0., a);
                if let Some(m) = mid {
                    loom_gradient_stop(0.5, m);
                }
                loom_gradient_stop(1., b);
                loom_quad(x, y, w, h, 2., 2., 2., 2., 0, 0., 0);
            }
            Elem::Shadow([x, y, w, h], color) => loom_shadow(x, y, w, h, 4., 4., 4., 4., 0., 2., 6., 0., false, color),
            Elem::Line([x, y, w, h], color) => {
                loom_path_begin();
                loom_path_move(x, y);
                loom_path_line(x + w, y + h);
                loom_path_stroke(color, 2.5, 1, 1);
            }
            Elem::ClipOpen([x, y, w, h]) => loom_clip_push(x, y, w, h),
            Elem::ClipClose => loom_clip_pop(),
            Elem::FadeOpen => assert!(loom_fade_begin()),
            Elem::FadeClose(o) => {
                let _ = loom_fade_end(o);
            }
            Elem::GroupOpen([x, y, w, h]) => assert!(loom_group_begin(x, y, w, h, true)),
            Elem::GroupClose(o) => assert!(loom_group_end(1, o)),
            Elem::RoundOpen => loom_round_begin(),
            Elem::RoundClose([x, y, w, h], r) => loom_round_end(x, y, w, h, r, r, r, r, false),
            Elem::Turned([x, y, w, h], deg, color) => {
                let (sin, cos) = deg.to_radians().sin_cos();
                if loom_turn_begin() {
                    loom_quad(-w / 2., -h / 2., w, h, 0., 0., 0., 0., color, 0., 0);
                    let _ = loom_turn_end(cos, sin, -sin, cos, x + w / 2., y + h / 2., 1.);
                } else {
                    loom_quad(x, y, w, h, 1., 1., 1., 1., color, 0., 0);
                }
            }
            Elem::Speck(x, y, color) => {
                let specks = [LoomSpeck { x, y, w: 3., h: 3., color }, LoomSpeck { x: x + 4., y: y + 2., w: 2., h: 2., color }];
                loom_specks(specks.as_slice().into());
            }
        }
    }

    fn record_scene(elems: &[Elem], scale: f32) -> Scene {
        crate::desktop::glass::set_window_effects(true);
        begin(rect(0., 0., WIDE, HIGH), scale);
        loom_quad(0., 0., WIDE, HIGH, 0., 0., 0., 0., 0x18222dff, 0., 0);
        for &elem in elems {
            emit(elem);
        }
        end()
    }

    fn assert_runs_valid(shown: &Scene, scene: &Scene, runs: &[super::Run]) {
        let diff = Diff::new(shown, scene);
        let (mut prev_old, mut prev_new) = (0usize, 0usize);
        for run in runs {
            assert!(run.old.start >= prev_old, "old overlap: {prev_old} > {}", run.old.start);
            assert!(run.old.end <= shown.items().len(), "old oob");
            assert!(run.new >= prev_new, "new overlap: {prev_new} > {}", run.new);
            assert!(run.shown().end <= scene.items().len(), "new oob");
            for (o, n) in run.old.clone().zip(run.shown()) {
                assert!(diff.eq(o, n), "run mismatch at old={o}, new={n}");
            }
            prev_old = run.old.end;
            prev_new = run.shown().end;
        }
    }

    struct StepsView {
        scene: Scene,
        steps: Option<Rc<Steps>>,
    }

    impl Render for StepsView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (scene, steps) = (self.scene.clone(), self.steps.clone());
            canvas(
                move |bounds, window, cx| steps.map(|steps| (steps.prepaint(bounds, window, cx), steps)),
                move |_, stills, window, cx| match stills {
                    Some((views, steps)) => steps.paint(&scene, views, window, cx),
                    None => scene.paint(window, cx),
                },
            )
            .size_full()
        }
    }

    struct Harness {
        cx: TestAppContext,
        window: AnyWindowHandle,
        view: Entity<StepsView>,
        scale: f32,
        shown: Scene,
        steps: Option<Rc<Steps>>,
    }

    impl Harness {
        fn new(initial: Scene, scale: f32) -> Self {
            group::reset();
            let system = gpui_platform::current_text_system();
            let cx = TestAppContext::builder()
                .with_text_system(system)
                .with_renderer_factory(gpui_platform::current_headless_renderer)
                .build();
            let mut root = None;
            let mut initial_steps = None;
            let scene_clone = initial.clone();
            let window: AnyWindowHandle = cx
                .open_headless_window(size(px(WIDE), px(HIGH)), |_, cx| {
                    let steps = Rc::new(Steps::new(&scene_clone, scale, cx));
                    initial_steps = Some(steps.clone());
                    let view = cx.new(|_| StepsView { scene: scene_clone, steps: Some(steps) });
                    root = Some(view.clone());
                    view
                })
                .unwrap()
                .into();
            cx.platform().window(window).unwrap().simulate_scale_factor_change(scale);
            let mut this = Self { cx, window, view: root.unwrap(), scale, shown: initial, steps: initial_steps };
            this.draw();
            this
        }

        fn draw(&mut self) {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    window.draw(cx).clear(cx);
                })
                .unwrap();
        }

        fn step(&mut self, next: Scene, force_refresh: bool) -> (usize, Vec<u8>) {
            let before = painted_items();
            let runs = Diff::new(&self.shown, &next).runs(self.steps.as_deref().map_or(&[][..], |s| &s.pieces));
            assert_runs_valid(&self.shown, &next, &runs);
            let next_steps = self.cx.update(|cx| {
                let steps = Steps::between(&self.shown, &next, self.steps.as_deref(), self.scale, cx).map(Rc::new);
                if let Some(s) = &steps {
                    assert!(s.shows_like_a_whole_frame(&next, self.scale));
                }
                self.view.update(cx, |v, cx| {
                    v.scene = next.clone();
                    v.steps = steps.clone();
                    cx.notify();
                });
                steps
            });
            self.shown = next;
            self.steps = next_steps;
            self.cx
                .update_window(self.window, |_, window, cx| {
                    if force_refresh {
                        window.refresh();
                    }
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            let painted = painted_items() - before;
            let pixels = self
                .cx
                .update_window(self.window, |_, window, _| window.render_to_image().unwrap().into_bytes())
                .unwrap();
            (painted, pixels)
        }
    }

    fn verify_whole_frames(scenes: &[Scene], expected_pixels: &[Vec<u8>], scale: f32, label: &str) {
        group::reset();
        let system = gpui_platform::current_text_system();
        let mut cx = TestAppContext::builder()
            .with_text_system(system)
            .with_renderer_factory(gpui_platform::current_headless_renderer)
            .build();
        let mut root = None;
        let first = scenes[0].clone();
        let window: AnyWindowHandle = cx
            .open_headless_window(size(px(WIDE), px(HIGH)), |_, cx| {
                let view = cx.new(|_| StepsView { scene: first, steps: None });
                root = Some(view.clone());
                view
            })
            .unwrap()
            .into();
        let view = root.unwrap();
        cx.platform().window(window).unwrap().simulate_scale_factor_change(scale);
        for (step, (scene, got)) in scenes.iter().zip(expected_pixels).enumerate() {
            cx.update(|cx| {
                view.update(cx, |v, cx| {
                    v.scene = scene.clone();
                    v.steps = None;
                    cx.notify();
                });
            });
            let whole = cx
                .update_window(window, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    window.render_to_image().unwrap().into_bytes()
                })
                .unwrap();
            assert!(
                *got == whole,
                "{label} at scale {scale}, frame {step}: pixel diff ({} bytes differ)",
                got.iter().zip(&whole).filter(|(a, b)| a != b).count()
            );
        }
    }

    fn panel_grid(count: usize, y0: f32, salt: u32) -> Vec<Elem> {
        (0..count)
            .map(|i| {
                let x = (i % 15) as f32 * 7.5 + 2.;
                let y = y0 + (i / 15) as f32 * 5.;
                let color = 0x2040_60ff_u32.wrapping_add((i as u32 * 0x05_03_07 + salt) << 8) | 0xc0;
                if i % 11 == 5 {
                    Elem::Grad([x, y, 6., 4.], 90., color, 0x3390_ecff, None)
                } else if i % 13 == 7 {
                    Elem::Line([x, y, 5., 3.], color)
                } else {
                    Elem::Quad([x, y, 6., 4.], 1., color)
                }
            })
            .collect()
    }

    #[test]
    fn hash_item_agrees_with_items_eq_across_all_shapes() {
        let _guard = exclusive();
        reset();
        let build = |neg_zero: bool, extra_grad: bool| {
            let z = if neg_zero { -0.0_f32 } else { 0.0_f32 };
            begin(rect(z, z, WIDE, HIGH), 1.);
            if extra_grad {
                loom_gradient(45.);
                loom_gradient_stop(0., 0x112233ff);
                loom_gradient_stop(1., 0x445566ff);
                loom_quad(1., 1., 4., 4., 0., 0., 0., 0., 0, 0., 0);
            }
            loom_quad(10., z, 20., 12., z, 2., z, 2., 0x3390ecff, z, 0);
            loom_gradient(z);
            loom_gradient_stop(z, 0xff0000ff);
            loom_gradient_stop(0.5, 0x00ff00ff);
            loom_gradient_stop(1., 0x0000ffff);
            loom_quad(12., 14., 24., 16., 2., 2., 2., 2., 0, 0., 0);
            loom_shadow(8., 8., 30., 20., 4., 4., 4., 4., z, 2., 4., z, false, 0x00000080);
            loom_path_begin();
            loom_path_move(0., 4.);
            loom_path_line(20., 24.);
            loom_path_stroke(0xffaa00ff, 2., 1, 1);
            loom_blend(1, false);
            loom_quad(14., 14., 10., 10., z, z, z, z, 0x80ff80ff, 0., 0);
            assert!(loom_fade_begin());
            loom_quad(20., 20., 16., 12., 2., 2., 2., 2., 0x208020ff, 0., 0);
            loom_quad(24., 22., 16., 12., 2., 2., 2., 2., 0x802020ff, 0., 0);
            assert!(loom_fade_end(0.5));
            assert!(loom_group_begin(z, z, 60., 50., true));
            loom_quad(4., 4., 20., 20., 2., 2., 2., 2., 0x406080ff, 0., 0);
            assert!(loom_group_end(1, 0.75));
            let specks = [LoomSpeck { x: z, y: 2., w: 2., h: 2., color: 0xffffffff }];
            loom_specks(specks.as_slice().into());
            end()
        };
        let a = build(false, false);
        let b = build(true, true);
        let diff = Diff::new(&a, &b);
        assert!(!diff.same_stops);
        assert_eq!(a.items().len() + 1, b.items().len());
        for i in 0..a.items().len() {
            assert!(diff.eq(i, i + 1), "item {i} should match");
            assert_eq!(
                hash_item(&a.items()[i], a.stops()),
                hash_item(&b.items()[i + 1], b.stops()),
                "hash mismatch for equal item {i}"
            );
        }
        reset();
    }

    #[test]
    fn torn_group_fast_loop_matches_naive_reference() {
        let mut seed = 0x9e37_79b9_u32;
        let mut next = |most: usize| -> usize {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % most
        };
        let make_pairs = |n: usize, next: &mut dyn FnMut(usize) -> usize| -> Vec<(usize, usize)> {
            let mut open = Vec::new();
            let mut pairs = Vec::new();
            for at in 0..n {
                match next(5) {
                    0 | 1 => open.push(at),
                    2 if !open.is_empty() => {
                        let reads = if next(4) == 0 { 2 } else { 1 };
                        let from = open.len().saturating_sub(reads);
                        pairs.extend(open.drain(from..).map(|o| (o, at)));
                    }
                    _ => {}
                }
            }
            pairs
        };
        for case in 0..500 {
            let old_len = 20 + next(80);
            let new_len = 20 + next(80);
            let shown_pairs = make_pairs(old_len, &mut next);
            let pairs = make_pairs(new_len, &mut next);
            assert!(shown_pairs.windows(2).all(|w| (w[0].1, w[0].0) < (w[1].1, w[1].0)));
            let mut kept_starts = Vec::new();
            let mut places = Vec::new();
            let (mut o, mut n) = (0, 0);
            while o + 4 <= old_len && n + 4 <= new_len {
                let len = 1 + next(8).min(old_len - o).min(new_len - n);
                kept_starts.push(o);
                if next(3) != 0 {
                    places.push(Some(n..n + len));
                    n += len + next(4);
                } else {
                    places.push(None);
                    n += next(3);
                }
                o += len + next(3);
            }
            let mut expected = places.clone();
            loop {
                let shown_at = |at: usize| {
                    kept_starts
                        .iter()
                        .zip(&expected)
                        .find_map(|(&start, place)| place.as_ref().filter(|p| p.contains(&at)).map(|p| start + at - p.start))
                };
                let is_torn = |&&(open, close): &&(usize, usize)| match (shown_at(open), shown_at(close)) {
                    (None, None) => false,
                    (Some(o), Some(c)) => !shown_pairs.contains(&(o, c)),
                    _ => true,
                };
                let torn: Vec<usize> = pairs.iter().filter(is_torn).flat_map(|&(o, c)| [o, c]).collect();
                if torn.is_empty() {
                    break;
                }
                for place in &mut expected {
                    place.take_if(|p| torn.iter().any(|at| p.contains(at)));
                }
            }
            let mut actual = places;
            prune_torn_groups_pairs(&shown_pairs, &pairs, &kept_starts, &mut actual);
            assert_eq!(actual, expected, "case {case}");
        }
    }

    #[test]
    fn menu_or_banner_shift_with_concurrent_caret_keeps_interior_pieces() {
        let _guard = exclusive();
        reset();
        let header = panel_grid(40, 2., 1);
        let middle = panel_grid(240, 14., 77);
        let footer = panel_grid(36, 72., 200);
        let build = |menu_rows: usize, menu_step: u32, caret: bool| {
            let mut elems = header.clone();
            if menu_rows > 0 {
                elems.push(Elem::GroupOpen([10., 10., 60., 50.]));
                for r in 0..menu_rows {
                    elems.push(Elem::Quad([12., 12. + r as f32 * 2., 50., 1.8], 1., 0xee44_00ff_u32.wrapping_add((menu_step * 9 + r as u32) << 8) | 0xff));
                }
                elems.push(Elem::GroupClose(0.85));
            }
            elems.extend_from_slice(&middle);
            if caret {
                elems.push(Elem::Quad([100., 76., 2., 10.], 0., 0xff3b30ff));
            }
            elems.extend_from_slice(&footer);
            elems
        };
        let steps = [
            (0, 0, false),
            (22, 1, true),
            (24, 2, false),
            (26, 3, true),
            (18, 4, false),
            (0, 5, true),
            (24, 6, true),
            (0, 7, false),
        ];
        for scale in [1., 1.5, 2.] {
            let scenes: Vec<Scene> = steps.iter().map(|&(m, s, c)| record_scene(&build(m, s, c), scale)).collect();
            let mut harness = Harness::new(scenes[0].clone(), scale);
            let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
            let mut counts = Vec::new();
            for scene in &scenes[1..] {
                let (painted, img) = harness.step(scene.clone(), false);
                counts.push(painted);
                pixels.push(img);
            }
            drop(harness);
            verify_whole_frames(&scenes, &pixels, scale, "menu_with_caret");
            assert!(
                counts[0] < 160 && counts[1..].iter().all(|&c| c <= 35),
                "expected middle 240 items kept across shift > MAX_SHIFT + caret blink at {scale}, got {counts:?}"
            );
        }
        reset();
    }

    #[test]
    fn compensating_dual_edits_keep_shifted_middle() {
        let _guard = exclusive();
        reset();
        let prefix = panel_grid(32, 2., 3);
        let middle = panel_grid(220, 16., 55);
        let suffix = panel_grid(32, 74., 99);
        let make_box = |x: f32, n: usize, salt: u32| -> Vec<Elem> {
            (0..n).map(|i| Elem::Quad([x, 6. + i as f32 * 2., 18., 1.8], 0., 0x34c7_59ff_u32.wrapping_add((i as u32 + salt) << 8) | 0xff)).collect()
        };
        let build = |left_n: usize, right_n: usize, salt: u32| {
            let mut elems = prefix.clone();
            elems.extend(make_box(4., left_n, salt));
            elems.extend_from_slice(&middle);
            elems.extend(make_box(94., right_n, salt + 100));
            elems.extend_from_slice(&suffix);
            elems
        };
        let specs = [(20, 0, 1), (0, 20, 2), (20, 0, 3), (4, 16, 4), (16, 4, 5), (0, 20, 6)];
        for scale in [1., 2.] {
            let scenes: Vec<Scene> = specs.iter().map(|&(l, r, s)| record_scene(&build(l, r, s), scale)).collect();
            let mut harness = Harness::new(scenes[0].clone(), scale);
            let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
            let mut counts = Vec::new();
            for scene in &scenes[1..] {
                let (painted, img) = harness.step(scene.clone(), false);
                counts.push(painted);
                pixels.push(img);
            }
            drop(harness);
            verify_whole_frames(&scenes, &pixels, scale, "compensating_dual_edits");
            assert!(
                counts[1..].iter().all(|&c| c <= 65),
                "expected 220-item middle kept under compensating ±20 shifts at {scale}, got {counts:?}"
            );
        }
        reset();
    }

    #[test]
    fn long_scrolling_region_with_shift_and_second_edit_keeps_static_panels() {
        let _guard = exclusive();
        reset();
        let static_panel = panel_grid(180, 42., 31);
        let build = |scroll_n: usize, offset: f32, caret: bool| {
            let mut elems = Vec::new();
            for i in 0..scroll_n {
                elems.push(Elem::Quad([4. + (i % 8) as f32 * 12., 4. + (i / 8) as f32 * 6. + offset, 10., 4.], 1., 0x4488_ccff + ((i as u32) << 8)));
            }
            elems.push(Elem::FadeOpen);
            elems.extend_from_slice(&static_panel);
            elems.push(Elem::FadeClose(0.9));
            if caret {
                elems.push(Elem::Quad([108., 78., 2., 10.], 0., 0xffcc00ff));
            }
            elems
        };
        let specs = [(36, 0., false), (39, 1.5, true), (42, 3., false), (34, 4.5, true), (48, 6., false)];
        let scenes: Vec<Scene> = specs.iter().map(|&(n, o, c)| record_scene(&build(n, o, c), 1.5)).collect();
        let mut harness = Harness::new(scenes[0].clone(), 1.5);
        let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
        let mut counts = Vec::new();
        for scene in &scenes[1..] {
            let (painted, img) = harness.step(scene.clone(), false);
            counts.push(painted);
            pixels.push(img);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 1.5, "long_scroll_with_shift");
        assert!(
            counts[1..].iter().all(|&c| c <= 65),
            "expected 180-item static panel kept behind >NEAR scrolling region + shift + caret: {counts:?}"
        );
        reset();
    }

    #[test]
    fn duplicate_widget_at_opposite_end_does_not_skip_large_middle() {
        let _guard = exclusive();
        reset();
        let widget: Vec<Elem> = (0..6)
            .map(|i| Elem::Quad([80. + i as f32 * 5., 76., 4., 6.], 1., 0xff3b_30ff - ((i as u32) << 8)))
            .collect();
        let middle = panel_grid(180, 10., 17);
        let build = |front: bool, caret: bool| {
            let mut elems = Vec::new();
            if front {
                elems.extend_from_slice(&widget);
            }
            elems.extend_from_slice(&middle);
            elems.extend_from_slice(&widget);
            if caret {
                elems.push(Elem::Quad([2., 82., 2., 6.], 0., 0x00ff00ff));
            }
            elems
        };
        let specs = [(false, true), (true, false), (false, true), (true, true), (false, false)];
        let scenes: Vec<Scene> = specs.iter().map(|&(f, c)| record_scene(&build(f, c), 1.)).collect();
        let mut harness = Harness::new(scenes[0].clone(), 1.);
        let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
        let mut counts = Vec::new();
        for scene in &scenes[1..] {
            let (painted, img) = harness.step(scene.clone(), false);
            counts.push(painted);
            pixels.push(img);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 1., "duplicate_widget");
        assert!(
            counts[1..].iter().all(|&c| c <= 30),
            "duplicate widget should not skip 180-item middle: {counts:?}"
        );
        reset();
    }

    #[test]
    fn alternating_repeated_items_bound_the_total_length_of_overflow_matches() {
        let _guard = exclusive();
        reset();
        let pair = [
            Elem::Quad([10., 20., 40., 4.], 1., 0x3390ec80),
            Elem::Quad([20., 30., 40., 4.], 1., 0x1133aa80),
        ];
        let middle = pair.repeat(512);
        let mut shifted = panel_grid(24, 2., 22);
        shifted.extend_from_slice(&middle);
        shifted.push(Elem::Quad([100., 70., 3., 4.], 0., 0xff0000ff));
        let old = record_scene(&middle, 1.);
        let new = record_scene(&shifted, 1.);
        let runs = Diff::new(&old, &new).runs(&[]);
        assert_runs_valid(&old, &new, &runs);
        assert!(runs.iter().any(|run| run.old.len() == middle.len()));
        let scanned = super::ANCHOR_SCRATCH.with_borrow(|scratch| scratch.found.iter().map(|run| run.old.len()).sum::<usize>());
        assert!(scanned >= middle.len() && scanned <= new.items().len() * (super::MAX_BUCKET as usize + 1));
        reset();
    }

    #[test]
    fn repetitive_items_and_overflow_buckets_stay_exact_and_keep_runs() {
        let _guard = exclusive();
        reset();
        let repeated = vec![Elem::Quad([10., 20., 40., 4.], 1., 0x3390ec80); 60];
        let unique_tail = panel_grid(20, 40., 91);
        let build = |prefix_n: usize, caret: bool| {
            let mut elems = panel_grid(prefix_n, 2., 12);
            elems.extend_from_slice(&repeated);
            elems.extend_from_slice(&unique_tail);
            if caret {
                elems.push(Elem::Quad([100., 80., 3., 6.], 0., 0xff0000ff));
            }
            elems
        };
        let specs = [(0, false), (20, true), (0, true), (16, false), (20, false)];
        let scenes: Vec<Scene> = specs.iter().map(|&(p, c)| record_scene(&build(p, c), 1.)).collect();
        let mut harness = Harness::new(scenes[0].clone(), 1.);
        let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
        let mut counts = Vec::new();
        for scene in &scenes[1..] {
            let (painted, img) = harness.step(scene.clone(), false);
            counts.push(painted);
            pixels.push(img);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 1., "repetitive_overflow");
        assert!(
            counts[1..].iter().all(|&c| c <= 45),
            "overflowed repeated run + suffix should stay cached: {counts:?}"
        );
        reset();
    }

    #[test]
    fn gradient_table_shift_with_large_offset_keeps_gradient_pieces() {
        let _guard = exclusive();
        reset();
        let middle: Vec<Elem> = (0..180)
            .map(|i| {
                let x = (i % 12) as f32 * 9. + 4.;
                let y = 16. + (i / 12) as f32 * 4.5;
                if i % 3 == 0 {
                    Elem::Grad([x, y, 7., 3.5], 90., 0xff5500ff + ((i as u32) << 8), 0x0055ffff, Some(0x88cc44ff))
                } else {
                    Elem::Quad([x, y, 7., 3.5], 1., 0x224466ff + ((i as u32) << 8))
                }
            })
            .collect();
        let build = |extra_grads: usize, caret: bool| {
            let mut elems = Vec::new();
            for i in 0..extra_grads {
                elems.push(Elem::Grad([2. + i as f32 * 4., 2., 3.5, 10.], 0., 0x102030ff + ((i as u32) << 16), 0xf0e0d0ff, None));
            }
            elems.extend_from_slice(&middle);
            if caret {
                elems.push(Elem::Quad([110., 80., 2., 8.], 0., 0xffffffff));
            }
            elems
        };
        let specs = [(0, false), (20, true), (12, false), (24, true), (0, false)];
        let scenes: Vec<Scene> = specs.iter().map(|&(g, c)| record_scene(&build(g, c), 2.)).collect();
        let mut harness = Harness::new(scenes[0].clone(), 2.);
        let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
        let mut counts = Vec::new();
        for scene in &scenes[1..] {
            let (painted, img) = harness.step(scene.clone(), false);
            counts.push(painted);
            pixels.push(img);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 2., "gradient_shift");
        assert!(
            counts[1..].iter().all(|&c| c <= 55),
            "shifted gradient pieces under !same_stops should stay cached: {counts:?}"
        );
        reset();
    }

    #[test]
    fn randomized_1200_frames_large_shifts_groups_gradients_pixel_parity() {
        let _guard = exclusive();
        reset();
        let mut seed = 0x6a09_e667_u32;
        let mut next = |most: u32| -> u32 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % most
        };
        let make_block = |next: &mut dyn FnMut(u32) -> u32| -> Elem {
            let x = next(96) as f32;
            let y = next(68) as f32;
            let w = 4. + next(22) as f32;
            let h = 4. + next(18) as f32;
            let c1 = (next(0xffffff) << 8) | [0xff, 0xff, 0xc0, 0x80][next(4) as usize];
            let c2 = (next(0xffffff) << 8) | 0xff;
            match next(8) {
                0 => Elem::Grad([x, y, w, h], [0., 90., 180.][next(3) as usize], c1, c2, (next(2) == 0).then_some(0x4080c0ff)),
                1 => Elem::Shadow([x, y, w, h], 0x00000080),
                2 => Elem::Line([x, y, w, h], c1),
                3 => Elem::Turned([x, y, w.min(16.), h.min(14.)], [15., 30., 45.][next(3) as usize], c1),
                4 => Elem::Speck(x, y, c1),
                _ => Elem::Quad([x, y, w, h], [0., 2., 5.][next(3) as usize], c1),
            }
        };
        let make_group = |kind: u32, body: Vec<Elem>| -> Vec<Elem> {
            let mut out = Vec::with_capacity(body.len() + 2);
            match kind {
                0 => {
                    out.push(Elem::FadeOpen);
                    out.extend(body);
                    out.push(Elem::FadeClose(0.65));
                }
                1 => {
                    out.push(Elem::GroupOpen([4., 4., 112., 82.]));
                    out.extend(body);
                    out.push(Elem::GroupClose(0.8));
                }
                2 => {
                    out.push(Elem::RoundOpen);
                    out.extend(body);
                    out.push(Elem::RoundClose([6., 6., 108., 78.], 8.));
                }
                _ => {
                    out.push(Elem::ClipOpen([6., 6., 108., 78.]));
                    out.extend(body);
                    out.push(Elem::ClipClose);
                }
            }
            out
        };

        let mut total_frames = 0usize;
        let mut kept_frames = 0usize;
        for scale in [1., 1.25, 1.5, 2.] {
            let mut left_panel: Vec<Elem> = (0..45).map(|_| make_block(&mut next)).collect();
            let mut mid_panel: Vec<Elem> = (0..90).map(|_| make_block(&mut next)).collect();
            let mut right_panel: Vec<Elem> = (0..45).map(|_| make_block(&mut next)).collect();
            let mut banner: Vec<Elem> = Vec::new();
            let mut popup: Vec<Elem> = Vec::new();
            let mut mid_group = 0u32;
            let mut caret = false;

            let assemble = |left: &[Elem], ban: &[Elem], mid: &[Elem], mid_g: u32, pop: &[Elem], right: &[Elem], caret: bool| -> Vec<Elem> {
                let mut all = Vec::with_capacity(left.len() + ban.len() + mid.len() + pop.len() + right.len() + 8);
                all.extend_from_slice(left);
                if !ban.is_empty() {
                    all.extend(make_group(1, ban.to_vec()));
                }
                all.extend(make_group(mid_g, mid.to_vec()));
                if !pop.is_empty() {
                    all.extend(make_group(0, pop.to_vec()));
                }
                all.extend_from_slice(right);
                if caret {
                    all.push(Elem::Quad([104., 76., 2., 10.], 0., 0xff3b30ff));
                }
                all
            };

            let init_scene = record_scene(&assemble(&left_panel, &banner, &mid_panel, mid_group, &popup, &right_panel, caret), scale);
            let mut harness = Harness::new(init_scene.clone(), scale);
            let mut scenes = Vec::with_capacity(300);
            let mut pixels = Vec::with_capacity(300);

            for step in 0..300 {
                match next(10) {
                    0 | 1 => {
                        let n = if banner.is_empty() { 14 + next(24) as usize } else { 0 };
                        banner = (0..n).map(|_| make_block(&mut next)).collect();
                        caret = !caret;
                    }
                    2 | 3 => {
                        let k = 12 + next(16) as usize;
                        if step % 2 == 0 {
                            banner = (0..k).map(|_| make_block(&mut next)).collect();
                            popup.clear();
                        } else {
                            banner.clear();
                            popup = (0..k).map(|_| make_block(&mut next)).collect();
                        }
                    }
                    4 => {
                        let len = 20 + next(24) as usize;
                        left_panel = (0..len).map(|_| make_block(&mut next)).collect();
                        caret = !caret;
                    }
                    5 => {
                        let dup = right_panel[..6.min(right_panel.len())].to_vec();
                        banner = dup;
                        caret = !caret;
                    }
                    6 => {
                        let item = make_block(&mut next);
                        banner = vec![item; 16 + next(16) as usize];
                        popup = (0..next(8) as usize).map(|_| make_block(&mut next)).collect();
                    }
                    7 => {
                        mid_group = next(4);
                        caret = !caret;
                    }
                    8 => {
                        if !left_panel.is_empty() {
                            let idx = next(left_panel.len() as u32) as usize;
                            left_panel[idx] = make_block(&mut next);
                        }
                        if !right_panel.is_empty() {
                            let idx = next(right_panel.len() as u32) as usize;
                            right_panel[idx] = make_block(&mut next);
                        }
                    }
                    _ => {
                        if !mid_panel.is_empty() {
                            let idx = next(mid_panel.len() as u32) as usize;
                            mid_panel[idx] = make_block(&mut next);
                        }
                        caret = !caret;
                    }
                }
                let elems = assemble(&left_panel, &banner, &mid_panel, mid_group, &popup, &right_panel, caret);
                let scene = record_scene(&elems, scale);
                let total_items = scene.items().len();
                let force = step % 47 == 0;
                let (painted, img) = harness.step(scene.clone(), force);
                if !force && painted * 2 < total_items {
                    kept_frames += 1;
                }
                total_frames += 1;
                scenes.push(scene);
                pixels.push(img);
            }
            drop(harness);
            verify_whole_frames(&scenes, &pixels, scale, "randomized_1200");
        }
        assert_eq!(total_frames, 1200);
        assert!(kept_frames > 750, "expected strong cache retention across 1200 frames, got {kept_frames}/{total_frames}");
        reset();
    }
}
