use crate::number::{least, most};
use std::f64::consts::PI;

pub type Point = [f64; 2];

const MOST_DASHES: f64 = 1_000_000.0;

#[derive(Clone, Copy, Debug)]
pub enum Element {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Line {
    pub points: Vec<Point>,
    pub is_closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Miter,
    Round,
    Bevel,
}

#[derive(Clone, Copy, Debug)]
pub struct Pen {
    pub width: f64,
    pub cap: Cap,
    pub join: Join,
    pub miter_limit: f64,
}

impl Line {
    #[inline]
    fn for_each_segment(&self, mut visit: impl FnMut(Point, Point)) {
        for pair in self.points.windows(2) {
            visit(pair[0], pair[1]);
        }
        if self.is_closed
            && let (Some(&last), Some(&first)) = (self.points.last(), self.points.first())
        {
            visit(last, first);
        }
    }

    fn length(&self) -> f64 {
        let mut sum = 0.0;
        self.for_each_segment(|a, b| sum += span(a, b));
        sum
    }
}

fn span(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn between(a: Point, b: Point, at: f64, length: f64) -> Point {
    std::array::from_fn(|axis| a[axis] + (b[axis] - a[axis]) * at / length)
}

pub(crate) fn polylines(elements: &[Element], unit: f64) -> Vec<Line> {
    let (mut lines, mut current) = (Vec::new(), Line::default());
    let finish = |lines: &mut Vec<Line>, current: &mut Line| {
        let line = std::mem::take(current);
        if line.points.len() > 1 {
            lines.push(line);
        }
    };
    for element in elements {
        match *element {
            Element::Move(point) => {
                finish(&mut lines, &mut current);
                current.points.push(point);
            }
            Element::Line(point) => current.points.push(point),
            Element::Curve(first, second, end) => {
                let Some(&start) = current.points.last() else { continue };
                let bend = span(start, first) + span(first, second) + span(second, end);
                let steps =
                    if bend.is_finite() { most(4.0, least(96.0, (bend * unit).sqrt() * 2.0)) as usize } else { 4 };
                for step in 1..=steps {
                    let t = step as f64 / steps as f64;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    current.points.push(std::array::from_fn(|axis| {
                        (a * start[axis] + b * first[axis]) + (c * second[axis] + d * end[axis])
                    }));
                }
            }
            Element::Close => {
                let Some(&start) = current.points.first() else { continue };
                current.is_closed = true;
                finish(&mut lines, &mut current);
                current.points.push(start);
            }
        }
    }
    finish(&mut lines, &mut current);
    lines
}

pub(crate) fn trimmed(lines: Vec<Line>, from: f64, to: f64) -> Vec<Line> {
    let (low, high) = (most(0.0, least(1.0, from)), most(0.0, least(1.0, to)));
    if low <= 0.0 && high >= 1.0 {
        return lines;
    }
    if high.partial_cmp(&low) != Some(std::cmp::Ordering::Greater) {
        return Vec::new();
    }
    let mut total = 0.0;
    for line in &lines {
        line.for_each_segment(|a, b| total += span(a, b));
    }
    let (begin, end) = (low * total, high * total);
    let (mut result, mut travelled) = (Vec::new(), 0.0);
    for line in &lines {
        let mut kept = Vec::new();
        line.for_each_segment(|a, b| {
            let length = span(a, b);
            let (first, last) = (most(0.0, begin - travelled), least(length, end - travelled));
            if length > 0.0 && last > first {
                if kept.is_empty() {
                    kept.push(between(a, b, first, length));
                }
                kept.push(between(a, b, last, length));
            }
            travelled += length;
        });
        if kept.len() > 1 {
            result.push(Line { points: kept, is_closed: false });
        }
    }
    result
}

pub(crate) fn chorded(elements: &[Element]) -> Vec<Element> {
    let (mut result, mut start, mut last) = (Vec::new(), [0.0; 2], [0.0; 2]);
    for element in elements {
        match *element {
            Element::Move(point) => (start, last) = (point, point),
            Element::Line(point) => last = point,
            Element::Curve(first, second, end) => {
                split(&mut result, last, first, second, end, 0);
                last = end;
                continue;
            }
            Element::Close => last = start,
        }
        result.push(*element);
    }
    result
}

fn split(result: &mut Vec<Element>, a: Point, b: Point, c: Point, d: Point, depth: usize) {
    let (across, down) = (d[0] - a[0], d[1] - a[1]);
    let chord = across.hypot(down);
    let off = |p: Point| {
        if chord > 0.0 { ((p[0] - a[0]) * down - (p[1] - a[1]) * across).abs() / chord } else { span(a, p) }
    };
    if depth >= 8 || !(off(b) > 0.6 || off(c) > 0.6) {
        return result.push(Element::Line(d));
    }
    let middle = |p: Point, q: Point| -> Point { std::array::from_fn(|axis| (p[axis] + q[axis]) / 2.0) };
    let (ab, bc, cd) = (middle(a, b), middle(b, c), middle(c, d));
    let (abc, bcd) = (middle(ab, bc), middle(bc, cd));
    let half = middle(abc, bcd);
    split(result, a, ab, abc, half, depth + 1);
    split(result, half, bcd, cd, d, depth + 1);
}

pub(crate) fn dashed(lines: Vec<Line>, pattern: &[f64], measured: &[Line]) -> Vec<Line> {
    let doubled;
    let lengths: &[f64] = if pattern.len().is_multiple_of(2) {
        pattern
    } else {
        doubled = [pattern, pattern].concat();
        &doubled
    };
    let total = lengths.iter().fold(0.0, |sum, length| sum + length);
    if !(total > 0.001 && total.is_finite() && lengths.iter().all(|&length| length >= 0.0)) {
        return lines;
    }
    let periods = lines.iter().map(Line::length).sum::<f64>() / total;
    if periods * (lengths.len() / 2) as f64 > MOST_DASHES {
        return lines;
    }
    let mut result = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        let chords = measured.get(number).map_or(0.0, Line::length);
        let stretch = if chords > 0.0 { least(1.05, most(1.0, line.length() / chords)) } else { 1.0 };
        let (mut index, mut left, mut dash) = (0, lengths[0] * stretch, Vec::new());
        line.for_each_segment(|a, b| {
            let length = span(a, b);
            if !(length > 0.0 && length < 100_000.0) {
                return;
            }
            let mut travelled = 0.0;
            while travelled < length {
                let (step, is_on) = (least(left, length - travelled), index % 2 == 0);
                if is_on && dash.is_empty() {
                    dash.push(between(a, b, travelled, length));
                }
                travelled += step;
                left -= step;
                if is_on {
                    dash.push(between(a, b, travelled, length));
                }
                if left > 0.0 {
                    continue;
                }
                if !dash.is_empty() {
                    result.push(Line { points: std::mem::take(&mut dash), is_closed: false });
                }
                index = (index + 1) % lengths.len();
                left = lengths[index] * stretch;
            }
        });
        if !dash.is_empty() {
            result.push(Line { points: dash, is_closed: false });
        }
    }
    result
}

impl Pen {
    pub(crate) fn vertices_per_point(&self, unit: f64) -> usize {
        match self.join {
            Join::Round => 4 + disk_steps(self.width * 0.5, unit),
            Join::Miter => 12,
            Join::Bevel => 10,
        }
    }
}

pub(crate) fn stroke_buffer<T>(points: usize, per_point: usize) -> Vec<T> {
    const MAX_INITIAL_BYTES: usize = 1 << 20;
    let limit = MAX_INITIAL_BYTES / size_of::<T>().max(1);
    Vec::with_capacity(points.saturating_mul(per_point).min(limit))
}

fn disk_steps(radius: f64, unit: f64) -> usize {
    most(8.0, least(64.0, radius * unit * 3.0)) as usize
}

struct DiskTemplate {
    steps: usize,
    offsets: [Point; 64],
    upright: bool,
}

impl DiskTemplate {
    fn new(radius: f64, unit: f64, place: &crate::shape::Place) -> Self {
        let steps = disk_steps(radius, unit);
        let mut offsets = [[0.0; 2]; 64];
        let upright = place.is_upright() && place.a.is_finite() && place.d.is_finite();
        for (step, slot) in offsets[..steps].iter_mut().enumerate() {
            let angle = step as f64 / steps as f64 * 2.0 * PI;
            *slot = [angle.cos() * radius, angle.sin() * radius];
        }
        if upright {
            let mut probe = [[0.0; 2]; 64];
            for (dst, &[ox, oy]) in probe[..steps].iter_mut().zip(&offsets[..steps]) {
                *dst = [place.a * ox, place.d * oy];
            }
            let mut area = 0.0;
            for i in 0..steps {
                let a = probe[i];
                let b = probe[if i + 1 < steps { i + 1 } else { 0 }];
                area += a[0] * b[1] - b[0] * a[1];
            }
            if area < 0.0 {
                offsets[..steps].reverse();
            }
        }
        Self { steps, offsets, upright }
    }

