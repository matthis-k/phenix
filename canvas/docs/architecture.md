# Canvas evolution: resources, placements and live content

## Current invariants

A document is a resource store plus an ordered collection of typed objects. Resource IDs belong to the document, not to a specific placement; identical MIME and bytes deduplicate. An object has a stable identity, transform, layer, opaque versioned plugin payload, and explicit resource references. Copying an object does not require copying the source bytes. Unknown object payloads remain intact. Plugins define behavior; the renderer consumes a closed graphics vocabulary. Derived geometry and raster previews are caches, never authoritative content.

## Review implementation: PDF frames and Saved Views

The first Media placement embeds an immutable PDF once per notebook page.
Independent frames persist their bounds, active PDF page, optional allowed
range, and marks in normalized PDF coordinates. A bounded Qt presenter
decodes visible pages and handles in-frame text and ink without putting a
decoder in the document or geometry engine. Its previews are disposable,
not the PDF source. Android page drawing uses PdfRenderer; Android PDF text
operations require API 35. Older Android can still show pages. Replacing
source text or OCR on image-only pages is not part of this reader.

In this first version the live reader is a screen presenter; retained scene
export and generic page thumbnails show the Media provider’s frame placeholder,
not the live PDF or its marks. Marks stay with their own PDF page and frame.
External destinations open only by explicit selection and are not fetched for
previews. Notebook-local Saved Views preserve the camera region, name, or
typed reference; PDF targets also carry the host page, placement and resource
identity. A missing placement is unavailable, not silently redirected.
Stable cross-notebook IDs, pane navigation and content-aware page views in
export remain future work.

## Generalizing bounded views

A PDF reader, audio player, or other stateful view should be an ordinary contributed object, not a special document mode, stroke variant, or top-level Android-only overlay. Several placements may reference one resource independently. Example: a PDF resource R, view A with page 12 and its own viewport, view B with page 83, each with its own frame. Audio source R may have separate placements with independent resume positions. Moving, resizing, hiding and deleting a view should use existing mechanisms. Deleting a placement does not implicitly delete its source.

Separate four kinds of state:
- Resource: immutable source bytes and identity; document-scoped, shared.
- Placement: object ID, transform, bounds, resource references, plugin-defined persisted state (page, local zoom, playback resume offset). Changes must be serializable and available after reopen.
- Interaction: capture/focus/hover, provisional seek, drag, selection; transient and scoped to a placement.
- Runtime: decoder handles, playback session, tile cache, outstanding async requests; disposable, tied to placement/visibility lifecycle. Playback clock ticks must not create undo entries or write the document every frame. Checkpoint meaningful resume changes; do not automatically start playback on document reopen.

Persist user-authored placement edits via ordinary editor transactions. Distinguish durable but non-history resume checkpoints from authored edits when implementing live views; undo must not roll the media clock backwards. Decide the exact policy with the first actual widget. Do not persist renderer objects, threads, Android views or file paths in payloads.

## Required capabilities before first live widget

Existing resource references and per-object payloads are sufficient to represent the examples, but current rendering and input contracts are not sufficient to execute them. Introduce only the concrete missing generic capabilities:
- A bounded local coordinate region with render clipping and hit testing. Distinguish outer transform handles from inside-view input; explicit focus/capture, release/cancel and multi-pointer arbitration. The surrounding canvas remains navigable. Annotations may use stable resource anchors (page coordinates) or placement-local coordinates; those are distinct choices.
- A read-only resource resolver accessible to the relevant provider, not a global file-path escape hatch. Current ObjectType::render is pure payload-to-primitives and cannot decode a shared PDF dynamically. Prepare/cache content through scoped runtime services rather than blocking drawing or doing I/O inside render/hit testing. Render output should have revisioned invalidation by placement/region.
- A lifecycle for per-instance runtime state: create lazily, suspend offscreen, cancel stale async work, release on deletion/unload/document close. Shared decoder/tile cache keyed by resource and parameters, independent resume state keyed by placement.
- A portable codec/service abstraction (PDF page rendering, audio playback, etc.) supplied by backend adapters; plugins consume capabilities, not Android APIs. Missing capability means unavailable content/placeholder with retained state.
- Document resource management UI (add, inspect references, explicitly remove unused). Resource removal must reject active references or explicitly reconcile them; undo and clipboard retain dependencies.

