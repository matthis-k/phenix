//! Android composition root and C ABI. The platform frontend consumes only
//! gesture descriptors and render primitives; object behavior stays in plugins.
use canvas_core::{Document, Editor, PathCommand, PointerSample, Primitive, Result, Scene, Transform};
use serde_json::{json, Value};
use std::{ffi::{c_char, CStr, CString}, path::PathBuf, panic::{catch_unwind, AssertUnwindSafe}, sync::Mutex};

struct Session {
    editor: Editor,
    file: PathBuf,
    dirty: bool,
}

impl Session {
    fn open(file: PathBuf) -> Result<Self> {
        let document = if file.exists() { canvas_core::load(&file)? } else { Document::default() };
        let contributions = canvas_standard::contributions()?;
        Ok(Self {
            editor: Editor::new(document, contributions)?,
            dirty: !file.exists(),
            file,
        })
    }
    fn commit(&mut self, id: &str, samples: &[PointerSample]) -> Result<()> {
        self.dirty |= self.editor.apply_gesture(id, self.editor.active_layer(), samples)?;
        Ok(())
    }
    fn save(&mut self) -> Result<()> {
        if self.dirty { canvas_core::save(&self.file, self.editor.document())?; self.dirty=false; }
        Ok(())
    }
}
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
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
fn scene_json(scene: Scene) -> Value {
    let groups: Vec<_> = scene.groups.into_iter().map(|(transform, primitives, object)| {
        let paths: Vec<_> = primitives.into_iter().map(|p| match p {
            Primitive::Image{asset,rect}=>json!({"image":asset,"rect":rect}),
            Primitive::Path { commands, fill, stroke } => {
                let commands: Vec<_> = commands.into_iter().map(|c| match c {
                    PathCommand::Move(p) => json!(["M",p.x,p.y]),
                    PathCommand::Line(p) => json!(["L",p.x,p.y]),
                    PathCommand::Cubic(a,b,c) => json!(["C",a.x,a.y,b.x,b.y,c.x,c.y]),
                    PathCommand::Close => json!(["Z"]),
                }).collect();
                json!({"commands":commands,"fill":fill.map(|c| [c.0,c.1,c.2]),
                    "stroke":stroke.map(|s| json!({"color":[s.color.0,s.color.1,s.color.2],"width":s.width,"opacity":s.opacity}))})
            }
        }).collect();
        json!({"transform":transform.0,"paths":paths,"object":object})
    }).collect();
    json!({"groups":groups,"unavailable":scene.unavailable})
}
/// # Safety
/// path must be a valid NUL-terminated UTF-8 string for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_open(path: *const c_char) -> bool {
    guard(false, || {
        let path=PathBuf::from(unsafe { string(path) }?);
        let mut session=SESSION.lock().map_err(|_| "session poisoned")?;
        if let Some(old)=session.as_mut() { old.save()?; }
        let opened=Session::open(path)?;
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
        Ok(json!({"tools":tools, "workspaces":workspaces, "default_workspaces":canvas_standard::DEFAULT_WORKSPACES,"default_input_bindings":bindings}))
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
    guard(false,||{let id=unsafe{string(id)}?;session(|s|s.editor.control_hit(&id,canvas_core::Point::new(x,y)))})
}
/// # Safety
/// Both pointers must be valid NUL-terminated UTF-8 strings for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_preview(id: *const c_char, samples: *const c_char) -> *mut c_char {
    result_string(|| {
        let id = unsafe { string(id) }?;
        let samples: Vec<PointerSample> = serde_json::from_str(&unsafe { string(samples) }?)?;
        session(|s| {
            let preview=s.editor.preview(&id,&samples)?;
            let mut groups:Vec<_>=preview.groups.into_iter().map(|(t,p)|(t,p,None)).collect();
            groups.push((Transform::default(),preview.paths,None));
            let mut value=scene_json(Scene { groups, unavailable: vec![] });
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
pub extern "C" fn canvas_undo() -> bool { guard(false, || session(|s| { let changed=s.editor.undo(); s.dirty|=changed; Ok(changed) })) }
#[no_mangle]
pub extern "C" fn canvas_redo() -> bool { guard(false, || session(|s| { let changed=s.editor.redo(); s.dirty|=changed; Ok(changed) })) }
#[no_mangle]
pub extern "C" fn canvas_save() -> bool { guard(false, || session(|s| { s.save()?; Ok(true) })) }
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
    fn composed_gestures_use_same_scene() -> Result<()> {
        let mut s = Session::open(std::env::temp_dir().join(format!("canvas-gesture-test-{}.canvas", std::process::id())))?;
        let samples = [PointerSample { position: Point::new(10., 20.), pressure: 0.4 }, PointerSample { position: Point::new(30., 40.), pressure: 0.8 }];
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
        session(|s|{s.dirty|=s.editor.apply(&id,s.editor.active_layer(),input)?; Ok(true)})
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_view(input:*const c_char)->bool {
    guard(false,||{
        let view=serde_json::from_str(&unsafe{string(input)}?)?;
        session(|s|{s.editor.set_view(view)?; Ok(true)})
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

#[no_mangle]
pub unsafe extern "C" fn canvas_menu(id:*const c_char)->*mut c_char{
    result_string(||{let id=unsafe{string(id)}?;session(|s|{
        let mut menu=serde_json::to_value(s.editor.menu(&id)?)?;
        if let Some(panel)=s.editor.parameter_panel(&id)?{
            menu["panel"]=serde_json::to_value(panel)?;
        }
        Ok(menu)
    })})
}
