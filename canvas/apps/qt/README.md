# Qt frontend migration

The Qt Quick application is the single desktop and Android frontend. It
consumes the shared Rust application ABI and does not implement tools or
semantic object types; both platforms use the same QML implementation and
shared `Phenix.Ui` visual components.
Qt Quick Controls use the Material style on desktop and Android, following the
system light/dark appearance. The document canvas retains its own paper color.

## Appearance and swatches

The default app appearance follows the host: Catppuccin Latte for light
mode and Mocha for dark mode. The paper uses Base, the sidebar uses Mantle,
and its icon rail uses Crust. A divider separates the sidebar from the
page, including custom paper. Windows and Android use Qt’s native system
color-scheme hints. Linux prefers the FreeDesktop Settings portal, including
live changes, and falls back to Qt when the portal has no preference or is
unavailable. If neither source knows the preference, Canvas defaults to Mocha.

The default swatch set shows all 26 Catppuccin colors for that system
flavor. Use the dropdown in the Color row or the compact Color menu to
switch the displayed collection without changing the brush color. Select
**System** again to follow the device. The radial Quick Settings view
shows the whole palette in its outer ring, without an inner Color wedge.
Choosing a setting with several options temporarily replaces the palette;
choosing a value or dragging back to the center restores it. The **Palette**
wedge opens the same Color menu to switch collections. Tap the centered
live brush preview to open Tools, or the center in Tools to go back to
Quick Settings. A drag from or through the hub stays in the current view.
New notebooks and pages start with the appearance palette’s paper color.
Untouched writing brushes use the palette’s pencil color when it is readable
on that page. Existing paper and strokes do not recolor; explicit brush
colors stay selected until **Colors → Use palette default**. Highlighter
defaults are independent.

In **Manage swatches**, a custom palette can optionally define both UI
variants, with separate Paper and Pencil colors if desired. It remains
swatches-only until selected under **App Settings → Appearance**.
Document-linked palettes never opt the app in.

## Desktop

With Qt 6.8+, CMake, a Rust toolchain, and the repository dependencies available:

    cmake -S apps/qt -B build/qt -DCMAKE_BUILD_TYPE=Release
    cmake --build build/qt
    ctest --test-dir build/qt --output-on-failure
    ./build/qt/phenix-canvas

On the existing x86_64 Linux Nix setup, `nix run .#phenix-canvas` launches the desktop
application and `nix build .#phenix-canvas` builds the package. For verification commands
use `nix build .#canvas-verification`. The Qt smoke test loads the QML shell, creates a temporary
document, previews and commits a pressure stroke, undoes/redoes, and reopens it.
The test also paints the committed ink and a synthetic primitive scene into
images, checking fill winding, transforms, opacity, point batches and ribbons.
The `qt-render-checks` CI artifact includes the PNGs (and a Material shell
capture when available), individual logs and a result table, even on failure. These are renderer contract tests, not proof of
pixel-identical Android output or device performance.

## Android

The Qt Android job installs Qt 6.10.3 with the pinned Nix Android SDK, NDK r27c,
JDK and Rust toolchain, then builds arm64-v8a and x86_64 APKs from this same
`apps/qt` implementation. The emulator smoke job launches the application,
checks that it persists a valid notebook and captures a screenshot. The APK
uses package ID `dev.phenix.canvas`; the private review override can still use
a separate package ID for side-by-side installation.

To build locally with matching Qt host and Android kits, use
`nix develop .#canvas-qt-android --command bash nix/build-qt-android.sh arm64-v8a`
(with `QT_HOST_PATH` and `QT_ANDROID_PATH` set), or the explicit flake output:

    nix run .#canvas-apk -- arm64-v8a

The script stages the signed APK only after every bundled native library passes
the 16 KiB ELF check and `zipalign` verifies the package. Distribution requires
Qt license compliance and a persistent release signing key.

## Everyday notebook workflows

