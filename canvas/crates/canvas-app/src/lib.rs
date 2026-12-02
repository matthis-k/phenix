//! Shared application composition root and C ABI. The platform frontend consumes only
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
    published_revision:Option<u64>,
    published_order:Vec<u64>,
    published_live:Vec<u64>,
    live:Option<LivePreview>,
    invocation:Option<(String,Value)>,
    contact_rendering:bool,
}

struct LivePreview{epoch:i64,tool:String,samples:Vec<PointerSample>,history:Option<canvas_core::PreviewHistory>,wire:Option<Scene>,contacts:BTreeMap<Option<u64>,ContactHistory>}
impl Session {
    fn open(file: PathBuf) -> Result<Self> {
        let document = if file.exists() { canvas_core::load(&file)? } else { Document::default() };
        let contributions = canvas_standard::contributions()?;
        Ok(Self {
            editor: Editor::new(document, contributions)?,
            dirty: !file.exists(),
            published:BTreeMap::new(),published_revision:None,published_order:vec![],published_live:vec![],live:None,invocation:None,contact_rendering:false,
            file,
        })
    }
    fn commit(&mut self, id: &str, samples: &[PointerSample]) -> Result<()> {
        let live=self.live.take();
        let history=live.as_ref().filter(|l|l.tool==id&&samples.starts_with(&l.samples)).and_then(|l|l.history.as_ref());
        let invocation=self.invocation.take().filter(|(tool,_)|tool==id).map_or(Value::Null,|(_,v)|v);
        self.dirty |= self.editor.with_gesture_settings(id,&invocation,|editor|
            editor.apply_gesture_incremental(id,editor.active_layer(),samples,history))?;
        Ok(())
    }
    fn scene_update(&mut self,id:&str,reset:bool)->Result<Value>{
        self.scene_delta(id,reset,false)
    }
    /// Compact consumers omit the order/live arrays when the committed
    /// document revision has not changed. Legacy full-array consumers can
    /// still avoid walking the objects by reading the cached metadata.
    fn scene_delta(&mut self,id:&str,reset:bool,compact:bool)->Result<Value>{
        self.scene_delta_with(id,reset,compact,&mut None)
    }
    fn scene_delta_with(&mut self,id:&str,reset:bool,compact:bool,buffer:&mut Option<Vec<f64>>)->Result<Value>{
        let requested=self.editor.take_requested_tool();
        let id=requested.as_deref().unwrap_or(id);
        let revision=self.editor.document_revision();
        let unchanged=!reset&&self.published_revision==Some(revision);
        if reset{self.published.clear();self.published_revision=None;}
        let mut scene=Scene::default();
        let mut contacts=Vec::new();
        if !unchanged{
            let visible:Vec<_>=self.editor.visible_objects().collect();
            let order:Vec<_>=visible.iter().map(|o|o.id).collect();
            // A contiguous revision can consume the authoritative changes.
            // A skipped revision/reset still compares the retained snapshot.
            let changes=self.editor.last_changes().filter(|c|!reset&&!c.layers_changed&&Some(c.from_revision)==self.published_revision&&c.to_revision==revision);
            let changed:BTreeSet<_>=if let Some(c)=changes{
                let ids=c.render_ids();
                visible.iter().filter(|o|ids.contains(&o.id)||self.published.get(&o.id).is_none_or(|p|p.layer!=o.layer)).map(|o|o.id).collect()
            }else{
                visible.iter().filter(|o|self.published.get(&o.id).is_none_or(|p|!p.same_render(o)||p.layer!=o.layer)).map(|o|o.id).collect()
            };
            let mut portable=changed.clone();
            if self.contact_rendering&&buffer.is_some(){
                for o in visible.iter().filter(|o|changed.contains(&o.id)){
                    if let Some(mesh)=self.editor.contributions().contact_segments(o)?{
                        portable.remove(&o.id);contacts.push((o.transform,mesh,Some(o.id)));
                    }
                }
            }
            scene=self.editor.render_subset(&portable)?;
            let live:BTreeSet<_>=self.editor.document().objects().iter().map(|o|o.id).collect();
            // A hidden object is not synchronized. Drop its published identity
            // so a later visibility change always sends its current geometry.
            let visible_ids:BTreeSet<_>=order.iter().copied().collect();
            self.published.retain(|id,_|visible_ids.contains(id));
            self.published.extend(visible.into_iter().filter(|o|changed.contains(&o.id)).map(|o|(o.id,o.clone())));
            self.published_order=order;
            self.published_live=live.into_iter().collect();
        }
        // Overlay and interaction state may change even on an unchanged
        // document. Always regenerate those; never reuse a stale overlay.
        let overlay=self.editor.overlay(id);
        let interaction=self.editor.interaction_status(id);
        if overlay.is_err()||interaction.is_err(){
            // No delta reached the consumer; force a complete retry.
            self.published.clear();self.published_revision=None;
        }
        scene.groups.push((Transform::default(),overlay?,None));
        let mut value=scene_wire_with(&scene,None,buffer);
        if let Some(groups)=value["groups"].as_array_mut(){
            groups.extend(contacts.into_iter().map(|(t,m,id)|contact_group(t,&m,id,None,buffer).0));
        }
        attach_coverage_policy(&self.editor,&mut value);
        if !compact||!unchanged{
            value["order"]=json!(self.published_order);
            value["live_ids"]=json!(self.published_live);
            value["layer_order"]=json!(self.editor.document().layers().iter().filter(|l|l.visible).map(|l|l.id).collect::<Vec<_>>());
        }
        value["requested_tool"]=json!(requested);
        value["view"]=serde_json::to_value(self.editor.view())?;
        value["interaction"]=serde_json::to_value(interaction?)?;
        self.published_revision=Some(revision);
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
// Errors are local to the synchronous native caller. No shared global
// error slot across UI, saving and render threads.
thread_local! {
    static LAST_NATIVE_ERROR:std::cell::RefCell<Option<String>>=const{std::cell::RefCell::new(None)};
}
fn clear_native_error(){LAST_NATIVE_ERROR.with(|v|*v.borrow_mut()=None);}
#[no_mangle]
pub extern "C" fn canvas_take_error()->*mut c_char{
    LAST_NATIVE_ERROR.with(|v|v.borrow_mut().take().and_then(|s|CString::new(s).ok())
        .map_or(std::ptr::null_mut(),CString::into_raw))
}
fn log_error(message:&str){
    LAST_NATIVE_ERROR.with(|v|*v.borrow_mut()=Some(message.to_owned()));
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
mod construction_scenarios;
// Composed workflows complement plugin-owned scenarios, without adding
// a runtime tool or a separate rendering path.
fn gallery_cases(tool:&dyn canvas_core::Tool)->Result<Vec<canvas_core::ToolScenario>>{
    let mut cases=tool.scenarios()?;
    if tool.id()==canvas_ink::TOOL{cases.extend(construction_scenarios::cases());}
    Ok(cases)
}
// Diagnostic replay uses plugin fixtures and composed workflows.
// No fixture-specific rendering or persistent user notebook is involved.
#[no_mangle]
pub extern "C" fn canvas_scenario_catalog()->*mut c_char{
    result_string(||{
        let composition=canvas_standard::contributions()?;
        let mut rows=Vec::new();
        for tool in composition.tools(){
            let cases=gallery_cases(tool)?;
            for group in canvas_core::scenario_replay_groups(&cases){
                let index=group[0];let case=&cases[index];
                let devices:Vec<_>=group.iter().map(|&i|cases[i].device.as_str()).collect();
                rows.push(json!({"tool":tool.id(),"method":case.method,"device":devices.join(", "),"devices":devices,"index":index}));
            }
        }
        Ok(json!({"cases":rows}))
    })
}
/// # Safety
/// Both inputs are valid NUL-terminated UTF-8. Only the diagnostic process
/// calls this, with a private temporary notebook path.
#[no_mangle]
pub unsafe extern "C" fn canvas_scenario_replay(tool:*const c_char,index:usize,path:*const c_char)->bool{
    guard(false,||{
        let id=unsafe{string(tool)}?;
        let path=PathBuf::from(unsafe{string(path)}?);
        let composition=canvas_standard::contributions()?;
        let provider=composition.tools().find(|t|t.id()==id).ok_or("unknown scenario tool")?;
        let cases=gallery_cases(provider)?;
        let case=cases.get(index).ok_or("unknown scenario index")?;
        let mut s=Session::open(path)?;
        canvas_core::run_tool_scenario(&mut s.editor,&id,case)?;
        // Never persist diagnostic state or write over another notebook.
        s.dirty=false;
        *SESSION.lock().map_err(|_|"session poisoned")?=Some(s);
        Ok(true)
    })
}
mod benchmark_fixture;
#[no_mangle]
pub unsafe extern "C" fn canvas_benchmark_fixture(path:*const c_char,visible:usize,remote:usize,detail:usize,seed:u64,randomized:bool,mixed_remote:bool)->bool{
    guard(false,||benchmark_fixture::write_fixture(PathBuf::from(unsafe{string(path)}?),visible,remote,detail,seed,randomized,mixed_remote).map(|_|true))
}
// Keep composition policy out of geometry and object identity. The
// ordinary and compact scene transports share the same group metadata.
fn attach_coverage_policy(editor:&canvas_core::Editor,value:&mut Value){
    if let Some(groups)=value["groups"].as_array_mut(){
        for group in groups{
            let Some(id)=group["object"].as_u64()else{continue;};
            let Some(o)=editor.document().object(id)else{continue;};
            group["layer"]=json!(o.layer);
            if editor.contributions().uniform_coverage(o){
                group["coverage_count"]=json!(group["paths"].as_array().map_or(0,Vec::len));
            }
        }
    }
}
fn scene_json(scene:Scene)->Value{scene_wire(&scene,None)}
/// Compare typed geometry before allocating its JSON representation. The
/// full and delta encoders use the same vocabulary, styles and bounds.
fn scene_wire(scene:&Scene,previous:Option<&Scene>)->Value{
    scene_wire_with(scene,previous,&mut None)
}
fn scene_wire_with(scene:&Scene,previous:Option<&Scene>,buffer:&mut Option<Vec<f64>>)->Value{
    let groups:Vec<_>=scene.groups.iter().enumerate().map(|(gi,(transform,primitives,object))|{
        let bounds=canvas_core::render_bounds(primitives);
        let prior=previous.and_then(|p|p.groups.get(gi)).map(|(_,p,_)|p.as_slice()).unwrap_or(&[]);
        let paths:Vec<_>=primitives.iter().enumerate().map(|(pi,p)|primitive_wire(p,prior.get(pi),buffer)).collect();
        json!({"transform":transform.0,"paths":paths,"object":object,"bounds":bounds})
    }).collect();
    json!({"groups":groups,"unavailable":scene.unavailable})
}
fn point_batch(commands:&[PathCommand],fill:bool,stroke:bool)->bool{
    !fill&&stroke&&!commands.is_empty()&&commands.len()%2==0&&commands.chunks_exact(2).all(|c|{
        matches!(c,[PathCommand::Move(a),PathCommand::Line(b)] if (a.x-b.x).hypot(a.y-b.y)<=0.00101)
    })
}
/// All lengths are in the wire field's array elements. Each typed item
/// contributes stride elements (one command, two point coordinates or
/// five ribbon coordinates). Only the replacement tail is serialized.
fn sequence_wire<T:PartialEq>(
    path:&mut Value,field:&str,values:&[T],previous:Option<&[T]>,stride:usize,
    mut encode:impl FnMut(&[T])->Value
){
    if let Some(old)=previous{
        let prefix=old.iter().zip(values).take_while(|(a,b)|a==b).count();
        let keep=prefix*stride;
        if keep>=16&&keep>=values.len()*stride/2{
            path["sequence_patch"]=json!({"field":field,"base_len":old.len()*stride,"keep":keep,"tail":encode(&values[prefix..])});
            return;
        }
    }
    path[field]=encode(values);
}
fn command_json(c:&PathCommand)->Value{
    match c{
        PathCommand::Move(p)=>json!(["M",p.x,p.y]),
        PathCommand::Line(p)=>json!(["L",p.x,p.y]),
        PathCommand::Cubic(a,b,c)=>json!(["C",a.x,a.y,b.x,b.y,c.x,c.y]),
        PathCommand::Close=>json!(["Z"]),
    }
}
fn numeric_sequence(buffer:&mut Option<Vec<f64>>,values:impl Iterator<Item=f64>)->Value{
    if let Some(buffer)=buffer.as_mut(){
        let offset=buffer.len();buffer.extend(values);
        json!({"offset":offset,"count":buffer.len()-offset})
    }else{json!(values.collect::<Vec<_>>())}
}
// A live wire snapshot retains the cumulative local bounds at each complete
// chunk boundary. Replacing a suffix can then shrink as well as grow bounds
// without revalidating all retained contacts or using stale extrema.
type ContactBounds=Option<[f64;4]>;
struct ContactHistory{
    contacts:Vec<canvas_render::textured::Contact>,
    prefix_bounds:Vec<ContactBounds>,
}
fn contact_group(t:Transform,contacts:&[canvas_render::textured::Contact],id:Option<u64>,prior:Option<&ContactHistory>,buffer:&mut Option<Vec<f64>>)->(Value,Vec<ContactBounds>){
    use canvas_render::textured::Contact;
    // Retain only complete chunks. The last incomplete chunk can change
    // when smoothing updates the previous endpoint.
    let keep=prior.map_or(0,|old|old.contacts.iter().zip(contacts).take_while(|(a,b)|a==b).count()/Contact::CHUNK*Contact::CHUNK);
    let mut prefix_bounds=Vec::with_capacity(contacts.len()/Contact::CHUNK);
    if let Some(old)=prior{prefix_bounds.extend_from_slice(&old.prefix_bounds[..keep/Contact::CHUNK]);}
    let mut bounds=prefix_bounds.last().copied().flatten();
    for chunk in contacts[keep..].chunks(Contact::CHUNK){
        for b in chunk.iter().filter_map(Contact::bounds).map(|b|b.map(f64::from)){
            bounds=Some(match bounds{
                None=>b,
                Some(a)=>[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])],
            });
        }
        if chunk.len()==Contact::CHUNK{prefix_bounds.push(bounds);}
    }
    let data=numeric_sequence(buffer,contacts[keep..].iter().copied().flat_map(Contact::wire));
    let mut group=json!({"transform":t.0,"object":id,"paths":[],"bounds":bounds,"contacts":data});
    if keep>0{group["contact_patch"]=json!({"keep":keep,"base":prior.unwrap().contacts.len()});}
    (group,prefix_bounds)
}
#[no_mangle]
pub extern "C" fn canvas_contact_rendering(enabled:bool)->bool{
    guard(false,||session(|s|{
        if s.contact_rendering!=enabled{
            s.contact_rendering=enabled;s.published.clear();s.published_revision=None;s.live=None;
        }
        Ok(true)
    }))
}
fn command_sequence(buffer:&mut Option<Vec<f64>>,commands:&[PathCommand])->Value{
    if buffer.is_none(){return Value::Array(commands.iter().map(command_json).collect());}
    // Seven doubles per command: opcode and up to three points.
    numeric_sequence(buffer,commands.iter().flat_map(|c|match c{
        PathCommand::Move(p)=>[0.,p.x,p.y,0.,0.,0.,0.],
        PathCommand::Line(p)=>[1.,p.x,p.y,0.,0.,0.,0.],
        PathCommand::Cubic(a,b,c)=>[2.,a.x,a.y,b.x,b.y,c.x,c.y],
        PathCommand::Close=>[3.,0.,0.,0.,0.,0.,0.],
    }))
}
fn primitive_wire(p:&Primitive,prior:Option<&Primitive>,buffer:&mut Option<Vec<f64>>)->Value{
    match p{
        Primitive::OverlayLabel{position,text,size,color}=>json!({"label":text,"position":[position.x,position.y],"size":size,"color":[color.0,color.1,color.2]}),
        Primitive::Image{asset,rect}=>json!({"image":asset,"rect":rect}),
        Primitive::Ribbon{sections,color}=>{
            let previous=match prior{Some(Primitive::Ribbon{sections,..})=>Some(sections.as_slice()),_=>None};
            let mut path=json!({"color":[color.0,color.1,color.2]});
            sequence_wire(&mut path,"ribbon",sections,previous,5,|s|numeric_sequence(buffer,s.iter().flat_map(|s|[s.left.x,s.left.y,s.right.x,s.right.y,s.opacity])));
            path
        }
        Primitive::Path{commands,fill,stroke}=>{
            let points=point_batch(commands,fill.is_some(),stroke.is_some());
            let previous=match prior{
                Some(Primitive::Path{commands,fill,stroke}) if point_batch(commands,fill.is_some(),stroke.is_some())==points=>Some(commands.as_slice()),
                _=>None,
            };
            let mut path=json!({"fill":fill.map(|c|[c.0,c.1,c.2]),"stroke":stroke.as_ref().map(|s|json!({"color":[s.color.0,s.color.1,s.color.2],"width":s.width,"opacity":s.opacity}))});
            if points{
                // Canonical points are Move/Line pairs. Comparing both
                // commands is conservative even if the encoded point alone
                // would have matched.
                let prefix=previous.map_or(0,|old|old.chunks_exact(2).zip(commands.chunks_exact(2)).take_while(|(a,b)|a==b).count()*2);
                let mut encode=|c:&[PathCommand]|numeric_sequence(buffer,c.chunks_exact(2).flat_map(|pair|match pair[0]{PathCommand::Move(p)=>[p.x,p.y],_=>unreachable!()}));
                if let Some(old)=previous.filter(|_|prefix>=16&&prefix>=commands.len()/2){
                    path["sequence_patch"]=json!({"field":"points","base_len":old.len(),"keep":prefix,"tail":encode(&commands[prefix..])});
                }else{path["points"]=encode(commands);}
            }else{
                sequence_wire(&mut path,"commands",commands,previous,1,|s|command_sequence(buffer,s));
            }
            path
        }
    }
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
        let tools: Vec<_> = contributions.tools().map(|g| json!({"id":g.id(),"label":g.label(),"icon":g.icon(),"group":g.group(),"gesture":g.gesture().is_some(),"requires_finger_ink":g.requires_finger_ink(),"file_input":g.file_input(),"menu":g.has_menu(),"readiness":canvas_standard::tool_readiness(g.id())})).collect();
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
            attach_coverage_policy(&s.editor,&mut value);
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
/// Compact scene packet: absent order/live_ids means unchanged, not empty.
#[no_mangle]
pub unsafe extern "C" fn canvas_scene_delta(id:*const c_char,reset:bool)->*mut c_char{
    result_string(||{let id=unsafe{string(id)}?;session(|s|s.scene_delta(&id,reset,true))})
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
/// id and sample must point to valid input for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_hover_sample(id:*const c_char,sample:*const CanvasPointerSample)->*mut c_char{
    result_string(||{
        let id=unsafe{string(id)}?;
        let raw=unsafe{sample.as_ref()}.ok_or("missing hover sample")?;
        let sample=PointerSample::try_from(*raw)?;
        session(|s|{
            let paths=s.editor.hover_sample(&id,sample)?;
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
pub unsafe extern "C" fn canvas_preview(id:*const c_char,samples:*const c_char,epoch:i64,start:usize)->*mut c_char{
    preview_packet(id,samples,epoch,start,false)
}
/// Same scene semantics as canvas_preview, with retained sequence prefixes.
/// # Safety
/// Both pointers must be valid NUL-terminated UTF-8 strings for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_preview_delta(id:*const c_char,samples:*const c_char,epoch:i64,start:usize)->*mut c_char{
    preview_packet(id,samples,epoch,start,true)
}
// Fixed-layout input records cross the same application boundary as JSON
// commands. Optional sensor channels are explicit, never invented.
#[repr(C)]
#[derive(Clone,Copy)]
pub struct CanvasPointerSample{
    pub x:f64,pub y:f64,pub pressure:f64,pub inclination:f64,pub azimuth:f64,
    pub time_ms:f64,pub input_speed:f64,pub flags:u32,
}
const SAMPLE_TILT:u32=1;
const SAMPLE_AZIMUTH:u32=2;
const SAMPLE_TIME:u32=4;
const SAMPLE_SPEED:u32=8;
impl TryFrom<CanvasPointerSample> for PointerSample{
    type Error=Box<dyn std::error::Error+Send+Sync>;
    fn try_from(s:CanvasPointerSample)->Result<Self>{
        if s.flags&!15!=0||s.flags&SAMPLE_AZIMUTH!=0&&s.flags&SAMPLE_TILT==0{return Err("invalid pointer flags".into());}
        let sample=Self{
            position:canvas_core::Point::new(s.x,s.y),pressure:s.pressure,
            tilt:(s.flags&SAMPLE_TILT!=0).then(||canvas_core::PenTilt{
                inclination:s.inclination,azimuth:(s.flags&SAMPLE_AZIMUTH!=0).then_some(s.azimuth)
            }),
            time_ms:(s.flags&SAMPLE_TIME!=0).then_some(s.time_ms),
            input_speed:(s.flags&SAMPLE_SPEED!=0).then_some(s.input_speed),
        };
        sample.validate()?;Ok(sample)
    }
}
unsafe fn typed_samples(ptr:*const CanvasPointerSample,count:usize)->Result<Vec<PointerSample>>{
    if count==0{return Ok(vec![]);}
    if count>isize::MAX as usize/std::mem::size_of::<CanvasPointerSample>() || ptr.is_null() || !ptr.is_aligned(){return Err("invalid pointer sample buffer".into());}
    let mut samples=Vec::new();
    samples.try_reserve_exact(count)?;
    for &record in unsafe{std::slice::from_raw_parts(ptr,count)}{samples.push(PointerSample::try_from(record)?);}
    Ok(samples)
}
/// # Safety
/// id is a valid NUL-terminated UTF-8 string; samples contains count initialized
/// records, readable for the duration of this call (or null when count is zero).
#[no_mangle]
pub unsafe extern "C" fn canvas_preview_samples(id:*const c_char,samples:*const CanvasPointerSample,count:usize,epoch:i64,start:usize)->*mut c_char{
    result_string(||{
        let id=unsafe{string(id)}?;
        let samples=unsafe{typed_samples(samples,count)}?;
        preview_samples_packet(&id,samples,epoch,start,true)
    })
}
/// Latch the validated invocation at pointer-down, independent of preview
/// availability. A null tool clears the invocation and retained history.
/// Safety: non-null strings are valid NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn canvas_gesture_invocation(id:*const c_char,input:*const c_char)->bool{
    guard(false,||session(|s|{
        s.invocation=None;s.live=None;
        if id.is_null(){return Ok(true);}
        let id=unsafe{string(id)}?;
        let input:Value=serde_json::from_str(&unsafe{string(input)}?)?;
        let patch=if input.is_null(){Value::Null}else{
            let fields=input.as_object().ok_or("invalid invocation")?;
            if fields.len()!=1||!fields.contains_key("settings"){return Err("invalid gesture invocation".into());}
            input["settings"].clone()
        };
        s.editor.validate_gesture_settings(&id,&patch)?;
        if !patch.is_null(){s.invocation=Some((id,patch));}
        Ok(true)
    }))
}
/// Owned, immutable geometry packet. The consumer borrows both views
/// until freeing the packet. No Qt or platform-specific types enter Rust.
pub struct CanvasGeometryPacket{metadata:CString,geometry:Vec<f64>}
fn geometry_packet(value:Value,geometry:Option<Vec<f64>>)->Result<*mut CanvasGeometryPacket>{
    let metadata=CString::new(serde_json::to_string(&value)?)?;
    Ok(Box::into_raw(Box::new(CanvasGeometryPacket{metadata,geometry:geometry.unwrap_or_default()})))
}
/// # Safety
/// id is a valid NUL-terminated UTF-8 string. Returned packet owns its views.
#[no_mangle]
pub unsafe extern "C" fn canvas_scene_geometry(id:*const c_char,reset:bool,compact:bool)->*mut CanvasGeometryPacket{
    guard(std::ptr::null_mut(),||{
        let id=unsafe{string(id)}?;
        let mut geometry=Some(Vec::new());
        session(|s|{
            let result=s.scene_delta_with(&id,reset,compact,&mut geometry).and_then(|value|geometry_packet(value,geometry));
            if result.is_err(){s.published.clear();s.published_revision=None;}
            result
        })
    })
}
/// # Safety
/// Same buffer and string requirements as canvas_preview_samples.
#[no_mangle]
pub unsafe extern "C" fn canvas_preview_geometry(id:*const c_char,samples:*const CanvasPointerSample,count:usize,epoch:i64,start:usize)->*mut CanvasGeometryPacket{
    clear_native_error();
    guard(std::ptr::null_mut(),||{
        let id=unsafe{string(id)}?;
        let samples=unsafe{typed_samples(samples,count)}?;
        let mut geometry=Some(Vec::new());
        let value=preview_samples_packet_with(&id,samples,epoch,start,true,&mut geometry)?;
        geometry_packet(value,geometry)
    })
}
/// # Safety
/// packet is null or a live geometry packet handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_geometry_metadata(packet:*const CanvasGeometryPacket)->*const c_char{
    unsafe{packet.as_ref()}.map_or(std::ptr::null(),|p|p.metadata.as_ptr())
}
/// # Safety
/// packet is null or a live geometry packet handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_geometry_data(packet:*const CanvasGeometryPacket)->*const f64{
    unsafe{packet.as_ref()}.map_or(std::ptr::null(),|p|p.geometry.as_ptr())
}
/// # Safety
/// packet is null or a live geometry packet handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_geometry_count(packet:*const CanvasGeometryPacket)->usize{
    unsafe{packet.as_ref()}.map_or(0,|p|p.geometry.len())
}
/// # Safety
/// packet is null or an unfreed geometry packet handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_geometry_free(packet:*mut CanvasGeometryPacket){
    if !packet.is_null(){drop(unsafe{Box::from_raw(packet)});}
}
/// # Safety
/// Same buffer and string requirements as canvas_preview_samples.
#[no_mangle]
pub unsafe extern "C" fn canvas_commit_samples(id:*const c_char,samples:*const CanvasPointerSample,count:usize)->bool{
    clear_native_error();
    guard(false,||{
        let id=unsafe{string(id)}?;
        let samples=unsafe{typed_samples(samples,count)}?;
        session(|s|{s.commit(&id,&samples)?;Ok(true)})
    })
}
fn preview_packet(id:*const c_char,samples:*const c_char,epoch:i64,start:usize,compact:bool)->*mut c_char{
    result_string(|| {
        let id = unsafe { string(id) }?;
        let samples: Vec<PointerSample> = serde_json::from_str(&unsafe { string(samples) }?)?;
        preview_samples_packet(&id,samples,epoch,start,compact)
    })
}
fn preview_samples_packet(id:&str,samples:Vec<PointerSample>,epoch:i64,start:usize,compact:bool)->Result<Value>{
    preview_samples_packet_with(id,samples,epoch,start,compact,&mut None)
}
fn replace_sample_tail(current:&mut Vec<PointerSample>,start:usize,tail:Vec<PointerSample>)->Result<()>{
    if start>current.len(){return Err("invalid preview sample offset".into());}
    let len=start.checked_add(tail.len()).ok_or("pointer sample count overflow")?;
    // Reserve before truncating so allocation failure cannot discard the old prefix.
    current.try_reserve(len.saturating_sub(current.len()))?;
    current.truncate(start);current.extend(tail);
    Ok(())
}
fn preview_samples_packet_with(id:&str,samples:Vec<PointerSample>,epoch:i64,start:usize,compact:bool,buffer:&mut Option<Vec<f64>>)->Result<Value>{
        session(|s| {
            if start==0{
                s.live=Some(LivePreview{epoch,tool:id.to_owned(),samples:vec![],history:None,wire:None,contacts:BTreeMap::new()});
            }
            let live=s.live.as_mut().filter(|l|l.epoch==epoch&&l.tool==id&&start<=l.samples.len()).ok_or("invalid preview stream")?;
            let rewrite=start!=live.samples.len();
            replace_sample_tail(&mut live.samples,start,samples)?;
            if rewrite{live.history=None;live.wire=None;live.contacts.clear();}
            let invocation=s.invocation.as_ref().filter(|(tool,_)|tool==id).map_or(&Value::Null,|(_,v)|v);
            let accelerated=s.contact_rendering&&buffer.is_some();
            let preview=s.editor.with_gesture_settings(id,invocation,|editor|{
                let alternate=if accelerated{editor.contact_preview(id,&live.samples,live.history.as_ref())?}else{None};
                match alternate{
                    Some(p)=>Ok(p),
                    None=>editor.preview_incremental(id,&live.samples,live.history.as_ref()),
                }
            })?;
            live.history=Some(preview.history(live.samples.len()));
            let mut groups:Vec<_>=preview.groups.into_iter().map(|(t,p)|(t,p,None)).collect();
            groups.push((Transform::default(),preview.paths,None));
            let scene=Scene{groups,unavailable:vec![]};
            let mut value=scene_wire_with(&scene,if compact{live.wire.as_ref()}else{None},buffer);
            // Portable groups remain at the same indices as their
            // retained wire scene. Alternate contact groups have source IDs
            // and their own independent delta history.
            if let Some(groups)=value["groups"].as_array_mut(){
                for (index,source) in &preview.replacement_sources{
                    if let Some(group)=groups.get_mut(*index){
                        group["replacement"]=json!(source);
                        if let Some(o)=s.editor.document().object(*source){
                            group["layer"]=json!(o.layer);
                            if s.editor.contributions().uniform_coverage(o){
                                group["coverage_count"]=json!(group["paths"].as_array().map_or(0,Vec::len));
                            }
                        }
                    }
                }
            }
            value["view"]=serde_json::to_value(preview.view)?;
            value["hidden_objects"]=serde_json::to_value(preview.hidden_objects)?;
            value["object_transforms"]=serde_json::to_value(preview.object_transforms)?;
            value["replace_overlay"]=json!(preview.replace_overlay);
            let ctx=s.editor.read(id);
            let coverage=s.editor.contributions().tools().find(|t|t.id()==id).map_or(0,|t|t.uniform_preview_coverage(&ctx));
            if coverage>0{
                if let Some(group)=value["groups"].as_array_mut().and_then(|g|g.last_mut()){
                    group["coverage_count"]=json!(coverage.min(group["paths"].as_array().map_or(0,Vec::len)));
                    group["layer"]=json!(ctx.active_layer);
                }
            }
            let mut next_contacts=BTreeMap::new();
            for group in preview.contact_groups{
                let (mut packet,prefix_bounds)=contact_group(group.transform,&group.contacts,None,if compact{live.contacts.get(&group.source)}else{None},buffer);
                if let Some(source)=group.source{
                    packet["replacement"]=json!(source);
                    if let Some(o)=s.editor.document().object(source){packet["layer"]=json!(o.layer);}
                }else{packet["layer"]=json!(ctx.active_layer);}
                value["groups"].as_array_mut().ok_or("missing preview groups")?.push(packet);
                if compact{next_contacts.insert(group.source,ContactHistory{contacts:group.contacts,prefix_bounds});}
            }
            live.contacts=next_contacts;
            live.wire=compact.then_some(scene);
            Ok(value)
        })
}
#[cfg(test)]
mod preview_wire_tests{
    use super::*;
    use canvas_core::{Point,Color,RibbonSection,Stroke};
    #[test]
    fn native_error_is_consumed_and_cleared_per_gesture_call(){
        unsafe{
            assert!(!canvas_commit_samples(std::ptr::null(),std::ptr::null(),0));
            let error=canvas_take_error();
            assert!(!error.is_null());
            assert_eq!(CStr::from_ptr(error).to_str().unwrap(),"null input");
            drop(CString::from_raw(error));
            assert!(canvas_take_error().is_null());
        }
    }
    #[test]
    fn long_pointer_stream_preserves_every_sample_and_rewrites_tail()->Result<()>{
        let records=(0..20001).map(|i|CanvasPointerSample{x:i as f64,y:5.,pressure:0.4,inclination:0.5,azimuth:-0.7,time_ms:i as f64,input_speed:42.,flags:15}).collect::<Vec<_>>();
        let expected=unsafe{typed_samples(records.as_ptr(),records.len())}?;
        assert_eq!(expected.len(),20001);
        assert_eq!(expected.last().unwrap().position,Point::new(20000.,5.));
        let mut current=vec![];
        for chunk in records.chunks(1024){
            let start=current.len();
            replace_sample_tail(&mut current,start,unsafe{typed_samples(chunk.as_ptr(),chunk.len())}?)?;
        }
        assert_eq!(current,expected);
        let start=19999;
        replace_sample_tail(&mut current,start,vec![expected[20000]])?;
        assert_eq!(current.len(),20000);
        assert_eq!(current[19999],expected[20000]);
        assert!(replace_sample_tail(&mut current,20001,vec![]).is_err());
        assert!(unsafe{typed_samples(records.as_ptr(),usize::MAX)}.is_err());
        Ok(())
    }
    #[test]
    fn typed_pointer_records_match_json_and_preserve_optional_channels()->Result<()>{
        let base=CanvasPointerSample{x:3.,y:5.,pressure:0.4,inclination:0.5,azimuth:-0.7,time_ms:12.,input_speed:42.,flags:0};
        for flags in [0,SAMPLE_TIME,SAMPLE_TILT,SAMPLE_TILT|SAMPLE_AZIMUTH,15]{
            let record=CanvasPointerSample{flags,..base};
            let sample=PointerSample::try_from(record)?;
            assert_eq!(sample.position,Point::new(3.,5.));
            assert_eq!(sample.tilt.is_some(),flags&SAMPLE_TILT!=0);
            assert_eq!(sample.tilt.and_then(|t|t.azimuth).is_some(),flags&SAMPLE_AZIMUTH!=0);
            assert_eq!(sample.time_ms.is_some(),flags&SAMPLE_TIME!=0);
            assert_eq!(sample.input_speed.is_some(),flags&SAMPLE_SPEED!=0);
            let json:PointerSample=serde_json::from_value(serde_json::to_value(sample)?)?;
            assert_eq!(unsafe{typed_samples(&record,1)}?,vec![json]);
        }
        assert!(PointerSample::try_from(CanvasPointerSample{flags:SAMPLE_AZIMUTH,..base}).is_err());
        assert!(PointerSample::try_from(CanvasPointerSample{pressure:2.,..base}).is_err());
        assert!(unsafe{typed_samples(std::ptr::null(),0)}?.is_empty());
        assert!(unsafe{typed_samples(std::ptr::null(),1)}.is_err());
        Ok(())
    }

