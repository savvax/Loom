set -eu
unset CDPATH
cd "$(dirname "$0")"
if [ $# = 0 ]; then
    set -- --locked
fi
cargo build --release "$@"
library="${CARGO_TARGET_DIR:-target}/release/libloom_gpui.a"
bundle=target/LoomGPUI.bundle/Contents
binary="$bundle/MacOS/LoomGPUI"
dsym=target/LoomGPUI.bundle.dSYM
mkdir -p "$bundle/MacOS"
swiftc -O -emit-library -import-objc-header Bridge.h Bridge.swift "$library" \
    -Xlinker -dead_strip \
    -framework Metal -framework CoreVideo -framework CoreGraphics -framework QuartzCore -framework AppKit \
    -o "$binary"
rm -rf "$dsym"
dsymutil "$binary" -o "$dsym"
strip -x "$binary"
cp Info.plist "$bundle/"
codesign --force --sign - "$bundle/.."
