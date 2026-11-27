# Canvas evolution: resources, placements and live content

## Current invariants

A document is a resource store plus an ordered collection of typed objects. Resource IDs belong to the document, not to a specific placement; identical MIME and bytes deduplicate. An object has a stable identity, transform, layer, opaque versioned plugin payload, and explicit resource references. Copying an object does not require copying the source bytes. Unknown object payloads remain intact. Plugins define behavior; the renderer consumes a closed graphics vocabulary. Derived geometry and raster previews are caches, never authoritative content.

## Planned bounded views (not implemented)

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

If an AI assistant such as ChatGPT is added, treat it as an optional plugin/service consuming the same addressable locations and user-selected context across panes and notebooks. References should remain navigable and attributable to original sources; an assistant may return links or proposed edits through ordinary mechanisms. Pane visibility does not authorize sending notebook content to a remote service; explicitly scope external access and disclose what is sent. The assistant does not own navigation, identity, resource storage or the document model. No assistant integration, panes, or bookmarks are implemented yet.

## Performance policy

Static geometry caches are bounded, keyed by immutable payload identity and style, independent of placement transform. Derived data is evictable and never persisted as canonical state. Only affected container layouts are reconciled. Keep rendering work proportional to visible/changed content, not notebook size; runtime widgets should invalidate their own regions rather than force entire scene regeneration.