**Notebook → Pages** opens page thumbnails, previous/next, add, duplicate,
rename, and drag reordering. A single notebook can mix infinite canvases
and bounded paper. Paper patterns, viewport and authored marks are page-local.
With page swipes enabled, a deliberate three-finger swipe left goes to the next
page and right goes to the previous one. At the last page, a left swipe opens
Add page without inserting anything until you confirm. Previous/Next remains
available without the gesture.

**Notebook → Import PDF** accepts all pages, one page, or a range. Import at
source paper sizes or arrange selected sheets together on an infinite page.
**Import image** places an editable reference on the current page. See
[import](../../docs/import.md) for choices and format limits.

**Notebook → Share / Export** exports a page or drawn region as PNG or JPEG.
PDF can also export selected pages or the whole notebook. Bounded pages keep
their physical dimensions; infinite pages fit onto A4. Exported PDF pages are
raster output, not editable notebook interchange. See
[export](../../docs/share-export.md) and [notebook storage](../../docs/notebook-storage.md).

## Remaining device and rollout gates

- Measure stylus pressure, palm rejection, long strokes and erasing, dense
  graphite pan/zoom, and live setting previews on physical Android tablets.
  The Qt path has both software and hardware acceleration behind one
  semantic renderer; desktop path parity does not verify a mobile GPU.
- Verify Android file-provider selection, import, export/Share, system appearance,
  sidebar controls and page gestures with large fonts and TalkBack.
- Verify safe in-place updates with one retained private review signing key
  and a notebook migration/recovery check before replacing older installations.
- Keep new tools in the ordinary plugin composition rather than QML branches.

## Rust bridge direction

Qt Bridge for Rust (Technology Preview) provides idiomatic Rust/QML state bindings.
It requires Qt 6.10+ and does not currently list Android among supported targets.
Keep the common Rust controller independent of Qt and the working mobile ABI;
consider the official bridge once it has Android support. Low-level canvas
rendering/input may still need CXX-Qt or a native Qt integration.

## Input architecture

`canvas-input` is a device- and UI-independent Rust library. Qt normalizes
keyboard, mouse, pen and touch events in `input_adapter.h`, then sends the
complete signal set to the same router. Device scope and chords are data;
priority and specificity determine precedence. A gesture latches its resolved
tool on press, so changing modifiers cannot switch a stroke mid-flight.
Key actions are edge-triggered and suppressed while a gesture is active, except
explicit interrupt actions. Focus loss clears signals. The default profile is
ordinary configuration from canvas-standard and can be edited in Input settings.

Defaults: Space + mouse/pen drag pans, middle mouse pans, Z + drag zooms,
P/E/V/L select pen/eraser/selection/lasso, Ctrl/Meta+Z undoes, Ctrl/Meta+Y
or Shift+Z redoes, Ctrl/Meta+S saves, A/C/X/V/D with Ctrl/Meta select all,
copy, cut, paste or duplicate. Delete removes selected objects. Enter confirms
and Escape cancels or clears selection. With select/lasso active, Shift adds,
Ctrl/Meta toggles and Alt subtracts by click or drag. Tool scopes keep these
modifiers free for other tools. Clipboard commands currently use the document
editor clipboard, not the operating-system clipboard. Pen barrel and
inverted pen bindings override keyboard holds. Touch remains navigation by
default with opt-in finger drawing. The Qt app uses the new common Rust router
for desktop and Android.

### Input scenarios

The Rust application scenarios exercise normalized mouse, pressure/tilt pen,
keyboard selection/clipboard/history and mixed touch/device input through the
real default profile and plugin editor. Qt CTest scenarios additionally drive
mouse, keyboard, tablet and wheel event handlers and normalized touch frames,
verify gesture latching/cancellation,
and save one PNG per scenario in the render-checks artifact. These are synthetic
native-event tests, not physical-device certification. Android emulator startup
and notebook persistence remain separate. Touch scenarios cover optional finger
ink, second-contact cancellation, pinch and pen precedence. Precise trackpad
scroll pans and Ctrl + precise scroll zooms; regular wheel zoom remains.
Native trackpad pinch/rotation and platform touch delivery still need coverage.

