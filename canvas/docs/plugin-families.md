# Canvas plugin families

Package by what shares a model, provider contracts, and a useful enable/disable
boundary. A plugin can contribute many tools, types, math adapters, and
workspaces. File size, a toolbar group, or the number of buttons is not a
reason to create another plugin. Use modules for variants that ship and
evolve together.

| Family | Owns | Boundary |
| --- | --- | --- |
| Ink | Ink pen, fineliner, graphite, highlighter, stroke formats, and eraser | Pressure, samples and paint models are shared. Partial erase needs the ink fragment and contact model. Whole-stroke erase can still use other providers' erasability without knowing their type. |
| Geometry | Lines, circles, rectangles, ellipses, ovals, Bézier, points and angles; quick and reference variants; region, segment, outline and fill tools; conversions and intersection strategies | Painted and reference variants share representations, handles and mathematics. Bézier is its own module, not a second plugin needed for mixed-curve snapping. Keep authored type and tool IDs stable independently of package ownership. |
| Selection | Tap, rectangle and lasso strategies, selection actions, delete | Editing works across independently provided types; no ownership of any brush, shape or media format. |
| Navigation | Pan and zoom tools | View state and input normalization are host mechanisms; ordinary navigation commands do not make document edits. |
| Layers | Layer management commands and panel rows | The document model and history own layer state. The management affordance is useful independently of any content family. |
| Media | Raster assets, image and PDF insertion | Page/file decoding and OS permissions belong to adapters. Media contributes the editable object and insertion behavior. |
| Tables | Table schema, cells, tracks and controls | Separate optional structured content. Keeping its provider available to read existing documents does not require exposing its creation tool. |
| Frontend | Separate wheel and anchored sidebar presenters | Each consumes shared settings and actions. Qt hosts lifecycle, exclusion, and optional application panel mounts. The sidebar composes its own rail, settings columns, and grips. |

Core owns generic document/undo, hit testing, reusable construction and
brush adapters, and renderer-neutral contracts. Paper lattice math, linked
document color resolution, and diagnostic replay are shared mechanisms, not
features to duplicate across tool plugins. Product defaults and workspaces
belong to composition; UI registration belongs to the frontend host, not to
the default tool catalog.

Split when the parts can be enabled, replaced, or developed independently.
For example, split erasing from Ink only after independent object providers
can supply partial-erase behavior through a demonstrated contract. Do not
add an extension point simply to move a folder.


## Split review

Score boundaries by results, not crate count; these are architecture judgments,
not feature or performance ratings.

| Dimension | Before sidebar extraction | After this pass |
| --- | ---: | ---: |
| Domain-family cohesion | 9 | 9 |
| Core/host separation and extension contracts | 8 | 8.5 |
| Composition, omission, and stable authored IDs | 8.5 | 9 |
| Independent frontend replacement | 6.5 | 8.5 |
| **Overall (equal weights)** | **8.0** | **8.75** |

The earlier weak point was that only the wheel could actually be omitted or
replaced; sidebar opt-in merely hid entries in an app-owned layout. Both
surfaces now compose through ordinary declarations. The sidebar still uses a
broad service interface for shared app actions and inspector panels. A future
pass should trim that interface against more than one real presenter before
treating it as a stable extension SDK. There is no live replacement UI or
Android hardware verification in this pass.

## Author one tool without changing the app

Run the [triangle stamp example](../apps/demo/examples/triangle_stamp.rs):

    cargo run --locked -p canvas-demo --example triangle_stamp > triangle.svg

It loads only the example plugin, sends one actual normalized tap, and renders
the result. The [small provider](../apps/demo/examples/support/triangle_stamp.rs)
is also exercised by the composition tests. There are three pieces:

1. Give the persisted object a stable ID and validate its payload.
   Lower it to the shared renderer primitives. Do not name objects after the
   current packaging or menu.
2. Describe which inputs are needed in `Construction::captures` and turn
   completed inputs into an `ObjectDraft`. The construction adapter handles
   input, preview, history and optional post-commit adjustment.
3. Register the object and adapter through the same registrar used by
   built-in plugins. Opt into the wheel and/or sidebar through `surfaces()`
   only when wanted. The host can load your tool without editing either UI.

Start here for an ordinary tool. Add snapping features through
`GeometryProvider` or representation editing through `PayloadEditing` only
when the object needs them. These are native Rust composition examples, not a
runtime installation mechanism.
