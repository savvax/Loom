use super::{LAB, SCENES, frame, install, window};
use gpui::{FrameStage, FrameStageEvent};
use gpui_bench_metrics::{CountingAllocator, allocation_stats};
use gpui_renderer_wgpu::lab as gpu;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator::new(std::alloc::System);

pub const LAYOUT: usize = 0;
pub const RECORD: usize = 1;
pub const PREPARE: usize = 2;
const QUEUE: usize = 3;
#[cfg(feature = "portable")]
#[path = "portable.rs"]
pub(in crate::desktop) mod portable;
const SWIFT: usize = 4;
const FRAME: usize = 5;
const ACQUIRE: usize = 6;
const PRESENT: usize = 7;
const ENCODE: usize = 8;
const STAGING: usize = 9;
const FINISH: usize = 10;
const POLL: usize = 11;
const RENDER: usize = 12;
const STAGES: [&str; 13] = [
    "layout", "record", "prepare_other", "queue", "swift", "other", "acquire", "present",
    "encode", "staging", "finish", "poll", "render_other",
];
type Stages = [f64; STAGES.len()];

#[derive(Default)]
struct Sample {
    wall: Stages,
    cpu: Stages,
    vsync_age: Option<Duration>,
}

fn thread_time() -> Duration {
    use rustix::time::{ClockId, clock_gettime};
    let t = clock_gettime(ClockId::ThreadCPUTime);
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

#[derive(Default)]
struct Meter {
    start: Option<Instant>,
    last: Option<(Instant, Duration)>,
    stack: Vec<usize>,
    presented: bool,
    callbacks: usize,
    swift_calls: usize,
    layouts: usize,
    records: usize,
    pending: Sample,
    times: Vec<Sample>,
    first: Option<f64>,
    last_present: f64,
    backend: Option<String>,
    allocations: u64,
}

fn milliseconds(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

fn percentiles(mut samples: Vec<f64>) -> Value {
    if samples.is_empty() {
        return Value::Null;
    }
    samples.sort_unstable_by(f64::total_cmp);
    let at = |p: usize| samples[(samples.len() * p).div_ceil(100) - 1];
    json!({"p50": at(50usize), "p90": at(90usize), "p99": at(99usize)})
}

fn mappings() -> Option<Value> {
    use io::{BufRead, BufReader};

    let mut file = BufReader::new(fs::File::open("/proc/self/smaps").ok()?);
    let mut line = String::new();
    let mut fonts = 0;
    let mut stacks = 0;
    let mut scudo = 0;
    let mut malloc = 0;
    let mut other = 0;
    let mut group = &mut other;
    loop {
        line.clear();
        if file.read_line(&mut line).ok()? == 0 {
            break;
        }
        if let Some(rss) = line.strip_prefix("Rss:") {
            *group += rss.split_whitespace().next()?.parse::<u64>().ok()?;
        } else if line.as_bytes().first()?.is_ascii_hexdigit()
            && line.split_whitespace().next()?.contains('-')
        {
            group = if line.contains("/fonts/") {
                &mut fonts
            } else if line.contains("[anon:scudo") {
                &mut scudo
            } else if line.contains("[anon:libc_malloc") {
                &mut malloc
            } else if line.contains("[stack") || line.contains("[anon:stack") {
                &mut stacks
            } else {
                &mut other
            };
        }
    }
    Some(json!({"fonts": fonts, "stacks": stacks, "scudo": scudo, "libc_malloc": malloc, "other": other}))
}

fn memory() -> Value {
    let live = allocation_stats().map(|stats| stats.live_bytes());
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key == name).then_some(value)?.split_whitespace().next()?.parse::<u64>().ok()
        })
    };
    let mut values = gpui_platform::lab_memory()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or_else(|| json!({}));
    for (key, name) in [
        ("vm_rss_kib", "VmRSS"), ("vm_hwm_kib", "VmHWM"), ("vm_swap_kib", "VmSwap"),
        ("rss_anon_kib", "RssAnon"), ("rss_file_kib", "RssFile"), ("rss_shmem_kib", "RssShmem"),
        ("threads", "Threads"),
    ] {
        values[key] = json!(field(name));
    }
    values["rust_live_bytes"] = json!(live);
    if let Some(stats) = gpui_platform::lab_renderer() {
        let mut bytes = json!({});
        for (name, value) in stats {
            bytes[name] = json!(value);
        }
        values["renderer_bytes"] = bytes;
    }
    values["mapped_rss_kib"] = json!(mappings());
    values
}

