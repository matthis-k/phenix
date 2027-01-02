# The native and shared-scenario checks use the same Android tablet fixture.
expect_android_page_size() {
    if [[ -n "${CANVAS_ANDROID_EXPECT_PAGE_SIZE:-}" ]]; then
        local actual
        actual="$(adb shell getconf PAGE_SIZE | tr -d '\r')"
        if [[ "$actual" != "$CANVAS_ANDROID_EXPECT_PAGE_SIZE" ]]; then
            echo "Expected Android page size $CANVAS_ANDROID_EXPECT_PAGE_SIZE; got $actual" >&2
            return 1
        fi
    fi
}

lock_landscape() {
    adb shell settings put system accelerometer_rotation 0
    adb shell wm fixed-to-user-rotation enabled
    adb shell wm user-rotation lock 1
}

configure_android_tablet() {
    # 1920x1200 physical pixels at 240dpi = 1280x800 logical pixels.
    adb shell wm size 1200x1920
    adb shell wm density 240
    lock_landscape
    adb shell settings put secure immersive_mode_confirmations confirmed
}
