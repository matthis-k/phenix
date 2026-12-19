# Shell spacing

Use `Config.spacing` by relationship rather than choosing an isolated value.

| Relationship | Token | Logical px |
| --- | --- | ---: |
| Label and subtitle/value in the same group | `textPair` | 4 |
| Adjacent compact rows or status indicators | `itemStack`, `statusGroup` | 4 |
| Controls that act together | `inlineGap` | 8 |
| Content to the enclosing row, or within a section | `rowInset`, `sectionInset`, `sectionContent` | 8 |
| Icon, label and trailing action within the same row | `rowContentGap` | 12 |
| Launcher card insets | `launcherInset` | 12 |
| Separate sections and dashboard page edges | `sectionGap`, `panelInset` | 16 |

- Align the rightmost visible element to its own row or header. Nesting can
  inset the row, but should not add another trailing margin within it.
- A toggle's track stays put when its state changes. A stable value label
  belongs beside or above its control, not on the moving thumb.
- An absent hint, badge or action should take neither width nor gap. Reserve
  width when something genuinely needs it, such as a slider value that changes
  digit count. Size small controls to their content; let the main label flex.
- Test narrow and wide layouts, empty and populated groups, active and inactive
  controls, and repeated state changes. Keep hit regions and focus behavior
  independent of visual spacing.

## Semantic containers

Prefer `SemanticColumn` for one group of settings/rows and `SemanticRow`
for controls that act together. Mark a different sibling relationship when
needed:

```qml
SemanticColumn {
    group: SemanticColumn.Sections
    DashboardSection { /* ... */ }
    DashboardSection { /* ... */ }
}
```

`Compact` groups dense rows; `TextPair` pairs a title and helper text;
`Sections` separates dashboard sections. `SemanticRow.LabelAndAction` gives
labels room next to trailing controls. Distances come from `Config.spacing`;
there is no tree-depth multiplier, synthetic spacer, or relayout script.
The standard Qt layout owns sizing, mirroring and the exclusion of hidden
children. Keep pane insets and right-edge alignment separate. Use the
`gapOverride` escape hatch sparingly (negative restores the semantic default).

Run the geometry checks with
`python3 components/tests/run-semantic-containers.py --qmltestrunner qmltestrunner`
(from the shell config directory). The render script in the same directory
captures all seven dashboard tabs in overview and detailed modes and five
launcher states. It uses Qt offscreen windows with synthetic service inputs,
not a hardware or compositor test.

## Style settings

The layout uses a fixed 4-logical-pixel unit; density selects gaps on that
grid rather than changing the unit. Insert related elements close together,
and use progressively larger gaps between sections.

| `Config.styling.density` | Inline gap | Section gap |
| --- | ---: | ---: |
| `compact` | 4 | 12 |
| `standard` (default) | 8 | 16 |
| `roomy` | 12 | 24 |

`Config.styling.radius` is independent of density. The effective surface
radius uses the nearest nonnegative multiple of 4; 0, 4, 8 and 12 are the
reviewed presets. The branch default is 12. Small controls bound their
painted radii to their own geometry. Internal stroke widths, pointer hit
areas and accent details are not spacing tokens. The bar still uses its
own shape; changing a floating surface must not resize the status bar.

`Config.styling.controlHeight` is independent (28 by default); the matrix
holds it fixed to isolate differences from radius and density. Native Qt
controls retain their input handlers. The exact-value editor next to
volume and Overview brightness uses the same service callback as drag,
with Enter to apply and Escape or focus loss to cancel.

Render an individual cell (use a Quickshell binary and desktop icon theme):

```sh
python3 components/tests/render-spacing.py /tmp/shell-standard-12 \
  --audio-fixture --density standard --corner-radius 12 \
  --quickshell quickshell --icon-root /path/to/Adwaita
```

### Status strip

Status cells and the expandable tray share one continuous surface with no gaps
or internal corner rounding. Only exposed outer corners round, limited to one
spacing unit; internal joins stay square, and hover or active fills follow the
same positional corners. Opening the sidebar widens the status bar to match it
without joining their surfaces or changing corner geometry. This does not
change ordinary buttons, sliders, workspace controls, or tray menus.

Set `phenix.de.shell.statusIndicatorStyle` in Home Manager:

