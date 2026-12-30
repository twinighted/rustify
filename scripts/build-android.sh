#!/usr/bin/env bash
# Builds the signed Rustify Mobile APK from scratch.
#
# Inputs come from the environment (see scripts/android-env.example.sh):
#   ANDROID_HOME        Android SDK (platforms/android-36, build-tools/36.0.0)
#   ANDROID_NDK_HOME    NDK r27 (or ANDROID_HOME/ndk/<version>)
#   RUSTIFY_ANDROID_OUT  output directory (default: build/android, outside git)
#
# Output: $RUSTIFY_ANDROID_OUT/Rustify-0.2.6-arm64.apk
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_ID="io.github.twinighted.rustifymobile"
VERSION_NAME="0.2.6"
VERSION_CODE="20600"
MIN_SDK="26"
TARGET_SDK="36"
BUILD_TOOLS_VERSION="${BUILD_TOOLS_VERSION:-36.0.0}"
NDK_VERSION="${NDK_VERSION:-27.2.12479018}"
OUT="${RUSTIFY_ANDROID_OUT:-$ROOT/build/android}"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"

log() { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[ -n "${ANDROID_HOME:-}" ] || die "ANDROID_HOME is not set"
SDK="$ANDROID_HOME"
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  if [ -d "$SDK/ndk/$NDK_VERSION" ]; then ANDROID_NDK_HOME="$SDK/ndk/$NDK_VERSION"; fi
fi
[ -n "${ANDROID_NDK_HOME:-}" ] && [ -d "$ANDROID_NDK_HOME" ] || die "Android NDK not found (set ANDROID_NDK_HOME)"
BUILD_TOOLS="$SDK/build-tools/$BUILD_TOOLS_VERSION"
[ -x "$BUILD_TOOLS/aapt2" ] || die "aapt2 not found in $BUILD_TOOLS"
ANDROID_JAR="$SDK/platforms/android-$TARGET_SDK/android.jar"
[ -f "$ANDROID_JAR" ] || die "android.jar for API $TARGET_SDK not found (sdkmanager platform android-$TARGET_SDK)"
[ -f "$ROOT/android/rustify-mobile.keystore" ] || die "keystore android/rustify-mobile.keystore is missing"

TOOLCHAIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
[ -d "$TOOLCHAIN" ] || TOOLCHAIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/bin"
[ -d "$TOOLCHAIN" ] || die "NDK toolchain not found under $ANDROID_NDK_HOME"

export CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android$MIN_SDK-clang"
export CXX_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android$MIN_SDK-clang++"
export AR_aarch64_linux_android="$TOOLCHAIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export RUSTFLAGS="${RUSTIFY_ANDROID_RUSTFLAGS:--C target-cpu=cortex-a78 -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384 -C link-arg=-Wl,--build-id=sha1}"
export CARGO_TARGET_DIR="$TARGET"

rm -rf "$OUT"
mkdir -p "$OUT/res" "$OUT/gen" "$OUT/rclasses" "$OUT/dex" "$OUT/apk/lib/arm64-v8a" "$OUT/dist"

log "0/7 Checking bundled assets"
MASK="$ROOT/assets/android/splash_waves.r8"
[ -f "$MASK" ] || die "missing splash mask asset: assets/android/splash_waves.r8"
[ "$(wc -c < "$MASK" | tr -d ' ')" = "262144" ] || die "splash mask must be 512 x 512 bytes (262144)"
[ -f "$ROOT/assets/fonts/FredokaOne-Regular.ttf" ] || die "missing Fredoka One font asset"

log "1/7 Rust engine (aarch64-linux-android, release)"
cd "$ROOT"
cargo rustc --release --lib -p rustify --target aarch64-linux-android -- --emit=link
SO="$TARGET/aarch64-linux-android/release/librustify.so"
[ -f "$SO" ] || die "librustify.so was not produced"

log "2/7 Native exports and 16 KB alignment of the library"
for sym in \
  android_main \
  Java_io_github_twinighted_rustifymobile_Native_insets \
  Java_io_github_twinighted_rustifymobile_Native_foreground \
  Java_io_github_twinighted_rustifymobile_Native_back \
  Java_io_github_twinighted_rustifymobile_Native_uri \
  Java_io_github_twinighted_rustifymobile_Native_hostAgeMs \
  Java_io_github_twinighted_rustifymobile_Native_destroyed \
  Java_io_github_twinighted_rustifymobile_Native_mediaAction \
  Java_io_github_twinighted_rustifymobile_Native_mediaSeek; do
  "$TOOLCHAIN/llvm-nm" -D --defined-only "$SO" | grep -q " $sym\$" || die "missing native export: $sym"
done
if "$TOOLCHAIN/llvm-readelf" -l "$SO" | awk '/LOAD/{print $NF}' | grep -vq '0x4000'; then
  die "librustify.so is not 16 KB page aligned"
fi
cp "$SO" "$OUT/apk/lib/arm64-v8a/librustify.so"
"$TOOLCHAIN/llvm-strip" --strip-unneeded "$OUT/apk/lib/arm64-v8a/librustify.so"

log "3/7 Resources (aapt2)"
"$BUILD_TOOLS/aapt2" compile --dir "$ROOT/android/res" -o "$OUT/res/resources.zip"
"$BUILD_TOOLS/aapt2" link \
  -I "$ANDROID_JAR" \
  --manifest "$ROOT/android/AndroidManifest.xml" \
  -o "$OUT/base-unsigned.apk" \
  --java "$OUT/gen" \
  --min-sdk-version "$MIN_SDK" \
  --target-sdk-version "$TARGET_SDK" \
  --version-code "$VERSION_CODE" \
  --version-name "$VERSION_NAME" \
  --auto-add-overlay \
  "$OUT/res/resources.zip"

log "4/7 Kotlin sources (kotlinc 2.0+) and R"
KOTLIN_HOME="${KOTLIN_HOME:-}"
KOTLINC="${KOTLIN_HOME:+$KOTLIN_HOME/bin/kotlinc}"
if [ -z "$KOTLINC" ] && command -v kotlinc >/dev/null 2>&1; then
  KOTLINC="$(command -v kotlinc)"
  KOTLIN_HOME="$(cd "$(dirname "$KOTLINC")/.." && pwd)"
fi
[ -n "$KOTLINC" ] && [ -x "$KOTLINC" ] || die "Kotlin compiler not found (set KOTLIN_HOME or put kotlinc on PATH)"
KOTLIN_STDLIB="$KOTLIN_HOME/lib/kotlin-stdlib.jar"
[ -f "$KOTLIN_STDLIB" ] || die "kotlin-stdlib.jar not found under $KOTLIN_HOME/lib"
"$KOTLINC" -version 2>&1 | head -1
JAVAC="${JAVA_HOME:+$JAVA_HOME/bin/javac}"
[ -n "$JAVAC" ] && [ -x "$JAVAC" ] || JAVAC="$(command -v javac || true)"
JAR="${JAVA_HOME:+$JAVA_HOME/bin/jar}"
[ -n "$JAR" ] && [ -x "$JAR" ] || JAR="$(command -v jar || true)"
[ -x "$JAVAC" ] || die "javac not found (set JAVA_HOME to a JDK 17)"
[ -x "$JAR" ] || die "jar not found (set JAVA_HOME to a JDK 17)"
mapfile -t R_SOURCES < <(find "$OUT/gen" -name '*.java' | sort)
[ "${#R_SOURCES[@]}" -gt 0 ] || die "aapt2 generated no R.java"
"$JAVAC" -source 8 -target 8 -nowarn -Xlint:-options \
  -classpath "$ANDROID_JAR" -d "$OUT/rclasses" "${R_SOURCES[@]}"
"$JAR" cf "$OUT/r.jar" -C "$OUT/rclasses" .
mapfile -t KOTLIN_SOURCES < <(find "$ROOT/android/src" -name '*.kt' | sort)
[ "${#KOTLIN_SOURCES[@]}" -gt 0 ] || die "no Kotlin sources found under android/src"
"$KOTLINC" -jvm-target 1.8 -nowarn -classpath "$ANDROID_JAR:$OUT/r.jar" \
  -d "$OUT/classes.jar" "${KOTLIN_SOURCES[@]}"
[ -f "$OUT/classes.jar" ] || die "kotlinc produced no classes.jar"

log "5/7 DEX (d8)"
"$BUILD_TOOLS/d8" --release --min-api "$MIN_SDK" --lib "$ANDROID_JAR" --output "$OUT/dex" \
  "$OUT/classes.jar" "$OUT/r.jar" "$KOTLIN_STDLIB"
[ -f "$OUT/dex/classes.dex" ] || die "d8 produced no classes.dex"

log "6/7 Package, align and sign"
cp "$OUT/base-unsigned.apk" "$OUT/unsigned.apk"
(cd "$OUT/dex" && zip -q -j "$OUT/unsigned.apk" classes.dex)
(cd "$OUT/apk" && zip -q -0 -r "$OUT/unsigned.apk" lib)
"$BUILD_TOOLS/zipalign" -f -P 16 4 "$OUT/unsigned.apk" "$OUT/aligned.apk"
"$BUILD_TOOLS/apksigner" sign \
  --ks "$ROOT/android/rustify-mobile.keystore" \
  --ks-key-alias rustify-mobile \
  --ks-pass pass:rustify-mobile \
  --key-pass pass:rustify-mobile \
  --min-sdk-version "$MIN_SDK" \
  --out "$OUT/dist/Rustify-$VERSION_NAME-arm64.apk" \
  "$OUT/aligned.apk"
"$BUILD_TOOLS/apksigner" verify --verbose --print-certs "$OUT/dist/Rustify-$VERSION_NAME-arm64.apk" > "$OUT/dist/verify.txt"

log "7/7 Verify"
"$BUILD_TOOLS/aapt2" dump badging "$OUT/dist/Rustify-$VERSION_NAME-arm64.apk" | grep -E "^(package|sdkVersion|targetSdkVersion|native-code|application-label|launchable-activity)" || true
APK="$OUT/dist/Rustify-$VERSION_NAME-arm64.apk"
SIZE=$(stat -c '%s' "$APK" 2>/dev/null || stat -f '%z' "$APK")
SHA=$(sha256sum "$APK" | cut -d' ' -f1)
log "APK: $APK"
log "Size: $((SIZE / 1024 / 1024)).$(( (SIZE / 1024 % 1024) * 100 / 1024 )) MiB ($SIZE bytes)"
log "SHA-256: $SHA"
