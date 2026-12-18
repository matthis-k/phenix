# Notebook storage

A notebook stores one ordinary Canvas document per page. Page IDs are local
to a notebook, increasing in creation order, and independent of artwork and
asset IDs. Display order is stored separately from IDs, so a reordered page
keeps its artwork, title, thumbnail identity and saved view. Pass page IDs
as decimal strings through JS/QML; page 1 is also the virtual page ID of a
legacy document.

Page layout is stored separately from artwork. A page is infinite or has
fixed physical width and height in millimetres. Choose dimensions from the
ISO A presets or supply custom dimensions. Layout does not change document
measurement calibration, object coordinates, or paint order. Paper pattern,
spacing in Canvas units and snap preference use the shared paper lattice
and are not objects. Rendering page edges and clipping are separate work.

## Editor integration

Use `Notebook::catalog` for the picker; it fetches bounded page metadata,
not document blobs or assets. Open via `active_page`; keep just that page
in the editor. For a switch or append, finish or cancel any gesture and pass
the expected active ID and changed outgoing document, if any. The method
returns the new page only after storing the outgoing page, validating the
incoming page and committing the active ID. The same transaction protects
insertion and duplication, including page-scoped assets. Reorder edits only
the catalog; they do not replace the live editor or clear its undo history.
Replace editor state, cancel
page-scoped selections/previews, and mark the saved snapshot clean only after
success. A failed operation does not move the persisted active page. Run
storage outside the live pointer path; continue to serialize local saves and
check the in-memory revision before clearing the dirty flag. A first save
claims a previously unused path exclusively. For a notebook already saved
or opened from disk, saving pending edits to a missing file fails even on page 1.
Keep the unsaved work open, restore the original notebook at its path, then
retry **Save**. Recreating it from only the visible page would lose other pages.

## Format and limits

A legacy file opens read-only as one plain infinite page. Saving its drawing
alone remains in the single-document format. Appending a page or persisting
different layout promotes it transactionally: existing payload and assets
are preserved, and the original container row becomes a version-3 marker so
older single-document writers reject it rather than overwrite it.

Version 3 has one artwork blob per page and page-scoped asset rows. Only the
chosen page is deserialized and validated; corrupt artwork on another page
does not break the picker. One-time promotion does read and validate legacy
artwork/assets before copying. A page switch can still pay for one outgoing
serialization and one incoming deserialization; no latency guarantee is
claimed for very large pages. Catalogs are bounded to 10,000 pages and each
page has the existing 64 MiB snapshot and 256 MiB total asset budget (128 MiB
per asset). The editor retains its SQLite connection for the session. A save
checks the file identity and detects another connection's commits even when
there are no pending edits. Writes check the revision inside the write
transaction. The page list and saved views follow the opened file if
another notebook takes its place at the same path.

## Qt page workflow

Open **Notebook** to see a single page list with rendered thumbnails and the
active page highlighted. Tap a thumbnail to open it. Use the drag grips (or
Up/Down on a focused grip) to reorder pages, and **Bookmarks** to filter them.
On a wide display, **Keep open** leaves the list visible while you switch
pages. **Add matching** inserts a blank page after the current one with the same
size, pattern and authored paper palette. **Add page** opens the size chooser.
**Rename**, **Size**, and **Duplicate** act on the active page in the same list.
Swipe left with three fingers on the canvas for the next page, or right
for the previous page. The page changes once on release and never wraps.
Swiping left from the last page opens the size chooser; it does not add
a page unless you confirm. Page swipes are inactive during diagnostics.
Two-finger pinch and stationary tap shortcuts are unchanged. If your
operating system or accessibility service intercepts this gesture, use
the previous/next buttons; you can also turn off three-finger page swipes
in App settings → Interaction.
On a keyboard, Page Up and Page Down turn one page when the drawing
surface has focus. Tap the page count to jump directly to a page number;
the return button takes you back to the original page even after reordering.
For fixed-size pages, **Fit page** shows the whole sheet upright; **Fit width**
fills the available canvas width and starts at the top if the sheet is taller
than the screen. These only change that page's local view, not its contents.
Duplication keeps the original content but produces a new page ID and
independent page data. **Page size** changes the current page; a page is
either infinite or a sheet with exact physical dimensions. Choose DIN A0–A10 and its orientation
or give custom width and height in millimetres. Set each page’s pattern and
spacing in **Canvas paper**. The same Document colors editor operates on the
open page’s authored paint data; device color remains a device preference.

The display maps millimetres to canvas units at 96 units per inch, starting at
document (0, 0). Both Qt render paths clip the sheet, ink and guide overlays in
the transformed view, not to a screen-aligned bounding box. A drawing gesture
cannot start outside a sheet. Once started, it may cross its edge; geometry is
kept, not trimmed. Pan and zoom still work outside the sheet. A changed size
does not crop, move, or scale the document’s artwork.

