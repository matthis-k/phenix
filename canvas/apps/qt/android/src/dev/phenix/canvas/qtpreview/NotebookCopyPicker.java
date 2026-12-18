package dev.phenix.canvas.qtpreview;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;

/** Keep the association with the staged copy across process recreation in DocumentsUI. */
public final class NotebookCopyPicker {
    private static final String STATE_KEY = "dev.phenix.canvas.notebookCopy";
    private static final int REQUEST = 0x5043;
    private String pending;

    void restore(Bundle state) {
        if (state != null) pending = state.getString(STATE_KEY);
    }

    void save(Bundle state) {
        if (pending != null) state.putString(STATE_KEY, pending);
    }

    public static boolean launch(Context context, String token) {
        if (!(context instanceof CanvasActivity)) return false;
        CanvasActivity activity = (CanvasActivity) context;
        activity.runOnUiThread(() -> {
            if (activity.isFinishing() || activity.isDestroyed() || activity.notebookCopy.pending != null) {
                deliver(token, null);
                return;
            }
            Intent create = new Intent(Intent.ACTION_CREATE_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("application/octet-stream")
                .putExtra(Intent.EXTRA_TITLE, "Notebook.canvas");
            activity.notebookCopy.pending = token;
            try {
                activity.startActivityForResult(create, REQUEST);
            } catch (ActivityNotFoundException | SecurityException error) {
                activity.notebookCopy.pending = null;
                deliver(token, null);
            }
        });
        return true;
    }

    boolean accept(int requestCode, int resultCode, Intent data) {
        if (requestCode != REQUEST) return false;
        String token = pending;
        pending = null;
        if (token == null) return true;
        Uri uri = data == null ? null : data.getData();
        if (resultCode == Activity.RESULT_CANCELED) deliver(token, "");
        else if (resultCode == Activity.RESULT_OK && uri != null && "content".equals(uri.getScheme()))
            deliver(token, uri.toString());
        else deliver(token, null);
        return true;
    }

    // Android can return a result before Qt has loaded its libraries. Both
    // arrival orders deliver exactly once, without waiting on the UI thread.
    private static boolean ready;
    private static String completedToken;
    private static String completedUri;
    private static native void nativeResult(String token, String uri);

    private static synchronized void deliver(String token, String uri) {
        if (ready) nativeResult(token, uri);
        else {
            completedToken = token;
            completedUri = uri;
        }
    }

    public static synchronized void connect() {
        ready = true;
        if (completedToken != null) {
            nativeResult(completedToken, completedUri);
            completedToken = completedUri = null;
        }
    }
}
