package dev.phenix.canvas.qtpreview;

import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;

/** Metadata for a file the user already picked. No persistent URI is stored. */
public final class ResourceFiles {
    private ResourceFiles() {}

    public static String displayName(Context context, String input) {
        Uri uri = Uri.parse(input);
        if (!"content".equals(uri.getScheme())) return "";
        try (Cursor cursor = context.getContentResolver().query(uri,
                new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && !cursor.isNull(0)) {
                return cursor.getString(0);
            }
        } catch (RuntimeException unavailable) {
            // Some document providers don't implement metadata queries.
        }
        return "";
    }
}
