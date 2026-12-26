//! Replays and fixtures that need several of the bundled plugins at once. Only
//! verification builds link this crate.
mod benchmark_fixture;
mod construction_scenarios;

use canvas_core::{Result, ToolScenario};
use canvas_render::textured::Vertex as TexturedVertex;
use serde_json::{json, Value};
use std::{ffi::{c_char, CStr, CString}, panic::{catch_unwind, AssertUnwindSafe}, path::PathBuf};

fn guard<T>(fallback: T, f: impl FnOnce() -> Result<T>) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => { eprintln!("PhenixCanvas: {error}"); fallback }
        Err(_) => { eprintln!("PhenixCanvas: panic across native boundary"); fallback }
    }
}
/// # Safety
/// A non-null input must stay readable through its terminating NUL for the call.
unsafe fn string(ptr: *const c_char) -> Result<String> {
    if ptr.is_null() { return Err("null input".into()); }
    // SAFETY: The pointer is not null and the caller guarantees a readable string.
    Ok(unsafe { CStr::from_ptr(ptr) }.to_str()?.to_owned())
}

/// Composed workflows complement plugin-owned scenarios, without adding
/// a runtime tool or a separate rendering path.
fn gallery_cases(tool: &dyn canvas_core::Tool) -> Result<Vec<ToolScenario>> {
    let mut cases = tool.scenarios()?;
    if tool.id() == canvas_ink::TOOL { cases.extend(construction_scenarios::cases()); }
    Ok(cases)
}

#[no_mangle]
pub extern "C" fn canvas_scenario_catalog() -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        let mut rows: Vec<Value> = Vec::new();
        for tool in canvas_standard::contributions()?.tools() {
            let cases = gallery_cases(tool)?;
            for group in canvas_core::scenario_replay_groups(&cases) {
                let index = group[0];
                let devices: Vec<_> = group.iter().map(|&i| cases[i].device.as_str()).collect();
                rows.push(json!({"tool":tool.id(),"method":cases[index].method,"device":devices.join(", "),"devices":devices,"index":index}));
            }
        }
        Ok(CString::new(json!({"cases":rows}).to_string())?.into_raw())
    })
}

/// # Safety
/// Both inputs are valid NUL-terminated UTF-8. The path is private and temporary.
#[no_mangle]
pub unsafe extern "C" fn canvas_scenario_replay(tool: *const c_char, index: usize, path: *const c_char) -> bool {
    guard(false, || {
        // SAFETY: The caller keeps both strings readable until they are copied.
        let (id, path) = unsafe { (string(tool)?, string(path)?) };
        let composition = canvas_standard::contributions()?;
        let cases = gallery_cases(composition.tool(&id).ok_or("unknown scenario tool")?)?;
        let case = cases.get(index).ok_or("unknown scenario index")?;
        canvas_app::open_replay(PathBuf::from(path), |editor| canvas_core::run_tool_scenario(editor, &id, case).map(|_| ()))?;
        Ok(true)
    })
}

/// # Safety
/// `path` is a valid NUL-terminated UTF-8 string. Use a private fixture path.
#[no_mangle]
pub unsafe extern "C" fn canvas_benchmark_fixture(path: *const c_char, visible: usize, remote: usize, detail: usize, seed: u64, randomized: bool, mixed_remote: bool) -> bool {
    guard(false, || {
        // SAFETY: The caller keeps the path readable until it is copied.
        let path = PathBuf::from(unsafe { string(path)? });
        benchmark_fixture::write_fixture(path, visible, remote, detail, seed, randomized, mixed_remote)?;
        Ok(true)
    })
}

/// Input is a serialized plugin ink payload; the
/// returned immutable mesh owns its vertices until released.
///
/// # Safety
/// `payload` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call. Release a non-null result once with `canvas_textured_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_mesh(payload:*const c_char)->*mut Vec<TexturedVertex>{
    guard(std::ptr::null_mut(),||{
        if payload.is_null(){return Ok(std::ptr::null_mut());}
        let payload:serde_json::Value=serde_json::from_slice(unsafe {
            // SAFETY: The non-null payload is NUL-terminated and held stable by the host while
            // the JSON is parsed.
            std::ffi::CStr::from_ptr(payload)
        }.to_bytes())?;
        Ok(canvas_ink::textured_contact_mesh(1,&payload)?.map_or(std::ptr::null_mut(),|v|Box::into_raw(Box::new(v))))
    })
}
/// # Safety
/// A non-null `mesh` must be a live textured mesh. A non-null `count` must be an aligned,
/// separate writable usize slot. Read only the reported vertices and finish before freeing the
/// mesh.
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_vertices(mesh:*const Vec<TexturedVertex>,count:*mut usize)->*const TexturedVertex{
    // SAFETY: The host retains the mesh and its vertex vector until the borrowed view expires.
    let vertices=unsafe{mesh.as_ref()}.map_or(&[][..],|v|v.as_slice());
    if !count.is_null() {
        // SAFETY: The aligned count slot is writable and disjoint from the mesh.
        unsafe { count.write(vertices.len()) };
    }
    vertices.as_ptr()
}
/// # Safety
/// `mesh` must be null or the original live handle from `canvas_textured_mesh`. End all borrows
/// first and release the handle only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_free(mesh:*mut Vec<TexturedVertex>){
    if !mesh.is_null(){drop(unsafe {
        // SAFETY: The owner returns the original mesh Box once after finishing with the
        // vertices.
        Box::from_raw(mesh)
    });}
}
