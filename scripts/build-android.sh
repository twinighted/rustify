#!/usr/bin/env bash
# Builds the arm64-v8a Android APK of Rustify Mobile.
#
# Needs: Rust with the aarch64-linux-android target, a JDK (17+), the Kotlin
# compiler (2.0 or newer via KOTLIN_HOME or kotlinc on PATH), the Android SDK
# (platform android-34 and build-tools 35) and the Android NDK (r27 or newer).
# Environment: ANDROID_HOME (or ANDROID_SDK_ROOT), ANDROID_NDK_HOME (or NDK_HOME),
# KOTLIN_HOME (optional when kotlinc is on PATH).
# The APK is written to dist/android/.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [ -z "$SDK" ] || [ ! -d "$SDK" ]; then
    echo "error: set ANDROID_HOME to the Android SDK" >&2
    exit 1
fi
NDK="${ANDROID_NDK_HOME:-${NDK_HOME:-}}"
if [ -z "$NDK" ] || [ ! -d "$NDK" ]; then
    NDK="$(find "$SDK/ndk" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | sort -V | tail -1 || true)"
fi
if [ -z "$NDK" ] || [ ! -d "$NDK" ]; then
    echo "error: Android NDK not found (set ANDROID_NDK_HOME)" >&2
    exit 1
fi
JDK_BIN="${JAVA_HOME:+$JAVA_HOME/bin/}"
HOST_TAG=linux-x86_64
if [ ! -d "$NDK/toolchains/llvm/prebuilt/$HOST_TAG" ]; then
    HOST_TAG=darwin-x86_64
fi
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/$HOST_TAG"
API=26
TARGET=aarch64-linux-android

export CC_aarch64_linux_android="$TOOLCHAIN/bin/${TARGET}${API}-clang"
export CXX_aarch64_linux_android="$TOOLCHAIN/bin/${TARGET}${API}-clang++"
export AR_aarch64_linux_android="$TOOLCHAIN/bin/llvm-ar"
export RANLIB_aarch64_linux_android="$TOOLCHAIN/bin/llvm-ranlib"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/bin/${TARGET}${API}-clang"
# Tuned for the Poco X8 (Snapdragon 6s Gen 4): Cortex-A78 big cores at 2.4 GHz and
# Cortex-A55 little cores, both ARMv8.2 with NEON, LSE atomics, dot product, FP16 and RCPC.
# Cortex-A78 adds SSBS and SPE, which the A55 cores lack, so both are turned off: the
# code runs on either cluster. 16 KiB page alignment for newer phones; harmless on 4 KiB.
export RUSTFLAGS="${RUSTFLAGS:-} -C target-cpu=cortex-a78 -C target-feature=-ssbs,-spe -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--icf=safe"

BT="$(find "$SDK/build-tools" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | sort -V | tail -1)"
ANDROID_JAR="$(find "$SDK/platforms" -maxdepth 2 -name android.jar 2>/dev/null | sort -V | tail -1)"
if [ -z "$BT" ] || [ -z "$ANDROID_JAR" ]; then
    echo "error: Android build-tools and a platform are needed in the SDK" >&2
    exit 1
fi
AAPT2="$BT/aapt2"
D8="$BT/d8"
ZIPALIGN="$BT/zipalign"
APKSIGNER="$BT/apksigner"
for tool in "$AAPT2" "$D8" "$ZIPALIGN" "$APKSIGNER"; do
    [ -x "$tool" ] || { echo "error: missing $tool" >&2; exit 1; }
done

KOTLIN_HOME="${KOTLIN_HOME:-}"
KOTLINC="${KOTLIN_HOME:+$KOTLIN_HOME/bin/kotlinc}"
if [ -z "$KOTLINC" ] && command -v kotlinc >/dev/null 2>&1; then
    KOTLINC="$(command -v kotlinc)"
    KOTLIN_HOME="$(cd "$(dirname "$KOTLINC")/.." && pwd)"
fi
if [ -z "$KOTLINC" ] || [ ! -x "$KOTLINC" ]; then
    echo "error: Kotlin compiler not found (set KOTLIN_HOME or put kotlinc on PATH)" >&2
    exit 1
fi
KOTLIN_STDLIB="$KOTLIN_HOME/lib/kotlin-stdlib.jar"
if [ ! -f "$KOTLIN_STDLIB" ]; then
    echo "error: $KOTLIN_STDLIB is missing (check KOTLIN_HOME)" >&2
    exit 1
fi

