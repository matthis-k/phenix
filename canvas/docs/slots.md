# Slots

A slot is a named place in the Qt shell that a plugin fills with a QML
component. The build writes the choice from the [plugin list](plugins.md);
notebook contents never select or load a component.

| Slot | Takes | Component |
| --- | --- | --- |
| `popup` | one plugin | The tool popup, such as the wheel |
| `sidebar` | one plugin | The anchored sidebar |
| `frames` | any number, in list order | Frames on the page, clipboard choices, imports, menu actions and panels |

Every component has a required `services` property. An empty slot stays empty.

A tool chooses where it is offered, independently of its document and gesture
behavior. The default is neither:

```rust
fn surfaces(&self) -> &'static [&'static str] {
    &[canvas_core::WHEEL_SURFACE, canvas_core::SIDEBAR_SURFACE]
}
```

`BrushTool` and `ConstructionTool` forward the declaration from the brush or
construction. The tool menu, parameters and per-tool state are the same on
every surface.

## The tool popup

The component is a QML `Popup` with an `openFor(tool, scenePoint)` method that
returns whether it opened. The services give it the offered tools, tool menus,
shared parameters, theme, viewport and focus. The component owns its layout,
gestures, previews and drawing. The host decides whether it may open, keeps
input from the canvas while it is open, and closes it when the active tool
changes. [examples/ToolPopup.qml](../apps/qt/examples/ToolPopup.qml) is a small one.

## The sidebar

The component of the `sidebar` slot is an Item with a required `services` property.
The item reports its position and extent through ordinary item geometry;
the host excludes that footprint from canvas input and places guidance
outside it. Without a sidebar plugin there is no rail.
The host supplies viewport dimensions, theme and opted-in tools. A minimal
component can list those tools and call `activateTool(id)` for a drawing
tool. For contributed row actions, read the current descriptor with
`toolMenu(id)` and pass the action to `invokeToolAction(id, action)`. This
uses the shared confirmation and text-prompt UI when needed, does not switch
the drawing tool, and does not require the `sidebar` plugin's inspector.

The ordinary sidebar API exposes `width`, `height`, `dockX`, `uiSurface`,
`uiOnSurface`, `touchTarget`, `activeTool`, `tools`, `dockTools()`,
`activateTool()`, `toolMenu()`, `invokeToolAction()`, and `returnFocus()`.
The companion `services.adaptive` controller is for components that choose
to reuse the app's adaptive rail. A basic tool list does not depend on its
resize state, compact settings, panel models or preview scheduling.

The `sidebar` plugin presents the adaptive rail, compact settings, grips,
and full-inspector/utility positions. A component may expose
`inspectorMount` and `utilityMount` Items for application panels, and
`familyLayouts` / `settingsLayouts` for their adaptive width stops. A
replacement without those mounts need not adopt its structure.
The panel controllers and document actions remain host services.

For the adaptive rail, keep the committed geometry through the entire drag.
The preview uses the same width stops and flick rule as release, without
reflowing an inspector or changing the canvas footprint. Apply the new
layout only on release; cancellation leaves the old layout intact.
Use the same panel conventions across tools and utilities: direct access
to common actions, visible previews where they help selection, and a
single in-place path to secondary options. Icon actions need accessible
names; avoid adding another dialog solely to reveal a setting.

An alternate may render the shared ordered shortcut rail via
`services.dockTools()`, including one representative per tool family and
the active tool if it is not pinned. All tools offered on the surface are in
`services.tools`. Group descriptors provide a
full `label` and may provide a shorter `compact_label`; use either or
provide a custom presentation. A shortcut is ordinary user-editable
configuration, not mandatory component chrome.
[examples/Sidebar.qml](../apps/qt/examples/Sidebar.qml) is a different layout
without application panels.

## Frames

The component also has a required `chrome` property with colors and sizes. It
may declare any of these:

- **Placement providers**: a unique provider ID, rows (id, context, rect,
  transform, order), the URL of a view component, and optional size limits and
  initial bindings. The view receives its row and may implement
  `interceptsCanvasInput(scenePoint)`. The host owns placement, identity,
  clipping and input routing: a view keeps its state when a sibling comes or
  goes, and the same object ID on two pages is two views.
- **Menus and panels**: notebook and context menu actions, a docked panel, and
  how to resolve and label its type of saved destination.
- **Files**: `importFile(tool, url)` takes over a file that was picked for one
  of its tools, for example to ask for PDF pages first.
- **Clipboard**: `clipboardChoices(snapshot)` returns the rows it recognizes,
  each with a label and an opaque input. The snapshot has the plain text and,
  if there is exactly one URI, the URL. Choosing a row calls
  `invokeClipboard(input, point)`, which returns `ok` and an optional `error`.
  The clipboard is read once, when the menu opens. Do not fetch remote files
  to detect a format.

A plugin's C++ type can hold signals, players and requests, as
`MediaFrameRuntime` does for media. Android classes and permissions go into the
plugin's Android overlay (`ANDROID` in `plugin.cmake`).
