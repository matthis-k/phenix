# Diagram mode

Choose **Diagram** from the sidebar or the tool library. The default dock includes
it; existing custom docks can pin it. Drag on blank canvas to place a node. Use
the shape setting for a box, rounded box, decision diamond, UML class, or state.
Drag a node's body to move it. Drag between compatible midpoint ports to create
a connector. A release away from a port does not create an object.

For handwriting or drawing, switch to any Canvas brush. The **start** of a stroke
decides ownership: inside the actual outline on the active layer, it belongs to
that node. Even ink that later extends past the outline keeps its exact relative
position. Outside-started strokes do not attach, even if they cross a node.
Moving a node moves its ink and reconnects its arrows. Drag a selected node's
corner to resize, or use **Fit to content** in Diagram settings. Neither operation
stretches or moves the existing ink. **Remove node** deletes its ink and incident
connectors; **Remove connector** deletes only the connector. Undo restores them.

Use Diagram settings for typed labels, UML member lines, palette color and an
optional linked document swatch. Label glyphs use portable outlines (Latin glyphs
and common punctuation); the original Unicode remains in text export.

## Mermaid

Paste source in **Import Mermaid**. This implementation supports bounded subsets
of [flowcharts](https://mermaid.js.org/syntax/flowchart.html) (box/round/choice,
directed arrows and edge labels), [class diagrams](https://mermaid.js.org/syntax/classDiagram.html)
(class labels, members, common relationship markers, multiplicity), and flat
[state diagrams](https://mermaid.js.org/syntax/stateDiagram.html) (start/end markers,
plain states and labeled transitions). It does not evaluate scripts or HTML.
Unsupported constructs are rejected with a useful diagnostic without changing
the board. Nested/parallel states, stereotypes, namespaces, other notations such
as sequence diagrams, and Mermaid-specific styling are not implemented. The
automatic layout is deterministic, not a general obstacle-avoiding router.

**Export Mermaid** copies the drawing's graph and typed labels on the active
layer. Mixed notation layers expose separate export actions. It does not try to
recognize handwriting or preserve exact Canvas positions, ink, color or port
choices. Save the Canvas notebook for the exact design.

The plugin owns geometry, port names, node hit testing, resize and ink-fitting
policy, gestures, label paths, palette binding, notation parsing and layout. Core
owns transactional freeform container reframing, ink, and geometry binding.

## Mermaid frames

From the Notebook menu choose **Mermaid frame**, or long-press on the
canvas with supported Mermaid in the clipboard and choose **Paste as
diagram**. The frame keeps the original text. Switch **Diagram / Source**
and **Apply** to validate an edit; an error leaves the last saved diagram
intact. **Detach copy** makes a separate set of editable native nodes and
connectors while retaining the source frame. The existing Diagram tool's
**Import Mermaid** still places editable objects directly.

In **Diagram**, choose **Edit labels** and tap a node to edit it visually.
Applying the label regenerates equivalent Mermaid text in the same frame
and normalizes its syntax/formatting. Switching to **Source** shows that
text. To edit relationships or syntax directly, use the Source editor.