VERSION="$(grep '^version = "' Cargo.toml | head -1 | cut -d'"' -f2)"
# Same scale as the first manifests: 0.2.3 was 20300, so 0.2.5 is 20500.
VCODE="$(echo "$VERSION" | awk -F. '{printf "%d", $1 * 1000000 + $2 * 10000 + $3 * 100}')"
NAME="Rustify-Mobile-${VERSION}-arm64"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
OUT="$ROOT/build/android"
DIST="$ROOT/dist/android"

echo "==> Building librustify.so for $TARGET (release)"
cargo build --locked --release -p rustify --lib --target "$TARGET"
SO="$TARGET_DIR/$TARGET/release/librustify.so"
if [ ! -f "$SO" ]; then
    echo "error: $SO was not built" >&2
    exit 1
fi

echo "==> Packaging $NAME.apk"
rm -rf "$OUT"
mkdir -p "$OUT/dex" "$DIST"
"$AAPT2" compile --dir android/res -o "$OUT/res.zip"
# The version flags of aapt2 only fill in a manifest that has none: write this build's into a copy.
sed -e "s/android:versionCode=\"[^\"]*\"/android:versionCode=\"$VCODE\"/" \
    -e "s/android:versionName=\"[^\"]*\"/android:versionName=\"$VERSION\"/" \
    android/AndroidManifest.xml > "$OUT/AndroidManifest.xml"
"$AAPT2" link \
    -o "$OUT/base.apk" \
    -I "$ANDROID_JAR" \
    --manifest "$OUT/AndroidManifest.xml" \
    -R "$OUT/res.zip" \
    --java "$OUT/gen" \
    --auto-add-overlay \
    --min-sdk-version 26 \
    --target-sdk-version 36 \
    --version-code "$VCODE" \
    --version-name "$VERSION"

mkdir -p "$OUT/rclasses"
"${JDK_BIN}javac" -source 8 -target 8 -nowarn -classpath "$ANDROID_JAR" -d "$OUT/rclasses" \
    "$OUT/gen/io/github/twinighted/rustifymobile/R.java"
"${JDK_BIN}jar" cf "$OUT/r.jar" -C "$OUT/rclasses" .

KOTLIN_SRC=()
while IFS= read -r file; do
    KOTLIN_SRC+=("$file")
done < <(find android/java -name '*.kt' | sort)
if [ "${#KOTLIN_SRC[@]}" -eq 0 ]; then
    echo "error: no Kotlin sources found under android/java" >&2
    exit 1
fi
"$KOTLINC" -jvm-target 1.8 -nowarn -classpath "$ANDROID_JAR:$OUT/r.jar" -d "$OUT/classes.jar" "${KOTLIN_SRC[@]}"
"$D8" --lib "$ANDROID_JAR" --min-api 26 --output "$OUT/dex" \
    "$OUT/classes.jar" "$OUT/r.jar" "$KOTLIN_STDLIB"
(cd "$OUT/dex" && zip -q -j "$OUT/base.apk" classes.dex)

mkdir -p "$OUT/lib/arm64-v8a"
cp "$SO" "$OUT/lib/arm64-v8a/librustify.so"
STRIP="$TOOLCHAIN/bin/llvm-strip"
[ -x "$STRIP" ] && "$STRIP" --strip-unneeded "$OUT/lib/arm64-v8a/librustify.so"
(cd "$OUT" && zip -q -0 -r "$OUT/base.apk" lib)

if "$ZIPALIGN" 2>&1 | grep -q -- '-P '; then
    # Page-align the native library for 16 KiB page phones.
    "$ZIPALIGN" -f -P 16 4 "$OUT/base.apk" "$OUT/aligned.apk"
else
    "$ZIPALIGN" -f -p 4 "$OUT/base.apk" "$OUT/aligned.apk"
fi
"${JDK_BIN}keytool" -list -keystore android/rustify-mobile.keystore -storepass rustify-mobile >/dev/null 2>&1 || {
    echo "error: android/rustify-mobile.keystore is missing or unreadable" >&2
    exit 1
}
"$APKSIGNER" sign \
    --ks android/rustify-mobile.keystore \
    --ks-key-alias rustify-mobile \
    --ks-pass pass:rustify-mobile \
    --key-pass pass:rustify-mobile \
    --out "$DIST/$NAME.apk" \
    "$OUT/aligned.apk"
"$APKSIGNER" verify --print-certs "$DIST/$NAME.apk" | head -4
ls -lh "$DIST/$NAME.apk"
