# Share and export

Use **Notebook → Share / Export** to choose a file format and what to include.
Export never changes the active page, viewport or saved artwork.

Each export uses one notebook revision. If another editor has already changed
the file, use **Save editable copy…** to preserve the open page and review the
other pages in the copy before exporting. A job already in progress keeps
its original pages and assets.

- **PNG:** the current page or a drawn region. Deselect **Include paper and
  pattern** for transparency. Bounded pages keep their page aspect ratio.
- **JPEG:** the same page or region, with a white matte when paper is omitted.
- **PDF:** the current page, a one-page framed region, a selection of notebook
  pages, or the whole notebook in its existing order. Bounded pages keep their
  original physical dimensions and orientation. Whole infinite pages fit all
  artwork, including off-screen marks, onto a portrait or landscape A4 sheet;
  a framed region fits just that region onto A4. If a contributed object's
  bounds cannot be determined, draw an explicit region instead. PDF pages use
  the Canvas renderer's raster output; PDF export is not a vector or editable
  notebook round trip.

Reset rotation before drawing an export region. Whole-page exports are upright
regardless of your view. Native notebook files remain the editable originals.
