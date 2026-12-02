package dev.phenix.canvas.qtpreview;

import android.view.InputDevice;
import android.view.MotionEvent;
import org.qtproject.qt.android.bindings.QtActivity;
import java.util.ArrayDeque;
import java.util.Iterator;

/** Preserve stylus metadata that Android's Qt tablet bridge currently drops.
 * Qt remains responsible for position, pressure, device ownership and events.
 * No synthetic pointer events or device-specific graphite logic.
 */
public class CanvasActivity extends QtActivity {
    private static final int CAPACITY = 256;
    private static final long MISSING = -1L;
    private static final ArrayDeque<TiltRecord> pending = new ArrayDeque<>();
    private static final class TiltRecord {
        final long device, time, packed;
        TiltRecord(long device, long time, long packed) {
            this.device = device; this.time = time; this.packed = packed;
        }
    }
    private static synchronized void rememberTilt(MotionEvent event) {
        if (event.getPointerCount() == 0) return;
        // Match Qt's tablet event: pointer zero and current event time.
        int tool = event.getToolType(0);
        if (tool != MotionEvent.TOOL_TYPE_STYLUS && tool != MotionEvent.TOOL_TYPE_ERASER) return;
        InputDevice device = event.getDevice();
        if (device == null || device.getMotionRange(MotionEvent.AXIS_TILT, event.getSource()) == null) return;
        if (event.getActionMasked() == MotionEvent.ACTION_CANCEL) {
            pending.removeIf(r -> r.device == event.getDeviceId());
            return;
        }
        float tilt = event.getAxisValue(MotionEvent.AXIS_TILT, 0);
        float orientation = device.getMotionRange(MotionEvent.AXIS_ORIENTATION, event.getSource()) == null
            ? Float.NaN : event.getAxisValue(MotionEvent.AXIS_ORIENTATION, 0);
        if (!Float.isFinite(tilt) || tilt < 0f || tilt > Math.PI / 2 + 1e-6) return;
        long packed = ((long) Float.floatToIntBits(tilt) << 32)
            | (Float.floatToIntBits(orientation) & 0xffffffffL);
        // dispatchGenericMotionEvent and dispatchTouchEvent can see the same
        // timestamp. Keep only the newest record for an exact key.
        pending.removeIf(r -> r.device == event.getDeviceId() && r.time == event.getEventTime());
        while (pending.size() >= CAPACITY) pending.removeFirst();
        pending.addLast(new TiltRecord(event.getDeviceId(), event.getEventTime(), packed));
    }
    public static synchronized long takeTilt(long device, long time) {
        Iterator<TiltRecord> iter = pending.iterator();
        while (iter.hasNext()) {
            TiltRecord r = iter.next();
            if (r.device == device && r.time == time) { iter.remove(); return r.packed; }
        }
        return MISSING;
    }
    // Qt 6.8 forwards generic stylus hover as mouse motion and does
    // not deliver ACTION_BUTTON_PRESS to the tablet event filter.
    // Forward only the raw non-contact button edge; Qt still owns ink.
    private static volatile boolean hoverBridgeReady = false;
    public static void setHoverBridgeReady(boolean ready) { hoverBridgeReady = ready; }
    private static native void nativeHoverButton(float rawX, float rawY);
    private int contactDevice = Integer.MIN_VALUE;
    private int hoverDevice = Integer.MIN_VALUE;
    private boolean hoverButtonDown = false;
    private static boolean stylus(MotionEvent event) {
        return event.getPointerCount() > 0 && event.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS;
    }
    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        rememberTilt(event);
        int action = event.getActionMasked();
        if (stylus(event) && action == MotionEvent.ACTION_DOWN) {
            contactDevice = event.getDeviceId();
            hoverButtonDown = false;
        }
        if (event.getDeviceId() == contactDevice &&
            (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL)) {
            contactDevice = Integer.MIN_VALUE;
        }
        return super.dispatchTouchEvent(event);
    }
    @Override public boolean dispatchGenericMotionEvent(MotionEvent event) {
        rememberTilt(event);
        if (hoverBridgeReady && stylus(event)) {
            int action = event.getActionMasked();
            int device = event.getDeviceId();
            if (device != hoverDevice || action == MotionEvent.ACTION_HOVER_EXIT) {
                hoverDevice = device;
                hoverButtonDown = false;
            }
            boolean hover = action == MotionEvent.ACTION_HOVER_ENTER ||
                action == MotionEvent.ACTION_HOVER_MOVE ||
                action == MotionEvent.ACTION_BUTTON_PRESS ||
                action == MotionEvent.ACTION_BUTTON_RELEASE;
            if (hover && device != contactDevice && event.getPressure() <= 0f) {
                int mask = MotionEvent.BUTTON_STYLUS_PRIMARY | MotionEvent.BUTTON_STYLUS_SECONDARY |
                    MotionEvent.BUTTON_SECONDARY;
                int buttons = event.getButtonState();
                if (action == MotionEvent.ACTION_BUTTON_PRESS) buttons |= event.getActionButton();
                if (action == MotionEvent.ACTION_BUTTON_RELEASE) buttons &= ~event.getActionButton();
                boolean down = (buttons & mask) != 0;
                if (down && !hoverButtonDown) nativeHoverButton(event.getRawX(), event.getRawY());
                hoverButtonDown = down;
                // Do not turn the side-button click into a mouse action.
                // Ordinary hover movement and all touch/contact events
                // remain with Qt, including interaction inside the wheel.
                if ((action == MotionEvent.ACTION_BUTTON_PRESS || action == MotionEvent.ACTION_BUTTON_RELEASE)
                    && (event.getActionButton() & mask) != 0) return true;
            }
        }
        return super.dispatchGenericMotionEvent(event);
    }
    @Override protected void onDestroy() {
        synchronized (CanvasActivity.class) { pending.clear(); }
        super.onDestroy();
    }
}
