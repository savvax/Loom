use crate::blocks::{Colors, HALVES, LANES, alphas, colors, each, padded, spread};
use crate::canvas::{Area, Canvas, over_color, over_levels, over_runs, over_table, over_table_axial};
use crate::grid::{Color, Image, Level, Spot, Spots, levels, times};
use crate::number::{least, most};
use crate::outline::{Element, Pen, Point, chorded, dashed, outline_placed, polylines, stroke_buffer, trimmed};
use crate::round::{Round, shaped};
use crate::runs::{Runs, fill_edges, push_placed_polygon_edges, push_polygon_edges};
use crate::sampler::sampled;
use crate::shape::Place;
use std::f64::consts::PI;
use std::ops::Range;

const STEPS: usize = 1024;

#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    pub image: Image<'a>,
    pub corner: Point,
    pub size: Point,
    pub is_nearest: bool,
    pub tint: Option<[f32; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spread {
    Axial,
    Radial,
    Conic,
}

#[derive(Clone, Copy, Debug)]
pub struct Gradient<'a> {
    pub spread: Spread,
    pub size: Point,
    pub start: Point,
    pub end: Point,
    pub colors: &'a [[f32; 4]],
    pub places: Option<&'a [f64]>,
}

pub(crate) struct Picture<'a> {
    look: &'a Look<'a>,
    inverse: &'a Place,
    coverage: Runs,
    area: Area,
    scale: Point,
    spots: Vec<Spot>,
    is_whole: bool,
}

#[derive(Default)]
pub(crate) struct Mixed {
    rows: [Option<usize>; 2],
    lines: [Vec<Colors>; 2],
}

impl<'a> Picture<'a> {
    pub fn new(look: &'a Look, area: &Area, inverse: &'a Place, frame: &Round, clip: Option<&Round>) -> Self {
        let coverage = if look.size[0] > 0.0 && look.size[1] > 0.0 {
            let shapes: Vec<&Round> = std::iter::once(frame).chain(clip).collect();
            shaped(area, inverse, &shapes, |point| {
                let covered = frame.coverage(point);
                clip.map_or(covered, |clip| covered * clip.coverage(point))
            })
        } else {
            Runs::new(area.rows.start)
        };
        let scale = [look.image.width as f64 / look.size[0], look.image.height as f64 / look.size[1]];
        let area = coverage.area();
        let mut result = Self { look, inverse, coverage, area, scale, spots: Vec::new(), is_whole: false };
        if inverse.is_upright() {
            let spot = |column: i64| {
                let at = result.place(inverse.center(column, 0)[0], 0);
                Spot::new(at, look.image.width, look.is_nearest)
            };
            result.spots = result.area.columns.clone().map(spot).collect();
            result.is_whole = look.tint.is_none()
                && result.spots.iter().all(|spot| spot.blend == 0.0)
                && result.spots.windows(2).all(|pair| pair[1].first == pair[0].first + 1);
        }
        result
    }

    pub fn area(&self) -> &Area {
        &self.area
    }

    #[inline(always)]
    fn place(&self, at: f64, axis: usize) -> f64 {
        let at = (at - self.look.corner[axis]) * self.scale[axis];
        if self.look.is_nearest {
            most(0.0, least(at, [self.look.image.width, self.look.image.height][axis] as f64))
        } else {
            most(-1e9, least(1e9, at))
        }
    }

    pub fn paint(&self, state: &mut Mixed, row: i64, first: i64, out: &mut [Level]) {
        let (image, runs) = (&self.look.image, self.coverage.row(row));
        if !self.inverse.is_upright() {
            return over_runs(out, first, runs, |index| self.turned(first + index as i64, row));
        }
        let down = Spot::new(self.place(self.inverse.center(0, row)[1], 1), image.height, self.look.is_nearest);
        let spots = &self.spots[(first - self.area.columns.start) as usize..][..out.len()];
        if self.is_whole && down.blend == 0.0 && !spots.is_empty() {
            return over_levels(out, first, runs, &image.row(down.first)[spots[0].first..]);
        }
        for row in [down.first, down.second] {
            if state.rows[row % 2] != Some(row) {
                state.rows[row % 2] = Some(row);
                let levels = image.row(row);
                state.lines[row % 2].clear();
                state.lines[row % 2].extend(spots.chunks(LANES).map(|spots| {
                    let spots: [Spot; LANES] = padded(spots);
                    let parts = spread(&spots.map(|spot| spot.blend));
                    let left = colors(&spots.map(|spot| levels[spot.first]));
                    let right = colors(&spots.map(|spot| levels[spot.second]));
                    each(|index| left[index] * (1.0 - parts[index]) + right[index] * parts[index])
                }));
            }
        }
        let [upper, lower] = [down.first, down.second].map(|row| &state.lines[row % 2]);
        over_runs(out, first, runs, |index| {
            let (upper, lower) = (&upper[index / LANES], &lower[index / LANES]);
            self.tinted(each(|index| upper[index] * (1.0 - down.blend) + lower[index] * down.blend))
        });
    }

