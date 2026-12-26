# Phenix Canvas

Pen-first spatial document editor: handwriting, diagrams, technical construction, vector graphics, annotations, and interactive objects. The canvas stays fullscreen; a composable dock exposes only the tools required for the current task.

## Experiment 0: extension symmetry

This workspace began as a headless Rust experiment; an Android application target now exercises the same core. Core has no built-in tools or semantic object types. Independent plugin families contribute ink, vector geometry, and other tools and object types. Ink and vector shapes lower to the same small render vocabulary. An external-style triangle in an integration test uses exactly the same contracts.

    cargo test --workspace --locked
    cargo run -p canvas-demo

The demo produces demo.canvas (SQLite document) and demo.svg (rendered view) when built. Unsupported payloads survive a save/reopen. Missing objects currently report IDs rather than render fallback previews.

## User test build

See [device test checklist](docs/user-test.md) for the current tool maturity levels and suggested test journeys. Tool discovery is independent of the shortcut packs; choose Tools to find and pin additional contributions.

## Android downloads

[Download the latest APK directly](https://github.com/matthis-k/phenix-canvas/releases/latest/download/phenix-canvas.apk) · [All development releases](https://github.com/matthis-k/phenix-canvas/releases)

Main-branch builds are published as GitHub Release assets only after the tests and Android emulator smoke check pass. The latest link stays on the last verified release. This private repository requires GitHub access. An unsigned APK and SHA-256 checksums are also published.

For update-safe signing, configure repository Actions secrets `CANVAS_SIGNING_KEY_B64` (base64 of a persistent PKCS#12 key with alias `phenix-canvas`) and `CANVAS_SIGNING_PASSWORD` (its store/key password). Keep a secure offline backup. Signing occurs outside Nix. Without those secrets, releases use the temporary development signature and may require a fresh install. Export notebooks before uninstalling any older app; Android deletes app-private data on uninstall.

### Qt Android preview

Use matching Qt 6.10.3 host and Android kits with `QT_HOST_PATH` and
`QT_ANDROID_PATH`, then build with:

```sh
nix develop .#canvas-qt-android --command bash nix/build-qt-android.sh arm64-v8a
```

The build only stages the signed APK after every bundled native library passes
the 16 KiB ELF check and Android's `zipalign -c -P 16` verifies the final ZIP.
CI also installs the x86-64 build in both 4 KiB and 16 KiB Android emulators and
checks the kernel page size before launch. Each preview artifact includes the signed
APK hash, signer details, native-library hashes and the resolved Rust dependency
tree. The Linux package check cold-launches the installed application twice and
checks its mapped native files against the Nix runtime closure.

## Desktop and Android application

The desktop and Android builds share the same Qt Quick application in
`apps/qt` and the same Rust composition. On Linux:

    nix run .#phenix-canvas

launches the desktop application (`nix build .#phenix-canvas` builds the packaged
application). The default package and app are the desktop application.

Android uses the same application implementation and visual components; there
is no separate legacy Java shell or APK path. Keep an explicit Android build
output by supplying matching Qt host and Android kits:

    QT_HOST_PATH=/path/to/qt/6.10.3/gcc_64 \
    QT_ANDROID_PATH=/path/to/qt/6.10.3/android_arm64_v8a \
    nix run .#canvas-apk -- arm64-v8a

The APK targets Android 8.0/API 26 or newer. Build inputs use the Nix Android
SDK, NDK r27c, build tools 36.0.0, Rust 1.89.0 and the runtime-pinned Cargo
closure. `nix run .#canvas-apk -- x86_64` builds the emulator ABI. `nix run .#canvas-sign --
dist/phenix-canvas.apk` signs an APK with a local development key; the
generated key is not a release credential and development builds may require
uninstalling an older signature. Export notebooks before changing signing
identity.

## Architecture

- crates/canvas-core: document envelopes, layers, validation, snapshot transactions, history, contribution interfaces, render scene, persistence and SVG.
- plugins/ink and plugins/geometry: ink and vector/construction families, each with several tools and object providers. See [Canvas plugin families](docs/plugin-families.md).
- plugins/navigation and plugins/selection: viewport and generic selection tools using the same plugin registration.
- crates/canvas-standard: registers the plugins named in `plugins/list.json`.
- crates/canvas-verification: scenario replays and fixtures for test builds.
- apps/demo: headless composition root and cross-plugin tests.
- crates/canvas-app: shared application composition root and C ABI.
- apps/qt: the shared desktop and Android Qt Quick application. See [Qt application](apps/qt/README.md).
- flake.nix and nix/build-qt-android.sh: desktop packaging and the explicit Qt Android APK build.

Core contains no standard tool or semantic object implementations. Built-in and external contributions use the same contracts. Workspaces are configuration data. The standard composition uses the standalone phenix-plugin crate from the phenix-plugins repository. Canvas Contributions is a resolved typed view retaining exact plugin revision leases, not a competing plugin manager. No FBP or agent dependencies. Semantic payloads must remain intact even when a provider is absent.

## Next experiments

1. Verify host tests and the explicit Qt Android APK build in CI.
2. Exercise runtime recomposition using Phenix plugin lifecycle; currently editors pin their resolved composition.
3. Compare Vello and Skia against the Android platform renderer.
4. Improve generic selection accuracy, curve projection and snapping; add exact intersections and editable control points.
5. Replace snapshot history and storage with incremental transactions; add assets and fallback previews.
6. Refine dock layout and custom workspace editing; palm rejection, stylus/finger routing.
7. PDF, media and sandboxed interactive widgets.

The current renderer is a path experiment, not a production GPU backend. Preview serialization and autosaving on the UI thread need profiling. No dynamic plugin loading yet; the document format is experimental. Device testing is pending.

MVP pass: ink eraser, translucent highlighter, selection delete, two-finger navigation, optional finger drawing, multiple local notebooks and native container import/export. PDF/image import embeds original bytes and raster previews in the SQLite file, with pages on background layers and editable ink above. Layer controls are provided by the layers plugin. PDF export prints imported page regions with annotations, or the viewport if there are no pages. Original PDF bytes survive in the notebook; exported PDF backgrounds are rasterized and not text-selectable. The CI Qt Android smoke workflow installs the shared application APK in an Android emulator, performs a real pen gesture and reopens the saved notebook. Development builds are debuggable for that check. Development signing identity is not stable across builds.

MIT licensed.

Tap the already-active Pen tool for width, color and smoothing. Technical workspace includes line, rectangle and circle; curves and guide pen are independently composable. Settings are session-local, while each stroke persists its own style.

### Install development updates without changing signing identity

```sh
nix run .#canvas-sign -- --install dist/phenix-canvas.apk
# Or sign an APK for manual installation:
nix run .#canvas-sign -- dist/phenix-canvas.apk dist/phenix-canvas-local.apk
```

The first invocation creates a local development key under `$XDG_DATA_HOME/phenix-canvas/signing` (default: `~/.local/share/phenix-canvas/signing`). Keep that key to update the same app with `adb install -r`. It is never copied into the Nix store. The key uses the conventional development password and is not appropriate for release distribution. If you previously installed a release-signed APK, export your notebooks before switching signing identities; Android may require uninstalling the earlier APK.

MVP resource bounds: 64 undo snapshots, 128 MiB per asset and 256 MiB total embedded assets; PDF backgrounds start locked. Live previews are coalesced to the display frame; committed strokes still retain all accepted input samples. Incremental transactions and GPU profiling are later work.

### Recovering a legacy notebook with an oversized page

Older builds could save a single-page notebook whose document exceeded the
interactive open limit. Keep the original file (it also contains any embedded
assets). With Canvas closed for that notebook, run:

```sh
cargo run --locked -p canvas-demo --bin recover-legacy-page -- old.canvas recovered-page.json
```

This extracts the exact v1/v2 page JSON into a new file without changing the
notebook or raising the interactive limit. It does not directly reimport the
page, export embedded assets, or overwrite an existing destination.

For a flat notebook made only of independent ink without attachments or assets,
`--split-flat-ink old.canvas new.canvas` instead writes a separate readable
notebook. It retains stroke coordinates, IDs, layers and order, but strokes
split across pages no longer overlay. Keep the original in either case.

Qt verification and benchmark commands are built in by default for desktop
development and CI. Configure CMake with `-DCANVAS_BUILD_VERIFICATION=OFF` for
a desktop distribution without the test runner. Android builds omit the runner
by default; normal app diagnostics and the shared input/rendering paths remain.