    fn emit(&self, center: Point, place: &crate::shape::Place, buf: &mut [Point; 64], emit: &mut impl FnMut(&[Point])) {
        let slice = &mut buf[..self.steps];
        if self.upright {
            let a = place.a;
            let d = place.d;
            let tx = place.tx;
            let ty = place.ty;
            let cx = center[0];
            let cy = center[1];
            for (dst, &[ox, oy]) in slice.iter_mut().zip(&self.offsets[..self.steps]) {
                *dst = [a * (cx + ox) + tx, d * (cy + oy) + ty];
            }
            emit(slice);
        } else {
            for (dst, &[ox, oy]) in slice.iter_mut().zip(&self.offsets[..self.steps]) {
                *dst = place.point(center[0] + ox, center[1] + oy);
            }
            oriented_slice(slice);
            emit(slice);
        }
    }
}

#[inline(always)]
fn plus(a: Point, b: Point, k: f64) -> Point {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}

#[inline(always)]
fn oriented_slice(polygon: &mut [Point]) {
    let n = polygon.len();
    let mut area = 0.0;
    for index in 0..n {
        let a = polygon[index];
        let b = polygon[if index + 1 < n { index + 1 } else { 0 }];
        area += a[0] * b[1] - b[0] * a[1];
    }
    if area < 0.0 {
        polygon.reverse();
    }
}

#[inline(always)]
fn emit_quad(
    a: Point,
    b: Point,
    side: Point,
    place: &crate::shape::Place,
    emit: &mut impl FnMut(&[Point]),
) {
    let mut poly = [
        place.point(a[0] + side[0], a[1] + side[1]),
        place.point(b[0] + side[0], b[1] + side[1]),
        place.point(b[0] - side[0], b[1] - side[1]),
        place.point(a[0] - side[0], a[1] - side[1]),
    ];
    oriented_slice(&mut poly);
    emit(&poly);
}

pub(crate) fn outline_placed(
    lines: &[Line],
    pen: &Pen,
    unit: f64,
    place: &crate::shape::Place,
    mut emit: impl FnMut(&[Point]),
) {
    let half = pen.width / 2.0;
    let disk_template =
        (pen.join == Join::Round || pen.cap == Cap::Round).then(|| DiskTemplate::new(half, unit, place));
    let mut disk_buf = [[0.0; 2]; 64];
    let mut points: Vec<Point> = Vec::new();
    let mut ways: Vec<Point> = Vec::new();
    let mut sides: Vec<Point> = Vec::new();
    for line in lines {
        points.clear();
        for &point in &line.points {
            if points.last() != Some(&point) {
                points.push(point);
            }
        }
        if line.is_closed && points.len() > 1 && points.last() == points.first() {
            points.pop();
        }
        if points.len() < 2 {
            if let (Cap::Round, Some(&only), Some(disk)) = (pen.cap, points.first(), &disk_template) {
                disk.emit(only, place, &mut disk_buf, &mut emit);
            }
            continue;
        }
        let (head, tail) = (points[0], points[points.len() - 1]);
        if line.is_closed {
            points.push(head);
        }
        ways.clear();
        sides.clear();
        for pair in points.windows(2) {
            let length = span(pair[0], pair[1]);
            let way = [(pair[1][0] - pair[0][0]) / length, (pair[1][1] - pair[0][1]) / length];
            ways.push(way);
            sides.push([-way[1] * half, way[0] * half]);
        }
        for (pair, &side) in points.windows(2).zip(&sides) {
            emit_quad(pair[0], pair[1], side, place, &mut emit);
        }
        for joint in usize::from(!line.is_closed)..sides.len() {
            let (before, at) = ((joint + sides.len() - 1) % sides.len(), points[joint]);
            if pen.join == Join::Round {
                if let Some(disk) = &disk_template {
                    disk.emit(at, place, &mut disk_buf, &mut emit);
                }
                continue;
            }
            let (way, next) = (ways[before], ways[joint]);
            let cross = way[0] * next[1] - way[1] * next[0];
            for sign in [1.0, -1.0] {
                let (a, b) = (plus(at, sides[before], sign), plus(at, sides[joint], sign));
                if pen.join == Join::Miter && cross.abs() > 1e-6 {
                    let reach = ((b[0] - a[0]) * next[1] - (b[1] - a[1]) * next[0]) / cross;
                    let tip = plus(a, way, reach);
                    if reach > 0.0 && span(at, tip) <= half * pen.miter_limit {
                        let mut corner = [
                            place.point(at[0], at[1]),
                            place.point(a[0], a[1]),
                            place.point(tip[0], tip[1]),
                            place.point(b[0], b[1]),
                        ];
                        oriented_slice(&mut corner);
                        emit(&corner);
                        continue;
                    }
                }
                let mut corner = [
                    place.point(at[0], at[1]),
                    place.point(a[0], a[1]),
                    place.point(b[0], b[1]),
                ];
                oriented_slice(&mut corner);
                emit(&corner);
            }
        }
        if line.is_closed {
            continue;
        }
        let last = sides.len() - 1;
        match pen.cap {
            Cap::Butt => {}
            Cap::Round => {
                if let Some(disk) = &disk_template {
                    disk.emit(head, place, &mut disk_buf, &mut emit);
                    disk.emit(tail, place, &mut disk_buf, &mut emit);
                }
            }
            Cap::Square => {
                let (back, ahead) = (plus(head, ways[0], -half), plus(tail, ways[last], half));
                emit_quad(back, head, sides[0], place, &mut emit);
                emit_quad(tail, ahead, sides[last], place, &mut emit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_buffers_limit_the_estimate_but_keep_every_vertex() {
        use crate::runs::Edge;
        let pen = Pen { width: 48., cap: Cap::Round, join: Join::Round, miter_limit: 1. };
        let per_point = pen.vertices_per_point(1.);
        let mut vertices = stroke_buffer::<Point>(2048, per_point);
        assert!(vertices.capacity() * size_of::<Point>() <= 1 << 20);
        assert!(stroke_buffer::<Edge>(usize::MAX, per_point).capacity() * size_of::<Edge>() <= 1 << 20);
        assert!(stroke_buffer::<usize>(100_000, 3).capacity() * size_of::<usize>() <= 1 << 20);
        assert_eq!(stroke_buffer::<Point>(2, per_point).capacity(), 2 * per_point);
        let place = crate::shape::Place { a: 1., b: 0., c: 0., d: 1., tx: 0., ty: 0. };
        let points = (0..2048).map(|i| [i as f64, (i % 2) as f64]).collect();
        let line = Line { points, is_closed: true };
        outline_placed(&[line], &pen, 1., &place, |polygon| vertices.extend_from_slice(polygon));
        assert_eq!(vertices.len(), 2048 * per_point);
    }

    #[test]
    fn a_line_with_more_than_a_million_dashes_stays_whole() {
        let line = |end| Line { points: vec![[0.0, 0.0], [end, 0.0]], is_closed: false };
        let count = |lines: &[f64], pattern: &[f64]| {
            let lines = || lines.iter().map(|&end| line(end)).collect::<Vec<_>>();
            dashed(lines(), pattern, &lines()).len()
        };
        assert_eq!(count(&[90_000.0], &[0.5, 0.5]), 90_000);
        assert_eq!(count(&[90_000.0], &[0.04, 0.04]), 1);
        assert_eq!(count(&[90_000.0], &[0.06, 0.06, 0.02, 0.02]), 1);
        assert_eq!(count(&[60_000.0, 60_000.0], &[0.05, 0.05]), 2);
    }

    fn oriented_ref(mut polygon: Vec<Point>) -> Vec<Point> {
        let mut area = 0.0;
        for (index, &a) in polygon.iter().enumerate() {
            let b = polygon[(index + 1) % polygon.len()];
            area += a[0] * b[1] - b[0] * a[1];
        }
        if area < 0.0 {
            polygon.reverse();
        }
        polygon
    }

    fn disk_ref(center: Point, radius: f64, unit: f64) -> Vec<Point> {
        let steps = most(8.0, least(64.0, radius * unit * 3.0)) as usize;
        (0..steps)
            .map(|step| {
                let angle = step as f64 / steps as f64 * 2.0 * PI;
                [center[0] + angle.cos() * radius, center[1] + angle.sin() * radius]
            })
            .collect()
    }

    fn outline_placed_ref(lines: &[Line], pen: &Pen, unit: f64, place: &crate::shape::Place) -> Vec<Vec<Point>> {
        let half = pen.width / 2.0;
        let mut raw: Vec<Vec<Point>> = Vec::new();
        for line in lines {
            let mut points: Vec<Point> = Vec::new();
            for &point in &line.points {
                if points.last() != Some(&point) {
                    points.push(point);
                }
            }
            if line.is_closed && points.len() > 1 && points.last() == points.first() {
                points.pop();
            }
            if points.len() < 2 {
                if let (Cap::Round, Some(&only)) = (pen.cap, points.first()) {
                    raw.push(disk_ref(only, half, unit));
                }
                continue;
            }
            let (head, tail) = (points[0], points[points.len() - 1]);
            if line.is_closed {
                points.push(head);
            }
            let ways: Vec<Point> = points
                .windows(2)
                .map(|pair| {
                    let length = span(pair[0], pair[1]);
                    std::array::from_fn(|axis| (pair[1][axis] - pair[0][axis]) / length)
                })
                .collect();
            let sides: Vec<Point> = ways.iter().map(|way| [-way[1] * half, way[0] * half]).collect();
            for (pair, &side) in points.windows(2).zip(&sides) {
                raw.push(vec![
                    plus(pair[0], side, 1.0),
                    plus(pair[1], side, 1.0),
                    plus(pair[1], side, -1.0),
                    plus(pair[0], side, -1.0),
                ]);
            }
            for joint in usize::from(!line.is_closed)..sides.len() {
                let (before, at) = ((joint + sides.len() - 1) % sides.len(), points[joint]);
                if pen.join == Join::Round {
                    raw.push(disk_ref(at, half, unit));
                    continue;
                }
                let (way, next) = (ways[before], ways[joint]);
                let cross = way[0] * next[1] - way[1] * next[0];
                for sign in [1.0, -1.0] {
                    let (a, b) = (plus(at, sides[before], sign), plus(at, sides[joint], sign));
                    if pen.join == Join::Miter && cross.abs() > 1e-6 {
                        let reach = ((b[0] - a[0]) * next[1] - (b[1] - a[1]) * next[0]) / cross;
                        let tip = plus(a, way, reach);
                        if reach > 0.0 && span(at, tip) <= half * pen.miter_limit {
                            raw.push(vec![at, a, tip, b]);
                            continue;
                        }
                    }
                    raw.push(vec![at, a, b]);
                }
            }
            if line.is_closed {
                continue;
            }
            let last = sides.len() - 1;
            match pen.cap {
                Cap::Butt => {}
                Cap::Round => raw.extend([disk_ref(head, half, unit), disk_ref(tail, half, unit)]),
                Cap::Square => {
                    let (back, ahead) = (plus(head, ways[0], -half), plus(tail, ways[last], half));
                    raw.extend([
                        vec![
                            plus(back, sides[0], 1.0),
                            plus(head, sides[0], 1.0),
                            plus(head, sides[0], -1.0),
                            plus(back, sides[0], -1.0),
                        ],
                        vec![
                            plus(tail, sides[last], 1.0),
                            plus(ahead, sides[last], 1.0),
                            plus(ahead, sides[last], -1.0),
                            plus(tail, sides[last], -1.0),
                        ],
                    ]);
                }
            }
        }
        raw.into_iter()
            .map(|polygon| oriented_ref(polygon.into_iter().map(|[x, y]| place.point(x, y)).collect()))
            .collect()
    }

    #[test]
    fn randomized_outline_placed_matches_scalar_reference() {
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
        let mut rng = Rng(0x517c_c1b7_2722_0a95);
        let caps = [Cap::Butt, Cap::Round, Cap::Square];
        let joins = [Join::Miter, Join::Round, Join::Bevel];
        for case in 0..200 {
            let cap = caps[case % 3];
            let join = joins[(case / 3) % 3];
            let pen = Pen {
                width: 0.5 + rng.f64() * 9.0,
                cap,
                join,
                miter_limit: 1.5 + rng.f64() * 12.0,
            };
            let unit = 0.5 + rng.f64() * 3.0;
            let place = match case % 5 {
                0 => crate::shape::Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: rng.f64() * 20.0 - 10.0, ty: rng.f64() * 20.0 - 10.0 },
                1 => crate::shape::Place { a: -1.5, b: 0.0, c: 0.0, d: 2.0, tx: 40.0, ty: -12.0 },
                2 => crate::shape::Place { a: 2.0, b: 0.0, c: 0.0, d: -1.25, tx: -5.0, ty: 33.0 },
                3 => {
                    let (s, c) = (rng.f64() * 2.0 * PI).sin_cos();
                    crate::shape::Place { a: c * 1.4, b: s * 1.4, c: -s * 1.4, d: c * 1.4, tx: 12.0, ty: 18.0 }
                }
                _ => crate::shape::Place { a: 1.2, b: 0.35, c: -0.45, d: 0.9, tx: 5.0, ty: 7.0 },
            };
            let mut elems = Vec::new();
            let contours = 1 + (rng.u64() % 3) as usize;
            for c in 0..contours {
                let p0 = [rng.f64() * 80.0 - 10.0, rng.f64() * 80.0 - 10.0];
                elems.push(Element::Move(p0));
                if case % 17 == 0 && c == 0 {
                    elems.push(Element::Line(p0));
                    continue;
                }
                let segs = 2 + (rng.u64() % 8) as usize;
                for _ in 0..segs {
                    if rng.u64().is_multiple_of(3) {
                        let c1 = [rng.f64() * 80.0 - 10.0, rng.f64() * 80.0 - 10.0];
                        let c2 = [rng.f64() * 80.0 - 10.0, rng.f64() * 80.0 - 10.0];
                        let end = [rng.f64() * 80.0 - 10.0, rng.f64() * 80.0 - 10.0];
                        elems.push(Element::Curve(c1, c2, end));
                    } else {
                        elems.push(Element::Line([rng.f64() * 80.0 - 10.0, rng.f64() * 80.0 - 10.0]));
                    }
                }
                if rng.u64().is_multiple_of(2) {
                    elems.push(Element::Close);
                }
            }
            let mut lines = polylines(&elems, unit);
            if case % 4 == 1 {
                let a = rng.f64() * 0.4;
                let b = a + 0.15 + rng.f64() * 0.45;
                lines = trimmed(lines, a, b);
            }
            if case % 4 == 2 {
                let pat = if case % 8 == 2 { vec![4.0, 2.5, 1.5] } else { vec![5.0, 3.0] };
                lines = dashed(lines, &pat, &polylines(&chorded(&elems), 1.0));
            }
            let mut got = Vec::new();
            outline_placed(&lines, &pen, unit, &place, |poly| got.push(poly.to_vec()));
            let want = outline_placed_ref(&lines, &pen, unit, &place);
            assert_eq!(got.len(), want.len(), "poly count diff on case {case}");
            for (idx, (g, w)) in got.iter().zip(&want).enumerate() {
                assert_eq!(g.len(), w.len(), "vert count diff on case {case} poly {idx}");
                for (gp, wp) in g.iter().zip(w) {
                    assert_eq!(gp[0].to_bits(), wp[0].to_bits(), "x diff on case {case} poly {idx}");
                    assert_eq!(gp[1].to_bits(), wp[1].to_bits(), "y diff on case {case} poly {idx}");
                }
            }
        }
    }
}