fn allocations() -> u64 {
    allocation_stats().map_or(0, |stats| stats.allocations)
}

impl Meter {
    fn begin(&mut self) {
        *self = Self {
            times: Vec::with_capacity(320),
            stack: Vec::with_capacity(16),
            ..Default::default()
        };
        gpu::start(|part| {
            METER.with_borrow_mut(|meter| match part {
                Some(gpu::Part::Encode) => meter.enter(ENCODE),
                Some(gpu::Part::Staging) => meter.enter(STAGING),
                Some(gpu::Part::Finish) => meter.enter(FINISH),
                Some(gpu::Part::Poll) => meter.enter(POLL),
                None => meter.leave(),
            });
        });
        self.allocations = allocations();
        self.start = Some(Instant::now());
    }

    fn tick(&mut self, time: Instant) {
        let cpu = thread_time();
        let before = self.last.replace((time, cpu));
        if let Some(&current) = self.stack.last()
            && let Some((last, previous)) = before
        {
            self.pending.wall[current] += milliseconds(time - last);
            self.pending.cpu[current] += milliseconds(cpu.saturating_sub(previous));
        }
    }

    fn enter(&mut self, stage: usize) {
        if self.start.is_none() {
            return;
        }
        self.tick(Instant::now());
        self.stack.push(stage);
        match stage {
            LAYOUT => self.layouts += 1,
            RECORD => self.records += 1,
            FRAME => {
                self.callbacks += 1;
                self.pending.vsync_age = gpui_platform::lab_vsync_age();
            }
            SWIFT => self.swift_calls += 1,
            _ => {}
        }
    }

    fn leave(&mut self) {
        let Some(start) = self.start else { return };
        let now = Instant::now();
        self.tick(now);
        if self.stack.pop() == Some(FRAME) && std::mem::take(&mut self.presented) {
            self.last_present = milliseconds(now - start);
            self.first.get_or_insert(self.last_present);
            self.times.push(std::mem::take(&mut self.pending));
        }
    }

    fn metrics(&self, values: fn(&Sample) -> &Stages) -> Value {
        let rows = self.times.iter().map(values);
        let combined = |indices: &[usize]| {
            percentiles(rows.clone().map(|row| indices.iter().map(|&i| row[i]).sum()).collect())
        };
        let mut ms = json!({});
        for (i, name) in STAGES.iter().enumerate() {
            ms[*name] = combined(&[i]);
        }
        ms["submit"] = combined(&[ACQUIRE, FINISH, QUEUE, PRESENT]);
        ms["prepare"] = combined(&[PREPARE, RENDER, STAGING, POLL, ENCODE]);
        ms["render"] = combined(&[RENDER, STAGING, POLL, ENCODE, ACQUIRE, FINISH, QUEUE, PRESENT]);
        ms["main"] = percentiles(rows.clone().map(|row| row.iter().sum()).collect());
        ms["main_less_acquire"] = percentiles(rows.map(|row| row.iter().sum::<f64>() - row[ACQUIRE]).collect());
        ms
    }

    fn finish(&mut self, hz: f64, idle: bool) -> Value {
        let elapsed = milliseconds(self.start.take().unwrap().elapsed());
        let allocated = allocations().saturating_sub(self.allocations);
        let ([draws, passes, uploads], times) = gpu::finish();
        let count = self.times.len();
        let expected = (self.last_present * hz / 1000.).round() as usize;
        let mut ms = self.metrics(|sample| &sample.wall);
        let cpu = self.metrics(|sample| &sample.cpu);
        ms["vsync_age"] = percentiles(self.times.iter().filter_map(|sample| sample.vsync_age.map(milliseconds)).collect());
        ms["gpu"] = percentiles(times.clone());
        json!({
            "presented": count, "missed": if idle { 0 } else { expected.saturating_sub(count) },
            "refresh_hz": hz, "first_frame_ms": self.first, "elapsed_ms": elapsed,
            "backend": self.backend, "ms": ms, "cpu_ms": cpu, "gpu_samples": times.len(),
            "counts": {"callbacks": self.callbacks, "swift_calls": self.swift_calls, "layouts": self.layouts, "records": self.records,
                       "uploads_bytes": uploads, "draws": draws, "passes": passes, "allocations": allocated}
        })
    }
}

