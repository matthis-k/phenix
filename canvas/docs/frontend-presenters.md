# Frontend presenters

A tool's document and gesture contracts do not depend on a presenter. To
offer a tool on a UI surface, the tool plugin declares the surface capability:

```rust
fn surfaces(&self) -> &'static [&'static str] {
    &[canvas_core::WHEEL_SURFACE, canvas_core::SIDEBAR_SURFACE]
}
```

Omit either capability independently. The default is neither. `BrushTool`
and `ConstructionTool` forward the declaration from the brush or construction;
using an adapter does not implicitly opt a third-party tool in. This does
not affect tool discovery, document rendering, input bindings, or commands.
The ordinary tool menu, parameters, and per-tool state remain authoritative.

## Qt tool popup

The default wheel is one declarative frontend plugin. A trusted frontend
profile registers presenter declarations through the Phenix plugin catalog;
a Qt host slot instantiates the chosen local component. The bundled profile
is loaded via the same adapter as an explicitly selected profile. There is
no provider-ID lookup in the host and no built-in fallback for an empty slot.
The profile owns composition. A duplicate slot is an error.

A component in the `tool-popup` slot is a QML `Popup` with a required
`services` property and an `openFor(tool, scenePoint)` method. The method
returns whether the popup opened. The services expose opted-in tool descriptors,
tool menus, shared parameter application, theme, viewport and focus operations.
The built-in presenter owns wheel layout, wedges, gesture tracking, previews,
and drawing. The host owns the availability gate, modal input exclusion and
dismissal when the active tool changes. The replacement does not import wheel
components or bind to private shell item IDs.

Start the desktop app with `--frontend-presenters /path/to/profile.json`
to select a trusted, complete profile. See
[`apps/qt/examples/presenters.json`](../apps/qt/examples/presenters.json) and
the [standalone popup](../apps/qt/examples/ToolPopup.qml). Replace the URI in
the sample profile with your local component's absolute `file:///` URL.
An empty array disables the popup. This is startup composition of trusted
local QML, not a sandbox, an in-app installer, or live native plugin loading.
Notebook contents never select or load a presenter.

## Qt anchored sidebar

The `sidebar` slot accepts a QML Item with a required `services` property.
The item reports its position and extent through ordinary item geometry;
the host excludes that footprint from canvas input and places guidance
outside it. With no registered sidebar there is no fallback rail.
The host supplies viewport dimensions, theme and opted-in tools. A minimal
presenter can list those tools and call `activateTool(id)` for a drawing
tool. For contributed row actions, read the current descriptor with
`toolMenu(id)` and pass the action to `invokeToolAction(id, action)`. This
uses the shared confirmation and text-prompt UI when needed, does not switch
the drawing tool, and does not require the bundled sidebar's inspector.

The ordinary sidebar API exposes `width`, `height`, `dockX`, `uiSurface`,
`uiOnSurface`, `touchTarget`, `activeTool`, `tools`, `dockTools()`,
`activateTool()`, `toolMenu()`, `invokeToolAction()`, and `returnFocus()`.
The companion `services.adaptive` controller is for presenters that choose
to reuse the app's adaptive rail. A basic tool list does not depend on its
resize state, compact settings, panel models or preview scheduling.

The bundled sidebar presents the adaptive rail, compact settings, grips,
and full-inspector/utility positions. A presenter may expose
`inspectorMount` and `utilityMount` Items for application panels, and
`familyLayouts` / `settingsLayouts` for their adaptive width stops. A
replacement without those mounts need not adopt the bundled structure.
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
the active tool if it is not pinned. The active profile's supported tools
are the separate `services.tools` inventory. Group descriptors provide a
full `label` and may provide a shorter `compact_label`; use either or
provide a custom presentation. A shortcut is ordinary user-editable
configuration, not mandatory presenter chrome.

The default profile includes both presenters. An explicit profile replaces
the complete profile: copy both entries to replace just one surface, or
omit an entry to disable it. The [example sidebar](../apps/qt/examples/Sidebar.qml)
shows a distinct layout without application panel mounts;
[its example profile](../apps/qt/examples/sidebar-presenters.json) keeps the
bundled wheel alongside it.
