use super::QueryPool;
use std::cell::{Cell, RefCell};

struct Timings {
    device: wgpu::Device,
    queue: wgpu::Queue,
    queries: QueryPool,
    frames: Vec<u32>,
}

thread_local! {
    static CLOCK: RefCell<Option<Timings>> = const { RefCell::new(None) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static COUNTS: Cell<[u64; 3]> = const { Cell::new([0; 3]) };
}

#[derive(Clone, Copy)]
pub enum Part {
    Encode,
    Staging,
    Finish,
    Poll,
}

type Observer = fn(Option<Part>);

thread_local! {
    static OBSERVE: Cell<Option<Observer>> = const { Cell::new(None) };
}

pub(crate) struct Guard(Option<Observer>);

pub(crate) fn measure(part: Part) -> Guard {
    let observer = OBSERVE.get();
    if let Some(observe) = observer {
        observe(Some(part));
    }
    Guard(observer)
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(observe) = self.0 {
            observe(None);
        }
    }
}

pub fn start(observer: Observer) {
    OBSERVE.set(Some(observer));
    COUNTS.take();
    ACTIVE.set(true);
}

pub fn finish() -> ([u64; 3], Vec<f64>) {
    OBSERVE.set(None);
    ACTIVE.set(false);
    let times = CLOCK.with_borrow_mut(|clock| {
        let Some(clock) = clock else { return Vec::new() };
        let frames = std::mem::take(&mut clock.frames);
        let Ok(values) = clock.queries.read(&clock.device, &clock.queue) else {
            return Vec::new();
        };
        let period = f64::from(clock.queue.get_timestamp_period()) / 1e6;
        let mut at = 0;
        frames
            .into_iter()
            .filter_map(|n| {
                let first = at;
                at += n as usize * 2;
                (first < at).then(|| values[at - 1].saturating_sub(values[first]) as f64 * period)
            })
            .collect()
    });
    (COUNTS.take(), times)
}

pub(crate) fn add(index: usize, n: usize) {
    if ACTIVE.get() {
        let mut counts = COUNTS.get();
        counts[index] += n as u64;
        COUNTS.set(counts);
    }
}

pub(super) fn frame(device: &wgpu::Device, queue: &wgpu::Queue) {
    if ACTIVE.get() && device.features().contains(wgpu::Features::TIMESTAMP_QUERY) && queue.get_timestamp_period() > 0.
    {
        CLOCK.with_borrow_mut(|clock| {
            if clock.as_ref().is_some_and(|old| old.device != *device) {
                *clock = None;
            }
            clock
                .get_or_insert_with(|| Timings {
                    device: device.clone(),
                    queue: queue.clone(),
                    queries: QueryPool::new(wgpu::QueryType::Timestamp),
                    frames: Vec::with_capacity(256),
                })
                .frames
                .push(0);
        });
    }
}

pub(super) fn pass() -> Option<(wgpu::QuerySet, u32)> {
    add(1, 1);
    if !ACTIVE.get() {
        return None;
    }
    CLOCK.with_borrow_mut(|clock| {
        let clock = clock.as_mut()?;
        *clock.frames.last_mut()? += 1;
        let (set, i) = clock.queries.reserve(&clock.device, 2);
        Some((set.clone(), i))
    })
}

pub(super) fn render((set, i): &(wgpu::QuerySet, u32)) -> wgpu::RenderPassTimestampWrites<'_> {
    wgpu::RenderPassTimestampWrites {
        query_set: set,
        beginning_of_pass_write_index: Some(*i),
        end_of_pass_write_index: Some(*i + 1),
    }
}

pub(super) fn compute((set, i): &(wgpu::QuerySet, u32)) -> wgpu::ComputePassTimestampWrites<'_> {
    wgpu::ComputePassTimestampWrites {
        query_set: set,
        beginning_of_pass_write_index: Some(*i),
        end_of_pass_write_index: Some(*i + 1),
    }
}

pub(super) fn texture_bytes(texture: &wgpu::Texture) -> u64 {
    let bpp = texture.format().block_copy_size(None).unwrap_or(4);
    u64::from(texture.width()) * u64::from(texture.height()) * u64::from(texture.sample_count()) * u64::from(bpp)
}

pub fn memory(surface: &super::SurfaceRenderer) -> Option<Vec<(&'static str, u64)>> {
    let renderer = surface.core()?;
    let size = surface.viewport_size();
    let frame_bytes = size.width.0 as u64 * size.height.0 as u64 * 4;
    let atlas = renderer.atlas.memory_stats();
    let staging = &renderer.staging_pool;
    let (images, expired) = renderer.effects.lab_images();
    let mut values = vec![
        ("atlas_glyph_vector", (atlas.total_bytes() - atlas.image_bytes) as u64),
        ("atlas_image", atlas.image_bytes as u64),
        ("atlas_spare", renderer.atlas.spare_bytes() as u64),
        ("atlas_peak", atlas.peak_bytes as u64),
        ("atlas_staging_cpu", renderer.atlas.staging_buffer_bytes() as u64),
        ("staging", staging.ready_bytes + staging.in_flight_bytes.load(std::sync::atomic::Ordering::Relaxed)),
        ("instances", renderer.instance_data_capacity),
        ("frame_single", frame_bytes),
        ("kept_frame", if renderer.kept_frame.is_some() { frame_bytes } else { 0 }),
        ("depth", renderer.depth_texture.as_ref().map_or(0, |d| texture_bytes(&d.texture))),
        ("effects", renderer.effects.pool.bytes()),
        ("effect_images", images),
        ("effect_images_expired", expired),
        ("group_last_frame", renderer.group_targets.pool.last_frame_bytes()),
    ];
    if let Some(report) = renderer.resources.device.generate_allocator_report() {
        values.push(("device_allocated", report.total_allocated_bytes));
        values.push(("device_reserved", report.total_reserved_bytes));
    }
    Some(values)
}