thread_local! {
    static METER: RefCell<Meter> = RefCell::default();
    static RUN: RefCell<Run> = RefCell::default();
}

fn observe(event: FrameStageEvent<'_>) {
    METER.with_borrow_mut(|meter| match event {
        FrameStageEvent::Entered(stage) => meter.enter(match stage {
            FrameStage::Frame => FRAME,
            FrameStage::Acquire => ACQUIRE,
            FrameStage::Submit => QUEUE,
            FrameStage::Present => PRESENT,
            FrameStage::Encode => RENDER,
            _ => PREPARE,
        }),
        FrameStageEvent::Left => meter.leave(),
        FrameStageEvent::Presented { api, mode } => {
            meter.presented = true;
            meter.backend.get_or_insert_with(|| format!("{api}/{mode:?}"));
        }
    });
}

pub struct Timing;

impl Drop for Timing {
    fn drop(&mut self) {
        METER.with_borrow_mut(Meter::leave);
    }
}

pub fn measure(stage: usize) -> Timing {
    METER.with_borrow_mut(|meter| meter.enter(stage));
    Timing
}

static MID_CLOCK: std::sync::Mutex<Vec<Option<u64>>> = std::sync::Mutex::new(Vec::new());
static ALARM: AtomicBool = AtomicBool::new(false);

#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    Loading,
    Warm,
    Ready,
    Measuring,
    Done,
}

#[derive(Default)]
struct Run {
    phase: Phase,
    files: PathBuf,
    queue: Vec<&'static str>,
    result: Value,
    rate: f64,
    thermal: Option<(Instant, f64)>,
    seconds: f64,
}

fn cpu() -> Vec<Option<u64>> {
    (0..16)
        .map(|core| {
            let path = format!("/sys/devices/system/cpu/cpu{core}/cpufreq/scaling_cur_freq");
            fs::read_to_string(path).ok()?.trim().parse().ok()
        })
        .collect()
}

impl Run {
    fn after(&mut self, phase: Phase, seconds: f64) {
        let sample = (phase == Phase::Measuring).then_some(self.seconds * 0.5);
        self.phase = phase;
        std::thread::spawn(move || {
            let start = Instant::now();
            if let Some(midpoint) = sample {
                std::thread::sleep(Duration::from_secs_f64(midpoint));
                *MID_CLOCK.lock().unwrap() = cpu();
            }
            std::thread::sleep(Duration::from_secs_f64(seconds).saturating_sub(start.elapsed()));
            ALARM.store(true, Ordering::Release);
            window::loom_host_signal();
        });
    }