| Value | Open-panel indicator |
| --- | --- |
| `"underline"` (default) | Short inset underline below the glyph |
| `"cell"` | Stronger cell fill, no line |
| `"terminal"` | Thin inset top line, square strip ends |
| `"auto"` | Terminal at 0–4 px of rounding; underline at 8 px and above |

Density never changes this choice. Cell is available only when selected explicitly.

For a one-off standalone shell launch, set `PHENIX_STATUS_INDICATOR_STYLE`.
Hover is always a neutral fill, focus is an inset outline, and status colors
still report the underlying service, not which panel is open.

### When a style needs its own component

Keep geometry tokens such as spacing, radius and height as parameters. Use a
separate visual template when the structure changes (for example, a segmented
slider track versus a continuous rail). `StyleSelection.js` keeps selection rules keyed by surface and control,
while the native Qt Quick control still owns input, value and accessibility.
The status strip does not need three copies of the bar: only its open-state
decoration changes.

### Joined controls

Use `JoinedRow` for neighboring controls that belong to one choice or task
(e.g. power profiles or playback). Only the exposed corners round; hidden
options do not leave gaps. A visible non-control item can break the run.
Use `JoinedSurface` for two surfaces that touch vertically, or the same corner
properties on an action row. Keep separate cards and unrelated actions spaced
apart. Hover, pressed and focus paint should follow the same corners as the
base surface. Inset surfaces derive their radius from the outer radius minus
the inset; disabled rounding always stays square.

### Shared paint and palette

Shell controls use the source-only `Phenix.Style` module under `style/`.
`Config.controlTones` adapts the existing theme (Catppuccin by default, with
host overrides preserved) to window, card, control and track colors. Action
buttons and expandable row cards share the same hover/press calculation.
Status accents, slider fills, power states, notification urgency and
explicit transparent chrome remain semantic overrides. A shared module is
not a global Qt style; it doesn't repaint unrelated apps.


## Shared QML API

`Phenix.Style` is the package for layout and paint rules that don't know what
the application does. It exports `SemanticRow`, `SemanticColumn` and
`SemanticGrid` (relationship-based spacing), `ControlGroup` (opt-in joins),
`Surface` (corner geometry and state paint), and the palette and metrics
objects. Absent overrides use `PhenixConfig`. A separate QML instance can pass
its own `LayoutMetrics` without mutating that default.

```qml
import Phenix.Style as Style

Style.SemanticColumn {
    group: Style.SemanticColumn.Sections
    Style.SemanticRow {
        // Put related controls here. Use ControlGroup only when edges join.
    }
}
```

The desktop keeps thin adapters that supply its installed density to this
API. The login/lock shell shares a local `AuthSidebar` composition and power
row, not their authentication or logind backends. Those compositions and
feature-specific cards (network rows, notifications, media player, Canvas
tool groups) are not generic library APIs. Keep a pattern local until a
second independent consumer actually needs the same contract.


Audio surfaces use one presentation policy: active accent, muted neutral,
zero-level warning, and unavailable. A headset, external microphone, stream,
launcher control and status icon all consume the same state colors. Mute labels
and glyphs preserve meaning without color, and the saved value remains visible.
The state mapping belongs to the audio domain, not the general style library.

Disclosure in Shell rows uses the same up/down affordance for Wi-Fi, Bluetooth,
and stream routing. When a parent already forces the details open, the local
control does not occupy space. The service-independent, hover/focus
`MarqueeLabel` now lives in `Phenix.Style`, preserving fixed layout widths and
respecting the caller's reduced-motion preference.

## Switch proportions

The switch shares the slider body's track height, with a much shorter track
and its original larger hit slot. The default dock and launcher switch is
**44 × 24** in a **56 × 28** slot. At 24/32/36 px control heights the
tracks are 40 × 20, 48 × 28, and 52 × 32 respectively; thumb centers have
the same travel at each size. The on thumb is inset by half the 4 px spacing
unit (2 px) from the top, bottom, and nearest end. The off inset is one
quarter of the track height, rounded to the nearest pixel. The thumb takes
any odd pixel so the gaps stay equal. The geometry is shared by the shell and the
optional Qt Quick Controls style. The end of the hit slot stays aligned in
LTR and RTL. Theme radius and accent still apply.

Reference: Android Compose [Material 3 Switch tokens](https://android.googlesource.com/platform/frameworks/support/%2B/268d841a45644cadf438fc335c793869728449ec/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/SwitchTokens.kt).
