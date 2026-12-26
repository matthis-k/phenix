//! Titles, bookmarks and refused files, through the interface the Qt client uses.
use canvas_app::*;
use canvas_core::notebook::Notebook;
use canvas_core::Result;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

fn text(value: &str) -> CString {
    CString::new(value).unwrap()
}

fn take(value: *mut c_char) -> Option<String> {
    if value.is_null() { return None; }
    // SAFETY: The exports return an owned, terminated string. It is copied, then freed once.
    unsafe {
        let copy = CStr::from_ptr(value).to_str().unwrap().to_owned();
        canvas_free_string(value);
        Some(copy)
    }
}

fn open(path: &Path) -> bool {
    // SAFETY: The path CString lives through the call, which copies it.
    unsafe { canvas_open(text(path.to_str().unwrap()).as_ptr()) }
}

fn title(path: &Path) -> Option<String> {
    // SAFETY: The path CString lives through the call, which copies it.
    take(unsafe { canvas_notebook_title(text(path.to_str().unwrap()).as_ptr()) })
}

fn act(input: Value) -> bool {
    // SAFETY: The JSON CString lives through the call, which copies it.
    unsafe { canvas_notebook_page_action(text(&input.to_string()).as_ptr()) }
}

fn pages() -> Value {
    serde_json::from_str(&take(canvas_notebook_pages()).unwrap()).unwrap()
}

#[test]
fn titles_and_bookmarks_travel_with_the_file_and_an_old_notebook_is_refused() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("canvas-notebook-titles-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("notes.canvas");
    assert!(open(&path) && canvas_save());
    let id = pages()["id"].clone();
    assert!(act(json!({"action":"rename_notebook","title":"  Physics "})));
    assert!(act(json!({"action":"append"})));
    assert!(act(json!({"action":"rename","id":"2","title":"Waves"})));
    assert!(act(json!({"action":"bookmark","id":"1","bookmarked":true})));
    assert!(!act(json!({"action":"rename","id":"9","title":"Nowhere"})));
    assert!(!act(json!({"action":"rename","id":"2","title":"two\nlines"})));
    let labels = pages();
    assert_eq!((&labels["title"], &labels["pages"][1]["title"]), (&json!("Physics"), &json!("Waves")));
    assert_eq!((&labels["pages"][0]["bookmarked"], &labels["pages"][1]["bookmarked"]), (&json!(true), &json!(false)));

    // A file from an older version: the tables it had, without our mark.
    let old = dir.join("old.canvas");
    rusqlite::Connection::open(&old)?.execute_batch(
        "CREATE TABLE document (id INTEGER PRIMARY KEY, version INTEGER, payload TEXT); INSERT INTO document VALUES (1,3,'{}');")?;
    let before = std::fs::read(&old)?;
    assert!(!open(&old));
    let reason = take(canvas_take_error()).unwrap();
    assert!(reason.contains("older version of Canvas") && reason.contains("unchanged"), "{reason}");
    assert_eq!(title(&old), None);
    assert_eq!(std::fs::read(&old)?, before);
    assert_eq!(pages(), labels, "the open notebook stays open");
    assert!(canvas_save());

    // Another place and name, the same notebook.
    let moved = dir.join("moved.canvas");
    let next = dir.join("next.canvas");
    assert!(open(&next));
    assert_ne!(pages()["id"], id);
    std::fs::rename(&path, &moved)?;
    assert_eq!(title(&moved).as_deref(), Some("Physics"));
    assert!(open(&moved));
    assert_eq!(pages(), labels);
    assert_eq!(Notebook::open(&moved)?.label()?.id, id.as_str().unwrap());
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