    fn advance(&mut self) -> io::Result<()> {
        let Some(&name) = self.queue.last() else { return Ok(()) };
        match self.phase {
            Phase::Warm => {
                LAB.with_borrow_mut(|lab| lab.prime(window::now()));
                self.after(Phase::Ready, if cfg!(feature = "portable") { 0.08 } else { 0.18 });
            }
            Phase::Ready => {
                let info = gpui_platform::lab_environment().unwrap_or_default();
                let mut values = info.split_whitespace().filter_map(|s| s.parse::<f64>().ok());
                self.rate = values
                    .next()
                    .filter(|v| *v > 0.)
                    .unwrap_or_else(|| 1. / window::loom_host_refresh().max(0.001));
                if let Some(value) = values.next().filter(|v| v.is_finite()) {
                    self.thermal = Some((Instant::now(), value));
                }
                METER.with_borrow_mut(Meter::begin);
                self.seconds = LAB.with_borrow_mut(|lab| lab.begin(window::now()));
                self.after(Phase::Measuring, self.seconds + if name == "idle" { 0. } else { 0.12 });
            }
            Phase::Measuring => {
                let mut stats = METER.with_borrow_mut(|meter| meter.finish(self.rate, name == "idle"));
                stats["memory"] = memory();
                stats["motion_ms"] = json!(self.seconds * 1000.);
                stats["thermal_headroom"] = json!(self.thermal.map(|(_, value)| value));
                stats["thermal_age_ms"] = json!(self.thermal.map(|(time, _)| milliseconds(time.elapsed())));
                stats["cpu_khz"] = json!(cpu());
                stats["mid_cpu_khz"] = json!(*MID_CLOCK.lock().unwrap());
                LAB.with_borrow(|lab| {
                    if let Some(layer) = lab.layers.first() {
                        stats["viewport"] = json!([
                            layer.env.viewport.width,
                            layer.env.viewport.height,
                            layer.env.grid.backing
                        ]);
                    }
                    stats["counts"]["placements"] = json!(lab.placements);
                    stats["scroll_points"] = json!(lab.distance);
                    if lab.flings() {
                        stats["scroll_mode"] = json!(if lab.driven.is_some() { "swift-per-frame" } else { "retained" });
                    }
                    stats["error"] = json!(lab.failure);
                    if lab.flings() && lab.distance < 2500. && lab.failure.is_none() {
                        stats["error"] = json!("fling stopped early");
                    }
                });
                if name != "idle" && stats["presented"] == 0 && stats["error"].is_null() {
                    stats["error"] = json!("no frames presented");
                }
                log::info!("{name} {stats}");
                let scenes = &mut self.result["scenes"];
                if scenes[name].is_null() {
                    scenes[name] = json!([]);
                }
                scenes[name].as_array_mut().unwrap().push(stats);
                self.queue.pop();
                if let Some(&next) = self.queue.last() {
                    self.phase = Phase::Loading;
                    super::flight::stop_lab();
                    LAB.with_borrow_mut(|lab| lab.reset(next, gpui_platform::lab_dark()));
                    window::loom_host_redraw();
                } else {
                    self.phase = Phase::Done;
                    self.result["done"] = json!(true);
                    let temp = self.files.join("result.tmp");
                    fs::write(&temp, self.result.to_string())?;
                    fs::rename(&temp, self.files.join("result.json"))?;
                    log::info!("Loom lab done");
                }
            }
            _ => {}
        }
        Ok(())
    }
}

pub fn ready() {
    RUN.with_borrow_mut(|run| {
        if run.phase == Phase::Loading {
            run.after(Phase::Warm, 0.35);
        }
    });
}

extern "C" fn wake() {
    if ALARM.swap(false, Ordering::AcqRel)
        && let Err(e) = RUN.with_borrow_mut(Run::advance)
    {
        log::error!("lab {e}");
    }
}

extern "C" fn mouse(_: u32, _: f32, _: f32, _: u32, _: u32, _: u32) {}
extern "C" fn scroll(_: f32, _: f32, _: f32, _: f32, _: bool) {}
extern "C" fn key(_: u32, _: u32, _: u32) {}

pub fn run_lab() -> anyhow::Result<()> {
    let files = gpui_platform::app()
        .internal_data_path()
        .ok_or_else(|| anyhow::anyhow!("missing files directory"))?;
    let input = fs::read_to_string(files.join("scene"))?;
    let mut queue = Vec::new();
    for word in input
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
    {
        for name in SCENES {
            if (word == "all" || name == word) && !queue.contains(&name) {
                queue.extend([name; 3]);
            }
        }
    }
    queue.reverse();
    let name = *queue.last().ok_or_else(|| anyhow::anyhow!("unknown scene"))?;
    RUN.set(Run {
        files,
        queue,
        result: json!({"variant": option_env!("LAB_VARIANT").unwrap_or(if cfg!(feature = "portable") { "swift" } else { "rust" }), "scenes": {}}),
        ..Default::default()
    });
    LAB.with_borrow_mut(|lab| lab.reset(name, gpui_platform::lab_dark()));
    install();
    gpui::observe_frame_stages(Some(observe));
    window::loom_host_attend(wake);
    anyhow::ensure!(
        window::loom_host_run(c"Loom Lab".into(), 360., 800., frame, mouse, scroll, key),
        "window refused"
    );
    Ok(())
}
