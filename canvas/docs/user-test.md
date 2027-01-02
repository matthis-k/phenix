# Device test checklist

This is a test candidate, not a production release. Automated tests verify document behavior and the emulator smoke covers ordinary drawing, persistence and restart. They do not establish physical stylus latency or human usability. Use the latest APK published after green CI, and export important notebooks before changing signing identity.

## Qt migration corrective pass

The first Qt tablet test exposed a serious shell UX regression and holes at the ends of pressure strokes. Green scenario tests only compared against the already-migrated Qt renderer; they did not certify the old Android UX. The floating dock, compact controls and palette must be verified against the prior Java interaction design, not treated as a new design. The folded ribbon test now checks actual coverage at a reversal. Until screenshots and real-device input are rechecked, this is a corrective candidate, not a new ready-for-user-testing declaration.

## Active product scope (2026-11-29)

Keep: normal pen, highlighter, fineliner, experimental graphite, eraser;
pan and zoom; tap/rectangle selection, lasso, add/subtract variants,
rotation, delete and clipboard; line, circle, rectangle, ellipse, oval
and Bézier, both drawing and invisible construction versions; layers.

Point, infinite line, ray and angle construction are in active testing scope.
Image import is restored to active testing for screenshot annotation; PDF import remains deferred.

Defer: measurement frame creation, calibration, PDF import and table
creation. Unregistered in the app, retained in the explicit development
composition for testing. Existing document objects remain decodable and
renderable. Existing object-specific editing controls are not removed by
this scope change.

Remove: grease and watercolor creation presets. The shared texture and
document payload mechanisms remain available.

A tool listed as `deferred` in its plugin's `ToolCatalog` stays out of the app.
Product acceptance is an independent decision.

## Product acceptance register

Use the [shared UX acceptance contract](ux-acceptance.md) to record action expectations, visual/behavioral evidence, cancellation, and individual approval for every tool.

Only explicit approval from the product owner counts as viable. CI passing, prototypes working, or an earlier "ready for test" description is not product approval. The source of truth for approved tool IDs is `approved` in each plugin's `ToolCatalog`; the shell exposes readiness in the tool library and inspector. Every other contribution defaults to Work in progress.

| Feature | Product status | Remaining feedback |
|---|---|---|
| Ink pen (normal pressure-capable pen) | User-approved viable, 2026-11-29 | Parameter explanations and UX refinement remain |
| Highlighter | User-approved viable, 2026-11-29 | Retain existing appearance and interaction |
| Fineliner | User-approved viable (provisional), 2026-11-29 | Explicit device testing remains |
| Graphite | Work in progress (experimental) | Pigment transfer, grain fidelity and shader-based rendering performance |
| Grease and watercolor pencils | Removed from product scope | No further development until explicitly requested |
| Eraser, navigation, selection, transforms and clipboard | Work in progress | Complete real-device workflow and UX review |
| Construction guides, geometry and paths | Work in progress | Construction interactions, intersections, adjustment and conversions |
| Tables | Deferred | Creation settings, structural edits, alignment and cell interactions |
| Layers, notebooks and shared shell | Work in progress | Usability and end-to-end product review |
| Image import | Work in progress | Verify actual Android file picker and screenshot placement |
| PDF import, measurement frame and calibration | Deferred | Outside active app composition |

The release baseline is ink (pen, highlighter, fineliner, graphite and eraser)
with the sidebar and wheel. Inclusion in this baseline permits review; it is
not approval of graphite, eraser or any other unapproved behavior. All other
tool families remain in the development composition for isolated and
cross-plugin tests. Review one family at a time; reject, refine and retest
before enabling it in `plugins/release.json`. Preserve existing owner decisions.

Do not promote another feature without explicit user acceptance. Record the approved scope and unresolved feedback in this register when updating the allowlist. A viable tool is not a declaration of production readiness for the entire application.

Not implemented capabilities remain outside product acceptance.

## Suggested order

1. Clean or expendable notebook: use Ink pen, Fineliner and Highlight. Draw at least 100 short strokes, then a few long continuous ones. Compare beginning and end of the notebook.
2. Sweep whole-stroke eraser through many marks, hold the pen button if supported, and undo the erase. Test pan/pinch and 2/3-finger undo/redo. Check for lost marks, lag, stutter or accidental ink.
3. Use selection, region selection, movement and copy/cut/paste. Check same content after closing/reopening.
4. Try layer panel and notebook library. Enable additional tools through Tools; long-press a pinned tool for related variants and settings.
5. Evaluate graphite and geometric construction. For graphite test light/heavy pressure, tilted vs upright, rapid vs slow motion, and long repeated shading. For geometry, check shared guides, locked snapping and shape adjustment.

### Tool families and presets

