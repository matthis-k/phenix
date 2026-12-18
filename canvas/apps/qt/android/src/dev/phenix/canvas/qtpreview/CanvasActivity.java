package dev.phenix.canvas.qtpreview;

import android.content.Intent;
import android.os.Bundle;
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
    final NotebookCopyPicker notebookCopy = new NotebookCopyPicker();

    @Override public void onCreate(Bundle state) {
        notebookCopy.restore(state);
        super.onCreate(state);
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        notebookCopy.save(state);
    }

    @Override protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        if (!notebookCopy.accept(requestCode, resultCode, data))
            super.onActivityResult(requestCode, resultCode, data);
    }

    private static final int CAPACITY = 256;
    private static final long MISSING = -1L;
    private static final ArrayDeque<StylusRecord> pending = new ArrayDeque<>();
    private static final class StylusRecord {
        final long device, time, packed;
        StylusRecord(long device, long time, long packed) {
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
        pending.addLast(new StylusRecord(event.getDeviceId(), event.getEventTime(), packed));
    }
    public static synchronized long takeTilt(long device, long time) {
        Iterator<StylusRecord> iter = pending.iterator();
        while (iter.hasNext()) {
            StylusRecord r = iter.next();
            if (r.device == device && r.time == time) { iter.remove(); return r.packed; }
        }
        return MISSING;
    }
    // Qt 6.8 translates generic stylus hover to mouse motion, dropping
    // changes of at most five physical pixels. Keep exact hover positions
    // along with button/contact edges; Qt still owns native ink samples.
    private static volatile boolean hoverBridgeReady = false;
    public static void setHoverBridgeReady(boolean ready) { hoverBridgeReady = ready; }
    private static native void nativeBarrelState(float rawX, float rawY, boolean down, boolean contact, boolean reset);
    private static final int BARREL_MASK = MotionEvent.BUTTON_STYLUS_PRIMARY |
        MotionEvent.BUTTON_STYLUS_SECONDARY | MotionEvent.BUTTON_SECONDARY;
    // Qt forwards the raw Android button mask as Qt buttons on contact;
    // BUTTON_STYLUS_PRIMARY is not Qt::RightButton. Button changes may
    // also look like tablet press/release despite continuous tip contact.
    private static final ArrayDeque<StylusRecord> penContacts = new ArrayDeque<>();
    private static synchronized void rememberPenContact(MotionEvent event) {
        int action = event.getActionMasked();
        int flags = barrelDown(event) ? 1 : 0;
        if (action == MotionEvent.ACTION_DOWN) flags |= 2;
        if (action == MotionEvent.ACTION_UP) flags |= 4;
        if (action == MotionEvent.ACTION_CANCEL) flags |= 8;
        while (penContacts.size() >= CAPACITY) penContacts.removeFirst();
        penContacts.addLast(new StylusRecord(event.getDeviceId(), event.getEventTime(), flags));
    }
    public static synchronized int takePenContact(long device, long time) {
        Iterator<StylusRecord> iter = penContacts.iterator();
        while (iter.hasNext()) {
            StylusRecord r = iter.next();
            if (r.device == device && r.time == time) { iter.remove(); return (int) r.packed; }
        }
        return -1;
    }
    private int contactDevice = Integer.MIN_VALUE;
    private int reportedDevice = Integer.MIN_VALUE;
    private boolean reportedDown = false, reportedContact = false;
    private static boolean stylus(MotionEvent event) {
        return event.getPointerCount() > 0 && event.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS;
    }
    private static boolean barrelDown(MotionEvent event) {
        int action = event.getActionMasked(), buttons = event.getButtonState();
        if (action == MotionEvent.ACTION_BUTTON_PRESS) buttons |= event.getActionButton();
        if (action == MotionEvent.ACTION_BUTTON_RELEASE) buttons &= ~event.getActionButton();
        return (buttons & BARREL_MASK) != 0;
    }
    private void reportBarrel(MotionEvent event, boolean contact) {
        if (!hoverBridgeReady) return;
        int device = event.getDeviceId(), action = event.getActionMasked();
        if (device != reportedDevice) {
            if (reportedDevice != Integer.MIN_VALUE) {
                nativeBarrelState(event.getRawX(), event.getRawY(), false, true, false);
            }
            reportedDevice = device;
            reportedDown = false;
            reportedContact = false;
        }
        boolean down = barrelDown(event);
        if (action == MotionEvent.ACTION_CANCEL || action == MotionEvent.ACTION_HOVER_EXIT) {
            // Leaving proximity is not a button release. Suppress the
            // pending click; keep its lifetime until a real state change.
            nativeBarrelState(event.getRawX(), event.getRawY(), reportedDown, contact, true);
            return;
        }
        boolean hover = !contact &&
            (action == MotionEvent.ACTION_HOVER_ENTER || action == MotionEvent.ACTION_HOVER_MOVE);
        if (hover || down != reportedDown || contact != reportedContact) {
            // Use floating-point Android coordinates; do not make ring
            // motion depend on either its radius or Qt's mouse dead zone.
            nativeBarrelState(event.getRawX(), event.getRawY(), down, contact, false);
            reportedDown = down;
            reportedContact = contact;
        }
    }
    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        rememberTilt(event);
        int action = event.getActionMasked();
        if (stylus(event) && action == MotionEvent.ACTION_DOWN) contactDevice = event.getDeviceId();
        if (event.getDeviceId() == contactDevice) {
            if (hoverBridgeReady && stylus(event)) rememberPenContact(event);
            // The final contact event is still part of the stroke, even if
            // the platform reports all buttons released at that instant.
            reportBarrel(event, true);
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL)
                contactDevice = Integer.MIN_VALUE;
        }
        return super.dispatchTouchEvent(event);
    }
    @Override public boolean dispatchGenericMotionEvent(MotionEvent event) {
        rememberTilt(event);
        if (hoverBridgeReady && stylus(event)) {
            int action = event.getActionMasked();
            boolean relevant = action == MotionEvent.ACTION_HOVER_ENTER ||
                action == MotionEvent.ACTION_HOVER_MOVE || action == MotionEvent.ACTION_HOVER_EXIT ||
                action == MotionEvent.ACTION_BUTTON_PRESS || action == MotionEvent.ACTION_BUTTON_RELEASE;
            if (relevant) {
                boolean contact = event.getDeviceId() == contactDevice || event.getPressure() > 0f;
                reportBarrel(event, contact);
                // Only consume non-contact side-button events. Qt still
                // delivers ordinary hover to sidebar controls and other UI.
                if (!contact && (action == MotionEvent.ACTION_BUTTON_PRESS || action == MotionEvent.ACTION_BUTTON_RELEASE)
                    && (event.getActionButton() & BARREL_MASK) != 0) return true;
            }
        }
        return super.dispatchGenericMotionEvent(event);
    }
    @Override public void onWindowFocusChanged(boolean hasFocus) {
        if (!hasFocus && hoverBridgeReady)
            nativeBarrelState(0f, 0f, reportedDown, reportedContact, true);
        super.onWindowFocusChanged(hasFocus);
    }
    @Override protected void onDestroy() {
        synchronized (CanvasActivity.class) { pending.clear(); penContacts.clear(); }
        super.onDestroy();
    }
}
