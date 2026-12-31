# Canvas interaction and UX acceptance

Simple first, powerful on demand. A feature should work naturally with its default settings, expose expressive control when relevant, and remain responsive throughout the interaction. The explicitly approved brush menus are the visual and interaction reference, not a mandate to copy unrelated or unapproved menus. Use the existing Phenix Style and Ui controls wherever they fit.

## Required interaction contract

Record a concrete action, visible feedback, commit boundary, cancellation behavior and evidence for each interaction before accepting a tool. Use one backend and normalized event routes across Linux and Android. The domain owner maintains transactions, the host owns focus/occlusion/routing, and the contributing plugin owns the meaning of its commands and settings.

| Action | Expected feedback | Commit / cancellation |
| --- | --- | --- |
| Activate a tool or mode | Active affordance and relevant controls change immediately; ongoing operation remains understandable. | Change tool settings, not document history. Never silently commit canceled input. |
| Select a discrete reversible setting | Show selected state and the actual affected result, not a detached proxy where the live result is available. | Commit once on deliberate selection. No redundant Apply. |
| Drag a continuous document adjustment | Preview continuously on the actual canvas, keep existing content and view stable, and show the current value. | One transaction on release; cancel restores the last committed result with no undo or autosave entry. |
| Drag a tool preference | Update the actual tool preview or relevant controls as the value changes. | Persist preference independently of document undo; cancel restores prior preference. |
| Enter a precise value | Preview valid values, identify invalid input inline; preserve selection and text editing. | Commit on explicit acceptance or clearly defined completion; invalid input never commits. |
| Open contextual options | Anchor to the target, show relevant actions only; cascade in a distinct surface or use in-place back navigation if space is limited. | Opening, browsing and closing are not document edits. Dismissal preserves already committed changes and cancels active provisional edits. |
| Construct or manipulate objects | Show the next input, affected geometry or scope, handles, and continuous valid preview. | Commit one semantic step or gesture when complete; cancel removes provisional work without losing prior steps. |
| Undo / redo | Update the actual document, affordances and state promptly. | One gesture or semantic action is one undo unit; no history entries for selection, view or temporary preview. |
| Delete or replace data | Show target and consequence; prefer undo where reliable. | Confirm truly irreversible actions, not routine reversible edits. Never lose pending ink or unrelated data. |
| Background or long work | Keep interaction responsive; show relevant progress/failure and allow cancellation where meaningful. | Stage work outside the live input path; publish only a consistent completed result. |

## Presentation rules

- Primary controls must be discoverable without a documentation tour. Put frequently used controls and direct manipulation first; expose precise, rare or expressive options through progressive disclosure, not extra dialogs.
- Use semantic vector glyphs, clear selection/focus/disabled states and real control hit areas suitable for fingers (normally 48 logical pixels in Canvas). Do not rely on color alone for meaning. Geometry and artwork scope must be recognizable by outline.
- Use the existing theme tokens, spacing, grouped surfaces and joined corners. Respect light/dark appearance and host safe areas. Side-by-side cascades should have independent compact surfaces; fallback to back navigation when necessary.
- Keep the affected canvas visible where practical. Show visual choices in small thumbnails/swatches when useful, but preview the actual result on the actual canvas; do not make a detached preview or Apply dialog the only feedback.
- Prefer in-place feedback, stable controls, no layout jumps during a gesture, minimal animation, and nonblocking input. Match the user's chosen tool, input modality and intent; touch navigation must remain available by default.
- All actions need accessible names and coherent keyboard, mouse, touch and stylus behavior. Do not invent actions that work only on one operating system when shared behavior suffices.
- Default settings must be sensible; advanced options may be powerful and composable rather than hidden behind a restricted 'simple' mode. Keep authoring semantics and plugin dependencies independent of presentation.

## Review families

This is a review checklist, not a new approval register. Review each tool separately, and test combined/interdependent behavior. Use the actual inventory in [plugins/list.json](../plugins/list.json) and retain the release allowlist until explicit approval.

| Family | Action expectations to verify on top of the shared contract |
| --- | --- |
| Ink (pen, highlighter, fineliner, graphite, eraser) | Pressure/appearance preview, quick color and width, advanced pigment options, clear scope/mode glyphs, immediate reversible erasure and radius feedback; retain already approved behavior. |
| Notebook, page, sidebar and wheel | Anchor and cascade, direct paper color/pattern/spacing on the live canvas, use compact palette with expressive custom controls, predictable back/close, preserve pending ink, page identity and content. |
| Navigation | Pan/pinch/rotate smoothly, keep gestures separate from authoring, no document history pollution; preserve view and partial construction. |
| Selection and manipulation | Show selected/affected objects and scope immediately; live transformation/handles, exact cancel, atomic undo, predictable clipboard. |
| Geometry and construction | Clear semantic capture hints, actual geometry preview, reversible intermediate steps, snapping/constraints visible and adjustable, expressive advanced choices only on demand. |
| Layers | Immediate visibility/lock/reorder feedback; stable identity, explicit scope, no unintended editing of hidden or locked content. |
| Text, diagram and wireframe | Visible editing affordances, live layout and connections, nonblocking preview, explicit completion/cancel, preserve content during resize. |
| Media | Responsive loading/import feedback, live placement/resize, preserve original resource and identity; clear errors and cancellation. |
| Table | Direct cell/track selection, live but non-destructive resize, atomic multi-cell changes, structural actions behind explicit modes; stay deferred until approved. |

## Nice-to-haves (not release blockers by default)

- Hover or deliberate-hold previews where they do not conflict with touch or pen input; never rely solely on hover.
- Contextual presets, favorites, recent settings, eyedropper and precise channel entry when relevant.
- Subtle motion and optional tactile feedback that do not delay interaction or obscure meaning.
- Learnable keyboard shortcuts and efficient repeated operations; preserve simple default paths.

Promote a nice-to-have to required only for a documented use case or explicit product-owner feedback.

## Per-tool acceptance evidence

1. List intended actions and outcomes using the table above; include negative paths, interruption and undo where relevant.
2. Exercise real controls using common mouse/pen/touch scenario files on Linux and Android; test 4 KiB and 16 KiB Android emulator configurations where supported. Add render assertions on actual canvas pixels for display changes and state assertions for document integrity. Do not paper over platform failures with divergent scenarios.
3. Render ordinary and advanced states in light and dark themes, at normal and narrow sizes; inspect visual hierarchy, hit targets, overflow, and whether the canvas remains visible. Component previews are useful early evidence but not substitutes for full application renders.
4. Verify persistence/reopen and independent/interoperating plugin composition where the capability warrants them. Keep storage, cost and platform-specific work outside the live input path.
5. Present screenshots, action results, remaining flaws and a verified device build to the owner. Automated passes do not constitute user acceptance. Record approval/disapproval explicitly for each tool; do not modify approved interaction behavior or publish new tools to the release allowlist without approval.

See [interaction mechanisms](interactions.md), [plugin boundaries](plugins.md) and [device checklist](user-test.md).
