# Snapping and geometry interoperability

## Ownership

Core owns reusable mathematical adapters, spatial queries, candidate ranking,
hysteresis, quantization, feedback and gesture lifecycle. Plugins own semantic
geometry, capture mappings, editable features and construction rules. They may
return native Kurbo geometry or implement the open Curve/PointPropertyMapping
contracts. There must be no shape-ID switch in the core resolver.

Native Kurbo Point replaces the custom point type. Affine operations delegate to
Kurbo; the Transform adapter still expresses composition order and validated
inverse semantics. Keep it only as long as it reduces complexity. KurboCurve
wraps native parameterized curves, with library projection and arc length.
Do not approximate analytic geometry as Bézier paths just to share a type.

## Active tool audit (32 tools)

| Tool(s) | Snap semantics | Current state / next integration |
|---|---|---|
| Ink pen, fineliner, highlighter, graphite (4) | Optional guide following; projected path, optional traversal length or sweep snapping | Existing guide projection and per-brush options; guide retention and intersection branch choice need shared gesture-local policy |
| Eraser (1) | Hit/swept coverage, not geometric attraction | No snapping by default |
| Pan, zoom (2) | View manipulation, cursor-centered zoom | No geometry snapping |
| Select, lasso, add, subtract, lasso-add, lasso-subtract (6) | Raw membership gestures; deliberate snapping for object edits, not selection bounds | No snapping for membership; object edit alignment needs shared resolver |
| Rotate (1) | Direction/angle increments about a pivot; optional magnetic alignment | Integrate property mapping with rotation gesture |
| Delete (1) | Hit/selection operation | No snapping |
| Line and reference line (2) | Endpoint anchors, crossings, perpendicular distance to curves; angle or length increments | Capture mapping implemented; magnetic retention still to integrate |
| Circle and reference circle (2) | Center/radius or diameter length increments; three-point mode snaps circumference inputs to exact geometry | Radial mapping implemented; construction-mode-sensitive UI and radius edits need follow-up |
| Rectangle and reference rectangle (2) | Initial diagonal is bounds; independent edge/corner adjustment; free orientation uses base length and perpendicular height | Oriented capture mappings implemented; boundary size and rotation snap still to integrate |
| Ellipse and reference ellipse (2) | Bounds or first axis + perpendicular extent; preserve orientation and axis semantics | Axis capture mappings implemented; boundary adjustment and native projection improvements pending |
| Oval and reference oval (2) | Same construction intent as ellipse; stadium curve semantics remain plugin-owned | Axis capture mappings implemented; stable curve coordinates and analytic projection pending |
| Bézier and reference Bézier (2) | Endpoint position plus magnetic continuation tangent; independent handle length | Native Kurbo cubic adapter and directional latch implemented; tangent handle editing and persistent tangent constraints pending |
| Point (1) | Closest valid anchor, curve projection or crossing | Existing spatial capture; magnetic retention pending |
| Infinite line, ray (2) | Anchor plus direction; no total length increment for an unbounded curve | Direction mapping implemented; common magnetic policy pending |
| Angle (1) | Vertex and arms; relative angle from first arm, optional arm length | Multi-stage relative mapping implemented |
| Layers (1) | Layer membership/reordering | No geometry snapping |

Total: 32. Clipboard operations follow selection/editing semantics and are not
additional active tools.

## Common policy

Spatial thresholds are in logical screen units, converted through the current
viewport. Angle thresholds are expressed in degrees. Avoid inferring direction
from a tiny pointer displacement: use a stable origin or a longer recent chord.
Magnetic targets acquire and release at separate thresholds; regular increments
quantize to the nearest grid value with no latch. When explicit priority targets
and regular increments coexist, priority applies within its capture tolerance.
The current latch helper is not yet integrated into every geometric target.
Exact geometric reconstruction remains distinct from intent estimation.

Use the existing bounds hierarchy and incremental overlay first. Profile dense
objects, unbounded features, curve projection and crossing candidates. Add feature
indexing or an R-tree dependency only where measurement establishes a need.
The current nearest-curve cap can miss crossings and is not a completeness
guarantee.

## Storage and exchange

Keep native editable workspace state independent of the external interchange
formats. There is no requirement to retain the experimental file schema; choose
the simplest representation after measuring the needs of the document,
including plugin payloads, object identity, attachments, pressure samples,
construction rules, resources and sync.

Existing SQLite container already separates a document payload from assets;
it remains a useful transactional local backend. Do not mistake that choice
for a required sync or interchange format. A deterministic object-level export
is better for Git-backed semantic merging than a binary SQLite diff.

- SVG: primary vector interchange; paths, native shapes and transforms.
  Prefer native semantic shapes on import where available, preserve arbitrary
  paths without guessing their original construction method. Reuse svgtypes
  or a full parser such as usvg where needed. SVG alone does not preserve all
  plugin behavior, pressure dynamics or associative construction constraints.
- DXF: technical-drawing exchange, especially explicit lines, arcs and splines.
  Use a library-based codec; preserve analytic geometry where supported.
- OpenRaster: layered raster exchange, useful for artwork but not an editable
  geometric constraint model.
- PDF: page-oriented presentation and annotation exchange, not the canonical
  infinite workspace format.

External codecs belong to plugins, selected by format/capabilities. Core should
provide resource and document access, transaction boundaries, and explicit
fidelity/loss reporting. Export is a projection of the editable document, not
the authoritative document. Import and export compatibility must be tested
independently; unsupported content must never be silently reported as lossless.

References:
- https://docs.rs/kurbo/
- https://www.w3.org/TR/SVG2/paths.html
- https://docs.rs/usvg/
- https://help.autodesk.com/cloudhelp/2024/ENU/AutoCAD-DXF/files/GUID-E1F884F8-AA90-4864-A215-3182D47A9C74.htm
- https://www.openraster.org/
