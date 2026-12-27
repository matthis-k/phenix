# Device-neutral pointer input

The core PointerSample describes a position, normalized pressure, and optional PenTilt. Inclination is radians from the surface normal (0 upright, pi/2 flat). Azimuth is radians clockwise from negative Y in canvas coordinates; it is optional independently of inclination. Unknown tilt is represented by absence, not a zero angle.

The platform adapter owns device capability detection, axis normalization, historical/coalesced event translation and screen coordinates. The viewport maps the position into document space and applies the same inverse rotation to azimuth. The Qt host supports combined two-finger pan, pinch and rotation; the file menu includes a rotation lock and centered orientation reset. Touch rotation uses a 5-degree acquisition dead zone and stable contact IDs. Native trackpad rotation uses the same camera navigation operation. Device and performance validation remain pending.

Brushes consume normalized samples, never Android events or device names. The ink plugin stores these samples directly. Existing samples without tilt remain readable. The spatial pigment algorithm is separate from the final vector representation: each deposit has a paper position, size and coverage, and is converted to batched paths. Repeated passes saturate coverage within a stroke; separate strokes composite normally. Time is not used for dry pigment.

Android translates AXIS_TILT and AXIS_ORIENTATION, including historical values, only when the input device advertises the relevant capabilities. Other backends (Qt/tablet, Windows Ink, browser PointerEvent, etc.) implement the same contract; they do not need a new brush implementation.

## Pressure response

Three brush settings turn stylus pressure into a mark. They are stored with each stroke, so later changes do not alter existing ink.

1. **Pressure sensitivity** bends the raw pressure. 50% is linear, lower values need a firmer press, higher values react to a lighter one.
2. **Pressure effect range** maps the result between two endpoints.
3. **Pressure → width** sets how much of the ink pen's width follows pressure: 0% is constant, 100% starts at a hairline. **Pressure → opacity** does the same for opacity.

Strokes saved without the first or third setting keep the earlier response: linear, from 10% to 100% of the size.

## Pen-size hover on Android

The tablet's system pointer and Canvas's brush-size ring are independent.
On Qt 6.8.3, the Android generic-motion adapter sends ordinary stylus hover
through its mouse path, where positions are truncated and changes of five
physical pixels or fewer on both axes are dropped. See
[QtInputDelegate.java at v6.8.3](https://github.com/qt/qtbase/blob/v6.8.3/src/android/jar/src/org/qtproject/qt/android/QtInputDelegate.java).

The app's Android pen bridge supplies the ring with the original floating-point
hover coordinates, including motion with no button change. While the native
pen is in proximity, Qt's quantized mouse fallback must not overwrite those
coordinates. Qt still owns contact/stroke events and ordinary mouse/side-panel
dispatch. Native proximity exit releases hover ownership and clears the ring.
This is input precision, not interpolation or a threshold based on brush size.
The brush plugin still decides the shape and appearance of its footprint.

## Touch command chords

A short, stationary two-finger tap emits `touch.tap2` and a three-finger tap emits `touch.tap3`. The neutral input router recognizes stable contact identities and final releases; the default profile maps them to undo and redo. The existing input settings can remove or remap these bindings. Previously saved custom profiles remain authoritative.

Recognition allows at most 300 ms from first contact and 8 logical screen pixels of displacement per contact. Pinch or pan motion, cancellation, replacement contacts, four or more contacts and pen-owned sequences disqualify the chord. The Qt adapter defers small navigation changes while recognition remains eligible, and never commits provisional finger ink when a second finger takes over. Device-specific event translation stays outside the router.

## Temporary selection

Hold Q and use a mouse, pen, trackpad or touch contact to invoke Normal selection without changing the persistent drawing tool. Q+Shift adds and Q+Ctrl/Meta/Alt subtracts. The resolved gesture and its settings are latched at contact-down, so releasing Q during a drag cannot convert an edit into ink. The saved scope and selection strategy remain authoritative. Release Q before the next stroke to return to the active tool. These are configurable bindings; standalone touch-only selection remains an explicit tool choice.

## Selection context actions with a pen

With Selection active (including temporary Selection), hold the pen tip still
for about half a second on an object or near the selection to open its context
actions. An exposed move/resize handle, geometry point or pivot keeps priority.
Moving the pen starts the ordinary drag; returning to the start does not re-arm
the hold. Opening the menu consumes that contact through tip-up, so it neither
commits a tap nor triggers one of the menu actions. Ink tools do not invoke the
selection menu on pen holds.
With the canvas focused, use the Menu key or Shift+F10 to open actions for the
explicit selection without relying on pointer position.
