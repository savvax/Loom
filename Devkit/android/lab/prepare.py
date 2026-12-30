from pathlib import Path
import json
import os
import shutil
import subprocess
import sys
import re
from probe import instrument

lab = Path(__file__).resolve().parent
android = lab.parent
out = Path(sys.argv[1])
work = out / "Devkit" / "android"


def write(file, data):
    file.parent.mkdir(parents=True, exist_ok=True)
    if not file.exists() or file.read_text() != data:
        file.write_text(data)


def replace(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"Expected one {old!r}, got {text.count(old)}")
    return text.replace(old, new)


def link(file, target):
    if not file.is_symlink() or file.readlink() != target:
        file.unlink(missing_ok=True)
        file.symlink_to(target)


def timed_bridge():
    src = android.parents[1] / "rust/bridge"
    dest = work / "bridge"
    for crate in ["motion", "runtime", "tools"]:
        link(work / crate, src.parent / crate)
    link(work.parent / "Tests", src.parents[1] / "Tests")
    (dest / "src").mkdir(parents=True, exist_ok=True)
    link(dest / "tests", src / "tests")
    link(dest / "include", src / "include")
    write(dest / "Cargo.toml", (src / "Cargo.toml").read_text().replace('path = "../', 'path = "../../../rust/'))
    for path in (src / "src").iterdir():
        generated = dest / "src" / path.name
        if path.name == "lib.rs":
            write(generated, path.read_text() + """
thread_local! {
    pub static LAB_LAYOUT: std::cell::Cell<Option<fn(bool)>> = const { std::cell::Cell::new(None) };
}
""")
        elif path.name == "page.rs":
            write(generated, replace(path.read_text(), '    live.page\n        .step(events, scrolls, surface, &mut live.metrics)', """
    let timing = crate::LAB_LAYOUT.get();
    if let Some(layout) = timing { layout(true); }
    let step = live.page.step(events, scrolls, surface, &mut live.metrics);
    if let Some(layout) = timing { layout(false); }
    step"""))
        else:
            link(generated, path)


metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", "aarch64-linux-android"
], cwd=android))
renderer = next(Path(p["manifest_path"]).parent for p in metadata["packages"] if p["name"] == "gpui_renderer_wgpu")
crates = instrument(renderer, out, write, replace)
work.mkdir(parents=True, exist_ok=True)
link(work.parent / "gpui", android.parent / "gpui")
link(work.parent / "media", android.parent / "media")
link(work / "src", android / "src")
link(out / "rust", android.parents[1] / "rust")
write(work / "Cargo.toml", '[workspace]\nmembers = ["host", "platform"]\nresolver = "3"\n')
lock = work / "Cargo.lock"
if not lock.exists() or (android / "Cargo.lock").stat().st_mtime_ns > lock.stat().st_mtime_ns:
    shutil.copyfile(android / "Cargo.lock", lock)
for crate in ["host", "platform"]:
    src = android / crate
    for path in (src / "src").glob("*.rs"):
        text = path.read_text()
        if path.name == "program.rs":
            text = replace(text, ".and_then(|()| prepare())\n        .and_then(|()| start())",
                           ".and_then(|()| crate::desktop::run_lab())")
            if os.environ.get("LAB_SWIFT") == "1":
                text = replace(text, 'c"libTelegram.so"', 'c"libLoomLab.so"')
                text = replace(text, 'c"telegram_android_main"', 'c"loom_android_start"')
                text = replace(text, 'fn start()', 'pub(crate) fn start()')
                text = replace(text, 'extern "C" fn()>(entry)', 'extern "C" fn() -> bool>(entry)')
                text = replace(text, '    entry();', '    anyhow::ensure!(entry(), "Swift screen failed");')
        if path.name == "lib.rs" and crate == "platform":
            text += '\npub fn lab_dark() -> bool { activity::loom_android_dark() }\npub fn lab_environment() -> Option<String> { activity::text(jni::jni_str!("labEnvironment")) }\n'
            text += 'pub fn lab_memory() -> Option<String> { activity::text(jni::jni_str!("labMemory")) }\n'
            text += 'pub use pacing::lab_vsync_age;\n'
            text += 'pub use window::lab_renderer;\n'
        if path.name == "window.rs" and crate == "platform":
            text = replace(text, "Ok(Self { inner: Rc::new(inner), display })",
                           "let inner = Rc::new(inner); LAB_WINDOW.replace(Rc::downgrade(&inner)); Ok(Self { inner, display })")
            text += """
thread_local! {
    static LAB_WINDOW: RefCell<std::rc::Weak<WindowInner>> = const { RefCell::new(std::rc::Weak::new()) };
}

pub fn lab_renderer() -> Option<Vec<(&'static str, u64)>> {
    let window = LAB_WINDOW.with_borrow(std::rc::Weak::upgrade)?;
    gpui_renderer_wgpu::lab::memory(&window.state.try_borrow().ok()?.renderer)
}
"""
        if path.name == "pacing.rs" and crate == "platform":
            text = replace(text, "self.shown = Some(refresh);",
                           "AGE.set(self.refresh(now).map(|at| now.saturating_duration_since(at))); self.shown = Some(refresh);")
            text += """
thread_local! {
    static AGE: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}
pub fn lab_vsync_age() -> Option<Duration> { AGE.get() }
"""
        if path.name == "activity.rs":
            text = replace(text, "fn text(name:", "pub(crate) fn text(name:")
        write(work / crate / "src" / path.name, text)
    manifest = (src / "Cargo.toml").read_text()
    manifest = re.sub(r"(?m)^(gpui|gpui_renderer_wgpu) = .+$", lambda m: f'{m[1]} = {{ path = "{crates / m[1]}", default-features = false }}', manifest)
    if crate == "host":
        manifest = replace(manifest, 'rustix = { version = "1", features = ["fs"] }', 'rustix = { version = "1", features = ["fs", "time"] }')
        if os.environ.get("LAB_SWIFT") == "1":
            timed_bridge()
            manifest = replace(manifest, 'path = "../../../rust/bridge"', 'path = "../bridge"')
        manifest += f"""
[dependencies.gpui_bench_metrics]
path = "{crates}/bench_metrics"

[dependencies.gpui_renderer_wgpu]
path = "{crates}/gpui_renderer_wgpu"

[dependencies.loom-animation-clock]
path = "../../../rust/animation-clock"

[dependencies.serde_json]
version = "1"

[build-dependencies]
loom-compiler = {{ path = "../../../rust/compiler" }}
"""
        manifest = replace(manifest, 'desktop = []', 'desktop = ["gpui/frame-stages"]\nportable = []')
    write(work / crate / "Cargo.toml", manifest)
link(work / "host/link.rs", android / "host/link.rs")
builder = (android / "host/build.rs").read_text()
builder = replace(builder, "fn main() -> io::Result<()> {", "fn shared() -> io::Result<()> {")
write(work / "host/build.rs", builder + (lab / "compile.rs").read_text())
