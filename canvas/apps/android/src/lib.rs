//! Android composition root and C ABI. The platform frontend consumes only
//! gesture descriptors and render primitives; object behavior stays in plugins.
use canvas_core::{Document, Editor, Object, PathCommand, PointerSample, Primitive, Result, Scene, Transform};
use serde_json::{json, Value};
use std::collections::{BTreeMap,BTreeSet};
use std::{ffi::{c_char, CStr, CString}, path::PathBuf, panic::{catch_unwind, AssertUnwindSafe}, sync::Mutex};

struct Session {
    editor: Editor,
    file: PathBuf,
    dirty: bool,
    published:BTreeMap<u64,Object>,
    live:Option<LivePreview>,
}

struct LivePreview{epoch:i64,tool:String,samples:Vec<PointerSample>,history:Option<canvas_core::PreviewHistory>,scene:Option<Scene>}
impl Session {
    fn open(file: PathBuf) -> Result<Self> {
        let document = if file.exists() { canvas_core::load(&file)? } else { Document::default() };
        let contributions = canvas_standard::contributions()?;
        Ok(Self {
            editor: Editor::new(document, contributions)?,
            dirty: !file.exists(),
            published:BTreeMap::new(),live:None,
            file,
        })
    }
    fn commit(&mut self, id: &str, samples: &[PointerSample]) -> Result<()> {
        let live=self.live.take();
        let history=live.as_ref().filter(|l|l.tool==id&&samples.starts_with(&l.samples)).and_then(|l|l.history.as_ref());
        self.dirty |= self.editor.apply_gesture_incremental(id,self.editor.active_layer(),samples,history)?;
        Ok(())
    }
    fn scene_update(&mut self,id:&str,reset:bool)->Result<Value>{
        if reset{self.published.clear();}
        let requested=self.editor.take_requested_tool();
        let id=requested.as_deref().unwrap_or(id);
        let visible:Vec<_>=self.editor.visible_objects().collect();
        let order:Vec<_>=visible.iter().map(|o|o.id).collect();
        let changed:BTreeSet<_>=visible.iter().filter(|o|self.published.get(&o.id).is_none_or(|p|!p.same_render(o))).map(|o|o.id).collect();
        let mut scene=self.editor.render_subset(&changed)?;
        scene.groups.push((Transform::default(),self.editor.overlay(id)?,None));
        let mut value=scene_json(scene);
        value["order"]=json!(order);
        value["requested_tool"]=json!(requested);
        value["view"]=serde_json::to_value(self.editor.view())?;
        value["interaction"]=serde_json::to_value(self.editor.interaction_status(id)?)?;
        let live:BTreeSet<_>=self.editor.document().objects().iter().map(|o|o.id).collect();
        value["live_ids"]=json!(live);
        self.published.retain(|id,_|live.contains(id));
        self.published.extend(visible.into_iter().map(|o|(o.id,o.clone())));
        Ok(value)
    }
    fn save(&mut self) -> Result<()> {
        if self.dirty { canvas_core::save(&self.file, self.editor.document())?; self.dirty=false; }
        Ok(())
    }
}
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
// Serialize disk writers and notebook changes, but never hold the editor
// lock during routine SQLite serialization or writes.
static SAVE_LOCK:Mutex<()>=Mutex::new(());
fn session<T>(f: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
    let mut guard = SESSION.lock().map_err(|_| "session poisoned")?;
    f(guard.as_mut().ok_or("no open document")?)
}
fn log_error(message:&str){
    #[cfg(target_os="android")]
    {
        extern "C" {fn __android_log_write(priority:i32,tag:*const c_char,text:*const c_char)->i32;}
        if let Ok(message)=CString::new(message){unsafe{__android_log_write(6,b"PhenixCanvas\0".as_ptr().cast(),message.as_ptr());}}
    }
    #[cfg(not(target_os="android"))]
    eprintln!("PhenixCanvas: {message}");
}
fn guard<T>(fallback: T, f: impl FnOnce() -> Result<T>) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v))=>v,
        Ok(Err(e))=>{log_error(&e.to_string());fallback}
        Err(_)=>{log_error("panic across native boundary");fallback}
    }
}
/// SAFETY: the caller supplies a valid NUL-terminated string for this call.
unsafe fn string(ptr: *const c_char) -> Result<String> {
    if ptr.is_null() { return Err("null input".into()); }
    Ok(unsafe { CStr::from_ptr(ptr) }.to_str()?.to_owned())
}
fn result_string(f: impl FnOnce() -> Result<Value>) -> *mut c_char {
    guard(std::ptr::null_mut(), || Ok(CString::new(serde_json::to_string(&f()?)?)?.into_raw()))
}
fn compact_points(commands:&[PathCommand])->bool{
    !commands.is_empty()&&commands.len()%2==0&&commands.chunks_exact(2).all(|c|{
        matches!(c,[PathCommand::Move(a),PathCommand::Line(b)] if (a.x-b.x).hypot(a.y-b.y)<=0.00101)
    })
}
fn stroke_json(stroke:&Option<canvas_core::Stroke>)->Value{
    stroke.as_ref().map_or(Value::Null,|s|json!({"color":[s.color.0,s.color.1,s.color.2],"width":s.width,"opacity":s.opacity}))
}
fn point_json(commands:&[PathCommand])->Vec<f64>{
    commands.chunks_exact(2).flat_map(|c|match c[0]{PathCommand::Move(p)=>[p.x,p.y],_=>unreachable!()}).collect()
}
fn command_json(commands:&[PathCommand])->Vec<Value>{
    commands.iter().map(|c|match *c{
        PathCommand::Move(p)=>json!(["M",p.x,p.y]),
        PathCommand::Line(p)=>json!(["L",p.x,p.y]),
        PathCommand::Cubic(a,b,c)=>json!(["C",a.x,a.y,b.x,b.y,c.x,c.y]),
        PathCommand::Close=>json!(["Z"]),
    }).collect()
}
fn ribbon_json(sections:&[canvas_core::RibbonSection])->Vec<f64>{
    sections.iter().flat_map(|s|[s.left.x,s.left.y,s.right.x,s.right.y,s.opacity]).collect()
}
fn primitive_json(p:&Primitive)->Value{
    match p{
        Primitive::OverlayLabel{position,text,size,color}=>json!({"label":text,"position":[position.x,position.y],"size":size,"color":[color.0,color.1,color.2]}),
        Primitive::Image{asset,rect}=>json!({"image":asset,"rect":rect}),
        Primitive::Ribbon{sections,color}=>json!({"ribbon":ribbon_json(sections),"color":[color.0,color.1,color.2]}),
        Primitive::Path{commands,fill,stroke}=>{
            let stroke_value=stroke_json(stroke);
            if fill.is_none()&&stroke.is_some()&&compact_points(commands){
                json!({"points":point_json(commands),"fill":null,"stroke":stroke_value})
            }else{
                json!({"commands":command_json(commands),"fill":fill.map(|c|[c.0,c.1,c.2]),"stroke":stroke_value})
            }
        }
    }
}
fn scene_json(scene:Scene)->Value{
    preview_scene_json(&scene,None)
}
fn prefix_len<T:PartialEq>(a:&[T],b:&[T])->usize{
    a.iter().zip(b).take_while(|(a,b)|a==b).count()
}
/// A patch replaces a complete primitive or retains an exact sequence prefix
/// and sends the new suffix. Sequence units match the wire array, not samples.
/// No brush or tool identity is involved.
fn primitive_patch(p:&Primitive,previous:Option<&Primitive>)->Value{
    if let Some(old)=previous{
        if old==p{return json!({"reuse":true});}
        match (p,old){
            (Primitive::Ribbon{sections,color},Primitive::Ribbon{sections:before,..})=>{
                let keep=prefix_len(sections,before);
                if keep>=8{return json!({"keep":keep*5,"ribbon":ribbon_json(&sections[keep..]),"color":[color.0,color.1,color.2]});}
            }
            (Primitive::Path{commands,fill,stroke},Primitive::Path{commands:before,fill:old_fill,stroke:old_stroke})=>{
                let compact=fill.is_none()&&stroke.is_some()&&compact_points(commands);
                let old_compact=old_fill.is_none()&&old_stroke.is_some()&&compact_points(before);
                let keep=prefix_len(commands,before);
                if compact&&old_compact&&keep>=16{
                    let keep=keep/2*2;
                    return json!({"keep":keep,"points":point_json(&commands[keep..]),"fill":null,"stroke":stroke_json(stroke)});
                }
                if !compact&&!old_compact&&keep>=8{
                    return json!({"keep":keep,"commands":command_json(&commands[keep..]),"fill":fill.map(|c|[c.0,c.1,c.2]),"stroke":stroke_json(stroke)});
                }
            }
            _=>{}
        }
    }
    primitive_json(p)
}
fn preview_scene_json(scene:&Scene,previous:Option<&Scene>)->Value{
    let groups:Vec<_>=scene.groups.iter().enumerate().map(|(i,(transform,primitives,object))|{
        let old=previous.and_then(|s|s.groups.get(i)).filter(|(t,_,o)|t==transform&&o==object);
        let paths:Vec<_>=primitives.iter().enumerate().map(|(j,p)|primitive_patch(p,old.and_then(|(_,paths,_)|paths.get(j)))).collect();
        json!({"transform":transform.0,"paths":paths,"object":object})
    }).collect();
    json!({"groups":groups,"unavailable":scene.unavailable})
}
fn preview_cost(scene:&Scene)->usize{
    scene.groups.iter().flat_map(|(_,p,_)|p).fold(0usize,|total,p|total.saturating_add(match p{
        Primitive::Ribbon{sections,..}=>sections.len().saturating_mul(5),
        Primitive::Path{commands,..}=>commands.len().saturating_mul(7),
        Primitive::OverlayLabel{text,..}=>text.len().saturating_add(16),
        Primitive::Image{..}=>16,
    }))
}
/// # Safety
/// path must be a valid NUL-terminated UTF-8 string for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_open(path: *const c_char) -> bool {
    guard(false, || {
        let path=PathBuf::from(unsafe { string(path) }?);
        let _save=SAVE_LOCK.lock().map_err(|_|"save lock poisoned")?;
        let mut session=SESSION.lock().map_err(|_| "session poisoned")?;
        if let Some(old)=session.as_mut() { old.save()?; }
        let mut opened=Session::open(path)?;
        if let Some(old)=session.as_ref(){opened.editor.set_clipboard(old.editor.clipboard().cloned());}
        *session = Some(opened);
        Ok(true)
    })
}
#[no_mangle]
pub extern "C" fn canvas_tools() -> *mut c_char {
    result_string(|| session(|s| {
        let contributions = s.editor.contributions();
        let tools: Vec<_> = contributions.tools().map(|g| json!({"id":g.id(),"label":g.label(),"icon":g.icon(),"group":g.group(),"gesture":g.gesture().is_some(),"file_input":g.file_input(),"menu":g.has_menu()})).collect();
        let workspaces: Vec<_> = contributions.workspaces().collect();
        let bindings:Vec<_>=canvas_standard::DEFAULT_INPUT_BINDINGS.iter().map(|(source,mode,target)|
            json!({"source":source,"mode":mode,"target":target})).collect();
        Ok(json!({"tools":tools, "workspaces":workspaces, "default_workspaces":canvas_standard::DEFAULT_WORKSPACES,"default_shortcuts":canvas_standard::DEFAULT_SHORTCUTS,"previous_default_workspaces":canvas_standard::PREVIOUS_DEFAULT_WORKSPACES,"default_input_bindings":bindings}))
    }))
}
/// # Safety
/// id must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_scene(id: *const c_char) -> *mut c_char {
    result_string(|| {
        let id=unsafe { string(id) }?;
        session(|s| {
            let mut scene=s.editor.render()?;
            scene.groups.push((Transform::default(),s.editor.overlay(&id)?,None));
            let mut value=scene_json(scene);
            value["view"]=serde_json::to_value(s.editor.view())?;
            value["print_regions"]=serde_json::to_value(s.editor.print_regions()?)?;
            value["interaction"]=serde_json::to_value(s.editor.interaction_status(&id)?)?;
            Ok(value)
        })
    })
}
/// # Safety
/// id must point to a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_scene_update(id:*const c_char,reset:bool)->*mut c_char{
    result_string(||{let id=unsafe{string(id)}?;session(|s|s.scene_update(&id,reset))})
}
/// # Safety
/// id must point to a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_hover(id:*const c_char,x:f64,y:f64)->*mut c_char{
    result_string(||{
        let id=unsafe{string(id)}?;
        session(|s|{
            let at=canvas_core::Point::new(x,y);
            let paths=s.editor.hover_overlay(&id,at)?;
            Ok(scene_json(Scene{groups:vec![(Transform::default(),paths,None)],unavailable:vec![]}))
        })
    })
}
/// # Safety
/// id must point to a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_control_hit(id:*const c_char,x:f64,y:f64)->bool{
    guard(false,||{let id=unsafe{string(id)}?;session(|s|s.editor.touch_target(&id,canvas_core::Point::new(x,y)))})
}
/// # Safety
/// Both pointers must be valid NUL-terminated UTF-8 strings for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_preview(id: *const c_char, samples: *const c_char,epoch:i64,start:usize) -> *mut c_char {
    result_string(|| {
        let id = unsafe { string(id) }?;
        let samples: Vec<PointerSample> = serde_json::from_str(&unsafe { string(samples) }?)?;
        session(|s| {
            if start==0{
                s.live=Some(LivePreview{epoch,tool:id.clone(),samples:vec![],history:None,scene:None});
            }
            let live=s.live.as_mut().filter(|l|l.epoch==epoch&&l.tool==id&&start<=l.samples.len()).ok_or("invalid preview stream")?;
            if start!=live.samples.len(){live.history=None;live.scene=None;}
            live.samples.truncate(start);live.samples.extend(samples);
            let preview=s.editor.preview_incremental(&id,&live.samples,live.history.as_ref())?;
            live.history=Some(canvas_core::PreviewHistory::from_preview(live.samples.len(),&preview));
            let mut groups:Vec<_>=preview.groups.into_iter().map(|(t,p)|(t,p,None)).collect();
            groups.push((Transform::default(),preview.paths,None));
            let scene=Scene{groups,unavailable:vec![]};
            let mut value=preview_scene_json(&scene,live.scene.as_ref());
            // A bounded, disposable transport cache; exceptionally large
            // previews remain independent full frames.
            let retain=preview_cost(&scene)<=500_000;
            live.scene=if retain{Some(scene)}else{None};
            value["retain_preview"]=json!(retain);
            value["view"]=serde_json::to_value(preview.view)?;
            value["hidden_objects"]=serde_json::to_value(preview.hidden_objects)?;
            value["object_transforms"]=serde_json::to_value(preview.object_transforms)?;
            value["replace_overlay"]=json!(preview.replace_overlay);
            Ok(value)
        })
    })
}
/// # Safety
/// Both pointers must be valid NUL-terminated UTF-8 strings for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_commit(id: *const c_char, samples: *const c_char) -> bool {
    guard(false, || {
        let id = unsafe { string(id) }?;
        let samples: Vec<PointerSample> = serde_json::from_str(&unsafe { string(samples) }?)?;
        session(|s| { s.commit(&id, &samples)?; Ok(true) })
    })
}
#[no_mangle]
pub extern "C" fn canvas_undo() -> bool { guard(false, || session(|s| { s.live=None;let changed=s.editor.undo(); s.dirty|=changed; Ok(changed) })) }
#[no_mangle]
pub extern "C" fn canvas_redo() -> bool { guard(false, || session(|s| { s.live=None;let changed=s.editor.redo(); s.dirty|=changed; Ok(changed) })) }
#[no_mangle]
pub extern "C" fn canvas_save() -> bool {
    guard(false,||{
        let _save=SAVE_LOCK.lock().map_err(|_|"save lock poisoned")?;
        let snapshot=session(|s|{
            if !s.dirty{return Ok(None);}
            s.dirty=false;
            Ok(Some((s.file.clone(),s.editor.document().clone())))
        })?;
        if let Some((path,document))=snapshot{
            if let Err(e)=canvas_core::save(&path,&document){
                session(|s|{s.dirty=true;Ok(())})?;
                return Err(e);
            }
        }
        Ok(true)
    })
}
/// # Safety
/// ptr must have been returned by one of the string functions above and not freed yet.
#[no_mangle]
pub unsafe extern "C" fn canvas_free_string(ptr: *mut c_char) {
    if !ptr.is_null() { drop(unsafe { CString::from_raw(ptr) }); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas_core::Point;
    #[test]
    fn scene_updates_only_render_changed_objects() -> Result<()>{
        let mut s=Session::open(std::env::temp_dir().join(format!("canvas-delta-test-{}.canvas",std::process::id())))?;
        let samples=[PointerSample::new(Point::new(10.,20.),0.4),PointerSample::new(Point::new(30.,40.),0.8)];
        for i in 1..=256{
            s.commit(canvas_ink::TOOL,&samples)?;
            let update=s.scene_update(canvas_ink::TOOL,false)?;
            assert_eq!(update["order"].as_array().unwrap().len(),i);
            assert_eq!(update["groups"].as_array().unwrap().len(),2);
        }
        assert_eq!(s.scene_update(canvas_ink::TOOL,false)?["groups"].as_array().unwrap().len(),1);
        assert!(s.editor.undo());
        let update=s.scene_update(canvas_ink::TOOL,false)?;
        assert_eq!(update["order"].as_array().unwrap().len(),255);
        assert_eq!(update["groups"].as_array().unwrap().len(),1);
        assert!(s.editor.redo());
        assert_eq!(s.scene_update(canvas_ink::TOOL,false)?["groups"].as_array().unwrap().len(),2);
        assert_eq!(s.scene_update(canvas_ink::TOOL,true)?["groups"].as_array().unwrap().len(),257);
        Ok(())
    }
    #[test]
    fn round_cap_microsegments_use_compact_wire_points(){
        let stroke=canvas_core::Stroke{color:canvas_core::Color(1,2,3),width:0.5,opacity:0.4};
        let commands=vec![PathCommand::Move(Point::new(1.,2.)),PathCommand::Line(Point::new(1.001,2.)),PathCommand::Move(Point::new(3.,4.)),PathCommand::Line(Point::new(3.,4.001))];
        let scene=Scene{groups:vec![(Transform::default(),vec![Primitive::Path{commands,fill:None,stroke:Some(stroke)}],None)],unavailable:vec![]};
        let wire=scene_json(scene);let p=&wire["groups"][0]["paths"][0];
        assert_eq!(p["points"],json!([1.,2.,3.,4.]));assert!(p.get("commands").is_none());
    }
    fn restore_frame(mut patch:Value,old:&Value)->Value{
        for (g,group) in patch["groups"].as_array_mut().unwrap().iter_mut().enumerate(){
            for (p,path) in group["paths"].as_array_mut().unwrap().iter_mut().enumerate(){
                let before=&old["groups"][g]["paths"][p];
                if path["reuse"]==json!(true){*path=before.clone();continue;}
                if let Some(keep)=path.get("keep").and_then(Value::as_u64){
                    let key=["ribbon","points","commands"].into_iter().find(|k|path.get(*k).is_some()).unwrap();
                    let mut data=before[key].as_array().unwrap()[..keep as usize].to_vec();
                    data.append(path[key].as_array_mut().unwrap());
                    path[key]=json!(data);
                    path.as_object_mut().unwrap().remove("keep");
                }
            }
        }
        patch
    }
    fn preview_scene(editor:&Editor,tool:&str,samples:&[PointerSample])->Result<Scene>{
        let p=editor.preview(tool,samples)?;
        let mut groups:Vec<_>=p.groups.into_iter().map(|(t,p)|(t,p,None)).collect();
        groups.push((Transform::default(),p.paths,None));
        Ok(Scene{groups,unavailable:vec![]})
    }
    #[test]
    fn preview_wire_deltas_reconstruct_full_frames()->Result<()>{
        let editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
        let samples:Vec<_>=(0..160).map(|i|{
            let x=i as f64*2.;
            PointerSample::new(Point::new(x,20.+(x/9.).sin()*8.),0.2+(i%11) as f64*0.06)
        }).collect();
        for tool in [canvas_ink::TOOL,canvas_ink::FINELINER,canvas_ink::PENCIL,canvas_ink::GREASE_PENCIL,canvas_geometry::TOOL]{
            let mut previous=None;
            let mut wire=json!({});
            for n in [1,2,20,50,100,160,160,90,150]{
                let scene=preview_scene(&editor,tool,&samples[..n])?;
                let patch=preview_scene_json(&scene,previous.as_ref());
                let full=preview_scene_json(&scene,None);
                wire=restore_frame(patch,&wire);
                assert_eq!(wire,full,"{tool} {n}");
                previous=Some(scene);
            }
        }
        Ok(())
    }
    #[test]
    fn preview_patch_requires_matching_group_and_encoding(){
        let stroke=canvas_core::Stroke{color:canvas_core::Color(1,2,3),width:1.,opacity:1.};
        let commands:Vec<_>=(0..64).flat_map(|i|[PathCommand::Move(Point::new(i as f64,0.)),PathCommand::Line(Point::new(i as f64+0.001,0.))]).collect();
        let path=|commands|Primitive::Path{commands,fill:None,stroke:Some(stroke.clone())};
        let old=Scene{groups:vec![(Transform::default(),vec![path(commands.clone())],None)],unavailable:vec![]};
        let mut next=commands.clone();
        next.push(PathCommand::Move(Point::new(100.,0.)));
        next.push(PathCommand::Line(Point::new(101.,0.)));
        let new=Scene{groups:vec![(Transform::default(),vec![path(next)],None)],unavailable:vec![]};
        let patch=preview_scene_json(&new,Some(&old));
        assert!(patch["groups"][0]["paths"][0].get("keep").is_none());
        let moved=Scene{groups:vec![(Transform::translation(Point::new(5.,0.)),vec![path(commands)],None)],unavailable:vec![]};
        assert!(preview_scene_json(&moved,Some(&old))["groups"][0]["paths"][0].get("reuse").is_none());
    }
    #[test]
    #[ignore="release-mode speed reference"]
    fn preview_wire_speed_reference()->Result<()>{
        use std::{hint::black_box,time::Instant};
        let editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
        let samples:Vec<_>=(0..1024).map(|i|{
            let x=i as f64*1.2;
            PointerSample::new(Point::new(x,20.+(x/9.).sin()*8.),0.2+(i%11) as f64*0.06)
        }).collect();
        for (tool,label) in [(canvas_ink::TOOL,"ribbon"),(canvas_ink::FINELINER,"path"),(canvas_ink::PENCIL,"pigment")]{
            let old=preview_scene(&editor,tool,&samples[..1023])?;
            let scene=preview_scene(&editor,tool,&samples)?;
            let baseline=preview_scene_json(&scene,None);
            let delta=preview_scene_json(&scene,Some(&old));
            assert_eq!(restore_frame(delta.clone(),&preview_scene_json(&old,None)),baseline);
            for (mode,previous) in [("delta",Some(&old)),("full",None)]{
                let iterations=30;
                let bytes=preview_scene_json(&scene,previous).to_string().len();
                let start=Instant::now();
                for _ in 0..iterations{black_box(preview_scene_json(&scene,previous).to_string());}
                println!("canvas_bench scenario=preview_wire_{label}_{mode} samples=1024 iterations={iterations} bytes={bytes} ns_per_op={}",start.elapsed().as_nanos()/iterations as u128);
            }
        }
        Ok(())
    }
    #[test]
    fn composed_gestures_use_same_scene() -> Result<()> {
        let mut s = Session::open(std::env::temp_dir().join(format!("canvas-gesture-test-{}.canvas", std::process::id())))?;
        let samples = [PointerSample::new(Point::new(10., 20.),0.4), PointerSample::new(Point::new(30., 40.),0.8)];
        for id in [canvas_ink::TOOL, canvas_geometry::TOOL] {
            assert!(!s.editor.preview(id,&samples)?.paths.is_empty());
            s.commit(id, &samples)?;
        }
        assert_eq!(s.editor.document().objects().len(), 2);
        assert_eq!(scene_json(s.editor.render()?) ["groups"].as_array().unwrap().len(), 2);
        assert!(s.editor.undo());
        assert!(s.editor.redo());
        Ok(())
    }
}

#[no_mangle]
pub unsafe extern "C" fn canvas_action(id:*const c_char,input:*const c_char)->bool {
    guard(false,||{
        let id=unsafe{string(id)}?;
        let input=serde_json::from_str(&unsafe{string(input)}?)?;
        session(|s|{s.live=None;s.dirty|=s.editor.apply(&id,s.editor.active_layer(),input)?; Ok(true)})
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_view(input:*const c_char)->bool {
    guard(false,||{
        let view=serde_json::from_str(&unsafe{string(input)}?)?;
        session(|s|{s.live=None;s.editor.set_view(view)?; Ok(true)})
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_export(path:*const c_char)->bool {
    guard(false,||{
        let path=unsafe{string(path)}?;
        session(|s|{canvas_core::save(path,s.editor.document())?; Ok(true)})
    })
}

#[no_mangle]
pub extern "C" fn canvas_asset_len(id:u64)->usize{
    guard(0,||session(|s|Ok(s.editor.document().asset(id).ok_or("missing asset")?.bytes.len())))
}
/// Caller provides a writable buffer of exactly len bytes.
#[no_mangle]
pub unsafe extern "C" fn canvas_asset_copy(id:u64,dst:*mut u8,len:usize)->bool{
    guard(false,||session(|s|{
        let bytes=&s.editor.document().asset(id).ok_or("missing asset")?.bytes;
        if dst.is_null()||bytes.len()!=len{return Ok(false);}
        unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),dst,len);}
        Ok(true)
    }))
}

/// # Safety
/// id must be valid NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn canvas_context_menu(id:*const c_char,x:f64,y:f64,global:bool)->*mut c_char{
    result_string(||{let id=unsafe{string(id)}?;session(|s|Ok(serde_json::to_value(s.editor.routed_context_menu(&id,canvas_core::Point::new(x,y),global)?)?))})
}
#[no_mangle]
pub unsafe extern "C" fn canvas_menu(id:*const c_char)->*mut c_char{
    result_string(||{let id=unsafe{string(id)}?;session(|s|{
        let mut menu=serde_json::to_value(s.editor.menu(&id)?)?;
        if let Some(rows)=s.editor.row_panel(&id)?{menu["rows_panel"]=serde_json::to_value(rows)?;}
        if let Some(panel)=s.editor.parameter_panel(&id)?{
            menu["panel"]=serde_json::to_value(panel)?;
        }
        Ok(menu)
    })})
}
