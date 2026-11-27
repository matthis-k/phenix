# Contributing interactions

The core is a library of mechanisms. Plugins choose semantics and publish tools; the Android frontend only consumes descriptors and translates physical events.

| Need | Existing mechanism |
|---|---|
| Free-form pressure stroke | BrushTool + Brush |
| Guided multi-step construction | ConstructionTool + Construction |
| Arbitrary gesture | GestureTool input, preview, commit_input |
| Direct object manipulation | ObjectControls, ShapeEditing |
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
