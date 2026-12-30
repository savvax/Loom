#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes, find, keep};
use loom_shader_program::{Input, Kind, Machine, Program, Sampler, Value};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock, Weak};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomGlyphMeasure {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    advance: f64,
    ascent: f64,
    descent: f64,
    has_ink: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomGlyphCell {
    source: usize,
    x: usize,
    y: usize,
    rect: [f64; 4],
    uv: [f32; 4],
    size: [f32; 2],
    offset: [f32; 2],
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomGlyphGrid {
    count: usize,
    columns: usize,
    cell_width: usize,
    cell_height: usize,
    width: usize,
    height: usize,
    scale: f64,
}

pub(crate) fn glyph_plan(
    input: &[LoomGlyphMeasure],
    outlines: bool,
    scale: f64,
    output: &mut [LoomGlyphCell],
) -> Option<LoomGlyphGrid> {
    use loom_render::glyph_atlas::{Measurement, Plan};
    let items = input.iter().map(|m| Measurement {
        ink: (m.has_ink != 0).then_some([m.x, m.y, m.width, m.height]),
        advance: m.advance,
        ascent: m.ascent,
        descent: m.descent,
    });
    let plan = Plan::new(scale, outlines, items.enumerate())?;
    for (i, dst) in output.get_mut(..plan.entries.len())?.iter_mut().enumerate() {
        let entry = &plan.entries[i];
        let [x, y] = plan.position(i);
        let cell = plan.atlas_cell(i);
        *dst = LoomGlyphCell {
            source: entry.value,
            x: x + plan.origin[0],
            y: y + plan.origin[1],
            rect: entry.outline.unwrap_or_default(),
            uv: cell.uv,
            size: cell.size,
            offset: cell.offset,
        };
    }
    Some(LoomGlyphGrid {
        count: plan.entries.len(),
        columns: plan.columns,
        cell_width: plan.cell[0],
        cell_height: plan.cell[1],
        width: plan.width(),
        height: plan.height(),
        scale: plan.scale,
    })
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct Grid {
    columns: usize,
    rows: usize,
    block: f64,
}

impl Grid {
    pub(crate) fn new(width: f64, height: f64, block: f64, limit: usize) -> Self {
        let (columns, rows, block) =
            loom_runtime::display::scatter_dimensions(width, height, block, limit)
                .unwrap_or_default();
        Self {
            columns,
            rows,
            block,
        }
    }
}

pub(crate) fn metal_source(build: u64, input: &[u8]) -> LoomBridgeAnswer {
    use loom_compiler::shader;
    use loom_runtime::session::{Input, packet};
    bytes(|| {
        packet::unpacked(input, 1 << 20, |request| {
            let Input::List([Input::Text(file), Input::List(items)]) = request else {
                return None;
            };
            let blocks = items
                .iter()
                .map(|item| match item {
                    Input::List([Input::Int(line), Input::Text(source)]) => Some((*line, *source)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            let text = shader::metal_source(file, blocks.into_iter())?;
            match build {
                0 => Some(text.into_bytes()),
                1 => {
                    let (tag, mut data) = match shader::build_metal(&text, file) {
                        Ok(bytes) => (1, bytes),
                        Err(reason) => (0, reason.into_bytes()),
                    };
                    data.push(tag);
                    Some(data)
                }
                _ => None,
            }
        })?
    })
}

pub(crate) fn metal_diagnostic(length: u64, input: &[u8]) -> LoomBridgeAnswer {
    bytes(|| {
        let (file, log) = str::from_utf8(input)
            .ok()?
            .split_at_checked(length.try_into().ok()?)?;
        let (line, column, message) = loom_compiler::shader::diagnostic(log, file)?;
        Some(format!("{line}\n{column}\n{message}").into_bytes())
    })
}

type Shader = Arc<Prepared>;

#[derive(Clone)]
enum Cpu {
    Four(Machine<4>),
    Eight(Machine<8>),
}

impl Cpu {
    fn new(program: &Program) -> Result<Self, String> {
        Ok(match program.kind {
            Kind::Material => Self::Four(Machine::without_steps(program)?),
            _ => Self::Eight(Machine::new(program)?),
        })
    }

    fn eight(&mut self) -> Option<&mut Machine<8>> {
        match self {
            Self::Four(_) => None,
            Self::Eight(m) => Some(m),
        }
    }
}

struct Worker {
    cpu: Mutex<Cpu>,
    program: Shader,
}

impl Prepared {
    fn work(&self) -> f64 {
        let work = self.work.get_or_init(|| self.program.work().ok());
        work.unwrap_or(f64::INFINITY)
    }
}
const MAX_WORDS: usize = 2 << 20;
pub(crate) const MAX_PIXELS: usize = 16 << 20;
const MAX_WORK: f64 = 600_000_000.;

struct Prepared {
    program: Program,
    work: OnceLock<Option<f64>>,
    machine: OnceLock<Result<Cpu, String>>,
}

struct Words<'a>(&'a [u64]);

impl Words<'_> {
    fn take(&mut self) -> Option<u64> {
        let (word, tail) = self.0.split_first()?;
        self.0 = tail;
        Some(*word)
    }

    fn value(&mut self, depth: usize) -> Option<Value<'static>> {
        if depth > 264 {
            return None;
        }
        let tag = self.take()?;
        Some(match tag {
            0..=0xffff_ffff => Value::Int(tag as i64),
            0x1_0000_0000..=0x1_0010_0000 => {
                let n = tag as u32 as usize;
                if n > self.0.len() {
                    return None;
                }
                let mut list = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    list.push(self.value(depth + 1)?);
                }
                Value::List(list)
            }
            0x2_0000_0000 => Value::Int(self.take()? as i64),
            0x2_0000_0001 => Value::Double(f64::from_bits(self.take()?)),
            0x2_0000_0002 => Value::Bool(false),
            0x2_0000_0003 => Value::Bool(true),
            0x2_0000_0004 => Value::Null,
            0x2_0000_0005 if depth == 1 => Value::Record(vec![
                ("p", self.value(2)?),
                ("l", self.value(2)?),
                ("r", self.value(2)?),
                ("b", self.value(2)?),
            ]),
            _ => return None,
        })
    }

    fn program(&mut self) -> Option<Value<'static>> {
        let name = Kind::ALL.get(usize::try_from(self.take()?).ok()?)?.name();
        let value = Value::Record(vec![
            ("v", Value::Int(Program::VERSION)),
            ("kind", Value::String(name)),
            ("g", self.value(0)?),
            ("gv", self.value(0)?),
            ("f", self.value(0)?),
        ]);
        self.0.is_empty().then_some(value)
    }
}

struct Entry {
    words: Box<[u64]>,
    shader: Weak<Prepared>,
}

fn share(words: &[u64], new: Option<Shader>) -> Option<Shader> {
    static RECENT: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
    if words.len() > 4096 {
        return new;
    }
    let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    recent.retain(|e| e.shader.strong_count() != 0);
    for entry in recent.iter().rev() {
        if entry.words.as_ref() == words
            && let Some(shader) = entry.shader.upgrade()
        {
            return Some(shader);
        }
    }
    new.inspect(|shader| {
        if recent.len() == 8 {
            recent.remove(0);
        }
        recent.push(Entry {
            words: words.into(),
            shader: Arc::downgrade(shader),
        });
    })
}

pub(crate) fn program(words: Option<&[u64]>) -> LoomBridgeAnswer {
    let Some(words) = words.filter(|w| w.len() <= MAX_WORDS) else {
        return bytes(|| None);
    };
    if let Some(shader) = share(words, None) {
        return keep(|_| 0, || Some(shader));
    }
    let Some(value) = Words(words).program() else {
        return bytes(|| None);
    };
    match Program::from_value(&value) {
        Ok(program) => keep(
            |_| 0,
            || {
                let shader = Prepared {
                    program,
                    work: OnceLock::new(),
                    machine: OnceLock::new(),
                };
                share(words, Some(Arc::new(shader)))
            },
        ),
        Err(reason) => bytes(|| Some(reason.into_bytes())),
    }
}

pub(crate) fn words(id: u64) -> LoomBridgeAnswer {
    bytes(|| {
        let words = find::<Shader>(id)?.program.words();
        let words = words.unwrap_or_else(|reason| {
            std::iter::once(0)
                .chain(reason.bytes().map(u32::from))
                .collect()
        });
        Some(words.into_iter().flat_map(u32::to_le_bytes).collect())
    })
}

pub(crate) fn metal(id: u64, name: &[u8]) -> LoomBridgeAnswer {
    bytes(|| {
        let shader = find::<Shader>(id)?;
        let name = std::str::from_utf8(name).ok()?;
        let source = shader.program.metal_source(name);
        source.ok().map(String::into_bytes)
    })
}

pub(crate) fn machine(id: u64) -> LoomBridgeAnswer {
    keep(
        |_| 0,
        || {
            let shader = find::<Shader>(id)?;
            let prototype = shader
                .machine
                .get_or_init(|| Cpu::new(&shader.program))
                .as_ref()
                .ok()?;
            Some(Worker {
                cpu: Mutex::new(prototype.clone()),
                program: Arc::clone(&shader),
            })
        },
    )
}

pub(crate) fn info(id: u64, out: &mut [u64]) -> bool {
    let Some(worker) = find::<Worker>(id) else {
        return false;
    };
    let work = worker.program.work();
    let Ok(m) = worker.cpu.try_lock() else {
        return false;
    };
    match &*m {
        Cpu::Four(m) => describe(m, work, out),
        Cpu::Eight(m) => describe(m, work, out),
    }
}

fn describe<const N: usize>(m: &Machine<N>, work: f64, out: &mut [u64]) -> bool {
    let [cost, used, size, document_work] = out else {
        return false;
    };
    *cost = m.cost().to_bits();
    *used = Input::ALL
        .iter()
        .fold(0, |mask, &i| mask | (u64::from(m.uses(i)) << (i as u8)));
    *size = m.register_bytes() as u64;
    *document_work = work.to_bits();
    true
}

fn set<const N: usize>(m: &mut Machine<N>, mut changes: u64, values: &[f32]) -> bool {
    let (slots, tail) = values.as_chunks::<4>();
    if slots.len() != 8 + Input::ALL.len() * 4 + 5
        || !tail.is_empty()
        || changes >> (8 + Input::ALL.len()) != 0
    {
        return false;
    }
    while changes != 0 {
        let bit = changes.trailing_zeros() as usize;
        changes &= changes - 1;
        if bit < 8 {
            m.set_argument(bit, slots[bit]);
        } else {
            let i = bit - 8;
            let input = Input::ALL[i];
            let at = 8 + 4 * i;
            m.set_fours(input, &slots[at..]);
        }
    }
    true
}

fn recent_worker(id: u64) -> Option<Arc<Worker>> {
    thread_local! {
        static RECENT: RefCell<[(u64, Weak<Worker>); 8]> = const { RefCell::new([const { (0, Weak::new()) }; 8]) };
    }
    let slot = id as usize % 8;
    let known = RECENT.try_with(|recent| {
        let recent = recent.borrow();
        let (known, worker) = &recent[slot];
        (*known == id).then(|| worker.upgrade()).flatten()
    });
    if let Ok(Some(worker)) = known {
        return Some(worker);
    }
    let worker = find::<Worker>(id)?;
    let _ = RECENT.try_with(|recent| recent.borrow_mut()[slot] = (id, Arc::downgrade(&worker)));
    Some(worker)
}

pub(crate) fn run(
    id: u64,
    changes: u64,
    slots: &[f32],
    lanes: u32,
    out: &mut [f32],
    sample: &mut Sampler<'_>,
) -> bool {
    let Some(worker) = recent_worker(id) else {
        return false;
    };
    let Ok(mut m) = worker.cpu.try_lock() else {
        return false;
    };
    match &mut *m {
        Cpu::Four(m) => evaluate(m, changes, slots, lanes, out, sample),
        Cpu::Eight(m) => evaluate(m, changes, slots, lanes, out, sample),
    }
}

fn evaluate<const N: usize>(
    m: &mut Machine<N>,
    changes: u64,
    slots: &[f32],
    lanes: u32,
    out: &mut [f32],
    sample: &mut Sampler<'_>,
) -> bool {
    let Some(result) = out.first_chunk_mut::<16>() else {
        return false;
    };
    if lanes > 15
        || !allowed(m.cost(), lanes.count_ones() as usize)
        || !set(m, changes, slots)
    {
        return false;
    }
    for (channel, v) in result
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(m.run_with(lanes, sample))
    {
        channel.copy_from_slice(&v[..4]);
    }
    true
}

fn allowed(cost: f64, pixels: usize) -> bool {
    cost.is_finite() && cost * pixels as f64 <= MAX_WORK
}

use loom_shader_program::{Coverage, PlacedLayer, Placement, Target};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LoomShaderSprites {
    pub(crate) fragment: u64,
    pub(crate) placer: u64,
    pub(crate) count: usize,
}

pub(crate) struct Picture {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) size: [f32; 2],
    pub(crate) time: f32,
    pub(crate) front: bool,
    pub(crate) bgra: bool,
}

