# Shell icons

Symbolic icons default to the theme's readable secondary foreground.
Use hue for status, not categories: neutral when idle/off, green for connected
or healthy, yellow for pending/attention, red for an active fault, muted input,
or a destructive operation. State still needs a different glyph, badge or
visible label; color alone is not enough. Preserve the original artwork for
application icons and image thumbnails.

Normal theme icons prefer the theme's `-symbolic` variant when available, so
they render through the same palette tint instead of keeping theme-specific
colors. Contexts that opt out with `useBuiltInGlyph: false` keep the original
application, tray, notification and stream artwork.

The shared Icon uses Qt Quick Controls' icon tint instead of layering a shader
over an already-visible image. This keeps the same tint in the software renderer.
Run `python3 components/tests/run-icon-contrast.py` from the shell directory.