Browse the sidebar and the radial wheel: each group lists a family once.
The Tools search still opens named presets such as Circle, Ray, or Square directly.

- **Guides → Ellipse:** choose independent/equal radii and full/arc bounds
  separately. Changing the radii of an arc should keep its start, end and
  sweep. Circle methods (radius, diameter, three points) are still available
  with equal radii and full bounds.
- **Shapes → Ellipse:** the same radii control chooses an ellipse or a circle
  drawn as artwork. Arc bounds are currently offered under Guides, not Shapes.
- **Guides → Line:** choose segment, ray or infinite bounds independently of
  placement and guide angle. Arrow options only appear on finite ends.
- **Guides → Polygon:** choose side count and constraint. Square is the
  four-sided regular preset, not an extra family. **Extract** selects whether
  to extract curve segments or area segments.

## Record a diagnostic

1. Reproduce in a notebook you are comfortable sharing. In the notebook menu, choose **Record diagnostic** and confirm. A **REC** indicator stays visible until you stop.
2. Repeat the shortest interaction that shows the problem. Useful examples are a long eraser sweep, a guide crossing that disappears, or rapidly changing brush width while its preview is visible.
3. Lift the pen or finish the gesture, tap **Stop**, and save the JSON locally. If you cancel the picker or saving fails, use **Save pending diagnostic** to try again, or **Discard pending diagnostic** to delete the in-memory copy.
4. Share the file separately only if you choose. It can contain the starting notebook, assets, raw pointer and command-key events, settings, and timing data. Nothing is uploaded automatically. Include what you expected and where the result diverged.

The replay tools work on disposable copies. Some recordings can only be inspected, not replayed exactly: for example, timed native replay currently requires standard bindings and does not support captured touch/trackpad events or interactions with the radial/settings shell itself. Settings changes routed through the canvas can be replayed, but the standalone adapter does not recreate QML settings-preview rendering. Earlier history and unsupported operations can make semantic replay partial; timing observations are not proof of on-device frame latency.

## Feedback format

For user-approved tools: goal, steps, expected result, actual result, and whether repeatable. For work-in-progress tools: intended outcome, interaction that felt wrong, preferred behavior, and a sketch if helpful. For performance: tool, stroke count, whether slowdown is during pen motion or pen-up, zoom, approximate gesture duration, and whether a large image/PDF/table is present. Device screenshots or short recordings are useful, but no diagnostic data is required.

The current architecture deliberately leaves future interactive content and explorative references to concrete implementation later; see architecture.md.

## Tool review gates

Technical readiness for owner review is distinct from owner approval. Before requesting a review of an active tool, check that its declared methods have pointer-device scenarios, the committed geometry matches the live preview, cancel/undo and selection behave correctly, and the current CI and visual gallery have passed. For ink and erasing also inspect long-gesture performance; for image import verify the Android picker path; for guides verify a composed construction rather than only individual shapes. Do not mark untested hardware behavior as passed. Review one family at a time: pen/highlighter/fineliner; graphite/eraser; navigation; selection/rotation/clipboard; quick shapes and Bézier; reference tools and composed construction; layers/image import. Deferred contributions remain outside this gate.

Owner decision: whole-stroke erasing is the default in both profiles. Partial stroke erasing remains selectable, and an explicit choice survives profile changes. This is a default decision, not approval of eraser performance.

Navigation review: the shared viewport reanchor operation preserves exact stationary/clamped view state. Pointer-device scenarios cover pan and zoom round trips, stationary contact, and scale limits. Integration coverage checks that navigation preserves selection, drafts and document history. Actual touch/pinch and keyboard/mouse routing remain covered by the Qt device adapters; verify physical-device behavior during owner review.

## GPU graphite rendering candidate
The current document canvas still uses the CPU reference texture renderer.
An opt-in `phenix-canvas --graphite-gpu-probe` exercises a real Qt Quick
scene-graph material from the same stored ink payload and plugin transfer
model. It emits a compact six-vertex quad per swept contact segment, not
paper-grain dabs. The shader integrates a finite elliptical sweep, hashes
document-space grain, adapts texture coverage to minification, and uses
premultiplied source-over optical accumulation. No solid base stroke is
added. This is a prototype, not a replacement for committed rendering yet.
Before activation, integrate ordered scene nodes/tiles and incremental
preview transport, validate mixed-layer ordering, edits, erasing, zoom and
undo/redo, benchmark CPU and GPU end-to-end, and compare real-device
appearance. The CPU renderer remains the fallback/reference.
Research: Ciallo (SIGGRAPH 2024, DOI 10.1145/3641519.3657418);
Graphite GPU brush engine discussion #4195; Qt 6 QSGMaterialShader/qsb.

