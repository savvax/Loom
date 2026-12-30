use crate::canvas::Area;
use crate::grid::levels;
use crate::number::{least, most, sort_by_place};
use crate::shape::Place;
use crate::strips::{share, workers};
use std::cmp::Ordering;
use std::ops::Range;
use std::sync::Mutex;

const SAMPLES: usize = 8;
const CHUNK: usize = 16;
const DIRTY: u8 = u8::MAX;
const AREA_PER_EDGE_ROW: usize = 80;
const EDGE_ROWS_PER_PART: usize = 1 << 11;
const MOST_PARTS: usize = 64;
const MOST_ALIVE: usize = 1 << 15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub start: i64,
    pub end: i64,
    pub value: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Runs {
    pub top: i64,
    pub runs: Vec<Run>,
    pub ends: Vec<usize>,
}

impl Runs {
    pub(crate) fn new(top: i64) -> Self {
        Self { top, ..Self::default() }
    }

    pub fn is_sound(&self) -> bool {
        self.ends.is_sorted() && self.ends.last().copied().unwrap_or(0) == self.runs.len()
    }

    pub(crate) fn rows(&self) -> Range<i64> {
        self.top..self.top + self.ends.len() as i64
    }

    pub(crate) fn area(&self) -> Area {
        Area { columns: self.columns(), rows: self.rows() }
    }

    fn columns(&self) -> Range<i64> {
        let start = self.runs.iter().map(|run| run.start).min().unwrap_or(0);
        start..self.runs.iter().map(|run| run.end).max().unwrap_or(0)
    }

    pub(crate) fn row(&self, row: i64) -> &[Run] {
        match usize::try_from(row - self.top) {
            Ok(index) if index < self.ends.len() => &self.runs[self.start(index)..self.ends[index]],
            _ => &[],
        }
    }

    fn start(&self, index: usize) -> usize {
        if index > 0 { self.ends[index - 1] } else { 0 }
    }

    pub(crate) fn add(&mut self, start: i64, end: i64, value: f32) {
        if !(value > 0.0 && start < end) {
            return;
        }
        let begin = self.ends.last().copied().unwrap_or(0);
        match self.runs[begin..].last_mut() {
            Some(last) if last.value == value && last.end == start => last.end = end,
            _ => self.runs.push(Run { start, end, value }),
        }
    }

    pub(crate) fn end_row(&mut self) {
        self.ends.push(self.runs.len());
    }

    pub(crate) fn repeat_row(&mut self) {
        if let Some(last) = self.ends.len().checked_sub(1) {
            self.runs.extend_from_within(self.start(last)..self.ends[last]);
            self.end_row();
        }
    }

    fn clear(&mut self) {
        self.runs.clear();
        self.ends.clear();
    }

    fn append(&mut self, other: &Self) {
        let count = self.runs.len();
        self.runs.extend_from_slice(&other.runs);
        self.ends.extend(other.ends.iter().map(|end| count + end));
    }

    pub(crate) fn in_levels(&self) -> Self {
        let mut result = Self::new(self.top);
        for row in self.rows() {
            for run in self.row(row) {
                result.add(run.start, run.end, f32::from(levels([run.value * 255.0; 4])[3]) / 255.0);
            }
            result.end_row();
        }
        result
    }