Do not add a generic Widget enum, separate privileged PDF code path, or universal interaction graph before a concrete use case requires it. A future first slice should be two PDF placements over one asset, independent page navigation and persistence, visible-only page decoding, shared cache, bounded pointer focus, and a regression demonstrating both view states survive save/load. Audio should then extend the same mechanisms, not introduce a parallel document model.

## Planned panes and cross-notebook references

A bounded content placement and a pane are different concepts. A pane is a presentation of a document or content location in the surrounding UI; it need not be a canvas object. Multiple panes may display the same notebook with independent navigation, selection and focus, or different notebooks side by side. Share one authoritative open document model per notebook, not independent mutable copies per pane. Edits propagate to all panes showing that document; each pane has independent viewport and gesture state. Separate document lifetime from pane lifetime: closing one pane must not unload a document still in use. Keep independent history per document and route actions through the focused pane/document; changing the active pane is not a document edit.

The current Editor and Android Session combine document and viewport/selection state and the host holds one open session. Before implementing split panes, separate these responsibilities at the relevant boundary. Avoid splitting every subsystem speculatively. Derived geometry and resource caches can be shared across panes, with viewport raster caches scoped to a pane. Expensive runtime work must be visibility-driven and cancellable.

### Addressable locations and navigation

Use a stable notebook identity independent of filename/title, with document-local object and resource IDs qualified by notebook identity. Keep the following concepts distinct:
- A target identifies a durable location: a notebook/canvas region, an object, or a plugin-defined resource location (PDF page + page coordinates, audio timestamp, etc.).
- A bookmark or waypoint is a named, saved target. A canvas waypoint captures a viewport in document coordinates (center/extent or region and intended zoom); reopening on another screen should fit the saved region predictably rather than restoring raw device pixels. Bookmarks may have stable IDs so links to them survive renaming and moving the bookmarked region.
- A link is a reference to a target or bookmark, not a new copy of content. It can be placed on the canvas, attached to existing content, or listed in a panel. Links may point within the current notebook or across notebooks.
- Navigation is a caller-selected policy: jump in this pane, open in another pane, or create a new pane. The policy is not part of target identity. Back/forward history is local to each pane; following a link does not create document undo entries.

Common target resolution and validation should be shared. Plugin-specific location semantics should be extensible via contributed resolvers, not a closed object-kind enum with a custom escape hatch. Resolve missing notebooks/resources/objects/bookmarks explicitly and preserve unresolved references; never silently redirect to a different item. Notebook rename/move must not break links. Define fresh identity on an explicit independent notebook copy and handle duplicate imported identities before implementing cross-notebook links. Embedded resources remain self-contained by default; cross-notebook links do not imply copying assets or unrestricted access to another notebook. Backlinks can be derived from declared references rather than separately authoritative state.

### Example journeys

- Open a textbook notebook in a right pane while writing in a left pane; pan and zoom independently. Two panes showing the same notebook observe the same edits.
- Save the visible proof as a named waypoint. Link to it from a note elsewhere on the infinite canvas or in another notebook; open the target beside the note instead of losing the current reading position.
- Link directly to a PDF page/region. Opening the link can present a new reader instance over the same resource, without changing an existing reader's page. Moving that reader does not move the source-page anchor.
- Link to an audio timestamp; navigation seeks the relevant view without automatically starting playback.

### Explorative navigation as the primary use case

References support a natural thinking process rather than a file-management workflow. A user studying a proof or designing a system can capture the current view, name it later, add a reference near related notes, follow it without losing their working position, branch into a separate pane, and return to the exact previous location. Prefer a small contextual capture/link action and an inline destination picker over modal sequences requiring the user to leave the canvas. Offer a lightweight preview and distinguish opening a reference from editing it. Back/forward should preserve spatial context (including zoom); explicit bookmarks should be more durable than transient navigation history. Creation and following should work equally for canvas regions, object references, and plugin-provided resource anchors. A link graph/backlinks/overview may support rediscovery, but must not be required for ordinary navigation. Avoid forcing a particular knowledge-management methodology or a separate link editing mode for every visit.

### Optional assistant integration

If an AI assistant such as ChatGPT is added, treat it as an optional plugin/service consuming the same addressable locations and user-selected context across panes and notebooks. References should remain navigable and attributable to original sources; an assistant may return links or proposed edits through ordinary mechanisms. Pane visibility does not authorize sending notebook content to a remote service; explicitly scope external access and disclose what is sent. The assistant does not own navigation, identity, resource storage or the document model. Assistant integration and cross-notebook panes are not implemented.

## Performance policy

