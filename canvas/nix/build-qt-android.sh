#!/usr/bin/env bash
# Run with nix develop .#qt-android --command bash nix/build-qt-android.sh ABI
# Qt's official host and Android kit are supplied through QT_HOST_PATH and
# QT_ANDROID_PATH. All other compiler/SDK inputs come from the flake.
set -euo pipefail

abi="${1:?expected Android ABI}"
case "$abi" in arm64-v8a|x86_64) ;; *) echo "Unsupported ABI: $abi" >&2; exit 2;; esac
: "${QT_HOST_PATH:?Qt host kit required}"
: "${QT_ANDROID_PATH:?Qt Android kit required}"
: "${PHENIX_CARGO_VENDOR:?run inside the qt-android Nix shell}"
: "${ANDROID_HOME:?Nix Android SDK required}"
: "${ANDROID_NDK_HOME:?Nix Android NDK required}"
: "${JAVA_HOME:?Nix JDK required}"

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo"
build_dir="${PHENIX_QT_ANDROID_BUILD_DIR:-build/qt-android-$abi}"
dist_dir="${PHENIX_QT_ANDROID_DIST_DIR:-dist}"
revision="${GITHUB_SHA:-$(git rev-parse HEAD)}"
version_code="${GITHUB_RUN_NUMBER:-1}"
# Use the exact Nix Cargo closure, including git dependencies, without
# editing the checkout or the user's Cargo configuration.
cmp Cargo.lock "$PHENIX_CARGO_VENDOR/Cargo.lock"
export CARGO_HOME="$(mktemp -d)"
trap 'rm -rf "$CARGO_HOME"' EXIT
sed "s|directory = \"cargo-vendor-dir\"|directory = \"$PHENIX_CARGO_VENDOR\"|" \
    "$PHENIX_CARGO_VENDOR/.cargo/config.toml" > "$CARGO_HOME/config.toml"
grep -F "directory = \"$PHENIX_CARGO_VENDOR\"" "$CARGO_HOME/config.toml" >/dev/null
export CARGO_NET_OFFLINE=true

# Keep Gradle separate from Rust, and avoid using global init scripts.
# Only this scoped cache may be restored between CI jobs.
export GRADLE_USER_HOME="${PHENIX_GRADLE_HOME:-$repo/build/gradle-qt}"
mkdir -p "$GRADLE_USER_HOME/init.d"
cat > "$GRADLE_USER_HOME/init.d/phenix-offline.init.gradle" <<'GRADLE'
gradle.startParameter.offline = System.getenv('PHENIX_GRADLE_OFFLINE') == '1'
GRADLE

# Qt 6.8's FindEGL/FindGLESv2 compile probes succeed with the NDK,
# but CMake's rooted header search can miss the symlinked Nix SDK.
# Supply only the target NDK headers, never host OpenGL headers.
ndk_include="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include"
test -f "$ndk_include/EGL/egl.h"
test -f "$ndk_include/GLES2/gl2.h"

"$QT_ANDROID_PATH/bin/qt-cmake" -S apps/qt -B "$build_dir" -GNinja \
    -DQT_HOST_PATH="$QT_HOST_PATH" \
    -DANDROID_SDK_ROOT="$ANDROID_HOME" \
    -DANDROID_NDK_ROOT="$ANDROID_NDK_HOME" \
    -DEGL_INCLUDE_DIR:PATH="$ndk_include" -DGLESv2_INCLUDE_DIR:PATH="$ndk_include" \
    -DANDROID_ABI="$abi" -DANDROID_PLATFORM="android-$ANDROID_MIN_SDK" \
    -DCANVAS_ANDROID_VERSION_CODE="$version_code" \
    -DCANVAS_BUILD_REVISION="$revision" -DCMAKE_BUILD_TYPE=Debug

# A native compilation failure is not a dependency download failure.
cmake --build "$build_dir" --target phenix-canvas --parallel 2

# Require offline resolution when the caller provides a complete cache.
# A cold cache may acquire the packaging dependencies explicitly.
case "${PHENIX_GRADLE_OFFLINE:-0}" in
    1)
        # Gradle's --offline mode does not cover its wrapper download.
        # Fail before invoking it when no distribution has been acquired.
        if ! find "$GRADLE_USER_HOME/wrapper/dists" -name gradle -type f -print -quit 2>/dev/null | grep -q .; then
            echo "Offline packaging requires a prefetched Gradle wrapper distribution" >&2
            exit 1
        fi
        export PHENIX_GRADLE_OFFLINE=1
        cmake --build "$build_dir" --target apk --parallel 2
        ;;
    0)
        export PHENIX_GRADLE_OFFLINE=0
        for attempt in 1 2 3; do
            log="$(mktemp)"
            if cmake --build "$build_dir" --target apk --parallel 2 2>&1 | tee "$log"; then
                rm -f "$log"
                break
            fi
            # Retry dependency throttling only; don't mask compile or
            # packaging defects with repeated native builds.
            if [[ "$attempt" == 3 ]] || ! grep -Eiq '429|Too Many Requests' "$log"; then
                rm -f "$log"
                exit 1
            fi
            rm -f "$log"
            sleep "$((attempt * 20))"
        done
        ;;
    *) echo "PHENIX_GRADLE_OFFLINE must be 0 or 1" >&2; exit 2 ;;
esac
mapfile -t apks < <(find "$build_dir" -path '*/outputs/apk/*/*.apk' -type f)
test "${#apks[@]}" = 1
mkdir -p "$dist_dir"
cp "${apks[0]}" "$dist_dir/phenix-canvas-qt-preview.apk"
printf 'revision=%s\nversion_code=%s\nrenderer=automatic-contact-accumulation\n' \
    "$revision" "$version_code" > "$dist_dir/build-reference.txt"
cat "$dist_dir/build-reference.txt"
"$ANDROID_HOME/build-tools/$ANDROID_BUILD_TOOLS_VERSION/apksigner" verify --verbose "$dist_dir/phenix-canvas-qt-preview.apk"
