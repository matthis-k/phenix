# Notebook storage

A notebook is one SQLite file. It holds everything that belongs to the
notebook: pages, objects, resources, titles and bookmarks. Views and tool
settings stay on the device.

A notebook has a permanent ID. Moving or renaming the file keeps it; **Save
editable copy** gives the copy a new one. Page IDs are local to a notebook,
increase in creation order, and are independent of object and asset IDs.
Display order is stored separately, so a moved page keeps its contents, title,
bookmark, thumbnail and saved view. Pass page IDs as decimal strings through
JS/QML.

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

## Format

| Table | One row per | Holds |
| --- | --- | --- |
| `notebook` | file | ID, title, open page |
| `page` | page | position, title, bookmark, hidden flag, layout, and as JSON the layers, measurement and palettes |
| `object` | object | page, ID, position, type, version, and the rest as JSON |
| `asset` | asset of a page | page, ID, media type, content |
| `resource` | notebook resource | name, media type, address or content |
| `content` | distinct file | the bytes, stored once however often they are used |
| `destination` | saved view | label, provider, version, payload |

An object's type names its plugin, as in `phenix.ink.stroke`. That plugin
defines the version and reads the data. Canvas keeps an object
whose plugin is missing, or whose version is newer, as it is.

`Notebook::save_active` compares the open page with what the file holds and
writes only the rows that differ, in one transaction. Positions have gaps, so
inserting or moving an object does not renumber the others.

The file is marked with SQLite's `application_id` (`Phnx`) and `user_version`
(the format number, now 2). Canvas checks both before it reads or writes
anything else. Version 1 notebooks remain editable without conversion until
the first hide operation, when the hidden column is added in the same
transaction. Older Canvas builds refuse version 2 rather than silently
rendering hidden pages. Unsupported versions and other file formats are
left unchanged.

Limits: 10,000 pages, 64 MiB per row, 128 MiB per asset and 256 MiB of assets
per page. Only the open page is read, so a damaged page does not affect the page
list. The editor keeps its SQLite connection. A save checks that the file is
still the same one and that no other program changed it, even when there is
nothing to write.

## Qt page workflow

Open **Notebook** and use the same outer sidebar grip as the tool panel. It
has two widths and reopens at the last one.

The **quick strip** shows the current page: paper color, line color, pattern,
spacing and size. Tap a tile to open its editor beside the strip; the page
itself previews every change, which is stored once on release. At the
bottom are the page turns, the page number (tap it for the list) and **+**,
which adds a page like this one. Hold **+** to choose the new page's size.

The **page list** has rendered thumbnails, search and bookmarks. Tap a page to
open it; the list stays open unless **Keep pages open** is turned off in the
filter menu. Drag the grips (or use Up/Down on a focused grip) to reorder. The
**...** menu of a page holds color, pattern, size, hide, rename, bookmark,
duplicate, copy, cut, paste and delete. Choosing an appearance for another page
opens that page first, so that the change is always visible.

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
Long-press a management row to select; a subsequent tap toggles selection.
Grip drags alone reorder rows. Copy takes a notebook-local snapshot (including
unsaved current ink), and paste inserts visible, unbookmarked copies with fresh
IDs. The clipboard is bounded to 256 MiB of serialized documents and assets,
and cleared on switching notebooks. Cut does not delete anything: paste after
a non-selected anchor moves the original IDs in their existing catalog order.
Clearing cut leaves the original order untouched. Links in a copied page still
point to their original notebook-local targets.

Hidden rows stay in management and editable notebook copies, but ordinary
navigation and rendered export omit them. Hiding or deleting the active page
chooses the next visible page, or the preceding one if no next page remains.
At least one visible page must remain. Delete acts at once and offers **Undo**
for a few seconds, which puts the same pages back in place. It asks first only
if the pages are too large to keep a copy (256 MiB). It is not part of drawing
undo; all storage edits and replacement-editor preparation are
transactional, so a failed operation leaves pages and the live editor intact.
A link or saved view whose target was deleted stays addressed to that ID;
the target is unavailable, rather than silently redirecting to a different
page.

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

### Naming a notebook

**Notebook → More → Rename notebook** changes the title stored in the file, not
the file name. A notebook without a title goes by its file name.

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
off to reorder pages. Bookmarks are stored in the notebook. They follow the page when it moves, but
are not copied onto duplicate pages or included in exports.

### Editable copies

Use **Notebook → Share / Export → Save editable copy…** to make a standalone `.canvas`
notebook. Canvas flushes current edits and copies the opened database on a
worker. If its path was replaced or another writer committed changes, Canvas
makes a separate recovery copy from the original database and overlays the
active page as seen in the editor. If a peer deleted that page, recovery
restores it at the end of the copy, with its original page ID, live layout
and drawing. The original file is not modified. Other pages keep their order,
titles, bookmarks, layouts and embedded assets. View settings stay
on the device. Unlike PDF or image export, the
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
travel with a standalone notebook snapshot. Row IDs are stable within the notebook and never reused. Each record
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
