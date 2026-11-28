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
    public static String render(String source, String directory) {
        try (ParcelFileDescriptor fd = ParcelFileDescriptor.open(new File(source), ParcelFileDescriptor.MODE_READ_ONLY);
             PdfRenderer document = new PdfRenderer(fd)) {
            int count = document.getPageCount();
            if (count < 1 || count > 64) throw new IllegalArgumentException("PDF must contain 1–64 pages");
            JSONArray pages = new JSONArray();
            for (int i = 0; i < count; ++i) {
                try (PdfRenderer.Page page = document.openPage(i)) {
                    int w = page.getWidth(), h = page.getHeight();
                    if (w < 1 || h < 1 || w > 10000 || h > 10000) throw new IllegalArgumentException("Invalid PDF page dimensions");
                    float scale = Math.min(2f, 2048f / Math.max(w, h));
                    Bitmap bitmap = Bitmap.createBitmap(Math.max(1, Math.round(w * scale)), Math.max(1, Math.round(h * scale)), Bitmap.Config.ARGB_8888);
                    File file = new File(directory, "preview-" + i + ".png");
                    try (FileOutputStream out = new FileOutputStream(file)) {
                        bitmap.eraseColor(Color.WHITE);
                        page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
                        if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)) throw new IllegalStateException("Cannot encode PDF page");
                    } finally { bitmap.recycle(); }
                    pages.put(new JSONObject().put("path", file.getAbsolutePath()).put("width", w).put("height", h).put("page", i));
                }
            }
            return new JSONObject().put("pages", pages).toString();
        } catch (Exception e) {
            try { return new JSONObject().put("error", e.toString()).toString(); }
            catch (Exception ignored) { return "{}"; }
        }
    }
}
