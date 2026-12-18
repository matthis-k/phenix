# Open a document or bring in a file

- **Notebook → Open** reopens an editable Canvas `.canvas` file.
- **Notebook → More** holds the two import actions below.
- **Import image** inserts a movable reference into the current page. PNG and
  JPEG work with the standard Qt installation, and additional formats such as
  WebP are shown when their Qt codec is available. The preview is fitted onto
  the page or centered in the viewport. For animated formats, only one still
  frame is imported.
- **Import PDF** opens the layout picker. Choose all pages or enter a one-based
  page number like `4` or a range like `2–8`. A single import can contain up to
  64 selected pages, even if the PDF has more pages.

For PDF layout, **One notebook page per PDF page** keeps the original
dimensions and page order. **Grid on an infinite canvas** puts all the
selected pages in reading order on a single infinite page, with the selected
number of columns. Both default to **New notebook**, leaving the current
notebook unchanged. Choose **After current page** to insert the result in
the current notebook and open the first inserted page. Existing pages stay
in order. All selected pages are added together, or none are added if the
target changes while decoding or an import fails. PDF sheets are locked
beneath editable ink.

PDF content is rendered as page images. The original source is embedded once
(on the first imported notebook page), not duplicated for each page. Text
search, original PDF interactivity, and password-protected PDFs aren't
supported by this workflow. The app builds the notebook privately and only
publishes it after every selected page succeeds.

To share a copy, see [Share and export](share-export.md).
