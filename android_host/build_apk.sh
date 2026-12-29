#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
SDK="${ANDROID_HOME:-/opt/android-sdk}"
NDK="$SDK/ndk/28.2.13676358"
BT="$SDK/build-tools/35.0.0"
PLATFORM="$SDK/platforms/android-35/android.jar"
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
OUT="$ROOT/out"
APK_DIR="$OUT/apk"

mkdir -p "$OUT" "$APK_DIR/lib/arm64-v8a"

echo "=== 1. Building stripped release libsolarsling.so (arm64-v8a, 16KB aligned) ==="
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android24-clang"
export CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$TOOLCHAIN/llvm-ar"
export RUSTFLAGS="--remap-path-prefix=/home/antigravity=/build --remap-path-prefix=/opt/cargo=/cargo --remap-path-prefix=$HOME=/user -C link-arg=-Wl,-z,max-page-size=16384"

cargo build --manifest-path "$ROOT/Cargo.toml" \
  --target aarch64-linux-android \
  --release

SO="$ROOT/target/aarch64-linux-android/release/libsolarsling.so"
cp "$SO" "$APK_DIR/lib/arm64-v8a/libsolarsling.so"

echo "=== 2. Packaging manifest with aapt2 ==="
"$BT/aapt2" link \
  --manifest "$ROOT/AndroidManifest.xml" \
  -I "$PLATFORM" \
  -o "$OUT/unsigned.apk"

echo "=== 3. Adding lib/arm64-v8a/libsolarsling.so ==="
(cd "$APK_DIR" && zip -q -r -0 "$OUT/unsigned.apk" lib/)

echo "=== 4. Aligning APK (zipalign -p 4) ==="
"$BT/zipalign" -f -p 4 "$OUT/unsigned.apk" "$OUT/aligned.apk"

echo "=== 5. Signing APK (debug keystore) ==="
KEYSTORE="$OUT/debug.keystore"
if [ ! -f "$KEYSTORE" ]; then
  keytool -genkeypair -v \
    -keystore "$KEYSTORE" \
    -storepass android -keypass android \
    -alias androiddebugkey \
    -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
fi
FINAL_APK="/home/antigravity/solar_sling/SolarSling.apk"
"$BT/apksigner" sign \
  --ks "$KEYSTORE" \
  --ks-pass pass:android \
  --key-pass pass:android \
  --out "$FINAL_APK" \
  "$OUT/aligned.apk"

echo "=== 6. Verifying APK ==="
"$BT/apksigner" verify --verbose "$FINAL_APK"
ls -lh "$FINAL_APK" "$APK_DIR/lib/arm64-v8a/libsolarsling.so"