    fn turned(&self, first: i64, row: i64) -> Colors {
        let (left, y) = (first as f64, row as f64 + 0.5);
        let Place { a, b, c, d, tx, ty } = *self.inverse;
        let image = &self.look.image;
        let spots = |axis: usize, step: f64, shift: f64, origin: f64, count: usize| {
            let places = HALVES.map(|half| self.place(step * (left + half) + shift + origin, axis));
            Spots::new(&places, count, self.look.is_nearest)
        };
        self.tinted(sampled(image, &spots(0, a, c * y, tx, image.width), &spots(1, b, d * y, ty, image.height)))
    }

    fn tinted(&self, colors: Colors) -> Colors {
        match self.look.tint {
            Some(tint) => {
                let alphas = alphas(&colors);
                each(|index| tint[index % 4] * alphas[index])
            }
            None => colors,
        }
    }
}

impl Canvas {
    pub fn draw_image(&mut self, look: &Look, area: &Area, inverse: &Place, frame: &Round, clip: Option<&Round>) {
        let picture = Picture::new(look, area, inverse, frame, clip);
        self.change_with(picture.area(), 4, |state, row, first, line| picture.paint(state, row, first, line));
    }

    pub fn draw_bilinear(&mut self, image: Image, area: &Area, [l, t, r, b]: [f32; 4], opacity: f32) {
        let area = self.whole().shared(area);
        if area.is_empty() || !(r > l && b > t && opacity > 0.0) {
            return;
        }
        let sx = 1.0 / ((r - l) / image.width as f32);
        let sy = 1.0 / ((b - t) / image.height as f32);
        let shift = [-l * sx, -t * sy];
        if ![sx, sy, shift[0], shift[1], opacity].into_iter().all(f32::is_finite) || sx == 0.0 || sy == 0.0 {
            return;
        }
        let plan =
            crate::bilinear::Bilinear::new(area.columns.clone(), area.rows.clone(), image.size(), [sx, sy], shift);
        self.change_with(&area, 4, |lines, y, _, out| plan.paint(lines, y, |row| image.row(row), out, opacity, None));
    }

    pub fn shade_alpha(
        &mut self,
        colors: &[[f32; 4]],
        places: &[f64],
        parameter: impl Fn(f64, f64) -> Option<f64> + Sync,
    ) {
        if colors.is_empty() {
            return;
        }
        let table = ramp_table(colors, Some(places));
        self.change_with(&self.whole().clone(), 4, |(), row, first, line| {
            for (x, pixel) in (first..).zip(line) {
                if pixel[3] != 0 {
                    let part = parameter(x as f64 + 0.5, row as f64 + 0.5);
                    *pixel = part.map_or([0; 4], |value| {
                        let index = (value.clamp(0., 1.) * (STEPS - 1) as f64).round() as usize;
                        crate::grid::levels(times(table[index], f32::from(pixel[3])))
                    });
                }
            }
        });
    }