The opt-in `PHENIX_CANVAS_GPU_TEXTURES=1` candidate now negotiates alternate contact geometry for actual document deltas and brush previews. The hybrid scene graph retains GPU meshes in stacking order and interleaves transparent raster runs for portable primitives, including same-layer highlighter coverage. Software/default rendering remains unchanged. Partial eraser replacement previews and exact hit-testing still use the CPU reference; parity and performance require CI/device verification before enabling by default.

Dedicated `contact-render` CI now compiles the shader and runs the actual window in both reference and hybrid modes on Mesa software OpenGL. Its artifact records graphics driver metadata, pressure/buildup probe output, mixed scene images, live preview/commit/stacking/highlighter/eraser checks, and P50/P95/max timing for 256/1024/4096-sample preview preparation, growing previews, commit, and synchronous frame readback. These are hosted-runner reference timings, not tablet GPU measurements.

Follow-up CI corrections: generate the batchable Qt shader variant with GLSL ES 300 and desktop 330/440; preserve local shader coordinates during batching; choose only supported parameter preview tracks; retain offscreen tiles after ordinary edits on highlighted pages; preserve the complete union input order during clipped coverage rendering. Layer-only object changes republish scene metadata. These fixes require the next run to validate.

The contact wire now carries 20 doubles per segment rather than 132 duplicated vertex fields. Preview deltas retain complete 128-contact chunks, with strict base-length validation and Rust mesh expansion only for the replacement suffix. Qt preserves unchanged scene graph chunks rather than reuploading the entire stroke. The plugin still evaluates the full input prefix; adaptive tessellation and incremental model evaluation remain independent optimization opportunities.

The negotiated eraser preview now supplies contact replacements keyed by the original object ID, with per-source chunk history and cached fragment material. The hybrid scene inserts replacements at the original stacking position, including portable fallback fragments. The reference renderer is retained for unsupported material settings. CI adds an exact accelerated partial-erase preview/commit comparison and undo check. This is not a claim of verified device behavior.

Pan reuse now expands damage to the full extent of objects clipped by the previous or current viewport, clearing those pixels before repainting. This preserves strict pixel comparison rather than tolerating seams from device clipping. The mixed-workload benchmark compares every pan frame and saves mismatch images if any remain. Contact benchmarks also print their timing rows into the job log.

The accelerated scene now uses authoritative visible layer order (including empty layers) to compose new contact previews before higher layers and same-layer coverage. CPU partial-erase replacement previews also retain their original scene position. The scene benchmark exercises both eraser backends and an empty lower layer underneath an existing colored stroke.

Adaptive GPU contact subdivision now uses footprint-relative curvature tolerance and pressure/tilt changes rather than unconditional eight-way subdivision. The portable CPU reference remains unchanged. CPU replacement previews use the same premultiplied transparent intermediate as committed rendering; the layer fixture resolves allocated IDs from scene metadata instead of assuming sequential layer-only IDs. Verification remains exact-pixel and pending CI.

The GPU contact path can now be selected on the tablet through Notebooks and actions → GPU graphite (preview), then restarting the app. The same switch restores the CPU reference on the next launch. A restart deliberately avoids swapping incompatible scene graph node types while rendering. Software scene graphs always use the reference backend. Android smoke coverage exercises the setting, restarts, checks backend negotiation, draws graphite through the real UI, and verifies the persisted textured stroke. The setting remains opt-in until physical-device feel and mixed-page resource usage are reviewed.

Owner feedback: graphite still looked like the old dots and felt slow; approval remains withheld. The status strip now reports the actual selected stroke path (GPU shader vs CPU fallback), and Android smoke requires a shader preview and changed pixels on the stroke rather than backend negotiation alone. Shader grain is a continuous paper-space relief field with a cheap minification branch, not binary cells; GPU grain is no longer enlarged by the CPU allocation lane cap. Oriented contact rectangles reduce diagonal overdraw. Mixed-scene portable runs now allocate cropped physical-pixel textures and key committed runs by per-group generation, not the global document revision. Typed brush contact previews reuse smoothing history without JSON encoding. Zero accumulation and legacy smooth-base materials still require the portable reference; the status explicitly reports fallback. These changes require CI and real-device validation.

To compare graphite finishes, open Graphite → Full settings → Crisp pigment.
The switch defaults off and affects new strokes, not existing marks. Compare
an upright pressure ramp, tilted shading, and a crosshatched patch at the
same width. The crisp finish should carry pigment farther toward the outline
with a shorter fade without becoming a smooth marker. The paper grain should
still vary, and overlapping strokes should deposit more pigment. The matched
pen cases `pigment-standard` and `pigment-crisp` in the Qt plugin gallery
hold positions, pressure and tilt fixed. Crisp pigment uses the analytic
contact renderer; the legacy, zero-buildup mode does not apply the finish.
