# Phenix Qt Library

This repository owns the reusable Phenix QML/Qt style and components:

- `Phenix.Style` provides palettes, tones, surfaces, layout/motion primitives and reusable controls.
- `Phenix.Ui` provides shared interaction components such as `EdgeDragHandle`.
- `Phenix` is the runtime-selectable Qt Quick Controls style for standard `Button`, `Slider` and `Switch`; other controls use Qt's Basic fallback for now.
- `Phenix.Hints` is the native C++ attached-property module for the controls style.

The flake exposes `phenix-qml-style` (source QML modules), `phenix-qt-controls-style`
(native hints plug-in, complete style and preview) and `phenix-qml-style-test`.

```sh
nix build .#phenix-qml-style .#phenix-qt-controls-style
nix run .#phenix-qml-style-test
nix run .#phenix-qt-controls-preview
```

The style package is consumed by Phenix Shell, greeter and locker. `Phenix.Ui`
is consumed by Shell and Canvas; Canvas can point `add_subdirectory` at the
`Phenix/Ui` directory from this repository.

With the package's QML import directory on `QML_IMPORT_PATH`, select
`QT_QUICK_CONTROLS_STYLE=Phenix` before constructing your controls. In a Qt
host app, `QQuickStyle::setStyle("Phenix")` before loading QML works too.
Use `import QtQuick.Controls`, not `import QtQuick.Controls.Basic`.
No Phenix imports are needed when you only want default styling.

```qml
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Hints

RowLayout {
    spacing: 0
    PhenixHints.grouping: PhenixHints.Joined

    Button { text: "Lock" }
    Button { text: "Log out"; PhenixHints.accent: "secondary" }
}
```

The attached module remains importable under another style. Its three hints
are optional: `accent` picks a semantic role or a named palette hue, `radius`
overrides the local radius (including explicit 0), and `grouping` belongs on
the immediate container. Omitting them means Phenix's defaults, not Basic's.
`Auto` accepts aligned gaps smaller than `PhenixConfig.joinThreshold`; it doesn't
change the layout's existing spacing. Set zero spacing for a truly flush join.
`Joined` expects touching rectangular cells. Within a joined grid only the four
outer corners round; hover/focus remain local to each button. Incomplete grids,
spans, unrelated visual children, and arbitrary nested layouts aren't auto-joined.

## Shared rows and settings fields

Use `ActionRow` in host-owned menus and `ActionList` for model-driven sections with keyboard, focus and scroll behavior. `flat` / `flatRows` suit an existing panel surface, and row-level object names support host automation without forking delegates. `penActivation` is opt-in for hosts requiring explicit stylus activation. Host actions and semantic labels stay in the host.

Use `PlainTextField` with `compact`, `unit`, `widthSample` and `targetHeight` for compact settings fields with large input targets. The default form presentation remains unchanged.

## Color selection

Use `ChoiceGroup` for one choice out of a few fixed ones: joined buttons that stay in sight, with an optional picture each and even rows. It emits `activated(index)` and never changes `currentIndex`, so bind that to the real value. Keep a list or menu for long or open-ended sets.

`ColorSelector` is a host-neutral color selection family. Supply a current QColor, palette choices and swatches; handle `previewed`, `committed`, and `canceled` in the domain owner. The control never writes settings or documents. Its variants share one `ColorDraft` and the same panel/swatches:

| variant | layout |
| --- | --- |
| compact | current-color button opens full editor |
| quick | current-color button and quick palette; full editor opens on demand |
| palette | embedded palette only |
| full | embedded editor: wheel, RGB, HSL or HSV with validated hex on top, the palette always below |

The editor offers model-specific visual controls: HSL uses a polar hue/saturation disk at reference lightness; HSV uses a hue gradient and saturation/value plane. Every channel-based mode uses the shared vertical `ValueSlider` in a three-column row with a shared `PlainTextField` for direct numeric entry, without spin steppers. RGB gradients reflect the other channels and HSL/HSV gradients reflect the current hue and saturation. Hex remains directly editable. The optional gradient styling on `ValueSlider` retains its existing split-track shape and solid-color default. The original wheel with a saturation/value plane remains available for compatibility. All graphical gestures preview during drag and commit once on release.

Set `modes` to restrict the full editor (including a single fixed mode). On a narrow surface modes become a selector instead of cramped tabs. Palette data is supplied by the host; linked colors and device defaults remain host policy. The approved radial and brush dialog may keep their distinct layouts while sharing color conversion and swatch primitives. Discrete selections emit one commit; a wheel/plane drag emits provisional previews and commits on release, or restores the previous draft on cancellation.

## Palettes and fallback

`PhenixConfig` and the reusable tone/surface components are in `Phenix.Style`.
Supported built-in palettes: `mocha`, `latte`, `frappe`, `macchiato`.
A custom palette is an open map; nobody has to supply `blue` or `mauve`:

```qml
import Phenix.Style

// Apply once in your app's own startup/configuration code.
Component.onCompleted: {
    PhenixConfig.palette = { ink: "#dde0f1", paper: "#111827", iris: "#9966cc" }
    PhenixConfig.toneRoles = { text: "ink", card: "paper", accent: "iris" }
    PhenixConfig.accentRoles = { primary: "iris", secondary: "iris" }
}
```