    fn expand(packet:&mut Value,previous:&Value){
        for (gi,g) in packet["groups"].as_array_mut().unwrap().iter_mut().enumerate(){
            for (pi,p) in g["paths"].as_array_mut().unwrap().iter_mut().enumerate(){
                let Some(patch)=p.as_object_mut().unwrap().remove("sequence_patch")else{continue;};
                let field=patch["field"].as_str().unwrap();
                let prior=previous["groups"][gi]["paths"][pi][field].as_array().unwrap();
                assert_eq!(prior.len(),patch["base_len"].as_u64().unwrap() as usize);
                let keep=patch["keep"].as_u64().unwrap() as usize;
                let mut result=prior[..keep].to_vec();
                result.extend(patch["tail"].as_array().unwrap().iter().cloned());
                p[field]=json!(result);
            }
        }
    }
    fn fixture(count:usize,style:u8,edit:Option<usize>)->Scene{
        let point=|i:usize|Point::new(i as f64,if Some(i)==edit{3.}else{1.});
        let color=Color(style,2,3);
        let sections=(0..count).map(|i|RibbonSection{left:point(i),right:Point::new(i as f64,4.),opacity:0.5}).collect();
        let commands=(0..count).map(|i|if i==0{PathCommand::Move(point(i))}else{PathCommand::Line(point(i))}).collect();
        let points=(0..count).flat_map(|i|{let p=point(i);[PathCommand::Move(p),PathCommand::Line(Point::new(p.x+0.001,p.y))]}).collect();
        let stroke=Some(Stroke{color,width:1.,opacity:1.});
        Scene{groups:vec![(Transform::default(),vec![
            Primitive::Ribbon{sections,color},
            Primitive::Path{commands,fill:None,stroke:stroke.clone()},
            Primitive::Path{commands:points,fill:None,stroke},
        ],None)],unavailable:vec![]}
    }
    // Reconstruct the reference wire using the numeric packet alone. This
    // tests the platform-neutral ABI without needing a Qt or Android SDK.
    fn expand_numeric(packet:&mut Value,buffer:&[f64]){
        fn decode(field:&str,span:&Value,buffer:&[f64])->Value{
            let offset=span["offset"].as_u64().unwrap() as usize;
            let count=span["count"].as_u64().unwrap() as usize;
            let values=&buffer[offset..offset+count];
            if field!="commands"{return json!(values);}
            assert_eq!(values.len()%7,0);
            Value::Array(values.chunks_exact(7).map(|v|match v[0]{
                0.=>json!(["M",v[1],v[2]]),
                1.=>json!(["L",v[1],v[2]]),
                2.=>json!(["C",v[1],v[2],v[3],v[4],v[5],v[6]]),
                3.=>json!(["Z"]),
                _=>panic!("invalid command opcode"),
            }).collect())
        }
        for group in packet["groups"].as_array_mut().unwrap(){
            for path in group["paths"].as_array_mut().unwrap(){
                if let Some(patch)=path.get_mut("sequence_patch"){
                    let field=patch["field"].as_str().unwrap().to_owned();
                    let tail=decode(&field,&patch["tail"],buffer);
                    patch["tail"]=tail;
                }else{
                    for field in ["ribbon","points","commands"]{
                        if let Some(span)=path.get(field){let sequence=decode(field,span,buffer);path[field]=sequence;break;}
                    }
                }
            }
        }
    }
    #[test]
    fn committed_numeric_scene_matches_json_and_omits_unchanged_metadata()->Result<()>{
        let path=std::env::temp_dir().join(format!("canvas-numeric-scene-{}.canvas",std::process::id()));
        let mut session=Session::open(path)?;
        let samples=[PointerSample::new(Point::new(10.,20.),0.4),PointerSample::new(Point::new(30.,40.),0.8)];
        session.commit(canvas_ink::TOOL,&samples)?;
        let reference=session.scene_delta(canvas_ink::TOOL,true,true)?;
        let mut geometry=Some(Vec::new());
        let mut packet=session.scene_delta_with(canvas_ink::TOOL,true,true,&mut geometry)?;
        expand_numeric(&mut packet,geometry.as_ref().unwrap());
        assert_eq!(packet,reference);
        let mut geometry=Some(Vec::new());
        let unchanged=session.scene_delta_with(canvas_ink::TOOL,false,true,&mut geometry)?;
        assert!(unchanged.get("order").is_none()&&unchanged.get("live_ids").is_none());
        assert_eq!(unchanged["groups"].as_array().unwrap().len(),1);
        session.commit(canvas_ink::TOOL,&samples)?;
        let mut geometry=Some(Vec::new());
        let mut changed=session.scene_delta_with(canvas_ink::TOOL,false,true,&mut geometry)?;
        expand_numeric(&mut changed,geometry.as_ref().unwrap());
        assert_eq!(changed["order"].as_array().unwrap().len(),2);
        assert_eq!(changed["groups"].as_array().unwrap().len(),2);
        Ok(())
    }
    #[test]
    fn numeric_geometry_packets_match_full_and_incremental_json(){
        let mut previous=fixture(100,1,None);
        for next in [fixture(120,2,None),fixture(120,3,Some(90)),fixture(40,4,None),fixture(150,5,Some(2))]{
            for prior in [None,Some(&previous)]{
                let mut buffer=Some(Vec::new());
                let mut actual=scene_wire_with(&next,prior,&mut buffer);
                expand_numeric(&mut actual,buffer.as_ref().unwrap());
                assert_eq!(actual,scene_wire(&next,prior));
                if let Some(prior)=prior{expand(&mut actual,&scene_wire(prior,None));}
                assert_eq!(actual,scene_wire(&next,None));
            }
            previous=next;
        }
        let commands=[PathCommand::Move(Point::new(1.,2.)),PathCommand::Cubic(Point::new(3.,4.),Point::new(5.,6.),Point::new(7.,8.)),PathCommand::Close];
        let mut buffer=Some(Vec::new());
        let descriptor=command_sequence(&mut buffer,&commands);
        let mut packet=json!({"groups":[{"paths":[{"commands":descriptor}]}]});
        expand_numeric(&mut packet,buffer.as_ref().unwrap());
        assert_eq!(packet["groups"][0]["paths"][0]["commands"],command_sequence(&mut None,&commands));
    }
    #[test]
    fn typed_packets_reconstruct_append_replace_truncate_and_style(){
        let mut previous=fixture(100,1,None);
        for (index,next) in [fixture(120,2,None),fixture(120,3,Some(90)),fixture(40,4,None),fixture(150,5,Some(2))].into_iter().enumerate(){
            let mut packet=scene_wire(&next,Some(&previous));
            let full=scene_wire(&next,None);
            let old=scene_wire(&previous,None);
            if index<3{
                assert!(packet["groups"][0]["paths"].as_array().unwrap().iter().all(|p|p.get("sequence_patch").is_some()));
            }
            expand(&mut packet,&old);assert_eq!(packet,full);
            previous=next;
        }
    }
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
        let revision=s.editor.document_revision();
        s.editor.set_view(canvas_core::Viewport::default().reanchor(Point::new(0.,0.),Point::new(20.,30.),1.)?)?;
        let compact=s.scene_delta(canvas_ink::TOOL,false,true)?;
        assert!(compact.get("order").is_none()&&compact.get("live_ids").is_none());
        assert_eq!(compact["groups"].as_array().unwrap().len(),1);
        assert_eq!(s.editor.document_revision(),revision);
        assert!(s.editor.undo());
        let update=s.scene_delta(canvas_ink::TOOL,false,true)?;
        assert_eq!(update["order"].as_array().unwrap().len(),255);
        assert_ne!(s.editor.document_revision(),revision);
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
    #[test]
    fn composed_gestures_use_same_scene() -> Result<()> {
        let mut s = Session::open(std::env::temp_dir().join(format!("canvas-gesture-test-{}.canvas", std::process::id())))?;
        let samples = [PointerSample::new(Point::new(10., 20.),0.4), PointerSample::new(Point::new(30., 40.),0.8)];
        for id in [canvas_ink::TOOL, canvas_geometry::TOOL] {
            let preview=s.editor.preview(id,&samples)?;
            assert!(!preview.paths.is_empty()||preview.groups.iter().any(|(_,paths)|!paths.is_empty()));
            s.commit(id, &samples)?;
        }
        let objects=s.editor.document().objects();
        assert_eq!(objects.len(),3);
        let appearance=objects.last().ok_or("missing circle appearance")?;
        let source=appearance.path_source.ok_or("missing circle definition")?;
        assert_eq!(s.editor.document().object(source).ok_or("missing circle source")?.type_id,"phenix.geometry.guide.circle");
        let wire=scene_json(s.editor.render()?);
        let groups=wire["groups"].as_array().unwrap();
        assert_eq!(groups.len(),3);
        assert_eq!(groups.iter().filter(|g|g["paths"].as_array().is_some_and(|p|!p.is_empty())).count(),2);
        assert!(s.editor.undo());
        assert!(s.editor.redo());
        Ok(())
    }
}

/// Validate and apply a parameter using the contributing tool's contract.
#[no_mangle]
pub unsafe extern "C" fn canvas_set_parameter(id:*const c_char,key:*const c_char,value:*const c_char)->*mut c_char{
    result_string(||{
        let id=unsafe{string(id)}?;let key=unsafe{string(key)}?;
        let value:Value=serde_json::from_str(&unsafe{string(value)}?)?;
        let result=session(|s|{
            let outcome=s.editor.update_parameter(&id,&key,value)?;
            if outcome.changed{s.live=None;}
            s.dirty|=outcome.document_changed;
            Ok(outcome)
        });
        Ok(match result{
            Ok(outcome)=>json!({"ok":true,"changed":outcome.changed,"refresh_scene":outcome.refresh_scene}),
            Err(e)=>json!({"ok":false,"error":e.to_string()})
        })
    })
}
fn perform_action(id:&str,input:Value)->Result<()>{
    session(|s|{s.live=None;s.dirty|=s.editor.apply(id,s.editor.active_layer(),input)?;Ok(())})
}
#[no_mangle]
pub unsafe extern "C" fn canvas_action(id:*const c_char,input:*const c_char)->bool {
    guard(false,||{
        perform_action(&unsafe{string(id)}?,serde_json::from_str(&unsafe{string(input)}?)?)?;
        Ok(true)
    })
}
/// Structured errors for contextual editing, using the same transaction
/// as every other action rather than a frontend-specific mutation path.
#[no_mangle]
pub unsafe extern "C" fn canvas_action_result(id:*const c_char,input:*const c_char)->*mut c_char{
    result_string(||{
        let result=perform_action(&unsafe{string(id)}?,serde_json::from_str(&unsafe{string(input)}?)?);
        Ok(match result{Ok(())=>json!({"ok":true}),Err(e)=>json!({"ok":false,"error":e.to_string()})})
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_object_properties(tool:*const c_char,id:*const c_char)->*mut c_char{
    result_string(||{
        let tool=unsafe{string(tool)}?;let id=unsafe{string(id)}?.parse::<u64>()?;
        session(|s|s.editor.read(&tool).object_property_panel(id))
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_view(input:*const c_char)->bool {
    guard(false,||{
        let view=serde_json::from_str(&unsafe{string(input)}?)?;
        session(|s|{s.live=None;s.editor.set_view(view)?; Ok(true)})
    })
}
/// Apply a normalized navigation gesture against an explicit starting view.
/// The host owns contact tracking, not viewport math or scale limits.
#[no_mangle]
pub unsafe extern "C" fn canvas_navigate(base:*const c_char,from_x:f64,from_y:f64,to_x:f64,to_y:f64,factor:f64,rotation:f64)->bool{
    guard(false,||{
        let view:canvas_core::Viewport=serde_json::from_str(&unsafe{string(base)}?)?;
        let next=view.reanchor_rotated(canvas_core::Point::new(from_x,from_y),canvas_core::Point::new(to_x,to_y),factor,rotation)?;
        session(|s|{s.live=None;s.editor.set_view(next)?;Ok(true)})
    })
}
#[no_mangle]
pub extern "C" fn canvas_screen_extent(width:f64,height:f64)->bool{
    guard(false,||session(|s|{s.editor.set_screen_extent(width,height)?;Ok(true)}))
}
#[no_mangle]
pub extern "C" fn canvas_interaction_profile(construction:bool)->bool{
    guard(false,||session(|s|{
        let profile=if construction{canvas_core::InteractionProfile::Construction}else{canvas_core::InteractionProfile::Normal};
        s.editor.set_interaction_profile(profile)?;s.live=None;Ok(true)
    }))
}
#[no_mangle]
pub extern "C" fn canvas_input_precision(factor:f64)->bool{
    guard(false,||session(|s|{s.editor.set_input_precision(factor)?;Ok(true)}))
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
        let panel=s.editor.parameter_panel(&id)?;
        // A family selector is also available for grouped tools without
        // numeric settings. All members come from the resolved registry.
        if let Some(radial)=s.editor.radial_panel(&id,panel.as_ref())?{
            menu["radial"]=serde_json::to_value(radial)?;
        }
        if let Some(panel)=panel{menu["panel"]=serde_json::to_value(panel)?;}
        Ok(menu)
    })})
}

/// Independent lifetime for parameter preview workers. Capturing the
/// snapshot is the only operation that acquires the live session lock.
pub struct CanvasParameterPreviewSnapshot(canvas_core::ParameterPreviewSnapshot);
#[no_mangle]
pub extern "C" fn canvas_parameter_preview_snapshot()->*mut CanvasParameterPreviewSnapshot{
    guard(std::ptr::null_mut(),||session(|s|Ok(Box::into_raw(Box::new(
        CanvasParameterPreviewSnapshot(s.editor.parameter_preview_snapshot()))))))
}
#[no_mangle]
pub unsafe extern "C" fn canvas_parameter_preview_snapshot_free(snapshot:*mut CanvasParameterPreviewSnapshot){
    if !snapshot.is_null(){drop(unsafe{Box::from_raw(snapshot)});}
}
#[no_mangle]
pub unsafe extern "C" fn canvas_parameter_preview_asset_len(snapshot:*const CanvasParameterPreviewSnapshot,id:u64)->usize{
    guard(0,||Ok(unsafe{snapshot.as_ref()}.and_then(|s|s.0.asset_bytes(id)).map_or(0,|b|b.len())))
}
#[no_mangle]
pub unsafe extern "C" fn canvas_parameter_preview_asset_copy(snapshot:*const CanvasParameterPreviewSnapshot,id:u64,dst:*mut u8,len:usize)->bool{
    guard(false,||{
        let bytes=unsafe{snapshot.as_ref()}.and_then(|s|s.0.asset_bytes(id)).ok_or("missing preview asset")?;
        if dst.is_null()||len!=bytes.len(){return Ok(false);}
        unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),dst,len);}
        Ok(true)
    })
}
/// Read-only contextual preview using the ordinary render vocabulary.
/// The caller retains the snapshot until all work completes.
#[no_mangle]
pub unsafe extern "C" fn canvas_parameter_preview_sweeps(snapshot:*const CanvasParameterPreviewSnapshot,requests:*const c_char)->*mut c_char{
    result_string(||{
        let snapshot=unsafe{snapshot.as_ref()}.ok_or("missing preview snapshot")?;
        let requests:Vec<canvas_core::SweepRequest>=serde_json::from_str(&unsafe{string(requests)}?)?;
        if requests.len()>64{return Err("too many parameter previews".into());}
        let sweeps=snapshot.0.parameter_sweeps(&requests);
        let items:Vec<_>=sweeps.into_iter().map(|sweep|match sweep{
            Ok(Some(sweep))=>{
                let paths:Vec<_>=sweep.paths.iter().map(|p|primitive_wire(p,None,&mut None)).collect();
                let contacts:Vec<_>=sweep.contacts.into_iter().flat_map(canvas_render::textured::Contact::wire).collect();
                json!({"scale":sweep.scale,"paths":paths,"contacts":contacts})
            }
            Ok(None)=>Value::Null,
            Err(e)=>{log_error(&e.to_string());Value::Null}
        }).collect();
        Ok(json!({"items":items}))
    })
}
mod input_ffi {
    use super::*;
    use canvas_input::{Binding,Frame,Router};
    #[no_mangle]
    pub extern "C" fn canvas_input_defaults()->*mut c_char {
        result_string(||Ok(serde_json::to_value(canvas_standard::desktop_input_profile())?))
    }
    /// # Safety
    /// Valid NUL-terminated profile JSON; returned handle is owned by caller.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_new(profile:*const c_char)->*mut Router {
        guard(std::ptr::null_mut(),||{
            let bindings:Vec<Binding>=serde_json::from_str(&unsafe{string(profile)}?)?;
            let router=Router::new(bindings)?;
            Ok(Box::into_raw(Box::new(router)))
        })
    }
    /// # Safety
    /// Live, exclusive handle and valid frame JSON; no concurrent calls.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_update(router:*mut Router,frame:*const c_char)->*mut c_char {
        result_string(||{
            let router=unsafe{router.as_mut()}.ok_or("missing input router")?;
            let frame:Frame=serde_json::from_str(&unsafe{string(frame)}?)?;
            Ok(serde_json::to_value(router.update(&frame))?)
        })
    }
    /// # Safety
    /// Live exclusive router and valid NUL-terminated contact JSON.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_touch_tap(router:*mut Router,phase:i32,time:u64,contacts:*const c_char)->i32{
        guard(0,||{
            let router=unsafe{router.as_mut()}.ok_or("missing input router")?;
            let contacts:Vec<canvas_input::TapContact>=serde_json::from_str(&unsafe{string(contacts)}?)?;
            Ok(router.touch_tap(phase,time,&contacts))
        })
    }
    /// # Safety
    /// Live, exclusive handle.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_reset(router:*mut Router) {
        if let Some(router)=unsafe{router.as_mut()} { router.reset(); }
    }
    /// # Safety
    /// Non-null handle returned by canvas_input_new, freed exactly once.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_free(router:*mut Router) {
        if !router.is_null(){drop(unsafe{Box::from_raw(router)});}
    }
}