The shell now has its own required CTest gate. Canvas and input tests
construct the real QQuickPaintedItem without loading QML, so shell startup
cannot conceal device-specific failures. Native trackpad pan/zoom is routed
through viewport navigation. Trackpad rotation still needs platform checks. Android emulator scenarios use
accessibility bounds to verify that default touch does not ink, opt-in touch
commits one stroke, and the stroke survives restart.

Run the installed executable checks with `nix build .#checks.x86_64-linux.canvas-qt` or
`bash nix/test-qt.sh result/bin/phenix-canvas qt-results` after `nix build .#canvas-verification`.
The package build and test gate are separate so a failed scenario cannot hide
all the other evidence. The flake check remains strict. CTest and the installed
app read `apps/qt/executable-checks.tsv` for their shared executable scenarios.
CTest also runs separate component tests; the installed gate keeps the
benchmark and its machine-specific results. Local screenshots are captured in
the build tree under `check-results/`, with fresh settings per test.

Pointer ownership also scopes mouse and tablet streams by device identity.
Contacts rejected during ink remain rejected until the contact sequence ends;
new touch sequences may navigate normally. Mixed scenarios verify these rules.

## Performance benchmarks

The installed app accepts `--benchmark` with `CANVAS_RENDER_ARTIFACT_DIR`.
CI records per-workload p50/p95/max CPU milliseconds and notebook/ribbon PNGs.
The comparison uses the old full-tile raster and unconditionally serialized
input route as same-process references; optimized output must match exactly.
Real plugin ink is exercised at 100/1000/4000 committed strokes, with 32/256/1024
sample previews and 1080p cold/warm raster. These are CPU-stage measurements,
not end-to-end display latency or physical tablet FPS. No wall-time threshold
is enforced on shared CI runners yet; correctness gates remain mandatory.

Unchanged scene reloads retain existing Rust snapshots and avoid rebuilding
Qt live-ID sets and raster prefix membership. Empty render subsets bypass
the renderer. Commit-and-undo timings at constant notebook size expose
transaction/history costs separately from preview and raster work.

## Plugin scenario coverage

Each contributed tool declares its supported methods and normalized device
profiles through `Tool::scenario_methods`, and supplies executable cases via
`Tool::scenarios`. Missing or failing cells block the bundled scenario matrix. Construction adapters derive rows from existing
representations and capture grammar (endpoint drag, two taps, tap-then-drag,
point and tangent), including required confirmation. Shapes supply fixture
coordinates; reference constructions inherit the same fixtures through their
ordinary adapter. Brush authors supply fixtures for each supported gesture.
Keyboard is applicable to actions, not freehand geometry without a pointer;
trackpad click/drag is normalized pointer input, not a native pinch assertion.
The matrix measures normalized tool semantics, while Qt native event and
Android scenarios test delivery separately. Complex tools should override the
fallback gesture/action row with their real supported workflows. Run
`cargo run --locked -p canvas-standard --bin scenario-matrix` to generate TSV.
CI publishes a collapsible per-tool report and raw rows.

Selection cases exercise tap/rectangle/lasso, move, membership operations,
clipboard actions and delete; eraser cases distinguish tap, sweep and miss.
Construction assertions also compare committed payload, placement and method
against the plugin's fixture geometry. Table, layer and media tools declare
additional expected workflows even before fixtures exist. Cross-plugin setup
(e.g. seed ink before selection) is an explicit fixture dependency of the
standard composition; it is not a runtime dependency between tools.

Plugin-specific checks may assert semantic state through a function pointer;
file import fixtures are embedded and materialized in an isolated temporary
directory, then removed. Media scenarios test asset retention and placement,
not native PDF decoding. Confirmable construction methods additionally cover
cancel, back/recapture, and rotation where the draft advertises a rotation
frame. These rows expand coverage requirements rather than hiding them.

Finger ink is opt-in only for brush tools, not geometry, selection, eraser or
interactive controls. The normal touch fallback is one-finger pan; two-finger
navigation cancels unfinished ink. A mouse right-click and touch hold request
the same plugin-owned context actions. The finger-ink preference persists.