    pub(crate) fn masked(&self, other: &Self) -> Self {
        let mut result = Self::new(self.top);
        for row in self.rows() {
            let mut theirs = other.row(row);
            for run in self.row(row) {
                while theirs.first().is_some_and(|first| first.end <= run.start) {
                    theirs = &theirs[1..];
                }
                for next in theirs.iter().take_while(|next| next.start < run.end) {
                    result.add(run.start.max(next.start), run.end.min(next.end), run.value * next.value);
                }
            }
            result.end_row();
        }
        result
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    top: f64,
    bottom: f64,
    x: f64,
    slope: f64,
    way: i32,
}

impl Edge {
    #[inline(always)]
    fn x(&self, y: f64) -> f64 {
        self.x + (y - self.top) * self.slope
    }
}

#[inline(always)]
fn push_segment_edge(first: [f64; 2], second: [f64; 2], left: f64, top: f64, edges: &mut Vec<Edge>) {
    if first[1] == second[1] || !first.iter().chain(&second).all(|value| value.is_finite()) {
        return;
    }
    let (a, b, way) = if first[1] < second[1] { (first, second, 1) } else { (second, first, -1) };
    let slope = (b[0] - a[0]) / (b[1] - a[1]);
    edges.push(Edge { top: a[1] - top, bottom: b[1] - top, x: a[0] - left, slope, way });
}

pub(crate) fn push_polygon_edges(polygon: &[[f64; 2]], left: f64, top: f64, edges: &mut Vec<Edge>) {
    let n = polygon.len();
    for (index, &first) in polygon.iter().enumerate() {
        let second = polygon[if index + 1 < n { index + 1 } else { 0 }];
        push_segment_edge(first, second, left, top, edges);
    }
}

pub(crate) fn push_placed_polygon_edges(
    polygon: &[[f64; 2]],
    place: &Place,
    left: f64,
    top: f64,
    edges: &mut Vec<Edge>,
) {
    let Some(&start) = polygon.first() else { return };
    let first_pt = place.point(start[0], start[1]);
    let mut prev = first_pt;
    for &[x, y] in &polygon[1..] {
        let cur = place.point(x, y);
        push_segment_edge(prev, cur, left, top, edges);
        prev = cur;
    }
    push_segment_edge(prev, first_pt, left, top, edges);
}

pub fn fill(polygons: &[Vec<[f64; 2]>], even_odd: bool, area: &Area) -> Runs {
    let Area { columns, rows } = area;
    let (left, top) = (columns.start as f64, rows.start as f64);
    let total_edges: usize = polygons.iter().map(Vec::len).sum();
    let mut edges = Vec::with_capacity(total_edges);
    for polygon in polygons {
        push_polygon_edges(polygon, left, top, &mut edges);
    }
    fill_edges(edges, even_odd, area)
}

pub(crate) fn fill_edges(mut edges: Vec<Edge>, even_odd: bool, area: &Area) -> Runs {
    let Area { columns, rows } = area;
    let height = (rows.end - rows.start).max(0);
    let width = (columns.end - columns.start).max(0);
    if edges.is_empty() || height == 0 || width == 0 {
        return Runs::new(rows.start);
    }
    let height_f = height as f64;
    let width_f = width as f64;
    edges.retain(|e| e.bottom > 0.0 && e.top < height_f);
    if edges.is_empty() {
        return Runs::new(rows.start);
    }
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut all_finite = true;
    for e in &edges {
        if !e.top.is_finite() || !e.bottom.is_finite() || !e.slope.is_finite() || !e.x.is_finite() {
            all_finite = false;
            break;
        }
        let x0 = e.x;
        let x1 = e.x + (e.bottom - e.top) * e.slope;
        if !x1.is_finite() {
            all_finite = false;
            break;
        }
        min_y = min_y.min(e.top);
        max_y = max_y.max(e.bottom);
        min_x = min_x.min(x0.min(x1));
        max_x = max_x.max(x0.max(x1));
    }
    let (row_start, row_end, col_offset, col_len) = if all_finite
        && min_x.abs() <= 1e9
        && max_x.abs() <= 1e9
        && min_y.abs() <= 1e9
        && max_y.abs() <= 1e9
    {
        let rs = (min_y.max(0.0).floor() as i64).clamp(0, height);
        let re = (max_y.min(height_f).ceil() as i64).clamp(rs, height);
        let cs = ((min_x.max(0.0).floor() as i64) - 1).clamp(0, width);
        let ce = ((max_x.min(width_f).ceil() as i64) + 1).clamp(cs, width);
        if rs >= re || cs >= ce {
            return Runs::new(rows.start);
        }
        (rs, re, cs as usize, (ce - cs) as usize)
    } else {
        (0, height, 0, width as usize)
    };
    let active_h = (row_end - row_start) as usize;
    let use_buckets =
        all_finite && edges.len() >= 256 && active_h <= 16_384 && edges.len() >= active_h.saturating_mul(8);
    let bucket_starts = if use_buckets {
        let row_start_f = row_start as f64;
        let h_max = active_h - 1;
        let bucket_of = |e: &Edge| -> usize {
            if e.top <= row_start_f {
                0
            } else {
                ((e.top.floor() as i64 - row_start) as usize).min(h_max)
            }
        };
        let mut starts = vec![0usize; active_h + 1];
        for e in &edges {
            starts[bucket_of(e) + 1] += 1;
        }
        for i in 1..=active_h {
            starts[i] += starts[i - 1];
        }
        let mut cursors = starts[..active_h].to_vec();
        for b in 0..active_h {
            let end = starts[b + 1];
            while cursors[b] < end {
                let idx = cursors[b];
                let dst_b = bucket_of(&edges[idx]);
                if dst_b == b {
                    cursors[b] += 1;
                } else {
                    let dst = cursors[dst_b];
                    edges.swap(idx, dst);
                    cursors[dst_b] += 1;
                }
            }
        }
        starts
    } else if all_finite {
        edges.sort_unstable_by(|a, b| {
            if a.top < b.top {
                Ordering::Less
            } else if a.top > b.top {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        });
        Vec::new()
    } else {
        sort_by_place(&mut edges, |edge| edge.top);
        Vec::new()
    };
    let mut result = Runs::new(rows.start);
    if row_start > 0 {
        result.ends.resize(row_start as usize, 0);
    }
    let mut prefix_max_bottom = Vec::new();
    let Some((parts, workers)) = parts_in(&edges, row_start, row_end) else {
        let mut scratch = RowScratch::new(columns, col_offset, col_len);
        fill_rows(
            &mut result,
            &mut scratch,
            &edges,
            &bucket_starts,
            &prefix_max_bottom,
            even_odd,
            all_finite,
            row_start,
            row_start..row_end,
        );
        return result;
    };
    if !bucket_starts.is_empty() {
        prefix_max_bottom.reserve(active_h);
        let mut run_max = f64::NEG_INFINITY;
        for b in 0..active_h {
            for e in &edges[bucket_starts[b]..bucket_starts[b + 1]] {
                if e.bottom > run_max {
                    run_max = e.bottom;
                }
            }
            prefix_max_bottom.push(run_max);
        }
    } else {
        prefix_max_bottom.reserve(edges.len());
        let mut run_max = f64::NEG_INFINITY;
        for e in &edges {
            if e.bottom > run_max {
                run_max = e.bottom;
            }
            prefix_max_bottom.push(run_max);
        }
    }
    let mut buffers = vec![Runs::default(); parts.len().min(workers * 2)];
    for batch in parts.chunks(buffers.len()) {
        let drawn = &mut buffers[..batch.len()];
        let queue = Mutex::new(drawn.iter_mut().zip(batch.iter()));
        share(0..workers.min(batch.len()), workers, |_| {
            let mut scratch = RowScratch::new(columns, col_offset, col_len);
            loop {
                let next = queue.lock().ok().and_then(|mut q| q.next());
                let Some((out, part)) = next else { break };
                out.clear();
                fill_rows(
                    out,
                    &mut scratch,
                    &edges,
                    &bucket_starts,
                    &prefix_max_bottom,
                    even_odd,
                    all_finite,
                    row_start,
                    part.clone(),
                );
            }
        });
        let total_runs: usize = drawn.iter().map(|d| d.runs.len()).sum();
        let total_ends: usize = drawn.iter().map(|d| d.ends.len()).sum();
        result.runs.reserve(total_runs);
        result.ends.reserve(total_ends);
        for part in drawn {
            result.append(part);
        }
    }
    result
}

#[cfg(test)]
fn parts(edges: &[Edge], height: i64) -> Option<(Vec<Range<i64>>, usize)> {
    parts_in(edges, 0, height)
}

fn parts_in(edges: &[Edge], row_start: i64, row_end: i64) -> Option<(Vec<Range<i64>>, usize)> {
    let height = row_end - row_start;
    if height <= 0 {
        return None;
    }
    let (low_y, high_y) = (row_start as f64, row_end as f64);
    let seen = |edge: &Edge| {
        let within = |y: f64| most(low_y, least(high_y, y));
        (within(edge.top) as i64 - row_start)..(within(edge.bottom).ceil() as i64 - row_start)
    };
    let sloped = edges.iter().filter(|edge| edge.slope != 0.0);
    let touched = sloped.map(|edge| (seen(edge).end - seen(edge).start) as usize).sum::<usize>();
    let workers = workers(touched.saturating_mul(AREA_PER_EDGE_ROW), height as usize);
    if workers < 2 || !edges.iter().all(|edge| edge.slope.is_finite()) {
        return None;
    }
    let mut changes = vec![[0i32; 2]; height as usize + 1];
    for edge in edges {
        let (rows, change) = (seen(edge), [1, i32::from(edge.slope != 0.0)]);
        for (at, way) in [(rows.start, 1), (rows.end, -1)] {
            changes[at as usize].iter_mut().zip(change).for_each(|(count, change)| *count += way * change);
        }
    }
    let enough = EDGE_ROWS_PER_PART.max(touched.div_ceil(MOST_PARTS));
    let (mut parts, mut start, mut work, mut most_alive) = (Vec::new(), 0, 0, 1);
    let (mut alive, mut sloped) = (0, 0);
    for (row, change) in (0..height).zip(&changes) {
        (alive, sloped) = (alive + change[0], sloped + change[1]);
        (work, most_alive) = (work + sloped as usize, most_alive.max(alive as usize));
        if work >= enough || row + 1 == height {
            parts.push((row_start + start)..(row_start + row + 1));
            (start, work) = (row + 1, 0);
        }
    }
    let workers = workers.min(parts.len()).min(MOST_ALIVE / most_alive);
    (workers > 1).then_some((parts, workers))
}

struct RowScratch {
    spans: Spans,
    active: Vec<Edge>,
    step_crossings: [Vec<(f64, i32)>; SAMPLES],
    pairs: Vec<(Edge, Edge)>,
}

impl RowScratch {
    fn new(columns: &Range<i64>, col_offset: usize, col_len: usize) -> Self {
        Self {
            spans: Spans::new(columns, col_offset, col_len),
            active: Vec::new(),
            step_crossings: std::array::from_fn(|_| Vec::new()),
            pairs: Vec::new(),
        }
    }
}

#[inline(always)]
fn sort_crossings(crossings: &mut [(f64, i32)], all_finite: bool) {
    let n = crossings.len();
    if n <= 1 {
        return;
    }
    if all_finite {
        if n <= 24 {
            for i in 1..n {
                if crossings[i - 1].0 > crossings[i].0 {
                    let key = crossings[i];
                    let mut j = i;
                    while j > 0 && crossings[j - 1].0 > key.0 {
                        crossings[j] = crossings[j - 1];
                        j -= 1;
                    }
                    crossings[j] = key;
                }
            }
            return;
        }
        let mut sorted = true;
        for i in 1..n {
            if crossings[i - 1].0 > crossings[i].0 {
                sorted = false;
                break;
            }
        }
        if !sorted {
            crossings.sort_unstable_by(|a, b| {
                if a.0 < b.0 {
                    Ordering::Less
                } else if a.0 > b.0 {
                    Ordering::Greater
                } else {
                    Ordering::Equal
                }
            });
        }
    } else {
        sort_by_place(crossings, |c| c.0);
    }
}

#[inline(always)]
fn emit_single_span_row(result: &mut Runs, spans: &mut Spans, bounds: [(f64, f64); SAMPLES]) {
    let width = spans.width;
    let width_f = width as f64;
    let mut max_from = 0.0_f64;
    let mut min_to = width_f;
    let mut clamped = [(0.0_f64, 0.0_f64); SAMPLES];
    let mut all_non_empty = true;
    for (slot, (from, to)) in clamped.iter_mut().zip(bounds) {
        let f = most(0.0, from);
        let t = least(width_f, to);
        *slot = (f, t);
        if t > f {
            if f > max_from {
                max_from = f;
            }
            if t < min_to {
                min_to = t;
            }
        } else {
            all_non_empty = false;
        }
    }
    if all_non_empty {
        let inner_start = (max_from as usize) + 1;
        let inner_end = (min_to as usize).min(width);
        if inner_end > inner_start + 32 {
            let is_f = inner_start as f64;
            let ie_f = inner_end as f64;
            for &(f, _) in &clamped {
                spans.add(f, is_f);
            }
            spans.move_to_inner(result);
            result.add(spans.left + inner_start as i64, spans.left + inner_end as i64, 1.0);
            for &(_, t) in &clamped {
                spans.add(ie_f, t);
            }
            spans.move_to(result);
            return;
        }
    }
    for (f, t) in clamped {
        spans.add(f, t);
    }
    spans.move_to(result);
}

#[allow(clippy::too_many_arguments)]
fn fill_rows(
    result: &mut Runs,
    scratch: &mut RowScratch,
    edges: &[Edge],
    bucket_starts: &[usize],
    prefix_max_bottom: &[f64],
    even_odd: bool,
    all_finite: bool,
    row_origin: i64,
    rows: Range<i64>,
) {
    let RowScratch { spans, active, step_crossings, pairs } = scratch;
    let start = rows.start as f64;
    let use_buckets = !bucket_starts.is_empty();
    let mut next = if use_buckets {
        bucket_starts[(rows.start - row_origin) as usize]
    } else {
        edges.partition_point(|edge| edge.top < start)
    };
    let mut repeats = false;
    active.clear();
    if use_buckets {
        let r0 = (rows.start - row_origin) as usize;
        if r0 > 0 {
            let b0 = if prefix_max_bottom.is_empty() {
                0
            } else {
                prefix_max_bottom[..r0].partition_point(|&m| m <= start)
            };
            active.extend(edges[bucket_starts[b0]..bucket_starts[r0]].iter().filter(|e| e.bottom > start).copied());
        }
    } else {
        let scan_from = if prefix_max_bottom.is_empty() {
            0
        } else {
            prefix_max_bottom[..next].partition_point(|&m| m <= start)
        };
        active.extend(edges[scan_from..next].iter().filter(|e| e.bottom > start).copied());
    }
    for row_i in rows {
        let (row, count, first) = (row_i as f64, active.len(), next);
        active.retain(|edge| edge.bottom > row);
        repeats = repeats && active.len() == count;
        if use_buckets {
            let b = (row_i - row_origin) as usize;
            let end = bucket_starts[b + 1];
            for &edge in &edges[next..end] {
                if edge.bottom > row {
                    active.push(edge);
                }
            }
            next = end;
        } else {
            while next < edges.len() && edges[next].top < row + 1.0 {
                if edges[next].bottom > row {
                    active.push(edges[next]);
                }
                next += 1;
            }
        }
        if active.is_empty() && next == edges.len() {
            break;
        }
        let is_steady = active.iter().all(|edge| edge.slope == 0.0 && edge.top <= row && edge.bottom >= row + 1.0);
        if is_steady && repeats && next == first {
            result.repeat_row();
            continue;
        }
        repeats = is_steady;
        if active.is_empty() {
            spans.move_to(result);
            continue;
        }
        let ys: [f64; SAMPLES] = std::array::from_fn(|step| row + (step as f64 + 0.5) / SAMPLES as f64);
        let y_first = ys[0];
        let y_last = ys[SAMPLES - 1];
        if all_finite
            && active.len() <= 24
            && active.iter().all(|edge| edge.top <= y_first && y_last < edge.bottom)
        {
            for i in 1..active.len() {
                let key = active[i];
                let kx = key.x(y_first);
                let mut j = i;
                while j > 0 && active[j - 1].x(y_first) > kx {
                    active[j] = active[j - 1];
                    j -= 1;
                }
                active[j] = key;
            }
            let mut monotonic = true;
            let mut prev_hi = active[0].x(y_last);
            for edge in &active[1..] {
                let hi = edge.x(y_last);
                if hi < prev_hi {
                    monotonic = false;
                    break;
                }
                prev_hi = hi;
            }
            if monotonic {
                pairs.clear();
                let mut winding = 0;
                for pair in active.windows(2) {
                    winding += pair[0].way;
                    if if even_odd { winding & 1 != 0 } else { winding != 0 } {
                        pairs.push((pair[0], pair[1]));
                    }
                }
                if pairs.len() == 1 {
                    let (el, er) = pairs[0];
                    let bounds = std::array::from_fn(|step| (el.x(ys[step]), er.x(ys[step])));
                    emit_single_span_row(result, spans, bounds);
                } else {
                    for &y in &ys {
                        for &(el, er) in pairs.iter() {
                            spans.add(el.x(y), er.x(y));
                        }
                    }
                    spans.move_to(result);
                }
                continue;
            }
        }
        if active.len() <= 24 {
            let mut buf = [(0.0_f64, 0i32); 24];
            for &y in &ys {
                let mut n = 0usize;
                for &edge in active.iter() {
                    if edge.top <= y && y < edge.bottom {
                        buf[n] = (edge.x(y), edge.way);
                        n += 1;
                    }
                }
                if n >= 2 {
                    sort_crossings(&mut buf[..n], all_finite);
                    let mut winding = 0;
                    for pair in buf[..n].windows(2) {
                        winding += pair[0].1;
                        if if even_odd { winding & 1 != 0 } else { winding != 0 } {
                            spans.add(pair[0].0, pair[1].0);
                        }
                    }
                }
            }
            spans.move_to(result);
            continue;
        }
        for sc in step_crossings.iter_mut() {
            sc.clear();
        }
        for &edge in active.iter() {
            if edge.top <= y_first && y_last < edge.bottom {
                for (sc, &y) in step_crossings.iter_mut().zip(&ys) {
                    sc.push((edge.x(y), edge.way));
                }
            } else if edge.top <= y_last && y_first < edge.bottom {
                for (sc, &y) in step_crossings.iter_mut().zip(&ys) {
                    if edge.top <= y && y < edge.bottom {
                        sc.push((edge.x(y), edge.way));
                    }
                }
            }
        }
        for sc in step_crossings.iter_mut() {
            if sc.len() < 2 {
                continue;
            }
            sort_crossings(sc, all_finite);
            let mut winding = 0;
            for pair in sc.windows(2) {
                winding += pair[0].1;
                if if even_odd { winding & 1 != 0 } else { winding != 0 } {
                    spans.add(pair[0].0, pair[1].0);
                }
            }
        }
        spans.move_to(result);
    }
}

struct Spans {
    left: i64,
    width: usize,
    col_offset: usize,
    col_len: usize,
    state: Vec<u8>,
    dirty_words: Vec<u64>,
    vals: Vec<f32>,
    min_chunk: usize,
    max_chunk: usize,
}

impl Spans {
    fn new(columns: &Range<i64>, col_offset: usize, col_len: usize) -> Self {
        let width = (columns.end - columns.start).max(0) as usize;
        let chunks = col_len.div_ceil(CHUNK);
        let words = chunks.div_ceil(64);
        Self {
            left: columns.start,
            width,
            col_offset,
            col_len,
            state: vec![0u8; chunks],
            dirty_words: vec![0u64; words],
            vals: vec![0.0_f32; chunks * CHUNK],
            min_chunk: usize::MAX,
            max_chunk: 0,
        }
    }

    #[inline(always)]
    fn touch_chunk(&mut self, b: usize) {
        let s = self.state[b];
        if s != DIRTY {
            if s != 0 {
                let fill = s as f32 * (1.0 / SAMPLES as f32);
                let base = b * CHUNK;
                self.vals[base..base + CHUNK].fill(fill);
            }
            self.state[b] = DIRTY;
            self.dirty_words[b >> 6] |= 1u64 << (b & 63);
        }
    }

    #[inline(always)]
    fn range_has_dirty(&self, lo: usize, hi: usize) -> bool {
        let w0 = lo >> 6;
        let w1 = (hi - 1) >> 6;
        if w0 == w1 {
            let len = hi - lo;
            let mask = if len >= 64 { u64::MAX } else { ((1u64 << len) - 1) << (lo & 63) };
            (self.dirty_words[w0] & mask) != 0
        } else {
            let first_mask = u64::MAX << (lo & 63);
            if (self.dirty_words[w0] & first_mask) != 0 {
                return true;
            }
            for &word in &self.dirty_words[w0 + 1..w1] {
                if word != 0 {
                    return true;
                }
            }
            let tail_bits = hi & 63;
            let last_mask = if tail_bits == 0 { u64::MAX } else { (1u64 << tail_bits) - 1 };
            (self.dirty_words[w1] & last_mask) != 0
        }
    }

    #[inline(always)]
    fn add(&mut self, from: f64, to: f64) {
        let (from, to) = (most(0.0, from), least(self.width as f64, to));
        if to <= from || !from.is_finite() || !to.is_finite() {
            return;
        }
        let head = from as usize;
        let tail = (to as usize).min(self.width - 1);
        let h = head - self.col_offset;
        let t = tail - self.col_offset;
        let bh = h / CHUNK;
        let bt = t / CHUNK;
        if bh < self.min_chunk {
            self.min_chunk = bh;
        }
        if bt > self.max_chunk {
            self.max_chunk = bt;
        }
        if h == t {
            self.touch_chunk(bh);
            self.vals[h] += (to - from) as f32 / SAMPLES as f32;
            return;
        }
        let head_part = ((head + 1) as f64 - from) as f32 / SAMPLES as f32;
        let tail_part = (to - tail as f64) as f32 / SAMPLES as f32;
        self.touch_chunk(bh);
        self.vals[h] += head_part;
        if bh == bt {
            for v in &mut self.vals[h + 1..t] {
                *v += 1.0 / SAMPLES as f32;
            }
            if tail_part > 0.0 {
                self.vals[t] += tail_part;
            }
            return;
        }
        let bh_end = (bh + 1) * CHUNK;
        for v in &mut self.vals[h + 1..bh_end] {
            *v += 1.0 / SAMPLES as f32;
        }
        if bh + 1 < bt {
            if !self.range_has_dirty(bh + 1, bt) {
                for s in &mut self.state[bh + 1..bt] {
                    *s += 1;
                }
            } else {
                for b in bh + 1..bt {
                    let s = self.state[b];
                    if s != DIRTY {
                        self.state[b] = s + 1;
                    } else {
                        let base = b * CHUNK;
                        for v in &mut self.vals[base..base + CHUNK] {
                            *v += 1.0 / SAMPLES as f32;
                        }
                    }
                }
            }
        }
        let bt_start = bt * CHUNK;
        if t > bt_start || tail_part > 0.0 {
            self.touch_chunk(bt);
            for v in &mut self.vals[bt_start..t] {
                *v += 1.0 / SAMPLES as f32;
            }
            if tail_part > 0.0 {
                self.vals[t] += tail_part;
            }
        }
    }

    fn move_to_inner(&mut self, runs: &mut Runs) {
        if self.min_chunk <= self.max_chunk {
            let base_col = self.left + self.col_offset as i64;
            let w0 = self.min_chunk >> 6;
            let w1 = self.max_chunk >> 6;
            for word in &mut self.dirty_words[w0..=w1] {
                *word = 0;
            }
            let mut b = self.min_chunk;
            while b <= self.max_chunk {
                let s = self.state[b];
                if s == 0 {
                    b += 1;
                    continue;
                }
                if s != DIRTY {
                    let run_start = b;
                    self.state[b] = 0;
                    b += 1;
                    while b <= self.max_chunk && self.state[b] == s {
                        self.state[b] = 0;
                        b += 1;
                    }
                    let start = run_start * CHUNK;
                    let end = (b * CHUNK).min(self.col_len);
                    runs.add(base_col + start as i64, base_col + end as i64, s as f32 / SAMPLES as f32);
                } else {
                    self.state[b] = 0;
                    let start = b * CHUNK;
                    let end = (start + CHUNK).min(self.col_len);
                    let slice = &mut self.vals[start..end];
                    let len = slice.len();
                    let mut i = 0;
                    while i < len {
                        let v = slice[i];
                        if v > 0.0 {
                            let val = least(1.0, v);
                            slice[i] = 0.0;
                            let run_start = i;
                            i += 1;
                            while i < len && slice[i] > 0.0 && least(1.0, slice[i]) == val {
                                slice[i] = 0.0;
                                i += 1;
                            }
                            runs.add(base_col + (start + run_start) as i64, base_col + (start + i) as i64, val);
                        } else {
                            i += 1;
                        }
                    }
                    b += 1;
                }
            }
            self.min_chunk = usize::MAX;
            self.max_chunk = 0;
        }
    }

    fn move_to(&mut self, runs: &mut Runs) {
        self.move_to_inner(runs);
        runs.end_row();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygon_coverage_combines_adjacent_columns() {
        let rect = vec![[2.0, 1.0], [30.5, 1.0], [30.5, 17.0], [2.0, 17.0]];
        let area = Area { columns: 0..40, rows: 0..40 };
        assert_eq!(fill(&[rect], false, &area).runs.len(), 32);
    }

    #[test]
    fn coverage_joins_runs_and_multiplies_by_another() {
        let mut first = Runs::new(3);
        first.add(0, 4, 0.5);
        first.add(4, 6, 0.5);
        first.add(6, 9, 0.0);
        first.add(9, 12, 1.0);
        first.end_row();
        first.repeat_row();
        first.add(12, 14, 1.0);
        first.end_row();
        let columns = |runs: &Runs| runs.runs.iter().map(|run| run.start..run.end).collect::<Vec<_>>();
        assert_eq!(first.rows(), 3..6);
        assert_eq!(columns(&first), [0..6, 9..12, 0..6, 9..12, 12..14]);
        let mut second = Runs::new(4);
        for part in [2..5, 5..10, 11..20] {
            second.add(part.start, part.end, 0.5);
        }
        second.end_row();
        let both = first.masked(&second);
        assert_eq!(both.rows(), 3..6);
        assert_eq!([3, 4, 5, 6].map(|row| both.row(row).len()), [0, 3, 0, 0]);
        assert_eq!(columns(&both), [2..6, 9..10, 11..12]);
        assert_eq!(both.runs.iter().map(|run| run.value).collect::<Vec<_>>(), [0.25, 0.5, 0.5]);
        assert_eq!(first.runs.len(), 5);
    }

    const HEIGHT: i64 = 400;

    fn zigzag(count: usize, height: f64) -> Vec<Vec<[f64; 2]>> {
        let point = |index: usize| {
            let (x, y) = (index * 7919 % 641, index as f64 * height / count as f64);
            [x as f64 / 2.0 - 10.0, (y * 4.0).round() / 4.0 - if index.is_multiple_of(2) { 40.0 } else { 0.0 }]
        };
        vec![(0..count).map(point).collect(), vec![[30.0, 100.0], [90.0, 100.0], [90.0, 350.0], [30.0, 350.0]]]
    }

    #[test]
    fn rows_do_not_depend_on_how_they_are_shared_out() {
        for (count, height) in [(900, 440.0), (3000, 200.0), (3000, 900.0), (40, 440.0)] {
            let polygons = zigzag(count, height);
            for even_odd in [false, true] {
                let columns = 0..300;
                let whole = fill(&polygons, even_odd, &Area { columns: columns.clone(), rows: 0..HEIGHT });
                assert!(whole.is_sound());
                for row in 0..HEIGHT {
                    let line = fill(&polygons, even_odd, &Area { columns: columns.clone(), rows: row..row + 1 });
                    assert_eq!(whole.row(row), line.row(row), "{count} {row}");
                }
            }
        }
    }

    #[test]
    fn work_is_shared_out_within_limits() {
        let edge = |top: f64, bottom: f64, slope: f64| Edge { top, bottom, x: 0.0, slope, way: 1 };
        let one = |edges: &[Edge]| parts(edges, 1000).is_none();
        if let Some((shared, _)) = parts(&[edge(100.5, 900.0, 0.1); 4096], 1000) {
            assert!(shared.len() > 8 && shared.len() <= MOST_PARTS);
            assert_eq!((shared[0].start, shared[shared.len() - 1].end), (0, 1000));
            assert!(shared.windows(2).all(|pair| pair[0].start < pair[0].end && pair[0].end == pair[1].start));
        }
        assert!(one(&[]) && one(&[edge(0.0, 1000.0, 0.1); 4]) && one(&[edge(0.0, 1000.0, 0.0); 4096]));
        assert!(one(&vec![edge(0.0, 1000.0, 0.1); MOST_ALIVE / 2 + 1]));
        assert!(one(&[vec![edge(0.0, 1000.0, 0.1); 4096], vec![edge(3.0, 4.0, f64::INFINITY)]].concat()));
    }

    fn fill_scalar_reference(polygons: &[Vec<[f64; 2]>], even_odd: bool, area: &Area) -> Runs {
        let Area { columns, rows } = area;
        let height = (rows.end - rows.start).max(0);
        let width = (columns.end - columns.start).max(0) as usize;
        let (left, top) = (columns.start as f64, rows.start as f64);
        let mut edges = Vec::new();
        for polygon in polygons {
            push_polygon_edges(polygon, left, top, &mut edges);
        }
        let mut result = Runs::new(rows.start);
        if edges.is_empty() || height == 0 || width == 0 {
            return result;
        }
        sort_by_place(&mut edges, |e| e.top);
        let mut active: Vec<Edge> = Vec::new();
        let mut next = 0usize;
        let mut crossings: Vec<(f64, i32)> = Vec::new();
        let mut col_vals = vec![0.0_f32; width];
        for row_i in 0..height {
            let row = row_i as f64;
            active.retain(|e| e.bottom > row);
            while next < edges.len() && edges[next].top < row + 1.0 {
                if edges[next].bottom > row {
                    active.push(edges[next]);
                }
                next += 1;
            }
            if active.is_empty() && next == edges.len() {
                break;
            }
            col_vals.fill(0.0);
            for step in 0..SAMPLES {
                let y = row + (step as f64 + 0.5) / SAMPLES as f64;
                crossings.clear();
                for edge in active.iter().filter(|e| e.top <= y && y < e.bottom) {
                    crossings.push((edge.x(y), edge.way));
                }
                sort_by_place(&mut crossings, |c| c.0);
                let mut winding = 0;
                for pair in crossings.windows(2) {
                    winding += pair[0].1;
                    if if even_odd { winding & 1 != 0 } else { winding != 0 } {
                        let from = most(0.0, pair[0].0);
                        let to = least(width as f64, pair[1].0);
                        if to > from {
                            let head = from as usize;
                            let tail = (to as usize).min(width - 1);
                            for (col, slot) in col_vals[head..=tail].iter_mut().enumerate() {
                                let at = (head + col) as f64;
                                let part = least(to, at + 1.0) - most(from, at);
                                if part > 0.0 {
                                    *slot += part as f32 / SAMPLES as f32;
                                }
                            }
                        }
                    }
                }
            }
            for (col, &v) in col_vals.iter().enumerate() {
                if v > 0.0 {
                    let at = columns.start + col as i64;
                    result.add(at, at + 1, least(1.0, v));
                }
            }
            result.end_row();
        }
        result
    }

    #[test]
    fn randomized_polygon_coverage_matches_scalar_reference() {
        struct Rng(u64);
        impl Rng {
            fn u64(&mut self) -> u64 {
                self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                self.0
            }
            fn f64(&mut self) -> f64 {
                ((self.u64() >> 40) as f64) / ((1u32 << 24) as f64)
            }
        }
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for case in 0..260 {
            let even_odd = case % 2 == 1;
            let ox = if case % 5 == 0 { -23 } else if case % 5 == 1 { 17 } else { 0 };
            let oy = if case % 4 == 0 { -13 } else if case % 4 == 1 { 9 } else { 0 };
            let w = match case % 7 {
                0 => 1 + (rng.u64() % 17) as i64,
                1 => 48,
                2 => 97,
                3 => 160,
                _ => 64 + (rng.u64() % 96) as i64,
            };
            let h = match case % 6 {
                0 => 1 + (rng.u64() % 9) as i64,
                1 => 36,
                _ => 24 + (rng.u64() % 56) as i64,
            };
            let area = Area { columns: ox..ox + w, rows: oy..oy + h };
            let mut polygons = Vec::new();
            if case % 13 == 0 {
                let cx = ox as f64 + w as f64 * (0.2 + 0.6 * rng.f64());
                let cy = oy as f64 + h as f64 * (0.2 + 0.6 * rng.f64());
                let rx = w as f64 * (0.35 + 0.25 * rng.f64());
                let ry = h as f64 * (0.3 + 0.25 * rng.f64());
                let n = 6 + (rng.u64() % 14) as usize;
                let poly = (0..n)
                    .map(|i| {
                        let a = i as f64 / n as f64 * std::f64::consts::TAU;
                        [cx + a.cos() * rx, cy + a.sin() * ry]
                    })
                    .collect();
                polygons.push(poly);
            } else if case % 13 == 1 {
                let n = 320usize;
                let poly = (0..n)
                    .map(|i| {
                        let x = ox as f64 + (rng.f64() * 1.2 - 0.1) * w as f64;
                        let y = oy as f64 + (i as f64 / n as f64) * h as f64 + if i % 2 == 0 { 0.0 } else { 8.5 };
                        [x, y]
                    })
                    .collect();
                polygons.push(poly);
            } else if case % 13 == 2 {
                polygons.push(vec![
                    [ox as f64 - 1e12, oy as f64 - 10.0],
                    [ox as f64 + w as f64 + 1e12, oy as f64 - 10.0],
                    [ox as f64 + w as f64 * 0.5, oy as f64 + h as f64 + 10.0],
                ]);
            } else {
                let count = 1 + (rng.u64() % 6) as usize;
                for _ in 0..count {
                    let verts = 3 + (rng.u64() % 28) as usize;
                    let mut poly = Vec::with_capacity(verts);
                    for _ in 0..verts {
                        let x = ox as f64 + (rng.f64() * 1.3 - 0.15) * w as f64;
                        let y = oy as f64 + (rng.f64() * 1.3 - 0.15) * h as f64;
                        poly.push([x, y]);
                    }
                    polygons.push(poly);
                }
            }
            let got = fill(&polygons, even_odd, &area);
            let want = fill_scalar_reference(&polygons, even_odd, &area);
            assert!(got.is_sound(), "unsound runs on case {case}");
            assert_eq!(got.top, want.top, "top diff on case {case}");
            for row in area.rows.clone() {
                let g = got.row(row);
                let w_row = want.row(row);
                assert_eq!(g.len(), w_row.len(), "row len diff on case {case} row {row}");
                for (gr, wr) in g.iter().zip(w_row) {
                    assert_eq!(gr.start, wr.start, "start diff on case {case} row {row}");
                    assert_eq!(gr.end, wr.end, "end diff on case {case} row {row}");
                    assert_eq!(gr.value.to_bits(), wr.value.to_bits(), "val diff on case {case} row {row}");
                }
            }
        }
    }
}