#[cfg(test)]
mod input_scenarios;

mod render_ffi;

#[cfg(test)]
#[test]
fn contact_wire_retains_only_complete_unchanged_chunks(){
    use canvas_render::textured::Contact;
    let make=|i:usize|Contact{start:[i as f32,0.],end:[i as f32+1.,0.],axes:[2.,1.,1.,0.],transfer:[0.5,0.5,1.,0.5],grain:[0.2,0.5,0.,0.],material:[0.,0.,0.,1.]};
    let old:Vec<_>=(0..300).map(make).collect();
    let mut next:Vec<_>=(0..340).map(make).collect();
    next[295].transfer[2]=0.5;
    let mut data=Some(vec![]);
    let (_,prefix_bounds)=contact_group(Transform::default(),&old,None,None,&mut None);
    let history=ContactHistory{contacts:old,prefix_bounds};
    let (group,next_bounds)=contact_group(Transform::default(),&next,None,Some(&history),&mut data);
    let (full,full_bounds)=contact_group(Transform::default(),&next,None,None,&mut None);
    assert_eq!(group["bounds"],full["bounds"]);
    assert_eq!(next_bounds,full_bounds);
    assert_eq!(group["contact_patch"]["base"],300);
    assert_eq!(group["contact_patch"]["keep"],256);
    let values=data.unwrap();
    assert_eq!(values.len(),(340-256)*Contact::WIRE_STRIDE);
    let reconstructed:Vec<_>=history.contacts[..256].iter().copied().chain(values.chunks_exact(Contact::WIRE_STRIDE).map(|v|Contact::from_wire(v).unwrap())).collect();
    assert_eq!(reconstructed,next);
    // Backtracking removes the old rightmost extrema, including a
    // previously completed chunk. A changed suffix may also extend left.
    let history=ContactHistory{contacts:next,prefix_bounds:next_bounds};
    let mut shorter=history.contacts[..270].to_vec();
    shorter[260].start[0]=-100.;
    for candidate in [&shorter[..],&shorter[..128],&shorter[..12],&[]]{
        let (patched,cached)=contact_group(Transform::default(),candidate,None,Some(&history),&mut None);
        let (full,fresh)=contact_group(Transform::default(),candidate,None,None,&mut None);
        assert_eq!(patched["bounds"],full["bounds"]);
        assert_eq!(cached,fresh);
    }
}

