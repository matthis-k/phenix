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
    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        rememberTilt(event);
        return super.dispatchTouchEvent(event);
    }
    @Override public boolean dispatchGenericMotionEvent(MotionEvent event) {
        rememberTilt(event);
        return super.dispatchGenericMotionEvent(event);
    }
    @Override protected void onDestroy() {
        synchronized (CanvasActivity.class) { pending.clear(); }
        super.onDestroy();
    }
}
