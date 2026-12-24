package dev.phenix.canvas.qtpreview;

import android.annotation.TargetApi;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Point;
import android.graphics.RectF;
import android.graphics.pdf.PdfRenderer;
import android.graphics.pdf.content.PdfPageTextContent;
import android.graphics.pdf.models.PageMatchBounds;
import android.graphics.pdf.models.selection.PageSelection;
import android.graphics.pdf.models.selection.SelectionBoundary;
import android.os.Build;
import android.os.ParcelFileDescriptor;

import java.io.File;
import java.io.FileOutputStream;
import java.util.List;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Read-only, worker-thread operations for the Qt PDF frame. */
public final class PdfFrameReader {
    private static final int MAX_PAGES = 4096;
    private static final int MAX_SEARCH_PAGES = 128;
    private static final int MAX_MATCHES = 256;
    private static final int MAX_RECTS = 512;
    private static final int MAX_TEXT = 32 * 1024;
    private static final int MAX_EDGE = 2048;

    private PdfFrameReader() {}

    public static boolean supportsText() {
        return Build.VERSION.SDK_INT >= 35;
    }

    private static String error(String message) {
        try {
            return new JSONObject().put("ok", false).put("error", message).toString();
        } catch (JSONException ignored) {
            return "{}";
        }
    }

    // Only the native helper calls this method; paths name files in its private temporary directory.
    public static String run(String source, String output, int operation, int first, int last,
                             int budget, String query, float ax, float ay, float bx, float by) {
        if ((operation == 2 || operation == 3) && !supportsText())
            return error("PDF text search and selection require Android 15 or newer.");
        ParcelFileDescriptor fd = null;
        try {
            fd = ParcelFileDescriptor.open(new File(source), ParcelFileDescriptor.MODE_READ_ONLY);
            try (PdfRenderer document = new PdfRenderer(fd)) {
                fd = null; // PdfRenderer owns the descriptor once constructed.
                int count = document.getPageCount();
                if (count < 1 || count > MAX_PAGES)
                    return error("This PDF must contain between 1 and 4096 pages.");
                JSONObject response = new JSONObject().put("ok", true);
                if (operation == 0)
                    return response.put("page_count", count).put("title", "")
                        .put("text_supported", supportsText()).toString();
                if (first < 0 || last < first || last >= count)
                    return error("The selected range is outside the PDF.");
                if (operation == 2) {
                    if (last - first >= MAX_SEARCH_PAGES || query.isEmpty() || query.length() > 128)
                        return error("Search requires a term of 1–128 characters and a range of up to 128 pages.");
                    return TextApi.search(document, first, last, query, response);
                }
                try (PdfRenderer.Page page = document.openPage(first)) {
                    int w = page.getWidth(), h = page.getHeight();
                    if (!validSize(w, h))
                        return error("Unsupported PDF page dimensions.");
                    if (operation == 3)
                        return TextApi.select(page, ax, ay, bx, by, response);
                    if (operation != 1)
                        return error("Unknown PDF operation.");
                    int pixels = Math.min(MAX_EDGE * MAX_EDGE, Math.max(1024, budget));
                    double scale = Math.min((double) Math.min(pixels, MAX_EDGE) / Math.max(w, h),
                        Math.sqrt(pixels / ((double) w * h)));
                    int width = Math.max(1, (int) (w * scale));
                    int height = Math.max(1, (int) (h * scale));
                    Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
                    try (FileOutputStream stream = new FileOutputStream(output)) {
                        bitmap.eraseColor(Color.WHITE);
                        page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
                        if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, stream))
                            return error("Cannot encode this PDF page.");
                    } finally {
                        bitmap.recycle();
                    }
                    return response.put("width", width).put("height", height)
                        .put("point_width", w).put("point_height", h).toString();
                }
            }
        } catch (SecurityException exception) {
            return error("Password-protected or inaccessible PDF.");
        } catch (Exception exception) {
            return error("Cannot open or decode the PDF.");
        } finally {
            if (fd != null) {
                try { fd.close(); } catch (Exception ignored) {}
            }
        }
    }

    private static boolean validSize(int width, int height) {
        return width >= 1 && height >= 1 && width <= 15000 && height <= 15000;
    }

    /** Keep API 35-only types out of the class loaded on API 26–34. */
    @TargetApi(35)
    private static final class TextApi {
        private static void addRects(JSONArray rects, List<RectF> bounds, int w, int h) throws JSONException {
            for (RectF bound : bounds) {
                if (rects.length() >= MAX_RECTS)
                    break;
                double left = Math.max(0, bound.left), top = Math.max(0, bound.top);
                double right = Math.min(w, bound.right), bottom = Math.min(h, bound.bottom);
                if (right > left && bottom > top)
                    rects.put(new JSONArray().put(left / w).put(top / h)
                        .put((right - left) / w).put((bottom - top) / h));
            }
        }

        static String search(PdfRenderer document, int first, int last, String query,
                             JSONObject response) throws JSONException {
            JSONArray matches = new JSONArray();
            for (int i = first; i <= last && matches.length() < MAX_MATCHES; ++i) {
                try (PdfRenderer.Page page = document.openPage(i)) {
                    int w = page.getWidth(), h = page.getHeight();
                    if (!validSize(w, h))
                        continue;
                    for (PageMatchBounds match : page.searchText(query)) {
                        JSONArray rects = new JSONArray();
                        addRects(rects, match.getBounds(), w, h);
                        if (rects.length() > 0)
                            matches.put(new JSONObject().put("page", i).put("text", query).put("rects", rects));
                        if (matches.length() >= MAX_MATCHES)
                            break;
                    }
                }
            }
            return response.put("matches", matches).put("truncated", matches.length() == MAX_MATCHES).toString();
        }

        static String select(PdfRenderer.Page page, float ax, float ay, float bx, float by,
                             JSONObject response) throws JSONException {
            int w = page.getWidth(), h = page.getHeight();
            SelectionBoundary start = new SelectionBoundary(new Point(Math.round(ax * w), Math.round(ay * h)));
            SelectionBoundary end = new SelectionBoundary(new Point(Math.round(bx * w), Math.round(by * h)));
            PageSelection selected = page.selectContent(start, end);
            if ((selected == null || selected.getSelectedTextContents().isEmpty()) && (ax != bx || ay != by))
                selected = page.selectContent(end, start);
            StringBuilder text = new StringBuilder();
            JSONArray rects = new JSONArray();
            if (selected != null) {
                for (PdfPageTextContent part : selected.getSelectedTextContents()) {
                    if (text.length() >= MAX_TEXT)
                        break;
                    if (text.length() > 0)
                        text.append('\n');
                    String value = part.getText();
                    text.append(value, 0, Math.min(value.length(), MAX_TEXT - text.length()));
                    addRects(rects, part.getBounds(), w, h);
                }
            }
            return response.put("text", text.toString()).put("rects", rects).toString();
        }
    }
}
