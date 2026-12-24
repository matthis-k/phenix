use super::{guard, result_string, session, string};
use canvas_core::{notebook::{Notebook, MAX_RESOURCE_BYTES}, Result};
use std::{ffi::c_char, io::Read, path::Path};

fn notebook(expected: Option<&Path>) -> Result<Notebook> {
    session(|s| {
        if expected.is_some_and(|path| path != s.file) {
            return Err("notebook changed".into());
        }
        s.notebook.clone().ok_or_else(|| "save the notebook before adding resources".into())
    })
}

#[no_mangle]
pub extern "C" fn canvas_notebook_resources_json() -> *mut c_char {
    result_string(|| Ok(serde_json::to_value(notebook(None)?.resources()?)?))
}

/// Source paths here are private staging files from the platform picker.
///
/// # Safety
/// `expected`, `name`, `mime`, `url` and `source` must each point to a readable NUL-terminated
/// UTF-8 string that stays unchanged for the call. Pass an empty string for absent metadata.
#[no_mangle]
pub unsafe extern "C" fn canvas_notebook_resource_add(
    expected: *const c_char, name: *const c_char, mime: *const c_char,
    url: *const c_char, source: *const c_char,
) -> bool {
    guard(false, || {
        // SAFETY: The expected notebook path stays NUL-terminated and readable until copied.
        let expected = unsafe { string(expected)? };
        let book = notebook(Some(Path::new(&expected)))?;
        let (name, mime, url, source) = unsafe {
            // SAFETY: All four metadata strings remain terminated and readable until copied
            // into Rust-owned strings.
            (string(name)?, string(mime)?, string(url)?, string(source)?)
        };
        let mut bytes = Vec::new();
        if !source.is_empty() {
            std::fs::File::open(source)?.take(MAX_RESOURCE_BYTES as u64 + 1).read_to_end(&mut bytes)?;
            if bytes.is_empty() || bytes.len() > MAX_RESOURCE_BYTES { return Err("invalid resource size".into()); }
        }
        book.add_resource(&name, &mime, &url, &bytes)?;
        Ok(true)
    })
}

/// # Safety
/// `expected` and `target` must each point to a readable NUL-terminated UTF-8 string that stays
/// unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_notebook_resource_materialize(
    expected: *const c_char, id: i64, target: *const c_char,
) -> bool {
    guard(false, || {
        let (expected, target) = unsafe {
            // SAFETY: The caller keeps both path strings NUL-terminated and stable until the
            // copies finish.
            (string(expected)?, string(target)?)
        };
        let bytes = notebook(Some(Path::new(&expected)))?.resource_bytes(id)?;
        std::fs::write(target, bytes)?;
        Ok(true)
    })
}

#[no_mangle]
pub extern "C" fn canvas_notebook_resource_remove(id: i64) -> bool {
    guard(false, || {
        notebook(None)?.remove_resource(id)?;
        Ok(true)
    })
}
