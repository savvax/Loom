set -euo pipefail
cd "$(dirname "$0")"
export LAB_SRC=$PWD RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.100.0}
out="${LANE_DIR:?}/lab-headless"
root="$out/Devkit/gpui"
mkdir -p "$root"
if [[ -n "${LAB_SHOTS:-}" ]]; then mkdir -p "$LAB_SHOTS"; fi
ln -sfn "$PWD/../../gpui/fonts" "$root/fonts"
ln -sfn "$PWD/../../gpui/symbols" "$root/symbols"
ln -sfn "$PWD/../../../rust" "$out/rust"
ln -sfn "$PWD/../../media" "$out/Devkit/media"
for part in src Cargo.toml Cargo.lock windows_shell wayland_window; do
    rm -rf "$root/$part"
    cp -R "../../gpui/$part" "$root/"
done
sed -i '' '/^\[features\]$/a\
portable = []
' "$root/Cargo.toml"
cat >> "$root/Cargo.toml" <<'TOML'

[build-dependencies]
loom-compiler = { path = "../../rust/compiler" }
TOML
cat > "$root/build.rs" <<'RS'
use std::{env,fs,io,path::Path};
fn shared() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    let original = Path::new(&env::var_os("LAB_SRC").unwrap()).join("../../gpui/src/desktop");
    for part in ["mod.rs", "stage.rs", "window/contact/flight.rs"] {
        println!("cargo:rerun-if-changed={}", original.join(part).display());
        fs::copy(original.join(part), Path::new("src/desktop").join(part))?;
    }
    Ok(())
}
RS
sed 's|install(&lab, &out, &out.join("shared/desktop"))|install(\&lab, \&out, Path::new("src/desktop"))|' compile.rs >> "$root/build.rs"
echo "include!(\"$LAB_SRC/headless.rs\");" >> "$root/src/desktop/window/step_tests.rs"
sed -i '' 's/open_headless_window(size(px(120.), px(90.))/open_headless_window(size(px(360.), px(800.))/' "$root/src/desktop/window/step_tests.rs"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$out/target}
cargo test --manifest-path "$root/Cargo.toml" --features capture --lib phone_lab -- --nocapture
