# Contributing interactions

The core is a library of mechanisms. Plugins choose semantics and publish tools; the Android frontend only consumes descriptors and translates physical events.

| Need | Existing mechanism |
|---|---|
| Free-form pressure stroke | BrushTool + Brush |
| Guided multi-step construction | ConstructionTool + Construction |
| Arbitrary gesture | GestureTool input, preview, commit_input |
| Direct object manipulation | ObjectControls, PayloadEditing |
| Targeted touch while navigation is default | Tool::touch_target |
| Local long press | Tool::context_menu |
| Context actions outside active tool | Tool::global_context_menu + context_menu |
| Multi-object region hit | ToolRead::region_hits, selection_roots, selection_bounds |
| Undoable document edit | Tool::apply through Editor transaction |
| Reusable settings/panels | ParameterPanel, RowPanel |
| Dynamic guidance | InteractionStatus |

For user-visible actions, follow the [UX acceptance contract](ux-acceptance.md): direct feedback, real-canvas previews, atomic commit/cancel and progressive disclosure.

## Routing

A physical device adapter produces normalized pointer samples. Touch begins on an explicit selected control or tool-accepted region, otherwise navigates if finger drawing is disabled. Two fingers take over for navigation. The core first checks object controls, then the active tool's gesture. A stationary hold asks for a local context menu; deliberate finger holds can fall back to all opted-in global providers. Local menus have precedence to avoid competing with the current explicit edit. Global providers return separate sections; every action retains its contributed tool ID and opaque payload. The host does not interpret operation names. A hold that yields a menu cancels the provisional gesture without committing it.

## Example

A tool that needs a contextual command implements `context_menu(&self, ctx: &ToolRead, at: Point)` and returns a `ToolMenu` containing `MenuChoice { label, input }`. Its ordinary `apply` handles the returned payload transactionally. If it also implements `global_context_menu` as true, the command is available on a finger hold while another tool is active. Use `touch_target` only where the tool genuinely owns the touch interaction. Return None for irrelevant context positions.

Use existing layout/adjustment/brush/construction adapters before introducing new primitives. Extend open behavior through traits, not tool-ID branches. The selection plugin implements rectangle and lasso behavior using the same core region query, which tests rendered geometry and filters locked/hidden layers and redundant descendants. No renderer or document type is hardcoded in selection.

The freehand brush adapter accepts up to 65,536 delivered samples per gesture and rejects excess input explicitly rather than truncating or splitting a stroke. Guided tracing keeps its separate 20,000-input and 20,000-generated-sample limits, and lasso keeps its existing bound. This widens the long freehand range, not a promise of unlimited stroke duration or tablet latency.

The current contract is synchronous and gesture-scoped. It does not yet provide a general multi-pointer plugin recognizer, independently composed arbitrary interaction graphs, or custom system clipboard integrations. Those should extend the neutral input/routing contract only when a concrete plugin requires them.

## Contextual presentation and construction

Object providers implement `present` for semantic details of a payload and its transform, whether committed or proposed. Providers choose what to measure and where to anchor labels; the core formats quantities and offsets in screen space. The table and geometry plugins use the same mechanism. Labels are transient, excluded from document rendering and export. Construction-specific settings select the capture sequence and draft builder through one contract. A confirmation-required draft contributes ordinary point/segment controls; dragging changes the draft, not the document. Confirm inserts one undoable object; cancel discards it. Quick geometry defaults to one diagonal for axis-aligned bounds, and a separate orientation toggle selects a two-stage gesture. Guide tracing uses the parameterized curve contract, not shape IDs; optional reversible tracing discards retraced samples and preserves retained input dynamics. Curve intersection snapping is a local, bounded numerical crossing search, not a general CAD constraint solver.

`CanvasControl` is shared by draft controls, pure payload editing, and document-context object actions. `PayloadEditing` computes local replacement payloads; `ObjectControls` can perform broader document operations such as reflowing attached table cells. The distinction is transaction scope, not object category. Presentation labels support plain metadata as well as typed quantities.

