set -euo pipefail
cd "$(dirname "$0")"
export ANDROID_HOME=${ANDROID_HOME:-$HOME/Library/Android/sdk}
export ANDROID_NDK_HOME=${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/28.2.13676358}
export JAVA_HOME=${JAVA_HOME:-$HOME/Library/Java/jdk21/Contents/Home}
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.100.0}
export PATH="$JAVA_HOME/bin:$HOME/.cargo/bin:$ANDROID_HOME/build-tools/36.0.0:$PATH"
ndk="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64"
target=aarch64-linux-android
export CC_aarch64_linux_android="$ndk/bin/${target}28-clang"
export CXX_aarch64_linux_android="$ndk/bin/${target}28-clang++"
export AR_aarch64_linux_android="$ndk/bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
export CARGO_PROFILE_RELEASE_INCREMENTAL=true
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-8}
out="${LAB_OUT:-${LANE_DIR:?set LANE_DIR or LAB_OUT}/phone-lab}"
mkdir -p "$out"
out=$(cd "$out" && pwd)
export CARGO_TARGET_DIR="$out/target"
jar="$ANDROID_HOME/platforms/android-36/android.jar"
export LAB_SRC=$PWD
test -x "$CC_aarch64_linux_android" || { echo "Check Android SDK and NDK" >&2; exit 1; }
python3 -B prepare.py "$out"
args=(--release --target "$target" --manifest-path "$out/Devkit/android/host/Cargo.toml")
if [[ "${LAB_SWIFT:-0}" == 1 ]]; then args+=(--features portable); fi
cargo build "${args[@]}"
lib="$out/lib/arm64-v8a"
rm -rf "$lib"
mkdir -p "$lib"
"$ndk/bin/llvm-strip" --strip-unneeded -o "$lib/libloomhost.so" "$CARGO_TARGET_DIR/$target/release/libloomhost.so"
cp "$ndk/sysroot/usr/lib/$target/libc++_shared.so" "$lib/"
if [[ "${LAB_SWIFT:-0}" == 1 ]]; then
    source swift.sh
fi
rm -rf "$out/classes" "$out/dex"
mkdir -p "$out/classes" "$out/dex"
javac --release 11 -classpath "$jar" -d "$out/classes" ../java/org/telegram/loom/android/Loom{,Host}Activity.java LabActivity.java
d8 --min-api 28 --lib "$jar" --output "$out/dex" "$out"/classes/org/telegram/loom/*/*.class
aapt2 compile --dir ../res -o "$out/resources.zip"
aapt2 link "$out/resources.zip" -I "$jar" --manifest AndroidManifest.xml -o "$out/base.apk"
cd "$out"
cp dex/classes.dex .
zip -q -0 base.apk classes.dex lib/arm64-v8a/*.so
zipalign -f -P 16 4 base.apk aligned.apk
if [[ ! -f debug.jks ]]; then
    keytool -genkeypair -keystore debug.jks -storepass android -keypass android -alias androiddebugkey -keyalg RSA -validity 3650 -dname 'CN=Android Debug'
fi
apksigner sign --ks debug.jks --ks-pass pass:android --out lab.apk aligned.apk
apksigner verify lab.apk
aapt2 dump permissions lab.apk
echo "$out/lab.apk"
