# Normal, Insert and Construct interaction contract

## Intent and authority

The dock exposes Normal (universal edit), Insert (painted content creation) and Construct (mathematical definitions and relations) as separate entry points. Reuse the existing selection plugin for Normal, rather than a second editing engine. Its command identity is independent of the label. The active insertion tool owns only its current draft; completed objects are edited in Normal. Draft handles and explicit confirmation are still supported. Do not steal a capture to edit an existing committed object: in particular, tapping a crossing with Point creates a point relation.

Normal tap selects visible, editable artwork or reference geometry. Expose actual mathematical handles, with a clear reference-visibility control. Point markers have priority at their visible handles; for coincident equivalent appearance/definition prefer the artwork and expose the definition in its properties or the construction-only scope. Retain the remembered artwork/construction/both filters for selection, and provide rectangle/lasso as region strategies, not independent construction modes. A stationary tap outside clears selection; drag from an existing handle edits, drag from empty space creates a region selection; secondary action opens the object's context menu. A pen hold, touch hold and desktop right-click resolve to the same context intent. Two-finger navigation does not commit a draft.

## Property editor

One Properties context action opens a nonmodal, content-sized panel. Providers describe typed properties, units, labels, validation and mathematical edits; core resolves the authoritative geometry, exposes current input constraints, previews the affected dependency closure and commits atomically. Use existing parameter widgets and measurement formatting rather than hardcoding shape IDs in Qt. Use the same path for numeric entry and drag handles.

For a line show endpoint coordinates, length, angle and reference endpoint. A shared independent point is free even when incident to several shapes. A point fixed by a parent, locked layer or explicit fixed-position relation is constrained. If both endpoints are independent, keep A by default and move B (allow choosing B or midpoint as a reference); if only one is independent, keep the constrained endpoint. If neither can move, length and angle are derived/read-only, with an explanation and parent navigation. The initial directed edit model does not silently solve arbitrary global CAD constraints or detach a relationship. A point on a curve may change its curve parameter, not leave the curve without explicit detachment.

## Persistent intersections

Capture exact named features plus seeds for both curves, not just the current crossing coordinate. Reuse the existing directed dependency graph, expanding relation inputs to multiple sources. Core provides feature resolution, topological reconciliation, cycle detection, transactions, dependency lifetime/remapping and preview; the point/relation provider chooses the mathematical relation and branch. Use the existing bounded curve intersection solver as a starting primitive, with branch continuity and finite-domain validation. Persist the selected branch and refine from the previous materialized solution, updating the seeds only on a successful transaction. Reject edits that remove the required branch rather than choosing an unrelated crossing or silently freezing/detaching it. Explicit detach makes a free point at its current position; deletion must disclose/remove or explicitly detach affected relations. A point at an existing independent point should reuse that identity for subsequent construction; a new intersection point depends on both parents and has zero independent degrees of freedom.

## Guide traversal

Project real pointer observations to a curve, unwrap the intended parameter interval and tessellate the retained interval by geometric error. Pressure, tilt and time may influence material, never the path of a guided stroke. Reversal trims by parameter; sparse observations with more than half a closed parameter turn between events are inherently ambiguous. A finite brush polyline approximates the analytic curve; keep a bounded error and never shortcut or silently truncate the interval. A future exact path representation can retain the analytic subcurve for compatible constant-width brushes.

## Acceptance workflow: adjustable slotted mounting plate

1. Construct a horizontal centerline and a vertical centerline, then a brace sharing the first line's right endpoint. Tap their crossing with Point to create a persistent intersection. Use that point as the center of a dependent circle.
2. Switch to Normal, tap the free shared endpoint and drag it. Both incident guides and the dependent crossing/circle must update, with a consistent preview and undo.
3. Open line Properties, enter length and angle, choose the reference endpoint, verify dependencies propagate. Repeat with both endpoints constrained: derived fields are read-only and explain why. Try a change that eliminates the crossing: reject atomically. Explicitly detach one constraint and repeat.
4. Insert the plate outline and two mounting holes. Construct a stadium/oval slot; trace its entire boundary with sparse, fast pen samples, including both caps, then reverse part of a trace. Compare analytic centerline distance and every chord's geometric error; verify pressure dynamics and preview/commit agreement.
5. Hide references for a clean render, select/delete only artwork, undo, copy the construction to an independent fragment and verify remapped dependencies and preserved shared identities.

The executable plate scaffold currently covers steps 1–2 for shared endpoints and transient intersections, and steps 4–5 for the painted outline/holes/slot and hidden references. Durable crossings, the property panel, creation-only routing and the full acceptance checks remain implementation requirements; do not mark those as tested by the scaffold.

## Coverage without replay duplication

One semantic scenario describes normalized inputs and assertions. Share an exact same-method replay across equivalent devices, with distinct pen dynamics retained. The matrix lists every declared device cell and marks shared replays; the gallery renders one image for a shared normalized sequence. Benchmarks measure each unique sequence rather than presenting aliases as independent timings. Native adapters independently prove mouse click/touch tap/pen tap, drag, context hold/right-click, double activation, modifiers, navigation and cancellation converge on their documented normalized intent. Distinct capture sequences (two taps vs drag), event dynamics and native routing are not equivalent merely because their final object looks alike. Later replace duplicated clean/guide gallery workflows with named checkpoints of one semantic scenario.
