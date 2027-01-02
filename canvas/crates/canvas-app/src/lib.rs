//! Shared application composition root and C ABI. The platform frontend consumes only
//! gesture descriptors and render primitives; object behavior stays in plugins.
use canvas_core::{Document, Editor, NamedPalette, Object, PathCommand, Point, PointerSample, Primitive, Result, Scene, Transform};
use serde_json::{json, Value};
use canvas_core::notebook::{Notebook,NotebookLabel,Page,PageEntry,PageId,PageInfo,PageLayout,PagePaper,PageSize};
use canvas_core::paper::{PaperGrid};
use std::collections::{BTreeMap,BTreeSet,VecDeque};
use std::{ffi::{c_char, CStr, CString}, path::PathBuf, panic::{catch_unwind, AssertUnwindSafe}, sync::{Mutex,MutexGuard}};

mod notebook_page_management;
use notebook_page_management::PageClipboard;
use canvas_core::notebook::DeletedPages;

struct Session {
    editor: Editor,
    file: PathBuf,
    notebook: Option<Notebook>,
    label: NotebookLabel,
    page: PageInfo,
    page_history:PageHistory,
    page_clipboard:Option<PageClipboard>,
    /// The last deletion, while it can still be undone.
    deleted_pages:Option<DeletedPages>,
    /// The last deletion was refused, because it could not be undone.
    delete_too_large:bool,
    dirty: bool,
    awaiting_first_save: bool,
    published:BTreeMap<u64,Object>,
    published_revision:Option<u64>,
    published_palette:NamedPalette,
    published_order:Vec<u64>,
    published_live:Vec<u64>,
    live:Option<LivePreview>,
    invocation:Option<(String,Value)>,
    contact_rendering:bool,
    diagnostic:Option<canvas_core::SemanticCapture>,
}

/// Keep inactive pages' recent Undo/Redo in this notebook session only.
#[derive(Default)]
struct PageHistory {
    entries:VecDeque<(PageId,canvas_core::HistoryCheckpoint,usize)>,
}
impl PageHistory {
    const PAGES:usize=8;
    const EDITS:usize=256;
    const ASSET_BYTES:usize=48*1024*1024;

    fn take(&mut self,id:PageId)->Option<canvas_core::HistoryCheckpoint>{
        let index=self.entries.iter().position(|(page,_,_)|*page==id)?;
        Some(self.entries.remove(index)?.1)
    }
    fn park(&mut self,id:PageId,history:canvas_core::HistoryCheckpoint){
        let bytes=history.asset_bytes();
        if bytes>Self::ASSET_BYTES{return;}
        self.entries.push_back((id,history,bytes));
        while self.entries.len()>Self::PAGES
            || self.entries.iter().map(|(_,u,_)|u.edit_count()).sum::<usize>()>Self::EDITS
            || self.entries.iter().map(|(_,_,b)|b).sum::<usize>()>Self::ASSET_BYTES{
            self.entries.pop_front();
        }
    }
}