A gesture may return `None` to indicate a successful no-op without a document transaction. `Some(Value::Null)` is a legitimate plugin payload; no JSON value is reserved for cancellation.

Control gesture resolution is shared between object and draft interactions. Plugins may declare a local movement axis; segment alignment moves only along that axis toward nearby semantic anchors. Snap feedback marks the actual resolved target, not the raw pointer. Label layout preserves fixed anchors and tries bounded outward offsets for flexible labels; unresolved overlaps are suppressed rather than stacked.

Calibration is notebook data, not a globally restored tool preference. Physical calibration is stored in document units per millimeter; changing display units does not alter geometry. The geometry plugin contributes measurement frames and calibration actions. Core resolves the topmost visible measurement region at the semantic origin of an object/gesture. Canvas-unit display ignores physical scales. Frame overlap and cross-frame measurements deliberately use one context, not a different unit per label.

New measurement frames inherit the document scale until explicitly overridden; a frame can reset to inheritance. A reference calibration gesture captures a transient snapped distance and the region at its start. Entering its known length commits one undoable scale edit; the same physical calibration survives switching between cm and mm. The Calibration plugin owns the reference gesture and UI.

### Contextual presentation

The floating dock is the base interaction layer. Tap selects a tool; press-and-hold (or an explicit disclosure control) opens its icon-led options at the originating control. Related variants, pins and common parameters stay in that context. A parameter opens a compact child popover (e.g. palette swatches); custom controls such as a full color editor are one layer deeper. The parent context remains visible and closing a child returns to it. Anchor placement adapts to available space, with desktop pointer and touch affordances sharing the same workflow. Full dialogs are reserved for genuinely complex tasks; platform-native controls are acceptable without changing the interaction hierarchy. Tool behavior remains plugin-owned.

For frequent note-taking operations, keep the number of steps low: current size, color and opacity remain directly reachable from the dock; tool options offer the same parameters in context. Visual presets show actual colors and thickness where possible. Advanced color selection uses a saturation/value plane and hue control. Touch targets should be at least 44 logical pixels when practical; narrow layouts must retain access to primary controls without changing the document view. UI captures must represent settled states, and adjustment scenarios must assert both the applied parameter and actual rendered result.

### Two-handed workspace

Wide layouts default to a movable side dock with pinned tools and a narrower contextual quick-control strip. Size and opacity can be adjusted directly without opening a dialog, with common color swatches available at the same location. The bottom dock remains available for compact layouts or user preference. Placement can be mirrored for left-handed drawing. A direct parameter change during an active gesture is deferred until it commits; it must never cancel or retroactively recolor the active stroke. Explicit cancellation discards pending adjustments. Desktop keyboard bindings and touch controls share plugin parameter contracts; no separate brush implementation is introduced. Physical simultaneous pen/touch delivery still requires device validation.

Settings density is independent of dock placement and remembered per stable tool ID. Each tool starts with compact settings; a single small chevron on the top or outer edge expands its full, nonmodal settings panel. The inverse chevron collapses it. Switching tools restores that tool's previous density; hiding the entire dock does not erase preferences. No global settings visibility switch or separate tools-only settings mode is needed. Temporary contextual settings retain their layered behavior, without modifying the saved density. Pen input over the panel must not enter the canvas. UI scenarios cover both density states and independent state restoration when switching tools.

Full settings are content-sized from the contributed descriptor, not stretched across the canvas. The preferred width accounts for labels, choices, numeric controls, and row panels. It is capped at 340 logical pixels and on wide screens at roughly 28% of the viewport (with a 240-pixel usability floor for that viewport cap); smaller windows cap it to available width. Scroll vertically rather than horizontally. Automated shell scenarios assert the resolved dimensions and capture wide desktop, landscape and portrait tablets, and independent tool states using the actual renderer.