#[cfg(test)]
mod reference_preview_regression {
    use super::*;
    use canvas_core::{Document,Editor,PathCommand,Point,PointerSample,Primitive,Transform};

    #[test]
    fn selected_guideline_move_preserves_other_guides_in_normal() -> Result<()> {
        const GUIDE:&str="phenix.geometry.guide.line";
        const SELECT:&str="phenix.selection.select";
        for tool in [SELECT] {
            let mut document=Document::default();
            let edited=document.insert_placed(0,GUIDE,1,json!({"start":{"x":40.,"y":40.},"end":{"x":140.,"y":100.}}),vec![],Transform::default())?;
            let other=document.insert_placed(0,GUIDE,1,json!({"start":{"x":300.,"y":140.},"end":{"x":420.,"y":140.}}),vec![],Transform::default())?;
            let mut editor=Editor::new(document,canvas_standard::contributions()?)?;
            editor.apply(SELECT,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
            editor.apply(SELECT,0,json!({"context":"properties","object":edited.to_string()}))?;
            let before=editor.document().objects().to_vec();
            let other_paths:Vec<_>=editor.overlay(tool)?.into_iter().filter(|p|matches!(p,Primitive::Path{commands,..} if commands==&vec![PathCommand::Move(Point::new(300.,140.)),PathCommand::Line(Point::new(420.,140.))])).collect();
            assert_eq!(other_paths.len(),1,"{tool}: settled guide visibility");
            let samples=[PointerSample::new(Point::new(90.,70.),0.5),PointerSample::new(Point::new(110.,105.),0.5)];
            let preview=editor.preview(tool,&samples)?;
            assert!(preview.replace_overlay,"{tool}: expected move preview");
            assert_eq!(preview.paths.iter().filter(|p|*p==&other_paths[0]).count(),1,"{tool}: unaffected guide must remain visible exactly once");
            assert!(!preview.hidden_objects.contains(&other)&&!preview.object_transforms.contains_key(&other));
            assert_eq!(editor.document().objects(),before.as_slice());
            editor.apply_gesture(tool,0,&samples)?;
            assert_ne!(editor.document().object(edited).unwrap().transform,before[0].transform,"{tool}: guideline must actually move");
            assert_eq!(editor.document().object(other),Some(&before[1]));
            assert!(editor.overlay(tool)?.contains(&other_paths[0]));
            assert!(editor.undo());
            assert_eq!(editor.document().objects(),before.as_slice());
        }
        Ok(())
    }

    #[test]
    fn construction_adjustment_keeps_unrelated_bezier_guides() -> Result<()> {
        const GUIDE:&str="phenix.paths.guide.cubic";
        const TOOL:&str="phenix.selection.select";
        let payload=json!({"points":[{"x":30.,"y":80.},{"x":60.,"y":20.},{"x":100.,"y":140.},{"x":130.,"y":80.}]});
        let mut document=Document::default();
        let edited=document.insert_placed(0,GUIDE,1,payload.clone(),vec![],Transform::default())?;
        let untouched=document.insert_placed(0,GUIDE,1,payload.clone(),vec![],Transform::translation(Point::new(240.,0.)))?;
        let ink=document.insert_placed(0,"phenix.paths.cubic",1,payload,vec![],Transform::translation(Point::new(0.,180.)))?;
        let mut editor=Editor::new(document,canvas_standard::contributions()?)?;
        editor.apply(TOOL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
        editor.apply(TOOL,0,json!({"context":"properties","object":edited.to_string()}))?;
        let before=editor.document().objects().to_vec();
        let untouched_paths:Vec<_>=editor.overlay(TOOL)?.into_iter().filter(|p|matches!(p,Primitive::Path{commands,..} if matches!(commands.first(),Some(PathCommand::Move(p)) if p.x==270.) && commands.iter().any(|c|matches!(c,PathCommand::Cubic(..))))).collect();
        assert_eq!(untouched_paths.len(),1,"fixture must expose the unrelated guide");
        let samples=[PointerSample::new(Point::new(30.,80.),0.5),PointerSample::new(Point::new(40.,100.),0.5)];
        let preview=editor.preview(TOOL,&samples)?;
        assert!(preview.replace_overlay);
        assert!(preview.paths.contains(&untouched_paths[0]),"unrelated guide disappeared during adjustment");
        assert!(!preview.hidden_objects.contains(&untouched)&&!preview.hidden_objects.contains(&ink));
        assert!(!preview.object_transforms.contains_key(&untouched)&&!preview.object_transforms.contains_key(&ink));
        assert_eq!(editor.document().objects(),before.as_slice(),"preview must not mutate the document");
        editor.apply_gesture(TOOL,0,&samples)?;
        assert_ne!(editor.document().object(edited),Some(&before[0]),"gesture must actually edit the first guide");
        assert_eq!(editor.document().object(untouched),Some(&before[1]));
        assert_eq!(editor.document().object(ink),Some(&before[2]));
        assert!(editor.undo());
        assert_eq!(editor.document().objects(),before.as_slice());
        assert!(editor.redo());
        assert_eq!(editor.document().object(untouched),Some(&before[1]));
        assert_eq!(editor.document().object(ink),Some(&before[2]));
        Ok(())
    }
}
