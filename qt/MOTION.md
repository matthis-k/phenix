# Phenix motion
A motion palette is the equivalent of a color palette: choose a semantic role,
not a new easing curve at every use site.

| Role | Default | Use for |
|---|---:|---|
| Feedback | 100 ms / OutQuad | Hover, active ink and short positional feedback |
| Change | 160 ms / InOutCubic | Small reversible value or position changes |
| Disclosure | 220 ms / InOutCubic | Inline details and sections |
| Panel | 320 ms / InOutCubic | Larger panel movement |
| Enter | 160 ms / OutCubic | Decelerating entries |
| Exit | 120 ms / InCubic | Accelerating exits |

Durations are Phenix defaults, not exact Material 3 values. The intent is
Material 3 Standard's restrained, predictable movement without overshoot.
The app may supply its own MotionPalette; zero duration or reduced motion
settles a disclosure immediately.

```qml
import Phenix.Style

DisclosureFrame {
    expanded: detailsButton.checked
    restoreFocusTo: detailsButton
    DetailRow {
        width: parent.width
    }
}
```

The header stays outside this frame. The body is clipped by a single reveal,
follows the same layout geometry, stays painted until closed, and stops
accepting input as soon as closure begins. Do not separately animate its
implicit height or a parent height derived from it. Give the primary body
a stable implicit height and one sizing root. App-specific visibility
such as password entry, permission loss, and destroyed models should still
take precedence over keeping content painted for the transition.

```qml
MotionNumberBehavior on x { role: MotionPalette.Change }
MotionColorBehavior on color { role: MotionPalette.Feedback }
```

For unusual motion, pass a role, explicit duration or easing to the numeric
adapter (or supply a Bezier control-point list). Reduced motion remains in
effect even if a duration is explicitly overridden. Keep lifecycle and
input handling in each component, not in the palette.

Phenix Shell adapts the existing animation multiplier once in Config. The
disclosure is used for Network, Bluetooth, audio routing, section bodies, and
the launcher tree's outer reveal. The launcher tree's internal orchestration
and the rest of the shell's animations remain app-specific.

### Painting boundary

A disclosure always clips its body to the current viewport. On Qt Quick's
software backend only, while moving, the body is composited as a single layer
before applying that clip. Transformed shapes are then clipped as image pixels
rather than painted individually into the shrinking viewport. Steady states,
reduced motion, and the GPU path do not allocate that extra layer. Keep the
body size stable during animation; animate the viewport, not its contents.
