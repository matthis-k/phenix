package dev.phenix.canvas.qtpreview;

import android.app.Activity;
import android.content.Context;
import android.graphics.Rect;
import android.os.Build;
import android.view.View;
import android.view.ViewTreeObserver;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import java.lang.ref.WeakReference;
import java.util.Collections;
import java.util.WeakHashMap;

/** Reserve only the active dock edge, not the opposite back-gesture edge. */
public final class DockGestures {
    private DockGestures() {}
    private static final WeakHashMap<View, ViewTreeObserver.OnGlobalLayoutListener> listeners =
        new WeakHashMap<>();
    private static final WeakHashMap<View, Rect> lastExclusion = new WeakHashMap<>();
    private static volatile boolean bottomInsetBridgeReady = false;
    private static native void nativeBottomInset(int pixels);
    private static final WeakHashMap<View, Integer> lastBottomInset = new WeakHashMap<>();

    public static void setBottomInsetBridgeReady() { bottomInsetBridgeReady = true; }

    public static void apply(Context context, boolean right) {
        if (!(context instanceof Activity)) return;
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
        } else if (Build.VERSION.SDK_INT >= 29) {
            decor.setSystemUiVisibility(decor.getSystemUiVisibility()
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }

        final ViewTreeObserver observer = decor.getViewTreeObserver();
        ViewTreeObserver.OnGlobalLayoutListener old = listeners.remove(decor);
        if (old != null) observer.removeOnGlobalLayoutListener(old);
        WeakReference<View> weakDecor = new WeakReference<>(decor);
        final ViewTreeObserver.OnGlobalLayoutListener listener = () -> {
            View view = weakDecor.get();
            if (view != null) update(view, right);
        };
        listeners.put(decor, listener);
        observer.addOnGlobalLayoutListener(listener);
        update(decor, right);
        // Re-evaluate once native insets reflect the navigation-bar change.
        decor.post(() -> {
            if (listeners.get(decor) == listener) update(decor, right);
        });
    }

    private static void publishBottomInset(View decor, View content, WindowInsets insets) {
        if (!bottomInsetBridgeReady || content == null || content.getHeight() <= 0 || insets == null) return;
        int inset;
        if (Build.VERSION.SDK_INT >= 30) {
            inset = insets.getInsets(WindowInsets.Type.navigationBars()
                | WindowInsets.Type.displayCutout() | WindowInsets.Type.mandatorySystemGestures()).bottom;
        } else {
            inset = insets.getSystemWindowInsetBottom();
            if (Build.VERSION.SDK_INT >= 29)
                inset = Math.max(inset, insets.getMandatorySystemGestureInsets().bottom);
        }

        // Decor often sizes the Qt view above the bar already. Do not
        // charge those native pixels to the usable sidebar a second time.
        int[] location = new int[2];
        decor.getLocationOnScreen(location);
        int safeBottom = location[1] + decor.getHeight() - inset;
        content.getLocationOnScreen(location);
        int overlap = Math.min(inset, Math.max(0, location[1] + content.getHeight() - safeBottom));
        Integer previous = lastBottomInset.put(decor, overlap);
        if (previous == null || previous != overlap) nativeBottomInset(overlap);
    }

    private static void update(View view, boolean right) {
        int width = view.getWidth(), height = view.getHeight();
        if (width <= 0 || height <= 0) return;
        WindowInsets insets = view.getRootWindowInsets();
        publishBottomInset(view, view.findViewById(android.R.id.content), insets);
        if (Build.VERSION.SDK_INT < 29) return;
        int edge = Math.round(52f * view.getResources().getDisplayMetrics().density);
        if (insets != null) {
            android.graphics.Insets gestures = insets.getSystemGestureInsets();
            edge = Math.max(edge, right ? gestures.right : gestures.left);
        }
        edge = Math.min(edge, width / 2);
        // Replace rather than append, so switching sides restores the old edge.
        Rect area = right ? new Rect(width - edge, 0, width, height) : new Rect(0, 0, edge, height);
        if (!area.equals(lastExclusion.put(view, area)))
            view.setSystemGestureExclusionRects(Collections.singletonList(area));
    }
}
