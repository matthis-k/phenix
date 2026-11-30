package dev.phenix.canvas.qtpreview;

import android.app.Activity;
import android.content.Context;
import android.graphics.Rect;
import android.os.Build;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import java.util.Collections;
import java.util.WeakHashMap;

/** Reserve only the active dock edge, not the opposite back-gesture edge. */
public final class DockGestures {
    private DockGestures() {}
    private static final WeakHashMap<View, View.OnLayoutChangeListener> listeners =
        new WeakHashMap<>();

    public static void apply(Context context, boolean right) {
        if (!(context instanceof Activity) || Build.VERSION.SDK_INT < 29) return;
        Window window = ((Activity) context).getWindow();
        View decor = window.getDecorView();

        // Android normally limits exclusions to 200dp per edge. The documented
        // exemption is a stickily hidden navigation bar. Transient system bars
        // remain available by a system swipe; do not hide the status bar.
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                controller.setSystemBarsBehavior(
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                controller.hide(WindowInsets.Type.navigationBars());
            }
        } else {
            decor.setSystemUiVisibility(decor.getSystemUiVisibility()
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }

        View.OnLayoutChangeListener old = listeners.remove(decor);
        if (old != null) decor.removeOnLayoutChangeListener(old);
        View.OnLayoutChangeListener listener = (v, l, t, r, b, ol, ot, or, ob) ->
            update(v, right);
        listeners.put(decor, listener);
        decor.addOnLayoutChangeListener(listener);
        update(decor, right);
        // Re-evaluate once native insets reflect the navigation-bar change.
        decor.post(() -> {
            if (listeners.get(decor) == listener) update(decor, right);
        });
    }

    private static void update(View view, boolean right) {
        int width = view.getWidth(), height = view.getHeight();
        if (width <= 0 || height <= 0) return;
        int edge = Math.round(52f * view.getResources().getDisplayMetrics().density);
        WindowInsets insets = view.getRootWindowInsets();
        if (insets != null) {
            android.graphics.Insets gestures = insets.getSystemGestureInsets();
            edge = Math.max(edge, right ? gestures.right : gestures.left);
        }
        edge = Math.min(edge, width / 2);
        // Replace rather than append, so switching sides restores the old edge.
        view.setSystemGestureExclusionRects(Collections.singletonList(
            right ? new Rect(width - edge, 0, width, height)
                  : new Rect(0, 0, edge, height)));
        android.util.Log.i("PhenixDock", "requested edge=" + (right ? "right" : "left")
            + " widthPx=" + edge + " heightPx=" + height);
    }
}
