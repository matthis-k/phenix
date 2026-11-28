# Qt frontend migration

The Qt Quick shell consumes the same application ABI as the existing Android
shell. It does not implement tools or semantic object types. The first stage
retains both frontends and keeps the Java APK build path intact.

## Desktop

With Qt 6.5+, CMake, a Rust toolchain, and the repository dependencies available:

    cmake -S apps/qt -B build/qt -DCMAKE_BUILD_TYPE=Release
    cmake --build build/qt
    ctest --test-dir build/qt --output-on-failure
    ./build/qt/phenix-canvas

On the existing x86_64 Linux Nix setup, use `nix build .#qt` or
`nix run .#qt`. The Qt smoke test loads the QML shell, creates a temporary
document, previews and commits a pressure stroke, undoes/redoes, and reopens it.

## Android

The CMake target selects the Rust Android ABI and NDK compiler when configured
with a Qt Android kit. For example, use the Qt kit's `qt-cmake` and an installed
Rust Android target. Qt Android deployment, APK signing, package identity and
device verification are **not yet integrated into the Nix APK pipeline**.
Do not replace the existing APK or migrate an app-private notebook without an
export/backup and signing-compatible packaging.

## Remaining parity gates

- Row reordering, quickbars, palettes and workspaces. Generic number, choice, color and row-action controls are implemented but unverified.
- Palm rejection, stylus buttons/eraser, context menus and platform input differences. Mouse, tablet events and two-finger navigation are implemented but require device tests.
- Notebook library, Android content URIs, PDF/image import and export.
- GPU retained scene renderer and accurate varying-alpha ribbons; the current
  QQuickPaintedItem is a raster validation backend, not a performance target.
- Multi-platform builds and physical-device latency/pressure tests.

Only remove the Java frontend after these gates pass. New tools must continue
to be registered through the existing plugin composition, not QML branches.
