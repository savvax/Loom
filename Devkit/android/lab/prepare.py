from pathlib import Path
import json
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
        if path.name == "lib.rs" and crate == "platform":
            text += '\npub fn lab_dark() -> bool { activity::loom_android_dark() }\npub fn lab_environment() -> Option<String> { activity::text(jni::jni_str!("labEnvironment")) }\n'
        if path.name == "activity.rs":
            text = replace(text, "fn text(name:", "pub(crate) fn text(name:")
        write(work / crate / "src" / path.name, text)
    manifest = (src / "Cargo.toml").read_text()
    manifest = re.sub(r"(?m)^(gpui|gpui_renderer_wgpu) = .+$", lambda m: f'{m[1]} = {{ path = "{crates / m[1]}", default-features = false }}', manifest)
    if crate == "host":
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
        manifest = replace(manifest, 'desktop = []', 'desktop = ["gpui/frame-stages"]')
    write(work / crate / "Cargo.toml", manifest)
builder = (android / "host/build.rs").read_text()
builder = replace(builder, "fn main() -> io::Result<()> {", "fn shared() -> io::Result<()> {")
write(work / "host/build.rs", builder + (lab / "compile.rs").read_text())