Switching saves outgoing ink and stores that page’s view locally. Selection,
unfinished gestures and snapping state reset on a page switch. Recently visited
pages retain their own undo and redo history within the session's cache limits.
Restarting opens the saved artwork on the last active page with fresh history.
See [Share and export](share-export.md).

### Finding a notebook

In the Notebook sidebar, **More → Reopen** switches directly to the most recently
used other notebook. The **Open** icon searches titles of app-created notebooks
and recently opened files. The search stays on this device and does not read
page contents or scan unrelated folders. Use **Browse files…** for other
notebooks. Clearing the search restores the list.

### Jumping to a page

The Notebook sidebar shows a scrollable list of page previews. Tap one to
switch directly. The **Manage notebook pages** icon opens the full page controls.

In **Notebook pages**, tap the page count, type a page number, and choose
**Go**. **Back to page** returns to the page you jumped from, even after a
reorder. The jump and return use the full notebook order and leave any
Bookmarks filter on. The return shortcut resets when you open a notebook.

### Page bookmarks

In **Notebook pages**, use the bookmark icon to mark or unmark the current
page. **Bookmarks** filters the page list, where tapping a result jumps to
that page; previous/next still follows the full notebook. Switch the filter
off to reorder pages. Bookmarks persist on this device for the notebook path
and stable page IDs. They follow reorder but are not copied onto duplicate
pages, stored in the notebook file, or included in exports.

### Editable copies

Use **Notebook → Share / Export → Save editable copy…** to make a standalone `.canvas`
notebook. Canvas flushes current edits and copies the opened database on a
worker. If its path was replaced or another writer committed changes, Canvas
makes a separate recovery copy from the original database and overlays the
active page as seen in the editor. The copy keeps the page order,
layouts, active page, and embedded assets. Device-local titles, bookmarks
and view settings do not travel with it. Unlike PDF or image export, the
copy remains editable. Open it via **Notebook → Open notebook → Browse
files…**. Canvas checks every page in the staged copy before publishing it;
if any page cannot be decoded, the original remains unchanged and the copy
is not offered as complete. This is a structural check, not a requirement
to install all the notebook’s plugins. On Android, a file chosen from a document provider is imported
as a new local notebook; the provider's source stays unchanged. Before opening
the Android save picker, Canvas stages a verified snapshot in private storage
excluded from device backups. If Android restarts Canvas while the picker is
open, the chosen destination still receives that snapshot. Canvas reads the
provider file back before confirming success and removes the staged file on
completion or cancellation.

### Paper appearance

Device-default paper follows the active app palette in the Qt client (Latte
in system light mode and Mocha in dark mode by default). A new page leaves its
paper color unset unless a custom device default has been chosen. A saved fixed
color or named Paper slot takes precedence; changing system appearance does
not edit that color or any saved strokes. For a finite page, the area outside
the page follows the UI palette and is never part of a page export.

## Saved destinations

Saved destinations are notebook metadata, not artwork or undo history. They
travel with a standalone notebook snapshot. An optional bounded SQLite table
is created on first save, so older files need no migration to be opened or
listed. Row IDs are stable within the notebook and never reused. Each record
has a label, provider key, schema version, and a provider-owned payload.
Storage preserves unavailable providers and newer schemas without resolving
them or running anything from the payload.

The viewport provider records a stable notebook-local page ID, document-space
center, extents along the camera axes, and rotation. Restoration uses normal
page navigation and fits the saved extent to the drawable window. The
rotation and world center stay the same even on a different aspect ratio.
References are notebook-local unless a provider explicitly defines a broader
identity contract; the notebook file path is not a permanent identity.

## Resources

Resources belong to the notebook rather than to a particular page or frame.
**Notebook → Resources → +** opens a source chooser. File import checks
the contents and chooses the most specific supported format; Clipboard
shows the available interpretations instead. The chooser and Canvas paste
share format detectors. Resources store bytes or an address, not editing
commands, and can be added without changing any page.
Adding a file stores its bytes, display
name and MIME type; a standalone notebook copy contains them. Search filters
names and types without loading the bytes. A saved web address is a separate
resource and does not download or track the remote file. Playback of remote
content still requires a connection.

Choose **Resources** from the tool selector or long-press an empty canvas to
choose what to place at that point. Selecting a source from the notebook
instead closes the library and lets you tap where it should go. Insertion
captures the document point (not the pixel position after the picker closes)
and the active page/layer. Removing an entry does not remove placements. A
source can be up to 64 MiB and the resource library up to 256 MiB. The existing
placement-specific limits still apply (for example 32 MiB for a live PDF).
