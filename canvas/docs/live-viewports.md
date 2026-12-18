# Frames and viewports

Notebook → Frames is the placement index for the current page. Drawing boards
own independent layers; viewports do not own any artwork. Saved views are
notebook shortcuts. A Viewport can start from the current camera or a saved
view, then retains its own camera even if that bookmark is renamed or removed.
Use its border to select/move and the corner handles to resize. Open source
(upper-right arrow) navigates to the original page and camera.

A viewport shows the source's committed, visible artwork, not guide/selection
overlays or an animated media player. Nested viewports use the same static
composition. A locally visited placement (page ID plus placement ID) cuts off
only that branch. Siblings can share a target. A root preview is cached by
notebook generation, owning page and placement, document and paper revisions,
and target camera. Nested composites are not cached by placement. Depth,
projected child size, jobs in flight, raster dimensions and render fan-out
are bounded. A missing page is never substituted with the currently open page.

Desktop preview uses the existing native page renderer on its worker pool.
Interactive captures are not a promise of PDF/PNG viewport export parity or
Android hardware and pen verification.
