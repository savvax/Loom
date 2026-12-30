use super::panes;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(usize)]
pub enum Why {
    Redraw = 10,
    Wake,
    Pace,
    Link,
    Turn,
    Scroll,
    Cursor,
    Picture,
    Text,
    Window,
}

#[derive(Default)]
pub struct Frame {
    totals: Option<Box<[u32; 128]>>,
    why: Vec<Why>,
    measured: usize,
    arranged: usize,
    recorded: usize,
    replayed: usize,
    placed: usize,
}

thread_local! {
    static FRAME: RefCell<Frame> = RefCell::default();
    static LIFT: Cell<Option<(u32, f64)>> = const { Cell::new(None) };
}

pub fn lift() {
    LIFT.set(system::is_open().then(|| {
        let window = panes::current();
        let time = super::window::now();
        system::write(&format!("Loom window={window} time={time:.6} why=Lift"));
        (window, time)
    }));
}

pub fn motion(moved: impl FnOnce() -> bool) {
    let Some((window, start)) = LIFT.get() else { return };
    if window != panes::current() || !moved() { return; }
    LIFT.set(None);
    if system::is_open() {
        let time = super::window::now();
        let elapsed = (time - start) * 1000.;
        system::write(&format!("Loom window={window} time={time:.6} why=FirstMovingFrame lift_ms={elapsed:.3}"));
    }
}

fn note(change: impl FnOnce(&mut Frame)) {
    if system::is_open() {
        FRAME.with_borrow_mut(change);
    }
}

fn laid_out() {
    #[cfg(feature = "desktop")]
    {
        let (measured, arranged) = loom_render::take_layout_work();
        note(|frame| {
            frame.measured += measured;
            frame.arranged += arranged;
        });
    }
}

pub fn swap(kept: &mut Frame) {
    laid_out();
    FRAME.with_borrow_mut(|frame| std::mem::swap(frame, kept));
}

#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Work {
    Presented = 1,
    Frame,
    Staged,
    Placed,
    Refill,
    Queued,
    Advanced,
    Missed,
    Glide,
    Wake = 20,
    Pace,
    Link,
    Redraw,
    Window,
    Picture,
    Signal,
    Access,
    Motion,
    Cycle,
    Scene = 83,
    Retained = 86,
    Momentum,
}

impl Frame {
    pub fn count(&mut self, code: usize) {
        if let Some(tally) = self.totals.as_mut().and_then(|totals| totals.get_mut(code)) {
            *tally = tally.saturating_add(1);
        }
    }
}

pub fn count(work: Work) {
    FRAME.with_borrow_mut(|frame| frame.count(work as usize));
}

pub fn source(reason: u32) {
    if (30..128).contains(&reason) {
        FRAME.with_borrow_mut(|frame| frame.count(reason as usize));
    }
}

pub fn moving(kind: Work) {
    #[cfg(not(test))]
    let enabled = {
        static COUNTS: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("LOOM_GPUI_FRAME_COUNTS").is_some_and(|v| v == "1"));
        *COUNTS || cfg!(target_os = "android") && system::is_open()
    };
    #[cfg(test)]
    let enabled = system::is_open();
    if enabled {
        #[cfg(target_os = "android")]
        gpui_platform::observe_frames(Some(source));
        FRAME.with_borrow_mut(|frame| {
            frame.totals = Some(Box::new([0; 128]));
            frame.count(kind as usize);
        });
    }
}

pub fn rested() {
    if let Some(totals) = FRAME.with_borrow_mut(|frame| frame.totals.take()) {
        #[cfg(target_os = "android")]
        gpui_platform::observe_frames(None);
        let pairs: Vec<_> = totals.iter().enumerate().filter(|(_, count)| **count > 0).collect();
        eprintln!("{pairs:?}");
    }
}

#[cfg(test)]
pub fn total(work: Work) -> u32 {
    FRAME.with_borrow(|frame| frame.totals.as_ref().unwrap()[work as usize])
}

pub fn asked(why: Why) {
    FRAME.with_borrow_mut(|frame| frame.count(why as usize));
    note(|frame| if !frame.why.contains(&why) { frame.why.push(why) });
}

pub fn forget() {
    rested();
    FRAME.take();
}

pub fn staged(items: usize, replayed: usize, placed: usize) {
    count(Work::Scene);
    note(|frame| {
        frame.recorded += items.saturating_sub(replayed + placed);
        frame.replayed += replayed;
        frame.placed += placed;
    });
}

pub fn shown(time: f64, painted: Option<usize>) {
    laid_out();
    let Frame { why, measured, arranged, recorded, replayed, placed, totals } = FRAME.take();
    if totals.is_some() {
        FRAME.with_borrow_mut(|frame| {
            frame.totals = totals;
            if painted.is_some() { frame.count(Work::Presented as usize); }
        });
    }
    if system::is_open() {
        let end = painted.map_or("unchanged".into(), |painted| format!("painted={painted}"));
        system::write(&format!("Loom window={} time={time:.3} why={why:?} measured={measured} arranged={arranged} recorded={recorded} replayed={replayed} placed={placed} {end}", panes::current()));
    }
}

#[cfg(all(target_os = "android", not(test)))]
mod system {
    use gpui_platform::trace::{Section, is_trace_enabled};

    pub fn is_open() -> bool {
        is_trace_enabled()
    }

    pub fn write(line: &str) {
        drop(Section::new(line));
    }
}

#[cfg(not(any(target_os = "android", test)))]
mod system {
    use std::sync::LazyLock;

    static WRITES: LazyLock<bool> = LazyLock::new(|| std::env::var_os("LOOM_GPUI_FRAME_LOG").is_some_and(|value| value == "1"));

    pub fn is_open() -> bool {
        *WRITES
    }

    pub fn write(line: &str) {
        eprintln!("{line}");
    }
}

#[cfg(test)]
pub mod system {
    use std::cell::{Cell, RefCell};

    thread_local! {
        static WRITES: Cell<bool> = const { Cell::new(false) };
        static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    pub fn open(writes: bool) {
        WRITES.set(writes);
        loom_render::take_layout_work();
        LINES.take();
    }

    pub fn is_open() -> bool {
        WRITES.get()
    }

    pub fn write(line: &str) {
        LINES.with_borrow_mut(|lines| lines.push(line.split_once(" why=").unwrap().1.into()));
    }

    pub fn lines() -> Vec<String> {
        LINES.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lift_marks_only_the_first_frame_that_moved() {
        system::open(false);
        lift();
        motion(|| panic!());
        assert!(system::lines().is_empty());
        system::open(true);
        lift();
        motion(|| false);
        assert_eq!(system::lines(), ["Lift"]);
        motion(|| true);
        motion(|| panic!());
        let lines = system::lines();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("FirstMovingFrame lift_ms="));
        system::open(false);
    }
}
