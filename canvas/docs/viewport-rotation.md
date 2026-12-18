# Rotatable viewport boundary

Viewport rotation is navigation, not object rotation or a document edit. Preserve the existing single renderer and plugin-independent screen/document coordinate contract. Do not expose a rotate gesture until all consumers agree on the camera.

## Staging

1. Remove axis-aligned renderer assumptions: derive scale from the linear transform, key raster tiles by their actual linear paint transform plus existing pixel phase, and prefetch only on pure translation. Qt smoke assertions exercise quarter and half turns without exposing a partial camera.
2. Extend the shared Viewport to a uniform similarity transform with angle in radians. A navigation update must preserve the document point under the moving gesture centroid, including combined zoom and rotation. Use one forward/inverse transform; preserve exact pure pan and clamped no-op behavior. Normalize finite angles; validate the scale and offset. A reset changes camera only, never document/history.
3. Audit screen-dependent math: screen-corner projection for spatial bounds and guide clipping (all four corners), screen-space handles/labels, brush azimuth transformed to document coordinates, axis-specific gestures and controls. Construction, snapping, selection and brush geometry remain document-space.
4. Update host projection, persistence, native touch/trackpad rotation and navigation arbitration together. Use stable contact IDs for the oriented two-point vector; rebase on contact changes, guard near-zero spans, retain palm/pen ownership and stationary command-tap cancellation. Rotation should be lockable independently of zoom and resettable around the viewport center. No separate renderer or alternate document format.
5. Verify renderer damage/cache correctness and performance under rotation before enabling it in the application.

## Acceptance checks

- Forward/inverse and anchored similarity tests across negative angles, quarter turns, clamped zoom, wraparound and pure pans.
- Input round trips for pen and mouse, transformed azimuth and pressure preservation, touch rotation with changing contact count, pinch and tap disambiguation.
- Geometry edit, snapping, construction/guide tracing, selection and labels at rotated camera angles; document unchanged by view navigation.
- Actual CPU/GPU visual comparison, cache miss/hit and damage equivalence, integer pan reuse at constant rotation, distinct raster orientation keys, viewport-bounded performance, notebook-local restored view.
- Physical tablet test for combined pinch/rotate and pen interruption.

Steps 1–2 are implemented, including core similarity projection, brush/hover azimuth conversion, conservative four-corner guide clipping and the Qt camera transform. The Qt host now integrates stable-ID two-contact twist, native trackpad rotation, an independent rotation lock and centered reset. Host smoke tests cover anchor preservation, reordered contacts, lock and reset. Rotated presentation, render/damage equivalence, performance and physical-device validation remain pending.

Presentation labels now remain upright around their world anchors; collision estimates use screen axes. A cross-plugin regression exercises drawing, selecting, moving and undoing ink under a quarter-turn camera. These new assertions still require CI; rotated raster parity and performance checks remain open.

Rotation benchmark coverage: existing contact-scene GPU checks now compare rotated tiled paint to direct paint at identical settled camera states (including quarter turn, negative angle and integer pan), require raster builds and reuse, and save diagnostic images. All existing large-canvas shards exercise combined rotate/zoom on both backends, report navigation and frame timings/work attribution, verify settled rotated revisits and original-pixel restoration, and compare the identical local prefix across remote document sizes. Timing remains observational; image equality is mandatory. Physical-device validation and rotated edit damage/CPU-vs-GPU comparison remain separate checks.

PR #127 CI confirmed exact settled parity, tile reuse and visible-prefix parity at every tested scale. Median rotate/zoom readback (128 vs 100,128 total objects, same 128 local): CPU 49.14 to 80.06 ms; GPU scene backend using Mesa software OpenGL 13.61 to 129.41 ms. Navigation itself stayed below 0.1 ms median. Host-side ordered traversal of all prepared groups remains a likely bottleneck, not yet isolated by profiling. New rotated edit tests on both backends verify changed pixels, direct-raster equality, offscreen revisit, undo and redo. Physical-device validation is still required.

Rotated edit-damage CI (#128) passed. The next performance step instruments the existing GPU scene builder: visited committed groups, raster entries, inclusive ordered traversal and nested raster/contact/coverage flush times, plus Rust raster-plan time. The existing per-frame timing and work schemas are unchanged; stage attribution is a separate benchmark artifact. Inclusive measurements overlap and must not be summed. CPU stage attribution and a generic ordered spatial broad phase are still pending.

**Snap near quarter turns** is an optional preference for touch and trackpad twists. It pulls to 0°, 90°, 180°, or 270° within 10° and releases beyond 14°, leaving other angles, pan, and zoom free. The small level follows the active gesture and disappears on release. The status strip shows the current angle whenever the view is rotated; tap the readout for a centered reset without changing zoom or artwork.
