# Wireframe

Wireframe is for designing other UIs, not running interactive prototypes.
Drag on a blank part of the canvas to create a screen, or open the tool
settings and choose **Settings preset**. Tap a component or choose its
row to select it. Use **Add** actions to compose columns, rows, cards,
boxes, labels, fields, buttons, sliders and toggles. Drag the right handle
to reflow the screen without changing its height, or the corner for both
dimensions. The component tree is saved and edited with normal Canvas undo.

Width and height are **Hug**, **Fill**, or a fixed pixel value. Containers
also define padding, gaps, wrapping and alignment. The plugin uses Taffy's
Flexbox layout, Canvas vector rendering and the Text plugin's neutral label
shaper. Pressing the drawn widgets never activates an app or prototype.

**Import Figma JSON** accepts the JSON for one selected horizontal or
vertical Auto Layout frame (direct node or a single-node API response).
It imports spacing, supported sizing, and editable placeholders. Common
control names (e.g. `Slider / Brightness`) become presets; style, imagery,
absolute overlays, free-positioned roots and interactive behaviour are
not imported. This is a local JSON import, not a Figma sync integration.

**Corners**, **Fill color**, **Border color**, and **Text color** edit
the selected component (or screen). Enter a six-digit hex color, or leave
blank for the neutral default. **Margin** is the space outside a component;
**Padding** is the container's inside space. Both accept one number,
vertical/horizontal, or top/right/bottom/left. The screen's outer size is
set separately.

For agent handoff, select the screen and choose **Copy design spec**. This
copies versioned JSON with the editable component tree, authored style
and layout rules, and the resolved rectangles and colors at the current
width. It does not execute or export prototype interactions. Use Canvas's
normal page export for a visual reference alongside the spec.

Select a screen or component to open its properties in **Quick Settings**.
Creating a screen or adding a component selects it immediately. Edit a
field and press Enter/Done to apply to that selection only. Changing a
component does not change the default for new components. Blank space
deselects the component and hides its property values.

Use the canvas context menu to paste a copied design spec back as an editable
wireframe, or paste supported Figma Auto Layout node JSON as a neutral wireframe.
Other clipboard text stays available as text. Paste uses the authored component
tree, not the handoff's cached layout, and is one undoable operation.
