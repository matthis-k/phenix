package dev.phenix.canvas;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.DialogInterface;
import android.content.SharedPreferences;
import android.content.Intent;
import android.net.Uri;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import android.os.Bundle;
import android.graphics.Canvas;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.RectF;
import android.graphics.pdf.PdfRenderer;
import android.graphics.pdf.PdfDocument;
import android.os.ParcelFileDescriptor;
import android.util.LruCache;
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
    private static native String nativeSceneUpdate(String tool,boolean reset);
    private static native String nativeHover(String tool,double x,double y);
    private static native boolean nativeControlHit(String tool,double x,double y);
    private static native String nativePreview(String tool, String samples,long epoch,int start);
    private static native boolean nativeCommit(String tool, String samples);
    private static native boolean nativeUndo();
    private static native boolean nativeRedo();
    private static native boolean nativeSave();
    private static native boolean nativeAction(String tool,String input);
    private static native boolean nativeView(String input);
    private static native boolean nativeExport(String path);
    private static native byte[] nativeAsset(long id);
    private static native String nativeMenu(String id);
    private static native String nativeContextMenu(String id,double x,double y,boolean global);
    private static final LruCache<String,Bitmap> images=new LruCache<String,Bitmap>(64*1024*1024){@Override protected int sizeOf(String key,Bitmap b){return b.getByteCount();}};
    private static final LruCache<Long,int[]> imageDimensions=new LruCache<>(2048);
    private static void clearImages(){images.evictAll();imageDimensions.evictAll();}
    private String pendingImport;

    private CanvasView drawing;
    private LinearLayout toolbar, quickbar, dockBody;
    private HorizontalScrollView quickScroll;
    private final java.util.LinkedHashMap<String,ArrayList<Integer>> palettes=new java.util.LinkedHashMap<>();
    private String activePalette="Everyday";
    private FrameLayout floatingDock;
    private final java.util.Map<String,String> lastVariant=new java.util.HashMap<>();
    private final java.util.LinkedHashSet<String> pinnedTools=new java.util.LinkedHashSet<>();
    private final java.util.Map<String,View> toolAnchors=new java.util.HashMap<>();
    private View settingsAnchor;
    private LinearLayout guidance;
    private JSONObject interactionStatus;
    private String activeTool;
    private final InputBindings inputBindings=new InputBindings();
    // Stable physical input names, independent of configured tools.
    private static final String[] INPUT_SOURCES={"stylus.primary","stylus.secondary","stylus.inverted"};
    private static final String[] INPUT_LABELS={"Primary pen button","Secondary pen button","Inverted pen tip"};
    private boolean open;
    private boolean ready;
    private JSONArray tools, workspaces,defaultShortcuts;
    private final Set<String> enabled = new LinkedHashSet<>();
    private FrameLayout root;
    private HorizontalScrollView dockScroll;
    private float dockX = 0f, dockY = 1f;
    private int dp(float n) { return Math.round(n * getResources().getDisplayMetrics().density); }
    private void message(String text) { Toast.makeText(this, text, Toast.LENGTH_SHORT).show(); }
    private void immersive() {
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getDecorView().getWindowInsetsController();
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
        String notebook=getPreferences(MODE_PRIVATE).getString("notebook","notebook.canvas");
        if(!notebook.matches("[a-zA-Z0-9_-]+\\.canvas")) notebook="notebook.canvas";
        ready = nativeOpen(new File(getFilesDir(), notebook).getAbsolutePath());
        if (!ready) {
            android.util.Log.e("PhenixCanvas","Unable to open notebook "+notebook);
            message("Unable to open notebook; original file retained"); finish(); return;
        }
        clearImages();
        try {
            JSONObject config = new JSONObject(nativeTools());
            tools = config.getJSONArray("tools");
            workspaces = config.getJSONArray("workspaces");
            defaultShortcuts=config.getJSONArray("default_shortcuts");
            loadInputBindings(config.optJSONArray("default_input_bindings"));
            SharedPreferences prefs = getPreferences(MODE_PRIVATE);
            Set<String> stored = prefs.getStringSet("workspaces", null);
            if (stored != null) enabled.addAll(stored);
            else {
                JSONArray defaults=config.getJSONArray("default_workspaces");
                for (int i=0;i<defaults.length();i++) enabled.add(defaults.getString(i));
            }
            loadPalettes(prefs);
            loadToolPreferences(prefs);
            // Migrate only the old stock layout; preserve intentional pins
            // or workspace combinations. Empty user layouts remain possible.
            Set<String> oldStock=new HashSet<>();
            JSONArray previousDefaults=config.optJSONArray("previous_default_workspaces");
            if(previousDefaults!=null)for(int i=0;i<previousDefaults.length();i++)oldStock.add(previousDefaults.optString(i));
            if(!prefs.getBoolean("compactToolbarInitialized",false)){
                if(!prefs.contains("pinnedTools")||pinnedTools.isEmpty()&&enabled.equals(oldStock)){enabled.clear();resetShortcuts();}
                prefs.edit().putBoolean("compactToolbarInitialized",true).apply();
            }
            restoreToolParameters();
            open=prefs.getBoolean("dockOpen",true);
            activeTool = prefs.getString("activeTool", null);
            dockX = clamp(prefs.getFloat("dockX", 0f));
            dockY = clamp(prefs.getFloat("dockY", 1f));
            ensureVisibleTool();savePreferences();
        } catch (Exception e) { android.util.Log.e("PhenixCanvas","Unable to load tools",e); message("Unable to load tools"); finish(); return; }
        root = new FrameLayout(this);
        drawing = new CanvasView();
        root.addView(drawing, new FrameLayout.LayoutParams(-1, -1));
        dockScroll = new HorizontalScrollView(this);
        dockScroll.setHorizontalScrollBarEnabled(false);
        dockScroll.setFillViewport(false);
        toolbar = new LinearLayout(this);
        toolbar.setOrientation(LinearLayout.HORIZONTAL);
        toolbar.setPadding(dp(4), dp(4), dp(4), dp(4));
        android.graphics.drawable.GradientDrawable dockBackground=new android.graphics.drawable.GradientDrawable();
        dockBackground.setColor(Color.WHITE);dockBackground.setCornerRadius(dp(12));dockBackground.setStroke(dp(1),0xffdddddd);
        toolbar.setBackground(dockBackground);
        dockScroll.addView(toolbar, new FrameLayout.LayoutParams(-2, -2));
        dockBody=new LinearLayout(this);dockBody.setOrientation(LinearLayout.VERTICAL);
        dockBody.addView(dockScroll,new LinearLayout.LayoutParams(-2,-2));
        quickbar=new LinearLayout(this);quickbar.setOrientation(LinearLayout.HORIZONTAL);
        quickbar.setPadding(dp(4),dp(2),dp(4),dp(2));
        android.graphics.drawable.GradientDrawable quickBackground=new android.graphics.drawable.GradientDrawable();
        quickBackground.setColor(Color.WHITE);quickBackground.setCornerRadius(dp(10));quickBackground.setStroke(dp(1),0xffdddddd);
        quickbar.setBackground(quickBackground);
        LinearLayout.LayoutParams quickLayout=new LinearLayout.LayoutParams(-2,-2);quickLayout.topMargin=dp(4);
        quickScroll=new HorizontalScrollView(this);quickScroll.setHorizontalScrollBarEnabled(false);
        quickScroll.addView(quickbar,new FrameLayout.LayoutParams(-2,-2));
        dockBody.addView(quickScroll,quickLayout);
        guidance=new LinearLayout(this);guidance.setGravity(Gravity.CENTER_VERTICAL);
        android.graphics.drawable.GradientDrawable hintBackground=new android.graphics.drawable.GradientDrawable();
        hintBackground.setColor(Color.WHITE);hintBackground.setCornerRadius(dp(8));hintBackground.setStroke(dp(1),0xffdddddd);
        guidance.setBackground(hintBackground);guidance.setVisibility(View.GONE);
        dockBody.addView(guidance,new LinearLayout.LayoutParams(-2,-2));
        floatingDock=new FrameLayout(this);floatingDock.addView(dockBody,new FrameLayout.LayoutParams(-2,-2));
        FrameLayout.LayoutParams dock = new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.LEFT);
        root.addView(floatingDock, dock);
        floatingDock.setElevation(dp(5));
        View.OnLayoutChangeListener relayout = new View.OnLayoutChangeListener() {
            @Override public void onLayoutChange(View v,int l,int t,int r,int b,int ol,int ot,int oright,int ob) { placeDock(); }
        };
        root.addOnLayoutChangeListener(relayout);
        root.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,oright,ob)->{
            if(r-l!=oright-ol&&open)rebuildQuickbar();
        });
        floatingDock.addOnLayoutChangeListener(relayout);
        setContentView(root);
        immersive();
        rebuildDock();
        drawing.reload();
    }
    @Override public void onWindowFocusChanged(boolean focused) { super.onWindowFocusChanged(focused); if (focused) immersive(); else inputBindings.resetSignals(); }
    private final android.os.Handler saveHandler=new android.os.Handler(android.os.Looper.getMainLooper());
    private final java.util.concurrent.ExecutorService saveWorker=java.util.concurrent.Executors.newSingleThreadExecutor();
    private final java.util.concurrent.atomic.AtomicBoolean saveRunning=new java.util.concurrent.atomic.AtomicBoolean();
    private boolean saveScheduled=false;
    private final Runnable saveTask=this::runSave;
    private void runSave(){
        saveScheduled=false;
        if(!saveRunning.compareAndSet(false,true)){scheduleSave();return;}
        saveWorker.execute(()->{
            try{if(!nativeSave())saveHandler.post(()->message("Notebook save failed; retry on pause"));}
            finally{saveRunning.set(false);}
        });
    }
    private void scheduleSave(){
        if(!saveScheduled){saveScheduled=true;saveHandler.postDelayed(saveTask,150);}
    }
    private void cancelScheduledSave(){saveHandler.removeCallbacks(saveTask);saveScheduled=false;}
    @Override protected void onPause() {
        cancelScheduledSave();
        if (ready && !nativeSave()) message("Notebook save failed");
        super.onPause();
    }
    @Override protected void onDestroy(){
        cancelScheduledSave();saveWorker.shutdown();
        super.onDestroy();
    }
    /** Only this closed vector drawing vocabulary is understood by the host.
     * The icon's meaning and artwork belong to the contribution. */
    private static Path iconPath(String data){
        Path path=new Path();
        String[] tokens=data.trim().split("\\s+");int i=0;
        while(i<tokens.length){
            String op=tokens[i++];
            int n=op.equals("M")||op.equals("L")?2:op.equals("Q")?4:op.equals("C")?6:op.equals("Z")?0:-1;
            if(n<0||i+n>tokens.length)throw new IllegalArgumentException("Invalid icon");
            float[] p=new float[n];
            for(int j=0;j<n;j++){p[j]=Float.parseFloat(tokens[i++]);if(!Float.isFinite(p[j]))throw new IllegalArgumentException("Invalid icon point");}
            switch(op){
                case "M":path.moveTo(p[0],p[1]);break;
                case "L":path.lineTo(p[0],p[1]);break;
                case "Q":path.quadTo(p[0],p[1],p[2],p[3]);break;
                case "C":path.cubicTo(p[0],p[1],p[2],p[3],p[4],p[5]);break;
                case "Z":path.close();break;
            }
        }
        return path;
    }
    private Button addButton(String artwork, String description, Runnable action, boolean selected) {
        return addIcon(toolbar,artwork,description,action,selected,false,null,null);
    }
    private Button addIcon(LinearLayout parent,String artwork,String description,Runnable action,boolean selected,boolean variants,Integer swatch,String value) {
        Path parsed;
        try{parsed=artwork==null||artwork.isEmpty()||artwork.equals("null")?null:iconPath(artwork);}catch(RuntimeException e){parsed=null;}
        final Path glyph=parsed;
        final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        paint.setColor(selected?0xff24594c:0xff444a52);
        paint.setStyle(Paint.Style.STROKE);paint.setStrokeWidth(1.65f);paint.setStrokeCap(Paint.Cap.ROUND);paint.setStrokeJoin(Paint.Join.ROUND);
        Button button = new Button(this){
            @Override protected void onDraw(Canvas canvas){
                super.onDraw(canvas);
                if(swatch!=null){
                    Paint fill=new Paint(Paint.ANTI_ALIAS_FLAG);fill.setColor(swatch);canvas.drawCircle(getWidth()/2f,getHeight()/2f,dp(10),fill);
                    fill.setStyle(Paint.Style.STROKE);fill.setColor(0xff777777);fill.setStrokeWidth(dp(1));canvas.drawCircle(getWidth()/2f,getHeight()/2f,dp(10),fill);
                }else if(glyph!=null){
                    float size=dp(value==null?24:18);canvas.save();canvas.translate(value==null?(getWidth()-size)/2f:dp(7),(getHeight()-size)/2f);canvas.scale(size/24f,size/24f);canvas.drawPath(glyph,paint);canvas.restore();
                }
                if(value!=null){
                    Paint textPaint=new Paint(Paint.ANTI_ALIAS_FLAG);textPaint.setColor(0xff444a52);textPaint.setTextSize(dp(12));
                    canvas.drawText(value,dp(29),getHeight()/2f-(textPaint.ascent()+textPaint.descent())/2,textPaint);
                }
                if(variants){
                    Paint marker=new Paint(Paint.ANTI_ALIAS_FLAG);marker.setColor(0xff69736d);
                    Path triangle=new Path();triangle.moveTo(getWidth()-dp(11),getHeight()-dp(8));triangle.lineTo(getWidth()-dp(5),getHeight()-dp(8));triangle.lineTo(getWidth()-dp(5),getHeight()-dp(14));triangle.close();canvas.drawPath(triangle,marker);
                }
            }
        };
        button.setText(glyph==null&&swatch==null&&value==null?(description.isEmpty()?"?":description.substring(0,Math.min(2,description.length()))):"");
        button.setContentDescription(description);
        if(android.os.Build.VERSION.SDK_INT>=26)button.setTooltipText(description);
        button.setAllCaps(false);
        button.setTextSize(12);
        button.setMinWidth(dp(48));button.setMinimumWidth(dp(48));
        button.setPadding(0,0,0,0);
        android.graphics.drawable.GradientDrawable bg=new android.graphics.drawable.GradientDrawable();
        bg.setColor(selected?0xffc9e7da:0xfffafafa);bg.setCornerRadius(dp(8));
        button.setBackground(new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(0x22445950),bg,null));
        button.setOnClickListener(new View.OnClickListener() { @Override public void onClick(View v) { action.run(); } });
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(dp(value==null?48:78),dp(48));lp.setMargins(dp(2),0,dp(2),0);
        parent.addView(button,lp);
        return button;
    }
    private static float clamp(float n) { return Math.max(0f, Math.min(1f,n)); }
    private void placeDock() {
        if (root==null || floatingDock==null) return;
        float margin=dp(8);
        float availableX=Math.max(0,root.getWidth()-floatingDock.getWidth());
        float availableY=Math.max(0,root.getHeight()-floatingDock.getHeight());
        float insetX=Math.min(margin,availableX/2f),insetY=Math.min(margin,availableY/2f);
        floatingDock.setTranslationX(insetX+(availableX-2*insetX)*dockX);
        floatingDock.setTranslationY(insetY+(availableY-2*insetY)*dockY);
    }
    private void loadToolPreferences(SharedPreferences prefs){
        try{
            JSONObject remembered=new JSONObject(prefs.getString("lastVariants","{}"));
            java.util.Iterator<String> keys=remembered.keys();
            while(keys.hasNext()){String key=keys.next();lastVariant.put(key,remembered.getString(key));}
            JSONArray pinned=new JSONArray(prefs.getString("pinnedTools","[]"));
            for(int i=0;i<pinned.length();i++)pinnedTools.add(pinned.getString(i));
        }catch(JSONException e){android.util.Log.w("PhenixCanvas","Invalid tool preferences",e);}
    }
    private void savePreferences() {
        getPreferences(MODE_PRIVATE).edit().putStringSet("workspaces",new HashSet<>(enabled))
            .putString("activeTool",activeTool).putFloat("dockX",dockX).putFloat("dockY",dockY)
            .putBoolean("dockOpen",open).putString("lastVariants",new JSONObject(lastVariant).toString())
            .putString("pinnedTools",new JSONArray(pinnedTools).toString()).apply();
    }
    private void rememberToolParameters(String id,JSONObject values){
        getPreferences(MODE_PRIVATE).edit().putString("parameters:"+id,values.toString()).apply();
    }
    private void restoreToolParameters(){
        SharedPreferences prefs=getPreferences(MODE_PRIVATE);
        for(int i=0;i<tools.length();i++){
            JSONObject tool=tools.optJSONObject(i);if(tool==null)continue;
            String id=tool.optString("id"),raw=prefs.getString("parameters:"+id,null);
            if(raw==null)continue;
            try{
                JSONObject stored=new JSONObject(raw),defaults=toolValues(id);
                java.util.Iterator<String> keys=defaults.keys();
                JSONObject compatible=new JSONObject();
                while(keys.hasNext()){
                    String key=keys.next();if(stored.has(key))compatible.put(key,stored.get(key));
                }
                // Validation remains the responsibility of the plugin. A changed
                // parameter schema must not prevent the application from opening.
                if(!nativeAction(id,new JSONObject().put("settings",compatible).toString()))
                    android.util.Log.w("PhenixCanvas","Ignoring incompatible saved settings: "+id);
            }catch(Exception e){android.util.Log.w("PhenixCanvas","Unable to restore "+id,e);}
        }
    }
    private void resetShortcuts(){
        pinnedTools.clear();enabled.clear();
        if(defaultShortcuts!=null)for(int i=0;i<defaultShortcuts.length();i++)pinnedTools.add(defaultShortcuts.optString(i));
    }
    private String temporaryTool;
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
        ids.addAll(pinnedTools);
        if(temporaryTool!=null)ids.add(temporaryTool);
        List<JSONObject> result=new ArrayList<>();
        for(String id:ids) for(int i=0;i<tools.length();i++) {
            JSONObject t=tools.optJSONObject(i);
            if(t!=null && id.equals(t.optString("id"))) { result.add(t); break; }
        }
        return result;
    }
    private JSONObject registeredTool(String id){
        if(id==null||tools==null)return null;
        for(int i=0;i<tools.length();i++){
            JSONObject t=tools.optJSONObject(i);
            if(t!=null&&id.equals(t.optString("id")))return t;
        }
        return null;
    }
    private boolean gestureTarget(String id){JSONObject t=registeredTool(id);return t!=null&&t.optBoolean("gesture");}
    private boolean actionTarget(String id){JSONObject t=registeredTool(id);return t!=null&&t.optJSONArray("file_input")==null;}
    private final InputBindings.Sink bindingSink=new InputBindings.Sink(){
        public String activeTool(){return MainActivity.this.activeTool;}
        public void select(String id){
            if(!gestureTarget(id))return;
            MainActivity.this.activeTool=id;
            JSONObject t=registeredTool(id),group=t.optJSONObject("group");
            if(group!=null)lastVariant.put("group:"+group.optString("id"),id);
            savePreferences();rebuildDock();drawing.reload();
        }
        public void action(String id,String input){
            if(nativeAction(id,input))changed();else message("Bound action unavailable");
        }
    };
    private void loadInputBindings(JSONArray defaults){
        java.util.Map<String,JSONObject> bySource=new java.util.HashMap<>();
        if(defaults!=null)for(int i=0;i<defaults.length();i++){
            JSONObject b=defaults.optJSONObject(i);if(b!=null)bySource.put(b.optString("source"),b);
        }
        try{
            JSONArray saved=new JSONArray(getPreferences(MODE_PRIVATE).getString("inputBindings","[]"));
            for(int i=0;i<saved.length();i++){
                JSONObject b=saved.optJSONObject(i);if(b!=null)bySource.put(b.optString("source"),b);
            }
        }catch(JSONException e){android.util.Log.w("PhenixCanvas","Invalid input bindings",e);}
        for(String source:INPUT_SOURCES){
            JSONObject b=bySource.get(source);if(b==null)continue;
            try{
                InputBindings.Mode mode=InputBindings.Mode.valueOf(b.getString("mode").toUpperCase(java.util.Locale.ROOT));
                inputBindings.set(source,new InputBindings.Binding(mode,b.optString("target",null),b.optString("input",null)));
            }catch(Exception e){android.util.Log.w("PhenixCanvas","Invalid binding "+source,e);}
        }
    }
    private void saveInputBinding(String source,InputBindings.Binding binding){
        inputBindings.set(source,binding);
        try{
            JSONArray saved=new JSONArray();
            for(String key:INPUT_SOURCES){
                InputBindings.Binding b=inputBindings.get(key);
                saved.put(new JSONObject().put("source",key).put("mode",b.mode.name().toLowerCase(java.util.Locale.ROOT)).put("target",b.target).put("input",b.input));
            }
            getPreferences(MODE_PRIVATE).edit().putString("inputBindings",saved.toString()).apply();
        }catch(JSONException e){message("Unable to save input binding");}
    }
    private String describeBinding(InputBindings.Binding binding){
        if(binding.mode==InputBindings.Mode.DISABLED)return "Unassigned";
        JSONObject t=registeredTool(binding.target);
        return (binding.mode==InputBindings.Mode.HOLD?"Hold":binding.mode==InputBindings.Mode.TOGGLE?"Toggle":"Action")+" · "+(t==null?"Unavailable tool":t.optString("label"));
    }
    private void inputSettings(){
        drawing.cancelGesture();inputBindings.resetSignals();
        String[] labels=new String[INPUT_SOURCES.length];
        for(int i=0;i<labels.length;i++)labels[i]=INPUT_LABELS[i]+" — "+describeBinding(inputBindings.get(INPUT_SOURCES[i]));
        new AlertDialog.Builder(this).setTitle("Pen input bindings").setItems(labels,(d,i)->configureBinding(INPUT_SOURCES[i],INPUT_LABELS[i])).setNegativeButton("Close",null).show();
    }
    private void configureBinding(String source,String label){
        String[] labels={"Unassigned","Temporary tool (hold)","Toggle tool","Run plugin action"};
        InputBindings.Mode[] modes=InputBindings.Mode.values();
        new AlertDialog.Builder(this).setTitle(label).setItems(labels,(d,i)->{
            InputBindings.Mode mode=modes[i];
            if(mode==InputBindings.Mode.DISABLED){saveInputBinding(source,new InputBindings.Binding(mode,null,null));inputSettings();}
            else chooseBindingTarget(source,mode);
        }).setNegativeButton("Cancel",null).show();
    }
    private void chooseBindingTarget(String source,InputBindings.Mode mode){
        List<JSONObject> candidates=new ArrayList<>();
        List<String> labels=new ArrayList<>();
        for(int i=0;i<tools.length();i++){
            JSONObject t=tools.optJSONObject(i);if(t==null)continue;
            String id=t.optString("id");
            if(mode==InputBindings.Mode.ACTION?!actionTarget(id):!gestureTarget(id))continue;
            candidates.add(t);labels.add(t.optString("label"));
        }
        new AlertDialog.Builder(this).setTitle("Choose contributed tool").setItems(labels.toArray(new String[0]),(d,i)->{
            String id=candidates.get(i).optString("id");
            if(mode==InputBindings.Mode.ACTION)chooseBindingAction(source,id);
            else{saveInputBinding(source,new InputBindings.Binding(mode,id,null));inputSettings();}
        }).setNegativeButton("Cancel",null).show();
    }
    private void chooseBindingAction(String source,String id){
        List<String> labels=new ArrayList<>(),inputs=new ArrayList<>();
        JSONObject tool=registeredTool(id);
        if(tool!=null&&!tool.optBoolean("gesture")&&!tool.optBoolean("menu")){labels.add("Run tool");inputs.add("null");}
        try{
            JSONObject menu=new JSONObject(nativeMenu(id));
            JSONArray choices=menu.optJSONArray("choices");
            if(choices!=null)for(int i=0;i<choices.length();i++){
                JSONObject choice=choices.getJSONObject(i);Object input=choice.get("input");
                // Settings are ordinary actions too; payload is retained unchanged.
                labels.add(choice.getString("label"));inputs.add(input.toString());
            }
        }catch(Exception ignored){}
        labels.add("Custom JSON command");
        new AlertDialog.Builder(this).setTitle("Choose plugin action").setItems(labels.toArray(new String[0]),(d,i)->{
            if(i<inputs.size()){
                saveInputBinding(source,new InputBindings.Binding(InputBindings.Mode.ACTION,id,inputs.get(i)));inputSettings();
            }else{
                android.widget.EditText field=new android.widget.EditText(this);field.setText("null");
                AlertDialog dialog=new AlertDialog.Builder(this).setTitle("Plugin command payload").setView(field).setNegativeButton("Cancel",null).setPositiveButton("Save",null).create();
                dialog.setOnShowListener(v->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(b->{
                    String json=field.getText().toString().trim();
                    try{
                        org.json.JSONTokener parser=new org.json.JSONTokener(json);parser.nextValue();if(parser.nextClean()!=0)throw new JSONException("Trailing input");
                        saveInputBinding(source,new InputBindings.Binding(InputBindings.Mode.ACTION,id,json));dialog.dismiss();inputSettings();
                    }catch(JSONException e){field.setError("Enter a JSON value");}
                }));dialog.show();
            }
        }).setNegativeButton("Cancel",null).show();
    }
    private void ensureVisibleTool() {
        if(gestureTarget(activeTool))return;
        List<JSONObject> visible=visibleTools();
        activeTool=null;
        for(JSONObject t:visible) if(t.optBoolean("gesture")) { activeTool=t.optString("id"); break; }
        if(activeTool==null)for(int i=0;i<tools.length();i++){JSONObject t=tools.optJSONObject(i);if(t!=null&&t.optBoolean("gesture")){activeTool=t.optString("id");break;}}
    }
    /** Every registered tool is discoverable, regardless of shortcut packs. */
    private void showToolLibrary(){
        drawing.cancelGesture();
        LinearLayout body=popoverBody();
        android.widget.EditText search=new android.widget.EditText(this);
        search.setSingleLine(true);search.setHint("Search all tools");body.addView(search,new LinearLayout.LayoutParams(-1,dp(48)));
        LinearLayout list=new LinearLayout(this);list.setOrientation(LinearLayout.VERTICAL);
        android.widget.ScrollView scroll=new android.widget.ScrollView(this);scroll.addView(list);
        body.addView(scroll,new LinearLayout.LayoutParams(-1,Math.min(dp(400),root.getHeight()/2)));
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle("Tool library").setView(body).setPositiveButton("Done",null)
            .setNeutralButton("Shortcut packs",(d,w)->chooseModes()).setNegativeButton("Reset shortcuts",(d,w)->{
                new AlertDialog.Builder(this).setMessage("Restore the small default toolbar?").setNegativeButton("Cancel",null).setPositiveButton("Reset",(a,b)->{resetShortcuts();savePreferences();rebuildDock();}).show();
            }).create();
        Runnable refresh=()->{
            list.removeAllViews();
            String q=search.getText().toString().trim().toLowerCase(java.util.Locale.ROOT);
            List<JSONObject> all=new ArrayList<>();
            for(int i=0;i<tools.length();i++){JSONObject t=tools.optJSONObject(i);if(t!=null)all.add(t);}
            all.sort(java.util.Comparator.comparing((JSONObject t)->!pinnedTools.contains(t.optString("id"))).thenComparing(t->t.optString("label")));
            for(JSONObject t:all){
                String id=t.optString("id"),label=t.optString("label");
                JSONObject group=t.optJSONObject("group");
                String category=group==null?"":group.optString("label");
                String key=group==null?"tool:"+id:"group:"+group.optString("id");
                if(!(label+" "+category+" "+id).toLowerCase(java.util.Locale.ROOT).contains(q))continue;
                LinearLayout row=new LinearLayout(this);row.setGravity(Gravity.CENTER_VERTICAL);
                Runnable use=()->{dialog.dismiss();activateTool(t,key);};
                addIcon(row,t.optString("icon",null),label,use,id.equals(activeTool),false,null,null);
                android.widget.TextView name=new android.widget.TextView(this);name.setText(label+(category.isEmpty()?"":" · "+category));name.setTextColor(0xff30353d);name.setGravity(Gravity.CENTER_VERTICAL);name.setPadding(dp(6),0,dp(6),0);
                row.addView(name,new LinearLayout.LayoutParams(0,dp(48),1));name.setOnClickListener(v->use.run());
                Button pin=new Button(this);pin.setAllCaps(false);pin.setText(pinnedTools.contains(id)?"Pinned":"Pin");pin.setOnClickListener(v->{togglePinned(id);pin.setText(pinnedTools.contains(id)?"Pinned":"Pin");});
                row.addView(pin,new LinearLayout.LayoutParams(dp(80),dp(48)));list.addView(row);
            }
            if(list.getChildCount()==0)popLabel(list,"No matching tools");
        };
        search.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence s,int a,int c,int f){}
            public void onTextChanged(CharSequence s,int a,int b,int c){refresh.run();}
            public void afterTextChanged(android.text.Editable e){}
        });
        refresh.run();dialog.show();dialog.getWindow().setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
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
        new AlertDialog.Builder(this).setTitle("Shortcut packs")
            .setMultiChoiceItems(names,selected,new DialogInterface.OnMultiChoiceClickListener() {
                @Override public void onClick(DialogInterface d,int which,boolean checked) { selected[which]=checked; }
            })
            .setNegativeButton("Cancel",null)
            .setPositiveButton("Apply",new DialogInterface.OnClickListener() {
                @Override public void onClick(DialogInterface d,int which) {
                    drawing.cancelGesture(); temporaryTool=null;enabled.clear();
                    for(int i=0;i<count;i++) if(selected[i]) enabled.add(ids[i]);
                    ensureVisibleTool(); savePreferences(); rebuildDock(); drawing.reload();
                }
            }).show();
    }
    private void rebuildDock() {
        toolbar.removeAllViews();toolAnchors.clear();settingsAnchor=null;
        addButton(open ? "M 5 12 L 19 12" : "M 5 12 L 19 12 M 12 5 L 12 19", open ? "Collapse tools" : "Expand tools", new Runnable() { @Override public void run() { open = !open; savePreferences(); rebuildDock(); } }, false);
        if (!open){quickScroll.setVisibility(View.GONE);guidance.setVisibility(View.GONE);return;}
        Button grip=addButton("M 8 5 L 8 6 M 16 5 L 16 6 M 8 11 L 8 12 M 16 11 L 16 12 M 8 17 L 8 18 M 16 17 L 16 18","Move dock",new Runnable() { @Override public void run() {} },false);
        grip.setOnTouchListener(new View.OnTouchListener() {
            private float startX,startY,baseX,baseY;
            @Override public boolean onTouch(View v, MotionEvent event) {
                switch(event.getActionMasked()) {
                    case MotionEvent.ACTION_DOWN:
                        v.getParent().requestDisallowInterceptTouchEvent(true);
                        startX=event.getRawX(); startY=event.getRawY();
                        baseX=floatingDock.getTranslationX(); baseY=floatingDock.getTranslationY(); return true;
                    case MotionEvent.ACTION_MOVE:
                        float margin=dp(8);
                        float w=Math.max(1,root.getWidth()-floatingDock.getWidth()-2*margin);
                        float h=Math.max(1,root.getHeight()-floatingDock.getHeight()-2*margin);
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
        addButton("M 2 6 L 9 6 L 12 9 L 22 9 L 22 20 L 2 20 Z M 2 6 L 2 4 L 9 4 L 12 7 L 20 7 L 20 9","Notebooks and export",new Runnable(){ @Override public void run(){ fileMenu(); } },false);
        Button library=addIcon(toolbar,"M 3 3 L 10 3 L 10 10 L 3 10 Z M 14 3 L 21 3 L 21 10 L 14 10 Z M 3 14 L 10 14 L 10 21 L 3 21 Z M 14 14 L 21 14 L 21 21 L 14 21 Z","All tools",()->showToolLibrary(),false,false,null,"Tools");
        library.setLayoutParams(new LinearLayout.LayoutParams(dp(84),dp(48)));
        List<JSONObject> visible=visibleTools();
        // A binding may select a registered tool outside enabled workspaces.
        // Keep its active slot visible without changing the workspace or pins.
        if(gestureTarget(activeTool)&&visible.stream().noneMatch(t->activeTool.equals(t.optString("id"))))visible.add(registeredTool(activeTool));
        // Pinned tools remain one-tap shortcuts, independent of workspace.
        for(String id:pinnedTools)for(JSONObject t:visible){
            if(!id.equals(t.optString("id")))continue;
            JSONObject group=t.optJSONObject("group");String key=group==null?"tool:"+id:"group:"+group.optString("id");
            Button button=addIcon(toolbar,t.optString("icon",null),t.optString("label"),()->activateTool(t,key),id.equals(activeTool),false,null,null);
            toolAnchors.put(id,button);
            button.setOnLongClickListener(v->{showToolOptions(v,t,key);return true;});
            break;
        }
        java.util.Map<String,List<JSONObject>> groups=new java.util.LinkedHashMap<>();
        for(JSONObject tool:visible){
            if(pinnedTools.contains(tool.optString("id")))continue;
            JSONObject group=tool.optJSONObject("group");
            String key=group==null?"tool:"+tool.optString("id"):"group:"+group.optString("id");
            groups.computeIfAbsent(key,k->new ArrayList<>()).add(tool);
        }
        for(java.util.Map.Entry<String,List<JSONObject>> entry:groups.entrySet()){
            final String key=entry.getKey();final List<JSONObject> variants=entry.getValue();
            JSONObject chosen=variants.get(0);
            for(JSONObject t:variants){if(t.optString("id").equals(lastVariant.get(key)))chosen=t;}
            for(JSONObject t:variants){if(t.optString("id").equals(activeTool))chosen=t;}
            final JSONObject tool=chosen;
            Button button=addIcon(toolbar,tool.optString("icon",null),tool.optString("label"),
                ()->activateTool(tool,key),tool.optString("id").equals(activeTool),variants.size()>1,null,null);
            for(JSONObject t:variants)toolAnchors.put(t.optString("id"),button);
            if(variants.size()>1){
                Button arrow=addIcon(toolbar,"M 6 9 L 12 15 L 18 9","Choose "+tool.optJSONObject("group").optString("label","tool"),()->{},false,false,null,null);
                LinearLayout.LayoutParams layout=new LinearLayout.LayoutParams(dp(40),dp(48));layout.setMargins(0,0,dp(2),0);arrow.setLayoutParams(layout);
                arrow.setOnClickListener(v->showVariants(v,key,variants));
                button.setOnLongClickListener(v->{showToolOptions(v,tool,key);return true;});
            }else button.setOnLongClickListener(v->{showToolOptions(v,tool,key);return true;});
        }
        addButton("M 9 5 L 3 11 L 9 17 M 3 11 L 14 11 C 19 11 21 14 21 19", "Undo", new Runnable() { @Override public void run() { drawing.cancelGesture(); performUndo(); } }, false);
        addButton("M 15 5 L 21 11 L 15 17 M 21 11 L 10 11 C 5 11 3 14 3 19", "Redo", new Runnable() { @Override public void run() { drawing.cancelGesture(); if (nativeRedo()) changed(); } }, false);
        rebuildQuickbar();rebuildGuidance();
    }
    private void rebuildGuidance(){
        if(guidance==null)return;guidance.removeAllViews();guidance.setVisibility(View.GONE);
        if(!open||interactionStatus==null)return;
        android.widget.TextView hint=new android.widget.TextView(this);hint.setText(interactionStatus.optString("hint"));
        hint.setTextColor(0xff444a52);hint.setTextSize(12);hint.setPadding(dp(10),0,dp(8),0);hint.setGravity(Gravity.CENTER_VERTICAL);
        guidance.addView(hint,new LinearLayout.LayoutParams(-2,dp(34)));
        if(interactionStatus.optJSONObject("confirm")!=null){
            Button confirm=addIcon(guidance,"M 4 12 L 10 18 L 20 6","Confirm draft",()->{JSONObject status=interactionStatus;if(status!=null&&status.optJSONObject("confirm")!=null&&nativeAction(activeTool,status.optJSONObject("confirm").toString()))changed();},false,false,null,null);
            confirm.setLayoutParams(new LinearLayout.LayoutParams(dp(44),dp(44)));
        }
        if(interactionStatus.optBoolean("pending")){
            Button cancel=addIcon(guidance,"M 6 6 L 18 18 M 18 6 L 6 18","Cancel construction",()->{
                JSONObject status=interactionStatus;if(status!=null&&status.optJSONObject("cancel")!=null&&nativeAction(activeTool,status.optJSONObject("cancel").toString()))drawing.reload();
            },false,false,null,null);
            cancel.setLayoutParams(new LinearLayout.LayoutParams(dp(44),dp(44)));
        }
        guidance.setVisibility(View.VISIBLE);
    }
    private void performUndo(){
        if(interactionStatus!=null&&interactionStatus.optJSONObject("back")!=null){
            if(nativeAction(activeTool,interactionStatus.optJSONObject("back").toString()))drawing.reload();
        }else if(nativeUndo())changed();
    }
    private void activateTool(JSONObject t,String group){
        String id=t.optString("id");drawing.cancelGesture();
        if(t.optBoolean("gesture")){
            if(id.equals(activeTool)&&t.optBoolean("menu")){showToolMenu(id);return;}
            activeTool=id;temporaryTool=null;lastVariant.put(group,id);savePreferences();rebuildDock();drawing.reload();
        }else if(t.optJSONArray("file_input")!=null)pickMedia(id,t.optJSONArray("file_input"));
        else if(t.optBoolean("menu"))showToolMenu(id);
        else if(nativeAction(id,"null"))changed();else message("Action failed");
    }
    private void togglePinned(String id){
        if(!pinnedTools.remove(id))pinnedTools.add(id);
        ensureVisibleTool();savePreferences();rebuildDock();
    }
    private void showToolOptions(View anchor,JSONObject tool,String group){
        String id=tool.optString("id");
        try{
            JSONObject menu=new JSONObject(nativeMenu(id));
            if(menu.optJSONObject("panel")!=null){showToolEditor(anchor,tool,group);return;}
        }catch(Exception ignored){}
        LinearLayout body=popoverBody();
        popLabel(body,tool.optString("label"));
        popAction(body,pinnedTools.contains(id)?"Unpin shortcut":"Pin shortcut",()->{closePopover(body);togglePinned(id);});
        if(tool.optBoolean("menu"))popAction(body,"Settings",()->{closePopover(body);showToolMenu(id);});
        JSONObject info=tool.optJSONObject("group");
        if(info!=null){
            List<JSONObject> related=new ArrayList<>();
            for(int i=0;i<tools.length();i++){
                JSONObject t=tools.optJSONObject(i),g=t==null?null:t.optJSONObject("group");
                if(g!=null&&info.optString("id").equals(g.optString("id")))related.add(t);
            }
            if(related.size()>1)popAction(body,"Choose "+info.optString("label"),()->{closePopover(body);showVariants(anchor,group,related);});
        }
        showAnchored(anchor,body,230);
    }
    private void showVariants(View anchor,String group,List<JSONObject> variants){
        LinearLayout body=popoverBody();
        JSONObject info=variants.get(0).optJSONObject("group");
        if(info!=null)popLabel(body,info.optString("label"));
        for(JSONObject t:variants){
            LinearLayout row=new LinearLayout(this);row.setGravity(Gravity.CENTER_VERTICAL);
            String id=t.optString("id");
            Runnable select=()->{closePopover(body);activateTool(t,group);};
            addIcon(row,t.optString("icon",null),t.optString("label"),select,id.equals(activeTool),false,null,null);
            android.widget.TextView name=new android.widget.TextView(this);name.setText(t.optString("label"));name.setGravity(Gravity.CENTER_VERTICAL);name.setPadding(dp(8),0,dp(8),0);
            row.addView(name,new LinearLayout.LayoutParams(0,dp(48),1));name.setOnClickListener(v->select.run());
            addIcon(row,"M 8 3 L 16 3 L 15 9 L 19 13 L 19 15 L 5 15 L 5 13 L 9 9 Z M 12 15 L 12 22","Pin "+t.optString("label"),()->{closePopover(body);togglePinned(id);},false,false,null,null);
            body.addView(row);
        }
        showAnchored(anchor,body,280);
    }
    private void loadPalettes(SharedPreferences prefs){
        palettes.clear();
        try{
            JSONArray saved=new JSONArray(prefs.getString("palettes","[]"));
            for(int i=0;i<saved.length();i++){
                JSONObject p=saved.getJSONObject(i);ArrayList<Integer> colors=new ArrayList<>();JSONArray entries=p.getJSONArray("colors");
                for(int j=0;j<entries.length()&&j<64;j++)colors.add(Color.parseColor(entries.getString(j)));
                palettes.put(p.getString("name"),colors);
            }
        }catch(Exception e){palettes.clear();}
        if(palettes.isEmpty()){
            palettes.put("Everyday",new ArrayList<>(java.util.Arrays.asList(0xff192028,0xff27486c,0xffb92d2d,0xff246b5d,0xff704196,0xfff4cf2d)));
            palettes.put("Graphite",new ArrayList<>(java.util.Arrays.asList(0xff191919,0xff434343,0xff707070,0xffaaaaaa,0xffd7d7d7,0xffffffff)));
            palettes.put("Pastels",new ArrayList<>(java.util.Arrays.asList(0xffe6a6a6,0xffedc292,0xffeadf9a,0xffa9cbb5,0xff9abbdc,0xffc3afdf)));
        }
        activePalette=prefs.getString("activePalette","Everyday");
        if(!palettes.containsKey(activePalette))activePalette=palettes.keySet().iterator().next();
    }
    private static String hex(int color){return String.format(java.util.Locale.ROOT,"#%06X",color&0xffffff);}
    private void savePalettes(){
        try{
            JSONArray all=new JSONArray();
            for(java.util.Map.Entry<String,ArrayList<Integer>> p:palettes.entrySet()){
                JSONArray colors=new JSONArray();for(int color:p.getValue())colors.put(hex(color));
                all.put(new JSONObject().put("name",p.getKey()).put("colors",colors));
            }
            getPreferences(MODE_PRIVATE).edit().putString("palettes",all.toString()).putString("activePalette",activePalette).apply();
        }catch(JSONException e){message("Unable to save palette");}
    }
    private JSONObject toolValues(String id)throws JSONException{
        return new JSONObject(nativeMenu(id)).getJSONObject("panel").getJSONObject("values");
    }
    private boolean setParameter(String id,String key,Object value){
        try{
            JSONObject values=toolValues(id);values.put(key,value);
            if(!nativeAction(id,new JSONObject().put("settings",values).toString())){message("Invalid settings");return false;}
            rememberToolParameters(id,values);return true;
        }catch(Exception e){message("Unable to update parameter");return false;}
    }
    private boolean setToolColor(String id,String key,int rgb){
        return setParameter(id,key,new JSONArray().put(Color.red(rgb)).put(Color.green(rgb)).put(Color.blue(rgb)));
    }
    private String numberText(double value){
        return new java.text.DecimalFormat("0.##",java.text.DecimalFormatSymbols.getInstance(java.util.Locale.ROOT)).format(value);
    }
    private void showAnchored(View anchor,LinearLayout body,int maxWidth){
        android.widget.ScrollView scroll=new android.widget.ScrollView(this);scroll.addView(body);
        int[] dockPos=new int[2];floatingDock.getLocationOnScreen(dockPos);
        int[] rootPos=new int[2];root.getLocationOnScreen(rootPos);
        int above=dockPos[1]-rootPos[1]-dp(8);
        int below=rootPos[1]+root.getHeight()-dockPos[1]-floatingDock.getHeight()-dp(8);
        boolean preferAbove=above>=below;
        int maxHeight=Math.max(dp(100),Math.min(Math.max(above,below),dp(380)));
        int width=Math.min(root.getWidth()-dp(16),dp(maxWidth));
        width=Math.max(dp(120),width);
        body.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.UNSPECIFIED);
        int height=Math.min(maxHeight,body.getMeasuredHeight()+dp(4));
        android.widget.PopupWindow popup=new android.widget.PopupWindow(scroll,width,height,true);
        android.graphics.drawable.GradientDrawable surface=new android.graphics.drawable.GradientDrawable();
        surface.setColor(Color.WHITE);surface.setCornerRadius(dp(12));surface.setStroke(dp(1),0xffdddddd);
        popup.setBackgroundDrawable(surface);
        popup.setElevation(dp(8));popup.setOutsideTouchable(true);popup.setInputMethodMode(android.widget.PopupWindow.INPUT_METHOD_NEEDED);
        int[] pos=new int[2];anchor.getLocationOnScreen(pos);
        int y=preferAbove?dockPos[1]-height-dp(6):dockPos[1]+floatingDock.getHeight()+dp(6);
        popup.showAtLocation(root,Gravity.TOP|Gravity.LEFT,
            Math.max(rootPos[0],Math.min(pos[0],rootPos[0]+root.getWidth()-width)),
            Math.max(rootPos[1],Math.min(y,rootPos[1]+root.getHeight()-height)));
        body.setTag(popup);
    }
    private void closePopover(LinearLayout body){if(body.getTag() instanceof android.widget.PopupWindow)((android.widget.PopupWindow)body.getTag()).dismiss();}
    private LinearLayout popoverBody(){
        LinearLayout body=new LinearLayout(this);body.setOrientation(LinearLayout.VERTICAL);body.setPadding(dp(10),dp(6),dp(10),dp(6));return body;
    }
    private Button popAction(LinearLayout body,String label,Runnable action){
        Button button=new Button(this);button.setAllCaps(false);button.setText(label);button.setOnClickListener(v->action.run());body.addView(button,new LinearLayout.LayoutParams(-1,dp(44)));return button;
    }
    private android.widget.TextView popLabel(LinearLayout body,String label){
        android.widget.TextView t=new android.widget.TextView(this);t.setText(label);t.setTextColor(0xff444a52);t.setPadding(dp(4),dp(4),dp(4),dp(4));body.addView(t);return t;
    }
    private void palettePicker(View anchor){
        LinearLayout body=popoverBody();popLabel(body,"Shared palettes");
        for(String name:new ArrayList<>(palettes.keySet())){
            popAction(body,(name.equals(activePalette)?"✓  ":"")+name,()->{
                activePalette=name;savePalettes();closePopover(body);rebuildQuickbar();
            });
        }
        popAction(body,"New palette",()->{closePopover(body);paletteName(null);});
        popAction(body,"Rename palette",()->{closePopover(body);paletteName(activePalette);});
        if(palettes.size()>1)popAction(body,"Delete palette",()->{
            closePopover(body);
            new AlertDialog.Builder(this).setTitle("Delete "+activePalette+"?").setNegativeButton("Cancel",null).setPositiveButton("Delete",(d,i)->{
                palettes.remove(activePalette);activePalette=palettes.keySet().iterator().next();savePalettes();rebuildQuickbar();
            }).show();
        });
        showAnchored(anchor,body,220);
    }
    private void paletteName(String old){
        android.widget.EditText name=new android.widget.EditText(this);name.setSingleLine(true);if(old!=null)name.setText(old);
        AlertDialog d=new AlertDialog.Builder(this).setTitle(old==null?"New palette":"Rename palette").setView(name).setNegativeButton("Cancel",null).setPositiveButton("Save",null).create();
        d.setOnShowListener(v->d.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(button->{
            String value=name.getText().toString().trim();
            if(value.isEmpty()||value.length()>40||(palettes.containsKey(value)&&!value.equals(old))){name.setError("Choose a unique name (1–40 characters)");return;}
            if(old==null&&palettes.size()>=32){name.setError("Palette limit reached");return;}
            ArrayList<Integer> entries=old==null?new ArrayList<>():palettes.remove(old);
            palettes.put(value,entries);activePalette=value;savePalettes();d.dismiss();rebuildQuickbar();
        }));d.show();
    }
    private void addPaletteColor(int rgb){
        ArrayList<Integer> colors=palettes.get(activePalette);
        if(colors.contains(rgb))return;
        if(colors.size()>=64){message("Palette is full");return;}
        colors.add(rgb);savePalettes();
    }
    private void swatchMenu(View anchor,String id,String key,int index){
        ArrayList<Integer> colors=palettes.get(activePalette);
        if(index<0||index>=colors.size())return;
        int current=colors.get(index);
        LinearLayout body=popoverBody();popLabel(body,hex(current));
        popAction(body,"Edit color",()->{closePopover(body);colorPicker(anchor,id,key,current,index);});
        if(index>0)popAction(body,"Move left",()->{
            java.util.Collections.swap(colors,index,index-1);savePalettes();closePopover(body);rebuildQuickbar();
        });
        if(index+1<colors.size())popAction(body,"Move right",()->{
            java.util.Collections.swap(colors,index,index+1);savePalettes();closePopover(body);rebuildQuickbar();
        });
        popAction(body,"Remove swatch",()->{colors.remove(index);savePalettes();closePopover(body);rebuildQuickbar();});
        showAnchored(anchor,body,180);
    }
    /** Hue and saturation are direct manipulation; brightness and HEX are
     * separate controls. No bitmap assets or brush-specific UI are needed. */
    private final class ColorWheel extends View{
        private final Paint wheelPaint=new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint cursorPaint=new Paint(Paint.ANTI_ALIAS_FLAG);
        private final float[] hsv;
        private final Runnable onChange;
        private float cx,cy,radius;
        private android.graphics.Shader hue,saturation;
        ColorWheel(float[] hsv,Runnable onChange){
            super(MainActivity.this);this.hsv=hsv;this.onChange=onChange;setContentDescription("Hue and saturation color wheel");
        }
        @Override protected void onSizeChanged(int w,int h,int oldW,int oldH){
            cx=w/2f;cy=h/2f;radius=Math.max(1,Math.min(w,h)/2f-dp(10));
            hue=new android.graphics.SweepGradient(cx,cy,new int[]{Color.RED,Color.YELLOW,Color.GREEN,Color.CYAN,Color.BLUE,Color.MAGENTA,Color.RED},null);
            saturation=new android.graphics.RadialGradient(cx,cy,radius,Color.WHITE,0x00ffffff,android.graphics.Shader.TileMode.CLAMP);
        }
        @Override protected void onDraw(Canvas canvas){
            super.onDraw(canvas);if(hue==null)return;
            wheelPaint.setShader(hue);wheelPaint.setColor(Color.WHITE);canvas.drawCircle(cx,cy,radius,wheelPaint);
            wheelPaint.setShader(saturation);canvas.drawCircle(cx,cy,radius,wheelPaint);
            wheelPaint.setShader(null);wheelPaint.setColor(Color.argb(Math.round(255*(1-hsv[2])),0,0,0));canvas.drawCircle(cx,cy,radius,wheelPaint);
            double angle=Math.toRadians(hsv[0]);float x=cx+(float)Math.cos(angle)*radius*hsv[1],y=cy+(float)Math.sin(angle)*radius*hsv[1];
            cursorPaint.setStyle(Paint.Style.STROKE);cursorPaint.setStrokeWidth(dp(3));cursorPaint.setColor(Color.BLACK);canvas.drawCircle(x,y,dp(6),cursorPaint);
            cursorPaint.setStrokeWidth(dp(1.5f));cursorPaint.setColor(Color.WHITE);canvas.drawCircle(x,y,dp(6),cursorPaint);
        }
        @Override public boolean onTouchEvent(MotionEvent event){
            int action=event.getActionMasked();
            if(action==MotionEvent.ACTION_DOWN||action==MotionEvent.ACTION_MOVE||action==MotionEvent.ACTION_UP){
                getParent().requestDisallowInterceptTouchEvent(action!=MotionEvent.ACTION_UP);
                float x=event.getX()-cx,y=event.getY()-cy;
                hsv[0]=(float)((Math.toDegrees(Math.atan2(y,x))+360)%360);
                hsv[1]=Math.min(1f,(float)Math.hypot(x,y)/radius);
                onChange.run();invalidate();if(action==MotionEvent.ACTION_UP)performClick();return true;
            }
            if(action==MotionEvent.ACTION_CANCEL){getParent().requestDisallowInterceptTouchEvent(false);return true;}
            return true;
        }
        @Override public boolean performClick(){super.performClick();return true;}
    }
    private void colorPicker(View anchor,String id,String key,int current,Integer replaceIndex){
        drawing.cancelGesture();
        LinearLayout body=popoverBody();
        final float[] hsv=new float[3];Color.colorToHSV(current,hsv);
        LinearLayout header=new LinearLayout(this);header.setGravity(Gravity.CENTER_VERTICAL);body.addView(header);
        View preview=new View(this);preview.setBackgroundColor(current);header.addView(preview,new LinearLayout.LayoutParams(dp(44),dp(44)));
        android.widget.EditText field=new android.widget.EditText(this);field.setSingleLine(true);field.setText(hex(current));field.setContentDescription("Hex color");header.addView(field,new LinearLayout.LayoutParams(0,dp(44),1));
        final boolean[] updating={false};
        Runnable update=()->{
            if(updating[0])return;
            int rgb=Color.HSVToColor(hsv);preview.setBackgroundColor(rgb);
            updating[0]=true;field.setText(hex(rgb));updating[0]=false;
        };
        ColorWheel wheel=new ColorWheel(hsv,update);
        LinearLayout.LayoutParams wheelSize=new LinearLayout.LayoutParams(dp(184),dp(184));wheelSize.gravity=Gravity.CENTER_HORIZONTAL;body.addView(wheel,wheelSize);
        LinearLayout brightness=new LinearLayout(this);brightness.setGravity(Gravity.CENTER_VERTICAL);
        android.widget.TextView brightnessLabel=new android.widget.TextView(this);brightnessLabel.setText("Value");brightness.addView(brightnessLabel);
        android.widget.SeekBar valueBar=new android.widget.SeekBar(this);valueBar.setMax(100);valueBar.setProgress(Math.round(hsv[2]*100));valueBar.setContentDescription("Brightness");
        brightness.addView(valueBar,new LinearLayout.LayoutParams(0,dp(44),1));body.addView(brightness);
        valueBar.setOnSeekBarChangeListener(new android.widget.SeekBar.OnSeekBarChangeListener(){
            public void onStartTrackingTouch(android.widget.SeekBar b){b.getParent().requestDisallowInterceptTouchEvent(true);}
            public void onStopTrackingTouch(android.widget.SeekBar b){b.getParent().requestDisallowInterceptTouchEvent(false);}
            public void onProgressChanged(android.widget.SeekBar b,int progress,boolean user){
                if(user&&!updating[0]){hsv[2]=progress/100f;update.run();wheel.invalidate();}
            }
        });
        field.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence t,int start,int count,int after){}
            public void onTextChanged(CharSequence t,int start,int before,int count){
                if(updating[0]||!t.toString().matches("#?[0-9a-fA-F]{6}"))return;
                int rgb=Color.parseColor(t.charAt(0)=='#'?t.toString():"#"+t);Color.colorToHSV(rgb,hsv);
                updating[0]=true;preview.setBackgroundColor(rgb);valueBar.setProgress(Math.round(hsv[2]*100));wheel.invalidate();updating[0]=false;
            }
            public void afterTextChanged(android.text.Editable t){}
        });
        java.util.function.IntConsumer use=mode->{
            String text=field.getText().toString().trim();if(!text.matches("#?[0-9a-fA-F]{6}")){field.setError("Use RRGGBB");return;}
            int rgb=Color.parseColor(text.startsWith("#")?text:"#"+text);
            if(!setToolColor(id,key,rgb))return;
            if(replaceIndex!=null){ArrayList<Integer> colors=palettes.get(activePalette);if(replaceIndex<colors.size())colors.set(replaceIndex,rgb);savePalettes();}
            else if(mode==1)addPaletteColor(rgb);
            closePopover(body);rebuildQuickbar();
        };
        popAction(body,replaceIndex==null?"Use color":"Replace swatch",()->use.accept(0));
        if(replaceIndex==null)popAction(body,"Use + add to palette",()->use.accept(1));
        showAnchored(anchor,body,280);
    }
    /** Numeric entry is always available independently of slider/preset gestures. */
    private void editNumber(String label,boolean integer,boolean percentage,double current,
                            double min,double max,java.util.function.DoublePredicate apply){
        android.widget.EditText field=new android.widget.EditText(this);
        field.setSingleLine(true);
        field.setInputType(android.text.InputType.TYPE_CLASS_NUMBER
            |(integer?0:android.text.InputType.TYPE_NUMBER_FLAG_DECIMAL)
            |(min<0?android.text.InputType.TYPE_NUMBER_FLAG_SIGNED:0));
        field.setText(numberText(percentage?current*100:current));field.selectAll();
        field.setContentDescription(label);field.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE);
        LinearLayout body=popoverBody();body.addView(field,new LinearLayout.LayoutParams(-1,dp(48)));
        popLabel(body,"Range: "+numberText(percentage?min*100:min)+" – "+numberText(percentage?max*100:max)+(percentage?"%":""));
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle(label+(percentage?" (%)":"")).setView(body)
            .setNegativeButton("Cancel",null).setPositiveButton("Done",null).create();
        Runnable commit=()->{
            try{
                double n=Double.parseDouble(field.getText().toString().trim().replace(',','.'));
                if(percentage)n/=100.;
                if(!Double.isFinite(n)||n<min||n>max||(integer&&n!=Math.rint(n))){field.setError("Outside range");return;}
                if(apply.test(n))dialog.dismiss();else field.setError("Invalid value");
            }catch(NumberFormatException e){field.setError("Enter a number");}
        };
        dialog.setOnShowListener(d->{
            dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->commit.run());
            field.requestFocus();field.selectAll();
            field.post(()->((android.view.inputmethod.InputMethodManager)getSystemService(INPUT_METHOD_SERVICE))
                .showSoftInput(field,android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT));
        });
        field.setOnEditorActionListener((v,action,event)->{commit.run();return true;});
        dialog.show();
    }
    private Button numericButton(String label){
        Button button=new Button(this);button.setAllCaps(false);button.setTextSize(14);
        button.setMinWidth(0);button.setMinimumWidth(0);button.setPadding(dp(2),0,dp(2),0);
        button.setContentDescription(label);return button;
    }
    /** A discrete control is not a slider: vertical swipes and mouse-wheel
     * ticks change the integer, while a deliberate tap opens exact entry. */
    private Button integerControl(String id,JSONObject parameter,JSONObject values)throws JSONException{
        String key=parameter.getString("key"),label=parameter.getString("label");
        JSONObject kind=parameter.getJSONObject("kind");
        final int min=(int)Math.ceil(kind.getDouble("min")),max=(int)Math.floor(kind.getDouble("max"));
        final int[] value={(int)Math.round(values.getDouble(key))};
        Button button=numericButton(label);
        Runnable render=()->{button.setText(value[0]+" ↕");button.setContentDescription(label+" "+value[0]+". Swipe up or down, or tap to enter");};
        java.util.function.DoublePredicate apply=n->{
            int next=(int)Math.round(n);if(next<min||next>max)return false;
            if(next!=value[0]&&!setParameter(id,key,next))return false;
            value[0]=next;render.run();return true;
        };
        render.run();
        button.setOnClickListener(v->editNumber(label,true,false,value[0],min,max,apply));
        button.setOnTouchListener(new View.OnTouchListener(){
            float startX,startY,lastY;boolean moved;float carry;
            final int slop=android.view.ViewConfiguration.get(MainActivity.this).getScaledTouchSlop();
            public boolean onTouch(View v,MotionEvent event){
                switch(event.getActionMasked()){
                    case MotionEvent.ACTION_DOWN:
                        startX=event.getRawX();startY=lastY=event.getRawY();moved=false;carry=0;
                        v.getParent().requestDisallowInterceptTouchEvent(true);return true;
                    case MotionEvent.ACTION_MOVE:
                        float y=event.getRawY();
                        if(!moved&&Math.max(Math.abs(y-startY),Math.abs(event.getRawX()-startX))>slop)moved=true;
                        if(moved){
                            carry+=lastY-y;int steps=(int)(carry/dp(20));
                            if(steps!=0){apply.test(Math.max(min,Math.min(max,value[0]+steps)));carry-=steps*dp(20);}
                        }
                        lastY=y;return true;
                    case MotionEvent.ACTION_UP:
                        v.getParent().requestDisallowInterceptTouchEvent(false);
                        if(!moved&&Math.abs(event.getRawY()-startY)<=slop&&Math.abs(event.getRawX()-startX)<=slop)v.performClick();
                        return true;
                    case MotionEvent.ACTION_CANCEL:
                        v.getParent().requestDisallowInterceptTouchEvent(false);return true;
                    default:return true;
                }
            }
        });
        button.setOnGenericMotionListener((v,event)->{
            if(event.getActionMasked()!=MotionEvent.ACTION_SCROLL)return false;
            float delta=event.getAxisValue(MotionEvent.AXIS_VSCROLL);if(delta==0)return false;
            apply.test(Math.max(min,Math.min(max,value[0]+(delta>0?1:-1))));return true;
        });
        return button;
    }
    private void numberSlider(String id,JSONObject parameter,JSONObject values)throws JSONException{
        String key=parameter.getString("key"),label=parameter.getString("label");
        JSONObject kind=parameter.getJSONObject("kind");
        double min=kind.getDouble("min"),max=kind.getDouble("max"),current=values.getDouble(key);
        boolean logarithmic=parameter.optBoolean("logarithmic")&&min>0&&max>min;
        boolean percentage=parameter.optBoolean("percentage");
        java.util.function.DoubleUnaryOperator from=position->logarithmic?min*Math.pow(max/min,position):min+(max-min)*position;
        double initial=max<=min?0:logarithmic?Math.log(current/min)/Math.log(max/min):(current-min)/(max-min);
        LinearLayout group=new LinearLayout(this);group.setGravity(Gravity.CENTER_VERTICAL);
        Button symbol=addIcon(group,parameter.optString("icon",null),label,()->{},false,false,null,null);
        symbol.setLayoutParams(new LinearLayout.LayoutParams(dp(32),dp(48)));
        symbol.setOnClickListener(v->quickParameter(v,id,parameter));
        if(parameter.optBoolean("integer")){
            group.addView(integerControl(id,parameter,values),new LinearLayout.LayoutParams(dp(68),dp(48)));
            quickbar.addView(group);return;
        }
        android.widget.SeekBar slider=new android.widget.SeekBar(this);
        slider.setMax(1000);slider.setProgress((int)Math.round(Math.max(0,Math.min(1,initial))*1000));
        slider.setContentDescription(label);slider.setEnabled(max>min);
        group.addView(slider,new LinearLayout.LayoutParams(dp(84),dp(48)));
        Button value=numericButton(label+" exact value");
        final double[] selectedValue={current};
        java.util.function.DoubleConsumer render=n->{selectedValue[0]=n;value.setText(percentage?numberText(n*100)+"%":numberText(n));};
        render.accept(current);group.addView(value,new LinearLayout.LayoutParams(dp(68),dp(48)));
        value.setOnClickListener(v->editNumber(label,false,percentage,selectedValue[0],min,max,n->{
            if(!setParameter(id,key,n))return false;
            double position=max<=min?0:logarithmic?Math.log(n/min)/Math.log(max/min):(n-min)/(max-min);
            slider.setProgress((int)Math.round(Math.max(0,Math.min(1,position))*1000));render.accept(n);return true;
        }));
        slider.setOnSeekBarChangeListener(new android.widget.SeekBar.OnSeekBarChangeListener(){
            private boolean tracking;
            double selected(){return Math.max(min,Math.min(max,Math.round(from.applyAsDouble(slider.getProgress()/1000.)*100.)/100.));}
            public void onStartTrackingTouch(android.widget.SeekBar b){tracking=true;b.getParent().requestDisallowInterceptTouchEvent(true);drawing.cancelGesture();}
            public void onProgressChanged(android.widget.SeekBar b,int progress,boolean user){
                if(user){render.accept(selected());if(!tracking){if(!setParameter(id,key,selected()))rebuildQuickbar();}}
            }
            public void onStopTrackingTouch(android.widget.SeekBar b){
                tracking=false;b.getParent().requestDisallowInterceptTouchEvent(false);if(!setParameter(id,key,selected()))rebuildQuickbar();
            }
        });
        quickbar.addView(group);
    }
    private void rebuildQuickbar(){
        if(quickbar==null)return;quickbar.removeAllViews();settingsAnchor=null;quickScroll.setVisibility(View.GONE);
        if(!open||activeTool==null)return;
        try{
            String id=activeTool;JSONObject panel=new JSONObject(nativeMenu(id)).optJSONObject("panel");if(panel==null)return;
            JSONArray parameters=panel.getJSONArray("parameters");JSONObject values=panel.getJSONObject("values");
            int available=root.getWidth()>0?root.getWidth():getResources().getDisplayMetrics().widthPixels;
            int otherWidth=dp(60);
            for(int i=0;i<parameters.length();i++){
                JSONObject parameter=parameters.getJSONObject(i);if(!parameter.optBoolean("quick"))continue;
                String type=parameter.getJSONObject("kind").getString("type");
                otherWidth+=dp(type.equals("color")?104:type.equals("number")?(parameter.optBoolean("integer")?100:184):52);
            }
            // Keep a bounded palette viewport rather than allowing a large
            // palette to consume the space reserved for the sliders.
            for(int i=0;i<parameters.length();i++){
                JSONObject parameter=parameters.getJSONObject(i);if(!parameter.optBoolean("quick"))continue;
                String key=parameter.getString("key");JSONObject kind=parameter.getJSONObject("kind");String type=kind.getString("type");
                if(type.equals("color")){
                    JSONArray rgb=values.getJSONArray(key);int current=Color.rgb(rgb.getInt(0),rgb.getInt(1),rgb.getInt(2));
                    Button picker=addIcon(quickbar,null,"Custom color "+hex(current),()->{},false,false,current,null);
                    picker.setOnClickListener(v->colorPicker(v,id,key,current,null));
                    Button registry=addIcon(quickbar,"M 3 5 L 21 5 L 21 19 L 3 19 Z M 7 9 L 7 15 M 12 9 L 12 15 M 17 9 L 17 15","Palette: "+activePalette,()->{},false,false,null,null);
                    registry.setOnClickListener(this::palettePicker);
                    ArrayList<Integer> colors=palettes.get(activePalette);
                    HorizontalScrollView swatchScroll=new HorizontalScrollView(this);swatchScroll.setHorizontalScrollBarEnabled(false);
                    LinearLayout swatches=new LinearLayout(this);swatchScroll.addView(swatches,new FrameLayout.LayoutParams(-2,-2));
                    int paletteWidth=Math.min(dp(48*6),Math.max(dp(48),available-otherWidth-dp(16)));
                    quickbar.addView(swatchScroll,new LinearLayout.LayoutParams(Math.min(paletteWidth,dp(48*Math.max(1,colors.size()))),dp(48)));
                    for(int j=0;j<colors.size();j++){
                        final int index=j,color=colors.get(j);
                        Button swatch=addIcon(swatches,null,hex(color),()->{if(setToolColor(id,key,color))rebuildQuickbar();},color==current,false,color,null);
                        LinearLayout.LayoutParams size=new LinearLayout.LayoutParams(dp(44),dp(48));size.setMargins(dp(2),0,dp(2),0);swatch.setLayoutParams(size);
                        if(color==current)swatchScroll.post(()->swatchScroll.scrollTo(Math.max(0,swatch.getLeft()-swatchScroll.getWidth()/2),0));
                        swatch.setOnLongClickListener(v->{swatchMenu(v,id,key,index);return true;});
                    }
                }else if(type.equals("number"))numberSlider(id,parameter,values);
                else{
                    boolean toggle=values.opt(key) instanceof Boolean && kind.getJSONArray("choices").length()==2;
                    boolean on=toggle&&values.getBoolean(key);
                    Button choice=addIcon(quickbar,parameter.optString("icon",null),parameter.getString("label"),()->{},on,false,null,null);
                    if(toggle)choice.setOnClickListener(v->{if(setParameter(id,key,!on)){rebuildQuickbar();drawing.reload();}});
                    else choice.setOnClickListener(v->quickParameter(v,id,parameter));
                }
            }
            if(quickbar.getChildCount()>0){
                settingsAnchor=addIcon(quickbar,"M 4 6 L 20 6 M 4 12 L 20 12 M 4 18 L 20 18 M 8 3 L 8 9 M 16 9 L 16 15 M 10 15 L 10 21","All settings",()->showToolMenu(id),false,false,null,null);
                quickScroll.setVisibility(View.VISIBLE);
            }
        }catch(Exception e){android.util.Log.w("PhenixCanvas","Unable to render quick settings",e);}
    }
    private void quickParameter(View anchor,String id,JSONObject parameter){
        drawing.cancelGesture();
        try{
            String key=parameter.getString("key");JSONObject kind=parameter.getJSONObject("kind");
            String type=kind.getString("type");JSONArray choices=kind.getJSONArray("choices");
            LinearLayout body=popoverBody();popLabel(body,parameter.getString("label"));
            for(int i=0;i<choices.length();i++){
                Object value=type.equals("number")?choices.get(i):choices.getJSONArray(i).get(1);
                String label=type.equals("number")?(parameter.optBoolean("percentage")?numberText(((Number)value).doubleValue()*100)+"%":value.toString()):choices.getJSONArray(i).getString(0);
                popAction(body,label,()->{if(setParameter(id,key,value)){closePopover(body);rebuildQuickbar();}});
            }
            popAction(body,"All settings",()->{closePopover(body);showToolMenu(id);});
            showAnchored(anchor,body,180);
        }catch(Exception e){message("Unable to open quick settings");}
    }
    private static final int IMPORT_NOTE=11, EXPORT_NOTE=12, IMPORT_MEDIA=13, EXPORT_PDF=14;
    private String currentNotebook(){return getPreferences(MODE_PRIVATE).getString("notebook","notebook.canvas");}
    private String notebookTitle(String filename){
        String title=getPreferences(MODE_PRIVATE).getString("title:"+filename,null);
        if(title!=null&&!title.trim().isEmpty())return title;
        if(filename.equals("notebook.canvas"))return "Notebook";
        return filename.replaceFirst("\\.canvas$","");
    }
    private void saveTitle(String filename,String title){
        getPreferences(MODE_PRIVATE).edit().putString("title:"+filename,title.trim()).apply();
    }
    private void titlePrompt(String label,String initial,java.util.function.Consumer<String> accept){
        android.widget.EditText field=new android.widget.EditText(this);field.setSingleLine(true);field.setText(initial);field.selectAll();field.setHint("Notebook title");
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle(label).setView(field).setNegativeButton("Cancel",null).setPositiveButton("Save",null).create();
        dialog.setOnShowListener(v->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(b->{
            String name=field.getText().toString().trim();
            if(name.isEmpty()||name.length()>120){field.setError("Enter a title (1–120 characters)");return;}
            dialog.dismiss();accept.accept(name);
        }));dialog.show();
    }
    private void newNotebook(){
        titlePrompt("New notebook","Untitled notebook",title->{
            File file=new File(getFilesDir(),"note-"+java.util.UUID.randomUUID()+".canvas");
            if(switchNotebook(file)){saveTitle(file.getName(),title);scheduleSave();}
        });
    }
    private void notebookLibrary(){
        if(!nativeSave()){message("Unable to save notebook");return;}
        File[] found=getFilesDir().listFiles((dir,name)->name.endsWith(".canvas"));
        File[] files=found==null?new File[0]:found;
        java.util.Arrays.sort(files,java.util.Comparator.comparingLong(File::lastModified).reversed());
        LinearLayout body=popoverBody();android.widget.EditText search=new android.widget.EditText(this);search.setSingleLine(true);search.setHint("Find notebook");
        body.addView(search,new LinearLayout.LayoutParams(-1,dp(48)));
        LinearLayout rows=new LinearLayout(this);rows.setOrientation(LinearLayout.VERTICAL);
        android.widget.ScrollView scroll=new android.widget.ScrollView(this);scroll.addView(rows);
        body.addView(scroll,new LinearLayout.LayoutParams(-1,Math.min(dp(420),root.getHeight()/2)));
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle("Notebooks").setView(body).setPositiveButton("New",(d,w)->newNotebook()).setNegativeButton("Close",null).create();
        Runnable refresh=()->{
            rows.removeAllViews();
            String q=search.getText().toString().trim().toLowerCase(java.util.Locale.ROOT);
            for(File file:files){
                String title=notebookTitle(file.getName());if(!title.toLowerCase(java.util.Locale.ROOT).contains(q))continue;
                LinearLayout row=new LinearLayout(this);row.setGravity(Gravity.CENTER_VERTICAL);
                boolean current=file.getName().equals(currentNotebook());
                row.setBackgroundColor(current?0xffd8e8e1:0xfffafafa);
                android.widget.TextView name=new android.widget.TextView(this);name.setText(title+(current?"  · Open":"")+"\n"+java.text.DateFormat.getDateTimeInstance(java.text.DateFormat.MEDIUM,java.text.DateFormat.SHORT).format(new java.util.Date(file.lastModified())));
                name.setTextColor(0xff30353d);name.setPadding(dp(10),dp(8),dp(6),dp(8));name.setGravity(Gravity.CENTER_VERTICAL);
                row.addView(name,new LinearLayout.LayoutParams(0,-2,1));
                name.setOnClickListener(v->{dialog.dismiss();if(!current)switchNotebook(file);});
                Button rename=new Button(this);rename.setAllCaps(false);rename.setText("Rename");
                rename.setOnClickListener(v->titlePrompt("Rename notebook",title,next->{saveTitle(file.getName(),next);dialog.dismiss();notebookLibrary();}));
                row.addView(rename,new LinearLayout.LayoutParams(dp(90),dp(48)));rows.addView(row,new LinearLayout.LayoutParams(-1,-2));
            }
            if(rows.getChildCount()==0)popLabel(rows,"No matching notebooks");
        };
        search.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence s,int a,int c,int f){}
            public void onTextChanged(CharSequence s,int a,int b,int c){refresh.run();}
            public void afterTextChanged(android.text.Editable e){}
        });
        refresh.run();dialog.show();dialog.getWindow().setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
    }
    private boolean switchNotebook(File file) {
        drawing.cancelGesture();
        if(!nativeSave() || !nativeOpen(file.getAbsolutePath())) { message("Unable to open notebook; current notebook retained"); return false; }
        clearImages();drawing.resetScene();
        getPreferences(MODE_PRIVATE).edit().putString("notebook",file.getName()).apply();
        restoreToolParameters();rebuildQuickbar();drawing.reload();refreshRowsPanel();return true;
    }
    private void fileMenu() {
        final String[] actions={"Notebooks","New notebook","Rename current notebook","Import notebook","Export notebook","Export PDF","View & input settings"};
        new AlertDialog.Builder(this).setTitle(notebookTitle(currentNotebook())).setItems(actions,(dialog,which)->{
            if(which==0)notebookLibrary();
            else if(which==1)newNotebook();
            else if(which==2)titlePrompt("Rename notebook",notebookTitle(currentNotebook()),title->saveTitle(currentNotebook(),title));
            else if(which==3){
                Intent intent=new Intent(Intent.ACTION_OPEN_DOCUMENT);intent.addCategory(Intent.CATEGORY_OPENABLE);intent.setType("*/*");startActivityForResult(intent,IMPORT_NOTE);
            }else if(which==4||which==5){
                Intent intent=new Intent(Intent.ACTION_CREATE_DOCUMENT);intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType(which==5?"application/pdf":"application/octet-stream");
                intent.putExtra(Intent.EXTRA_TITLE,notebookTitle(currentNotebook())+(which==5?".pdf":".canvas"));
                startActivityForResult(intent,which==5?EXPORT_PDF:EXPORT_NOTE);
            }else viewSettings();
        }).show();
    }
    private void viewSettings(){
        String[] labels={"Reset view","Finger drawing: "+(drawing.fingerDraw?"on":"off"),"Pen input bindings"};
        new AlertDialog.Builder(this).setTitle("View & input").setItems(labels,(dialog,which)->{
            if(which==0){drawing.cancelGesture();if(nativeView("{\"offset\":{\"x\":0,\"y\":0},\"scale\":1}"))drawing.reload();}
            else if(which==1){drawing.fingerDraw=!drawing.fingerDraw;getPreferences(MODE_PRIVATE).edit().putBoolean("fingerDraw",drawing.fingerDraw).apply();message(drawing.fingerDraw?"Finger drawing enabled":"Fingers navigate; stylus draws");}
            else inputSettings();
        }).show();
    }
    private String importedTitle(Uri uri){
        try(android.database.Cursor c=getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){
            if(c!=null&&c.moveToFirst()){
                String name=c.getString(0);if(name!=null&&!name.trim().isEmpty()){name=name.replaceFirst("\\.canvas$","");return name.substring(0,Math.min(120,name.length()));}
            }
        }catch(Exception ignored){}
        return "Imported notebook";
    }
    private static void copy(InputStream in,OutputStream out) throws IOException {
        byte[] buffer=new byte[65536]; long size=0; int n;
        while((n=in.read(buffer))!=-1){size+=n;if(size>256L*1024*1024)throw new IOException("File exceeds limit");out.write(buffer,0,n);}
    }
    @Override protected void onActivityResult(int request,int result,Intent data) {
        super.onActivityResult(request,result,data);
        if(result!=RESULT_OK || data==null || data.getData()==null)return;
        Uri uri=data.getData();
        if(request==IMPORT_MEDIA){importMedia(uri);return;}
        if(request==EXPORT_PDF){exportPdf(uri);return;}
        if(request==IMPORT_NOTE) {
            File target=new File(getFilesDir(),"import-"+java.util.UUID.randomUUID()+".canvas");
            try(InputStream in=getContentResolver().openInputStream(uri);OutputStream out=new FileOutputStream(target)){
                if(in==null)throw new IOException("No input");copy(in,out);
            } catch(Exception e){target.delete();message("Import failed");return;}
            drawing.cancelGesture();
            if(nativeSave() && nativeOpen(target.getAbsolutePath())){
                clearImages();drawing.resetScene(); getPreferences(MODE_PRIVATE).edit().putString("notebook",target.getName()).apply();saveTitle(target.getName(),importedTitle(uri));drawing.reload();refreshRowsPanel();
            }else{target.delete();message("Invalid notebook; current notebook retained");}
        } else if(request==EXPORT_NOTE) {
            File temp=new File(getCacheDir(),"export-"+java.util.UUID.randomUUID()+".canvas");
            try {
                if(!nativeExport(temp.getAbsolutePath()))throw new IOException("Export failed");
                try(InputStream in=new FileInputStream(temp);OutputStream out=getContentResolver().openOutputStream(uri,"wt")){if(out==null)throw new IOException("No output");copy(in,out);}
                message("Notebook exported");
            }catch(Exception e){message("Notebook export failed");}finally{temp.delete();}
        }
    }
    private void showContextMenu(JSONObject routed,List<JSONObject> media,float x,float y)throws JSONException{
        JSONArray sections=routed.getJSONArray("sections");
        if(sections.length()==0&&media.isEmpty())return;
        LinearLayout body=popoverBody();
        android.widget.ScrollView scroll=new android.widget.ScrollView(this);scroll.addView(body);
        android.widget.PopupWindow popup=new android.widget.PopupWindow(scroll,dp(200),-2,true);
        android.graphics.drawable.GradientDrawable surface=new android.graphics.drawable.GradientDrawable();
        surface.setColor(Color.WHITE);surface.setCornerRadius(dp(12));surface.setStroke(dp(1),0xffdddddd);
        popup.setBackgroundDrawable(surface);popup.setElevation(dp(8));popup.setOutsideTouchable(true);
        for(int section=0;section<sections.length();section++){
            JSONObject group=sections.getJSONObject(section),menu=group.getJSONObject("menu");
            String id=group.getString("tool");
            if(sections.length()>1)popLabel(body,menu.optString("title"));
            JSONArray choices=menu.getJSONArray("choices");
            for(int i=0;i<choices.length();i++){
                JSONObject choice=choices.getJSONObject(i);String input=choice.get("input").toString();
                popAction(body,choice.getString("label"),()->{popup.dismiss();if(nativeAction(id,input))changed();else message("Action failed");});
            }
        }
        for(JSONObject target:media){
            String id=target.getString("id");
            popAction(body,media.size()==1?"Paste media":"Paste · "+target.optString("label"),()->{
                popup.dismiss();pasteExternalMedia(id,x/getResources().getDisplayMetrics().density,y/getResources().getDisplayMetrics().density);
            });
        }
        int[] pos=new int[2];drawing.getLocationOnScreen(pos);
        int[] bounds=new int[2];root.getLocationOnScreen(bounds);
        int width=Math.min(dp(200),root.getWidth());
        body.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.UNSPECIFIED);
        int height=Math.min(body.getMeasuredHeight(),Math.max(dp(80),root.getHeight()/2));popup.setWidth(width);popup.setHeight(height);
        int px=Math.max(bounds[0],Math.min(pos[0]+Math.round(x)-width/2,bounds[0]+root.getWidth()-width));
        int py=pos[1]+Math.round(y)-height-dp(12);
        if(py<bounds[1])py=pos[1]+Math.round(y)+dp(12);
        py=Math.max(bounds[1],Math.min(py,bounds[1]+root.getHeight()-height));
        popup.showAtLocation(root,Gravity.TOP|Gravity.LEFT,px,py);
    }
    private void showToolMenu(final String id){
        try {
            JSONObject menu=new JSONObject(nativeMenu(id));
            if(menu.optJSONObject("rows_panel")!=null){showRowsPanel(id,menu.getJSONObject("rows_panel"));return;}
            if(menu.optJSONObject("panel")!=null){showParameterPanel(id,menu);return;}
            final JSONArray choices=menu.getJSONArray("choices");
            String[] labels=new String[choices.length()];for(int i=0;i<labels.length;i++)labels[i]=choices.getJSONObject(i).getString("label");
            new AlertDialog.Builder(this).setTitle(menu.getString("title")).setItems(labels,new DialogInterface.OnClickListener(){
                @Override public void onClick(DialogInterface d,int which){
                    JSONObject choice=choices.optJSONObject(which);
                    if(choice!=null && nativeAction(id,choice.opt("input").toString()))changed();else message("Action failed");
                }
            }).show();
        }catch(Exception e){message("Unable to open tool menu");}
    }
    private String openPanelTool;
    private FrameLayout openPanel;
    private LinearLayout openPanelBody;
    private String openPanelData;
    private void closeRowsPanel(){
        if(openPanel!=null)root.removeView(openPanel);
        openPanel=null;openPanelBody=null;openPanelTool=null;openPanelData=null;
    }
    private void refreshRowsPanel(){
        if(openPanelTool==null)return;
        try{
            JSONObject panel=new JSONObject(nativeMenu(openPanelTool)).getJSONObject("rows_panel");
            String data=panel.toString();if(data.equals(openPanelData))return;
            openPanelData=data;
            populateRows(openPanelTool,openPanelBody,panel,()->{});
        }catch(Exception e){closeRowsPanel();message("Unable to refresh panel");}
    }
    private void showRowsPanel(String id,JSONObject panel)throws JSONException{
        drawing.cancelGesture();
        if(id.equals(openPanelTool)){closeRowsPanel();return;}
        closeRowsPanel();openPanelTool=id;
        LinearLayout shell=popoverBody();
        android.graphics.drawable.GradientDrawable bg=new android.graphics.drawable.GradientDrawable();
        bg.setColor(Color.WHITE);bg.setCornerRadius(dp(10));bg.setStroke(dp(1),0xffdddddd);shell.setBackground(bg);shell.setElevation(dp(5));
        LinearLayout header=new LinearLayout(this);header.setGravity(Gravity.CENTER_VERTICAL);
        android.widget.TextView title=new android.widget.TextView(this);title.setText(panel.getString("title"));title.setTextColor(0xff30353d);title.setTextSize(16);
        header.addView(title,new LinearLayout.LayoutParams(0,dp(40),1));
        Button close=new Button(this);close.setText("×");close.setContentDescription("Close panel");close.setOnClickListener(v->closeRowsPanel());header.addView(close,new LinearLayout.LayoutParams(dp(44),dp(44)));shell.addView(header);
        openPanelBody=new LinearLayout(this);openPanelBody.setOrientation(LinearLayout.VERTICAL);
        android.widget.ScrollView scroll=new android.widget.ScrollView(this);scroll.addView(openPanelBody);
        shell.addView(scroll,new LinearLayout.LayoutParams(-1,Math.min(dp(260),Math.max(dp(96),root.getHeight()/3))));
        openPanel=new FrameLayout(this);openPanel.addView(shell,new FrameLayout.LayoutParams(-1,-2));openPanel.setClickable(true);
        FrameLayout.LayoutParams pos=new FrameLayout.LayoutParams(Math.min(root.getWidth()-dp(16),dp(400)),-2,Gravity.TOP|Gravity.RIGHT);pos.setMargins(dp(8),dp(8),dp(8),0);
        root.addView(openPanel,pos);openPanel.bringToFront();refreshRowsPanel();
    }
    private void populateRows(String id,LinearLayout body,JSONObject panel,Runnable refresh)throws JSONException{
        body.removeAllViews();
        Runnable next=()->{changed();refreshRowsPanel();};
        JSONArray actions=panel.getJSONArray("actions");
        LinearLayout header=new LinearLayout(this);header.setGravity(Gravity.END);body.addView(header);
        for(int i=0;i<actions.length();i++)rowAction(header,id,actions.getJSONObject(i),next);
        JSONArray rows=panel.getJSONArray("rows");JSONObject reorder=panel.optJSONObject("reorder");
        for(int i=0;i<rows.length();i++){
            JSONObject item=rows.getJSONObject(i);
            LinearLayout row=new LinearLayout(this);row.setGravity(Gravity.CENTER_VERTICAL);
            row.setBackgroundColor(item.optBoolean("selected")?0xffd8e8e1:0xfff3f3f3);
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,dp(52));lp.bottomMargin=dp(3);body.addView(row,lp);
            if(reorder!=null){
                final Object rowKey=item.get("key");
                int normal=item.optBoolean("selected")?0xffd8e8e1:0xfff3f3f3;
                Button grip=addIcon(row,"M 9 5 L 9.01 5 M 15 5 L 15.01 5 M 9 12 L 9.01 12 M 15 12 L 15.01 12 M 9 19 L 9.01 19 M 15 19 L 15.01 19","Hold and drag to reorder",()->{},false,false,null,null);
                grip.setLayoutParams(new LinearLayout.LayoutParams(dp(34),dp(48)));
                grip.setOnLongClickListener(v->v.startDragAndDrop(android.content.ClipData.newPlainText("row",""),new View.DragShadowBuilder(row),rowKey,0));
                row.setOnDragListener((v,event)->{
                    Object source=event.getLocalState();
                    if(source==null)return false;
                    switch(event.getAction()){
                        case android.view.DragEvent.ACTION_DRAG_STARTED:return true;
                        case android.view.DragEvent.ACTION_DRAG_ENTERED:row.setBackgroundColor(0xffb7d7eb);return true;
                        case android.view.DragEvent.ACTION_DRAG_EXITED:case android.view.DragEvent.ACTION_DRAG_ENDED:row.setBackgroundColor(normal);return true;
                        case android.view.DragEvent.ACTION_DROP:
                            row.setBackgroundColor(normal);
                            if(source.equals(rowKey))return true;
                            try{
                                JSONObject input=new JSONObject(reorder.getJSONObject("input").toString()).put(reorder.getString("source_key"),source).put(reorder.getString("target_key"),rowKey);
                                if(nativeAction(id,input.toString()))body.post(next);else message("Unable to reorder");
                            }catch(Exception e){message("Unable to reorder");}
                            return true;
                        default:return true;
                    }
                });
            }
            android.widget.TextView name=new android.widget.TextView(this);name.setText(item.getString("label"));name.setTextColor(0xff292e34);
            name.setSingleLine(true);name.setEllipsize(android.text.TextUtils.TruncateAt.END);name.setPadding(dp(8),0,dp(4),0);
            row.addView(name,new LinearLayout.LayoutParams(0,-2,1));
            JSONObject primary=item.optJSONObject("primary");
            if(primary!=null)name.setOnClickListener(v->{if(nativeAction(id,primary.toString()))next.run();else message("Action failed");});
            JSONArray buttons=item.getJSONArray("actions");
            for(int k=0;k<buttons.length();k++)rowAction(row,id,buttons.getJSONObject(k),next);
        }
    }
    private void rowAction(LinearLayout row,String id,JSONObject action,Runnable refresh)throws JSONException{
        String label=action.getString("label");
        Runnable apply=()->{if(nativeAction(id,action.opt("input").toString()))refresh.run();else message("Action failed");};
        Runnable click=()->{
            JSONObject text=action.optJSONObject("text");
            if(text!=null){
                android.widget.EditText field=new android.widget.EditText(this);field.setSingleLine(true);field.setText(text.optString("initial"));field.selectAll();
                new AlertDialog.Builder(this).setTitle(label).setView(field).setNegativeButton("Cancel",null).setPositiveButton("OK",(d,w)->{
                    try{JSONObject input=new JSONObject(action.getJSONObject("input").toString()).put(text.getString("key"),field.getText().toString());
                        if(nativeAction(id,input.toString()))refresh.run();else message("Action failed");
                    }catch(Exception e){message("Action failed");}
                }).show();
            }else if(!action.isNull("confirm"))new AlertDialog.Builder(this).setMessage(action.optString("confirm")).setNegativeButton("Cancel",null).setPositiveButton(label,(d,w)->apply.run()).show();
            else apply.run();
        };
        Button b=addIcon(row,action.getString("icon"),label,click,action.optBoolean("selected"),false,null,null);
        b.setLayoutParams(new LinearLayout.LayoutParams(dp(40),dp(48)));b.setEnabled(action.optBoolean("enabled",true));b.setAlpha(b.isEnabled()?1f:0.35f);
    }
    private static String hexColor(JSONArray rgb)throws JSONException{
        return String.format(java.util.Locale.ROOT,"#%02X%02X%02X",rgb.getInt(0),rgb.getInt(1),rgb.getInt(2));
    }
    private void showParameterPanel(final String id,JSONObject menu)throws JSONException{
        JSONObject tool=registeredTool(id);if(tool==null)return;
        JSONObject group=tool.optJSONObject("group");
        View anchor=id.equals(activeTool)&&settingsAnchor!=null?settingsAnchor:toolAnchors.get(id);
        showToolEditor(anchor==null?floatingDock:anchor,tool,group==null?"tool:"+id:"group:"+group.optString("id"));
    }
    /** One anchored editor: choose the variant on the left, edit contributed
     * parameters immediately on the right. No apply/cancel workflow. */
    private void showToolEditor(View anchor,JSONObject initial,String group){
        drawing.cancelGesture();
        List<JSONObject> variants=new ArrayList<>();JSONObject family=initial.optJSONObject("group");
        if(family!=null)for(int i=0;i<tools.length();i++){
            JSONObject t=tools.optJSONObject(i),g=t==null?null:t.optJSONObject("group");
            if(g!=null&&family.optString("id").equals(g.optString("id")))variants.add(t);
        }
        if(variants.isEmpty())variants.add(initial);
        int[] rootPos=new int[2],dockPos=new int[2],anchorPos=new int[2];
        root.getLocationOnScreen(rootPos);floatingDock.getLocationOnScreen(dockPos);anchor.getLocationOnScreen(anchorPos);
        int above=dockPos[1]-rootPos[1]-dp(8),below=rootPos[1]+root.getHeight()-dockPos[1]-floatingDock.getHeight()-dp(8);
        boolean preferAbove=above>=below;
        int width=Math.max(dp(180),Math.min(root.getWidth()-dp(16),dp(490)));
        int height=Math.max(dp(100),Math.min(Math.max(above,below),dp(700)));
        LinearLayout shell=new LinearLayout(this);shell.setOrientation(LinearLayout.VERTICAL);shell.setFocusableInTouchMode(true);
        android.graphics.drawable.GradientDrawable bg=new android.graphics.drawable.GradientDrawable();bg.setColor(Color.WHITE);bg.setCornerRadius(dp(12));bg.setStroke(dp(1),0xffdddddd);
        android.widget.PopupWindow popup=new android.widget.PopupWindow(shell,width,-2,true);
        popup.setBackgroundDrawable(bg);popup.setElevation(dp(8));popup.setOutsideTouchable(true);popup.setInputMethodMode(android.widget.PopupWindow.INPUT_METHOD_NEEDED);
        popup.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN|android.view.WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        shell.requestFocus();
        LinearLayout header=new LinearLayout(this);header.setGravity(Gravity.CENTER_VERTICAL);
        android.widget.TextView title=new android.widget.TextView(this);title.setTextColor(0xff30353d);title.setTextSize(16);title.setPadding(dp(12),0,0,0);
        header.addView(title,new LinearLayout.LayoutParams(0,dp(42),1));
        Button close=new Button(this);close.setText("×");close.setContentDescription("Close tool settings");close.setOnClickListener(v->popup.dismiss());header.addView(close,new LinearLayout.LayoutParams(dp(44),dp(42)));shell.addView(header);
        LinearLayout columns=new LinearLayout(this);columns.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout left=popoverBody(),right=popoverBody();left.setPadding(dp(4),dp(4),dp(4),dp(4));
        android.widget.ScrollView leftScroll=new android.widget.ScrollView(this),rightScroll=new android.widget.ScrollView(this);
        leftScroll.addView(left);rightScroll.addView(right);
        columns.addView(leftScroll,new LinearLayout.LayoutParams(dp(104),-1));
        View divider=new View(this);divider.setBackgroundColor(0xffdddddd);columns.addView(divider,new LinearLayout.LayoutParams(dp(1),-1));
        columns.addView(rightScroll,new LinearLayout.LayoutParams(0,-1,1));shell.addView(columns,new LinearLayout.LayoutParams(-1,height-dp(42)));
        final JSONObject[] selected={initial};
        Runnable[] refresh={null};
        refresh[0]=()->{
            left.removeAllViews();right.removeAllViews();
            JSONObject t=selected[0];String id=t.optString("id");title.setText(t.optString("label"));
            for(JSONObject candidate:variants){
                String key=candidate.optString("id");boolean chosen=key.equals(id);
                Button v=addIcon(left,candidate.optString("icon",null),candidate.optString("label"),()->{
                    selected[0]=candidate;
                    if(candidate.optBoolean("gesture")){
                        activeTool=key;temporaryTool=null;lastVariant.put(group,key);savePreferences();drawing.reload();
                    }
                    refresh[0].run();
                },chosen,false,null,candidate.optString("label"));
                v.setLayoutParams(new LinearLayout.LayoutParams(-1,dp(48)));
            }
            popAction(left,pinnedTools.contains(id)?"Unpin":"Pin",()->{
                if(!pinnedTools.remove(id))pinnedTools.add(id);savePreferences();refresh[0].run();
            });
            try{
                JSONObject menu=new JSONObject(nativeMenu(id));JSONObject panel=menu.optJSONObject("panel");
                if(panel!=null)populateLiveParameters(right,id,panel);
                JSONArray choices=menu.optJSONArray("choices");
                if(choices!=null)for(int i=0;i<choices.length();i++){
                    JSONObject choice=choices.getJSONObject(i);JSONObject input=choice.optJSONObject("input");
                    if(input!=null&&input.has("settings"))continue;
                    final String payload=choice.get("input").toString();
                    popAction(right,choice.getString("label"),()->{if(nativeAction(id,payload)){changed();refresh[0].run();}else message("Action failed");});
                }
            }catch(Exception e){popLabel(right,"No adjustable parameters");}
            rightScroll.scrollTo(0,0);
            // Measure content and scroll only when it exceeds available height.
            left.measure(View.MeasureSpec.makeMeasureSpec(dp(104),View.MeasureSpec.EXACTLY),View.MeasureSpec.UNSPECIFIED);
            right.measure(View.MeasureSpec.makeMeasureSpec(Math.max(dp(60),width-dp(105)),View.MeasureSpec.EXACTLY),View.MeasureSpec.UNSPECIFIED);
            int content=Math.min(height-dp(42),Math.max(left.getMeasuredHeight(),right.getMeasuredHeight()));
            columns.setLayoutParams(new LinearLayout.LayoutParams(-1,Math.max(dp(48),content)));
            popup.setHeight(Math.max(dp(90),content+dp(42)));
            if(popup.isShowing()){
                int y=preferAbove?dockPos[1]-popup.getHeight()-dp(6):dockPos[1]+floatingDock.getHeight()+dp(6);
                popup.update(Math.max(rootPos[0],Math.min(anchorPos[0]-dp(52),rootPos[0]+root.getWidth()-width)),Math.max(rootPos[1],y),width,popup.getHeight());
            }
        };
        refresh[0].run();popup.setOnDismissListener(()->{savePreferences();rebuildDock();drawing.reload();});
        int y=preferAbove?dockPos[1]-popup.getHeight()-dp(6):dockPos[1]+floatingDock.getHeight()+dp(6);
        popup.showAtLocation(root,Gravity.TOP|Gravity.LEFT,Math.max(rootPos[0],Math.min(anchorPos[0]-dp(52),rootPos[0]+root.getWidth()-width)),Math.max(rootPos[1],y));
    }
    private void populateLiveParameters(LinearLayout body,String id,JSONObject panel)throws JSONException{
        JSONArray parameters=panel.getJSONArray("parameters");JSONObject values=panel.getJSONObject("values");
        for(int i=0;i<parameters.length();i++){
            JSONObject parameter=parameters.getJSONObject(i),kind=parameter.getJSONObject("kind");
            String key=parameter.getString("key"),type=kind.getString("type"),label=parameter.getString("label");
            if(type.equals("choice")){
                JSONArray options=kind.getJSONArray("choices");
                if(values.opt(key) instanceof Boolean&&options.length()==2){
                    android.widget.CheckBox check=new android.widget.CheckBox(this);check.setText(label);check.setChecked(values.getBoolean(key));
                    check.setOnCheckedChangeListener((v,on)->{if(!setParameter(id,key,on))message("Invalid setting");});
                    body.addView(check,new LinearLayout.LayoutParams(-1,dp(44)));continue;
                }
                popLabel(body,label);String[] names=new String[options.length()];int current=0;
                for(int j=0;j<options.length();j++){JSONArray item=options.getJSONArray(j);names[j]=item.getString(0);if(item.get(1).toString().equals(values.get(key).toString()))current=j;}
                android.widget.Spinner spinner=new android.widget.Spinner(this);spinner.setAdapter(new android.widget.ArrayAdapter<String>(this,android.R.layout.simple_spinner_dropdown_item,names));spinner.setSelection(current);
                final int[] last={current};
                spinner.setOnItemSelectedListener(new android.widget.AdapterView.OnItemSelectedListener(){
                    public void onNothingSelected(android.widget.AdapterView<?> parent){}
                    public void onItemSelected(android.widget.AdapterView<?> parent,View v,int pos,long row){
                        if(last[0]==pos)return;
                        try{if(setParameter(id,key,options.getJSONArray(pos).get(1)))last[0]=pos;}catch(Exception e){message("Invalid setting");}
                    }
                });
                body.addView(spinner,new LinearLayout.LayoutParams(-1,dp(44)));
            }else if(type.equals("number")){
                LinearLayout line=new LinearLayout(this);line.setGravity(Gravity.CENTER_VERTICAL);
                if(parameter.optBoolean("integer")){
                    android.widget.TextView title=new android.widget.TextView(this);title.setText(label);title.setTextColor(0xff444a52);
                    line.addView(title,new LinearLayout.LayoutParams(0,-2,1));
                    line.addView(integerControl(id,parameter,values),new LinearLayout.LayoutParams(dp(96),dp(48)));
                    body.addView(line);continue;
                }
                android.widget.TextView title=new android.widget.TextView(this);title.setText(label);title.setTextColor(0xff444a52);line.addView(title,new LinearLayout.LayoutParams(0,-2,1));
                android.widget.EditText field=new android.widget.EditText(this);field.setSingleLine(true);field.setText(numberText(values.getDouble(key)));field.setInputType(android.text.InputType.TYPE_CLASS_NUMBER|android.text.InputType.TYPE_NUMBER_FLAG_DECIMAL|android.text.InputType.TYPE_NUMBER_FLAG_SIGNED);field.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE);line.addView(field,new LinearLayout.LayoutParams(dp(82),dp(42)));body.addView(line);
                double min=kind.getDouble("min"),max=kind.getDouble("max");boolean log=parameter.optBoolean("logarithmic")&&min>0&&max>min;
                java.util.function.DoubleUnaryOperator from=t->log?min*Math.pow(max/min,t):min+(max-min)*t;
                java.util.function.DoubleUnaryOperator to=v->max<=min?0:log?Math.log(Math.max(min,v)/min)/Math.log(max/min):(v-min)/(max-min);
                android.widget.SeekBar slider=new android.widget.SeekBar(this);slider.setMax(1000);slider.setProgress((int)Math.round(to.applyAsDouble(values.getDouble(key))*1000));slider.setEnabled(max>min);slider.setContentDescription(label);body.addView(slider,new LinearLayout.LayoutParams(-1,dp(32)));
                final boolean[] changing={false};
                Runnable commit=()->{
                    try{double value=Double.parseDouble(field.getText().toString().trim().replace(',','.'));
                        if(!Double.isFinite(value)||value<min||value>max){field.setError("Outside range");return;}
                        if(setParameter(id,key,value))slider.setProgress((int)Math.round(to.applyAsDouble(value)*1000));
                    }catch(Exception e){field.setError("Invalid value");}
                };
                field.setOnFocusChangeListener((v,focused)->{if(!focused&&!changing[0])commit.run();});
                field.setOnEditorActionListener((v,action,event)->{
                    commit.run();if(field.getError()==null){
                        ((android.view.inputmethod.InputMethodManager)getSystemService(INPUT_METHOD_SERVICE)).hideSoftInputFromWindow(field.getWindowToken(),0);
                        field.clearFocus();
                    }return true;
                });
                slider.setOnSeekBarChangeListener(new android.widget.SeekBar.OnSeekBarChangeListener(){
                    public void onStartTrackingTouch(android.widget.SeekBar b){changing[0]=true;b.getParent().requestDisallowInterceptTouchEvent(true);}
                    public void onStopTrackingTouch(android.widget.SeekBar b){b.getParent().requestDisallowInterceptTouchEvent(false);changing[0]=false;commit.run();}
                    public void onProgressChanged(android.widget.SeekBar b,int progress,boolean user){if(user)field.setText(numberText(Math.max(min,Math.min(max,from.applyAsDouble(progress/1000.)))));}
                });
            }else if(type.equals("color")){
                popLabel(body,label);LinearLayout line=new LinearLayout(this);line.setGravity(Gravity.CENTER_VERTICAL);
                JSONArray rgb=values.getJSONArray(key);int current=Color.rgb(rgb.getInt(0),rgb.getInt(1),rgb.getInt(2));
                android.widget.EditText field=new android.widget.EditText(this);field.setSingleLine(true);field.setText(hex(current));field.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE);
                Button swatch=addIcon(line,null,"Current color",()->{},false,false,current,null);
                swatch.setOnClickListener(v->colorPicker(v,id,key,current,null));line.addView(field,new LinearLayout.LayoutParams(0,dp(44),1));body.addView(line);
                Runnable commit=()->{try{String value=field.getText().toString().trim();if(!value.matches("#?[0-9a-fA-F]{6}")){field.setError("Use RRGGBB");return;}setToolColor(id,key,Color.parseColor(value.startsWith("#")?value:"#"+value));}catch(Exception e){field.setError("Invalid color");}};
                field.setOnFocusChangeListener((v,focused)->{if(!focused)commit.run();});field.setOnEditorActionListener((v,action,event)->{commit.run();field.clearFocus();return true;});
                HorizontalScrollView scroll=new HorizontalScrollView(this);scroll.setHorizontalScrollBarEnabled(false);
                LinearLayout colors=new LinearLayout(this);scroll.addView(colors,new FrameLayout.LayoutParams(-2,-2));body.addView(scroll);
                for(int color:palettes.get(activePalette))addIcon(colors,null,hex(color),()->{field.setText(hex(color));setToolColor(id,key,color);},color==current,false,color,null);
            }
        }
    }
    private void exportPdf(Uri uri) {
        drawing.cancelGesture();
        PdfDocument pdf=new PdfDocument();
        try {
            String scene=nativeScene("");
            if(scene==null)throw new IOException("No scene");
            JSONObject data=new JSONObject(scene);
            JSONArray regions=data.optJSONArray("print_regions");
            List<DrawPath> paths=decodeScene(scene);
            if(regions!=null && regions.length()>0){
                for(int n=0;n<regions.length();n++){
                    JSONArray r=regions.getJSONArray(n);
                    float x=(float)r.getDouble(0),y=(float)r.getDouble(1),w=(float)r.getDouble(2),h=(float)r.getDouble(3);
                    float scale=Math.min(1f,2000f/Math.max(w,h));
                    PdfDocument.Page page=pdf.startPage(new PdfDocument.PageInfo.Builder(Math.max(1,Math.round(w*scale)),Math.max(1,Math.round(h*scale)),n+1).create());
                    Canvas c=page.getCanvas();c.drawColor(Color.WHITE);c.scale(scale,scale);c.translate(-x,-y);drawing.drawPaths(c,paths);pdf.finishPage(page);
                }
            } else {
                float w=drawing.getWidth()/drawing.density,h=drawing.getHeight()/drawing.density;
                PdfDocument.Page page=pdf.startPage(new PdfDocument.PageInfo.Builder(Math.max(1,Math.round(w)),Math.max(1,Math.round(h)),1).create());
                Canvas c=page.getCanvas();c.drawColor(Color.WHITE);c.concat(drawing.view);drawing.drawPaths(c,paths);pdf.finishPage(page);
            }
            try(OutputStream out=getContentResolver().openOutputStream(uri,"wt")){if(out==null)throw new IOException("No output");pdf.writeTo(out);}
            message("PDF exported");
        }catch(Exception e){message("PDF export failed: "+e.getMessage());}
        finally{try{pdf.close();}catch(IllegalStateException ignored){}}
    }
    /** Match clipboard formats against contributed file-input descriptors.
     * Read actual clipboard content only after an explicit paste action. */
    private android.content.ClipboardManager clipboard(){
        return (android.content.ClipboardManager)getSystemService(CLIPBOARD_SERVICE);
    }
    private boolean clipboardMatches(JSONArray types){
        if(types==null)return false;
        try{
            android.content.ClipboardManager manager=clipboard();
            android.content.ClipDescription description=manager==null?null:manager.getPrimaryClipDescription();
            if(description==null)return false;
            for(int i=0;i<types.length();i++)if(description.hasMimeType(types.getString(i)))return true;
        }catch(Exception ignored){}
        return false;
    }
    private List<JSONObject> clipboardTargets(){
        List<JSONObject> result=new ArrayList<>();
        for(int i=0;i<tools.length();i++){
            JSONObject tool=tools.optJSONObject(i);
            if(tool!=null&&clipboardMatches(tool.optJSONArray("file_input")))result.add(tool);
        }
        return result;
    }
    private void pasteExternalMedia(String id,float x,float y){
        try{
            android.content.ClipboardManager manager=clipboard();
            android.content.ClipData clip=manager==null?null:manager.getPrimaryClip();
            if(clip!=null)for(int i=0;i<clip.getItemCount();i++){
                Uri uri=clip.getItemAt(i).getUri();
                if(uri!=null&&"content".equals(uri.getScheme())){beginMediaImport(uri,id,x,y);return;}
            }
            message("Clipboard has no readable media URI");
        }catch(Exception e){message("Clipboard media unavailable");}
    }
    private void pickMedia(String id,JSONArray types){
        if(clipboardMatches(types)){
            new AlertDialog.Builder(this).setTitle("Import media").setItems(new String[]{"Choose file","Paste from clipboard"},(d,i)->{
                if(i==0)chooseMediaFile(id,types);else pasteExternalMedia(id,24,24);
            }).setNegativeButton("Cancel",null).show();return;
        }
        chooseMediaFile(id,types);
    }
    private void chooseMediaFile(String id,JSONArray types){
        pendingImport=id;
        getPreferences(MODE_PRIVATE).edit().putString("pendingImport",id).apply();
        String[] mime=new String[types.length()];for(int i=0;i<mime.length;i++)mime[i]=types.optString(i);
        Intent intent=new Intent(Intent.ACTION_OPEN_DOCUMENT);intent.addCategory(Intent.CATEGORY_OPENABLE);intent.setType("*/*");intent.putExtra(Intent.EXTRA_MIME_TYPES,mime);
        startActivityForResult(intent,IMPORT_MEDIA);
    }
    private void importMedia(Uri uri) {
        final String id=pendingImport==null?getPreferences(MODE_PRIVATE).getString("pendingImport",null):pendingImport;
        if(id==null)return;
        pendingImport=null;getPreferences(MODE_PRIVATE).edit().remove("pendingImport").apply();
        beginMediaImport(uri,id,24,24);
    }
    private void beginMediaImport(Uri uri,String id,float x,float y){
        drawing.cancelGesture();
        final String notebook=currentNotebook();
        LinearLayout wait=popoverBody();
        android.widget.ProgressBar progress=new android.widget.ProgressBar(this);wait.addView(progress,new LinearLayout.LayoutParams(dp(44),dp(44)));
        popLabel(wait,"Preparing media and page previews…");
        AlertDialog busy=new AlertDialog.Builder(this).setTitle("Import media").setView(wait).setCancelable(false).create();busy.show();
        new Thread(()->prepareMedia(uri,id,notebook,busy,x,y),"canvas-media-prepare").start();
    }
    private void prepareMedia(Uri uri,String id,String notebook,AlertDialog busy,float x,float y){
        File source=new File(getCacheDir(),"media-"+java.util.UUID.randomUUID());
        ArrayList<File> temporary=new ArrayList<>();temporary.add(source);
        boolean posted=false;
        try {
            try(InputStream in=getContentResolver().openInputStream(uri);OutputStream out=new FileOutputStream(source)){
                if(in==null)throw new IOException("No input");copy(in,out);
            }
            String mime=getContentResolver().getType(uri);
            if(mime==null || mime.equals("application/octet-stream")){
                byte[] magic=new byte[5];try(InputStream in=new FileInputStream(source)){in.read(magic);}
                mime=new String(magic,java.nio.charset.StandardCharsets.US_ASCII).equals("%PDF-")?"application/pdf":"image/*";
            }
            JSONArray pages=new JSONArray();
            if("application/pdf".equals(mime)){
                try(ParcelFileDescriptor fd=ParcelFileDescriptor.open(source,ParcelFileDescriptor.MODE_READ_ONLY);PdfRenderer pdf=new PdfRenderer(fd)){
                    if(pdf.getPageCount()>64)throw new IOException("PDF exceeds 64 pages");
                    for(int n=0;n<pdf.getPageCount();n++){
                        try(PdfRenderer.Page page=pdf.openPage(n)){
                            float scale=Math.min(2f,1600f/Math.max(page.getWidth(),page.getHeight()));
                            Bitmap bitmap=Bitmap.createBitmap(Math.max(1,Math.round(page.getWidth()*scale)),Math.max(1,Math.round(page.getHeight()*scale)),Bitmap.Config.ARGB_8888);
                            try{bitmap.eraseColor(Color.WHITE);page.render(bitmap,null,null,PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
                                pages.put(writePreview(bitmap,page.getWidth(),page.getHeight(),n,temporary));}
                            finally{bitmap.recycle();}
                        }
                    }
                }
            }else if(mime.startsWith("image/")){
                BitmapFactory.Options options=new BitmapFactory.Options();options.inJustDecodeBounds=true;
                BitmapFactory.decodeFile(source.getAbsolutePath(),options);
                if(options.outWidth<1||options.outHeight<1)throw new IOException("Invalid image");
                int width=options.outWidth,height=options.outHeight;
                int sample=1;while(Math.max(width,height)/sample>2048)sample*=2;
                float fit=Math.min(1f,720f/Math.max(width,height));
                options.inJustDecodeBounds=false;options.inSampleSize=sample;
                Bitmap bitmap=BitmapFactory.decodeFile(source.getAbsolutePath(),options);
                if(bitmap==null)throw new IOException("Unsupported image");
                try{pages.put(writePreview(bitmap,Math.max(1,width*fit),Math.max(1,height*fit),null,temporary));}
                finally{bitmap.recycle();}
            }else throw new IOException("Unsupported type");
            JSONObject request=new JSONObject().put("source",source.getAbsolutePath()).put("mime",mime).put("previews",pages)
                .put("origin",new JSONObject().put("x",x).put("y",y));
            runOnUiThread(()->{
                try{
                    if(isDestroyed()||isFinishing()||!notebook.equals(currentNotebook()))return;
                    if(!nativeAction(id,request.toString()))throw new IOException("Media insertion failed");
                    changed();message("Media embedded");
                }catch(Exception e){message("Import failed: "+e.getMessage());}
                finally{if(!isDestroyed())busy.dismiss();for(File file:temporary)file.delete();}
            });
            posted=true;
        }catch(Exception|OutOfMemoryError e){
            runOnUiThread(()->{if(!isDestroyed()&&!isFinishing()){busy.dismiss();message("Import failed: "+e.getMessage());}});
        }finally{if(!posted)for(File file:temporary)file.delete();}
    }
    private JSONObject writePreview(Bitmap b,float w,float h,Integer page,ArrayList<File> temporary)throws IOException,JSONException{
        File path=new File(getCacheDir(),"preview-"+java.util.UUID.randomUUID()+".png");temporary.add(path);
        try(OutputStream out=new FileOutputStream(path)){if(!b.compress(Bitmap.CompressFormat.PNG,100,out))throw new IOException("Preview encoding failed");}
        return new JSONObject().put("path",path.getAbsolutePath()).put("width",w).put("height",h).put("page",page==null?JSONObject.NULL:page);
    }
    private void changed() {
        drawing.reload();
        refreshRowsPanel();
        scheduleSave();
    }
    private static final class DrawPath {
        String label; float labelX,labelY; Path path; float[] points,mesh; int[] meshColors; Paint fill, stroke; Matrix transform; Long object, image; RectF rect,bounds;
        // Disposable typed data for gesture-local patches. Never used as
        // document identity or mutable geometry shared with committed scenes.
        float[] ribbonVertices; int[] ribbonColors; PreviewGeometry.Summary vertexSummary;
        List<JSONArray> commands; Path checkpoint; int checkpointCount;
    }
    private static int color(JSONArray a) throws JSONException { return Color.rgb(a.getInt(0), a.getInt(1), a.getInt(2)); }
    private static List<DrawPath> decodeScene(String text) throws JSONException {
        return text==null?new ArrayList<>():decodeScene(new JSONObject(text));
    }
    private static List<DrawPath> decodeScene(JSONObject scene) throws JSONException {
        return decodeScene(scene,null);
    }
    // Retain decoded primitives, not reconstructed JSON arrays.
    private static final class PreviewFrame {
        List<List<DrawPath>> decoded=new ArrayList<>();
        void clear(){decoded.clear();}
    }
    private static RectF vertexBounds(float[] vertices){
        RectF b=new RectF(vertices[0],vertices[1],vertices[0],vertices[1]);
        for(int i=2;i<vertices.length;i+=2){
            b.left=Math.min(b.left,vertices[i]);b.right=Math.max(b.right,vertices[i]);
            b.top=Math.min(b.top,vertices[i+1]);b.bottom=Math.max(b.bottom,vertices[i+1]);
        }
        return b;
    }
    private static int prefix(JSONObject data,int oldLength,int stride) throws JSONException{
        int keep=data.optInt("keep",0);
        if(keep<0||keep>oldLength||keep%stride!=0)throw new JSONException("Invalid geometry prefix");
        return keep;
    }
    private static void appendCommand(Path path,JSONArray c) throws JSONException{
        switch(c.getString(0)){
            case "M":path.moveTo((float)c.getDouble(1),(float)c.getDouble(2));break;
            case "L":path.lineTo((float)c.getDouble(1),(float)c.getDouble(2));break;
            case "C":path.cubicTo((float)c.getDouble(1),(float)c.getDouble(2),(float)c.getDouble(3),(float)c.getDouble(4),(float)c.getDouble(5),(float)c.getDouble(6));break;
            case "Z":path.close();break;
            default:throw new JSONException("Unknown graphics command");
        }
    }
    private static void decodeCommands(DrawPath d,JSONObject data,DrawPath before,boolean retain) throws JSONException{
        JSONArray tail=data.getJSONArray("commands");
        List<JSONArray> old=before==null?null:before.commands;
        int keep=prefix(data,old==null?0:old.size(),1);
        if(!retain&&keep==0){
            d.path=new Path();
            for(int j=0;j<tail.length();j++)appendCommand(d.path,tail.getJSONArray(j));
            return;
        }
        List<JSONArray> commands=new ArrayList<>(keep+tail.length());
        if(keep>0)commands.addAll(old.subList(0,keep));
        for(int j=0;j<tail.length();j++)commands.add(tail.getJSONArray(j));
        // A Path cannot remove its tail. Keep one independent prefix checkpoint
        // and copy it on the next frame; never mutate the displayed Path.
        int stable=Math.max(0,commands.size()-32);
        int start=0;
        Path path=new Path();
        if(before!=null&&before.checkpoint!=null&&before.checkpointCount<=keep&&before.checkpointCount<=stable){
            path=new Path(before.checkpoint);start=before.checkpointCount;
        }
        for(int j=start;j<stable;j++)appendCommand(path,commands.get(j));
        if(stable>0){d.checkpoint=new Path(path);d.checkpointCount=stable;}
        for(int j=stable;j<commands.size();j++)appendCommand(path,commands.get(j));
        d.path=path;d.commands=commands;
    }
    private static List<DrawPath> decodeScene(JSONObject scene,PreviewFrame previous) throws JSONException {
        List<DrawPath> result = new ArrayList<>();
        List<List<DrawPath>> retainedDecoded=new ArrayList<>();
        JSONArray groups = scene.getJSONArray("groups");
        for (int g = 0; g < groups.length(); g++) {
            JSONObject group = groups.getJSONObject(g);
            JSONArray m = group.getJSONArray("transform");
            Matrix matrix = new Matrix();
            matrix.setValues(new float[]{(float)m.getDouble(0), (float)m.getDouble(2), (float)m.getDouble(4), (float)m.getDouble(1), (float)m.getDouble(3), (float)m.getDouble(5), 0, 0, 1});
            JSONArray paths = group.getJSONArray("paths");
            List<DrawPath> groupDecoded=new ArrayList<>();
            List<DrawPath> oldDecoded=previous==null||g>=previous.decoded.size()?null:previous.decoded.get(g);
            for (int p = 0; p < paths.length(); p++) {
                JSONObject data=paths.getJSONObject(p);
                DrawPath before=oldDecoded==null||p>=oldDecoded.size()?null:oldDecoded.get(p);
                if(data.optBoolean("reuse")){
                    if(before==null)throw new JSONException("Missing decoded primitive");
                    groupDecoded.add(before);result.add(before);continue;
                }
                if(data.has("keep")&&before==null)throw new JSONException("Missing geometry prefix");
                DrawPath d = new DrawPath(); d.transform = matrix;
                groupDecoded.add(d);
                if(!group.isNull("object"))d.object=group.getLong("object");
                if(data.has("label")){JSONArray xy=data.getJSONArray("position");d.label=data.getString("label");d.labelX=(float)xy.getDouble(0);d.labelY=(float)xy.getDouble(1);d.fill=new Paint(Paint.ANTI_ALIAS_FLAG);d.fill.setColor(color(data.getJSONArray("color")));d.fill.setTextAlign(Paint.Align.CENTER);d.fill.setTextSize((float)data.getDouble("size"));result.add(d);continue;}
                if(data.has("image")){JSONArray r=data.getJSONArray("rect");float x=(float)r.getDouble(0),y=(float)r.getDouble(1);d.image=data.getLong("image");d.rect=new RectF(x,y,x+(float)r.getDouble(2),y+(float)r.getDouble(3));d.bounds=d.rect;result.add(d);continue;}
                JSONArray ribbon=data.optJSONArray("ribbon");
                if(ribbon!=null){
                    float[] oldVerts=before==null?null:before.ribbonVertices;
                    int[] oldColors=before==null?null:before.ribbonColors;
                    int keep=prefix(data,oldVerts==null?0:oldVerts.length/4*5,5)/5;
                    if(ribbon.length()%5!=0)throw new JSONException("Invalid ribbon");
                    int n=keep+ribbon.length()/5;
                    if(n<2)throw new JSONException("Invalid ribbon");
                    float[] verts=new float[n*4];int[] colors=new int[n*2];int rgb=color(data.getJSONArray("color"))&0xffffff;
                    if(keep>0){
                        System.arraycopy(oldVerts,0,verts,0,keep*4);
                        System.arraycopy(oldColors,0,colors,0,keep*2);
                        // The same geometry prefix may have a different RGB.
                        if((colors[0]&0xffffff)!=rgb)for(int i=0;i<keep*2;i++)colors[i]=(colors[i]&0xff000000)|rgb;
                    }
                    for(int i=keep;i<n;i++){
                        int j=(i-keep)*5;
                        for(int k=0;k<4;k++)verts[i*4+k]=(float)ribbon.getDouble(j+k);
                        int a=(int)Math.round(255*Math.max(0,Math.min(1,ribbon.getDouble(j+4))));
                        colors[2*i]=colors[2*i+1]=(a<<24)|rgb;
                    }
                    int firstAlpha=colors[0]>>>24;boolean uniform;
                    if(previous!=null){
                        d.vertexSummary=PreviewGeometry.summarize(verts,colors,keep==0?null:before.vertexSummary,keep*4);
                        PreviewGeometry.Summary b=d.vertexSummary;
                        uniform=b.uniformAlpha;d.bounds=new RectF(b.left,b.top,b.right,b.bottom);
                    }else{
                        uniform=true;
                        for(int i=2;i<colors.length;i+=2){if((colors[i]>>>24)!=firstAlpha){uniform=false;break;}}
                        d.bounds=vertexBounds(verts);
                    }
                    d.bounds.inset(-1,-1);
                    d.fill=new Paint(Paint.ANTI_ALIAS_FLAG);d.fill.setColor((firstAlpha<<24)|rgb);
                    if(!uniform){
                        d.mesh=verts;d.meshColors=colors;d.fill.setColor(Color.WHITE);
                    }else{
                        // One closed contour preserves uniform translucent ink
                        // semantics, including crossings and shared joins.
                        Path contour=new Path();contour.moveTo(verts[0],verts[1]);
                        for(int i=1;i<n;i++)contour.lineTo(verts[i*4],verts[i*4+1]);
                        for(int i=n-1;i>=0;i--)contour.lineTo(verts[i*4+2],verts[i*4+3]);contour.close();
                        d.path=contour;
                    }
                    if(previous!=null){d.ribbonVertices=verts;d.ribbonColors=colors;}
                    result.add(d);continue;
                }
                JSONArray points=data.optJSONArray("points");
                if(points!=null){
                    float[] old=before==null?null:before.points;
                    int keep=prefix(data,old==null?0:old.length,2);
                    if(points.length()%2!=0||keep+points.length()==0)throw new JSONException("Invalid point batch");
                    d.points=new float[keep+points.length()];
                    if(keep>0)System.arraycopy(old,0,d.points,0,keep);
                    for(int j=0;j<points.length();j++)d.points[keep+j]=(float)points.getDouble(j);
                    if(previous!=null||d.points.length>=2048)d.vertexSummary=PreviewGeometry.summarize(d.points,null,keep==0?null:before.vertexSummary,keep);
                }else{
                    decodeCommands(d,data,before,previous!=null);
                }
                if (!data.isNull("fill")) { d.fill = new Paint(Paint.ANTI_ALIAS_FLAG); d.fill.setColor(color(data.getJSONArray("fill"))); d.fill.setStyle(Paint.Style.FILL); }
                JSONObject stroke = data.optJSONObject("stroke");
                if (stroke != null) { d.stroke = new Paint(Paint.ANTI_ALIAS_FLAG); d.stroke.setColor(color(stroke.getJSONArray("color"))); d.stroke.setStyle(Paint.Style.STROKE); d.stroke.setStrokeWidth((float)stroke.getDouble("width")); d.stroke.setAlpha((int)Math.round(255*stroke.optDouble("opacity",1))); d.stroke.setStrokeCap(Paint.Cap.ROUND); d.stroke.setStrokeJoin(Paint.Join.ROUND); }
                if(d.vertexSummary!=null){
                    PreviewGeometry.Summary b=d.vertexSummary;
                    d.bounds=new RectF(b.left,b.top,b.right,b.bottom);
                }else{
                    d.bounds=d.points==null?new RectF():vertexBounds(d.points);
                    if(d.points==null)d.path.computeBounds(d.bounds,true);
                }
                float pad=d.stroke==null?1f:d.stroke.getStrokeWidth()/2f+1f;d.bounds.inset(-pad,-pad);
                result.add(d);
            }
            if(previous!=null)retainedDecoded.add(groupDecoded);
        }
        if(previous!=null)previous.decoded=retainedDecoded;
        return result;
    }
    private final class CanvasView extends View {
        private List<DrawPath> committed = new ArrayList<>(), preview = new ArrayList<>(), hover = new ArrayList<>();
        private final java.util.Map<Long,List<DrawPath>> retained=new java.util.HashMap<>();
        private List<Long> paintOrder=new ArrayList<>();
        private List<DrawPath> overlay=new ArrayList<>();
        private boolean needsFullScene=true;
        void resetScene(){retained.clear();groupBounds.clear();paintOrder.clear();committed.clear();overlay.clear();dropRaster();needsFullScene=true;}
        private final java.util.Map<Long,RectF> groupBounds=new java.util.HashMap<>();
        private final Paint bitmapFilter=new Paint(Paint.FILTER_BITMAP_FLAG);
        private Bitmap retainedBitmap,editedBitmap;
        private final Set<Long> rasterHidden=new HashSet<>();
        private void dropEdited(){editedBitmap=null;rasterHidden.clear();}
        private boolean drawHiddenPreview(Canvas screen){
            int w=getWidth(),h=getHeight();
            if(w<=0||h<=0||(long)w*h>8000000L||!objectTransforms.isEmpty()||(previewView!=null&&!previewView.equals(view)))return false;
            if(retainedBitmap==null||rasterView==null||!rasterView.equals(view)||rasterCount!=paintOrder.size())return false;
            if(editedBitmap==null||editedBitmap.getWidth()!=w||editedBitmap.getHeight()!=h){
                try{editedBitmap=retainedBitmap.copy(Bitmap.Config.ARGB_8888,true);}catch(OutOfMemoryError e){return false;}
                if(editedBitmap==null)return false;rasterHidden.clear();
            }
            Set<Long> changed=new HashSet<>(hiddenObjects);changed.removeAll(rasterHidden);
            Set<Long> restored=new HashSet<>(rasterHidden);restored.removeAll(hiddenObjects);changed.addAll(restored);
            if(!changed.isEmpty()){
                RectF dirty=new RectF();boolean first=true;
                for(Long id:changed){
                    List<DrawPath> paths=retained.get(id);if(paths==null)continue;
                    for(DrawPath d:paths){if(d.bounds==null)continue;RectF b=new RectF(d.bounds);d.transform.mapRect(b);view.mapRect(b);b.left*=density;b.top*=density;b.right*=density;b.bottom*=density;b.inset(-3,-3);
                        if(first){dirty.set(b);first=false;}else dirty.union(b);}
                }
                if(!first&&dirty.intersect(0,0,w,h)){
                    Canvas c=new Canvas(editedBitmap);c.save();c.clipRect((int)Math.floor(dirty.left),(int)Math.floor(dirty.top),(int)Math.ceil(dirty.right),(int)Math.ceil(dirty.bottom));
                    c.drawColor(Color.TRANSPARENT,android.graphics.PorterDuff.Mode.CLEAR);c.scale(density,density);c.concat(view);
                    drawGroups(c,0,true,view);
                    c.restore();
                }
                rasterHidden.clear();rasterHidden.addAll(hiddenObjects);
            }
            screen.drawBitmap(editedBitmap,0,0,null);return true;
        }
        private Matrix rasterView;
        private int rasterCount=0;
        private void invalidateRaster(){rasterView=null;rasterCount=0;dropEdited();}
        private void dropRaster(){
            // Do not recycle an image still referenced by a hardware display list.
            retainedBitmap=null;invalidateRaster();
        }
        private void updateScene(JSONObject data) throws JSONException{
            JSONArray order=data.getJSONArray("order");
            List<Long> nextOrder=new ArrayList<>();
            for(int i=0;i<order.length();i++)nextOrder.add(order.getLong(i));
            List<DrawPath> updates=decodeScene(data);
            java.util.Map<Long,List<DrawPath>> changed=new java.util.HashMap<>();
            List<DrawPath> nextOverlay=new ArrayList<>();
            for(DrawPath d:updates){
                if(d.object==null)nextOverlay.add(d);
                else changed.computeIfAbsent(d.object,k->new ArrayList<>()).add(d);
            }
            // A changed object can legitimately render zero primitives.
            JSONArray groups=data.getJSONArray("groups");
            for(int i=0;i<groups.length();i++){
                JSONObject g=groups.getJSONObject(i);
                if(!g.isNull("object"))changed.computeIfAbsent(g.getLong("object"),k->new ArrayList<>());
            }
            boolean append=nextOrder.size()>=paintOrder.size()&&nextOrder.subList(0,paintOrder.size()).equals(paintOrder);
            if(append)for(Long id:changed.keySet())if(retained.containsKey(id)){append=false;break;}
            Matrix nextView=decodeView(data);
            // A removal, undo, layer toggle, or geometry edit can redraw
            // its dirty extent without invalidating the entire viewport.
            boolean patch=!append&&view.equals(nextView)&&rasterView!=null&&rasterView.equals(view)&&retainedBitmap!=null&&rasterCount==paintOrder.size();
            Set<Long> oldSet=new HashSet<>(paintOrder),newSet=new HashSet<>(nextOrder);
            List<Long> commonOld=new ArrayList<>(),commonNew=new ArrayList<>();
            for(Long id:paintOrder)if(newSet.contains(id))commonOld.add(id);
            for(Long id:nextOrder)if(oldSet.contains(id))commonNew.add(id);
            patch&=commonOld.equals(commonNew);
            RectF dirty=new RectF();Set<Long> affected=new HashSet<>(changed.keySet());
            for(Long id:oldSet)if(!newSet.contains(id))affected.add(id);
            for(Long id:newSet)if(!oldSet.contains(id))affected.add(id);
            if(patch)for(Long id:affected){RectF b=groupBounds.get(id);if(b!=null)dirty.union(b);}
            if(!patch&&(!append||!view.equals(nextView)))invalidateRaster();
            Set<Long> live=new HashSet<>();JSONArray ids=data.getJSONArray("live_ids");for(int i=0;i<ids.length();i++)live.add(ids.getLong(i));
            retained.keySet().retainAll(live);groupBounds.keySet().retainAll(live);
            retained.putAll(changed);
            for(java.util.Map.Entry<Long,List<DrawPath>> entry:changed.entrySet()){
                RectF bounds=new RectF();boolean first=true;
                for(DrawPath d:entry.getValue()){if(d.bounds==null)continue;RectF b=new RectF(d.bounds);d.transform.mapRect(b);if(first){bounds.set(b);first=false;}else bounds.union(b);}
                if(first)groupBounds.remove(entry.getKey());else groupBounds.put(entry.getKey(),bounds);
            }
            paintOrder=nextOrder;overlay=nextOverlay;view=nextView;
            if(patch){
                for(Long id:affected){RectF b=groupBounds.get(id);if(b!=null)dirty.union(b);}
                view.mapRect(dirty);dirty.left*=density;dirty.top*=density;dirty.right*=density;dirty.bottom*=density;dirty.inset(-3,-3);
                if(dirty.intersect(0,0,retainedBitmap.getWidth(),retainedBitmap.getHeight())){
                    Canvas cache=new Canvas(retainedBitmap);cache.save();cache.clipRect((int)Math.floor(dirty.left),(int)Math.floor(dirty.top),(int)Math.ceil(dirty.right),(int)Math.ceil(dirty.bottom));
                    cache.drawColor(Color.TRANSPARENT,android.graphics.PorterDuff.Mode.CLEAR);cache.scale(density,density);cache.concat(view);drawGroups(cache,0,false,view);cache.restore();
                }
                rasterCount=paintOrder.size();dropEdited();
            }
            // Flatten only references. Paths and Paints are retained unchanged.
            committed=new ArrayList<>();
            for(Long id:paintOrder){List<DrawPath> group=retained.get(id);if(group!=null)committed.addAll(group);}
            committed.addAll(overlay);
        }
        private void drawGroups(Canvas canvas,int start,boolean omitHidden,Matrix screenView){
            for(int i=start;i<paintOrder.size();i++){
                Long id=paintOrder.get(i);if(omitHidden&&hiddenObjects.contains(id))continue;
                RectF b=groupBounds.get(id);if(b!=null&&canvas.quickReject(b,Canvas.EdgeType.AA))continue;
                List<DrawPath> paths=retained.get(id);if(paths!=null)drawPaths(canvas,paths,false,screenView);
            }
        }
        private boolean drawNavigationPreview(Canvas canvas){
            if(!navigating||previewView==null||retainedBitmap==null||rasterView==null||!rasterView.equals(view)||rasterCount!=paintOrder.size())return false;
            Matrix inverse=new Matrix();if(!view.invert(inverse))return false;
            Matrix ratio=new Matrix();ratio.setConcat(previewView,inverse);
            float[] v=new float[9];ratio.getValues(v);v[2]*=density;v[5]*=density;ratio.setValues(v);
            RectF covered=new RectF(0,0,retainedBitmap.getWidth(),retainedBitmap.getHeight());ratio.mapRect(covered);
            canvas.drawBitmap(retainedBitmap,ratio,bitmapFilter);
            // Render newly exposed canvas, retaining the old viewport for
            // the overlapping area. Full-resolution vector redraw on release.
            canvas.save();canvas.clipOutRect(covered);canvas.scale(density,density);canvas.concat(previewView);
            drawGroups(canvas,0,false,previewView);canvas.restore();return true;
        }
        private boolean drawRetained(Canvas screen){
            int w=getWidth(),h=getHeight();
            if(w<=0||h<=0||(long)w*h>16000000L)return false;
            if(retainedBitmap==null||retainedBitmap.getWidth()!=w||retainedBitmap.getHeight()!=h){
                dropRaster();
                try{retainedBitmap=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);}
                catch(OutOfMemoryError|IllegalArgumentException e){return false;}
            }
            if(rasterView==null||!rasterView.equals(view)){
                retainedBitmap.eraseColor(Color.TRANSPARENT);rasterView=new Matrix(view);rasterCount=0;
            }
            if(rasterCount<paintOrder.size()){
                Canvas cache=new Canvas(retainedBitmap);cache.scale(density,density);cache.concat(view);
                drawGroups(cache,rasterCount,false,view);
                rasterCount=paintOrder.size();
            }
            screen.drawBitmap(retainedBitmap,0f,0f,null);
            return true;
        }
        @Override protected void onSizeChanged(int w,int h,int oldw,int oldh){super.onSizeChanged(w,h,oldw,oldh);dropRaster();}
        @Override protected void onDetachedFromWindow(){dropRaster();super.onDetachedFromWindow();}
        private boolean hoverScheduled=false;
        private float hoverX,hoverY;
        private final Runnable hoverFrame=()->{
            hoverScheduled=false;
            if(this.pointer>=0||this.navigating||activeTool==null)return;
            try{String scene=nativeHover(inputBindings.resolve(activeTool,MainActivity.this::gestureTarget),hoverX/this.density,hoverY/this.density);
                hover=scene==null?new ArrayList<>():decodeScene(scene);
            }catch(JSONException e){hover.clear();}
            invalidate();
        };
        private void clearHover(){removeCallbacks(hoverFrame);hoverScheduled=false;hover.clear();invalidate();}
        private void scheduleHover(float x,float y){hoverX=x;hoverY=y;if(!hoverScheduled){hoverScheduled=true;postOnAnimation(hoverFrame);}}
        private JSONArray samples = new JSONArray();
        private long gestureEpoch=0;
        private int previewSent=0;
        private final PreviewFrame previewFrameState=new PreviewFrame();
        private void resetPreviewStream(){previewSent=0;previewFrameState.clear();}
        private final Set<Long> hiddenObjects=new HashSet<>();
        private final java.util.Map<Long,Matrix> objectTransforms=new java.util.HashMap<>();
        private boolean replaceOverlay=false;
        private void clearPreviewEdits(){hiddenObjects.clear();objectTransforms.clear();replaceOverlay=false;}
        private Matrix view = new Matrix(), previewView = null;
        private int pointer = -1;
        private String gestureTool;
        private boolean fingerDraw=getPreferences(MODE_PRIVATE).getBoolean("fingerDraw",false);
        private boolean navigating=false;
        private float navX,navY,navSpan;
        private Matrix navBase;
        private final java.util.Map<Integer,float[]> touchOrigins=new java.util.HashMap<>();
        private int navPeak;
        private long navStart;
        private boolean navTap,navCanceled;
        private boolean penSequence;
        private void startTouchSequence(MotionEvent e){
            touchOrigins.clear();navPeak=0;navStart=e.getEventTime();navTap=true;navCanceled=false;
            trackTouches(e);
        }
        private void trackTouches(MotionEvent e){
            int count=0;
            for(int k=0;k<e.getPointerCount();k++){
                if(stylus(e,k)){navTap=false;continue;}
                count++;
                int id=e.getPointerId(k);float x=e.getX(k),y=e.getY(k);
                float[] origin=touchOrigins.get(id);
                if(origin==null)touchOrigins.put(id,new float[]{x,y});
                else if(Math.hypot(x-origin[0],y-origin[1])>dp(12))navTap=false;
            }
            navPeak=Math.max(navPeak,count);
            if(navPeak>3||e.getEventTime()-navStart>300)navTap=false;
            if((e.getFlags()&MotionEvent.FLAG_CANCELED)!=0){navTap=false;navCanceled=true;}
        }
        private boolean previewScheduled=false;
        private final Runnable previewFrame=new Runnable(){@Override public void run(){previewScheduled=false;if(pointer>=0&&!navigating)updatePreview();}};
        private final float density = getResources().getDisplayMetrics().density;
        CanvasView() { super(MainActivity.this); setBackgroundColor(0xfffaf9f4); }
        private Matrix decodeView(JSONObject data) throws JSONException {
            JSONObject v = data.getJSONObject("view"), o = v.getJSONObject("offset");
            float z=(float)v.getDouble("scale"), x=(float)o.getDouble("x"), y=(float)o.getDouble("y");
            Matrix m=new Matrix(); m.setValues(new float[]{z,0,x,0,z,y,0,0,1}); return m;
        }
        void reload() { clearHover();try { String text = nativeSceneUpdate(activeTool == null ? "" : activeTool,needsFullScene); if (text == null) throw new JSONException("No scene");
            JSONObject scene=new JSONObject(text);updateScene(scene);needsFullScene=false;
            String requested=scene.optString("requested_tool","");
            if(gestureTarget(requested)&&!requested.equals(activeTool)){
                activeTool=requested;temporaryTool=requested;JSONObject t=registeredTool(requested),group=t.optJSONObject("group");
                if(group!=null)lastVariant.put("group:"+group.optString("id"),requested);
                savePreferences();rebuildDock();
            }
            JSONObject nextStatus=scene.optJSONObject("interaction");
            if(!java.util.Objects.equals(nextStatus==null?null:nextStatus.toString(),interactionStatus==null?null:interactionStatus.toString())){interactionStatus=nextStatus;rebuildGuidance();}
            invalidate(); } catch (JSONException e) { resetScene();message("Scene rendering failed"); } }
        private String holdTool;
        private boolean holdGlobal;
        private int holdPointer=-1;
        private float holdX,holdY;
        private final Runnable contextHold=this::fireContextHold;
        private void cancelHold(){removeCallbacks(contextHold);holdPointer=-1;holdTool=null;}
        private void armHold(String id,MotionEvent e,int index){
            cancelHold();if(id==null)return;
            holdTool=id;holdGlobal=!stylus(e,index);holdPointer=e.getPointerId(index);holdX=e.getX(index);holdY=e.getY(index);
            postDelayed(contextHold,android.view.ViewConfiguration.getLongPressTimeout());
        }
        private void trackHold(MotionEvent e){
            if(holdPointer<0)return;
            int action=e.getActionMasked(),index=e.findPointerIndex(holdPointer);
            if(action==MotionEvent.ACTION_CANCEL||action==MotionEvent.ACTION_UP||action==MotionEvent.ACTION_POINTER_UP||action==MotionEvent.ACTION_POINTER_DOWN||index<0){cancelHold();return;}
            if(action==MotionEvent.ACTION_MOVE){
                float slop=android.view.ViewConfiguration.get(getContext()).getScaledTouchSlop();
                for(int h=0;h<e.getHistorySize();h++)if(Math.hypot(e.getHistoricalX(index,h)-holdX,e.getHistoricalY(index,h)-holdY)>slop){cancelHold();return;}
                if(Math.hypot(e.getX(index)-holdX,e.getY(index)-holdY)>slop)cancelHold();
            }
        }
        private void fireContextHold(){
            String id=holdTool;boolean global=holdGlobal;float x=holdX,y=holdY;cancelHold();
            if(id==null)return;
            try{
                String data=nativeContextMenu(id,x/density,y/density,global);
                JSONObject routed=data==null||data.equals("null")?new JSONObject().put("sections",new JSONArray()):new JSONObject(data);
                List<JSONObject> media=global?clipboardTargets():java.util.Collections.emptyList();
                if(routed.getJSONArray("sections").length()==0&&media.isEmpty())return;
                // A recognized hold consumes the provisional gesture.
                cancelGesture();
                performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS);
                MainActivity.this.showContextMenu(routed,media,x,y);
            }catch(JSONException e){message("Unable to open context menu");}
        }
        void cancelGesture() { cancelHold();dropEdited();clearHover();removeCallbacks(previewFrame);previewScheduled=false;navigating=false; pointer = -1; samples = new JSONArray(); preview.clear(); resetPreviewStream(); clearPreviewEdits(); previewView=null; invalidate(); }
        private void drawPaths(Canvas canvas,List<DrawPath> paths){drawPaths(canvas,paths,false,null);}
        private Bitmap imageBitmap(DrawPath d,Matrix objectMatrix,Matrix screenView){
            int[] size=imageDimensions.get(d.image);
            byte[] bytes=null;
            if(size==null){
                bytes=nativeAsset(d.image);
                if(bytes==null)return null;
                BitmapFactory.Options bounds=new BitmapFactory.Options();bounds.inJustDecodeBounds=true;
                BitmapFactory.decodeByteArray(bytes,0,bytes.length,bounds);
                if(bounds.outWidth<=0||bounds.outHeight<=0)return null;
                size=new int[]{bounds.outWidth,bounds.outHeight};imageDimensions.put(d.image,size);
            }
            int sample=ImageSampling.exportTier(size[0],size[1],2048);
            if(screenView!=null){
                // The renderer knows the viewport explicitly. Canvas.getMatrix
                // is not reliable on hardware-accelerated Android canvases.
                float[] edges={d.rect.width(),0,0,d.rect.height()};
                objectMatrix.mapVectors(edges);screenView.mapVectors(edges);
                sample=ImageSampling.viewportTier(size[0],size[1],Math.hypot(edges[0],edges[1])*density,Math.hypot(edges[2],edges[3])*density,2048);
            }
            String key=d.image+":"+sample;
            Bitmap bitmap=images.get(key);
            if(bitmap!=null)return bitmap;
            if(bytes==null)bytes=nativeAsset(d.image);
            if(bytes==null)return null;
            BitmapFactory.Options opts=new BitmapFactory.Options();opts.inSampleSize=sample;
            bitmap=BitmapFactory.decodeByteArray(bytes,0,bytes.length,opts);
            if(bitmap!=null)images.put(key,bitmap);
            return bitmap;
        }
        private void drawPointBatch(Canvas canvas,DrawPath d,Matrix objectMatrix,Matrix screenView){
            if(screenView==null||d.vertexSummary==null||d.points.length<2048){
                canvas.drawPoints(d.points,d.stroke);return;
            }
            // Bounds are in primitive-local coordinates. Include two device
            // pixels of conservative antialiasing margin under affine scale.
            Matrix combined=new Matrix();combined.setConcat(screenView,objectMatrix);
            Matrix inverse=new Matrix();
            if(!combined.invert(inverse)){canvas.drawPoints(d.points,d.stroke);return;}
            float[] axes={1,0,0,1};inverse.mapVectors(axes);
            float pad=d.stroke.getStrokeWidth()/2f+2f*Math.max(Math.abs(axes[0])+Math.abs(axes[2]),Math.abs(axes[1])+Math.abs(axes[3]))/density;
            android.graphics.Rect clip=new android.graphics.Rect();
            if(!canvas.getClipBounds(clip))return;
            int[] span=PreviewGeometry.visibleSpan(d.vertexSummary,d.points.length,clip.left,clip.top,clip.right,clip.bottom,pad);
            if(span[1]>0)canvas.drawPoints(d.points,span[0],span[1],d.stroke);
        }
        private void drawPaths(Canvas canvas,List<DrawPath> paths,boolean applyPreview,Matrix screenView){
            for (DrawPath d : paths) {
                if(applyPreview && (d.object==null?replaceOverlay:hiddenObjects.contains(d.object)))continue;
                Matrix matrix=applyPreview&&d.object!=null?objectTransforms.get(d.object):null;
                canvas.save(); canvas.concat(matrix==null?d.transform:matrix);
                if(d.bounds!=null&&canvas.quickReject(d.bounds,Canvas.EdgeType.AA)){canvas.restore();continue;}
                if(d.label!=null){
                    float y=d.labelY-(d.fill.ascent()+d.fill.descent())/2f;
                    float half=d.fill.measureText(d.label)/2f,pad=d.fill.getTextSize()*.25f;
                    Paint bg=new Paint(Paint.ANTI_ALIAS_FLAG);bg.setColor(0xeeffffff);
                    canvas.drawRoundRect(d.labelX-half-pad,y+d.fill.ascent()-pad,d.labelX+half+pad,y+d.fill.descent()+pad,pad,pad,bg);
                    canvas.drawText(d.label,d.labelX,y,d.fill);
                }else if(d.image!=null){
                    RectF clip=new RectF();if(canvas.getClipBounds()!=null)clip.set(canvas.getClipBounds());
                    if(RectF.intersects(clip,d.rect)){
                        Bitmap bitmap=imageBitmap(d,matrix==null?d.transform:matrix,screenView);
                        if(bitmap!=null)canvas.drawBitmap(bitmap,null,d.rect,bitmapFilter);
                    }
                }else if(d.mesh!=null){
                    canvas.drawVertices(Canvas.VertexMode.TRIANGLE_STRIP,d.mesh.length,d.mesh,0,null,0,d.meshColors,0,null,0,0,d.fill);
                }else if(d.points!=null&&d.stroke!=null){drawPointBatch(canvas,d,matrix==null?d.transform:matrix,screenView);}
                else{if(d.fill!=null)canvas.drawPath(d.path,d.fill);if(d.stroke!=null)canvas.drawPath(d.path,d.stroke);}
                canvas.restore();
            }
        }
        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            // Static content is composited once at the current viewport. A
            // live ink stroke only draws the cached background and its preview.
            boolean stable=hiddenObjects.isEmpty()&&objectTransforms.isEmpty()&&(previewView==null||previewView.equals(view));
            boolean cached=stable?drawRetained(canvas):(!hiddenObjects.isEmpty()&&drawHiddenPreview(canvas));
            if(!cached&&hiddenObjects.isEmpty()&&objectTransforms.isEmpty())cached=drawNavigationPreview(canvas);
            if(stable&&editedBitmap!=null)dropEdited();
            Matrix screenView=previewView==null?view:previewView;
            canvas.save();canvas.scale(density,density);canvas.concat(screenView);
            if(cached){if(!replaceOverlay)drawPaths(canvas,overlay,false,screenView);}
            else drawPaths(canvas,committed,true,screenView);
            drawPaths(canvas,preview,false,screenView);if(pointer<0&&!navigating)drawPaths(canvas,hover,false,screenView);canvas.restore();
        }
        private void sample(MotionEvent event,int pointer,int history) {
            if(samples.length()>=20000)return;
            try{
                JSONObject sample=PointerInput.sample(event,pointer,history,density);
                if(sample!=null)samples.put(sample);
            }catch(JSONException e){cancelGesture();}
        }
        private void schedulePreview(){if(!previewScheduled){previewScheduled=true;postOnAnimation(previewFrame);}}
        private void updatePreview() {
            try { JSONArray delta=new JSONArray();for(int i=previewSent;i<samples.length();i++)delta.put(samples.get(i));
                String text=nativePreview(gestureTool,delta.toString(),gestureEpoch,previewSent);clearPreviewEdits();if(text==null){resetPreviewStream();preview.clear();previewView=null;}else{
                previewSent=samples.length();
                JSONObject changes=new JSONObject(text);
                preview=decodeScene(changes,previewFrameState);if(!changes.optBoolean("retain_preview"))previewFrameState.clear();previewView=decodeView(changes);
                JSONArray hidden=changes.optJSONArray("hidden_objects");
                if(hidden!=null)for(int i=0;i<hidden.length();i++)hiddenObjects.add(hidden.getLong(i));
                replaceOverlay=changes.optBoolean("replace_overlay");
                JSONObject transforms=changes.optJSONObject("object_transforms");
                if(transforms!=null){
                    java.util.Iterator<String> keys=transforms.keys();
                    while(keys.hasNext()){
                        String id=keys.next();JSONArray m=transforms.getJSONArray(id);
                        Matrix matrix=new Matrix();
                        matrix.setValues(new float[]{(float)m.getDouble(0),(float)m.getDouble(2),(float)m.getDouble(4),(float)m.getDouble(1),(float)m.getDouble(3),(float)m.getDouble(5),0,0,1});
                        objectTransforms.put(Long.parseLong(id),matrix);
                    }
                }
            } }
            catch (JSONException e) { resetPreviewStream();preview.clear(); clearPreviewEdits(); previewView=null; }
            invalidate();
        }
        private boolean stylus(MotionEvent e,int index) { int type=e.getToolType(index);return type==MotionEvent.TOOL_TYPE_STYLUS || type==MotionEvent.TOOL_TYPE_ERASER; }
        private float[] focus(MotionEvent e,int skip) {
            int n=0;float x=0,y=0;
            for(int k=0;k<e.getPointerCount();k++)if(k!=skip&&!stylus(e,k)){x+=e.getX(k)/density;y+=e.getY(k)/density;n++;}
            if(n==0)return null;
            x/=n;y/=n;float span=0;
            for(int k=0;k<e.getPointerCount();k++)if(k!=skip&&!stylus(e,k))span+=(float)Math.hypot(e.getX(k)/density-x,e.getY(k)/density-y);
            return new float[]{x,y,n>1?span/n:0};
        }
        private void beginNav(MotionEvent e,int skip) {
            float[] p=focus(e,skip);if(p==null)return;
            navBase=new Matrix(previewView==null?view:previewView);navX=p[0];navY=p[1];navSpan=p[2];navigating=true;
        }
        private void updateNav(MotionEvent e) {
            float[] p=focus(e,-1);if(p==null)return;
            float[] m=new float[9];navBase.getValues(m);
            float z=m[0],next=navSpan>1&&p[2]>0?Math.max(.01f,Math.min(100f,z*p[2]/navSpan)):z;
            float ratio=next/z;
            previewView=new Matrix();previewView.setValues(new float[]{next,0,p[0]-(navX-m[2])*ratio,0,next,p[1]-(navY-m[5])*ratio,0,0,1});
            invalidate();
        }
        private void finishNav() {
            Matrix m=previewView==null?view:previewView;
            float[] v=new float[9];m.getValues(v);
            try{nativeView(new JSONObject().put("scale",v[0]).put("offset",new JSONObject().put("x",v[2]).put("y",v[5])).toString());}
            catch(JSONException ignored){}
            cancelGesture();reload();
        }
        private void startDrawing(MotionEvent event,int i){
            clearHover();pointer=event.getPointerId(i);
            gestureTool=stylus(event,i)?inputBindings.resolve(activeTool,MainActivity.this::gestureTarget):activeTool;
            samples=new JSONArray();preview.clear();gestureEpoch++;resetPreviewStream();
            penSequence=stylus(event,i);
            sample(event,i,-1);schedulePreview();armHold(gestureTool,event,i);
        }
        /** Translate only physical Android input into stable binding signals.
         * The generic router owns dispatch for every source. */
        private void updatePenSignals(MotionEvent event,boolean contact){
            int action=event.getActionMasked(),index=event.getActionIndex();
            boolean hasPen=false,inverted=false;
            for(int k=0;k<event.getPointerCount();k++){
                if(stylus(event,k)){
                    hasPen=true;
                    if(event.getToolType(k)==MotionEvent.TOOL_TYPE_ERASER&&contact&&
                        !((action==MotionEvent.ACTION_POINTER_UP||action==MotionEvent.ACTION_UP)&&k==index))inverted=true;
                }
            }
            if(!hasPen)return;
            int buttons=event.getButtonState();
            if(action==MotionEvent.ACTION_BUTTON_PRESS)buttons|=event.getActionButton();
            if(action==MotionEvent.ACTION_BUTTON_RELEASE)buttons&=~event.getActionButton();
            List<String> signals=new ArrayList<>();
            if(inverted)signals.add("stylus.inverted");
            if((buttons&MotionEvent.BUTTON_STYLUS_SECONDARY)!=0)signals.add("stylus.secondary");
            if((buttons&MotionEvent.BUTTON_STYLUS_PRIMARY)!=0)signals.add("stylus.primary");
            inputBindings.update(signals,pointer<0&&!navigating,MainActivity.this::gestureTarget,MainActivity.this::actionTarget,bindingSink);
        }
        @Override public boolean onHoverEvent(MotionEvent event){
            if(event.getActionMasked()==MotionEvent.ACTION_HOVER_EXIT){clearHover();return true;}
            updatePenSignals(event,false);
            if(pointer<0&&!navigating)scheduleHover(event.getX(),event.getY());
            return true;
        }
        @Override public boolean onGenericMotionEvent(MotionEvent event){
            int action=event.getActionMasked();
            if(action==MotionEvent.ACTION_BUTTON_PRESS||action==MotionEvent.ACTION_BUTTON_RELEASE){
                boolean hasPen=false;
                for(int k=0;k<event.getPointerCount();k++)hasPen|=stylus(event,k);
                if(hasPen){updatePenSignals(event,pointer>=0);return true;}
            }
            return super.onGenericMotionEvent(event);
        }
        @Override public boolean onTouchEvent(MotionEvent event) {
            int action = event.getActionMasked(), i = event.getActionIndex();
            trackHold(event);
            if(action==MotionEvent.ACTION_CANCEL){inputBindings.resetSignals();}
            else if((event.getFlags()&MotionEvent.FLAG_CANCELED)==0)updatePenSignals(event,true);
            if(action==MotionEvent.ACTION_DOWN){penSequence=false;startTouchSequence(event);}
            else trackTouches(event);
            boolean canceled=(event.getFlags()&MotionEvent.FLAG_CANCELED)!=0;
            // A stylus always wins over incidental touch, including when the
            // palm reached the screen first. Never commit a provisional finger stroke.
            if(action==MotionEvent.ACTION_POINTER_DOWN&&stylus(event,i)&&!penSequence){
                if(navigating){if(navTap){cancelGesture();}else finishNav();}
                else cancelGesture();
                if(activeTool!=null)startDrawing(event,i);
                return true;
            }
            if(navigating){
                if(action==MotionEvent.ACTION_CANCEL){cancelGesture();return true;}
                if(action==MotionEvent.ACTION_MOVE){updateNav(event);return true;}
                if(action==MotionEvent.ACTION_POINTER_DOWN){beginNav(event,-1);return true;}
                if(action==MotionEvent.ACTION_POINTER_UP){if(!navCanceled)beginNav(event,i);return true;}
                if(action==MotionEvent.ACTION_UP){
                    if(navCanceled){cancelGesture();return true;}
                    if(navTap&&navPeak>=2){
                        cancelGesture();
                        if(navPeak==2)performUndo();else if(navPeak==3&&nativeRedo())changed();
                    }else finishNav();
                    return true;
                }
                return true;
            }
            if(action==MotionEvent.ACTION_POINTER_DOWN && pointer>=0){
                int original=event.findPointerIndex(pointer);
                if(original>=0 && !stylus(event,original) && !stylus(event,i)){cancelGesture();beginNav(event,-1);return true;}
            }
            if (action == MotionEvent.ACTION_DOWN) {
                if(!fingerDraw && !stylus(event,i)){
                    // Interactive canvas affordances remain touchable even
                    // when finger drawing is disabled. Other touch pans.
                    if(activeTool==null||!nativeControlHit(activeTool,event.getX(i)/density,event.getY(i)/density)){clearHover();beginNav(event,-1);armHold(activeTool,event,i);return true;}
                }
                if (activeTool == null) return false;
                startDrawing(event,i);
                return true;
            }
            if (pointer < 0) return true;
            if (action == MotionEvent.ACTION_CANCEL) { cancelGesture(); return true; }
            if (action == MotionEvent.ACTION_POINTER_DOWN) return true;
            int index = event.findPointerIndex(pointer);
            if (index < 0) { cancelGesture(); return true; }
            if (action == MotionEvent.ACTION_MOVE) {
                for (int h = 0; h < event.getHistorySize(); h++) sample(event,index,h);
                sample(event,index,-1); schedulePreview(); return true;
            }
            if ((action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP) && event.getPointerId(i) == pointer) {
                if(canceled){cancelGesture();return true;}
                sample(event,i,-1);
                boolean ok = samples.length() >= 1 && nativeCommit(gestureTool, samples.toString());
                cancelGesture(); if (ok) changed(); else message("Tool could not complete the gesture"); return true;
            }
            return true;
        }
    }
}
