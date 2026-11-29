# Portable spatial notebooks — design proposal

Status: proposed, not implemented. This extends the current single-canvas
Document/Asset model without committing to its experimental serialization.

## Goals and model

One notebook can be a single empty infinite canvas or an organized publication.
A notebook is a collection with stable identity, ordered page references, and
a published entry destination. A page is an independently navigable scene
with an optional finite extent; an infinite canvas is not a different format.
Nested notebook sections are optional organization, not a restriction on links.

Keep these concepts distinct:
- Content: plugin-owned typed payload with stable identity, schema, declared
  resource and content references, optional portable representations.
- Placement: identity, parent scene, transform, bounds, ordering, local
  presentation settings, reference to content. A page portal is a placement
  whose target is a scene or destination. A page itself is not duplicated.
- Resource: immutable bytes and media metadata, content digest for integrity
  and deduplication; original PDF/image/video/etc. retained once. Resources
  can have stable logical IDs independent of their byte revision.
- Destination: page ID plus optional object/region selector and framing
  policy; named bookmarks are persistent destination records. Use world
  bounds and fit/padding rather than a device-specific screen coordinate.
- Relation: directed typed link (navigation, citation, annotation, association)
  independent of drawing edges or ownership; plugin-defined relation types
  possible. Core owns resolution, validation, reference enumeration, lifecycle.
- User/session state: current camera, selection, playhead, navigation history,
  transient widget state; not automatically published as authored state.

One default page and existing quick pen workflow should be frictionless.
Promote the same document to a multi-page notebook when needed. Page order
and link graph are independent. Links may form cycles, but live rendering
must have recursion limits, visited IDs and cached thumbnails. Separate a
link, a live view of the same content and an independent copy in the UI.

## Media and annotations

Current media plugin stores the source and raster previews as assets and
places PDF preview pages vertically; import is deferred from active tools.
Replace permanent full-page raster duplication with lazy resource-backed views.
A PDF asset is stored once, with page selectors and normalized page-coordinate
annotation layers. A page placement may show one page, a page range, or a
scrolling reader; multiple placements can reference one PDF and shared
annotations. View-local annotations are explicit alternatives, not automatic.
Ink drawn on the outer canvas remains outer-canvas ink unless entering an
annotation context. Preserve text search/selection, PDF page dimensions,
rotation, and original bytes. Generated tiles and thumbnails are caches,
not required source data. Exports may include vector PDF annotations when
supported; full original PDFs may contain more pages than the visible excerpt.
Warn on sharing excerpts and provide explicit sanitized extraction/redaction.
Use existing PDF libraries or Qt PDF after checking Android/desktop parity.

## Sharing

Native editable share: one .phenix (working extension) portable snapshot.
Start with a fresh SQLite file using existing rusqlite; use typed records,
separate resource blobs and explicit references, lazy resource access.
No live DB/WAL copying, no user caches, credentials or unrelated history.
Compute closure from explicitly selected pages or full notebook. Traverse
ownership and mandatory references with a visited set. Optional navigation
links outside the selection are reported; user can include targets or retain
external/dangling link placeholders. Never silently include unrelated content.
Validate missing resources and capabilities, and show size and dependency
report before export. Use transactional fresh snapshot construction and
integrity verification. Consider ZIP manifest + content-addressed assets as
a transport representation if warranted by interoperability, not a second
canonical model. Provide deterministic unpacked record/asset representation
for Git-backed sync, not merging SQLite bytes.

Native recipient: open file directly in installed Phenix, including original
media and declared widget state. Missing plugins must preserve opaque content
and render a safe standard fallback with a capability notice. No automatic
native plugin installation or execution from an attachment. Chat applications
may attach unknown files without preview; they are not expected to run Phenix.

Reader export: self-contained HTML using trusted viewer JS/CSS and generated
SVG/raster/semantic representations, with page navigation, search, viewport
links and portable widgets. Browser compatibility and file:// restrictions
must be tested; no network by default. Hosted viewer is optional, explicit.
PDF export: static reading sequence or selected frames, named destinations
and hyperlinks where supported; attach source resources only on explicit request.
PDF is not a replacement for editable/interactive native share.

## Generic interactive content

Treat widget definitions, initial/published state, input/output port schemas,
rendering and runtime as separate concerns. Plugins may contribute trusted
native implementations or declarative portable representations. Use one
content/placement mechanism for built-in and third-party widgets. Prefer
declarative controls/plots and pure data transforms first; evaluate H5P,
Jupyter MIME bundles/widget state, Vega-Lite, and standard HTML widgets as
interchange adapters. Generic sandboxed web/Wasm runtime can be added later
only with scoped resource access, validated messages, time/memory limits,
network/file/device denied by default and explicit permission UX. No native
code from received files. Unsupported runtime shows static preview and data
rather than disappearing. Do not promise arbitrary notebook kernels can run
offline. Reader interactions are local until saved as a new copy or explicitly
committed; authored widget state is distinct from recipient state.

## Navigation and performance

Use object/region anchored destinations with fallback world bounds. Jump
across canvases or zoom to a region of the current canvas; maintain back/forward
history. Portal cards show cached previews until visible/activated; optionally
allow inline pan/zoom in a bounded viewport with explicit focus arbitration.
Invalidate previews by content revision and size class. Render only active
and visible regions; page/asset loads should be lazy, memory and decode budgets
bounded. Large PDFs use tiled multiresolution rendering, not eager page images.

## Milestones

1. Page IDs, ordered notebook index, scene-local layers/objects, destinations,
   navigation history, one-page default and cross-page links. Validate
   reference integrity and roundtrip across save/load.
2. Resource-backed image/PDF placements, shared PDF annotations, page ranges,
   document reader and spatial layout. Verify opening on another machine
   with source files deleted and no network; dedup repeated placements.
3. Portable snapshot export, dependency closure, privacy report, plugin
   fallbacks, offline native viewer/read-only mode. Test cycles, missing
   dependencies, partial notebook sharing, malicious packages and budgets.
4. Browser reader export with interactive navigation and a static PDF export;
   verify desktop/Android browsers and offline behavior.
5. Typed declarative interactive content, persistence and portable fallback;
   add constrained runtime adapters only after security and capability review.

## Relevant foundations

- JSON Canvas: https://jsoncanvas.org/ (spatial nodes/edges)
- tldraw: https://tldraw.dev/sdk-features/persistence (document vs session)
- EPUB 3.3: https://www.w3.org/TR/epub-33/ (publication resources/navigation)
- IIIF Presentation: https://iiif.io/api/presentation/3.0/ (media views)
- W3C Web Annotation: https://www.w3.org/TR/annotation-model/ (selectors)
- Jupyter: https://nbformat.readthedocs.io/en/latest/format_description.html
- H5P: https://h5p.org/documentation/developers/h5p-specification
- SQLite snapshot: https://sqlite.org/backup.html

No one format provides the full desired product. Use standards for interchange
and adopt their concepts; do not force custom geometry and plugin semantics
into unsuitable schemas.
