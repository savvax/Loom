use crate::Error;
use crate::blocks::{Colors, LANES, alphas, colors, each, in_blocks, over, padded, put_over, rounded, same, spread};
use crate::grid::{Color, Image, Level, color, levels, mix, times};
use crate::number::{least, most};
use crate::program::Program;
use crate::ramp::{Ramp, premultiplied};
use crate::resample::Band;
use crate::sampler::{Line, Sampler};
use crate::shape::{Row, Shape, around, joined, overlap};
use crate::strips::{share, workers};
use std::ops::Range;

#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub width: usize,
    pub height: usize,
    pub bytes_per_row: usize,
    pub is_opaque: bool,
}

#[derive(Clone, Debug)]
pub struct Clip<'a> {
    pub columns: Range<usize>,
    pub rows: Range<usize>,
    pub mask: Option<&'a [f32]>,
    pub is_crisp: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blend {
    Normal,
    Copy,
    SoftLight,
    SourceIn,
    DestinationIn,
    DestinationOut,
    Difference,
}

enum Source<'a> {
    Clear,
    Color(Color),
    Ramp(Ramp),
    Picture(Sampler<'a>),
}

struct Cut<'a> {
    shape: Shape,
    sampler: Option<Sampler<'a>>,
}

struct Step<'a> {
    source: Source<'a>,
    shape: Option<Shape>,
    blend: Blend,
    opacity: f32,
}

pub fn draw(
    pixels: &mut [u8],
    page: &Page,
    program: &[f64],
    images: &[Image],
    clip: Option<&Clip>,
) -> Result<(), Error> {
    let bytes = page.height.checked_mul(page.bytes_per_row).ok_or(Error::BadPage)?;
    if page.width == 0 || page.height == 0 || page.bytes_per_row / 4 < page.width || pixels.len() < bytes {
        return Err(Error::BadPage);
    }
    if clip.and_then(|clip| clip.mask).is_some_and(|mask| mask.len() != page.width * page.height) {
        return Err(Error::BadMask);
    }
    let mut program = Program::new(program);
    let mut cuts = Some(Vec::new());
    while !program.is_empty() {
        if program.flag()? {
            cuts = read_cuts(&mut program, page, images)?;
        } else if let (Some(step), Some(cuts)) = (read_step(&mut program, page, images)?, &cuts) {
            paint(pixels, page, &step, cuts, clip);
        }
    }
    Ok(())
}

pub fn bounds(program: &[f64]) -> Result<Option<[f64; 4]>, Error> {
    let mut program = Program::new(program);
    Ok(program.path()?.bounds().map(|bounds| [bounds.min_x, bounds.min_y, bounds.width, bounds.height]))
}

pub fn coverage(program: &[f64], width: usize, height: usize, even_odd: bool, values: &mut [f32]) -> Result<(), Error> {
    if width.checked_mul(height).is_none_or(|count| count > 1 << 28 || count != values.len()) {
        return Err(Error::BadPage);
    }
    let mut program = Program::new(program);
    let mut shapes = Vec::new();
    while !program.is_empty() {
        let (transform, inverse) = (program.place()?, program.place()?);
        shapes.extend(program.shape(&transform, inverse)?);
    }
    joined(&shapes, even_odd, width, height, values);
    Ok(())
}

fn visible(shape: &Shape, page: &Page) -> Option<(Range<usize>, Range<usize>)> {
    let (columns, rows) = (shape.columns(page.width), shape.rows(page.height));
    (!columns.is_empty() && !rows.is_empty()).then_some((columns, rows))
}

