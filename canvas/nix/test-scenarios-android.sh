#!/usr/bin/env bash
# Adapt the existing scenario launcher protocol to an Android Activity.
# All input events, expectations, and scenario enumeration remain shared.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/android-tablet-fixture.sh"
pkg=dev.phenix.canvas.scenarios

if [[ "${1:-}" != --scenario ]]; then
    apk="$(realpath "${1:?scenario APK required}")"
    scenarios="$(realpath "${2:?scenario directory required}")"
    out="$(realpath -m "${3:?artifact directory required}")"
    # Never clear app data on a connected physical tablet.
    [[ "$(adb shell getprop ro.kernel.qemu | tr -d '\r')" == 1 ]] || {
        echo "Android scenarios require an emulator" >&2
        exit 1
    }
    python3 "$here/android-package-manifest.py" verify "$apk" "$(dirname "$apk")/package.json" \
        "${GITHUB_SHA:-$(git rev-parse HEAD)}" x86_64
    expect_android_page_size
    configure_android_tablet
    adb install -r "$apk"
    export CANVAS_ANDROID_SCENARIO_ACTIVITY="$(adb shell cmd package resolve-activity --brief "$pkg" | tr -d '\r' | tail -1)"
    [[ "$CANVAS_ANDROID_SCENARIO_ACTIVITY" == "$pkg/"* ]] || {
        echo "Missing isolated scenario activity: $CANVAS_ANDROID_SCENARIO_ACTIVITY" >&2
        exit 1
    }
    exec bash "$here/test-scenarios.sh" "$here/test-scenarios-android.sh" "$scenarios" "$out"
fi

[[ $# == 4 && "$3" == --artifacts && "${CANVAS_ANDROID_SCENARIO_ACTIVITY:-}" == "$pkg/"* ]]
[[ "$(adb shell getprop ro.kernel.qemu | tr -d '\r')" == 1 ]]
scenario="$2"
out="$4"
name="$(basename "$scenario")"
[[ "$name" =~ ^[a-zA-Z0-9_.-]+\.json$ ]]
mkdir -p "$out"

# Each run starts with its own clean data, just as on desktop. This package
# is reserved for tests and is distinct from the shipping/review APKs.
adb shell am force-stop "$pkg"
adb shell pm clear "$pkg" | tr -d '\r' | grep -Fx Success
lock_landscape
root="$(adb shell run-as "$pkg" pwd | tr -d '\r')/files/canvas-scenario"
[[ "$root" =~ ^/data/(user/[0-9]+|data)/dev\.phenix\.canvas\.scenarios/files/canvas-scenario$ ]]
adb shell run-as "$pkg" mkdir -p "$root/input" "$root/artifacts"
# Keep paths relative to the scenario, including notebook fixtures.
tar -C "$(dirname "$scenario")" -cf - . | adb shell -T "run-as '$pkg' tar -xf - -C '$root/input'"

adb logcat -c
finish() {
    local status=$?
    adb logcat -d -b all -v threadtime > "$out/android.log" || true
    grep -E 'scenario/|canvas control:|Cannot publish scenario outcome|QML root missing' "$out/android.log" || true
    if (( status != 0 )); then
        adb exec-out screencap -p > "$out/android-failure.png" || true
    fi
    adb shell am force-stop "$pkg" || true
}
trap finish EXIT
adb shell "am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n '$CANVAS_ANDROID_SCENARIO_ACTIVITY' --es applicationArguments '--scenario $root/input/$name --artifacts $root/artifacts'"

# Unlike a desktop process, am start only reports that the Activity was
# launched. Require the exact outcome written by the shared scenario engine.
# The shared runner's outer timeout also bounds a stalled adb command.
for ((attempt=0; attempt<180; ++attempt)); do
    if result="$(adb shell -T run-as "$pkg" cat "$root/artifacts/scenario.exit" 2>/dev/null)" &&
       [[ "$result" =~ ^[0-9]{1,3}$ ]] && (( 10#$result <= 125 )); then
        adb exec-out run-as "$pkg" tar -cf - -C "$root/artifacts" . | tar -xf - -C "$out"
        [[ "$(cat "$out/scenario.exit")" == "$result" ]]
        exit "$((10#$result))"
    fi
    sleep 1
done
echo "Timed out waiting for shared scenario outcome: $name" >&2
exit 124
