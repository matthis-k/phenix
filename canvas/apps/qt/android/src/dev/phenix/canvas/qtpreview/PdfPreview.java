package dev.phenix.canvas.qtpreview;

import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.pdf.PdfRenderer;
import android.os.ParcelFileDescriptor;
import java.io.File;
import java.io.FileOutputStream;
import org.json.JSONArray;
import org.json.JSONObject;

/** Android Qt kits do not ship QtPdf. Use the platform PDF decoder. */
public final class PdfPreview {
    private PdfPreview() {}
    public static String render(String source, String directory, int first, int last) {
        try (ParcelFileDescriptor fd = ParcelFileDescriptor.open(new File(source), ParcelFileDescriptor.MODE_READ_ONLY);
             PdfRenderer document = new PdfRenderer(fd)) {
            int count = document.getPageCount();
            if (first < 0) first = 0;
            if (last < 0) last = count - 1;
            if (first > last || last >= count) throw new IllegalArgumentException("The selected range is outside this PDF.");
            if (last - first >= 64) throw new IllegalArgumentException("Select no more than 64 pages per import.");
            JSONArray pages = new JSONArray();
            long previewBytes = 0;
            for (int i = first; i <= last; ++i) {
                try (PdfRenderer.Page page = document.openPage(i)) {
                    int w = page.getWidth(), h = page.getHeight();
                    if (w < 3 || h < 3 || w > 7500 || h > 7500) throw new IllegalArgumentException("Invalid PDF page dimensions");
                    float scale = Math.min(2f, 2048f / Math.max(w, h));
                    Bitmap bitmap = Bitmap.createBitmap(Math.max(1, Math.round(w * scale)), Math.max(1, Math.round(h * scale)), Bitmap.Config.ARGB_8888);
                    File file = new File(directory, "preview-" + i + ".png");
                    try (FileOutputStream out = new FileOutputStream(file)) {
                        bitmap.eraseColor(Color.WHITE);
                        page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
                        if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)) throw new IllegalStateException("Cannot encode PDF page");
                    } finally { bitmap.recycle(); }
                    previewBytes += file.length();
                    if (previewBytes > 256L * 1024 * 1024) throw new IllegalArgumentException("The PDF exceeds the rendered import size limit");
                    pages.put(new JSONObject().put("path", file.getAbsolutePath()).put("width", w).put("height", h).put("page", i));
                }
            }
            return new JSONObject().put("pages", pages).toString();
        } catch (Exception e) {
            String message = e instanceof SecurityException ? "Password-protected PDFs are not supported yet."
                    : e instanceof IllegalArgumentException ? e.getMessage() : "Cannot open or decode the PDF.";
            try { return new JSONObject().put("error", message).toString(); }
            catch (Exception ignored) { return "{}"; }
        }
    }
}