Static geometry caches are bounded, keyed by immutable payload identity and style, independent of placement transform. Derived data is evictable and never persisted as canonical state. Only affected container layouts are reconciled. Keep rendering work proportional to visible/changed content, not notebook size; runtime widgets should invalidate their own regions rather than force entire scene regeneration.

### Document named colors

Document swatches have stable, exact keys and separately editable labels.
Changing the active swatch map never rewrites paint, and missing keys use a
stroke's authored literal RGB fallback. Keys are not inferred from color,
position or theme. The Ink provider opts in for its single primary paint
channel; legacy/literal strokes do not carry a key. Portable/export and native
contact output resolve at the scene boundary. Only objects whose resolved
RGB changed need new committed render groups.

Copy/paste preserves an ink stroke's key and fallback, not the source
document palette. The destination resolves only the same exact key when
present. Otherwise it keeps the original fallback and remains unresolved
until that key exists; paste never creates, overwrites, or guesses swatches.

### Multimedia placements

The Media plugin uses one retained, resizable placement for audio, video, YouTube, and HTTPS raster references. Local audio/video use the existing notebook asset store; local still images keep the existing native artwork/import path. Remote cards store canonical descriptors, not downloaded bytes or browser state. PDF and multimedia share the Qt frame placement layer (transforms, paint-order among live frames, and tablet exclusion). Playback and animation are view state, not document undo.

The player only opens a vetted temporary file after Play and never streams notebook-supplied media URLs. The web image loader runs only on Load, disallows redirects and nonpublic destinations, and caches validated bounded raster bytes in a private temporary directory. GIF animation has a separate play control. A YouTube card stores only its video ID. Arbitrary web pages are not supported. The desktop WebEngine dependency is optional and is never part of the Android package. As with the PDF live presenter, the document can persist and edit the frame geometry, but Qt-only playback and live web images are not captured by retained-scene export.

YouTube frames use the official embedded player on Android, with the installed application ID in the HTTPS referrer and a separate player viewport of at least 200 × 200. Only **Play here** creates the WebView; a covered, rotated, offscreen, or backgrounded player closes instead of floating over the notebook. On desktop Qt builds with WebEngine Quick, the same action instantiates one off-the-record embedded player in the Qt frame. The desktop HTML wrapper is generated from a validated video ID and identifies the application using its own HTTPS base origin. Builds without the desktop module use the browser fallback. The existing thumbnail cache is shared across both backends. Canvas never downloads or caches the video stream itself. Explicit add and **Paste as video** fetch only title and thumbnail; the device-only cache is keyed by video ID. Opening a notebook reads cached metadata without contacting YouTube, and an uncached existing frame offers **Load preview**.

Frame contributors are composed through the trusted frontend profile's
`frames.<plugin>` slots. The shared [frame presenter library](../plugins/frame-ui/README.md)
owns only placement and UI routing. Media's Qt runtime and Android source overlay
are owned by Media. No Media-specific method is added to the canvas surface for
new frame controls, and the Rust core and notebook schema are unchanged by this refactor.

### Page and frame layer stacks

A notebook page is the root editing scope. A freeform frame is an ordinary placement
from the Layers plugin whose child layers form a separate scope. Layer IDs stay
document-unique; layer names can repeat. The owner and its local stack are saved
with the page, while editing focus is session state and starts at the page on reopen.
The document validates scope ownership and disallows cross-scope geometry links.
Parent layer visibility and locks apply to descendants. Shared hit testing and
snapping use the active scope; artwork in other scopes remains on screen.

Use **Frame** in the Tool Library to drag a frame, or **Add frame** in Layers.
Under **Select**, tap a frame border to enter. The blue border and the Layers
title show the active scope. A tap outside or **Page** in Layers exits; neither
swaps the notebook page nor moves the camera. Normal ink input does not switch
scope when it crosses a border. At the parent scope, dragging the border moves
the placement and its contents. This pass does not clip paint at the frame edge
or copy a whole frame with its layer stack. Existing media and wireframe
placements retain their existing specialized content.

**Frames collection.** Notebook → Frames shows placements on the current page
and named saved shortcuts elsewhere in the notebook. Providers contribute index
types and creation actions through the same frontend registration as frame
presenters; the shared sidebar does not interpret PDFs, media, or diagrams.
Index names are placement metadata, not media source titles or diagram source.
Reveal adjusts the camera. Duplicate stays in the source parent stack, preserves
nested drawing-board layers with new IDs, and shares immutable document resources.
Saved view copies duplicate the destination rather than create live nested
viewports. Frame placement lists are page-local.