impl Picture {
    fn admits(&self, coverage: &mut Coverage<8>, job: &LoomShaderSprites, args: &[[f32; 4]]) -> bool {
        let Some(worker) = find::<Worker>(job.placer) else {
            return false;
        };
        let Ok(mut placer) = worker.cpu.try_lock() else {
            return false;
        };
        let Some(placer) = placer.eight() else {
            return false;
        };
        allowed(placer.cost(), job.count) && coverage.add(placer, job.count, self.time, args)
    }

    fn draw(&self, job: &LoomShaderSprites, arguments: &[[f32; 4]], target: Target<'_>) -> bool {
        let Some((f, p)) = find::<Worker>(job.fragment).zip(find::<Worker>(job.placer)) else {
            return false;
        };
        let (Ok(mut fragment), Ok(mut placer)) = (f.cpu.try_lock(), p.cpu.try_lock()) else {
            return false;
        };
        let Some((fragment, placer)) = fragment.eight().zip(placer.eight()) else {
            return false;
        };
        let Self {
            width,
            height,
            time,
            size,
            ..
        } = *self;
        let count = job.count;
        if fragment.kind() != Kind::Instance
            || count > 16_384
            || !allowed(placer.cost(), count * 2)
            || !fragment.cost().is_finite()
        {
            return false;
        }
        let budget = MAX_WORK - placer.cost() * (count * 2) as f64;
        let coverage_limit = width.saturating_mul(height).saturating_mul(512);
        let limit = ((budget / fragment.cost().max(1.)) as usize).min(coverage_limit);
        let Some(mut coverage) = Coverage::for_draw(width, height, size, limit) else {
            return false;
        };
        if let Target::Layer(layer) = &target
            && !coverage.limit_layer(layer, MAX_PIXELS)
        {
            return false;
        }
        if !coverage.add(placer, count, time, arguments) {
            return false;
        }
        let placement = Placement {
            width,
            height,
            count,
            time,
            size,
            arguments,
        };
        placement.draw(fragment, placer, target, &mut |_, _, _| [0.; 4]);
        true
    }

