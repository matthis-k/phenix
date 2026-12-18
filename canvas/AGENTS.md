# Agent guidance

This repository owns the document model, plugin composition, tools and input behavior. Check phenix-qt-lib and phenix-plugins for shared contracts.

## Issues and pull requests

- Answer questions directly. Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread.
- Report bugs and feature requests in issues with the expected outcome. For bugs, comment there with reproduction evidence and the cause or remaining uncertainty.
- Branch from verified `dev`. Open a PR to `dev` for a concrete diff. Link issues with `Refs owner/repo#N`. Keep review fixes on that PR. Report checks and gaps.
- Local work can proceed offline. Follow the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) when publishing. Merge only with delegated authority. Keep issues open until acceptance on `main`.
- Before promotion, [reconcile documentation](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#reconcile-documentation). Squash topics into `dev` and releases into `main`. Merge `main` back into `dev` normally.

## Architecture rules

- Do not add built-in semantic object types or tools to core. Standard and external contributions share the same contract.
- Use open traits for open behavior; use closed enums only for intentionally closed protocols. Avoid enum-plus-Custom dispatch wrappers.
- Reuse the standalone Phenix plugin foundation; no parallel lifecycle or registration framework. No FBP/agent dependencies.
- Avoid forcing optional capabilities into a universal trait; prove interoperation with independent plugins before generalizing.
- Keep semantic payloads separate from render caches and retain unknown payloads during round trips.
- Keep note-taking responsive; no storage or expensive widget execution on the live input path.
- Test actual behavior: core-only composition, external plugin symmetry, transactional rollback, preservation with absent providers.
- Keep documentation concise and central. Add implementation details in code only where non-obvious.

## What ought to be a plugin

- A plugin is a capability or cohesive family that has a reason to be enabled, omitted, or replaced as a unit. One plugin can contribute several tools, object providers, mathematical adapters, and workspaces.
- Use internal modules for variants that share an authored model or implementation invariants and normally ship together. Do not create a plugin for every tool, setting, file, renderer primitive, or toolbar category.
- Put domain behavior and replaceable UI policy in ordinary contributions. Put document integrity, routing, lifetime, authority, storage transactions, and rendering contracts in core or the host. Put defaults and activation choices in composition, not in special cases for a bundled provider.
- Tool plugins opt into surface capabilities independently. A presenter owns its layout, visuals, and local gestures; it consumes shared commands and settings rather than owning tool state. The host arbitrates input, canvas occlusion, focus, and component lifetime.
- A bundled plugin must use the same registration and service contract as a replacement. Preserve stable object/tool IDs and keep documents round-trippable with absent providers. Do not make a larger plugin “generic” by leaking its private model into an unrelated provider.
- Require executable evidence for a new boundary: resolve the family in isolation when practical, exercise an independent consumer or replacement, and show that omission does not break unrelated work. If the second use case is hypothetical, keep a module before introducing a public extension protocol.

See [Canvas plugin families](docs/plugin-families.md) and [frontend presenters](docs/frontend-presenters.md).

## Interaction rules

- Stylus creates and edits; touch navigates by default, with opt-in finger drawing. Ignore incidental touch while a pen stroke owns the gesture. Never commit canceled input.
- Pan/pinch preserve partial construction. Two-/three-finger taps undo/redo only if short, stationary and uncanceled; undo pending construction before undoing committed objects.
- Shape tools specify semantic capture steps. Use the minimum necessary strokes, immediate valid previews, visible next-step hints, optional adjustment after creation, and a reversible pending state.
- Reuse object-local handles and transform mechanics for construction and editing. Do not encode tool identities in the host.
- Keep common parameters and palette in the dock. Prefer direct manipulation, compact anchored popovers, visible affordances, and accessible labels. Preserve tool settings and palettes independently of document history.
- Verify interaction paths on real input when possible; distinguish automated tests from tablet usability validation.
- Input bindings are data mapping normalized physical signals to ordinary registered tool IDs and command payloads. Defaults, custom bindings, hold, toggle and action use one resolver; no tool-specific event branches. Latch a gesture's tool until lift/cancel to preserve preview and commit symmetry.
- Structured objects contribute generic canvas controls and stable layout slots. Keep cell/track commands in their plugin; core owns attachment, transforms, hit routing and transactional previews. Resizing must preserve content size unless stretch was explicitly selected.
- Object editing controls use shared hoverable segment targets, point targets, and normalized directional gestures. Only editing tools opt into object controls. Keep transient control mode state out of document history; reveal destructive track actions only in explicit structural mode.
- Keep retained scene geometry independent of the transient pointer overlay. Reuse immutable payloads across history, send only changed render groups to the platform, and keep routine disk serialization outside the editor lock. Avoid rebuilding committed content on every stroke frame; invalidate caches on view or paint-order changes and preserve exact vector fallback for edits.
- Dry pigment uses spatial deposition, pressure-controlled contact and paper tooth, not elapsed time or a solid underlying outline. Bound work without resampling already deposited grain. Keep broad-phase hit bounds conservative and invalidate on object changes. Scene delta consumers must request a full snapshot after reset.

- Device adapters normalize pointer samples and report optional sensor channels honestly. Brush material logic and stored pigment parameters are backend-independent; never branch on device models in a brush. Dry pigment accumulation is spatial, bounded and independent of timestamps.

- Incremental gesture streams transfer only new samples; tool previews may reuse prior hidden objects within the same gesture. Full fidelity is retained at commit. Row panels expose opaque actions, selection-editor activation is capability-based, and imported editable objects use existing shared adjustment handles.

- Long-press context menus are optional tool-contributed commands rendered at the pointer. Clipboard fragments preserve semantic payloads, resource references, paint order and descendants. Cut/paste are transactional; copy does not enter document undo history. Providers remap opaque asset references rather than core inspecting payload fields.

- Table cell ranges are transient plugin state over stable track identities; row/column headers and area dragging select cells without modifying document history. Alignment is one atomic transaction across all selected cells. Tool-contributed touch targets coexist with finger navigation without host-specific table logic.

- Tool discovery is independent of shortcut configuration: all registered tools are searchable, and defaults are ordinary pins. Optional context providers can contribute globally routed actions on deliberate holds; pen drawing does not invoke global menus. Region hit testing, selection roots and bounds are shared core mechanisms, with rectangle/lasso selection behavior in plugins.

- Global context providers compose into routed sections, with local active-tool menus taking precedence. Preserve provider identity for every action; platform code only renders the returned sections. See docs/interactions.md for the shared plugin interaction contract.

- Preserve resource identity independent of placements. Stateful views are future ordinary plugin objects with separate persisted instance state and disposable runtime state. Do not implement speculative widget APIs; see docs/architecture.md for the required extension seams. Keep derived geometry caches bounded and avoid unrelated layout reconciliation.

- Notebook titles are local presentation metadata, separate from stable file identities; media preparation runs off the UI thread. Row action panels remain nonmodal and refresh from plugin descriptors. Navigation previews reuse the retained raster and redraw exposed areas, followed by an exact vector redraw at release.

## Code review

For Rust and Qt QML changes, apply the [Phenix quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
Trace a tool change from intent to commit or cancellation. Keep tool behavior in plugins, document history in the domain owner and transient visual feedback in the view.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