fn read_cuts<'a>(program: &mut Program<'a>, page: &Page, images: &[Image<'a>]) -> Result<Option<Vec<Cut<'a>>>, Error> {
    let mut cuts = Some(Vec::new());
    for _ in 0..program.count()? {
        let cut = read_cut(program, page, images)?;
        cuts = cuts.zip(cut).map(|(mut cuts, cut)| {
            cuts.push(cut);
            cuts
        });
    }
    Ok(cuts)
}

fn read_cut<'a>(program: &mut Program<'a>, page: &Page, images: &[Image<'a>]) -> Result<Option<Cut<'a>>, Error> {
    if !program.flag()? {
        let (transform, inverse) = (program.place()?, program.place()?);
        return Ok(program.shape(&transform, inverse)?.map(|shape| Cut { shape, sampler: None }));
    }
    Ok(read_picture(program, page, images)?.map(|(shape, sampler)| Cut { shape, sampler: Some(sampler) }))
}

fn read_picture<'a>(
    program: &mut Program<'a>,
    page: &Page,
    images: &[Image<'a>],
) -> Result<Option<(Shape, Sampler<'a>)>, Error> {
    let (transform, inverse, rect, frame) = (program.place()?, program.place()?, program.bounds()?, program.array()?);
    let (quality, shown) = (program.quality()?, program.array()?);
    let index = program.count()?;
    let Some(shape) = Shape::new(crate::shape::Kind::Rect, &rect, &transform, inverse, frame) else { return Ok(None) };
    let Some(visible) = visible(&shape, page) else { return Ok(None) };
    let image = images.get(index).copied().ok_or(Error::BadImage)?;
    Ok(Sampler::new(image, &rect, quality, inverse, &visible, shown).map(|sampler| (shape, sampler)))
}

fn read_step<'a>(program: &mut Program<'a>, page: &Page, images: &[Image<'a>]) -> Result<Option<Step<'a>>, Error> {
    let blend = match program.count()? {
        0 => Blend::Normal,
        1 => Blend::Copy,
        2 => Blend::SoftLight,
        3 => Blend::SourceIn,
        4 => Blend::DestinationIn,
        5 => Blend::DestinationOut,
        6 => Blend::Difference,
        _ => return Err(Error::BadProgram),
    };
    let opacity = most(0.0, least(1.0, program.number()?)) as f32;
    let step = |source, shape| Some(Step { source, shape, blend, opacity });
    match program.count()? {
        kind @ 0..=2 => {
            let source = if kind == 0 { Source::Clear } else { Source::Color(premultiplied(program.color()?)) };
            let hole = kind == 2 && program.flag()?;
            let (transform, inverse) = (program.place()?, program.place()?);
            let mut shape = program.shape(&transform, inverse)?;
            if hole {
                let hole = program.shape(&transform, inverse)?;
                if let Some(shape) = &mut shape {
                    shape.hole = hole.map(Box::new);
                }
            }
            Ok(shape.and_then(|shape| step(source, Some(shape))))
        }
        3 => Ok(read_picture(program, page, images)?
            .and_then(|(shape, sampler)| step(Source::Picture(sampler), Some(shape)))),
        4 => {
            let (transform, inverse) = (program.place()?, program.place()?);
            let (start, end) = (program.array()?, program.array()?);
            let mut colors = Vec::new();
            for _ in 0..program.count()? {
                colors.push(program.color()?);
            }
            let count = program.count()?;
            let locations = if count > 0 { Some(program.take(count)?) } else { None };
            if transform.a * transform.d - transform.b * transform.c == 0.0 {
                return Ok(None);
            }
            Ok(Ramp::new(&colors, locations, start, end, inverse).and_then(|ramp| step(Source::Ramp(ramp), None)))
        }
        _ => Err(Error::BadProgram),
    }
}

fn clamped(range: Range<usize>, limits: &Range<usize>) -> Range<usize> {
    let within = |at: usize| at.max(limits.start).min(limits.end.max(limits.start));
    within(range.start)..within(range.end)
}

fn shared(first: &Range<usize>, second: &Range<usize>) -> Range<usize> {
    first.start.max(second.start)..first.end.min(second.end)
}

struct Painter<'a> {
    step: &'a Step<'a>,
    cuts: &'a [Cut<'a>],
    clip: Option<&'a Clip<'a>>,
    columns: Range<usize>,
    width: usize,
    filled: Level,
    blend: Blend,
}

struct Lines {
    row: Option<Row>,
    cuts: Vec<(Row, Band)>,
    coverage: Vec<f32>,
    band: Band,
}

enum Paint<'a> {
    Plain(Level, Colors),
    Color(Colors),
    Ramp(&'a Ramp, usize),
    Line(Line<'a>, usize),
}

fn paint(pixels: &mut [u8], page: &Page, step: &Step, cuts: &[Cut], clip: Option<&Clip>) {
    let (mut columns, mut rows) = match &step.shape {
        Some(shape) => (shape.columns(page.width), shape.rows(page.height)),
        None => (0..page.width, 0..page.height),
    };
    if let Some(clip) = clip {
        (columns, rows) = (clamped(columns, &clip.columns), clamped(rows, &clip.rows));
    }
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    let is_opaque = matches!(&step.source, Source::Ramp(ramp) if ramp.is_opaque() && step.opacity == 1.0);
    let painter = Painter {
        step,
        cuts,
        clip,
        columns,
        width: page.width,
        filled: [0, 0, 0, if page.is_opaque { 255 } else { 0 }],
        blend: match (&step.source, step.blend) {
            (Source::Clear, _) => Blend::Copy,
            (_, Blend::Normal) if is_opaque => Blend::Copy,
            (_, blend) => blend,
        },
    };
    let row = page.bytes_per_row;
    let lines = &mut pixels[rows.start * row..rows.end * row];
    if painter.columns.len() * rows.len() <= LANES
        && cuts.is_empty()
        && clip.is_none_or(|clip| clip.mask.is_none() && !clip.is_crisp)
        && step.blend == Blend::Normal
        && let Source::Color(source) = step.source
        && let Some(rect) = step.shape.as_ref().and_then(Shape::rect)
    {
        return painter.small_rect(lines, row, rows.start, rect, times(source, step.opacity));
    }
    let source_effort = if let Source::Picture(sampler) = &step.source { sampler.effort() } else { 1 };
    let shape_effort = step.shape.as_ref().map_or(1, Shape::effort);
    let cuts_effort: usize = cuts.iter().map(|cut| cut.shape.effort().saturating_sub(1)).sum();
    let effort = source_effort.max(shape_effort).saturating_add(cuts_effort);
    let workers = workers(rows.len() * painter.columns.len() * effort, rows.len());
    let count = rows.len().div_ceil(workers);
    share(lines.chunks_mut(count * row).enumerate(), workers, |(index, part)| {
        painter.paint(part, row, rows.start + index * count);
    });
}

impl Painter<'_> {
    fn small_rect(
        &self,
        lines: &mut [u8],
        stride: usize,
        top: usize,
        [left, low, right, high]: [f64; 4],
        source: Color,
    ) {
        let bytes = self.columns.start * 4..self.columns.end * 4;
        for (y, line) in (top..).zip(lines.chunks_exact_mut(stride)) {
            let height = overlap(y, low, high);
            for (x, out) in self.columns.clone().zip(line[bytes.clone()].as_chunks_mut::<4>().0) {
                let part = (overlap(x, left, right) * height) as f32;
                if part > 0.0 {
                    let under = color(*out);
                    let blended = std::array::from_fn(|i| source[i] + under[i] * (1.0 - source[3]));
                    let mixed = if part == 1.0 { blended } else { mix(under, blended, part) };
                    *out = over_filled(levels(times(mixed, 255.0)), self.filled);
                }
            }
        }
    }

    fn paint(&self, lines: &mut [u8], bytes_per_row: usize, top: usize) {
        let mut state = Lines {
            row: self.step.shape.as_ref().map(|shape| shape.row(&self.columns)),
            cuts: self.cuts.iter().map(|cut| (cut.shape.row(&self.columns), Band::default())).collect(),
            coverage: Vec::new(),
            band: Band::default(),
        };
        let bytes = self.columns.start * 4..self.columns.end * 4;
        for (index, line) in lines.chunks_mut(bytes_per_row).enumerate() {
            self.paint_line(line[bytes.clone()].as_chunks_mut().0, top + index, &mut state);
        }
    }

    fn paint_line(&self, out: &mut [Level], y: usize, state: &mut Lines) {
        let (mut shown, mut solid) = (0..out.len(), 0..out.len());
        if let (Some(shape), Some(row)) = (&self.step.shape, &mut state.row) {
            shape.fill(row, &self.columns, y);
            (shown, solid) = (row.shown.clone(), row.solid.clone());
        }
        for (cut, (row, _)) in self.cuts.iter().zip(&mut state.cuts) {
            cut.shape.fill(row, &self.columns, y);
            (shown, solid) = (shared(&shown, &row.shown), shared(&solid, &row.solid));
            if let Some(sampler) = &cut.sampler {
                let columns = clamped(sampler.columns.clone(), &self.columns);
                let columns = columns.start - self.columns.start..columns.end - self.columns.start;
                shown = if sampler.rows.contains(&y) { shared(&shown, &columns) } else { 0..0 };
                solid = 0..0;
            }
        }
        if shown.is_empty() {
            return;
        }
        if solid.is_empty() || self.clip.is_some_and(|clip| clip.mask.is_some()) {
            solid = 0..0;
        }
        let pieces = around(&shown, &solid);
        for piece in pieces.clone() {
            if !piece.is_empty() {
                self.cover(piece, y, state);
            }
        }
        let Lines { coverage, band, .. } = state;
        let ink = self.ink(band, y);
        for piece in pieces {
            if !piece.is_empty() {
                self.paint_piece(&mut out[piece.clone()], piece.start, &coverage[piece], &ink);
            }
        }
        self.paint_solid(&mut out[solid.clone()], solid.start, &ink);
    }

    fn cover(&self, piece: Range<usize>, y: usize, state: &mut Lines) {
        state.coverage.resize(self.columns.len(), 1.0);
        let coverage = &mut state.coverage[piece.clone()];
        match &state.row {
            Some(row) => row.copy(coverage, piece.start),
            None => coverage.fill(1.0),
        }
        for (cut, (row, band)) in self.cuts.iter().zip(&mut state.cuts) {
            row.cut(coverage, piece.start);
            if let Some(sampler) = &cut.sampler {
                let first = self.columns.start + piece.start - sampler.columns.start;
                let line = sampler.line(band, y);
                for (index, parts) in coverage.chunks_mut(LANES).enumerate() {
                    let colors = line.colors(first + index * LANES);
                    parts.iter_mut().zip(colors.as_chunks::<4>().0).for_each(|(part, color)| *part *= color[3]);
                }
            }
        }
        if let Some(clip) = self.clip {
            if clip.is_crisp {
                coverage.iter_mut().for_each(|part| *part = if *part > 1.0 / 512.0 { 1.0 } else { 0.0 });
            }
            if let Some(mask) = clip.mask {
                let mask = &mask[y * self.width + self.columns.start + piece.start..];
                coverage.iter_mut().zip(mask).for_each(|(part, mask)| *part *= mask);
            }
        }
    }

    fn ink<'b>(&'b self, band: &'b mut Band, y: usize) -> Paint<'b> {
        let color = match &self.step.source {
            Source::Picture(sampler) => {
                return Paint::Line(sampler.line(band, y), self.columns.start - sampler.columns.start);
            }
            Source::Ramp(ramp) if !ramp.is_level() => return Paint::Ramp(ramp, y),
            Source::Ramp(ramp) => times(ramp.color(self.columns.start, y), self.step.opacity),
            Source::Clear => [0.0; 4],
            Source::Color(color) => times(*color, self.step.opacity),
        };
        if self.blend == Blend::Copy || self.blend == Blend::Normal && color[3] == 1.0 {
            Paint::Plain(over_filled(levels(times(color, 255.0)), self.filled), same(color))
        } else {
            Paint::Color(same(color))
        }
    }

    fn colors(&self, ink: &Paint, first: usize) -> Colors {
        let colors = match ink {
            Paint::Plain(_, colors) | Paint::Color(colors) => return *colors,
            Paint::Ramp(ramp, y) => ramp.colors(self.columns.start + first, *y),
            Paint::Line(line, left) => line.colors(left + first),
        };
        let opacity = self.step.opacity;
        if opacity == 1.0 { colors } else { each(|index| colors[index] * opacity) }
    }

    fn paint_solid(&self, out: &mut [Level], first: usize, ink: &Paint) {
        match ink {
            Paint::Plain(level, _) => return out.fill(*level),
            Paint::Line(Line::Levels(levels), left) if self.step.opacity == 1.0 => {
                let levels = &levels[left + first..][..out.len()];
                match self.blend {
                    Blend::Normal => return put_over(out, levels, self.filled[3]),
                    Blend::Copy if self.filled[3] == 0 => return out.copy_from_slice(levels),
                    _ => {}
                }
            }
            _ => {}
        }
        in_blocks(out, |index, block| {
            let source = self.colors(ink, first + index);
            let mixed = if self.blend == Blend::Copy { source } else { self.blended(&source, &colors(block)) };
            *block = rounded(&mixed).map(|level| over_filled(level, self.filled));
        });
    }

    fn paint_piece(&self, out: &mut [Level], first: usize, coverage: &[f32], ink: &Paint) {
        let count = out.len();
        in_blocks(out, |index, block| {
            let parts: [f32; LANES] = padded(&coverage[index..]);
            let shown = LANES.min(count - index);
            if parts[..shown].iter().all(|&part| part == 1.0) {
                return self.paint_solid(&mut block[..shown], first + index, ink);
            }
            if !parts.iter().any(|&part| part > 0.0) {
                return;
            }
            let (source, under) = (self.colors(ink, first + index), colors(block));
            let blended = self.blended(&source, &under);
            let shares = spread(&parts.map(|part| if part < 1.0 { part } else { 1.0 }));
            let mixed = each(|index| under[index] * (1.0 - shares[index]) + blended[index] * shares[index]);
            for ((out, level), part) in block.iter_mut().zip(rounded(&mixed)).zip(parts) {
                *out = if part > 0.0 { over_filled(level, self.filled) } else { *out };
            }
        });
    }

    #[inline(always)]
    fn blended(&self, source: &Colors, under: &Colors) -> Colors {
        match self.blend {
            Blend::Copy => *source,
            Blend::Normal => over(source, under),
            Blend::SourceIn => {
                let alphas = alphas(under);
                each(|index| source[index] * alphas[index])
            }
            Blend::DestinationIn => {
                let alphas = alphas(source);
                each(|index| under[index] * alphas[index])
            }
            Blend::DestinationOut => {
                let alphas = alphas(source);
                each(|index| under[index] * (1.0 - alphas[index]))
            }
            Blend::SoftLight => one_by_one(source, under, soft_light),
            Blend::Difference => one_by_one(source, under, difference),
        }
    }
}

fn over_filled(level: Level, filled: Level) -> Level {
    [level[0], level[1], level[2], level[3] | filled[3]]
}

fn one_by_one(source: &Colors, under: &Colors, blend: fn(Color, Color) -> Color) -> Colors {
    let mut colors = [0.0; LANES * 4];
    let pairs = source.as_chunks().0.iter().zip(under.as_chunks().0);
    colors.as_chunks_mut().0.iter_mut().zip(pairs).for_each(|(color, (&source, &under))| *color = blend(source, under));
    colors
}

fn difference(source: Color, under: Color) -> Color {
    let mut result: Color = std::array::from_fn(|channel| {
        let (a, b) = (source[channel] * under[3], under[channel] * source[3]);
        source[channel] + under[channel] - 2.0 * if a <= b || b.is_nan() { a } else { b }
    });
    result[3] = source[3] + under[3] * (1.0 - source[3]);
    result
}

fn soft_light(source: Color, under: Color) -> Color {
    if !(source[3] > 0.0 && under[3] > 0.0) {
        let rest = 1.0 - source[3];
        return std::array::from_fn(|channel| source[channel] + under[channel] * rest);
    }
    let (rest, open) = (1.0 - source[3], 1.0 - under[3]);
    let mut result: Color = std::array::from_fn(|channel| source[channel] * open + under[channel] * rest);
    for channel in 0..3 {
        let (top, below) = (source[channel] / source[3], under[channel] / under[3]);
        let value = below + (2.0 * top - 1.0) * below * (1.0 - below);
        result[channel] += value * source[3] * under[3];
    }
    result[3] = source[3] + under[3] * (1.0 - source[3]);
    result
}