    fn mix(&self, pixel: &mut [u8; 4], value: [f32; 4]) {
        if !value.iter().any(|&v| v > 0.) {
            return;
        }
        let a = value[3].min(1.);
        let [r, g, b] = [value[0], value[1], value[2]].map(|v| v.min(a));
        let source = if self.bgra { [b, g, r, a] } else { [r, g, b, a] };
        let target = pixel.map(|v| f32::from(v) / 255.);
        for ((out, over), under) in pixel.iter_mut().zip(source).zip(target) {
            *out = byte(if self.front {
                over + under * (1. - a)
            } else {
                under + over * (1. - target[3])
            });
        }
    }
}

pub(crate) fn sprites(
    jobs: &[LoomShaderSprites],
    args: &[f32],
    picture: &Picture,
    pixels: &mut [u8],
) -> bool {
    let (colors, tail) = pixels.as_chunks_mut::<4>();
    let (slots, rest) = args.as_chunks::<4>();
    let (arguments, partial) = slots.as_chunks::<8>();
    let &Picture {
        width,
        height,
        size,
        ..
    } = picture;
    if !tail.is_empty()
        || !rest.is_empty()
        || !partial.is_empty()
        || jobs.is_empty()
        || arguments.len() != jobs.len()
        || jobs.iter().any(|job| job.count == 0)
        || !(1..=16384).contains(&width)
        || !(1..=16384).contains(&height)
        || colors.len() != width * height
    {
        return false;
    }
    let jobs = || jobs.iter().zip(arguments);
    let sparse = Coverage::<8>::new(width, height, size).is_some_and(|mut coverage| {
        jobs().all(|(job, args)| picture.admits(&mut coverage, job, args))
    });
    if sparse && let Some(mut layer) = PlacedLayer::new(width, height) {
        if !jobs().all(|(job, args)| picture.draw(job, args, Target::Layer(&mut layer))) {
            return false;
        }
        layer.for_each_pixel(|at, value| picture.mix(&mut colors[at], value));
    } else {
        if colors.len() > MAX_PIXELS {
            return false;
        }
        let mut layer = vec![[0.; 4]; colors.len()];
        if !jobs().all(|(job, args)| picture.draw(job, args, Target::Dense(&mut layer))) {
            return false;
        }
        if picture.bgra && colors.iter().all(|&color| color == [0; 4]) {
            premultiplied(&layer, true, colors);
        } else {
            for (color, value) in colors.iter_mut().zip(layer) {
                picture.mix(color, value);
            }
        }
    }
    true
}

fn quads(packed: &[f32], allow_nonfinite_args: bool) -> impl Iterator<Item = loom_shader_program::Quad> + '_ {
    (0..packed.len() / 20).filter_map(move |i| loom_shader_program::Quad::record(packed, i, allow_nonfinite_args))
}

pub(crate) fn workload(
    packed: &[f32],
    width: usize,
    height: usize,
    size: [f32; 2],
) -> (usize, f64, f64) {
    loom_shader_program::Quad::workload(quads(packed, false), width, height, size)
}

pub(crate) struct Atlas<'a> {
    pub allow_nonfinite_args: bool,
    pub pixels: &'a [u8],
    pub width: usize,
    pub linear: bool,
}

impl Atlas<'_> {
    fn valid(&self) -> bool {
        (1..=2048).contains(&self.width)
            && self.pixels.len().is_multiple_of(4 * self.width)
            && (1..=2048).contains(&(self.pixels.len() / (4 * self.width)))
            && self.pixels.len() <= (4 << 20)
    }

    fn sample(&self, uv: [f32; 2]) -> [f32; 4] {
        if !uv.iter().all(|x| x.is_finite()) {
            return [0.; 4];
        }
        let (width, height) = (self.width, self.pixels.len() / (self.width * 4));
        let [x, y] = [
            uv[0].clamp(0., 1.) * width as f32,
            uv[1].clamp(0., 1.) * height as f32,
        ];
        let texel = |at: usize| {
            let i = at * 4;
            [
                self.pixels[i + 2],
                self.pixels[i + 1],
                self.pixels[i],
                self.pixels[i + 3],
            ]
            .map(|ch| f32::from(ch) / 255.)
        };
        if !self.linear {
            return texel((y as usize).min(height - 1) * width + (x as usize).min(width - 1));
        }
        let (i, j) = ((x - 0.5).floor(), (y - 0.5).floor());
        let (fx, fy) = (x - 0.5 - i, y - 0.5 - j);
        let (left, right) = (i as usize, ((i + 1.) as usize).min(width - 1));
        let (top, bottom) = (
            j as usize * width,
            ((j + 1.) as usize).min(height - 1) * width,
        );
        let a = texel(top + left);
        let b = texel(top + right);
        let c = texel(bottom + left);
        let d = texel(bottom + right);
        std::array::from_fn(|k| {
            let upper = a[k] * (1. - fx) + b[k] * fx;
            let lower = c[k] * (1. - fx) + d[k] * fx;
            upper * (1. - fy) + lower * fy
        })
    }
}

fn byte(v: f32) -> u8 {
    (v.clamp(0., 1.) * 255. + 0.5) as u8
}

fn premultiplied(rgba: &[[f32; 4]], covers: bool, out: &mut [[u8; 4]]) {
    for (&[r, g, b, a], dst) in rgba.iter().zip(out) {
        let a = a.min(1.);
        let most = if covers { a } else { 1. };
        *dst = [
            byte(b.min(most)),
            byte(g.min(most)),
            byte(r.min(most)),
            byte(a),
        ];
    }
}

pub(crate) fn records(
    id: u64,
    size: [f32; 2],
    width: usize,
    params: &[f32],
    packed: &[f32],
    atlas: Atlas<'_>,
    covers: bool,
    bytes: &mut [u8],
    sample: &mut Sampler<'_>,
) -> bool {
    let (colors, remainder) = bytes.as_chunks_mut::<4>();
    if !remainder.is_empty() || colors.len() > MAX_PIXELS {
        return false;
    }
    let mut pixels = vec![[0.; 4]; colors.len()];
    let drawn = draw_records(id, size, width, params, packed, atlas, &mut pixels, sample);
    if drawn {
        premultiplied(&pixels, covers, colors);
    }
    drawn
}

