# Device test checklist

This is a test candidate, not a production release. Automated tests verify document behavior and the emulator smoke covers ordinary drawing, persistence and restart. They do not establish physical stylus latency or human usability. Use the latest APK published after green CI, and export important notebooks before changing signing identity.

## Qt migration corrective pass

The first Qt tablet test exposed a serious shell UX regression and holes at the ends of pressure strokes. Green scenario tests only compared against the already-migrated Qt renderer; they did not certify the old Android UX. The floating dock, compact controls and palette must be verified against the prior Java interaction design, not treated as a new design. The folded ribbon test now checks actual coverage at a reversal. Until screenshots and real-device input are rechecked, this is a corrective candidate, not a new ready-for-user-testing declaration.

## Product acceptance register

Only explicit approval from the product owner counts as viable. CI passing, prototypes working, or an earlier "ready for test" description is not product approval. The source of truth for approved tool IDs is `canvas_standard::USER_APPROVED_TOOLS`; the shell exposes readiness in the tool library and inspector. Every other contribution defaults to Work in progress.

| Feature | Product status | Remaining feedback |
|---|---|---|
| Ink pen (normal pressure-capable pen) | User-approved viable, 2026-11-29 | Parameter explanations and UX refinement remain |
| Highlighter | User-approved viable, 2026-11-29 | Retain existing appearance and interaction |
| Fineliner | User-approved viable (provisional), 2026-11-29 | Explicit device testing remains |
| Graphite | Work in progress (experimental) | Pigment transfer, grain fidelity and shader-based rendering performance |
| Grease and watercolor pencils | Removed from product scope | No further development until explicitly requested |
| Eraser, navigation, selection, transforms and clipboard | Work in progress | Complete real-device workflow and UX review |
| Construction guides, geometry and paths | Work in progress | Construction interactions, intersections, adjustment and conversions |
| Tables | Work in progress | Creation settings, structural edits, alignment and cell interactions |
| Layers, media, notebooks, PDF and shared shell | Work in progress | Usability and end-to-end product review |

Do not promote another feature without explicit user acceptance. Record the approved scope and unresolved feedback in this register when updating the allowlist. A viable tool is not a declaration of production readiness for the entire application.

Not implemented capabilities remain outside product acceptance.

## Suggested order

1. Clean or expendable notebook: use Ink pen, Fineliner and Highlight. Draw at least 100 short strokes, then a few long continuous ones. Compare beginning and end of the notebook.
2. Sweep whole-stroke eraser through many marks, hold the pen button if supported, and undo the erase. Test pan/pinch and 2/3-finger undo/redo. Check for lost marks, lag, stutter or accidental ink.
3. Use selection, region selection, movement, copy/cut/paste and image placement. Check same content after closing/reopening.
4. Try layer panel and notebook library. Enable additional tools through Tools; long-press a pinned tool for related variants and settings.
5. Evaluate prototypes: graphite first, then table editing and geometric construction. For graphite test light/heavy pressure, tilted vs upright, rapid vs slow motion, and long repeated shading. Table: in alignment mode drag a cell range, tap a row/column header or select all; apply stretch independently. Normal mode resizes dividers, row/column modes insert/delete tracks.
6. Import a small PDF and annotate; export and inspect elsewhere. Try a clipboard media URI if your Android source app supplies one.

## Feedback format

For user-approved tools: goal, steps, expected result, actual result, and whether repeatable. For work-in-progress tools: intended outcome, interaction that felt wrong, preferred behavior, and a sketch if helpful. For performance: tool, stroke count, whether slowdown is during pen motion or pen-up, zoom, approximate gesture duration, and whether a large image/PDF/table is present. Device screenshots or short recordings are useful, but no diagnostic data is required.

The current architecture deliberately leaves future interactive content and explorative references to concrete implementation later; see architecture.md.
