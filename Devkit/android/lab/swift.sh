export PATH="$HOME/Library/Developer/Toolchains/swift-6.4.4-RELEASE.xctoolchain/usr/bin:$PATH"
s="$out/swift"
bundle=swift-6.4.4-RELEASE_android.artifactbundle
mkdir -p "$s/sdks"
if [[ ! -d "$s/sdks/$bundle" ]]; then
    cp -cR "$HOME/Library/org.swift.swiftpm/swift-sdks/$bundle" "$s/sdks/"
    bash "$s/sdks/$bundle/swift-android/scripts/setup-android-sdk.sh"
fi
export LOOM_PORTABLE=1 LOOM_HOST_CAPTURE=0 LOOM_ANDROID_HOST="$lib" LOOM_RUST_LIBRARY="$s/host/debug"
root=$(cd ../../.. && pwd)
CARGO_TARGET_DIR="$s/host" cargo build --manifest-path "$root/rust/bridge/Cargo.toml" --lib --locked
project="$s/Loom"
mkdir -p "$project/Lab"
for dir in Sources Devkit Plugins rust Tests Benchmarks; do
    ln -sfn "$root/$dir" "$project/$dir"
done
ln -sfn "$root/Devkit/desktop/Sources/LoomDesktop/Android.swift" "$project/Lab/Android.swift"
cp "$root/Package.swift" "$s/manifest"
cat >> "$s/manifest" <<'SWIFT'

let graphics = package.targets.first { $0.name == "Loom3D" }!
graphics.swiftSettings = (graphics.swiftSettings ?? []) + [.unsafeFlags(["-Xfrontend", "-import-module", "-Xfrontend", "Android"], .when(platforms: [.android]))]
package.products.append(.library(name: "LoomLab", type: .dynamic, targets: ["LoomLab"]))
package.targets.append(.target(name: "LoomLab", dependencies: ["LoomCore", "LoomRenderer", "CLoomHost"], path: "Lab", swiftSettings: [.define("LOOM_PHONE_LAB")], linkerSettings: [.unsafeFlags(["-L", Context.environment["LOOM_ANDROID_HOST"]!, "-lloomhost", "-Xlinker", "-z", "-Xlinker", "defs"])]))
SWIFT
if ! cmp -s "$s/manifest" "$project/Package.swift"; then mv "$s/manifest" "$project/Package.swift"; fi
product="$s/trial/aarch64-unknown-linux-android28/release/libLoomLab.so"
if [[ "$lib/libloomhost.so" -nt "$product" ]]; then rm -f "$product"; fi
swift build --package-path "$project" --build-system native --scratch-path "$s/trial" --disable-sandbox --swift-sdks-path "$s/sdks" --swift-sdk swift-6.4.4-RELEASE_android --triple aarch64-unknown-linux-android28 -c release --product LoomLab -j 6
sdk="$s/sdks/$bundle/swift-android/swift-resources/usr/lib/swift-aarch64/android"
"$ndk/bin/llvm-strip" --strip-unneeded -o "$lib/libLoomLab.so" "$product"
for name in BlocksRuntime dispatch Foundation FoundationEssentials FoundationInternationalization _FoundationICU swift{Android,Core,Dispatch,Observation,Synchronization,_Builtin_float,_Concurrency,_RegexParser,_StringProcessing,_math}; do
    cp "$sdk/lib$name.so" "$lib/"
done