Missing optional neutral roles use their matching built-in values. A broken
explicit tone mapping or an unknown/invalid requested accent logs once per
mapping on each theme instance. Missing accents use the control's Phenix default
accent, not a random hue from a different palette. An explicit color assignment
to an ordinary QML property is still possible. `Surface.accentName` shares
the same resolver without forcing a native dependency on pure-QML consumers.

## Spacing experiment

`SpaceColumn` is optional and separate from the attached API. It derives
16 / 8 / 4 logical px from its semantic nesting at a 4 px base unit.
Only opted-in semantic containers add depth. A local `spacing:` binding
still wins. The paired Audio fixture changes five layout names and removes
five spacing assignments without changing section positions or size.
Depth alone doesn't know that a particular subgroup needs more breathing
room. Leave explicit intent in place when it expresses a meaningful difference.

## Verification

Native style registration is a small C++ Qt plug-in; styling rules are QML/JS.
Build `native/` with CMake and Qt 6.8+ or build the Nix flake package
`phenix-qt-controls-style`. The latter contains the native hints plugin and
the two QML style modules. Tests use plain `QtQuick.Controls` imports and the
runtime-selected style. Set `QML_IMPORT_PATH` to the installed package's Qt QML
directory, run `qmltestrunner -input tests/tst_Style.qml` and run the Material
compatibility test in a separate process with the Material style selected.
The test gallery can also be captured under the offscreen Qt platform with
`qmltestrunner -input tests/tst_Render.qml` from an output directory.

## Nested and mixed layout probes

`examples/ComplexGallery.qml` and `examples/ScrollLayers.qml` exercise one
Qt style with a square dock, an independently shaped status rail, a flush
tab/pane joint, a responsive 18-button grid, and local palette overrides.
Use `tests/tst_Complex.qml` for assertions and `tests/tst_ComplexRender.qml`
for captures (set `QT_QUICK_CONTROLS_STYLE=Phenix` in both cases).

Concentric geometry follows the nearest painted surface through layout
wrappers, using the **actual total even inset**, not the number of wrappers.
Local palette inheritance is independent of geometry. If the fit is uneven,
or an item scales or rotates relative to the enclosing layer, the radius
derives independently. Custom transform stacks need explicit geometry; do
not assume that arbitrary transforms preserve axis-aligned margins.

Do not mix two competing top-level Qt styles in one engine. Select one Qt
style, then vary local Phenix shapes, accents, or surface tones. Existing Qt
Basic fallback and the Material standalone compatibility test remain separate.

## Behavior contract and test ownership

Use Qt's native Controls as the base when possible. Phenix owns the reusable
interaction and presentation contract: interruption and clipping, focus inside
a control, keyboard and accessibility behavior, controlled values, and the
layout/lifecycle cost of the widget. Consumers provide labels, enabled status,
stable identity, data, and action handlers. Do not fetch or authorize a system
operation from a library control.

- **DisclosureFrame:** a sole body with a positive implicit size supplies the
  natural extent. Fixed-size or multiple direct items otherwise contribute
  their actual child bounds; use one implicit-size layout for parent-dependent
  geometry. A closed disclosure retains its body and disables input. It does
  not implicitly destroy caller state or stop application-specific work.
- **ActionRow:** a checkmark is locally owned unless observedChecked is bound.
  Then the host publishes it and clicking only requests an action. ActionList
  automatically binds checkable records to their supplied checked value.
  Return and keypad Enter commit on release, using the same click path as
  Space and pointer input. Focus loss, hiding, or disabling cancels the key.
- **MarqueeLabel:** the shared motion profile can stop it even if the caller
  permits animation; static text stays visible and elided. Use motionEnabled
  for local playback/visibility decisions, not for duplicating theme policy.
  MotionPalette.marquee accepts startPauseMs, endPauseMs, and pixelsPerSecond
  (defaults: 900 ms, 1000 ms, 48 logical pixels/second). Zero pauses are valid;
  invalid values fall back. The Shell exposes these three overrides under
  phenix.de.shell.marquee in Nix. The timing values are independent of the
  global animation multiplier, but turning animations off still stops scrolling.
- **DisclosureFrame:** most bodies are measured automatically. If body height
  comes from the allocated viewport, pass its independent naturalContentHeight
  (typically body.implicitHeight) to avoid a sizing cycle. Zero is valid.
- **FilterComboBox:** use a stable, nonempty, unique idRole for each choice.
  A live refresh preserves the highlighted identity if it still exists; if it
  disappears, Return cannot pick whichever row inherited its old index.
  The popup is a ListView, not an eagerly materialized menu.
- **RadialMenu:** navigation repeats; an activation or back gesture does not.
  A pointer gesture is canceled if its menu level or target changes before release.
  The center action has the same Close/Back semantics for accessibility as
  it does for pointer input.

Run the fast reusable suite without a compositor. It runs in CI and is also
exposed as a flake app:

    nix run .#phenix-qml-style-test

Or, with a Qt 6.8+ QML test runner available:

    bash tests/run-library-tests.sh

The suite currently covers 15 headless suites and 110 Qt Test cases including
setup/cleanup. `tst_EdgeDragHandle.qml` verifies marker centering, direction
rotation, scene-space drag deltas and disabled drag ownership.

This suite deliberately mounts real QML with no Shell services. It covers
interruption, focus, motion, pixel clipping, controlled input, catalogue
updates, layout bounds and keyboard interaction. Separately test navigation and
focus order across real pages, async system observations and request routing
in their owning services, and frame pacing with real inputs under Wayland.
