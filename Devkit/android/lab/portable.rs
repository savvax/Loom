use super::{SWIFT, measure};
use std::{cell::Cell, fs, path::Path};
type Frame = extern "C" fn(f32, f32, f32, f64);
type Scroll = extern "C" fn(f32, f32, f32, f32) -> bool;

thread_local! {
    static LOADING: Cell<bool> = const { Cell::new(false) };
    static FRAME: Cell<Option<Frame>> = const { Cell::new(None) };
    static SCROLL: Cell<Option<Scroll>> = const { Cell::new(None) };
    static X: Cell<f32> = const { Cell::new(0.) };
}

pub fn register(frame: Frame, scroll: Option<Scroll>) -> bool {
    if !LOADING.get() {
        return false;
    }
    FRAME.set(Some(frame));
    SCROLL.set(scroll);
    true
}

pub fn open(document: &[u8], dark: bool) -> anyhow::Result<()> {
    let files = gpui_platform::app()
        .internal_data_path()
        .ok_or_else(|| anyhow::anyhow!("missing files directory"))?;
    std::env::set_current_dir(files)?;
    fs::write("page.loomb", document)?;
    if dark {
        fs::write("dark", [])?;
    } else if Path::new("dark").is_file() {
        fs::remove_file("dark")?;
    }
    loom_bridge::LAB_LAYOUT.set(Some(|enter| {
        super::METER.with_borrow_mut(|meter| {
            if enter {
                meter.enter(super::LAYOUT);
            } else {
                meter.leave();
            }
        });
    }));
    FRAME.take();
    SCROLL.take();
    LOADING.set(true);
    let result = crate::program::start();
    LOADING.set(false);
    super::install();
    result?;
    anyhow::ensure!(
        FRAME.get().is_some() && SCROLL.get().is_some(),
        "missing Swift callbacks"
    );
    Ok(())
}

pub fn show(width: f32, height: f32, scale: f32, now: f64, x: f32) {
    let _swift = measure(SWIFT);
    X.set(x);
    FRAME.get().unwrap()(width, height, scale, now);
    X.set(0.);
}

pub fn offset() -> f32 {
    X.get()
}

pub fn scroll(x: f32, y: f32, dy: f32) -> bool {
    let _swift = measure(SWIFT);
    SCROLL.get().unwrap()(x, y, 0., dy)
}
