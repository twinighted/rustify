#!/usr/bin/env bash
# Builds the arm64-v8a Android APK of Rustify Mobile.
#
# Needs: Rust with the aarch64-linux-android target, a JDK (17+), the Android SDK
# (platform android-34 and build-tools 34) and the Android NDK (r27 or newer).
# Environment: ANDROID_HOME (or ANDROID_SDK_ROOT), ANDROID_NDK_HOME (or NDK_HOME).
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
# 16 KiB page alignment for newer phones. Harmless on 4 KiB pages.
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384"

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

VERSION="$(grep '^version = "' Cargo.toml | head -1 | cut -d'"' -f2)"
VCODE="$(echo "$VERSION" | awk -F. '{printf "%d%02d%02d", $1, $2, $3}')"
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
mkdir -p "$OUT/classes" "$OUT/dex" "$DIST"
"$AAPT2" compile --dir android/res -o "$OUT/res.zip"
"$AAPT2" link \
    -o "$OUT/base.apk" \
    -I "$ANDROID_JAR" \
    --manifest android/AndroidManifest.xml \
    -R "$OUT/res.zip" \
    --auto-add-overlay \
    --min-sdk-version 26 \
    --target-sdk-version 34 \
    --version-code "$VCODE" \
    --version-name "$VERSION"

"${JDK_BIN}javac" -source 8 -target 8 -nowarn -classpath "$ANDROID_JAR" -d "$OUT/classes" \
    android/java/io/github/twinighted/rustifymobile/RustifyActivity.java
"$D8" --lib "$ANDROID_JAR" --min-api 26 --output "$OUT/dex" \
    "$OUT/classes/io/github/twinighted/rustifymobile/RustifyActivity.class"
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
