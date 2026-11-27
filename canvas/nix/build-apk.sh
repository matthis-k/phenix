#!/usr/bin/env bash
set -euo pipefail
: "${ANDROID_HOME:?Set ANDROID_HOME to the SDK directory}"
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to the NDK directory}"
: "${ANDROID_BUILD_TOOLS_VERSION:=35.0.0}"
: "${ANDROID_COMPILE_SDK:=35}"
: "${ANDROID_MIN_SDK:=26}"
: "${CARGO_TARGET_DIR:=$PWD/target}"
export CARGO_TARGET_DIR
out_dir="${1:?Output directory required}"
mkdir -p "$out_dir"
out_dir="$(cd "$out_dir" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
bt="$ANDROID_HOME/build-tools/$ANDROID_BUILD_TOOLS_VERSION"
android_jar="$ANDROID_HOME/platforms/android-$ANDROID_COMPILE_SDK/android.jar"
ndk="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
mkdir -p "$work/package/lib" "$work/classes" "$work/dex"

build_abi() {
    local abi="$1" target="$2" clang_target="$3" env_target="${2//-/_}"
    local clang="$ndk/$clang_target$ANDROID_MIN_SDK-clang"
    env "CC_$env_target=$clang" "AR_$env_target=$ndk/llvm-ar" \
        "CARGO_TARGET_${env_target^^}_LINKER=$clang" \
        cargo build --release --offline --locked -p canvas-android --target "$target"
    mkdir -p "$work/package/lib/$abi"
    "$clang" -shared -fPIC -O2 -fvisibility=hidden \
        -Wl,--gc-sections -Wl,--exclude-libs,ALL -Wl,--no-undefined -Wl,-z,max-page-size=16384 \
        apps/android/native/bridge.c "$CARGO_TARGET_DIR/$target/release/libcanvas_android.a" \
        -ldl -llog -lm -latomic -lunwind \
        -o "$work/package/lib/$abi/libphenix_canvas.so"
    "$ndk/llvm-strip" --strip-unneeded "$work/package/lib/$abi/libphenix_canvas.so"
}
build_abi arm64-v8a aarch64-linux-android aarch64-linux-android
build_abi x86_64 x86_64-linux-android x86_64-linux-android

# JDK's Java 8 API supplies LambdaMetafactory for compilation; D8 desugars
# Java bytecode against the Android platform library below.
javac -encoding UTF-8 --release 8 -classpath "$android_jar" \
    -d "$work/classes" apps/android/java/dev/phenix/canvas/*.java
jar cf "$work/classes.jar" -C "$work/classes" .
"$bt/d8" --min-api "$ANDROID_MIN_SDK" --lib "$android_jar" --output "$work/dex" "$work/classes.jar"
"$bt/aapt2" link -I "$android_jar" --manifest apps/android/AndroidManifest.xml \
    --min-sdk-version "$ANDROID_MIN_SDK" --target-sdk-version "$ANDROID_COMPILE_SDK" \
    -o "$work/base.apk"
cp "$work/dex/classes.dex" "$work/package/"
(cd "$work/package" && zip -q -X -0 -r "$work/base.apk" classes.dex lib)
"$bt/zipalign" -P 16 -f 4 "$work/base.apk" "$out_dir/phenix-canvas-unsigned.apk"
"$bt/zipalign" -c -P 16 4 "$out_dir/phenix-canvas-unsigned.apk"
