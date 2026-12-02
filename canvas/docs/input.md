# Device-neutral pointer input

The core PointerSample describes a position, normalized pressure, and optional PenTilt. Inclination is radians from the surface normal (0 upright, pi/2 flat). Azimuth is radians clockwise from negative Y in canvas coordinates; it is optional independently of inclination. Unknown tilt is represented by absence, not a zero angle.

The platform adapter owns device capability detection, axis normalization, historical/coalesced event translation and screen coordinates. The viewport maps the position into document space and applies the same inverse rotation to azimuth. The Qt host supports combined two-finger pan, pinch and rotation; the file menu includes a rotation lock and centered orientation reset. Touch rotation uses a 5-degree acquisition dead zone and stable contact IDs. Native trackpad rotation uses the same camera navigation operation. Device and performance validation remain pending.

Brushes consume normalized samples, never Android events or device names. The ink plugin stores these samples directly. Existing samples without tilt remain readable. The spatial pigment algorithm is separate from the final vector representation: each deposit has a paper position, size and coverage, and is converted to batched paths. Repeated passes saturate coverage within a stroke; separate strokes composite normally. Time is not used for dry pigment.

Android translates AXIS_TILT and AXIS_ORIENTATION, including historical values, only when the input device advertises the relevant capabilities. Other backends (Qt/tablet, Windows Ink, browser PointerEvent, etc.) implement the same contract; they do not need a new brush implementation.

## Touch command chords

A short, stationary two-finger tap emits `touch.tap2` and a three-finger tap emits `touch.tap3`. The neutral input router recognizes stable contact identities and final releases; the default profile maps them to undo and redo. The existing input settings can remove or remap these bindings. Previously saved custom profiles remain authoritative.

Recognition allows at most 300 ms from first contact and 8 logical screen pixels of displacement per contact. Pinch or pan motion, cancellation, replacement contacts, four or more contacts and pen-owned sequences disqualify the chord. The Qt adapter defers small navigation changes while recognition remains eligible, and never commits provisional finger ink when a second finger takes over. Device-specific event translation stays outside the router.

## Temporary selection

Hold Q and use a mouse, pen, trackpad or touch contact to invoke Normal selection without changing the persistent drawing tool. Q+Shift adds and Q+Ctrl/Meta/Alt subtracts. The resolved gesture and its settings are latched at contact-down, so releasing Q during a drag cannot convert an edit into ink. The saved scope and selection strategy remain authoritative. Release Q before the next stroke to return to the active tool. These are configurable bindings; standalone touch-only selection remains an explicit tool choice.