The UI verification targets desktop and tablet only. Android uses a 1920×1200 landscape framebuffer at 240 dpi (1280×800 logical pixels), with actual accessibility-driven compact/full settings captures and a framebuffer size assertion. The desktop shell also covers portrait tablet dimensions. No separate phone UI preview is required.

### Material design baseline

Use the Qt Material style for ordinary cross-platform controls and a shared set of semantic surface, text, accent, selection and outline roles for drawing-specific chrome. Custom icon buttons use a 24-pixel glyph inside a 48-pixel touch target, with distinct hover, pressed, focus, selected and disabled states; do not use font glyphs for essential icons. Color swatches and disclosure controls preserve full touch targets even when their visual affordance is smaller. Use consistent rounded surfaces, text hierarchy and visible focus. Preserve the drawing surface, document colors, per-tool panel density and width bounds independently of the UI theme. Verify actual rendered layouts and accessible targets; the Qt Material style is a cross-platform approximation, not a claim of complete Material 3 conformance. Reference: https://developer.android.com/design/ui/mobile/guides/foundations/accessibility and https://doc.qt.io/qt-6.8/qtquickcontrols-material.html.

The Qt shell remembers pan and zoom independently for each locally opened notebook. This is local presentation state keyed by normalized file path, not a document edit or an undo entry. Navigation writes are debounced and flushed on switching notebooks, explicit save, application deactivation and orderly exit. Moving a notebook to another path does not transfer its local viewport preference. Smoke tests exercise restoration and notebook isolation. Material semantic text roles must meet 4.5:1 contrast and focus/scroll indicators 3:1 against their respective backgrounds; these role checks complement visual verification, not a full accessibility audit.

Compact side-dock chrome uses one touch-target-wide tool column and one touch-target-wide quick settings column. Related variants are indicated by a small corner marker on the tool icon; hold or desktop right-click opens options, without reserving a second button column. Thickness and opacity sliders use semantic tracks (tapered width and a transparency gradient respectively) with a visible current value and full-width hit area. Common swatches are stacked rather than widening the rail. Preserve numeric preset and advanced palette access, independent expansion preferences and actual parameter/raster assertions. The screenshot suite checks the single-column width and captures semantic tracks before and after changes.

Icon paths use a consistent 24-logical-pixel viewport, rounded 2-pixel strokes and sufficient interior padding. Qt's curve renderer is preferred for antialiased GPU paths, with native software fallback. Retain plugin ownership of tool symbols; do not introduce a raster asset pipeline or force window-wide multisampling for icons. The CI icon scenario captures the actual shell at 2x device scale, verifies representative icon crops contain ink and intermediate edge pixels, and publishes native-resolution dock and tool library images. This checks the software path; Android captures and physical hardware remain necessary to judge GPU output.

### Interaction profiles

Normal is assisted freehand: no angular increment, short-range geometric capture (5 logical pixels), free ink, and ordinary transient alignment rather than persistent attachments. Construction uses 5-degree angle increments where meaningful, 8-pixel geometric capture and explicit guides. A deliberately selected reference tool uses construction defaults even in Normal. Persistent links are an explicit tool option in either profile. Profile selection is runtime state; changes never modify document history, and pending drafts must be finished or canceled before switching. Explicit per-tool settings override the profile defaults. Nearby visible semantic artwork aligns edges and centers independently during translation without creating dependencies; capture distance is configurable. Translation previews now draw the actual edge/center alignment segments for single and group selection, and unconstrained semantic resize handles can acquire nearby external geometry only when the resulting handle meets the target. Generalized snap hysteresis and axis-specific resize candidates remain follow-up work; the existing shared capture resolver is retained.

