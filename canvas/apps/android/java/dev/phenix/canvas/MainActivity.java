package dev.phenix.canvas;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.DialogInterface;
import android.content.SharedPreferences;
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
import java.util.Set;
import java.util.LinkedHashSet;
import java.util.HashSet;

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
    private JSONArray tools, workspaces;
    private final Set<String> enabled = new LinkedHashSet<>();
    private FrameLayout root;
    private HorizontalScrollView dockScroll;
    private float dockX = 0f, dockY = 1f;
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
            JSONObject config = new JSONObject(nativeTools());
            tools = config.getJSONArray("tools");
            workspaces = config.getJSONArray("workspaces");
            SharedPreferences prefs = getPreferences(MODE_PRIVATE);
            Set<String> stored = prefs.getStringSet("workspaces", null);
            if (stored != null) enabled.addAll(stored);
            else {
                JSONArray defaults=config.getJSONArray("default_workspaces");
                for (int i=0;i<defaults.length();i++) enabled.add(defaults.getString(i));
            }
            activeTool = prefs.getString("activeTool", null);
            dockX = clamp(prefs.getFloat("dockX", 0f));
            dockY = clamp(prefs.getFloat("dockY", 1f));
            ensureVisibleTool();
        } catch (Exception e) { message("Unable to load tools"); finish(); return; }
        root = new FrameLayout(this);
        drawing = new CanvasView();
        root.addView(drawing, new FrameLayout.LayoutParams(-1, -1));
        dockScroll = new HorizontalScrollView(this);
        dockScroll.setHorizontalScrollBarEnabled(false);
        dockScroll.setFillViewport(false);
        toolbar = new LinearLayout(this);
        toolbar.setOrientation(LinearLayout.HORIZONTAL);
        toolbar.setPadding(dp(4), dp(4), dp(4), dp(4));
        dockScroll.addView(toolbar, new FrameLayout.LayoutParams(-2, -2));
        FrameLayout.LayoutParams dock = new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.LEFT);
        root.addView(dockScroll, dock);
        dockScroll.setElevation(dp(5));
        View.OnLayoutChangeListener relayout = new View.OnLayoutChangeListener() {
            @Override public void onLayoutChange(View v,int l,int t,int r,int b,int ol,int ot,int oright,int ob) { placeDock(); }
        };
        root.addOnLayoutChangeListener(relayout);
        dockScroll.addOnLayoutChangeListener(relayout);
        setContentView(root);
        rebuildDock();
        drawing.reload();
    }
    @Override public void onWindowFocusChanged(boolean focused) { super.onWindowFocusChanged(focused); if (focused) immersive(); }
    @Override protected void onPause() { if (ready && !nativeSave()) message("Notebook save failed"); super.onPause(); }
    private Button addButton(String text, String description, Runnable action, boolean selected) {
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
        return button;
    }
    private static float clamp(float n) { return Math.max(0f, Math.min(1f,n)); }
    private void placeDock() {
        if (root==null || dockScroll==null) return;
        float margin=dp(8);
        float w=Math.max(0,root.getWidth()-dockScroll.getWidth()-2*margin);
        float h=Math.max(0,root.getHeight()-dockScroll.getHeight()-2*margin);
        dockScroll.setTranslationX(w*dockX+Math.min(margin,Math.max(0,root.getWidth()-dockScroll.getWidth())));
        dockScroll.setTranslationY(h*dockY+Math.min(margin,Math.max(0,root.getHeight()-dockScroll.getHeight())));
    }
    private void savePreferences() {
        getPreferences(MODE_PRIVATE).edit().putStringSet("workspaces",new HashSet<>(enabled))
            .putString("activeTool",activeTool).putFloat("dockX",dockX).putFloat("dockY",dockY).apply();
    }
    private List<JSONObject> visibleTools() {
        Set<String> ids=new LinkedHashSet<>();
        // Presets are an ordered union. Tools not selected in the current
        // workspace remain registered and can be revealed at any time.
        for(int i=0;i<workspaces.length();i++) {
            JSONObject w=workspaces.optJSONObject(i);
            if(w==null || !enabled.contains(w.optString("id"))) continue;
            JSONArray items=w.optJSONArray("tools");
            if(items!=null) for(int k=0;k<items.length();k++) ids.add(items.optString(k));
        }
        List<JSONObject> result=new ArrayList<>();
        for(String id:ids) for(int i=0;i<tools.length();i++) {
            JSONObject t=tools.optJSONObject(i);
            if(t!=null && id.equals(t.optString("id"))) { result.add(t); break; }
        }
        // Always expose contributions that did not supply a workspace.
        Set<String> assigned=new HashSet<>();
        for(int i=0;i<workspaces.length();i++) {
            JSONObject w=workspaces.optJSONObject(i);
            JSONArray items=w==null?null:w.optJSONArray("tools");
            if(items!=null) for(int k=0;k<items.length();k++) assigned.add(items.optString(k));
        }
        for(int i=0;i<tools.length();i++) {
            JSONObject t=tools.optJSONObject(i);
            if(t!=null && !assigned.contains(t.optString("id"))) result.add(t);
        }
        return result;
    }
    private void ensureVisibleTool() {
        List<JSONObject> visible=visibleTools();
        for(JSONObject t:visible) if(t.optString("id").equals(activeTool)) return;
        activeTool=visible.isEmpty()?null:visible.get(0).optString("id");
    }
    private void chooseModes() {
        final int count=workspaces.length();
        final String[] ids=new String[count];
        String[] names=new String[count];
        final boolean[] selected=new boolean[count];
        for(int i=0;i<count;i++) {
            JSONObject w=workspaces.optJSONObject(i);
            ids[i]=w.optString("id"); names[i]=w.optString("label"); selected[i]=enabled.contains(ids[i]);
        }
        new AlertDialog.Builder(this).setTitle("Compose workspace")
            .setMultiChoiceItems(names,selected,new DialogInterface.OnMultiChoiceClickListener() {
                @Override public void onClick(DialogInterface d,int which,boolean checked) { selected[which]=checked; }
            })
            .setNegativeButton("Cancel",null)
            .setPositiveButton("Apply",new DialogInterface.OnClickListener() {
                @Override public void onClick(DialogInterface d,int which) {
                    drawing.cancelGesture(); enabled.clear();
                    for(int i=0;i<count;i++) if(selected[i]) enabled.add(ids[i]);
                    ensureVisibleTool(); savePreferences(); rebuildDock(); drawing.reload();
                }
            }).show();
    }
    private void rebuildDock() {
        toolbar.removeAllViews();
        addButton(open ? "−" : "+", open ? "Collapse tools" : "Expand tools", new Runnable() { @Override public void run() { open = !open; rebuildDock(); } }, false);
        if (!open) return;
        Button grip=addButton("⋮⋮","Move dock",new Runnable() { @Override public void run() {} },false);
        grip.setOnTouchListener(new View.OnTouchListener() {
            private float startX,startY,baseX,baseY;
            @Override public boolean onTouch(View v, MotionEvent event) {
                switch(event.getActionMasked()) {
                    case MotionEvent.ACTION_DOWN:
                        v.getParent().requestDisallowInterceptTouchEvent(true);
                        startX=event.getRawX(); startY=event.getRawY();
                        baseX=dockScroll.getTranslationX(); baseY=dockScroll.getTranslationY(); return true;
                    case MotionEvent.ACTION_MOVE:
                        float margin=dp(8);
                        float w=Math.max(1,root.getWidth()-dockScroll.getWidth()-2*margin);
                        float h=Math.max(1,root.getHeight()-dockScroll.getHeight()-2*margin);
                        dockX=clamp((baseX+event.getRawX()-startX-margin)/w);
                        dockY=clamp((baseY+event.getRawY()-startY-margin)/h);
                        placeDock(); return true;
                    case MotionEvent.ACTION_UP:
                    case MotionEvent.ACTION_CANCEL:
                        v.getParent().requestDisallowInterceptTouchEvent(false); savePreferences(); return true;
                    default: return true;
                }
            }
        });
        addButton("Modes","Compose workspace",new Runnable() { @Override public void run() { chooseModes(); } },false);
        for (JSONObject t : visibleTools()) {
            final String id=t.optString("id"), label=t.optString("label");
            addButton(label, label, new Runnable() { @Override public void run() { drawing.cancelGesture(); activeTool=id; savePreferences(); rebuildDock(); drawing.reload(); } }, id.equals(activeTool));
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