struct LivePreview{epoch:i64,tool:String,samples:Vec<PointerSample>,history:Option<canvas_core::PreviewHistory>,wire:Option<Scene>,contacts:BTreeMap<(Option<u64>,usize),ContactHistory>}
impl Session {
    fn open(file: PathBuf) -> Result<Self> { Self::open_with_paper(file,None) }
    fn open_with_paper(file:PathBuf,paper:Option<[u8;3]>)->Result<Self>{
        let awaiting_first_save = !file.try_exists()?;
        let (notebook,Page{info:page,document})=if awaiting_first_save {
            (None,Page{info:PageInfo{id:PageId::FIRST,layout:PageLayout::default()},document:new_page_document(paper)?})
        } else {
            let (book,page)=Notebook::open_editor(&file)?;
            (Some(book),page)
        };
        let label=match &notebook {Some(book)=>book.label()?,None=>NotebookLabel::new("")?};
        let mut editor=Editor::new(document,canvas_standard::contributions()?)?;
        editor.set_paper_grid(page.layout.capture_grid());
        Ok(Self {
            editor,page,notebook,label,page_history:PageHistory::default(),page_clipboard:None,deleted_pages:None,delete_too_large:false,
            dirty: awaiting_first_save, awaiting_first_save,
            published:BTreeMap::new(),published_revision:None,published_palette:NamedPalette::default(),published_order:vec![],published_live:vec![],live:None,invocation:None,contact_rendering:false,diagnostic:None,
            file,
        })
    }
    fn mark_recording_partial(&mut self, reason:&str){
        if let Some(capture)=self.diagnostic.as_mut(){capture.mark_partial(reason);}
    }
    fn recording(&self)->bool{self.diagnostic.as_ref().is_some_and(|c|c.is_complete())}
    fn record<T>(&mut self,command:Option<canvas_core::SemanticCommand>,
        operation:impl FnOnce(&mut Editor)->Result<T>,changed:impl FnOnce(&T)->bool)->Result<T>{
        let started=command.as_ref().map(|_|std::time::Instant::now());
        let result=operation(&mut self.editor);
        if let Some(capture)=self.diagnostic.as_mut(){
            if let (Some(command),Some(started))=(command,started){
                let outcome:Result<bool>=match &result{Ok(v)=>Ok(changed(v)),Err(e)=>Err(e.to_string().into())};
                capture.observe(&self.editor,command,started,&outcome);
            }else if capture.is_complete(){capture.mark_partial("operation not yet supported by semantic capture");}
        }
        result
    }
    fn activate_tool(&mut self,tool:&str)->Result<()>{
        let command=self.recording().then(||canvas_core::SemanticCommand::ActivateTool{tool:tool.into()});
        self.record(command,|e|e.activate_tool(tool),|v|*v)?;
        self.live=None;self.invocation=None;
        Ok(())
    }
    fn set_view(&mut self,view:canvas_core::Viewport)->Result<()>{
        self.live=None;
        let command=self.recording().then_some(canvas_core::SemanticCommand::View{view});
        self.record(command,|e|{let changed=e.view()!=view;e.set_view(view)?;Ok(changed)},|v|*v)?;
        Ok(())
    }
    fn start_diagnostic(&mut self,build:String)->Result<()>{
        if self.diagnostic.is_some(){return Err("diagnostic already recording".into());}
        if self.live.is_some()||self.invocation.is_some(){return Err("finish the active gesture before recording".into());}
        self.diagnostic=Some(canvas_core::SemanticCapture::start(&self.editor,build)?);
        Ok(())
    }
    fn stop_diagnostic(&mut self)->Result<canvas_core::SemanticRecording>{
        let capture=self.diagnostic.take().ok_or("no diagnostic recording")?;
        Ok(capture.finish(&self.editor))
    }
    fn commit(&mut self, id: &str, samples: &[PointerSample]) -> Result<()> {
        let live=self.live.take();
        let history=live.as_ref().filter(|l|l.tool==id&&samples.starts_with(&l.samples)).and_then(|l|l.history.as_ref());
        let invocation=self.invocation.take().filter(|(tool,_)|tool==id).map_or(Value::Null,|(_,v)|v);
        let command=self.recording().then(||if invocation.is_null(){
            canvas_core::SemanticCommand::Gesture{tool:id.into(),samples:samples.to_vec()}
        }else{
            canvas_core::SemanticCommand::InvokedGesture{tool:id.into(),samples:samples.to_vec(),settings:invocation.clone()}
        });
        let changed=self.record(command,|editor|editor.with_gesture_settings(id,&invocation,|editor|
            editor.apply_gesture_incremental(id,editor.active_layer(),samples,history)),|v|*v)?;
        self.dirty|=changed;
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
        if let Some(tool)=requested.as_deref(){self.activate_tool(tool)?;}
        let id=requested.as_deref().unwrap_or(id);
        let revision=self.editor.document_revision();
        let unchanged=!reset&&self.published_revision==Some(revision);
        if reset{self.published.clear();self.published_revision=None;}
        let mut scene=Scene::default();
        let mut contacts=Vec::new();
        let mut order_append=None;
        if !unchanged{
            // A contiguous revision can consume authoritative changes.
            // Skipped revisions/resets always compare the retained snapshot.
            let changes=self.editor.last_changes().filter(|c|!reset&&!c.layers_changed&&Some(c.from_revision)==self.published_revision&&c.to_revision==revision);
            let document=self.editor.document();
            let palette=document.named_palette();
            let contributions=self.editor.contributions();
            let palette_changed=!self.published_palette.same_slots(palette);
            let objects=document.objects();
            let appended=changes.and_then(|c|c.appended_suffix_start(objects.len())).filter(|_|!palette_changed)
                .map(|start|&objects[start..]).filter(|new|{
                    let high=self.published_live.last().copied().unwrap_or(0);
                    new.first().is_some_and(|o|o.id>high)&&new.windows(2).all(|p|p[0].id<p[1].id)&&
                        document.visible_layers().last().is_some_and(|last|
                            new.iter().all(|o|o.layer==last.id&&!o.geometry_unavailable))
                });
            if let Some(new)=appended{
                let mut portable=BTreeSet::new();
                for o in new{
                    if self.contact_rendering&&buffer.is_some(){
                        if let Some(mesh)=contributions.contact_segments(o,palette)?{
                            contacts.push((o.transform,mesh,Some(o.id)));
                            continue;
                        }
                    }
                    portable.insert(o.id);
                }
                scene=self.editor.render_subset(&portable)?;
                // Only compact native consumers implement the append packet.
                // Full and legacy JSON transports keep their original contract.
                if compact&&buffer.is_some(){
                    order_append=Some(json!({
                        "base_revision":self.published_revision.map(|r|r.to_string()),
                        "order_prefix":self.published_order.len(),
                        "live_prefix":self.published_live.len(),
                        "ids":new.iter().map(|o|o.id).collect::<Vec<_>>(),
                    }));
                }
                self.published.extend(new.iter().map(|o|(o.id,o.clone())));
                self.published_order.extend(new.iter().map(|o|o.id));
                self.published_live.extend(new.iter().map(|o|o.id));
            }else{
                let visible:Vec<_>=self.editor.visible_objects().collect();
                let order:Vec<_>=visible.iter().map(|o|o.id).collect();
                let resolved_paint_changed=|o:&Object|{
                    if !palette_changed{return false;}
                    let color=|p|contributions.resolved_named_color(o,p).map(|p|p.color);
                    color(&self.published_palette)!=color(palette)
                };
                let changed:BTreeSet<_>=if let Some(c)=changes{
                    let ids=c.render_ids();
                    visible.iter().filter(|o|ids.contains(&o.id)||self.published.get(&o.id).is_none_or(|p|p.layer!=o.layer)||resolved_paint_changed(o)).map(|o|o.id).collect()
                }else{
                    visible.iter().filter(|o|self.published.get(&o.id).is_none_or(|p|!p.same_render(o)||p.layer!=o.layer)||resolved_paint_changed(o)).map(|o|o.id).collect()
                };
                let mut portable=changed.clone();
                if self.contact_rendering&&buffer.is_some(){
                    for o in visible.iter().filter(|o|changed.contains(&o.id)){
                        if let Some(mesh)=contributions.contact_segments(o,palette)?{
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
            self.published_palette=palette.clone();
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
        if compact&&buffer.is_some(){value["scene_revision"]=json!(revision.to_string());}
        if let Some(append)=order_append{
            value["order_append"]=append;
        }else if !compact||!unchanged{
            value["order"]=json!(self.published_order);
            value["live_ids"]=json!(self.published_live);
            value["layer_order"]=json!(self.editor.document().visible_layers().map(|l|l.id).collect::<Vec<_>>());
        }
        value["can_undo"]=json!(self.editor.can_undo());
        value["can_redo"]=json!(self.editor.can_redo());
        value["requested_tool"]=json!(requested);
        value["view"]=serde_json::to_value(self.editor.view())?;
        value["interaction"]=interaction_wire(interaction?,self.editor.interaction_prompt(id)?)?;
        self.published_revision=Some(revision);
        Ok(value)
    }
    #[cfg(test)]
    fn replace_page(&mut self,page:Page,contributions:canvas_core::Contributions)->Result<()>{
        let editor=Editor::new(page.document,contributions)?;
        self.install_page(page.info,editor);
        Ok(())
    }
    fn install_page(&mut self,page:PageInfo,mut editor:Editor){
        editor.set_clipboard(self.editor.clipboard().cloned());
        editor.set_quick_draw(self.editor.quick_draw());
        editor.inherit_paper_snap_preferences(&self.editor);
        editor.inherit_selection_preferences(&self.editor);
        editor.set_paper_grid(page.layout.capture_grid());
        // Restore first so a full parked cache cannot evict this destination
        // while making room for the outgoing page's history.
        if let Some(history)=self.page_history.take(page.id){editor.restore_history(history);}
        if let Some(history)=self.editor.take_history(){self.page_history.park(self.page.id,history);}
        self.editor=editor;
        self.page=page;
        self.dirty=false;
        self.published.clear();
        self.published_revision=None;
        self.published_palette=NamedPalette::default();
        self.published_order.clear();
        self.published_live.clear();
        self.live=None;
        self.invocation=None;
    }
    fn save(&mut self) -> Result<()> {
        if self.dirty {
            self.notebook=Some(save_page_snapshot(&self.file,&self.label,self.page.id,self.editor.document(),self.notebook.as_ref())?);
            self.dirty=false;
            self.awaiting_first_save=false;
        }
        Ok(())
    }
}
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
// Serialize disk writers and notebook changes, but never hold the editor
// lock during routine SQLite serialization or writes.
static SAVE_LOCK:Mutex<()>=Mutex::new(());
/// The session, also after a tool panicked in it. Edits replace the document as a whole, so it
/// is intact and must stay savable. Only what was in progress is dropped.
fn lock_session()->MutexGuard<'static,Option<Session>>{
    SESSION.lock().unwrap_or_else(|poisoned|{
        SESSION.clear_poison();
        let mut guard=poisoned.into_inner();
        if let Some(s)=guard.as_mut(){
            s.live=None;s.invocation=None;
            s.published.clear();s.published_revision=None;
            // The edit may have been applied before the panic.
            s.dirty=true;
        }
        guard
    })
}
fn session<T>(f: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
    let mut guard = lock_session();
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
        if let Ok(message)=CString::new(message){unsafe {
            // SAFETY: The tag is a terminated literal and the message CString lives through the
            // synchronous log call.
            __android_log_write(6,b"PhenixCanvas\0".as_ptr().cast(),message.as_ptr());
        }}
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
/// # Safety
/// A non-null input must stay readable and unchanged through its terminating NUL for the call.
unsafe fn string(ptr: *const c_char) -> Result<String> {
    if ptr.is_null() { return Err("null input".into()); }
    Ok(unsafe {
        // SAFETY: After the null check the caller guarantees readable bytes through the NUL.
        // The result is copied.
        CStr::from_ptr(ptr)
    }.to_str()?.to_owned())
}
fn result_string(f: impl FnOnce() -> Result<Value>) -> *mut c_char {
    guard(std::ptr::null_mut(), || Ok(CString::new(serde_json::to_string(&f()?)?)?.into_raw()))
}
/// Run `change` on a new document and make it the open one, without saving it.
/// For the visual gallery, which replays tool scenarios.
pub fn open_replay(path:PathBuf,change:impl FnOnce(&mut Editor)->Result<()>)->Result<()>{
    let mut s=Session::open(path)?;
    change(&mut s.editor)?;
    // Never persist diagnostic state or write over another notebook.
    s.dirty=false;
    *lock_session()=Some(s);
    Ok(())
}
/// Ask a plugin's Rust part, by the ID of the request it contributed.
/// # Safety
/// Both inputs are valid NUL-terminated UTF-8; the second is JSON. Free the
/// result with canvas_free_string.
#[no_mangle]
pub unsafe extern "C" fn canvas_plugin_request(id:*const c_char,input:*const c_char)->*mut c_char{
    result_string(||{
        let answer=(||{
            // SAFETY: The request ID stays NUL-terminated and readable until copied.
            let id=unsafe{string(id)}?;
            let input=serde_json::from_str(&unsafe {
                // SAFETY: The request JSON stays NUL-terminated and readable until copied.
                string(input)
            }?)?;
            session(|s|{
                let request=s.editor.contributions().request(&id).ok_or_else(||format!("no plugin answers {id}"))?;
                let page=s.page.id.get().to_string();
                let revision=s.editor.document_revision();
                let answer=(request.handle)(&mut s.editor,&canvas_core::RequestContext{page:&page},input);
                if s.editor.document_revision()!=revision{
                    s.mark_recording_partial(&id);
                    s.dirty=true;
                }
                answer
            })
        })();
        Ok(match answer{
            Ok(value)=>json!({"ok":true,"value":value}),
            Err(error)=>json!({"ok":false,"error":error.to_string()}),
        })
    })
}
mod page_output;
mod page_pattern;
mod saved_views;
mod notebook_resources;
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
fn interaction_wire(status:Option<canvas_core::InteractionStatus>,prompt:Option<canvas_core::InlineTextPrompt>)->canvas_core::Result<Value>{
    let mut value=serde_json::to_value(status)?;
    if let Some(prompt)=prompt{value["prompt"]=serde_json::to_value(prompt)?;}
    Ok(value)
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
        Primitive::PaintedPath{commands,paint}=>{
            let previous=match prior{Some(Primitive::PaintedPath{commands,..})=>Some(commands.as_slice()),_=>None};
            let [r,g,b,_]=paint.fallback();
            let mut path=json!({"paint":paint,"fill":[r,g,b]});
            sequence_wire(&mut path,"commands",commands,previous,1,|s|command_sequence(buffer,s));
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
    guard(false,||open_notebook(PathBuf::from(unsafe {
        // SAFETY: The notebook path stays NUL-terminated and readable until copied.
        string(path)
    }?),None))
}
/// # Safety
/// path must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_open_with_paper(path:*const c_char,r:u8,g:u8,b:u8)->bool{
    guard(false,||open_notebook(PathBuf::from(unsafe {
        // SAFETY: The notebook path stays NUL-terminated and readable until copied.
        string(path)
    }?),Some([r,g,b])))
}
/// Snapshot a committed notebook without touching the live editor.
/// Run on a worker; save live edits first when they belong in the copy.
///
/// # Safety
/// Both paths must be valid NUL-terminated UTF-8 strings.
#[no_mangle]
pub unsafe extern "C" fn canvas_notebook_snapshot_to(source:*const c_char,destination:*const c_char)->bool {
    guard(false,||{
        // SAFETY: The source path stays NUL-terminated and readable until copied.
        let source=unsafe{string(source)}?;
        // SAFETY: The destination path stays NUL-terminated and readable until copied.
        let destination=unsafe{string(destination)}?;
        Notebook::open(source)?.snapshot_to(destination)?;
        Ok(true)
    })
}
/// Check a staged notebook without opening it in the live editor.
///
/// # Safety
/// The path must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_notebook_check_open(path:*const c_char)->bool {
    guard(false,||{
        Notebook::open(unsafe {
            // SAFETY: The staged path stays NUL-terminated and readable until copied.
            string(path)
        }?)?.validate_pages()?;
        Ok(true)
    })
}
/// The title stored in a notebook that is not open. Null for a file this version cannot read.
///
/// # Safety
/// The path must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_notebook_title(path:*const c_char)->*mut c_char {
    guard(std::ptr::null_mut(),||{
        let label=Notebook::open(unsafe {
            // SAFETY: The caller keeps the path NUL-terminated and readable until copied.
            string(path)
        }?)?.label()?;
        Ok(CString::new(label.title)?.into_raw())
    })
}
fn new_page_document(paper:Option<[u8;3]>)->Result<Document>{
    let mut document=Document::default();
    if let Some(fallback)=paper{
        document.set_paint_catalog(canvas_core::PaintCatalog{paper:Some(canvas_core::PaperPaint{slot:None,fallback}),..Default::default()})?;
    }
    Ok(document)
}
fn open_notebook(path:PathBuf,paper:Option<[u8;3]>)->Result<bool>{
    let _save=SAVE_LOCK.lock().map_err(|_|"save lock poisoned")?;
    let mut session=lock_session();
    if let Some(old)=session.as_mut() { if old.diagnostic.is_some(){return Err("stop diagnostic recording before switching notebooks".into());} old.save()?; }
    let mut opened=Session::open_with_paper(path,paper)?;
    if let Some(old)=session.as_ref(){
        opened.editor.set_clipboard(old.editor.clipboard().cloned());
        opened.editor.inherit_selection_preferences(&old.editor);
    }
    *session = Some(opened);
    Ok(true)
}
fn save_page_snapshot(path:&std::path::Path,label:&NotebookLabel,page:PageId,document:&Document,book:Option<&Notebook>)->Result<Notebook> {
    if let Some(book)=book {book.save_active(page,document)?;Ok(book.clone())}
    else if page==PageId::FIRST {Notebook::first_editor_save(path,label,document)}
    else {Err("invalid first page".into())}
}

impl Session{
    fn set_layout(&mut self,notebook:&Notebook,layout:PageLayout)->Result<()>{
        notebook.set_active_layout(self.page.id,layout)?;
        if layout!=self.page.layout{self.mark_recording_partial("notebook page layout changed during recording");}
        self.page.layout=layout;
        self.live=None;
        self.invocation=None;
        self.editor.set_paper_grid(layout.capture_grid());
        Ok(())
    }
}

fn page_wire(page:PageInfo)->Value{
    let grid=page.layout.paper.grid();
    let [x,y]=grid.spacing();
    let (width,height)=match page.layout.size{PageSize::Infinite=>(None,None),PageSize::Fixed{width_mm,height_mm}=>(Some(width_mm),Some(height_mm))};
    json!({"id":page.id.get().to_string(),"width_mm":width,"height_mm":height,"pattern":grid.pattern as u32,"x":x,"y":y})
}

fn page_layout(input:&Value,base:PageLayout)->Result<PageLayout>{
    let size=match input["size"].as_str(){
        Some("infinite")=>PageSize::Infinite,
        Some("iso")=>PageSize::iso_a(input["number"].as_u64().filter(|n|*n<=10).ok_or("invalid ISO size")? as usize,input["landscape"].as_bool().unwrap_or(false)).ok_or("invalid ISO size")?,
        Some("custom")=>PageSize::Fixed{width_mm:input["width_mm"].as_f64().ok_or("invalid width")?,height_mm:input["height_mm"].as_f64().ok_or("invalid height")?},
        None=>base.size,
        _=>return Err("invalid page size".into()),
    };
    if matches!(size,PageSize::Fixed{width_mm,height_mm} if !(1. ..=10000.).contains(&width_mm)||!(1. ..=10000.).contains(&height_mm)){
        return Err("custom paper must be 1–10,000 mm on each side".into());
    }
    let paper=if let Some(pattern)=input["pattern"].as_u64(){
        let grid=PaperGrid::new(u32::try_from(pattern)?,input["x"].as_f64().ok_or("invalid paper spacing")?,input["y"].as_f64().ok_or("invalid paper spacing")?).ok_or("invalid grid")?;
        PagePaper::new(grid,base.paper.snap())
    }else{base.paper};
    Ok(PageLayout{size,paper})
}

#[no_mangle]
pub extern "C" fn canvas_notebook_pages()->*mut c_char{
    result_string(|| {
        let (book, label, active, active_pattern, clipboard, deleted, too_large) = session(|s| Ok((s.notebook.clone(), s.label.clone(), s.page,
            s.editor.document().paint_catalog().page_pattern.as_ref().map(|p| p.id.clone()),
            s.page_clipboard.as_ref().map(PageClipboard::wire), s.deleted_pages.as_ref().map(DeletedPages::len), s.delete_too_large)))?;
        let pages = match book {
            Some(book) => book.catalog()?.pages,
            None => vec![PageEntry{id:active.id,layout:active.layout,title:String::new(),bookmarked:false,hidden:false,pattern:None}],
        };
        Ok(json!({"id":label.id,"title":label.title,"active":active.id.get().to_string(),"clipboard":clipboard,"restorable":deleted.unwrap_or(0),"delete_too_large":too_large,
            "pages":pages.into_iter().map(|page|{
                let mut wire=page_wire(PageInfo{id:page.id,layout:page.layout});
                wire["title"]=page.title.into();
                wire["bookmarked"]=page.bookmarked.into();
                wire["hidden"]=page.hidden.into();
                // The open page may have unsaved changes.
                wire["page_pattern"]=if page.id==active.id{active_pattern.clone()}else{page.pattern}.into();
                wire
            }).collect::<Vec<_>>()}))
    })
}

/// Titles and bookmarks. They change neither the drawing nor its undo history.
fn label_notebook(s:&mut Session,action:&str,input:&Value)->Result<bool>{
    if s.awaiting_first_save{s.save()?;}
    let book=s.notebook.as_ref().ok_or("notebook has not been saved")?;
    let title=||input["title"].as_str().ok_or("missing title");
    if action=="rename_notebook"{
        book.rename(title()?)?;
        s.label=book.label()?;
        return Ok(true)
    }
    let page=input["id"].as_str().and_then(|id|PageId::new(id.parse().ok()?)).ok_or("invalid page id")?;
    if action=="rename"{book.rename_page(page,title()?)?;}
    else{book.bookmark_page(page,input["bookmarked"].as_bool().ok_or("missing bookmark")?)?;}
    Ok(true)
}

/// # Safety
/// input must be NUL-terminated UTF-8 JSON.
#[no_mangle]
pub unsafe extern "C" fn canvas_notebook_page_action(input:*const c_char)->bool{
    guard(false,||{
        let input:Value=serde_json::from_str(&unsafe {
            // SAFETY: The page action JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?;
        let _save=SAVE_LOCK.lock().map_err(|_|"save lock poisoned")?;
        session(|s|{
            let action=input["action"].as_str().ok_or("missing page action")?;
            if matches!(action,"rename_notebook"|"rename"|"bookmark"){return label_notebook(s,action,&input);}
            if matches!(action,"copy_pages"|"cut_pages"|"paste_pages"|"delete_pages"|"restore_pages"|"forget_deleted_pages"|"hide_pages"|"clear_page_clipboard"){
                return notebook_page_management::apply(s,action,&input);
            }
            // Validate caller input before creating or modifying a file.
            let page_id=|field:&str| -> Result<PageId> {
                PageId::new(input[field].as_str().ok_or("missing page id")?.parse()?).ok_or_else(||"invalid page id".into())
            };
            let layout=match action {
                "layout"=>Some(page_layout(&input,s.page.layout)?),
                "continue"=>Some(s.page.layout),
                "append"|"insert"=>Some(page_layout(&input,PageLayout::default())?),
                "switch"|"duplicate"|"move"|"import_staged"=>None,
                _=>return Err("unknown page action".into()),
            };
            let target=match action {
                "switch"|"duplicate"|"move" => Some(page_id("id")?),
                "insert" => Some(page_id("after")?),
                "continue" => Some(s.page.id),
                _ => None,
            };
            let move_to=if action=="move"{Some(page_id("target")?)}else{None};
            let initial=if matches!(action,"append"|"insert"){
                let paper=input.get("default_paper").cloned().map(serde_json::from_value).transpose()?;
                Some(new_page_document(paper)?)
            }else if action=="continue"{
                let mut document=Document::default();
                document.set_paint_catalog(s.editor.document().paint_catalog().clone())?;
                Some(document)
            }else{None};
            if action=="switch" && target==Some(s.page.id){return Ok(true)}
            if action!="layout" && s.diagnostic.is_some(){
                return Err("stop diagnostic recording before changing pages".into());
            }
            let staged=if action=="import_staged"{
                let book=input["notebook"].as_str().ok_or("missing import notebook")?;
                if s.page.id!=page_id("id")?||s.file!=std::path::Path::new(book){
                    return Err("the import target changed".into());
                }
                Some(Notebook::open(std::path::Path::new(
                    input["staged"].as_str().ok_or("missing staged notebook")?
                ))?)
            }else{None};
            if s.awaiting_first_save{s.save()?;}
            let notebook=s.notebook.clone().ok_or("notebook has not been saved")?;
            if action=="layout"{
                s.set_layout(&notebook,layout.unwrap())?;
                return Ok(true)
            }
            if let Some(to)=move_to{
                notebook.move_page(s.page.id,target.unwrap(),to)?;
                // Reordering metadata does not replace the live editor or
                // discard the active page's unsaved edits and undo history.
                return Ok(true)
            }
            let outgoing=s.dirty.then_some(s.editor.document());
            let contributions=canvas_standard::contributions()?;
            let prepare=|page:Page| {
                Ok((page.info,Editor::new(page.document,contributions)?))
            };
            let (page,editor)=if let Some(document)=initial{
                notebook.insert_page_after_prepared(s.page.id,outgoing,target,layout.unwrap(),document,prepare)?
            }else if let Some(staged)=staged{
                notebook.insert_staged_pages_prepared(s.page.id,outgoing,&staged,prepare)?
            }else if action=="duplicate"{
                notebook.duplicate_page_prepared(s.page.id,outgoing,target.unwrap(),prepare)?
            }else{
                notebook.switch_page_prepared(s.page.id,outgoing,target.unwrap(),prepare)?
            };
            s.install_page(page,editor);
            Ok(true)
        })
    })
}

#[no_mangle]
pub extern "C" fn canvas_tools() -> *mut c_char {
    result_string(|| session(|s| {
        let contributions = s.editor.contributions();
        let pinned = contributions.pinned_tools();
        let tools: Vec<_> = contributions.catalog_tools().into_iter().map(|g| {
            let id=g.id();
            let group=g.group().map(|group| match contributions.group_mode(group.id) {
                Some(shown)=>json!({"id":shown.shown_as.id,"label":shown.shown_as.label,"mode":shown.mode}),
                None=>json!({"id":group.id,"label":group.label,"compact_label":contributions.compact_label(group.id)}),
            });
            let variant=contributions.tool_family(id).map(|(family,label)|json!({
                "family":family.id,"family_label":family.label,"label":label,"primary":family.members[0].0,
                "selector":family.selector,"shared_parameters":family.shared_parameters,
                "axes":(family.axes)(id).into_iter().map(|axis|json!({
                    "key":axis.key,"label":axis.label,
                    "choices":axis.options.map(|(label,target,_)|(label,target)),
                    "icons":axis.options.map(|(_,_,icon)|contributions.tool(icon).and_then(|t|t.icon())),
                })).collect::<Vec<_>>(),
                "group_pin":pinned.contains(&id),
                "polygon":(family.sides)(id).map(|p|json!({
                    "sides":p.sides,"limits":p.limits,"alias_for":p.alias_for,
                    "default_fallback":p.default_fallback,"side_fallbacks":p.side_fallbacks,
                })),
            }));
            json!({"id":id,"label":g.label(),"browse_label":contributions.library_label(id),"variant":variant,"icon":g.icon(),"icon_color_sample":g.icon_color_sample(),"palette_foreground":g.palette_foreground(),"surfaces":g.surfaces(),"group":group,"gesture":g.gesture().is_some(),"requires_finger_ink":g.requires_finger_ink(),"beyond_page":g.beyond_page(),"file_input":g.file_input(),"menu":g.has_menu(),"readiness":if contributions.is_approved(id){"approved"}else{"work_in_progress"}})
        }).collect();
        Ok(json!({"plugins":canvas_standard::PLUGINS,"tools":tools,"default_shortcuts":pinned}))
    }))
}
/// # Safety
/// id must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_scene(id: *const c_char) -> *mut c_char {
    result_string(|| {
        // SAFETY: The scene tool id stays NUL-terminated and readable until copied.
        let id=unsafe { string(id) }?;
        session(|s| {
            let mut scene=s.editor.render()?;
            scene.groups.push((Transform::default(),s.editor.overlay(&id)?,None));
            let mut value=scene_json(scene);
            attach_coverage_policy(&s.editor,&mut value);
            value["view"]=serde_json::to_value(s.editor.view())?;
            value["print_regions"]=serde_json::to_value(s.editor.print_regions()?)?;
            value["interaction"]=interaction_wire(s.editor.interaction_status(&id)?,s.editor.interaction_prompt(&id)?)?;
            Ok(value)
        })
    })
}
/// # Safety
/// id must point to a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_scene_update(id:*const c_char,reset:bool)->*mut c_char{
    result_string(||{let id=unsafe {
        // SAFETY: The scene tool id stays NUL-terminated and readable until copied.
        string(id)
    }?;session(|s|s.scene_update(&id,reset))})
}
/// Compact scene packet: absent order/live_ids means unchanged, not empty.
///
/// # Safety
/// `id` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the call.
/// Release a non-null result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_scene_delta(id:*const c_char,reset:bool)->*mut c_char{
    result_string(||{let id=unsafe {
        // SAFETY: The delta tool id stays NUL-terminated and readable until copied.
        string(id)
    }?;session(|s|s.scene_delta(&id,reset,true))})
}
/// # Safety
/// id must point to a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_hover(id:*const c_char,x:f64,y:f64)->*mut c_char{
    result_string(||{
        // SAFETY: The hover tool id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?;
        session(|s|{
            let at=canvas_core::Point::new(x,y);
            let paths=s.editor.hover_overlay(&id,at)?;
            Ok(scene_json(Scene{groups:vec![(Transform::default(),paths,None)],unavailable:vec![]}))
        })
    })
}
/// # Safety
/// Keep id readable and NUL-terminated and sample aligned and initialized throughout the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_hover_sample(id:*const c_char,sample:*const CanvasPointerSample)->*mut c_char{
    result_string(||{
        // SAFETY: The hover tool id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?;
        // SAFETY: The hover call holds one initialized sample record for this read.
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
    guard(false,||{let id=unsafe {
        // SAFETY: The control tool id stays NUL-terminated and readable until copied.
        string(id)
    }?;session(|s|s.editor.touch_target(&id,canvas_core::Point::new(x,y)))})
}
/// # Safety
/// Both pointers must be valid NUL-terminated UTF-8 strings for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_preview(id:*const c_char,samples:*const c_char,epoch:i64,start:usize)->*mut c_char{
    // SAFETY: Both strings are borrowed under this entry point’s contract for the call.
    unsafe { preview_packet(id, samples, epoch, start, false) }
}
/// Same scene semantics as canvas_preview, with retained sequence prefixes.
/// # Safety
/// Both pointers must be valid NUL-terminated UTF-8 strings for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_preview_delta(id:*const c_char,samples:*const c_char,epoch:i64,start:usize)->*mut c_char{
    // SAFETY: Both strings are borrowed under this entry point’s contract for the call.
    unsafe { preview_packet(id, samples, epoch, start, true) }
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
/// # Safety
/// If the buffer passes the size, null and alignment guards, it must contain
/// count initialized, readable sample records in one stable allocation.
unsafe fn typed_samples(ptr:*const CanvasPointerSample,count:usize)->Result<Vec<PointerSample>>{
    if count==0{return Ok(vec![]);}
    if count>isize::MAX as usize/std::mem::size_of::<CanvasPointerSample>() || ptr.is_null() || !ptr.is_aligned(){return Err("invalid pointer sample buffer".into());}
    let mut samples=Vec::new();
    samples.try_reserve_exact(count)?;
    for &record in unsafe {
        // SAFETY: Size, alignment and null were checked above. The caller keeps all count
        // records initialized and stable.
        std::slice::from_raw_parts(ptr,count)
    }{samples.push(PointerSample::try_from(record)?);}
    Ok(samples)
}
/// # Safety
/// A non-null id must be a NUL-terminated UTF-8 string. A nonempty sample buffer must
/// contain count aligned, initialized records in one allocation. Hold both inputs
/// readable and unchanged for the duration of the call. A null id is rejected.
#[no_mangle]
pub unsafe extern "C" fn canvas_preview_samples(id:*const c_char,samples:*const CanvasPointerSample,count:usize,epoch:i64,start:usize)->*mut c_char{
    result_string(||{
        // SAFETY: The preview tool id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?;
        // SAFETY: The preview input covers count records and is borrowed only while converting
        // them to owned samples.
        let samples=unsafe{typed_samples(samples,count)}?;
        preview_samples_packet(&id,samples,epoch,start,true)
    })
}
/// Latch the validated invocation at pointer-down, independent of preview
/// availability. A null tool clears the invocation and retained history.
///
/// # Safety
/// If `id` is null, both inputs are ignored. Otherwise `id` and `input` must each point to a
/// readable NUL-terminated UTF-8 string that stays unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_gesture_invocation(id:*const c_char,input:*const c_char)->bool{
    guard(false,||session(|s|{
        s.invocation=None;s.live=None;
        if id.is_null(){return Ok(true);}
        // SAFETY: The non-null invocation id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?;
        let input:Value=serde_json::from_str(&unsafe {
            // SAFETY: The invocation JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?;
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
        // SAFETY: The scene tool id stays NUL-terminated and readable until copied.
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
        // SAFETY: The preview tool id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?;
        // SAFETY: The geometry request keeps count initialized records live through this
        // conversion.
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
    // SAFETY: A live packet owns its metadata CString. The caller ends the borrow before
    // freeing the packet.
    unsafe{packet.as_ref()}.map_or(std::ptr::null(),|p|p.metadata.as_ptr())
}
/// # Safety
/// packet is null or a live geometry packet handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_geometry_data(packet:*const CanvasGeometryPacket)->*const f64{
    // SAFETY: The packet owns the immutable geometry vector until the caller releases it.
    unsafe{packet.as_ref()}.map_or(std::ptr::null(),|p|p.geometry.as_ptr())
}
/// # Safety
/// packet is null or a live geometry packet handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_geometry_count(packet:*const CanvasGeometryPacket)->usize{
    // SAFETY: The caller keeps the packet live while we read the geometry length.
    unsafe{packet.as_ref()}.map_or(0,|p|p.geometry.len())
}
/// # Safety
/// packet is null or an unfreed geometry packet handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_geometry_free(packet:*mut CanvasGeometryPacket){
    if !packet.is_null(){drop(unsafe {
        // SAFETY: The original boxed packet is returned once after its borrowed views expire.
        Box::from_raw(packet)
    });}
}
/// # Safety
/// Same buffer and string requirements as canvas_preview_samples.
#[no_mangle]
pub unsafe extern "C" fn canvas_commit_samples(id:*const c_char,samples:*const CanvasPointerSample,count:usize)->bool{
    clear_native_error();
    guard(false,||{
        // SAFETY: The commit tool id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?;
        // SAFETY: The commit supplies count readable records. Conversion copies them before the
        // gesture is stored.
        let samples=unsafe{typed_samples(samples,count)}?;
        session(|s|{s.commit(&id,&samples)?;Ok(true)})
    })
}
/// # Safety
/// Keep both C strings readable and unchanged through their terminating NUL until return.
unsafe fn preview_packet(id:*const c_char,samples:*const c_char,epoch:i64,start:usize,compact:bool)->*mut c_char{
    result_string(|| {
        // SAFETY: The preview tool id stays NUL-terminated and readable until copied.
        let id = unsafe { string(id) }?;
        let samples: Vec<PointerSample> = serde_json::from_str(&unsafe {
            // SAFETY: The sample JSON stays NUL-terminated and readable until copied.
            string(samples)
        }?)?;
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
            if coverage>0&&preview.uniform_groups.is_empty(){
                if let Some(group)=value["groups"].as_array_mut().and_then(|g|g.last_mut()){
                    group["coverage_count"]=json!(coverage.min(group["paths"].as_array().map_or(0,Vec::len)));
                    group["layer"]=json!(ctx.active_layer);
                }
            }
            if let Some(groups)=value["groups"].as_array_mut(){
                for index in preview.uniform_groups{
                    if let Some(group)=groups.get_mut(index){
                        group["coverage_count"]=json!(group["paths"].as_array().map_or(0,Vec::len));
                        group["layer"]=json!(ctx.active_layer);
                    }
                }
            }
            let mut next_contacts=BTreeMap::new();
            for (index,group) in preview.contact_groups.into_iter().enumerate(){
                let slot=(group.source,index);
                let (mut packet,prefix_bounds)=contact_group(group.transform,&group.contacts,None,if compact{live.contacts.get(&slot)}else{None},buffer);
                if let Some(source)=group.source{
                    packet["replacement"]=json!(source);
                    if let Some(o)=s.editor.document().object(source){packet["layer"]=json!(o.layer);}
                }else{packet["layer"]=json!(ctx.active_layer);}
                value["groups"].as_array_mut().ok_or("missing preview groups")?.push(packet);
                if compact{next_contacts.insert(slot,ContactHistory{contacts:group.contacts,prefix_bounds});}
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
        // SAFETY: Null input is rejected before use. The error is a fresh CString, read before
        // its single reclamation.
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
        // SAFETY: The pointer and count come from the same live, initialized record vector.
        let expected=unsafe{typed_samples(records.as_ptr(),records.len())}?;
        assert_eq!(expected.len(),20001);
        assert_eq!(expected.last().unwrap().position,Point::new(20000.,5.));
        let mut current=vec![];
        for chunk in records.chunks(1024){
            let start=current.len();
            replace_sample_tail(&mut current,start,unsafe {
                // SAFETY: This chunk remains borrowed and supplies both the start pointer and
                // exact element count.
                typed_samples(chunk.as_ptr(),chunk.len())
            }?)?;
        }
        assert_eq!(current,expected);
        let start=19999;
        replace_sample_tail(&mut current,start,vec![expected[20000]])?;
        assert_eq!(current.len(),20000);
        assert_eq!(current[19999],expected[20000]);
        assert!(replace_sample_tail(&mut current,20001,vec![]).is_err());
        assert!(unsafe {
            // SAFETY: The impossible byte length is rejected before constructing a slice or
            // reading any record.
            typed_samples(records.as_ptr(),usize::MAX)
        }.is_err());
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
            assert_eq!(unsafe {
                // SAFETY: The local record is initialized and remains borrowed for this
                // single-element conversion.
                typed_samples(&record,1)
            }?,vec![json]);
        }
        assert!(PointerSample::try_from(CanvasPointerSample{flags:SAMPLE_AZIMUTH,..base}).is_err());
        assert!(PointerSample::try_from(CanvasPointerSample{pressure:2.,..base}).is_err());
        assert!(unsafe {
            // SAFETY: An empty input returns immediately without constructing a slice from
            // null.
            typed_samples(std::ptr::null(),0)
        }?.is_empty());
        assert!(unsafe {
            // SAFETY: The null check rejects a nonempty null buffer before creating a slice.
            typed_samples(std::ptr::null(),1)
        }.is_err());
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
        let mut legacy=Session::open(path.clone())?;
        let mut session=Session::open(path)?;
        let tool=canvas_ink::TOOL;
        let samples=[PointerSample::new(Point::new(10.,20.),0.4),PointerSample::new(Point::new(30.,40.),0.8)];
        legacy.commit(tool,&samples)?;
        session.commit(tool,&samples)?;
        let reference=legacy.scene_delta(tool,true,true)?;
        let mut geometry=Some(Vec::new());
        let mut packet=session.scene_delta_with(tool,true,true,&mut geometry)?;
        expand_numeric(&mut packet,geometry.as_ref().unwrap());
        let initial_revision=session.editor.document_revision();
        assert_eq!(packet.as_object_mut().unwrap().remove("scene_revision"),Some(json!(initial_revision.to_string())));
        assert_eq!(packet,reference);
        let mut geometry=Some(Vec::new());
        let unchanged=session.scene_delta_with(tool,false,true,&mut geometry)?;
        assert!(unchanged.get("order").is_none()&&unchanged.get("live_ids").is_none()&&unchanged.get("order_append").is_none());
        assert_eq!(unchanged["scene_revision"],json!(initial_revision.to_string()));
        assert_eq!(unchanged["groups"].as_array().unwrap().len(),1);
        session.commit(tool,&samples)?;
        legacy.commit(tool,&samples)?;
        let mut geometry=Some(Vec::new());
        let mut changed=session.scene_delta_with(tool,false,true,&mut geometry)?;
        expand_numeric(&mut changed,geometry.as_ref().unwrap());
        assert!(changed.get("order").is_none()&&changed.get("live_ids").is_none());
        assert_eq!(changed.as_object_mut().unwrap().remove("scene_revision"),
            Some(json!(session.editor.document_revision().to_string())));
        let append=changed.as_object_mut().unwrap().remove("order_append").ok_or("missing append")?;
        assert_eq!(append["base_revision"],json!(initial_revision.to_string()));
        for (array,prefix) in [("order","order_prefix"),("live_ids","live_prefix")]{
            let mut ids=reference[array].as_array().unwrap().clone();
            assert_eq!(append[prefix],json!(ids.len()));
            ids.extend_from_slice(append["ids"].as_array().unwrap());
            changed[array]=json!(ids);
        }
        changed["layer_order"]=reference["layer_order"].clone();
        assert_eq!(changed,legacy.scene_delta(tool,false,true)?);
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
        // SAFETY: The commit tool id stays NUL-terminated and readable until copied.
        let id = unsafe { string(id) }?;
        let samples: Vec<PointerSample> = serde_json::from_str(&unsafe {
            // SAFETY: The sample JSON stays NUL-terminated and readable until copied.
            string(samples)
        }?)?;
        session(|s| { s.commit(&id, &samples)?; Ok(true) })
    })
}
#[no_mangle]
pub extern "C" fn canvas_document_paint()->*mut c_char{
    result_string(||session(|s|{
        let doc=s.editor.document();
        let catalog=doc.paint_catalog();
        Ok(json!({"catalog":catalog,"slots":doc.named_palette(),
            "paper_rgb":catalog.paper.as_ref().map(|p|p.resolve(doc.named_palette())),
            "pattern_rgb":catalog.pattern.as_ref().map(|p|p.resolve(doc.named_palette()))}))
    }))
}
/// # Safety
/// input must be a valid NUL-terminated UTF-8 JSON paint catalog.
#[no_mangle]
pub unsafe extern "C" fn canvas_set_document_paint(input:*const c_char)->bool{
    guard(false,||{
        let catalog=serde_json::from_str(&unsafe {
            // SAFETY: The paint catalog JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?;
        session(|s|{
            let changed=s.editor.set_paint_catalog(catalog)?;
            if changed{s.live=None;s.dirty=true;s.mark_recording_partial("document palette changed during recording");}
            Ok(true)
        })
    })
}
/// # Safety
/// tool and key must be valid NUL-terminated UTF-8 strings.
#[no_mangle]
pub unsafe extern "C" fn canvas_select_named_brush_color(tool:*const c_char,key:*const c_char)->bool{
    guard(false,||{
        // SAFETY: The tool id stays NUL-terminated and readable until copied.
        let tool=unsafe{string(tool)}?;
        // SAFETY: The parameter key stays NUL-terminated and readable until copied.
        let key=unsafe{string(key)}?;
        session(|s|{
            let current=s.editor.parameter_panel(&tool)?.ok_or("tool has no paint settings")?;
            if current.values.get("color_slot").is_none(){return Err("tool does not support named swatches".into());}
            let rgb=s.editor.document().named_palette().slots().get(&key).ok_or("unknown document swatch")?.rgb;
            s.editor.apply(&tool,s.editor.active_layer(),json!({"settings":{"color":rgb,"color_slot":key}}))?;
            s.live=None;
            s.mark_recording_partial("named brush color changed during recording");
            Ok(true)
        })
    })
}
#[no_mangle]
pub extern "C" fn canvas_undo() -> bool { guard(false, || session(|s| { s.live=None;let command=s.recording().then_some(canvas_core::SemanticCommand::Undo);let changed=s.record(command,|e|Ok(e.undo()),|v|*v)?; s.dirty|=changed; Ok(changed) })) }
#[no_mangle]
pub extern "C" fn canvas_redo() -> bool { guard(false, || session(|s| { s.live=None;let command=s.recording().then_some(canvas_core::SemanticCommand::Redo);let changed=s.record(command,|e|Ok(e.redo()),|v|*v)?; s.dirty|=changed; Ok(changed) })) }
/// Explicit opt-in; build identifies the compatible native/app revision.
///
/// # Safety
/// `build` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_diagnostic_start(build:*const c_char)->bool{
    guard(false,||{let build=unsafe {
        // SAFETY: The diagnostic build id stays NUL-terminated and readable until copied.
        string(build)
    }?;session(|s|{s.start_diagnostic(build)?;Ok(true)})})
}
/// Stop and return an owned JSON trace. No disk writes or source notebook
/// changes; serialization occurs outside the session mutex. The host
/// must release the string using canvas_free_string.
///
/// # Safety
/// A non-null `partial` must point to a bool slot exclusively writable for this call.
#[no_mangle]
pub unsafe extern "C" fn canvas_diagnostic_stop(partial:*mut bool)->*mut c_char{
    guard(std::ptr::null_mut(),||{
        let trace=session(Session::stop_diagnostic)?;
        let mut bytes=Vec::new();trace.write(&mut bytes)?;
        let data=CString::new(bytes)?.into_raw();
        if !partial.is_null(){unsafe {
            // SAFETY: The non-null flag slot belongs exclusively to this call. Assignment
            // initializes the bool.
            *partial=trace.truncated();
        }}
        Ok(data)
    })
}
/// Verify a diagnostic in an independent editor, never replacing or
/// persisting the live native session.
///
/// # Safety
/// `build` and `bundle` must each point to a readable NUL-terminated UTF-8 string that stays
/// unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_diagnostic_verify(build:*const c_char,bundle:*const c_char)->bool{
    clear_native_error();
    guard(false,||{
        // SAFETY: The verification build id stays NUL-terminated and readable until copied.
        let build=unsafe{string(build)}?;
        if bundle.is_null(){return Err("missing diagnostic bundle".into());}
        // SAFETY: The checked bundle points to caller-owned bytes through a NUL and is borrowed
        // only for parsing.
        let bytes=unsafe{CStr::from_ptr(bundle)}.to_bytes();
        let recording=canvas_core::DiagnosticBundle::read(bytes)?;
        recording.semantic.replay(&build,canvas_standard::contributions()?)?;
        Ok(true)
    })
}
/// Native replay is only initialized in a fresh process. The path is a
/// caller-created private scratch destination, never a path from the trace.
///
/// # Safety
/// `build`, `bundle` and `scratch` must each point to a readable NUL-terminated UTF-8 string
/// that stays unchanged for the call. Keep the scratch path private to the replay.
#[no_mangle]
pub unsafe extern "C" fn canvas_diagnostic_native_start(build:*const c_char,bundle:*const c_char,scratch:*const c_char)->bool{
    guard(false,||{
        // SAFETY: The replay build id stays NUL-terminated and readable until copied.
        let build=unsafe{string(build)}?;
        let path=PathBuf::from(unsafe {
            // SAFETY: The private scratch path stays NUL-terminated and readable until copied.
            string(scratch)
        }?);
        if bundle.is_null()||path.exists(){return Err("invalid native replay workspace".into());}
        let recording=canvas_core::DiagnosticBundle::read(unsafe {
            // SAFETY: The caller keeps the non-null diagnostic bundle terminated and immutable
            // during decoding.
            CStr::from_ptr(bundle)
        }.to_bytes())?;
        if recording.native.truncated{return Err("native diagnostic is truncated".into());}
        let mut slot=lock_session();
        if slot.is_some(){return Err("native replay requires a fresh process".into());}
        let editor=recording.semantic.native_replay_editor(&build,canvas_standard::contributions()?)?;
        let mut s=Session::open(path)?;
        s.editor=editor;s.dirty=false;s.contact_rendering=true;
        *slot=Some(s);Ok(true)
    })
}
/// # Safety
/// `bundle` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_diagnostic_native_finish(bundle:*const c_char)->bool{
    guard(false,||{
        if bundle.is_null(){return Err("missing native diagnostic bundle".into());}
        let recording=canvas_core::DiagnosticBundle::read(unsafe {
            // SAFETY: The replay caller supplies a readable terminated bundle and null was
            // rejected above.
            CStr::from_ptr(bundle)
        }.to_bytes())?;
        session(|s|{recording.semantic.verify_native_end(&s.editor)?;Ok(true)})
    })
}
// Caller holds SAVE_LOCK, which pins the notebook and page while the
// snapshot is flushed. Input can continue against the live editor.
fn flush_current_notebook() -> Result<Notebook> {
    let (book, pending) = session(|s| {
        let pending = s.dirty.then(|| (s.file.clone(), s.label.clone(), s.page.id, s.editor.document().clone()));
        s.dirty = false;
        Ok((s.notebook.clone(), pending))
    })?;
    let Some((path, label, page, document)) = pending else {
        let book = book.ok_or("notebook has not been saved")?;
        book.verify_editor_revision()?;
        return Ok(book);
    };
    match save_page_snapshot(&path, &label, page, &document, book.as_ref()) {
        Ok(saved) => session(|s| {
            s.notebook = Some(saved.clone());
            s.awaiting_first_save = false;
            Ok(saved)
        }),
        Err(error) => {
            session(|s| { s.dirty = true; Ok(()) })?;
            Err(error)
        }
    }
}

#[no_mangle]
pub extern "C" fn canvas_save() -> bool {
    guard(false, || {
        let _save = SAVE_LOCK.lock().map_err(|_| "save lock poisoned")?;
        flush_current_notebook()?;
        Ok(true)
    })
}
/// # Safety
/// ptr must have been returned by one of the string functions above and not freed yet.
#[no_mangle]
pub unsafe extern "C" fn canvas_free_string(ptr: *mut c_char) {
    if !ptr.is_null() { drop(unsafe {
        // SAFETY: The caller transfers the original, unmodified CString allocation back exactly
        // once.
        CString::from_raw(ptr)
    }); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas_core::Point;
    #[test]
    fn notebook_preserves_separate_undo_and_redo_across_page_switches()->Result<()>{
        struct Scratch(PathBuf);
        impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
        let Scratch(path)=&Scratch(std::env::temp_dir().join(format!("canvas-page-history-{}-{stamp}.canvas",std::process::id())));
        let notebook=Notebook::create(path,PageLayout::default())?;
        let mut s=Session::open(path.clone())?;
        let first=s.page.id;
        let pen=canvas_ink::TOOL;
        let samples=|a,b|canvas_core::scenario_samples("pen",&[a,b]);
        s.commit(pen,&samples(Point::new(1742.6475858051901,28.73019470250903),Point::new(125.9875998084703,44.12355950840759)))?;
        let first_doc=s.editor.document().clone();
        assert_eq!(s.scene_update(pen,false)?["can_undo"],true);
        let outgoing=s.dirty.then_some(s.editor.document());
        let next=notebook.append_page(s.page.id,outgoing,PageLayout::default())?;
        let second=next.info.id;
        s.replace_page(next,canvas_standard::contributions()?)?;
        assert_eq!(s.scene_update(pen,false)?["can_undo"],false);
        s.commit(pen,&samples(Point::new(30.,60.),Point::new(90.,120.)))?;
        let second_doc=s.editor.document().clone();
        assert!(s.editor.undo());
        s.dirty=true;
        let next=notebook.switch_page(s.page.id,Some(s.editor.document()),first)?;
        s.replace_page(next,canvas_standard::contributions()?)?;
        assert!(s.editor.can_undo(),"page 1 loses its saved undo");
        assert!(!s.editor.can_redo(),"page 2 redo leaks into page 1");
        assert!(s.editor.undo());
        assert_eq!(s.editor.document().objects().len(),0);
        assert!(s.editor.redo());
        assert_eq!(s.editor.document().objects(),first_doc.objects());

        let next=notebook.switch_page(s.page.id,Some(s.editor.document()),second)?;
        s.replace_page(next,canvas_standard::contributions()?)?;
        let state=s.scene_update(pen,false)?;
        assert_eq!(state["can_undo"],false);
        assert_eq!(state["can_redo"],true);
        assert!(s.editor.redo());
        assert_eq!(s.editor.document().objects(),second_doc.objects());
        assert!(s.editor.can_undo());
        assert!(!s.editor.can_redo());

        let reopened=Session::open(path.clone())?;
        assert!(!reopened.editor.can_undo()&&!reopened.editor.can_redo(),"history is session-local");
        Ok(())
    }

    #[test]
    fn notebook_history_evicts_old_pages_and_rejects_changed_snapshots()->Result<()>{
        let mut histories=PageHistory::default();
        for n in 1..=PageHistory::PAGES+1 {
            let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
            let samples=canvas_core::scenario_samples("pen",&[Point::new(10.,20.),Point::new(90.,30.)]);
            editor.apply_gesture(canvas_ink::TOOL,0,&samples)?;
            histories.park(PageId::new(n as i64).unwrap(),editor.take_history().unwrap());
        }
        assert!(histories.take(PageId::FIRST).is_none());
        let checkpoint=histories.take(PageId::new(2).unwrap()).unwrap();
        let mut changed=Editor::new(Document::default(),canvas_standard::contributions()?)?;
        assert!(!changed.restore_history(checkpoint));
        assert!(!changed.can_undo());
        assert_eq!(histories.entries.len(),PageHistory::PAGES-1);
        Ok(())
    }

    #[test]
    fn native_session_diagnostic_observes_commits_without_reexecution()->Result<()>{
        let mut s=Session::open(std::env::temp_dir().join(format!("canvas-diagnostic-session-test-{}.canvas",std::process::id())))?;
        s.set_view(canvas_core::Viewport{offset:Point::new(8.,11.),scale:1.5,rotation:0.})?;
        s.start_diagnostic("fixture".into())?;
        let samples=canvas_core::scenario_samples("pen",&[Point::new(10.,20.),Point::new(90.,30.)]);
        s.commit(canvas_ink::TOOL,&samples)?;
        assert_eq!(s.editor.document().objects().len(),1);
        s.set_view(canvas_core::Viewport::default())?;
        let trace=s.stop_diagnostic()?;
        assert_eq!(trace.event_count(),2);
        let mut bytes=vec![];trace.write(&mut bytes)?;
        let loaded=canvas_core::SemanticRecording::read(bytes.as_slice())?;
        let replay=loaded.replay("fixture",canvas_standard::contributions()?)?;
        assert_eq!(replay.document(),s.editor.document());
        assert_eq!(replay.view(),s.editor.view());
        // Start again on the existing drawing with prior history. The
        // first new edit is replayable without copying the historical stack.
        s.start_diagnostic("fixture".into())?;
        s.commit(canvas_ink::TOOL,&samples)?;
        let trace=s.stop_diagnostic()?;
        assert!(!trace.truncated());
        let replay=trace.replay("fixture",canvas_standard::contributions()?)?;
        assert_eq!(replay.document(),s.editor.document());
        // Crossing the initial undo boundary must not be misrepresented.
        s.start_diagnostic("fixture".into())?;
        let command=Some(canvas_core::SemanticCommand::Undo);
        assert!(s.record(command,|e|Ok(e.undo()),|v|*v)?);
        let trace=s.stop_diagnostic()?;
        assert!(trace.truncated());
        assert!(trace.replay("fixture",canvas_standard::contributions()?).is_err());
        Ok(())
    }
    #[test]
    fn diagnostic_replays_an_existing_paper_grid_and_discloses_later_changes()->Result<()> {
        let mut s=Session::open(std::env::temp_dir().join(format!("canvas-diagnostic-paper-{}.canvas",std::process::id())))?;
        let tool="phenix.geometry.line-tool";
        s.editor.set_paper_grid(canvas_core::paper::PaperGrid::new(1,24.,24.).unwrap());
        s.editor.update_parameter(tool,"snap_to_paper",json!("lines"))?;
        s.start_diagnostic("paper-fixture".into())?;
        let samples=canvas_core::scenario_samples("pen",&[Point::new(33.,50.),Point::new(84.,50.)]);
        s.commit(tool,&samples)?;
        let last=s.editor.document().objects().last().ok_or("missing authored line")?;
        assert_eq!(last.payload["start"],json!({"x":33.,"y":48.}));
        assert_eq!(last.payload["end"],json!({"x":84.,"y":48.}));
        let trace=s.stop_diagnostic()?;
        let mut bytes=Vec::new();
        trace.write(&mut bytes)?;
        let replay=canvas_core::SemanticRecording::read(bytes.as_slice())?
            .replay("paper-fixture",canvas_standard::contributions()?)?;
        assert_eq!(replay.document(),s.editor.document());
        let mut s=Session::open(std::env::temp_dir().join(format!("canvas-diagnostic-paper-partial-{}.canvas",std::process::id())))?;
        s.start_diagnostic("paper-fixture".into())?;
        s.editor.set_paper_grid(canvas_core::paper::PaperGrid::new(4,32.,32.).unwrap());
        s.mark_recording_partial("paper grid changed during recording");
        let partial=s.stop_diagnostic()?;
        assert!(partial.truncated());
        let err=partial.replay("paper-fixture",canvas_standard::contributions()?).err().ok_or("partial replay accepted")?;
        assert!(err.to_string().contains("paper grid changed during recording"));
        Ok(())
    }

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
    fn native_append_packets_are_bounded_and_reset_matches_full_order()->Result<()>{
        let path=std::env::temp_dir().join(format!("canvas-native-append-{}.canvas",std::process::id()));
        let mut s=Session::open(path)?;
        let tool=canvas_ink::TOOL;
        let samples=[PointerSample::new(Point::new(10.,20.),0.4),PointerSample::new(Point::new(30.,40.),0.8)];
        s.commit(tool,&samples)?;
        let shape=s.editor.document().objects()[0].clone();
        let mut document=Document::default();
        for i in 0..10_000{
            document.insert_placed(0,&shape.type_id,shape.schema,(*shape.payload).clone(),vec![],
                Transform::translation(Point::new(1000.+f64::from(i),1000.)))?;
        }
        let doc_len=document.objects().len();
        s.editor=Editor::new(document,canvas_standard::contributions()?)?;
        s.contact_rendering=true;
        let full=s.scene_delta_with(tool,true,true,&mut Some(Vec::new()))?;
        let mut order=full["order"].as_array().unwrap().clone();
        assert_eq!(doc_len,order.len());
        s.commit(tool,&samples)?;
        let append=s.scene_delta_with(tool,false,true,&mut Some(Vec::new()))?;
        assert!(append.get("order").is_none()&&append.get("live_ids").is_none());
        let delta=&append["order_append"];
        assert_eq!(delta["base_revision"],full["scene_revision"]);
        assert_ne!(append["scene_revision"],full["scene_revision"]);
        assert_eq!(delta["order_prefix"],json!(doc_len));
        assert_eq!(delta["live_prefix"],json!(doc_len));
        let ids=delta["ids"].as_array().unwrap();
        assert_eq!(ids.len(),1);
        assert!(serde_json::to_vec(&append)?.len()<2048);
        order.extend_from_slice(ids);
        let reset=s.scene_delta_with(tool,true,true,&mut Some(Vec::new()))?;
        assert_eq!(reset["order"],json!(order));
        assert_eq!(reset["live_ids"],json!(order));
        s.commit(tool,&samples)?;s.commit(tool,&samples)?;
        let skipped=s.scene_delta_with(tool,false,true,&mut Some(Vec::new()))?;
        assert!(skipped.get("order_append").is_none());
        assert_eq!(skipped["order"].as_array().unwrap().len(),doc_len+3);
        assert!(s.editor.undo());
        let undo=s.scene_delta_with(tool,false,true,&mut Some(Vec::new()))?;
        assert!(undo.get("order_append").is_none());
        assert_eq!(undo["order"].as_array().unwrap().len(),doc_len+2);
        s.commit(tool,&samples)?;
        let legacy=s.scene_delta(tool,false,true)?;
        assert!(legacy.get("order_append").is_none());
        assert_eq!(legacy["order"].as_array().unwrap().len(),doc_len+3);
        Ok(())
    }
    #[test]
    #[ignore="observational release benchmark, no wall-clock gate"]
    fn native_append_publication_benchmark()->Result<()>{
        use std::{hint::black_box,time::Instant};
        let tool=canvas_ink::TOOL;
        let path=std::env::temp_dir().join(format!("canvas-order-measure-{}.canvas",std::process::id()));
        let mut seed=Session::open(path.clone())?;
        let samples=[PointerSample::new(Point::new(10.,20.),0.4),PointerSample::new(Point::new(30.,40.),0.8)];
        seed.commit(tool,&samples)?;
        let shape=seed.editor.document().objects()[0].clone();
        println!("objects\ttransport\tmetadata_bytes\tmedian_ms\tp95_ms");
        for count in [100,1_000,10_000]{
            let mut document=Document::default();
            for i in 0..count{
                document.insert_placed(0,&shape.type_id,shape.schema,(*shape.payload).clone(),vec![],
                    Transform::translation(Point::new(1000.+f64::from(i),1000.)))?;
            }
            let mut s=Session::open(path.clone())?;
            s.editor=Editor::new(document,canvas_standard::contributions()?)?;
            s.contact_rendering=true;
            s.scene_delta_with(tool,true,true,&mut Some(Vec::new()))?;
            let mut results=[Vec::new(),Vec::new()];
            let mut size=[0,0];
            for i in 0..34{
                for mode in [i%2,(i+1)%2]{
                    s.commit(tool,&samples)?;
                    let start=Instant::now();
                    let mut geometry=Some(Vec::new());
                    let update=s.scene_delta_with(tool,false,mode!=0,&mut geometry)?;
                    let bytes=black_box(serde_json::to_vec(&update)?);
                    let duration=start.elapsed().as_secs_f64()*1000.;
                    if mode!=0{assert_eq!(update["order_append"]["ids"].as_array().unwrap().len(),1);}
                    else{assert_eq!(update["order"].as_array().unwrap().len(),count as usize+1);}
                    size[mode]=bytes.len();
                    if i>=3{results[mode].push(duration);}
                    assert!(s.editor.undo());
                    s.scene_delta_with(tool,false,true,&mut Some(Vec::new()))?;
                }
            }
            for (mode,timings) in results.iter_mut().enumerate(){
                timings.sort_unstable_by(f64::total_cmp);
                let label=if mode==0{"full"}else{"suffix"};
                println!("{count}\t{label}\t{}\t{:.3}\t{:.3}",size[mode],timings[15],timings[29]);
            }
        }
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
///
/// # Safety
/// `id`, `key` and `value` must each point to a readable NUL-terminated UTF-8 string that stays
/// unchanged for the call. Release a non-null result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_set_parameter(id:*const c_char,key:*const c_char,value:*const c_char)->*mut c_char{
    result_string(||{
        // SAFETY: The tool id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?;let key=unsafe {
            // SAFETY: The parameter key stays NUL-terminated and readable until copied.
            string(key)
        }?;
        let value:Value=serde_json::from_str(&unsafe {
            // SAFETY: The parameter JSON stays NUL-terminated and readable until copied.
            string(value)
        }?)?;
        let result=session(|s|{
            let command=s.recording().then(||canvas_core::SemanticCommand::Parameter{tool:id.clone(),key:key.clone(),value:value.clone()});
            let outcome=s.record(command,|e|e.update_parameter(&id,&key,value),|v|v.changed)?;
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
    session(|s|{
        s.live=None;
        let command=(s.recording()&&s.editor.diagnostic_action_allowed(id,&input))
            .then(||canvas_core::SemanticCommand::Action{tool:id.into(),input:input.clone()});
        let changed=s.record(command,|e|e.apply(id,e.active_layer(),input),|v|*v)?;
        s.dirty|=changed;Ok(())
    })
}
/// # Safety
/// `id` and `input` must each point to a readable NUL-terminated UTF-8 string that stays
/// unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_action(id:*const c_char,input:*const c_char)->bool {
    guard(false,||{
        perform_action(&unsafe {
            // SAFETY: The action id stays NUL-terminated and readable until copied.
            string(id)
        }?,serde_json::from_str(&unsafe {
            // SAFETY: The action JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?)?;
        Ok(true)
    })
}
/// A read-only presentation snapshot. Only the trusted Qt frontend registry
/// consumes these rows; no paths, asset bytes or mutations are exposed here.
/// # Safety
/// type_id must point to a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_frame_rows(type_id: *const c_char) -> *mut c_char {
    result_string(||{
        // SAFETY: The placement type id stays NUL-terminated and readable until copied.
        let kind=unsafe{string(type_id)}?;
        session(|s|Ok(json!(s.editor.visible_objects().enumerate()
            .filter(|(_,o)|o.type_id==kind).take(128)
            .map(|(order,o)|{
                let editable=s.editor.document().editable_object(o.id).is_some();
                json!({"id":o.id.to_string(),"order":order,"transform":o.transform.0,
                    "payload":o.payload,"name":o.display_name,"editable":editable,"locked":!editable})
            }).collect::<Vec<_>>())))
    })
}

/// Use the same scoped, front-to-back artwork picking as ordinary selection.
#[no_mangle]
pub extern "C" fn canvas_context_placement(x:f64,y:f64,selected:bool)->*mut c_char{
    result_string(||session(|s|{
        let e=&s.editor;
        let scope=e.document().layer_scope(e.active_layer());
        let has_selection=!e.selection().is_empty();
        let layer=e.active_layer().to_string();
        let id=if selected{
            if e.selection().len()!=1{return Ok(json!({"occupied":true,"has_selection":has_selection,"layer":layer}));}
            e.selection().first().copied()
        }else{
            let at=e.view().to_document(Point::new(x,y));
            let hit=e.read("").hit_test(at,7./e.view().scale)?;
            if hit.is_some(){hit}
            else if let Some(owner)=scope.and_then(|id|e.document().editable_object(id)){
                // The current frame's own outline belongs to its parent scope.
                // Keep its context reachable from inside, without picking any
                // of the other artwork in that parent.
                let on_border=e.read("").paths_hit(owner.id,at,7./e.view().scale)?;
                on_border.then_some(owner.id)
            }else{None}
        };
        let Some(o)=id.and_then(|id|e.document().editable_object(id)) else{
            return Ok(json!({"occupied":false,"has_selection":has_selection,"layer":layer}));
        };
        let title=o.display_name.as_deref().or_else(||["name","label","title"].into_iter()
            .find_map(|k|o.payload[k].as_str().filter(|v|!v.trim().is_empty()))).unwrap_or("");
        Ok(json!({"id":o.id.to_string(),"type":o.type_id,"name":title,"attached":o.attachment.is_some(),
            "scope":e.document().is_layer_scope(o.id),"inside":scope==Some(o.id),"occupied":true,
            "has_selection":has_selection,"layer":layer}))
    }))
}

/// Page-local placement index. Only metadata is published; not authored
/// frame payloads, resource bytes, or runtime playback state.
///
/// # Safety
/// `types` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call. Release a non-null result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_index_placements(types:*const c_char)->*mut c_char{
    result_string(||{
        let types:Vec<String>=serde_json::from_str(&unsafe {
            // SAFETY: The type filter JSON stays NUL-terminated and readable until copied.
            string(types)
        }?)?;
        if types.len()>32||types.iter().any(|t|t.len()>96){return Err("invalid index filters".into());}
        session(|s|{
            let d=s.editor.document();
            Ok(json!(d.objects().iter().filter(|o|types.contains(&o.type_id)).take(4096).map(|o|{
                let title=o.display_name.as_deref().or_else(||["name","label","title"].into_iter().find_map(|k|
                    o.payload[k].as_str().filter(|v|!v.trim().is_empty()))).unwrap_or("");
                json!({"id":o.id.to_string(),"type":o.type_id,"name":title,"kind":o.payload["kind"].as_str(),
                    "visible":d.layer_access(o.layer,false),"editable":d.layer_access(o.layer,true)&&!o.geometry_unavailable,
                    "nested":d.layer_scope(o.layer).is_some(),"attached":o.attachment.is_some()})
            }).collect::<Vec<_>>()))
        })
    })
}

/// # Safety
/// `id`, `op` and `label` must each point to a readable NUL-terminated UTF-8 string that stays
/// unchanged for the call. Release a non-null result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_manage_placement(id:*const c_char,op:*const c_char,label:*const c_char)->*mut c_char{
    result_string(||{
        // SAFETY: The placement id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?.parse::<u64>()?;
        // SAFETY: The placement operation stays NUL-terminated and readable until copied.
        let op=unsafe{string(op)}?;
        // SAFETY: The placement label stays NUL-terminated and readable until copied.
        let name=unsafe{string(label)}?;
        session(|s|{
            let result=(||->Result<Option<u64>>{
                if s.recording(){return Err("finish the recording first".into());}
                match op.as_str(){
                    "enter"=>{s.editor.focus_frame_layers(Some(id))?;Ok(None)}
                    "leave"=>{
                        if s.editor.document().layer_scope(s.editor.active_layer())!=Some(id){return Err("frame focus changed".into());}
                        s.editor.focus_frame_layers(None)?;Ok(None)
                    }
                    "delete"=>{s.editor.delete_placement(id)?;Ok(None)}
                    "rename"=>{s.editor.rename_placement(id,&name)?; Ok(None)}
                    "duplicate"=>{
                        let gutter=24./s.editor.view().scale;
                        let offset=s.editor.placement_bounds(id)?.map_or(gutter,|[l,_,r,_]|r-l+gutter);
                        Ok(Some(s.editor.duplicate_placement(id,&name,Point::new(offset,0.))?))
                    }
                    _=>Err("unknown placement action".into())
                }
            })();
            Ok(match result{
                Ok(id)=>{s.live=None;s.dirty=true;json!({"ok":true,"id":id.map(|id|id.to_string())})}
                Err(e)=>json!({"ok":false,"error":e.to_string()})
            })
        })
    })
}

/// # Safety
/// `id` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_reveal_placement(id:*const c_char,x:f64,y:f64,w:f64,h:f64)->bool{
    guard(false,||{
        // SAFETY: The placement id stays NUL-terminated and readable until copied.
        let id=unsafe{string(id)}?.parse::<u64>()?;
        if ![x,y,w,h].iter().all(|v|v.is_finite())||w<=36.||h<=36.{return Err("viewport is too small".into());}
        session(|s|{
            let o=s.editor.document().object(id).ok_or("frame no longer exists")?;
            if !s.editor.document().layer_access(o.layer,false){return Err("frame is hidden".into());}
            let [l,t,r,b]=s.editor.placement_bounds(id)?.ok_or("frame has no visible bounds")?;
            let view=s.editor.view();
            let from=view.to_screen(Point::new((l+r)*0.5,(t+b)*0.5));
            let (mut width,mut height)=(0.0_f64,0.0_f64);
            for p in [Point::new(l,t),Point::new(r,t),Point::new(r,b),Point::new(l,b)]{
                let p=view.to_screen(p);width=width.max((p.x-from.x).abs()*2.);
                height=height.max((p.y-from.y).abs()*2.);
            }
            let factor=((w-36.)/width.max(1.)).min((h-36.)/height.max(1.)).min(1.0/view.scale)
                .clamp(0.01/view.scale,100./view.scale);
            s.set_view(view.reanchor_rotated(from,Point::new(x+w*0.5,y+h*0.5),factor,0.)?)?;
            Ok(true)
        })
    })
}

/// Structured errors for contextual editing, using the same transaction
/// as every other action rather than a frontend-specific mutation path.
///
/// # Safety
/// `id` and `input` must each point to a readable NUL-terminated UTF-8 string that stays
/// unchanged for the call. Release a non-null result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_action_result(id:*const c_char,input:*const c_char)->*mut c_char{
    result_string(||{
        let result=perform_action(&unsafe {
            // SAFETY: The action id stays NUL-terminated and readable until copied.
            string(id)
        }?,serde_json::from_str(&unsafe {
            // SAFETY: The action JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?);
        Ok(match result{Ok(())=>json!({"ok":true}),Err(e)=>json!({"ok":false,"error":e.to_string()})})
    })
}
/// # Safety
/// `tool` and `id` must each point to a readable NUL-terminated UTF-8 string that stays
/// unchanged for the call. Release a non-null result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_object_properties(tool:*const c_char,id:*const c_char)->*mut c_char{
    result_string(||{
        // SAFETY: The tool id stays NUL-terminated and readable until copied.
        let tool=unsafe{string(tool)}?;let id=unsafe {
            // SAFETY: The object id stays NUL-terminated and readable until copied.
            string(id)
        }?.parse::<u64>()?;
        session(|s|s.editor.read(&tool).object_property_panel(id))
    })
}
/// # Safety
/// `input` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_view(input:*const c_char)->bool {
    guard(false,||{
        let view=serde_json::from_str(&unsafe {
            // SAFETY: The view JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?;
        session(|s|{s.set_view(view)?; Ok(true)})
    })
}
/// Apply a normalized navigation gesture against an explicit starting view.
/// The host owns contact tracking, not viewport math or scale limits.
///
/// # Safety
/// `base` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_navigate(base:*const c_char,from_x:f64,from_y:f64,to_x:f64,to_y:f64,factor:f64,rotation:f64)->bool{
    guard(false,||{
        let view:canvas_core::Viewport=serde_json::from_str(&unsafe {
            // SAFETY: The starting view JSON stays NUL-terminated and readable until copied.
            string(base)
        }?)?;
        let next=view.reanchor_rotated(canvas_core::Point::new(from_x,from_y),canvas_core::Point::new(to_x,to_y),factor,rotation)?;
        session(|s|{s.set_view(next)?;Ok(true)})
    })
}
#[no_mangle]
pub extern "C" fn canvas_screen_extent(width:f64,height:f64)->bool{
    guard(false,||session(|s|{
        let command=s.recording().then_some(canvas_core::SemanticCommand::Extent{width,height});
        s.record(command,|e|{let changed=e.screen_extent()!=[width,height];e.set_screen_extent(width,height)?;Ok(changed)},|v|*v)?;
        Ok(true)
    }))
}
/// # Safety
/// `id` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_activate_tool(id:*const c_char)->bool{
    guard(false,||{
        // SAFETY: The tool id stays NUL-terminated and readable until copied.
        let tool=unsafe{string(id)}?;
        session(|s|{s.activate_tool(&tool)?;Ok(true)})
    })
}
#[no_mangle]
pub extern "C" fn canvas_interaction_profile(construction:bool)->bool{
    guard(false,||session(|s|{
        let profile=if construction{canvas_core::InteractionProfile::Construction}else{canvas_core::InteractionProfile::Normal};
        let command=s.recording().then_some(canvas_core::SemanticCommand::Profile{construction});
        s.record(command,|e|{let changed=e.interaction_profile()!=profile;e.set_interaction_profile(profile)?;Ok(changed)},|v|*v)?;
        s.live=None;Ok(true)
    }))
}
#[no_mangle]
pub extern "C" fn canvas_set_quick_draw(enabled:bool)->bool{
    guard(false,||session(|s|{
        if s.recording(){return Err("Stop diagnostic recording before changing Quick draw".into());}
        s.editor.set_quick_draw(enabled);
        s.live=None;Ok(true)
    }))
}
/// Set the device paper color for contrast on legacy or unstyled pages.
#[no_mangle]
pub extern "C" fn canvas_set_fallback_paper(r:u8,g:u8,b:u8)->bool{
    guard(false,||session(|s|Ok(s.editor.set_fallback_paper(canvas_core::Color(r,g,b)))))
}

#[no_mangle]
pub extern "C" fn canvas_set_paper_grid(pattern:u32,x:f64,y:f64)->bool{
    guard(false,||session(|s|{
        let grid=canvas_core::paper::PaperGrid::new(pattern,x,y).ok_or("invalid paper grid")?;
        s.live=None;
        s.editor.set_paper_grid(grid);
        s.mark_recording_partial("paper grid changed during recording");
        Ok(true)
    }))
}

/// Visit marks synchronously; the host retains the callback and user pointer.
#[no_mangle]
pub extern "C" fn canvas_paper_visit(pattern:u32,x:f64,y:f64,scale:f64,left:f64,top:f64,right:f64,bottom:f64,
    emit:Option<extern "C" fn(*mut std::ffi::c_void,bool,f64,f64,f64,f64)>,user:*mut std::ffi::c_void){
    use canvas_core::paper::{PaperGrid,PaperMark};
    let (Some(grid),Some(emit))=(PaperGrid::new(pattern,x,y),emit)else{return;};
    grid.marks([left,top,right,bottom],scale,|mark|match mark{
        PaperMark::Line(a,b)=>emit(user,false,a.x,a.y,b.x,b.y),
        PaperMark::Dot(p)=>emit(user,true,p.x,p.y,0.,0.),
    });
}

#[no_mangle]
pub extern "C" fn canvas_input_precision(factor:f64)->bool{
    guard(false,||session(|s|{
        let command=s.recording().then_some(canvas_core::SemanticCommand::Precision{factor});
        s.record(command,|e|{let changed=e.input_precision()!=factor;e.set_input_precision(factor)?;Ok(changed)},|v|*v)?;
        Ok(true)
    }))
}
/// Write pending work to an unused staging path without flushing the primary.
///
/// # Safety
/// `path` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_recover_notebook(path:*const c_char)->bool {
    guard(false,||{
        let path=PathBuf::from(unsafe {
            // SAFETY: The recovery path stays NUL-terminated and readable until copied.
            string(path)
        }?);
        let _save=SAVE_LOCK.lock().map_err(|_|"save lock poisoned")?;
        let (book,label,page,document)=session(|s|Ok((s.notebook.clone(),s.label.clone(),s.page,s.editor.document().clone())))?;
        if let Some(book)=book{book.recovery_copy(&path,page,&document)?;}else{Notebook::first_editor_save(&path,&label,&document)?;}
        Ok(true)
    })
}
/// Export a standalone copy of the active notebook, not just its active page.
/// The destination must be a new local staging file.
///
/// # Safety
/// The path must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_export_notebook(path: *const c_char) -> bool {
    guard(false, || {
        let path = PathBuf::from(unsafe {
            // SAFETY: The staging path stays NUL-terminated and readable until copied.
            string(path)
        }?);
        let _save = SAVE_LOCK.lock().map_err(|_| "save lock poisoned")?;
        flush_current_notebook()?.snapshot_to(&path)?;
        Ok(true)
    })
}

#[no_mangle]
pub extern "C" fn canvas_asset_len(id:u64)->usize{
    guard(0,||session(|s|Ok(s.editor.document().asset(id).ok_or("missing asset")?.bytes.len())))
}
/// # Safety
/// A non-null `dst` must be exclusively writable for `len` bytes and disjoint from the document
/// and its asset storage.
#[no_mangle]
pub unsafe extern "C" fn canvas_asset_copy(id:u64,dst:*mut u8,len:usize)->bool{
    guard(false,||session(|s|{
        let bytes=&s.editor.document().asset(id).ok_or("missing asset")?.bytes;
        if dst.is_null()||bytes.len()!=len{return Ok(false);}
        // SAFETY: The locked document owns len bytes. The caller supplies a separate writable
        // buffer of that size.
        unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),dst,len);}
        Ok(true)
    }))
}