fn draw_records(
    id: u64,
    size: [f32; 2],
    width: usize,
    params: &[f32],
    packed: &[f32],
    atlas: Atlas<'_>,
    pixels: &mut [[f32; 4]],
    sample: &mut Sampler<'_>,
) -> bool {
    let Some((&time, args)) = params.split_first() else {
        return false;
    };
    let (arguments, tail) = args.as_chunks::<4>();
    if !tail.is_empty()
        || !(1..=16384).contains(&width)
        || !pixels.len().is_multiple_of(width)
        || arguments.len() > 8
        || !packed.len().is_multiple_of(20)
        || packed.len() > 20 * 16384
    {
        return false;
    }
    let height = pixels.len() / width;
    let count = packed.len() / 20;
    let scale = [width as f32 / size[0], height as f32 / size[1]];
    if !(1..=16384).contains(&height) || !scale.iter().all(|x| x.is_finite() && *x > 0.) {
        return false;
    }
    let records = || quads(packed, atlas.allow_nonfinite_args);
    let (_, boxes, covered) = loom_shader_program::Quad::workload(records(), width, height, size);
    if boxes > MAX_PIXELS as f64 || (!atlas.pixels.is_empty() && !atlas.valid()) {
        return false;
    }
    if id == 0 {
        return !atlas.pixels.is_empty()
            && loom_shader_program::Quad::textured(
                records(),
                width,
                size,
                arguments.first().copied().unwrap_or_default(),
                pixels,
                |uv| atlas.sample(uv),
            );
    }
    let Some(worker) = find::<Worker>(id) else {
        return false;
    };
    let Ok(mut fragment) = worker.cpu.try_lock() else {
        return false;
    };
    let Some(fragment) = fragment.eight() else {
        return false;
    };
    let work = fragment.cost() * covered;
    if !work.is_finite() || work > MAX_WORK {
        return false;
    }
    let mut read = |image, uv, detail| {
        if !atlas.pixels.is_empty() && image == loom_shader_program::Image::Input0 {
            atlas.sample(uv)
        } else {
            sample(image, uv, detail)
        }
    };
    Placement {
        width,
        height,
        count,
        time,
        size,
        arguments,
    }
    .draw_records(fragment, packed, pixels, &mut read, atlas.allow_nonfinite_args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::free;
    use loom_shader_program::{Binary, Expr, Function, Intrinsic, Stmt, Type};

    #[test]
    fn atlas_rejects_nonfinite_coordinates() {
        let atlas = Atlas { pixels: &[0, 0, 255, 255], width: 1, linear: true, allow_nonfinite_args: false };
        assert_eq!(atlas.sample([f32::NAN, 0.]), [0.; 4]);
        assert_eq!(atlas.sample([0., f32::INFINITY]), [0.; 4]);
    }

    #[test]
    fn glyph_plan_returns_original_indices_after_skipping_empty_paths() {
        use crate::border::loom_shader_glyph_plan;
        let mut output = [LoomGlyphCell::default(); 2];
        let input = [
            LoomGlyphMeasure::default(),
            LoomGlyphMeasure {
                x: -1.25,
                y: -3.25,
                width: 2.25,
                height: 3.75,
                has_ink: 1,
                ..Default::default()
            },
        ];
        let grid = loom_shader_glyph_plan(input.as_ptr(), 2, true, 2., output.as_mut_ptr(), 2);
        assert_eq!([grid.count, grid.columns], [1, 1]);
        assert_eq!([grid.width, grid.height], [12, 15]);
        let cell = &output[0];
        assert_eq!([cell.source, cell.x, cell.y], [1, 1, 1]);
        assert_eq!(cell.rect, [-2.5, -4.5, 5., 6.5]);
        assert_eq!(cell.uv, [1. / 12., 1. / 15., 10. / 12., 13. / 15.]);
        assert_eq!(cell.size, [5., 6.5]);
        assert_eq!(cell.offset, [0., -1.25]);

        let grid = loom_shader_glyph_plan(input.as_ptr(), 2, false, 1., output.as_mut_ptr(), 2);
        assert_eq!(grid.count, 2);
        assert_eq!([grid.cell_width, grid.cell_height], [5, 7]);
        assert_eq!([output[1].source, output[1].x, output[1].y], [1, 8, 2]);
        let out = output.as_mut_ptr();
        assert_eq!(
            loom_shader_glyph_plan(input.as_ptr(), 2, true, 2., out, 1).count,
            0
        );
        assert_eq!(
            loom_shader_glyph_plan(std::ptr::null(), 2, true, 2., out, 2).count,
            0
        );
        assert_eq!(
            loom_shader_glyph_plan(out.cast(), 2, true, 2., out, 2).count,
            0
        );
    }

    fn material() -> Program {
        let call = |k, x| Expr::Intrinsic(k, vec![x]);
        let op = |k, a, b| Expr::Binary(k, Box::new(a), Box::new(b));
        let part = |i, k| Expr::Swizzle(Box::new(Expr::Input(i)), vec![k]);
        let x = part(Input::SurfaceWorld, 0);
        let sum = op(
            Binary::Add,
            Expr::Local(0),
            call(
                Intrinsic::Sin,
                op(Binary::Multiply, x.clone(), Expr::Local(0)),
            ),
        );
        let far = op(
            Binary::Greater,
            Expr::Local(0),
            part(Input::SurfaceNormal, 1),
        );
        let color = [
            Expr::Local(0),
            call(Intrinsic::Fract, x.clone()),
            op(
                Binary::Divide,
                Expr::Input(Input::Time),
                part(Input::SurfaceColor, 3),
            ),
            Expr::Swizzle(Box::new(Expr::Argument(Box::new(Expr::Int(3)))), vec![2]),
        ];
        let body = vec![
            Stmt::Assign(0, vec![], part(Input::SurfaceScreen, 1)),
            Stmt::Loop {
                slot: 1,
                start: 0,
                count: 6,
                step: 1,
                body: vec![
                    Stmt::Branch(far, vec![Stmt::Exit], vec![]),
                    Stmt::Assign(0, vec![], sum),
                ],
            },
            Stmt::Branch(
                op(Binary::Less, x.clone(), Expr::Float(-2.)),
                vec![Stmt::Result(Some(Expr::Construct(
                    Type::FLOAT4,
                    vec![call(Intrinsic::Floor, x)],
                )))],
                vec![],
            ),
            Stmt::Result(Some(Expr::Construct(Type::FLOAT4, color.into()))),
        ];
        Program {
            kind: Kind::Material,
            globals: vec![],
            global_values: vec![],
            functions: vec![Function {
                parameters: 0,
                locals: vec![Type::FLOAT, Type::INT],
                returns: Type::FLOAT4,
                body,
            }],
        }
    }

    #[test]
    fn four_points_of_a_material_get_the_colors_of_single_points() {
        let program = material();
        let mut single = Machine::<1>::new(&program).unwrap();
        let shader = Prepared {
            program,
            work: OnceLock::new(),
            machine: OnceLock::new(),
        };
        let shader = keep(|_| 0, || Some(Arc::new(shader)));
        let worker = machine(shader.id);
        let mut about = [0; 4];
        assert!(info(worker.id, &mut about));
        assert_eq!(about[2], 4 * single.register_bytes() as u64);
        let mut slots = vec![[0f32; 4]; 8 + Input::ALL.len() * 4 + 5];
        let mut seed = 7u32;
        let mut hits = [0; 3];
        for round in 0..2000 {
            for v in slots.as_flattened_mut() {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *v = (seed >> 8) as f32 / 1_048_576. - 8.;
            }
            let mask = round % 15 + 1;
            let mut out = [0.; 16];
            let changes = (1 << (8 + Input::ALL.len())) - 1;
            assert!(run(
                worker.id,
                changes,
                slots.as_flattened(),
                mask,
                &mut out,
                &mut |_, _, _| [0.; 4]
            ));
            for lane in (0..4).filter(|lane| mask >> lane & 1 != 0) {
                for (i, &input) in Input::ALL.iter().enumerate() {
                    let rows = &slots[8 + 4 * i..][..input.ty().components()];
                    let values: Vec<_> = rows.iter().map(|row| [row[lane]]).collect();
                    single.set_lanes(input, &values);
                }
                (0..8).for_each(|i| single.set_argument(i, slots[i]));
                let expected = single.run(1).map(|v| v[0].to_bits());
                assert_eq!(
                    expected,
                    std::array::from_fn(|k| out[4 * k + lane].to_bits()),
                    "{round} {lane}"
                );
                let place = 8 + 4 * Input::SurfaceWorld as usize;
                hits[if slots[place][lane] < -2. {
                    0
                } else {
                    1 + usize::from(out[lane] > 1.)
                }] += 1;
            }
        }
        assert!(hits.iter().all(|&n| n > 300), "{hits:?}");
        assert!(!run(
            worker.id,
            0,
            slots.as_flattened(),
            16,
            &mut [0.; 16],
            &mut |_, _, _| [0.; 4]
        ));
        assert!(free(worker.id) && free(shader.id));
    }

    #[test]
    fn identical_live_records_share_code_but_never_own_the_last_reference() {
        const L: u64 = 1 << 32;
        let words = [
            3,
            L,
            L,
            L + 1,
            2 * L + 5,
            0,
            L,
            48,
            L + 1,
            L + 2,
            3,
            L + 3,
            13,
            48,
            L + 2,
            0,
            22,
        ];
        let first = program(Some(&words));
        let second = program(Some(&words));
        let a = find::<Shader>(first.id).unwrap();
        let b = find::<Shader>(second.id).unwrap();
        assert!(Arc::ptr_eq(a.as_ref(), b.as_ref()));
        let weak = Arc::downgrade(a.as_ref());
        let worker = machine(first.id);
        drop((a, b));
        for id in [first.id, second.id] {
            assert!(free(id));
        }
        assert!(weak.upgrade().is_some());
        assert!(free(worker.id));
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn each_thread_finds_its_machines_until_they_are_freed() {
        let shader = Prepared {
            program: material(),
            work: OnceLock::new(),
            machine: OnceLock::new(),
        };
        let shader = keep(|_| 0, || Some(Arc::new(shader)));
        let workers: [u64; 40] = std::array::from_fn(|_| machine(shader.id).id);
        let slots = vec![[0.5f32; 4]; 8 + Input::ALL.len() * 4 + 5];
        let call = |id, y: f32, changes| {
            let mut slots = slots.clone();
            slots[8 + 4 * Input::SurfaceScreen as usize + 1] = [y; 4];
            let mut out = [0.; 16];
            run(
                id,
                changes,
                slots.as_flattened(),
                15,
                &mut out,
                &mut |_, _, _| [0.; 4],
            )
            .then(|| out.map(f32::to_bits))
        };
        let all = (1 << (8 + Input::ALL.len())) - 1;
        let pass = |changes| {
            std::thread::scope(|scope| {
                let threads: Vec<_> = workers
                    .chunks(10)
                    .enumerate()
                    .map(|(t, ids)| {
                        scope.spawn(move || {
                            ids.iter()
                                .enumerate()
                                .map(|(i, &id)| call(id, (t * 10 + i) as f32 / 64., changes))
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                threads
                    .into_iter()
                    .flat_map(|t| t.join().unwrap())
                    .collect::<Vec<_>>()
            })
        };
        let first = pass(all);
        assert!(first.iter().all(Option::is_some));
        assert!((1..first.len()).all(|i| first[i] != first[i - 1]));
        assert_eq!(pass(0), first);
        for (i, &id) in workers.iter().enumerate() {
            assert_eq!(call(id, 0., 0), first[i]);
            assert_eq!(call(id, 0., 0), first[i]);
            let held = recent_worker(id).unwrap();
            assert!(free(id));
            assert_eq!(Arc::strong_count(&held), 1);
            drop(held);
            assert_eq!(call(id, 0., all), None);
        }
        assert!(free(shader.id));
    }

    fn compiled_worker(source: &str, name: &str) -> (u64, u64) {
        let program = loom_compiler::shader::compile(source, name).unwrap();
        let shader = Prepared {
            program,
            work: OnceLock::new(),
            machine: OnceLock::new(),
        };
        let shader = keep(|_| 0, || Some(Arc::new(shader)));
        let worker = machine(shader.id);
        (shader.id, worker.id)
    }

    fn empty_slots() -> Vec<[f32; 4]> {
        vec![[0.0_f32; 4]; 8 + Input::ALL.len() * 4 + 5]
    }

    fn run_one(worker: u64, changes: u64, slots: &[[f32; 4]], sample: &mut Sampler<'_>) -> [f32; 4] {
        let mut out = [0.0_f32; 16];
        assert!(run(worker, changes, slots.as_flattened(), 1, &mut out, sample));
        [out[0], out[4], out[8], out[12]]
    }

    #[test]
    fn sampler_may_run_another_machine() {
        let (s1, outer) = compiled_worker("LOOM_FILL(s) { return inputs.sample0(position); }", "s");
        let (s2, inner) = compiled_worker("LOOM_FILL(s) { return inputs.sample0(position); }", "s");
        let slots = empty_slots();
        let color = run_one(outer, 0, &slots, &mut |_, _, _| {
            run_one(inner, 0, &slots, &mut |_, _, _| [1.0, 2.0, 3.0, 4.0])
        });
        assert_eq!(color, [1.0, 2.0, 3.0, 4.0]);
        assert!(free(outer) && free(inner) && free(s1) && free(s2));
    }

    #[test]
    fn samplers_stay_separate_beyond_the_first_table() {
        let workers: Vec<(u64, u64)> = (0..70)
            .map(|_| compiled_worker("LOOM_FILL(s) { return inputs.sample0(position); }", "s"))
            .collect();
        let slots = empty_slots();
        for (i, &(_, worker)) in workers.iter().enumerate() {
            let color = run_one(worker, 0, &slots, &mut |_, _, _| [i as f32; 4]);
            assert_eq!(color, [i as f32; 4]);
        }
        for (shader, worker) in workers {
            assert!(free(worker) && free(shader));
        }
    }

    #[test]
    fn workers_of_one_program_keep_their_own_registers() {
        let (shader, worker) = compiled_worker("LOOM_FILL(s) { return half4(position, u.time, u.args[0].x); }", "s");
        let mut slots = empty_slots();
        slots[0] = [0.25, 0.0, 0.0, 0.0];
        run_one(worker, 1, &slots, &mut |_, _, _| [0.0; 4]);
        let other = machine(shader);
        assert_eq!(run_one(other.id, 0, &empty_slots(), &mut |_, _, _| [0.0; 4]), [0.0; 4]);
        assert_eq!(run_one(worker, 0, &slots, &mut |_, _, _| [0.0; 4])[3], 0.25);
        assert!(free(other.id) && free(worker) && free(shader));
    }

    #[test]
    fn a_machine_reports_the_cost_and_the_work_of_its_program() {
        let source = "LOOM_FILL(s) { float a = 0; for (int i = 0; i < 8; i++) { a += u.time; } return half4(a); }";
        let (shader, worker) = compiled_worker(source, "s");
        let program = loom_compiler::shader::compile(source, "s").unwrap();
        let mut about = [0_u64; 4];
        assert!(info(worker, &mut about));
        assert_eq!(f64::from_bits(about[0]), Machine::<8>::new(&program).unwrap().cost());
        assert_eq!(f64::from_bits(about[3]), program.work().unwrap());
        assert!(!info(worker, &mut about[..3]));
        assert!(free(worker) && free(shader));
    }

    #[test]
    fn changing_a_copy_leaves_the_original_program_and_its_workers_alone() {
        let first = loom_compiler::shader::compile("LOOM_FILL(s) { return half4(1); }", "s").unwrap();
        let second = loom_compiler::shader::compile("LOOM_FILL(s) { return half4(2); }", "s").unwrap();
        let mut decoded = Program::from_value(&first.value().unwrap()).unwrap();
        assert_eq!(decoded, first);
        let mut original = Machine::<8>::new(&decoded).unwrap();
        decoded.functions = second.functions.clone();
        assert_eq!(decoded.metal_source("s").unwrap(), second.metal_source("s").unwrap());
        assert_eq!(Machine::<8>::new(&decoded).unwrap().run(1).map(|v| v[0]), [2.0; 4]);
        assert_eq!(original.run(1).map(|v| v[0]), [1.0; 4]);
        assert!(decoded.metal_source("invalid name").is_err());
        decoded.functions.clear();
        assert!(decoded.validate().is_err());
        assert!(decoded.wgsl_source().is_err());
    }

    const PLACE_PAINTED: &str = "LOOM_PLACE(spot) { return float4x4(u.args[0], u.args[1], float4(0), float4(1, 0, 0, 0)); }";
    const PAINTED: &str = "LOOM_INSTANCE(dot) { return half4(instance.args); }";

    fn job(fragment: u64, placer: u64, count: usize) -> LoomShaderSprites {
        LoomShaderSprites { fragment, placer, count }
    }

    fn painted(center: [f32; 2], side: f32, color: [f32; 4]) -> [f32; 32] {
        let mut args = [0.0; 32];
        args[..8].copy_from_slice(&[center[0], center[1], side, 0.0, color[0], color[1], color[2], color[3]]);
        args
    }

    fn picture(side: usize, front: bool, bgra: bool) -> Picture {
        Picture { width: side, height: side, size: [side as f32; 2], time: 0.0, front, bgra }
    }

    #[test]
    fn overlapping_sprites_remain_visible_when_movement_stops() {
        let (sf, f) = compiled_worker("LOOM_INSTANCE(s) { return half4(1, 0, 0, 1); }", "s");
        let (sp, p) = compiled_worker(
            "LOOM_PLACE(p) { return float4x4(float4(u.size * 0.5, u.size.x, 0), float4(0), float4(0), float4(1)); }",
            "p",
        );
        for side in [128, 384] {
            let mut pixels = vec![0; side * side * 4];
            let frame = Picture { size: [384.0, 384.0], ..picture(side, true, false) };
            assert!(sprites(&[job(f, p, 114)], &[0.0; 32], &frame, &mut pixels));
            assert!(pixels.as_chunks::<4>().0.iter().all(|&px| px == [255, 0, 0, 255]));
        }
        let mut pixels = vec![0; 384 * 384 * 4];
        assert!(!sprites(&[job(f, f, 1)], &[0.0; 32], &picture(384, true, false), &mut pixels));
        assert!(pixels.iter().all(|&byte| byte == 0));
        assert!(free(f) && free(p) && free(sf) && free(sp));
    }

    #[test]
    fn sprites_go_over_or_under_the_picture_in_its_channel_order() {
        let (sf, f) = compiled_worker(PAINTED, "dot");
        let (sp, p) = compiled_worker(PLACE_PAINTED, "spot");
        let args = painted([2.0, 2.0], 8.0, [0.5, 0.0, 0.0, 0.5]);
        for (front, bgra, expected) in [
            (true, false, [128, 0, 128, 255]),
            (true, true, [0, 0, 255, 255]),
            (false, false, [0, 0, 255, 255]),
        ] {
            let mut pixels = [0, 0, 255, 255].repeat(16);
            assert!(sprites(&[job(f, p, 1)], &args, &picture(4, front, bgra), &mut pixels));
            assert!(pixels.as_chunks::<4>().0.iter().all(|&px| px == expected), "{front} {bgra} {pixels:?}");
        }
        let mut half = vec![0; 64];
        assert!(sprites(&[job(f, p, 1)], &args, &picture(4, false, true), &mut half));
        assert!(half.as_chunks::<4>().0.iter().all(|&px| px == [0, 0, 128, 128]));
        assert!(free(f) && free(p) && free(sf) && free(sp));
    }

    #[test]
    fn sprites_are_the_same_in_a_sparse_picture_and_a_dense_one() {
        let (sf, f) = compiled_worker(PAINTED, "dot");
        let (sp, p) = compiled_worker(PLACE_PAINTED, "spot");
        let small = painted([64.0, 64.0], 16.0, [0.5, 0.25, 0.0, 0.5]);
        let large = painted([64.0, 64.0], 64.0, [0.0, 0.25, 0.5, 0.5]);
        let frame = picture(128, true, false);
        let mut alone = Coverage::<8>::new(128, 128, frame.size).unwrap();
        assert!(frame.admits(&mut alone, &job(f, p, 1), small.as_chunks::<4>().0));
        assert!(!frame.admits(&mut alone, &job(f, p, 1), large.as_chunks::<4>().0));
        let mut together = vec![0; 128 * 128 * 4];
        let both = [small, large].concat();
        assert!(sprites(&[job(f, p, 1), job(f, p, 1)], &both, &frame, &mut together));
        let mut apart = vec![0; 128 * 128 * 4];
        assert!(sprites(&[job(f, p, 1)], &small, &frame, &mut apart));
        assert!(sprites(&[job(f, p, 1)], &large, &frame, &mut apart));
        let at = |pixels: &[u8], x: usize, y: usize| pixels[(y * 128 + x) * 4..][..4].to_vec();
        assert_eq!(at(&together, 64, 64), [64, 96, 128, 191]);
        assert_eq!(at(&together, 40, 40), [0, 64, 128, 128]);
        assert_eq!(at(&together, 0, 0), [0, 0, 0, 0]);
        assert_eq!(at(&apart, 40, 40), at(&together, 40, 40));
        assert!(free(f) && free(p) && free(sf) && free(sp));
    }

    #[test]
    fn sprites_refuse_a_picture_or_a_list_of_the_wrong_length() {
        let (sf, f) = compiled_worker(PAINTED, "dot");
        let (sp, p) = compiled_worker(PLACE_PAINTED, "spot");
        let args = painted([2.0, 2.0], 8.0, [1.0, 0.0, 0.0, 1.0]);
        let frame = picture(4, true, false);
        let mut pixels = [0; 64];
        assert!(!sprites(&[], &[], &frame, &mut pixels));
        assert!(!sprites(&[job(f, p, 0)], &args, &frame, &mut pixels));
        assert!(!sprites(&[job(f, p, 16_385)], &args, &frame, &mut pixels));
        assert!(!sprites(&[job(f, p, 1)], &args[..28], &frame, &mut pixels));
        assert!(!sprites(&[job(f, p, 1)], &args, &frame, &mut pixels[..60]));
        assert!(!sprites(&[job(f, 0, 1)], &args, &frame, &mut pixels));
        assert_eq!(pixels, [0; 64]);
        assert!(free(f) && free(p) && free(sf) && free(sp));
    }

    #[test]
    fn atlas_uses_bgra_filtering_and_premultiplied_tint() {
        let mut quad: [f32; 20] = [0.5, 0.5, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let texture: [u8; 8] = [0, 0, 255, 255, 255, 0, 0, 255];
        assert_eq!(workload(&quad, 1, 1, [1.0, 1.0]), (1, 1.0, 1.0));
        let paint = |quad: &[f32; 20], linear: bool, ink: &[[f32; 4]]| -> [u8; 4] {
            let mut params = vec![0.0_f32];
            params.extend_from_slice(ink.as_flattened());
            let atlas = Atlas { allow_nonfinite_args: false, pixels: &texture, width: 2, linear };
            let mut out = [0_u8; 4];
            assert!(records(0, [1.0, 1.0], 1, &params, quad, atlas, true, &mut out, &mut |_, _, _| [0.0; 4]));
            out
        };
        assert_eq!(paint(&quad, false, &[]), [255, 0, 0, 255]);
        assert_eq!(paint(&quad, true, &[]), [128, 0, 128, 255]);
        quad[6] = 0.5;
        assert_eq!(paint(&quad, true, &[[0.0, 1.0, 0.0, 0.5]]), [0, 64, 0, 64]);
        quad[5] = f32::NAN;
        assert_eq!(paint(&quad, true, &[]), [0, 0, 0, 0]);
        let mut out = [[0_u8; 4]; 2];
        premultiplied(&[[1.0, 0.0, 0.0, 0.5]; 2], false, &mut out[..1]);
        premultiplied(&[[1.0, 0.0, 0.0, 0.5]; 2], true, &mut out[1..]);
        assert_eq!(out, [[0, 0, 255, 128], [0, 0, 128, 128]]);
    }

    fn floats(
        fragment: u64,
        size: [f32; 2],
        width: usize,
        packed: &[f32],
        texture: Atlas<'_>,
        pixels: &mut [[f32; 4]],
    ) -> bool {
        draw_records(fragment, size, width, &[0.0], packed, texture, pixels, &mut |_, _, _| [0.0; 4])
    }

    fn no_texture() -> Atlas<'static> {
        Atlas { allow_nonfinite_args: false, pixels: &[], width: 0, linear: false }
    }

    #[test]
    fn packed_instances_use_their_cell_and_blend_in_order() {
        let (s, m) = compiled_worker("LOOM_INSTANCE(s) { return half4(instance.cellUV, instance.index, 0.5); }", "s");
        let quad: [f32; 20] = [1.0, 0.5, 2.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.25, 0.0, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let packed = [quad, quad].concat();
        let mut pixels = [[0.0_f32; 4]; 2];
        assert!(floats(m, [2.0, 1.0], 2, &packed, no_texture(), &mut pixels));
        assert_eq!(pixels, [[0.5625, 0.75, 1.0, 0.75], [0.9375, 0.75, 1.0, 0.75]]);
        assert!(free(m) && free(s));
    }

    #[test]
    fn packed_instance_blends_over_the_picture_and_leaves_its_neighbour_alone() {
        let (s, m) = compiled_worker("LOOM_INSTANCE(s) { return half4(0.5, 0, 0, 0.5); }", "s");
        let quad: [f32; 20] = [0.5, 0.5, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let mut pixels = [[0.0, 0.0, 1.0, 1.0]; 2];
        assert!(floats(m, [2.0, 1.0], 2, &quad, no_texture(), &mut pixels));
        assert_eq!(pixels, [[0.5, 0.0, 0.5, 1.0], [0.0, 0.0, 1.0, 1.0]]);
        assert!(free(m) && free(s));
    }

    #[test]
    fn thin_turned_instance_pays_for_its_area_and_not_the_whole_box() {
        let (s, m) = compiled_worker(
            "LOOM_INSTANCE(s) { float a = 0; for (int i = 0; i < 455; i++) { a += 1; } return half4(a, 0, 0, 1); }",
            "s",
        );
        let mut about = [0_u64; 4];
        assert!(info(m, &mut about));
        let cost = f64::from_bits(about[0]);
        let mut quad: [f32; 20] = [
            256.0, 256.0, 724.0, 0.5, 1.0, std::f32::consts::FRAC_PI_4, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0,
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ];
        let mut pixels = vec![[0.0_f32; 4]; 512 * 512];
        assert!(cost * pixels.len() as f64 > 600_000_000.0);
        assert!(floats(m, [512.0, 512.0], 512, &quad, no_texture(), &mut pixels));
        assert_eq!(pixels.iter().filter(|&&px| px == [1.0, 0.0, 0.0, 1.0]).count(), 512);
        let before = pixels.clone();
        quad[3] = 724.0;
        assert!(!floats(m, [512.0, 512.0], 512, &quad, no_texture(), &mut pixels));
        assert_eq!(pixels, before);
        assert!(free(m) && free(s));
    }

    #[test]
    fn every_pixel_of_a_record_draw_matches_the_plain_algorithm() {
        let (width, height, size) = (45, 34, [30.0_f32, 17.0]);
        let scale = [1.5_f32, 2.0];
        let side = [6_usize, 5];
        let bgra: Vec<u8> = (0..side[0] * side[1] * 4).map(|i| (i * 73 % 256) as u8).collect();
        let source = "LOOM_INSTANCE(mixed) {
            if (instance.uv.x > 0.8) { return half4(instance.args); }
            return inputs.sample0(instance.cellUV) * half(instance.opacity * position.x / 20) + half4(instance.uv.y, instance.index, instance.cell, 0.2) * 0.1;
        }";
        let (shader, worker) = compiled_worker(source, "mixed");
        let program = loom_compiler::shader::compile(source, "mixed").unwrap();
        for linear in [true, false] {
            let texel = |x: f32, y: f32| -> [f32; 4] {
                let column = (x as isize).max(0).min(side[0] as isize - 1) as usize;
                let row = (y as isize).max(0).min(side[1] as isize - 1) as usize;
                let i = (row * side[0] + column) * 4;
                [bgra[i + 2], bgra[i + 1], bgra[i], bgra[i + 3]].map(|v| f32::from(v) / 255.)
            };
            let sample = |uv: [f32; 2]| -> [f32; 4] {
                let x = [uv[0].clamp(0., 1.) * side[0] as f32, uv[1].clamp(0., 1.) * side[1] as f32];
                if !linear {
                    return texel(x[0], x[1]);
                }
                let from = [(x[0] - 0.5).floor(), (x[1] - 0.5).floor()];
                let part = [x[0] - 0.5 - from[0], x[1] - 0.5 - from[1]];
                let (a, b) = (texel(from[0], from[1]), texel(from[0] + 1., from[1]));
                let (c, d) = (texel(from[0], from[1] + 1.), texel(from[0] + 1., from[1] + 1.));
                std::array::from_fn(|k| {
                    let above = a[k] * (1. - part[0]) + b[k] * part[0];
                    let below = c[k] * (1. - part[0]) + d[k] * part[0];
                    above * (1. - part[1]) + below * part[1]
                })
            };
            for (shaded, tint) in [(true, 0.0_f32), (false, 0.0), (false, 0.5)] {
                let mut single = Machine::<8>::new(&program).unwrap();
                let mut packed = Vec::new();
                let mut plain = vec![[0.0_f32; 4]; width * height];
                for i in 0..9 {
                    let n = i as f32;
                    let center = [n * 3. + 1., 14. - n];
                    let extent = [4. + n, if i == 4 { -6. } else { 9.25 }];
                    let (angle, opacity) = (n * 0.7, 1. - n / 12.);
                    let cell_rect = [(i % 2) as f32 * 0.5, 0.0, 0.5, 1.0];
                    let args = [if i == 5 { f32::NAN } else { 2. }, 0.5, -1., 0.75];
                    packed.extend([center[0], center[1], extent[0], extent[1], 1., angle, opacity, n]);
                    packed.extend(cell_rect.iter().chain(&args).chain(&[0.0_f32; 4]));
                    let (s, c) = (angle.sin(), angle.cos());
                    for y in 0..height {
                        for x in 0..width {
                            let point = [(x as f32 + 0.5) / scale[0], (y as f32 + 0.5) / scale[1]];
                            let d = [point[0] - center[0], point[1] - center[1]];
                            let uv = [(d[0] * c + d[1] * s) / extent[0] + 0.5, (d[1] * c - d[0] * s) / extent[1] + 0.5];
                            if !(uv[0] >= 0. && uv[0] < 1. && uv[1] >= 0. && uv[1] < 1.) {
                                continue;
                            }
                            let cell = [cell_rect[0] + uv[0] * cell_rect[2], cell_rect[1] + uv[1] * cell_rect[3]];
                            let mut v = if tint > 0. {
                                let ink = sample(cell)[3];
                                [tint, 0.5 * tint, 0.25 * tint, tint].map(|channel| channel * ink * opacity)
                            } else {
                                sample(cell).map(|channel| channel * opacity)
                            };
                            if shaded {
                                single.set(Input::Position, &point);
                                single.set(Input::InstanceUv, &uv);
                                single.set(Input::InstanceCellUv, &cell);
                                single.set(Input::InstanceOpacity, &[opacity]);
                                single.set(Input::InstanceIndex, &[n]);
                                single.set(Input::InstanceCell, &[n]);
                                single.set(Input::InstanceArgs, &args);
                                let out = single.run_with(1, &mut |_, uv, _| sample(uv));
                                v = std::array::from_fn(|k| out[k][0]);
                            }
                            if v[0].is_nan() {
                                continue;
                            }
                            let v = v.map(|channel| channel.clamp(0., 1.));
                            let under = &mut plain[y * width + x];
                            *under = std::array::from_fn(|k| (v[k] + under[k] * (1. - v[3])).clamp(0., 1.));
                        }
                    }
                }
                assert!(plain.iter().filter(|pixel| pixel[3] > 0.).count() > 300);
                let mut painted = vec![[0.0_f32; 4]; width * height];
                let texture = Atlas { allow_nonfinite_args: true, pixels: &bgra, width: side[0], linear };
                let ink = [0.0, 1.0, 0.5, 0.25, tint];
                let id = if shaded { worker } else { 0 };
                assert!(draw_records(id, size, width, &ink, &packed, texture, &mut painted, &mut |_, _, _| [0.0; 4]));
                assert_eq!(painted, plain, "shader {shaded}, linear {linear}, tint {tint}");
            }
        }
        assert!(free(worker) && free(shader));
    }

    #[test]
    fn texture_sampling_clamps_at_the_edges() {
        let texture: [u8; 8] = [0, 0, 255, 255, 255, 0, 0, 255];
        let sample = |uv: [f32; 2]| {
            let mut quad = [0.0_f32; 20];
            quad[..10].copy_from_slice(&[0.5, 0.5, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, uv[0], uv[1]]);
            let atlas = Atlas { allow_nonfinite_args: false, pixels: &texture, width: 2, linear: true };
            let mut color = [[0.0_f32; 4]; 1];
            assert!(floats(0, [1.0, 1.0], 1, &quad, atlas, &mut color));
            color[0]
        };
        assert_eq!(sample([0.5, 0.0]), [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(sample([-10.0, 5.0]), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(sample([f32::NAN, 0.0]), [0.0; 4]);
    }

    #[test]
    fn shader_metadata_with_unrepresentable_numbers_falls_back_to_defaults() {
        use loom_compiler::{Options, Trust, compile, libraries::Libraries};
        use loom_runtime::{
            binary::DecodeProfile,
            document::decode,
            model::{Trust as RuntimeTrust, Value as RuntimeValue},
            session::Session,
        };
        let libs = Libraries::standard();
        let options = Options {
            trust: Trust::Untrusted,
            prelude: None,
            libraries: &libs,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        for number in ["99999999999999999999.0", "\"-1e300\"", "\"inf\"", "\"nan\""] {
            let source = format!(
                "meta shaders = [\"tint\": [\"source\": \"s\", \"kind\": \"fill\", \"args\": {number}, \"colors\": [{number}, 2], \"line\": {number}]]\nText(\"a\")"
            );
            let bytes = compile(&source, &options).unwrap().document.encoded().unwrap();
            let doc = decode(&bytes, DecodeProfile::Standard).unwrap();
            let session = Session::open(doc, RuntimeTrust::App).unwrap();
            let values = session.values();
            let field = |record: RuntimeValue, target: &str| {
                let RuntimeValue::Record(id) = record else { return None };
                let (keys, vals) = values.record(id).ok()?;
                keys.iter()
                    .zip(vals)
                    .find_map(|(&k, &v)| (values.string(k).ok()? == target).then_some(v))
            };
            let shaders = field(session.document().meta.unwrap(), "shaders").unwrap();
            let tint = field(shaders, "tint").unwrap();
            assert_eq!(values.text(field(tint, "source").unwrap()).unwrap(), "s", "{number}");
            assert_eq!(values.text(field(tint, "kind").unwrap()).unwrap(), "fill", "{number}");
            assert_eq!(values.integer(field(tint, "args").unwrap()).unwrap_or(0), 0, "{number}");
            let RuntimeValue::List(range) = field(tint, "colors").unwrap() else { panic!() };
            let colors: Vec<i64> = values.list(range).unwrap().iter().map(|&v| values.integer(v).unwrap_or(0)).collect();
            assert_eq!(colors, [0, 2], "{number}");
            assert_eq!(values.integer(field(tint, "line").unwrap()).unwrap_or(1), 1, "{number}");
        }
    }
}
