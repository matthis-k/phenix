# Device test checklist

This is a test candidate, not a production release. Automated tests verify document behavior and the emulator smoke covers ordinary drawing, persistence and restart. They do not establish physical stylus latency or human usability. Use the latest APK published after green CI, and export important notebooks before changing signing identity.

## Qt migration corrective pass

The first Qt tablet test exposed a serious shell UX regression and holes at the ends of pressure strokes. Green scenario tests only compared against the already-migrated Qt renderer; they did not certify the old Android UX. The floating dock, compact controls and palette must be verified against the prior Java interaction design, not treated as a new design. The folded ribbon test now checks actual coverage at a reversal. Until screenshots and real-device input are rechecked, this is a corrective candidate, not a new ready-for-user-testing declaration.

## Maturity

Ready means the interaction and data model are established enough to evaluate detailed behavior; it does not mean physical tablet testing has passed. Prototype means first evaluate the interaction direction and expectations. The following scope applies to the current build.

| Tool or capability | Maturity | What to test |
|---|---|---|
| Ink pen | Ready | Slow/fast curves, start/end, pressure, smoothing, repeated writing |
| Fineliner | Ready | Constant width and tap dots |
| Highlighter | Ready | Translucency, overlapping marks, corner joins |
| Whole-stroke eraser | Ready, performance-sensitive | Hold stylus button; sweep across many strokes; undo/redo once; check no lag growth |
| Finger pan/pinch; undo/redo | Ready | Short pans, zoom, repeated two-finger undo and three-finger redo; palm rejection |
| Pan and Zoom tools | Ready | Use explicit tool and compare finger navigation |
| Select / rectangular region | Ready | Tap, drag blank region, move selected set, deselect |
| Copy/Cut/Paste/Duplicate/Delete | Ready for in-app test | Hold on object, paste elsewhere and across notebooks, undo cut/paste |
| Line / rectangle / circle | Ready | Drag or two taps, snap and edit handles, move/rotate |
| Rotate / Delete tools | Ready | Standalone shortcuts, equivalent selection actions |
| Layers | Ready for UI test | Open nonmodal panel, change active layer, hide/lock/rename/reorder/delete |
| Image import and placement | Ready for UI test | Insert, immediately resize/move/rotate, reopen, copy between notebooks |
| Notebook library | Ready for UI test | Create named notebook, rename/search/open, restart, import/export |
| Graphite | Prototype, high priority | Fast long strokes, pressure, side shading, repeated shading, preview vs final |
| Grease pencil / watercolor pencil | Prototype | Material appearance and pressure behavior; no wet-paint simulation |
| Guide pen | Prototype | Start near shape/path, follow it, transitions and errors |
| Ellipse / oval | Prototype | First-radius drag, perpendicular radius, rotation/resize |
| Bézier | Prototype | Two tangent drags, construction hints, cancel/back, handle editing |
| Lasso | Prototype | Enclose several strokes and objects, edge inclusion, move/copy |
| Table | Prototype | Creation, hover resize, structural modes, cell attachment, ranges and mass alignment |
| PDF import and export | Prototype | Small PDF, annotate above locked pages, export; currently raster previews, 64-page import limit |
| External clipboard media | Prototype | Paste a readable Android media URI; ordinary Android text clipboard is not supported |
| Tool library, pins, palette, input bindings | Ready for UX feedback | Discover any tool, pin, choose related variants, configure pen buttons, restart |

Not implemented: shared-resource reader widgets, audio, multiple panes, bookmarks, links, resource manager, assistant integration, partial-stroke eraser, true clipping of table cells, multi-object scaling/rotation. Do not evaluate these as broken existing features.

## Suggested order

1. Clean or expendable notebook: use Ink pen, Fineliner and Highlight. Draw at least 100 short strokes, then a few long continuous ones. Compare beginning and end of the notebook.
2. Sweep whole-stroke eraser through many marks, hold the pen button if supported, and undo the erase. Test pan/pinch and 2/3-finger undo/redo. Check for lost marks, lag, stutter or accidental ink.
3. Use selection, region selection, movement, copy/cut/paste and image placement. Check same content after closing/reopening.
4. Try layer panel and notebook library. Enable additional tools through Tools; long-press a pinned tool for related variants and settings.
5. Evaluate prototypes: graphite first, then table editing and geometric construction. For graphite test light/heavy pressure, tilted vs upright, rapid vs slow motion, and long repeated shading. Table: in alignment mode drag a cell range, tap a row/column header or select all; apply stretch independently. Normal mode resizes dividers, row/column modes insert/delete tracks.
6. Import a small PDF and annotate; export and inspect elsewhere. Try a clipboard media URI if your Android source app supplies one.

## Feedback format

For ready tools: goal, steps, expected result, actual result, and whether repeatable. For prototypes: intended outcome, interaction that felt wrong, preferred behavior, and a sketch if helpful. For performance: tool, stroke count, whether slowdown is during pen motion or pen-up, zoom, approximate gesture duration, and whether a large image/PDF/table is present. Device screenshots or short recordings are useful, but no diagnostic data is required.

The current architecture deliberately leaves future interactive content and explorative references to concrete implementation later; see architecture.md.
