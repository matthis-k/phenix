# Frame presenter library

Frame-ui is a Qt frontend library, not a document codec or a Rust core feature.
Add a presenter to a trusted frontend profile as a slot named frames.<plugin>.
Those slots accept independent contributors, just as the same profile chooses
the wheel and sidebar presenters. They are never populated from notebook data.

Each contributor receives the canvas surface and generic chrome bindings.
It declares one or more placement providers: a unique provider ID, document
rows (id, context, rect, transform, order), a presenter component URL, and
optional size limits and initial bindings. The component receives the bound
frame row and may implement interceptsCanvasInput(scenePoint). The library owns
placement, live-instance identity, clipping, and input routing. A contributor
may also expose notebook menu actions, context actions, a docked panel, and a
resolver/label for its saved-destination type.

Media contributes PDF and multimedia presenters from its own Qt folder.
MediaFrameRuntime owns its signals, resource handling, player lifetime, and
playback/search APIs. A future Media control can add its own runtime method and
view without changing CanvasItem. The generic canvas hooks are document/view
invalidation and context, input exclusion, and saved-destination resolution.
For a new independent plugin, change its own code and the trusted composition
profile/build, not Canvas's Rust core or document codec. Media’s Android Java classes live in the Media bundle and are staged by the app composer for androiddeployqt.

The host and placement QML tests use a second independent contributor with
no Media dependency. They check profile isolation, stable local state when a
sibling is added/removed, and separate identities for the same object ID on
different pages.

### Clipboard choices

A trusted presenter can register in a `context.<plugin>` profile slot (or
extend an existing frame presenter). Implement `clipboardChoices(snapshot)`
to return recognized rows, each with a label and opaque input. The snapshot
has plain text and, if exactly one URI is present, a URL. An importer may
also supply a decoded `plainText` alternative (for example, the contents of
a copied source file instead of its path). The Text presenter supplies the
ordinary text action. Only recognized rows appear, grouped under Clipboard.

The shared host takes a snapshot only when opening a canvas context menu.
No row is executed until selected, and the captured input rather than a
second clipboard read is passed to `invokeClipboard(input, point)` at the
canvas-local invocation point. Return an action result with `ok` and an
optional `error`. Keep format detection and insertion in the provider and
do not fetch remote resources to detect the format.
