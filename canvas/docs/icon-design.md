# Canvas icon design

The active Qt shell uses an original, Material-inspired rounded outline family. Navigation and dialog chrome use the shared QML glyphs. Tools and construction modes contribute their own paths through their existing plugin descriptors; the host does not select artwork by tool identifier.

Design on a 24 × 24 grid with a rounded two-unit outline, generous negative space, and one recognizable silhouette. Test the vector at its real slot size, not only enlarged. Use secondary marks sparingly, for example construction handles, mode modifiers, or the ink nib's breather hole. Construction diagrams use a lighter guide outline and a stronger accent for the input method.

For brushes, make the working end the primary silhouette. A fountain nib, exposed fineliner needle, broad marker chisel, or sharpened graphite cone should still identify the tool if the colored mark is hidden.

Brush outlines stay neutral. A brush may contribute a separate filled mark attached to its tip, rendered in the brush's own selected color. Keep the four tip and mark silhouettes distinguishable without color. These vector assets do not set control hit targets, layout, or tool state.