Rectangle, ellipse and oval now expose Quick diagonal as an ordinary representation alongside Boundaries and rotated-axis methods. Normal defaults to Quick diagonal and commits at release; Construction defaults to Boundaries, with an editable draft and explicit confirmation. An explicit method choice wins in either profile. The object payload/transform are unchanged by method choice; the construction metadata records the chosen method. Both methods share the same generated pointer scenarios.

### Fill paint

Fill keeps one authoring action per new region and reselects an existing
fill on the same region. Confirm is only available for an eligible selected
closed source; choosing a fill output cannot fill it again. Sweep adds only
unpainted faces. Guide visibility and attachment reconciliation are unchanged.

Use **Fill mode** in Fill's settings for Solid, Linear, Radial, Band, or Color
Pins. Drag the two controls to position a linear ramp. Moving a radial center
preserves the radius; the second control sets the spread. A band has a finite
centerline (the highlighted color) and mirrored width controls (the outer
color), with rounded falloff past the ends. For Color Pins, tap inside a
selected fill to add a pin, tap a pin to select its color and opacity settings,
drag a pin to move it, or use **Remove pin** while it is selected. Near an
outline vertex, a pin snaps to that vertex. Set any opacity to zero for a fade.

The native Qt renderer uses vector brushes for Linear, Radial, and Band.
Color Pins use a bounded, cached field driven by distance through the filled
region, avoiding shortcuts across holes and concave notches. All modes
retain the semantic outline and editable authored color data without storing
raster previews in the notebook. The experimental standalone SVG adapter
keeps Linear and Radial ramps but falls back to one color for Band and Pins.

**Line method** is shared by Line, Construct line, Ray and Infinite line. In From curve, start on a curve or edge and drag: the pointer snaps near the tangent and perpendicular axes in either direction, and releases when pulled away. Fixed angle uses the same relative geometry with an explicit angle (0° tangent, 90° perpendicular). A tap followed by a second placement also works. At a sharp corner choose either edge just off the corner. With Stay attached enabled, the document keeps the actual curve feature and native coordinate and recalculates both endpoints during edits.

**Erase scope** uses the same Auto, Artwork, Construction, and Both choice as Normal selection. Quick shapes count as Artwork. Whole erasing an outline and its private construction definition is one transaction; a guide used by a surviving object is protected. Partial erasing clips the rendered outline and its private guide appearance without invalidating the underlying mathematical curve. Standalone construction guides are deleted with whole erasing, not trimmed by partial erasing.

A rectangle's geometry owns its dimensions and derives its corners and edges. In Corners editing mode, any corner can resize the constrained rectangle. The selection action **Break apart into points and edges** releases the rectangle constraint, creating four shared points and four edge segments. A quick rectangle also gets a painted counterpart for each edge. Break apart is unavailable when an outside object still depends on the intact curve or area; references to named corners can follow their replacement points.

**Erase target** defaults to **Whole shape**. Choose **Individual parts** to remove only touched edges of a rectangle without first opening the selection menu. Untouched edges retain shared corner identities; the rectangle constraint is released in the same undoable operation. Named corner followers are remapped as weak bindings: they still follow the point but cannot move or delete their source. A generated line endpoint is removed with its last owner, but an explicitly placed point or one used elsewhere stays. A composite with a dependency on an exact edge interior or area is protected from individual-part erasing rather than being erased whole.

**Parallel** and **Perpendicular** are separate two-step choices under Line method. Pick a segment, ray, infinite line or straight edge, then tap the new through point. Drag instead on the placement step to choose the finite length or ray side. Unlike From curve, the new point is independent of the source location. With Stay attached, the source supplies direction only: rotating it rotates the result without moving the chosen point.

When the canvas owns keyboard focus, the Paste shortcut uses the same
contributed actions as a context hold, without unrelated menu rows. It
inserts a single match at the cursor (or visible canvas center), or asks
which interpretation to use. The normal system shortcut stays with text
input controls when they own focus. Type detection inspects a bounded
local file prefix, does not contact web hosts, and leaves actual validation
to the selected importer.
