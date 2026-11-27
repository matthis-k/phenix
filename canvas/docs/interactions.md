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

## Routing

A physical device adapter produces normalized pointer samples. Touch begins on an explicit selected control or tool-accepted region, otherwise navigates if finger drawing is disabled. Two fingers take over for navigation. The core first checks object controls, then the active tool's gesture. A stationary hold asks for a local context menu; deliberate finger holds can fall back to all opted-in global providers. Local menus have precedence to avoid competing with the current explicit edit. Global providers return separate sections; every action retains its contributed tool ID and opaque payload. The host does not interpret operation names. A hold that yields a menu cancels the provisional gesture without committing it.

## Example

A tool that needs a contextual command implements `context_menu(&self, ctx: &ToolRead, at: Point)` and returns a `ToolMenu` containing `MenuChoice { label, input }`. Its ordinary `apply` handles the returned payload transactionally. If it also implements `global_context_menu` as true, the command is available on a finger hold while another tool is active. Use `touch_target` only where the tool genuinely owns the touch interaction. Return None for irrelevant context positions.

Use existing layout/adjustment/brush/construction adapters before introducing new primitives. Extend open behavior through traits, not tool-ID branches. The selection plugin implements rectangle and lasso behavior using the same core region query, which tests rendered geometry and filters locked/hidden layers and redundant descendants. No renderer or document type is hardcoded in selection.

The current contract is synchronous and gesture-scoped. It does not yet provide a general multi-pointer plugin recognizer, independently composed arbitrary interaction graphs, or custom system clipboard integrations. Those should extend the neutral input/routing contract only when a concrete plugin requires them.

## Contextual presentation and construction

Object providers implement `present` for semantic details of a payload and its transform, whether committed or proposed. Providers choose what to measure and where to anchor labels; the core formats quantities and offsets in screen space. The table and geometry plugins use the same mechanism. Labels are transient, excluded from document rendering and export. Construction-specific settings select the capture sequence and draft builder through one contract. A confirmation-required draft contributes ordinary point/segment controls; dragging changes the draft, not the document. Confirm inserts one undoable object; cancel discards it. Quick geometry defaults to one diagonal for axis-aligned bounds, and a separate orientation toggle selects a two-stage gesture. Guide tracing uses the parameterized curve contract, not shape IDs; optional reversible tracing discards retraced samples and preserves retained input dynamics. Curve intersection snapping is a local, bounded numerical crossing search, not a general CAD constraint solver.

`CanvasControl` is shared by draft controls, pure payload editing, and document-context object actions. `PayloadEditing` computes local replacement payloads; `ObjectControls` can perform broader document operations such as reflowing attached table cells. The distinction is transaction scope, not object category. Presentation labels support plain metadata as well as typed quantities.

A gesture may return `None` to indicate a successful no-op without a document transaction. `Some(Value::Null)` is a legitimate plugin payload; no JSON value is reserved for cancellation.

Control gesture resolution is shared between object and draft interactions. Plugins may declare a local movement axis; segment alignment moves only along that axis toward nearby semantic anchors. Snap feedback marks the actual resolved target, not the raw pointer. Label layout preserves fixed anchors and tries bounded outward offsets for flexible labels; unresolved overlaps are suppressed rather than stacked.

Calibration is notebook data, not a globally restored tool preference. Physical calibration is stored in document units per millimeter; changing display units does not alter geometry. The geometry plugin contributes measurement frames and calibration actions. Core resolves the topmost visible measurement region at the semantic origin of an object/gesture. Canvas-unit display ignores physical scales. Frame overlap and cross-frame measurements deliberately use one context, not a different unit per label.

New measurement frames inherit the document scale until explicitly overridden; a frame can reset to inheritance. A reference calibration gesture captures a transient snapped distance and the region at its start. Entering its known length commits one undoable scale edit; the same physical calibration survives switching between cm and mm. The Calibration plugin owns the reference gesture and UI.