/// # Safety
/// id must be valid NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn canvas_context_menu(id:*const c_char,x:f64,y:f64,global:bool)->*mut c_char{
    result_string(||{let id=unsafe {
        // SAFETY: The context menu id stays NUL-terminated and readable until copied.
        string(id)
    }?;session(|s|Ok(serde_json::to_value(s.editor.routed_context_menu(&id,canvas_core::Point::new(x,y),global)?)?))})
}
/// # Safety
/// id must be valid NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn canvas_pen_context_menu(id:*const c_char,x:f64,y:f64)->*mut c_char{
    result_string(||{let id=unsafe {
        // SAFETY: The pen menu id stays NUL-terminated and readable until copied.
        string(id)
    }?;session(|s|Ok(serde_json::to_value(s.editor.pen_context_menu(&id,canvas_core::Point::new(x,y))?)?))})
}
/// # Safety
/// tool must be a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn canvas_hold_settings(tool:*const c_char,x:f64,y:f64)->*mut c_char{
    result_string(||{let tool=unsafe {
        // SAFETY: The tool id stays NUL-terminated and readable until copied.
        string(tool)
    }?;session(|s|Ok(serde_json::to_value(s.editor.hold_settings(&tool,canvas_core::Point::new(x,y))?)?))})
}

/// # Safety
/// id must be valid NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn canvas_touch_context_menu(id:*const c_char,x:f64,y:f64)->*mut c_char{
    result_string(||{let id=unsafe {
        // SAFETY: The touch menu id stays NUL-terminated and readable until copied.
        string(id)
    }?;session(|s|{
        let (blocked,menu)=s.editor.touch_context_menu(&id,canvas_core::Point::new(x,y))?;
        Ok(json!({"blocked":blocked,"sections":menu.map(|m|m.sections).unwrap_or_default()}))
    })})
}
/// # Safety
/// id must be valid NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn canvas_keyboard_selection_context(id:*const c_char)->*mut c_char{
    result_string(||{let id=unsafe {
        // SAFETY: The menu tool id stays NUL-terminated and readable until copied.
        string(id)
    }?;session(|s|Ok(
        s.editor.keyboard_selection_context(&id)?.map_or(Value::Null,|(at,menu)|json!({"position":at,"sections":menu.sections}))
    ))})
}
/// # Safety
/// `id` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the call.
/// Release a non-null result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_menu(id:*const c_char)->*mut c_char{
    result_string(||{let id=unsafe {
        // SAFETY: The menu tool id stays NUL-terminated and readable until copied.
        string(id)
    }?;session(|s|{
        let mut menu=serde_json::to_value(s.editor.menu(&id)?)?;
        if let Some(rows)=s.editor.row_panel(&id)?{menu["rows_panel"]=serde_json::to_value(rows)?;}
        let panel=s.editor.parameter_panel(&id)?;
        // Optional quick-control hints are independent of navigation.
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
/// # Safety
/// `snapshot` must be null or the original live handle from
/// `canvas_parameter_preview_snapshot`. End all borrows first and release the handle only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_parameter_preview_snapshot_free(snapshot:*mut CanvasParameterPreviewSnapshot){
    if !snapshot.is_null(){drop(unsafe {
        // SAFETY: This is the original preview Box, returned once after all preview readers
        // finish.
        Box::from_raw(snapshot)
    });}
}
/// # Safety
/// A non-null `snapshot` must be a live parameter preview snapshot, held read-only for the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_parameter_preview_asset_len(snapshot:*const CanvasParameterPreviewSnapshot,id:u64)->usize{
    guard(0,||Ok(unsafe {
        // SAFETY: The caller holds the immutable preview snapshot while the asset length is
        // read.
        snapshot.as_ref()
    }.and_then(|s|s.0.asset_bytes(id)).map_or(0,|b|b.len())))
}
/// # Safety
/// Keep the preview snapshot live and immutable during the copy. A non-null `dst` must be
/// exclusively writable for `len` bytes and disjoint from all snapshot storage.
#[no_mangle]
pub unsafe extern "C" fn canvas_parameter_preview_asset_copy(snapshot:*const CanvasParameterPreviewSnapshot,id:u64,dst:*mut u8,len:usize)->bool{
    guard(false,||{
        // SAFETY: The caller keeps the preview snapshot live until its asset bytes have been
        // copied.
        let bytes=unsafe{snapshot.as_ref()}.and_then(|s|s.0.asset_bytes(id)).ok_or("missing preview asset")?;
        if dst.is_null()||len!=bytes.len(){return Ok(false);}
        // SAFETY: The lengths match and the caller owns a writable destination disjoint from
        // the borrowed asset.
        unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),dst,len);}
        Ok(true)
    })
}
/// Read-only contextual preview using the ordinary render vocabulary.
/// The caller retains the snapshot until all work completes.
///
/// # Safety
/// Hold the preview snapshot live and immutable throughout the call. `requests` must point to a
/// readable NUL-terminated UTF-8 string that stays unchanged for the call. Release a non-null
/// result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_parameter_preview_sweeps(snapshot:*const CanvasParameterPreviewSnapshot,requests:*const c_char)->*mut c_char{
    result_string(||{
        // SAFETY: The host retains the read-only preview snapshot until every sweep in this
        // request completes.
        let snapshot=unsafe{snapshot.as_ref()}.ok_or("missing preview snapshot")?;
        let requests:Vec<canvas_core::SweepRequest>=serde_json::from_str(&unsafe {
            // SAFETY: The sweep request JSON stays NUL-terminated and readable until copied.
            string(requests)
        }?)?;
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
        result_string(||Ok(serde_json::to_value(canvas_standard::contributions()?.input_profile())?))
    }
    /// # Safety
    /// Valid NUL-terminated profile JSON; returned handle is owned by caller.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_new(profile:*const c_char)->*mut Router {
        guard(std::ptr::null_mut(),||{
            let bindings:Vec<Binding>=serde_json::from_str(&unsafe {
                // SAFETY: The profile JSON stays NUL-terminated and readable until copied.
                string(profile)
            }?)?;
            let router=Router::new(bindings)?;
            Ok(Box::into_raw(Box::new(router)))
        })
    }
    /// # Safety
    /// Live, exclusive handle and valid frame JSON; no concurrent calls.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_update(router:*mut Router,frame:*const c_char)->*mut c_char {
        result_string(||{
            // SAFETY: The host grants this update exclusive access to the live input router.
            let router=unsafe{router.as_mut()}.ok_or("missing input router")?;
            let frame:Frame=serde_json::from_str(&unsafe {
                // SAFETY: The frame JSON stays NUL-terminated and readable until copied.
                string(frame)
            }?)?;
            Ok(serde_json::to_value(router.update(&frame))?)
        })
    }
    /// # Safety
    /// Live exclusive router and valid NUL-terminated contact JSON.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_touch_tap(router:*mut Router,phase:i32,time:u64,contacts:*const c_char)->i32{
        guard(0,||{
            // SAFETY: Tap processing has exclusive access to the router until this call
            // returns.
            let router=unsafe{router.as_mut()}.ok_or("missing input router")?;
            let contacts:Vec<canvas_input::TapContact>=serde_json::from_str(&unsafe {
                // SAFETY: The contact JSON stays NUL-terminated and readable until copied.
                string(contacts)
            }?)?;
            Ok(router.touch_tap(phase,time,&contacts))
        })
    }
    /// # Safety
    /// Live, exclusive handle.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_reset(router:*mut Router) {
        if let Some(router)=unsafe {
            // SAFETY: The live router is exclusively borrowed for the synchronous reset.
            router.as_mut()
        } { router.reset(); }
    }
    /// # Safety
    /// Non-null handle returned by canvas_input_new, freed exactly once.
    #[no_mangle]
    pub unsafe extern "C" fn canvas_input_free(router:*mut Router) {
        if !router.is_null(){drop(unsafe {
            // SAFETY: The pointer came from Box::into_raw in canvas_input_new and is returned
            // once after use.
            Box::from_raw(router)
        });}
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
#[test]
fn a_notebook_can_still_be_edited_and_saved_after_a_tool_panicked()->Result<()>{
    struct Scratch(PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
    let Scratch(path)=&Scratch(std::env::temp_dir().join(format!("canvas-panic-{}.canvas",std::process::id())));
    open_notebook(path.clone(),None)?;
    let line=|y|canvas_core::scenario_samples("pen",&[Point::new(30.,y),Point::new(90.,y)]);
    assert!(guard(false,||session(|s|{s.commit(canvas_ink::TOOL,&line(40.))?;s.dirty=true;Ok(true)})));
    assert!(canvas_save());
    // The edit is applied, but the call never gets to mark the notebook as changed.
    assert!(!guard(false,||session(|s|{s.commit(canvas_ink::TOOL,&line(80.))?;s.dirty=false;panic!("tool")})));
    assert!(canvas_save());
    assert_eq!(Notebook::open(path)?.active_page()?.document.objects().len(),2);
    assert!(canvas_undo()&&canvas_save());
    assert_eq!(Notebook::open(path)?.active_page()?.document.objects().len(),1);
    Ok(())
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
        const GUIDE:&str="phenix.geometry.guide.cubic";
        const TOOL:&str="phenix.selection.select";
        let payload=json!({"points":[{"x":30.,"y":80.},{"x":60.,"y":20.},{"x":100.,"y":140.},{"x":130.,"y":80.}]});
        let mut document=Document::default();
        let edited=document.insert_placed(0,GUIDE,1,payload.clone(),vec![],Transform::default())?;
        let untouched=document.insert_placed(0,GUIDE,1,payload.clone(),vec![],Transform::translation(Point::new(240.,0.)))?;
        let ink=document.insert_placed(0,"phenix.geometry.cubic",1,payload,vec![],Transform::translation(Point::new(0.,180.)))?;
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

#[cfg(test)]
mod palette_tests;

#[cfg(test)]
#[test]
fn sparse_append_delta_matches_full_republication()->Result<()>{
    let tool=canvas_ink::TOOL;
    let mut s=Session::open(PathBuf::from("nonexistent-canvas-sparse-test/unused.canvas"))?;
    let samples=[
        PointerSample::new(Point::new(30.,40.),0.5),
        PointerSample::new(Point::new(70.,65.),0.6),
    ];
    for _ in 0..40{s.commit(tool,&samples)?;}
    s.scene_update(tool,true)?;
    s.commit(tool,&samples)?;
    let delta=s.scene_delta(tool,false,true)?;
    let reset=s.scene_delta(tool,true,true)?;
    for key in ["order","live_ids","layer_order","unavailable"]{
        assert_eq!(delta[key],reset[key],"{key}");
    }
    let id=delta["order"].as_array().unwrap().last().unwrap();
    let delta_group=delta["groups"].as_array().unwrap().iter().filter(|g|!g["object"].is_null()).collect::<Vec<_>>();
    let full_group=reset["groups"].as_array().unwrap().iter().find(|g|g["object"]==*id).unwrap();
    assert_eq!(delta_group,vec![full_group]);
    assert!(s.editor.undo());
    let undo=s.scene_delta(tool,false,true)?;
    assert!(!undo["live_ids"].as_array().unwrap().contains(id));
    assert!(s.editor.redo());
    let redo=s.scene_delta(tool,false,true)?;
    assert_eq!(redo["order"],reset["order"]);
    assert_eq!(redo["live_ids"],reset["live_ids"]);
    Ok(())
}
