package dev.phenix.canvas;

import android.app.Activity;
import android.os.Bundle;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.Toast;
import org.json.JSONArray;
import org.json.JSONObject;
import org.json.JSONException;
import java.io.File;
import java.util.ArrayList;
import java.util.List;

/** Thin platform shell: input, temporary dock and path rendering. Tools live in Rust plugins. */
public final class MainActivity extends Activity {
    static { System.loadLibrary("phenix_canvas"); }
    private static native boolean nativeOpen(String path);
    private static native String nativeTools();
    private static native String nativeScene(String tool);
    private static native String nativePreview(String tool, String samples);
    private static native boolean nativeCommit(String tool, String samples);
    private static native boolean nativeUndo();
    private static native boolean nativeRedo();
    private static native boolean nativeSave();

    private CanvasView drawing;
    private LinearLayout toolbar;
    private String activeTool;
    private boolean open;
    private boolean ready;
    private JSONArray tools;
    private int dp(float n) { return Math.round(n * getResources().getDisplayMetrics().density); }
    private void message(String text) { Toast.makeText(this, text, Toast.LENGTH_SHORT).show(); }
    private void immersive() {
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getInsetsController();
            if (controller != null) {
                controller.hide(WindowInsets.Type.systemBars());
                controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE);
        }
    }
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        immersive();
        ready = nativeOpen(new File(getFilesDir(), "notebook.canvas").getAbsolutePath());
        if (!ready) { message("Unable to open notebook; original file retained"); finish(); return; }
        try {
            tools = new JSONArray(nativeTools());
            activeTool = tools.length() > 0 ? tools.getJSONObject(0).getString("id") : null;
        } catch (Exception e) { message("Unable to load tools"); finish(); return; }
        FrameLayout root = new FrameLayout(this);
        drawing = new CanvasView();
        root.addView(drawing, new FrameLayout.LayoutParams(-1, -1));
        HorizontalScrollView scroll = new HorizontalScrollView(this);
        scroll.setHorizontalScrollBarEnabled(false);
        scroll.setFillViewport(false);
        toolbar = new LinearLayout(this);
        toolbar.setOrientation(LinearLayout.HORIZONTAL);
        toolbar.setPadding(dp(4), dp(4), dp(4), dp(4));
        scroll.addView(toolbar, new FrameLayout.LayoutParams(-2, -2));
        FrameLayout.LayoutParams dock = new FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM | Gravity.START);
        dock.setMargins(dp(12), dp(12), dp(12), dp(18));
        root.addView(scroll, dock);
        scroll.setElevation(dp(5));
        setContentView(root);
        rebuildDock();
        drawing.reload();
    }
    @Override public void onWindowFocusChanged(boolean focused) { super.onWindowFocusChanged(focused); if (focused) immersive(); }
    @Override protected void onPause() { if (ready && !nativeSave()) message("Notebook save failed"); super.onPause(); }
    private void addButton(String text, String description, Runnable action, boolean selected) {
        Button button = new Button(this);
        button.setText(text);
        button.setContentDescription(description);
        button.setAllCaps(false);
        button.setTextSize(14);
        button.setMinWidth(dp(48));
        button.setMinimumWidth(dp(48));
        button.setPadding(dp(10), 0, dp(10), 0);
        button.setBackgroundTintList(android.content.res.ColorStateList.valueOf(selected ? 0xffc9e7da : Color.WHITE));
        button.setOnClickListener(new View.OnClickListener() { @Override public void onClick(View v) { action.run(); } });
        toolbar.addView(button, new LinearLayout.LayoutParams(-2, dp(52)));
    }
    private void rebuildDock() {
        toolbar.removeAllViews();
        addButton(open ? "−" : "+", open ? "Collapse tools" : "Expand tools", new Runnable() { @Override public void run() { open = !open; rebuildDock(); } }, false);
        if (!open) return;
        for (int i = 0; i < tools.length(); i++) {
            JSONObject t = tools.optJSONObject(i);
            if (t == null) continue;
            String id = t.optString("id"), label = t.optString("label");
            addButton(label, label, new Runnable() { @Override public void run() { drawing.cancelGesture(); activeTool = id; rebuildDock(); drawing.reload(); } }, id.equals(activeTool));
        }
        addButton("Undo", "Undo", new Runnable() { @Override public void run() { drawing.cancelGesture(); if (nativeUndo()) changed(); } }, false);
        addButton("Redo", "Redo", new Runnable() { @Override public void run() { drawing.cancelGesture(); if (nativeRedo()) changed(); } }, false);
    }
    private void changed() {
        drawing.reload();
        if (!nativeSave()) message("Notebook save failed; retry on pause");
    }
    private static final class DrawPath {
        Path path; Paint fill, stroke; Matrix transform;
    }
    private static int color(JSONArray a) throws JSONException { return Color.rgb(a.getInt(0), a.getInt(1), a.getInt(2)); }
    private static List<DrawPath> decodeScene(String text) throws JSONException {
        List<DrawPath> result = new ArrayList<>();
        if (text == null) return result;
        JSONArray groups = new JSONObject(text).getJSONArray("groups");
        for (int g = 0; g < groups.length(); g++) {
            JSONObject group = groups.getJSONObject(g);
            JSONArray m = group.getJSONArray("transform");
            Matrix matrix = new Matrix();
            matrix.setValues(new float[]{(float)m.getDouble(0), (float)m.getDouble(2), (float)m.getDouble(4), (float)m.getDouble(1), (float)m.getDouble(3), (float)m.getDouble(5), 0, 0, 1});
            JSONArray paths = group.getJSONArray("paths");
            for (int p = 0; p < paths.length(); p++) {
                JSONObject data = paths.getJSONObject(p);
                DrawPath d = new DrawPath(); d.path = new Path(); d.transform = matrix;
                JSONArray commands = data.getJSONArray("commands");
                for (int j = 0; j < commands.length(); j++) {
                    JSONArray c = commands.getJSONArray(j);
                    switch (c.getString(0)) {
                        case "M": d.path.moveTo((float)c.getDouble(1),(float)c.getDouble(2)); break;
                        case "L": d.path.lineTo((float)c.getDouble(1),(float)c.getDouble(2)); break;
                        case "C": d.path.cubicTo((float)c.getDouble(1),(float)c.getDouble(2),(float)c.getDouble(3),(float)c.getDouble(4),(float)c.getDouble(5),(float)c.getDouble(6)); break;
                        case "Z": d.path.close(); break;
                        default: throw new JSONException("Unknown graphics command");
                    }
                }
                if (!data.isNull("fill")) { d.fill = new Paint(Paint.ANTI_ALIAS_FLAG); d.fill.setColor(color(data.getJSONArray("fill"))); d.fill.setStyle(Paint.Style.FILL); }
                JSONObject stroke = data.optJSONObject("stroke");
                if (stroke != null) { d.stroke = new Paint(Paint.ANTI_ALIAS_FLAG); d.stroke.setColor(color(stroke.getJSONArray("color"))); d.stroke.setStyle(Paint.Style.STROKE); d.stroke.setStrokeWidth((float)stroke.getDouble("width")); d.stroke.setStrokeCap(Paint.Cap.ROUND); d.stroke.setStrokeJoin(Paint.Join.ROUND); }
                result.add(d);
            }
        }
        return result;
    }
    private final class CanvasView extends View {
        private List<DrawPath> committed = new ArrayList<>(), preview = new ArrayList<>();
        private JSONArray samples = new JSONArray();
        private Matrix view = new Matrix(), previewView = null;
        private int pointer = -1;
        private String gestureTool;
        private final float density = getResources().getDisplayMetrics().density;
        CanvasView() { super(MainActivity.this); setBackgroundColor(0xfffaf9f4); }
        private Matrix decodeView(String text) throws JSONException {
            JSONObject v = new JSONObject(text).getJSONObject("view"), o = v.getJSONObject("offset");
            float z=(float)v.getDouble("scale"), x=(float)o.getDouble("x"), y=(float)o.getDouble("y");
            Matrix m=new Matrix(); m.setValues(new float[]{z,0,x,0,z,y,0,0,1}); return m;
        }
        void reload() { try { String text = nativeScene(activeTool == null ? "" : activeTool); if (text == null) throw new JSONException("No scene"); committed = decodeScene(text); view=decodeView(text); invalidate(); } catch (JSONException e) { message("Scene rendering failed"); } }
        void cancelGesture() { pointer = -1; samples = new JSONArray(); preview.clear(); previewView=null; invalidate(); }
        private void drawPaths(Canvas canvas, List<DrawPath> paths) {
            for (DrawPath d : paths) { canvas.save(); canvas.concat(d.transform); if (d.fill != null) canvas.drawPath(d.path, d.fill); if (d.stroke != null) canvas.drawPath(d.path, d.stroke); canvas.restore(); }
        }
        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas); canvas.save(); canvas.scale(density, density); canvas.concat(previewView==null ? view : previewView); drawPaths(canvas, committed); drawPaths(canvas, preview); canvas.restore();
        }
        private void sample(float x, float y, float pressure) {
            if (samples.length() >= 20000) return;
            if (!Float.isFinite(x) || !Float.isFinite(y) || !Float.isFinite(pressure)) return;
            try { samples.put(new JSONObject().put("position", new JSONObject().put("x", x/density).put("y", y/density)).put("pressure", Math.max(0, Math.min(1, pressure)))); }
            catch (JSONException e) { cancelGesture(); }
        }
        private void updatePreview() {
            try { String text=nativePreview(gestureTool, samples.toString()); if(text==null) { preview.clear(); previewView=null; } else { preview=decodeScene(text); previewView=decodeView(text); } }
            catch (JSONException e) { preview.clear(); previewView=null; }
            invalidate();
        }
        @Override public boolean onTouchEvent(MotionEvent event) {
            int action = event.getActionMasked(), i = event.getActionIndex();
            if (action == MotionEvent.ACTION_DOWN) {
                if (activeTool == null) return false;
                pointer = event.getPointerId(i); gestureTool = activeTool; samples = new JSONArray(); preview.clear();
                sample(event.getX(i), event.getY(i), event.getPressure(i));
                return true;
            }
            if (pointer < 0) return true;
            if (action == MotionEvent.ACTION_CANCEL) { cancelGesture(); return true; }
            if (action == MotionEvent.ACTION_POINTER_DOWN) return true;
            int index = event.findPointerIndex(pointer);
            if (index < 0) { cancelGesture(); return true; }
            if (action == MotionEvent.ACTION_MOVE) {
                for (int h = 0; h < event.getHistorySize(); h++) sample(event.getHistoricalX(index,h), event.getHistoricalY(index,h), event.getHistoricalPressure(index,h));
                sample(event.getX(index),event.getY(index),event.getPressure(index)); updatePreview(); return true;
            }
            if ((action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP) && event.getPointerId(i) == pointer) {
                sample(event.getX(i), event.getY(i), event.getPressure(i));
                boolean ok = samples.length() >= 2 && nativeCommit(gestureTool, samples.toString());
                cancelGesture(); if (ok) changed(); return true;
            }
            return true;
        }
    }
}