The Qt file picker routes declared file-input tools through native image and
PDF decoding, preserving original bytes and raster previews via the existing
plugin action. Qt PDF is required for this frontend (desktop Nix uses the Qt
WebEngine package providing QtPdf; Android kits request qtpdf). The media
scenario decodes actual PNG/PDF fixtures and verifies persisted objects.
Tool categories derive from contributed groups; row-panel reordering uses
plugin-provided command templates, with keyboard/touch-accessible arrows.

Pan, pinch, wheel and explicit zoom tools now share the same Rust viewport
anchor/scale invariant. The parity scenario compares actual retained render
geometry after drag and two-point capture across mouse, pen, trackpad and
touch, and checks selection/deletion through each adapter. Device-scoped
keyboard modifiers include trackpad and touch with a connected keyboard.

Pinch, native trackpad zoom and wheel zoom show a circle around the gesture
center with the live percentage, and the next zoom level below and above as
rings. Radii are proportional to their zoom; the 100% ring is twice as wide
as the 50% ring. With two fingers the circle starts at their distance and then
follows the applied zoom, so it rests while a snap or a limit holds the page.
A touch twist turns the page after its first 5 degrees. Marks at the screen
edge then show true page angles and turn with the page, while the horizontal
line stays level and reads the page angle, positive when clockwise. **Settings → Snap to common
zoom levels** controls the soft stops, independently of quarter-turn
snapping. The gesture retains its raw zoom while a guide is held, so
continuing to pinch or scroll leaves the guide. The percentage in the
status strip resets to 100% without resetting the angle. Explicit Zoom
tool drags and programmatic views keep their existing exact behavior.