    pub fn draw_gradient(&mut self, gradient: &Gradient, area: &Area, inverse: &Place, round: &Round) {
        if !(gradient.size[0] > 0.0 && gradient.size[1] > 0.0) || gradient.colors.is_empty() {
            return;
        }
        let table = ramp_table(gradient.colors, gradient.places);
        let along: Point = std::array::from_fn(|axis| gradient.end[axis] - gradient.start[axis]);
        let coverage = shaped(area, inverse, &[round], |point| round.coverage(point));
        let (length, turn) = (along[0] * along[0] + along[1] * along[1], along[1].atan2(along[0]));
        let index = |column: i64, row: i64| {
            let point = inverse.center(column, row);
            let [x, y]: Point = std::array::from_fn(|axis| point[axis] / gradient.size[axis] - gradient.start[axis]);
            let part = match gradient.spread {
                Spread::Axial if length > 0.0 => (x * along[0] + y * along[1]) / length,
                Spread::Axial => 0.0,
                Spread::Radial if along[0] != 0.0 && along[1] != 0.0 => (x / along[0]).hypot(y / along[1]),
                Spread::Radial => 1.0,
                Spread::Conic => {
                    let angle = (y.atan2(x) - turn) / (2.0 * PI);
                    angle - angle.floor()
                }
            };
            step(part)
        };
        let color = |column: i64, row: i64| table[index(column, row)];
        let is_straight = gradient.spread == Spread::Axial && inverse.is_upright();
        let Area { columns, rows } = coverage.area();
        let by_parts = inverse.is_upright()
            && !columns.is_empty()
            && !rows.is_empty()
            && match gradient.spread {
                Spread::Axial => length > 0.0,
                Spread::Radial => along[0] != 0.0 && along[1] != 0.0,
                Spread::Conic => true,
            };
        let across: Vec<f64> = if by_parts {
            columns
                .clone()
                .map(|column| {
                    let x = inverse.center(column, rows.start)[0] / gradient.size[0] - gradient.start[0];
                    match gradient.spread {
                        Spread::Axial => x * along[0],
                        Spread::Radial => x / along[0],
                        Spread::Conic => x,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let down = |row: i64| {
            let y = inverse.center(columns.start, row)[1] / gradient.size[1] - gradient.start[1];
            match gradient.spread {
                Spread::Axial => y * along[1],
                Spread::Radial => y / along[1],
                Spread::Conic => y,
            }
        };
        let is_vertical = is_straight && along[0] == 0.0;
        let all_opaque = table.iter().all(|color| color[3] == 1.0);
        let use_precomputed = !is_vertical && (columns.end - columns.start) * (rows.end - rows.start) >= 256;
        let mut precomputed_arr = [[0u8; 4]; STEPS];
        if use_precomputed {
            for (dst, &c) in precomputed_arr.iter_mut().zip(&table) {
                *dst = levels(times(c, 255.0));
            }
        }
        let precomputed = use_precomputed.then_some(&precomputed_arr[..]);
        let shared: Vec<usize> = if is_straight && along[1] == 0.0 && !rows.is_empty() {
            columns.clone().map(|column| index(column, rows.start)).collect()
        } else {
            Vec::new()
        };
        let inv_length = if length > 0.0 { 1.0 / length } else { 0.0 };
        let safe_across =
            gradient.spread == Spread::Radial && by_parts && across.iter().all(|a| a.abs() < 1e100);
        let effort = match gradient.spread {
            Spread::Conic => 12,
            Spread::Radial => 4,
            Spread::Axial => 2,
        };
        self.change_runs(&coverage, effort, |lut, row, first, value, out| {
            let base = (first - columns.start) as usize;
            if is_vertical {
                over_color(out, times(color(columns.start, row), value), None);
            } else if !shared.is_empty() {
                let row_ids = &shared[base..base + out.len()];
                over_table(out, value, &table, precomputed, all_opaque, Some(lut), |at| row_ids[at]);
            } else if by_parts {
                let down = down(row);
                let row_across = &across[base..base + out.len()];
                match gradient.spread {
                    Spread::Axial => {
                        over_table_axial(
                            out,
                            value,
                            &table,
                            precomputed,
                            all_opaque,
                            Some(lut),
                            row_across,
                            down,
                            inv_length,
                            step,
                        );
                    }
                    Spread::Radial => {
                        if safe_across && down.abs() < 1e100 {
                            let down_sq = down * down;
                            over_table(out, value, &table, precomputed, all_opaque, Some(lut), |at| {
                                let a = row_across[at];
                                step((a * a + down_sq).sqrt())
                            });
                        } else {
                            over_table(out, value, &table, precomputed, all_opaque, Some(lut), |at| {
                                step(row_across[at].hypot(down))
                            });
                        }
                    }
                    Spread::Conic => {
                        over_table(out, value, &table, precomputed, all_opaque, Some(lut), |at| {
                            let angle = (down.atan2(row_across[at]) - turn) / (2.0 * PI);
                            step(angle - angle.floor())
                        });
                    }
                }
            } else {
                over_table(out, value, &table, precomputed, all_opaque, Some(lut), |at| {
                    index(first + at as i64, row)
                });
            }
        });
    }

    pub fn fill_path(&mut self, path: &[Element], color: [f32; 4], even_odd: bool, place: &Place, unit: f64) {
        if color[3] > 0.0 && unit > 0.0 && unit.is_finite() {
            let lines = polylines(path, unit);
            let area = self.whole();
            let (left, top) = (area.columns.start as f64, area.rows.start as f64);
            let total_edges: usize = lines.iter().map(|line| line.points.len()).sum();
            let mut edges = Vec::with_capacity(total_edges);
            for line in &lines {
                push_placed_polygon_edges(&line.points, place, left, top, &mut edges);
            }
            let coverage = fill_edges(edges, even_odd, area);
            self.fill(color, &coverage);
        }
    }

    pub fn stroke_path(
        &mut self,
        path: &[Element],
        color: [f32; 4],
        pen: &Pen,
        kept: Range<f64>,
        dash: &[f64],
        place: &Place,
        unit: f64,
    ) {
        if color[3] > 0.0 && pen.width > 0.0 && unit > 0.0 && unit.is_finite() {
            let mut lines = trimmed(polylines(path, unit), kept.start, kept.end);
            if !dash.is_empty() {
                lines = dashed(lines, dash, &polylines(&chorded(path), 1.0));
            }
            let area = self.whole();
            let (left, top) = (area.columns.start as f64, area.rows.start as f64);
            let total_pts: usize = lines.iter().map(|line| line.points.len()).sum();
            let mut edges = stroke_buffer(total_pts, pen.vertices_per_point(unit));
            outline_placed(&lines, pen, unit, place, |polygon| {
                push_polygon_edges(polygon, left, top, &mut edges);
            });
            let coverage = fill_edges(edges, false, area);
            self.fill(color, &coverage);
        }
    }
}

fn step(part: f64) -> usize {
    let at = most(0.0, least(1.0, part)) * (STEPS - 1) as f64;
    let whole = at as usize;
    whole + usize::from(at - whole as f64 >= 0.5)
}

fn ramp_table(colors: &[Color], places: Option<&[f64]>) -> [Color; STEPS] {
    let (Some(&first), Some(&last)) = (colors.first(), colors.last()) else { return [[0.0; 4]; STEPS] };
    let places = places.filter(|places| places.len() == colors.len());
    let denom = (colors.len() - 1).max(1) as f64;
    let place_at = |i: usize| match places {
        Some(p) => p[i],
        None => i as f64 / denom,
    };
    let mut table = [[0.0; 4]; STEPS];
    let mut segment = 0;
    let p0 = place_at(0);
    for (i, slot) in table.iter_mut().enumerate() {
        let at = i as f64 / (STEPS - 1) as f64;
        while segment + 1 < colors.len() && at >= place_at(segment + 1) {
            segment += 1;
        }
        let mut color = if at < p0 { first } else { last };
        if at >= p0 && segment + 1 < colors.len() {
            let p_cur = place_at(segment);
            let span = place_at(segment + 1) - p_cur;
            let part = if span > 0.0 { (at - p_cur) / span } else { 1.0 } as f32;
            color = crate::grid::mix(colors[segment], colors[segment + 1], part);
        }
        *slot = crate::ramp::premultiplied(color);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::over_color;
    use crate::ink::{Ink, Outline};
    use crate::outline::{Cap, Join};

    fn draw_gradient_reference(canvas: &mut Canvas, gradient: &Gradient, area: &Area, inverse: &Place, round: &Round) {
        if !(gradient.size[0] > 0.0 && gradient.size[1] > 0.0) || gradient.colors.is_empty() {
            return;
        }
        let table = ramp_table(gradient.colors, gradient.places);
        let along: Point = std::array::from_fn(|axis| gradient.end[axis] - gradient.start[axis]);
        let coverage = shaped(area, inverse, &[round], |point| round.coverage(point));
        let (length, turn) = (along[0] * along[0] + along[1] * along[1], along[1].atan2(along[0]));
        canvas.change_runs(&coverage, 1, |_lut, row, first, value, out| {
            for (at, pixel) in out.iter_mut().enumerate() {
                let point = inverse.center(first + at as i64, row);
                let [x, y]: Point = std::array::from_fn(|axis| point[axis] / gradient.size[axis] - gradient.start[axis]);
                let part = match gradient.spread {
                    Spread::Axial if length > 0.0 => (x * along[0] + y * along[1]) / length,
                    Spread::Axial => 0.0,
                    Spread::Radial if along[0] != 0.0 && along[1] != 0.0 => (x / along[0]).hypot(y / along[1]),
                    Spread::Radial => 1.0,
                    Spread::Conic => {
                        let angle = (y.atan2(x) - turn) / (2.0 * PI);
                        angle - angle.floor()
                    }
                };
                over_color(std::slice::from_mut(pixel), times(table[step(part)], value), None);
            }
        });
    }

    struct TestRng(u64);
    impl TestRng {
        fn u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.0
        }
        fn f64(&mut self) -> f64 {
            ((self.u64() >> 40) as f64) / ((1u32 << 24) as f64)
        }
    }

    #[test]
    fn randomized_gradients_match_scalar_reference() {
        let mut rng = TestRng(0x1234_5678_9abc_def0);
        let spreads = [Spread::Axial, Spread::Radial, Spread::Conic];
        for case in 0..180 {
            let spread = spreads[case % 3];
            let ox = if case % 4 == 0 { -7 } else { 0 };
            let oy = if case % 5 == 0 { -5 } else { 0 };
            let w = 20 + (rng.u64() % 36) as i64;
            let h = 20 + (rng.u64() % 36) as i64;
            let area = Area { columns: ox..ox + w, rows: oy..oy + h };
            let stops = 1 + (rng.u64() % 5) as usize;
            let colors: Vec<Color> = (0..stops)
                .map(|_| {
                    let a = if case % 3 == 0 { 1.0 } else { 0.2 + 0.8 * rng.f64() as f32 };
                    [rng.f64() as f32, rng.f64() as f32, rng.f64() as f32, a]
                })
                .collect();
            let mut places: Vec<f64> = (0..stops).map(|_| rng.f64()).collect();
            places.sort_by(f64::total_cmp);
            let use_places = case % 2 == 0;
            let gradient = Gradient {
                spread,
                size: [w as f64, h as f64],
                start: [rng.f64(), rng.f64()],
                end: [rng.f64(), rng.f64()],
                colors: &colors,
                places: use_places.then_some(&places[..]),
            };
            let inverse = if case % 4 == 3 {
                let (s, c) = (rng.f64() * 2.0 * PI).sin_cos();
                Place { a: c, b: s, c: -s, d: c, tx: 2.0, ty: -3.0 }
            } else {
                Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: -ox as f64, ty: -oy as f64 }
            };
            let round = Round {
                middle: [w as f64 * 0.5, h as f64 * 0.5],
                size: [w as f64 * 0.9, h as f64 * 0.9],
                radius: 4.0 + rng.f64() * 8.0,
                corners: [true, case % 2 == 0, true, case % 3 != 0],
                unit: 1.0 + rng.f64(),
                continuous: case % 2 == 0,
            };
            let mut got = Canvas::new(ox, oy, w as usize, h as usize).unwrap();
            let mut want = Canvas::new(ox, oy, w as usize, h as usize).unwrap();
            let bg = [0.25_f32, 0.35, 0.45, if case % 2 == 0 { 0.8 } else { 0.0 }];
            if bg[3] > 0.0 {
                let full = shaped(&area, &inverse, &[&round], |_| 1.0);
                got.fill(bg, &full);
                want.fill(bg, &full);
            }
            got.draw_gradient(&gradient, &area, &inverse, &round);
            draw_gradient_reference(&mut want, &gradient, &area, &inverse, &round);
            assert_eq!(got.bytes(), want.bytes(), "gradient diff on case {case} ({spread:?})");
        }
    }

    #[test]
    fn randomized_path_fill_stroke_and_ink_match_scalar_reference() {
        let mut rng = TestRng(0xdead_beef_cafe_babe);
        let caps = [Cap::Butt, Cap::Round, Cap::Square];
        let joins = [Join::Miter, Join::Round, Join::Bevel];
        for case in 0..120 {
            let ox = if case % 3 == 0 { -9 } else { 0 };
            let oy = if case % 4 == 0 { -7 } else { 0 };
            let w = 36 + (rng.u64() % 28) as i64;
            let h = 36 + (rng.u64() % 28) as i64;
            let mut elems = Vec::new();
            let contours = 1 + (rng.u64() % 2) as usize;
            for _ in 0..contours {
                elems.push(Element::Move([rng.f64() * w as f64, rng.f64() * h as f64]));
                for _ in 0..(3 + rng.u64() % 5) {
                    if rng.u64().is_multiple_of(2) {
                        elems.push(Element::Curve(
                            [rng.f64() * w as f64, rng.f64() * h as f64],
                            [rng.f64() * w as f64, rng.f64() * h as f64],
                            [rng.f64() * w as f64, rng.f64() * h as f64],
                        ));
                    } else {
                        elems.push(Element::Line([rng.f64() * w as f64, rng.f64() * h as f64]));
                    }
                }
                if rng.u64().is_multiple_of(2) {
                    elems.push(Element::Close);
                }
            }
            let place = if case % 3 == 1 {
                let (s, c) = (rng.f64() * 2.0 * PI).sin_cos();
                Place { a: c, b: s, c: -s, d: c, tx: ox as f64 + w as f64 * 0.4, ty: oy as f64 + h as f64 * 0.4 }
            } else {
                Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: ox as f64, ty: oy as f64 }
            };
            let pen = Pen {
                width: 1.5 + rng.f64() * 4.5,
                cap: caps[case % 3],
                join: joins[(case / 3) % 3],
                miter_limit: 2.0 + rng.f64() * 8.0,
            };
            let color = [rng.f64() as f32, rng.f64() as f32, rng.f64() as f32, 0.3 + 0.7 * rng.f64() as f32];
            let unit = 1.0 + rng.f64();
            let dash: &[f64] = if case % 3 == 0 { &[5.0, 3.0] } else { &[] };
            let trim = if case % 4 == 1 { 0.1..0.85 } else { 0.0..1.0 };

            let mut got_fill = Canvas::new(ox, oy, w as usize, h as usize).unwrap();
            let mut want_fill = Canvas::new(ox, oy, w as usize, h as usize).unwrap();
            let even_odd = case % 2 == 1;
            got_fill.fill_path(&elems, color, even_odd, &place, unit);
            let lines = polylines(&elems, unit);
            let polys: Vec<Vec<Point>> =
                lines.iter().map(|line| line.points.iter().map(|&[x, y]| place.point(x, y)).collect()).collect();
            let cov = crate::runs::fill(&polys, even_odd, want_fill.whole());
            want_fill.fill(color, &cov);
            assert_eq!(got_fill.bytes(), want_fill.bytes(), "fill_path diff on case {case}");

            let mut got_stroke = Canvas::new(ox, oy, w as usize, h as usize).unwrap();
            let mut want_stroke = Canvas::new(ox, oy, w as usize, h as usize).unwrap();
            got_stroke.stroke_path(&elems, color, &pen, trim.clone(), dash, &place, unit);
            let mut stroke_lines = trimmed(polylines(&elems, unit), trim.start, trim.end);
            if !dash.is_empty() {
                stroke_lines = dashed(stroke_lines, dash, &polylines(&chorded(&elems), 1.0));
            }
            let mut stroke_polys = Vec::new();
            outline_placed(&stroke_lines, &pen, unit, &place, |poly| stroke_polys.push(poly.to_vec()));
            let stroke_cov = crate::runs::fill(&stroke_polys, false, want_stroke.whole());
            want_stroke.fill(color, &stroke_cov);
            assert_eq!(got_stroke.bytes(), want_stroke.bytes(), "stroke_path diff on case {case}");

            let area = Area { columns: ox..ox + w, rows: oy..oy + h };
            let mut ink = Ink::new(Canvas::new(ox, oy, w as usize, h as usize).unwrap(), &area);
            ink.clip(&Outline::Path { elements: &elems, place, unit });
            ink.stroke(&elems, color, &pen, dash, &place, unit);
            let mut ref_canvas = Canvas::new(ox, oy, w as usize, h as usize).unwrap();
            let clip_cov = crate::runs::fill(&polys, false, &area).in_levels();
            let mut ink_lines = polylines(&elems, unit);
            if !dash.is_empty() {
                ink_lines = dashed(ink_lines, dash, &polylines(&chorded(&elems), 1.0));
            }
            let mut ink_polys = Vec::new();
            outline_placed(&ink_lines, &pen, unit, &place, |poly| ink_polys.push(poly.to_vec()));
            let ink_cov = crate::runs::fill(&ink_polys, false, &area).in_levels().masked(&clip_cov);
            ref_canvas.fill(color, &ink_cov);
            assert_eq!(ink.canvas().bytes(), ref_canvas.bytes(), "ink diff on case {case}");
        }
    }
}
