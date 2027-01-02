# Canvas plugins

Canvas is a kernel and a list of plugins. The kernel owns the document, undo,
input routing, rendering and storage. Tools, object types, the sidebar, the
wheel, media and the control server for tests are plugins. The kernel names
none of them, and a check keeps it that way.

## Choose the plugins

`mkPhenixCanvas` and `canvasPlugins` are under the flake's
`legacyPackages.${system}`. Only the listed plugins are built, and an empty
list is a canvas without tools:

```nix
mkPhenixCanvas {
  plugins = [
    canvasPlugins.ink
    canvasPlugins.sidebar
    {
      id = "triangle-stamp";
      requires = [ "sidebar" ];
      parts.canvas = ./triangle-stamp;
    }
  ];
}
```

The build fails, with both names, if a plugin's requirement is not listed or
if two plugins fill a slot that takes one. It also fails if a plugin is listed
twice. The order is the order of the tools.

The shipping desktop package and `canvas-apk` use the ordered allowlist
[`plugins/release.json`](../plugins/release.json). The initial release is brush-first:
ink provides the tools, sidebar and wheel provide their UI. Enable another
plugin there only after its tool family is reviewed and explicitly accepted.
The full development inventory remains in [`plugins/list.json`](../plugins/list.json)
and is used by `canvas-verification`, the MCP server and cross-plugin tests.
To leave a plugin out of a custom build:

```nix
phenix-canvas.override (canvas: {
  plugins = lib.filter (plugin: plugin.id != "wheel") canvas.plugins;
})
```

Leave out what requires it too. An object whose plugin is missing stays in the
notebook, unchanged.

From a checkout, CMake and the direct Android script read `plugins/list.json`
(the complete development composition). Use `nix run .#canvas-apk -- arm64-v8a`
for the release composition. `-DCANVAS_EXTRA_PLUGINS=control` adds the control
server, which the shipped application does not have. CI exercises both the
full verification composition and pen scenarios in the release composition.

## Write a plugin

A plugin is a folder with a `plugin.json`. The folder's name is its ID:

```json
{
  "requires": ["text"],
  "rust": { "package": "canvas-diagram", "entry": "canvas_diagram::DiagramPlugin" }
}
```

A plugin of this repository also goes into `plugins/list.json`. The
[triangle stamp](../apps/demo/examples/triangle-stamp) is a complete plugin
from outside the list, with both parts. A check builds it into an application
without any of our drawing tools.

**Rust part** (`rust`, optional): a crate that registers tools and object
types. A crate from outside may use the crates of Canvas's `Cargo.lock`.
Beside these it can contribute:

- a `ToolCatalog`: the order of its tools, which are pinned or not ready,
  their families, input modes, default bindings and short labels;
- `PluginRequest`s: named questions that its own Qt files ask, which the
  application passes on without knowing them;
- `PagePattern`s: paper to choose for a page. A pattern declares its settings,
  in the order and groups it wants, and combines plain, ruled, grid, hex and
  dot lattices from their values. Controls, previews, storage, undo, export and
  snapping are shared, and the built-in patterns use the same description.
  Settings with the same key (`spacing`, `rule`) keep their value when the
  pattern changes. [Two-tone](../plugins/two-tone/src/lib.rs) is a complete one.

**Qt part** (`qt/plugin.cmake`, optional): QML and C++ files, and which
[slots](slots.md) they fill. The arguments are at the top of
[`apps/qt/plugins.cmake`](../apps/qt/plugins.cmake). QML files find the
application's components through `import Phenix.Canvas`, and their own
siblings by name. Tests in `qt/tests/tst_*.qml` run with the others.

To write a tool:

1. Give the stored object a stable type ID and validate its payload. Turn it
   into the shared renderer primitives.
2. Say in `Construction::captures` which inputs are needed, and turn completed
   inputs into an `ObjectDraft`. The construction adapter handles input,
   preview, history and later adjustment.
3. Register both. Offer the tool on the wheel or the sidebar through
   `surfaces()`; the default is neither.

Add snapping through `GeometryProvider` and handles through `PayloadEditing`
only when the object needs them. To try the Rust part without the application:

    cargo run --locked -p canvas-demo --example triangle_stamp > triangle.svg

## What belongs together

A plugin holds what shares a model and is useful on or off as a whole. File
size, a toolbar group or the number of buttons is no reason for another one.

| Plugin | Owns | Boundary |
| --- | --- | --- |
| ink | Pen, fineliner, graphite, highlighter and eraser | They share pressure, samples and paint. Erasing parts of a stroke needs the ink model; erasing whole objects works for any type. |
| geometry | Lines, shapes, Bézier, points, angles, regions, fills, conversions and intersections | Painted and guide variants share representations, handles and mathematics. |
| selection | Tap, rectangle and lasso, selection actions, delete | Works across object types and owns none. |
| navigation | Pan and zoom | Input normalization and view state are the kernel's. |
| layers | Layer commands, panel rows and live viewports | The document owns layer state. |
| text, diagram, wireframe, table | One kind of content each | Diagram and wireframe build on text. |
| media | Images, PDF, audio and video, and the resource list | Decoding and system permissions stay in its adapters. |
| two-tone | One page pattern with fine and bold lines | An experiment, in the development and tablet review compositions only. |
| wheel, sidebar | The tool popup and the anchored sidebar | Both read shared tool descriptions and settings. |
| control | The server that canvas-mcp talks to | Not in the shipped application. |

The basic paper lattices, document colors and replay are shared mechanisms of the
kernel. Tool order, pins and default bindings belong to the plugin that owns
the tools.