The quick strip reads the plugin's quick parameter metadata, with presets,
logarithmic slider mapping, percentages and exact numeric entry. Pending
row-panel text actions (such as calibration's known distance) are surfaced
without reopening tool settings. Coarse touch expands control targets and
provider handle visuals while preserving the same geometric coordinates;
mouse and pen retain normal precision. The Rust input profile now tests
connected-keyboard touch overrides and isolation of pen-only signals.

## Automated performance references

`cargo run --release --locked -p canvas-standard --bin scenario-bench`
replays every contributed scenario with one warmup and 15 measured fresh-editor
runs. Each row records tool, method, device, stage, operation tool, count,
p50/p95/max milliseconds. The workflow total includes assertions and final
render; stage rows isolate preview, commit, action, file import, confirm and
render/overlay. CI retains TSV, logs, summary and runner fingerprint for 90
days. Missing or failing bundled scenarios are errors. Shared-runner timing thresholds are intentionally not hard gates.
The Qt suite includes same-process culled/unculled exact pixel comparisons and
mixed notebooks with six brushes, geometry, guides and tables, plus selection,
erase, pan and preview paint timings. Android uses its platform PDF decoder
because the Android Qt kit does not distribute QtPdf.

CI also downloads the newest complete performance artifact on the same branch
and reports matched-workload p95 changes. The runner model, architecture and
schema are recorded; heterogeneous runners are explicitly flagged. Timing
comparisons are advisory and unrelated failures do not erase benchmark data.

Brush previews may render typed transient data through the Brush contract.
The default still validates and renders the committed payload; the ink plugin
uses one typed builder and one renderer for both paths, avoiding JSON encoding
and two decodes per preview. A parity test covers all six brush presets with
mouse and pen dynamics. No unchanged preview packet is sent twice.

Committed Qt groups now retain decoded painter paths, point batches, uniform
ribbon contours and style values. Rebuild them only for scene deltas; dynamic
images, labels and variable-opacity ribbons remain transform-dependent.
Benchmark rows compare retained geometry with fresh decoding under identical
culling, checking pixel equality. Ink decoding borrows the JSON tree rather
than cloning it; tessellation reuses its segment scratch buffer.

Integer device-pixel panning (including pan-tool previews) now shifts the
retained premultiplied raster in-place and redraws only exposed strips. Dirty
strips use conservative bounds and original paint order. Zoom, fractional
pan, scene changes and oversized shifts still fully redraw. The render test
compares shifted and fresh pixels in multiple directions and tests fractional
fallback. Mixed pan benchmarks measure the full-redraw and strip paths using
the same viewport sequence, and require matching final pixels.

Committed scene revisions advance on transactions and undo/redo. Unchanged
revisions reuse published order and live-ID metadata and skip all document
object comparisons; Qt requests compact deltas that omit unchanged arrays.
The full-array C API remains available to the existing Android adapter, with
the same revision-aware backend. Overlay and interaction are regenerated.
Benchmarks compare full metadata and compact packets on identical scenes.

Transaction validation now compares unchanged object-order prefixes directly,
building an ID lookup only for displaced objects. Validation membership sets
use hash lookups, and pure viewport/selection/settings transactions bypass
layout reconciliation and document validation when the document is exactly
unchanged. The mixed and large-notebook benchmarks include actual pan-tool
commits in addition to the native viewport adapter.

## Core optimization composition

`DocumentChanges` is derived from successful document transactions and undo/redo.
It feeds geometry/bounds invalidation, revision-aware scene deltas and speculative
control previews. A revision-scoped shared bounds hierarchy accelerates exact
point, swept and region queries without any plugin-specific registrations.
Mutable/speculative contexts retain exhaustive queries. The first hierarchy is
rebuilt lazily on revision changes; incremental maintenance is future work.

Preview damage derives automatically from hidden-object IDs, replacement
transforms and conservative bounds already supplied by scene primitives.
The compositor retains pixels outside old/new extents and renders a clipped
patch in original stacking order. Unknown or large damage falls back to a
full transparent layer. Mixed selection/erase benchmarks compare both paths
and require equal pixels when localized rendering is exercised.

History now retains reversible document changes rather than complete snapshots.
Objects retain their original positions, resources are Arc-backed, and layer
and measurement states are retained only when changed. Undo/redo publish the
same change contract as a forward edit and preserve monotonically allocated
IDs. Tests round-trip insert/delete/reorder, media assets and layer changes.
The transaction's temporary validation copy still exists; future work can
replace that with a mutation journal after measuring the new baseline.

The release benchmark now exercises real rectangle geometry at 1k, 10k and
100k objects, separately recording cold index construction and warm indexed
versus exhaustive exact hits. Every timed query must match the reference
and hit an actual rectangle. Normal tool contexts automatically use the
index; the exhaustive adapter is a diagnostic reference, not a plugin flag.

Spatial indexes now retain a bounded overlay of additions, transforms and
suffix deletions from DocumentChanges. Structural reordering, layer changes
or too many pending changes trigger a lazy rebuild. The post-edit benchmark
requires exact hits after append and undo at 1k, 10k and 100k objects.

The generic LocalSequence stage reuses a common input prefix with a declared
right-context dependency window. BrushTool transports typed PreviewState
through the existing gesture history; plugins do not manage its lifetime.
Ink composes smoothing and curve generation stages, including all six brush
presets. The full renderer still receives complete geometry so no compositing
semantics are weakened. Long-stroke benchmarks discover freehand tools and
compare full versus incremental preview at 128, 1024 and 4096 samples with
16 newly appended samples and exact equality of the resulting primitives.
The spatial and live geometry scaling results are included in CI summaries.

Adaptive ribbon subdivision now caches independent curve pieces using the same
local sequence mechanism as smoothing and curve generation. The compact
preview wire protocol automatically derives shared prefixes of path commands,
ribbon sections and point batches, reconstructing the ordinary scene at the
host. The Android Java full-packet adapter remains unchanged. Exact packet
round-trip tests cover append, replacement, truncation and style changes.
The current protocol still builds full Rust primitives and compares arrays;
this saves transfer bytes rather than eliminating all serialization work.

Texture deposition now caches local station contributions using the generic
LocalSequence mechanism. The ordered optical accumulation still folds all
contributions, including overlapping deposits, and the stateless renderer
uses a reusable scratch buffer rather than retaining preview state. The Qt
wire benchmark compares full versus compact updates after the same prefix,
recording latency and transmitted byte counts with exact scene equality.

Committed scene changes now derive tile damage from old/new retained bounds.
The 128px physical-pixel tile regions are cleared and repainted in original
stacking order; append-only draws retain their cheaper path. Unknown bounds,
relative stacking changes or large damage fall back to a full raster rebuild.
Paired CI benchmarks exercise real append/undo transactions, scene updates
and paint at 100, 1000 and 4000 objects, requiring identical final pixels and
actual localized repair. The raster remains viewport-sized, not a global
multi-resolution document tile cache.

Pure independent sequence stages now use a bounded ordered execution policy.
Adaptive curve flattening and retained texture station generation inherit it;
large changed batches can use up to four available CPU workers, while small
suffixes remain serial. The serial fold and paint order are unchanged.
This is a first scheduling mechanism, not a persistent worker pool or a
parallelization of every document operation. Tests force both serial and
parallel execution and check output order and short-tail reuse.

The core KeyedFold adapter derives exact incremental keyed reductions from
LocalSequence's retained prefix. It journals old keyed values and replays
only the changed suffix, without assuming associative or reversible
floating-point operations. Graphite accumulation uses it automatically.
The ordered map is still cloned for immutable history and complete primitive
emission remains necessary; future persistent structures can replace the
map without changing the plugin contract.

Exact-transform raster views are retained in a bounded 24 MiB / eight-entry
LRU, in addition to the active viewport. Revisited zooms can restore pixels
without recomputation or approximate scaling. Any committed scene change
invalidates the other views; navigation and overlays preserve them. Integer
pan keeps its existing strip path. CI compares alternating zoom views with
fresh rendering and checks pixel equality. This is deliberately a bounded
viewport cache, not yet a spatially persistent document tile pyramid.

Compact preview encoding now compares retained typed primitives before JSON
allocation. Only the changed command, point-pair or ribbon-section suffix is
serialized; full packets use the same encoder. The retained state is a typed
Scene rather than a deeply cloned JSON tree. Tests expand typed deltas and
compare with full packets for append, replacement, truncation, style change
and an early modification that requires a full fallback. Bounds and complete
primitive emission still require full geometry traversal.

Dirty-region ribbon rendering now propagates physical-pixel damage through
prepared primitives to the coverage rasterizer. Triangle bounds and tile
work are clipped before rasterization; each shared section is transformed
only once. No change is made to sample coverage, maximum-alpha blending or
stored geometry. CI compares identical painter clips with and without
internal culling, including disjoint regions and fractional transforms.

Varying-alpha ribbons now retain decoded typed sections with conservative
32-segment bounds. The renderer culls entire offscreen or undamaged chunks
before transforming their vertices. This composes with the viewport,
committed dirty tiles and preview damage paths without brush-specific
logic. Full coverage remains unchanged, and projective transforms use the
exhaustive fallback. Benchmarks compare prepared/exhaustive and
prepared/chunked rendering, including reflected and rotated geometry.

Image primitives now use a shared memory-budgeted decoded-image/LOD cache.
It retains at most 48 MiB instead of clearing an arbitrary 16-image cache.
Minification selects a directly filtered level that retains at least two
texels per projected device pixel on each image axis. Magnification and
non-affine transforms use the original bounded decoded image; stored
assets and exports are untouched. The Qt benchmark compares full-resolution
and adaptive minification on a smooth synthetic fixture, checks a bounded
channel error, rotated and anisotropic level selection, and eviction.
This is an image-only approximation, not a vector path simplification.

Independent ribbon coverage tiles share a persistent bounded renderer worker
pool. Large batches dispatch automatically; small, nested or concurrent
batches remain serial. QPainter stays exclusively on the calling thread,
and tile images are composited in order with unchanged coverage semantics.
Temporary tile images are bounded to sixteen at a time. A standalone C++17
scheduler test checks repeatability, nested calls, concurrent callers and
exception recovery without Qt or Rust. The Qt benchmark compares a wide
pressure ribbon with serial and parallel coverage, requiring exact pixels.

Sparse committed raster tiles can now survive viewport departure at the
same affine scale and integer pixel phase. Only complete interior tiles
are retained, with an 8 MiB LRU; the ordinary strip repaint restores
cached pixels before drawing missing regions. A scene change clears the
sparse cache, and incompatible transforms fall back to exact rendering.
The standalone lattice/LRU test is dependency-free. Qt benchmarks compare
revisited nonidentical views with full redraw and verify exact pixels and
actual tile reuse. This is a first document-space cache, not a multiscale
pyramid or selective invalidation of offscreen tiles across document edits.

Active viewport repair and offscreen sparse-tile invalidation now derive
from the same committed scene classification. Insertions, deletions and
replacements invalidate tiles intersecting either old or new transformed
bounds, while unaffected offscreen pixels survive. Relative stacking changes,
unknown bounds and reset still conservatively clear the cache. Tests cover
half-open lattice edges, negative coordinates, disjoint old/new bounds and
byte accounting. The Qt benchmark edits an offscreen stroke, returns to the
cached region, compares with a full redraw and repeats through undo.

### Notebook and tools sidebar

On first use the hand in the drawing tip enables finger drawing. The
sidebar hand shows **Pan** or **Draw** while a brush is selected.
**Settings → Tips** reopens the gesture guide and the same switch.

Tap to navigate into an icon family or choose a tool. Hold a tool for
Quick settings. Tap the arrow on the sidebar edge to open the next
available layout. At full width, tap again to return to Quick. Drag the sidebar's
canvas-side divider to reveal or fold columns without changing tools.
The icon columns stay narrow; when settings have enough room, the same
column switches from the vertical Quick controls to the full settings.
A line and label preview the destination while the current panel stays
in place. Between layouts, flick outward to open one more; pause before
releasing to settle back to the lower fitting width. An inner divider folds its
column and any dependent columns. When a grip has focus, use Left or
Right to step between layouts.

The **Colors** rail button opens swatches for the active tool without
changing that tool. **Manage swatches…** opens the editor in the sidebar.

The folder button opens the attached **Notebook** panel. **Open notebook**
stays in the sidebar until **Browse files** launches the system picker.
**Notebook pages** shows each page’s size and paper pattern without loading
offscreen page artwork. Open **All tools** to find and pin tools, or select
**Layers** to reorder with a grip. Keyboard users can focus a grip and press
Up or Down. Holding on an object opens the available context actions beside it.
The sliders icon opens **App settings** directly. Recording and pending
trace actions live in its separate **Diagnostics** section.

Use **Notebook → Palettes · Manage swatches** or the **Manage swatches…** link
under a tool’s Color setting to edit literal swatches. Untouched preferences
start with a curated Catppuccin Mocha swatch set. **Document colors · Linked
swatches**, also available as **Document palettes…** under Color, edits the
notebook’s independent named color references. Neither
changes existing literal ink colors or the application theme.

### Canvas paper

Open **Notebook → Canvas paper** to choose plain, ruled, rectangular
grid (equal spacings give squares), hexagonal grid, or dot grid, and optionally
enter a custom paper color. Spacings are in canvas units; hex uses side length.
Paper color is stored per page; a new page starts from the selected app
appearance or an explicit device paper preference. Patterns follow canvas pan,
zoom, and rotation but are not document objects, so they are not selected,
copied, or exported. Snapping is off by default.

To use paper as an input aid, turn on **Snap to paper** in an individual
construction tool's settings or in the artwork Line tool. Ruled paper offers
Lines only; dot paper offers Points only. Rectangular and hexagonal grids
offer Lines, Points, or Both (use a vertex when very close to it, and an edge
elsewhere).
Existing construction and artwork snap targets take precedence. This only
changes captured coordinates: it never changes freehand ink, object editing,
or associates an object with the paper.
