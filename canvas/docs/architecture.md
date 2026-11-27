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

## Performance policy

Static geometry caches are bounded, keyed by immutable payload identity and style, independent of placement transform. Derived data is evictable and never persisted as canonical state. Only affected container layouts are reconciled. Keep rendering work proportional to visible/changed content, not notebook size; runtime widgets should invalidate their own regions rather than force entire scene regeneration.
