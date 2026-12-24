# Symmetry

Open **Guides → Symmetry** (or search Tools for **Symmetry**). Tap the canvas to place the pivot, or press and drag to place it and aim the axis. Drag the numbered dot to move the pivot. Drag the outer handle to rotate it; the nearby label shows the angle. Point symmetry has no angle handle. Once a guide exists, a blank-canvas tap leaves it in place.

Choose a mode in the Symmetry tool settings:

| Mode | Result for each new brush stroke |
| --- | --- |
| Axis | Reflect across the line through the pivot. |
| Point | Add a copy turned 180° around the pivot. |
| Radial | Rotate into the requested number of sectors, including the original. Six sectors use 60° spacing. |
| Kaleidoscope | Rotate and reflect each sector. Six sectors produce up to twelve strokes, counting the original. |

In Radial mode, advanced **Angle step** defaults to 0 (even spacing around a full turn). Enter a nonzero step to choose the angle explicitly. If a sequence wraps to an angle already used, the tool does not add another copy at that angle. **Axis angle** sets the linear mirror orientation and the phase of the drawn guide spokes.

Use **Add guide**, then tap or drag to place a second guide. The menu and canvas badge share the same number. Tap a badge to select it, or press and hold it to open that guide’s settings. The title confirms which guide is being edited. The **Guide** selector and guide list also switch between saved settings for each pivot. A mouse right-click on a badge opens the same settings. Coincident pivots show their numbers side by side so both remain reachable.

A guide's **Radius** controls where it applies. Zero means page-wide. When several guides cover the stroke start, the smallest enabled radius wins; equal radii prefer the most recently placed guide. A page-wide guide acts as a fallback outside the local guides. Once a stroke starts, its guide stays fixed even if the stroke crosses a radius boundary. Unlinked guides do not multiply one another's copies.

To repeat a smaller mandala **around** a larger one, place a second guide off center inside one outer sector. Set its **Repeat with** choice to the outer guide's number. The child keeps its own mode and radius. You can draw inside the original or any repeated child circle, and each stroke appears in all child instances. A radial parent with six sectors and a radial child with six sectors gives six groups of six from one gesture. Dragging a repeated numbered badge moves the child in its original sector and all its other instances. Cycles are rejected, and a single gesture can produce up to 128 total strokes. If linked guides share a pivot and produce the same placements, those placements are reused, not overpainted.

Switch to a brush and draw normally. Each gesture is one Undo step. The guide and its options are stored separately from the ink, so changing the guide only affects future gestures. Turn off **Mirror new ink** to draw without copies, or **Show guides while drawing** to hide just the guide. The guide does not print, export, or become a snapping target. Its copies are ordinary independently editable brush strokes. Eraser and shape tools do not replicate.

The geometry plugin owns the guide, modes, and transforms. The brush adapter consumes an optional rigid-placement recipe. It derives preview copies from the same authoritative placements used in the document transaction, after brush-specific processing, rather than replaying the input through each brush.
