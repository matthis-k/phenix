//! Native presenter adapter. It routes PDF placement commands through the
//! regular media provider transaction, never through an alternate editor.
use super::{result_string, session, string, Editor, Result, Session};
use canvas_media::{pdf_frame::{PdfFrame, TYPE}, PDF_IMPORT};
use serde_json::{json, Value};
use std::ffi::c_char;

fn create(editor: &mut Editor, source: String, request: Value) -> Result<u64> {
    let Value::Object(mut request) = request else {
        return Err("invalid PDF frame request".into());
    };
    request.insert("source".into(), Value::String(source));
    editor.apply(PDF_IMPORT, editor.active_layer(), json!({"frame_create":request}))?;
    let object = editor.document().objects().last().ok_or("PDF frame insertion failed")?;
    PdfFrame::from_object(object)?;
    Ok(object.id)
}

fn update(editor: &mut Editor, id: u64, request: Value) -> Result<bool> {
    let Value::Object(mut request) = request else {
        return Err("invalid PDF frame edit request".into());
    };
    request.insert("id".into(), json!(id));
    editor.apply(PDF_IMPORT, editor.active_layer(), json!({"frame_update":request}))
}

fn frames(editor: &Editor) -> Result<Value> {
    let mut frames = vec![];
    for (order, object) in editor.visible_objects().enumerate() {
        if object.type_id != TYPE {
            continue;
        }
        let frame = PdfFrame::from_object(object)?;
        frame.verify_source(editor.document())?;
        let editable = editor.document().editable_object(object.id).is_some();
        frames.push(json!({
            "id":object.id, "source":frame.source, "layer":object.layer, "order":order,
            "editable":editable, "rect":frame.rect, "transform":object.transform.0,
            "page_count":frame.page_count, "page":frame.page, "range":frame.range,
            "strokes":frame.active_strokes(),
        }));
    }
    Ok(json!(frames))
}

fn command(f: impl FnOnce(&mut Session) -> Result<Value>) -> *mut c_char {
    result_string(|| Ok(match session(f) {
        Ok(value) => value,
        Err(error) => json!({"ok":false,"error":error.to_string()}),
    }))
}

/// Create an editable media placement from an explicitly chosen local file.
/// The source is copied into document-local resource storage once.
/// # Safety
/// Both pointers must reference NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn canvas_pdf_frame_create(
    source_path: *const c_char, input: *const c_char,
) -> *mut c_char {
    command(|s| {
        // SAFETY: The PDF source path stays NUL-terminated and readable until copied.
        let path = unsafe { string(source_path) }?;
        let request = serde_json::from_str(&unsafe {
            // SAFETY: The placement JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?;
        let id = create(&mut s.editor, path, request)?;
        s.mark_recording_partial("PDF frame creation");
        s.dirty = true;
        Ok(json!({"ok":true,"id":id}))
    })
}

/// Update a PDF placement's current page, range, bounds or authored ink.
/// # Safety
/// Input must reference NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn canvas_pdf_frame_update(id: u64, input: *const c_char) -> *mut c_char {
    command(|s| {
        let mut request: Value = serde_json::from_str(&unsafe {
            // SAFETY: The PDF update JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?;
        if let Some(page) = request.as_object_mut().and_then(|v| v.remove("notebook_page")) {
            if page.as_str() != Some(&s.page.id.get().to_string()) {
                return Err("notebook page changed during the PDF gesture".into());
            }
        }
        let changed = update(&mut s.editor, id, request)?;
        if changed {
            s.mark_recording_partial("PDF frame edit");
            s.dirty = true;
        }
        Ok(json!({"ok":true,"id":id,"changed":changed}))
    })
}

/// Visible PDF placements in paint order. Geometry is object-local; the
/// returned transform maps coordinates onto the notebook page.
#[no_mangle]
pub extern "C" fn canvas_pdf_frames() -> *mut c_char {
    command(|s| {
        let mut rows = frames(&s.editor)?;
        let page = s.page.id.get().to_string();
        if let Some(rows) = rows.as_array_mut() {
            for row in rows {
                row["notebook_page"] = json!(page);
            }
        }
        Ok(rows)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas_core::{notebook::{Notebook, PageId, PageLayout}, Document, Point};
    use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct Scratch(PathBuf);
    impl Scratch {
        fn create() -> Result<Self> {
            let path = std::env::temp_dir().join(format!(
                "canvas-pdf-frame-{}-{}",
                std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
            ));
            fs::create_dir(&path)?;
            Ok(Self(path))
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn two_frames_share_bytes_but_save_independent_state_and_page_ink() -> Result<()> {
        let scratch = Scratch::create()?;
        let source = scratch.0.join("original.pdf");
        let bytes = include_bytes!("../../../plugins/media/fixtures/page.pdf");
        fs::write(&source, bytes)?;
        let name = source.to_str().unwrap().to_owned();
        let mut editor = Editor::new(Document::default(), canvas_standard::contributions()?)?;
        let first = create(&mut editor, name.clone(), json!({
            "rect":[20.,30.,200.,300.],"page_count":10,"page":3,"range":[1,4],
        }))?;
        let second = create(&mut editor, name, json!({
            "rect":[280.,30.,200.,300.],"page_count":10,"page":7,
        }))?;
        assert_ne!(first, second);
        assert_eq!(editor.document().assets().count(), 1);
        assert!(update(&mut editor, first, json!({"page":4}))?);
        assert!(update(&mut editor, first, json!({
            "stroke_page":4,"stroke":{"points":[[0.,0.],[0.2,0.3]],"color":[130,20,120],"width":0.004},
        }))?);
        assert!(!update(&mut editor, first, json!({"page":4}))?);
        assert!(update(&mut editor, first, json!({"page":9})).is_err());
        assert!(update(&mut editor, first, json!({"range":[8,1]})).is_err());
        assert!(update(&mut editor, first, json!({
            "stroke_page":3,"stroke":{"points":[[0.7,0.2]],"color":[0,0,0],"width":0.004},
        })).is_err());
        assert!(update(&mut editor, first, json!({
            "stroke_page":4,"stroke":{"points":[[1.1,0.2]],"color":[0,0,0],"width":0.004},
        })).is_err());
        assert!(update(&mut editor, second, json!({"range":[2,6]}))?);
        assert!(update(&mut editor, second, json!({"range":null}))?);
        assert!(update(&mut editor, first, json!({"rect":[30.,40.,100.,250.]}))?);
        let before = frames(&editor)?;
        assert_eq!(before[0]["page"], 4);
        assert_eq!(before[0]["strokes"].as_array().unwrap().len(), 1);
        assert_eq!(before[1]["page"], 6);
        assert_eq!(before[1]["strokes"], json!([]));
        assert_eq!(before[0]["source"], before[1]["source"]);
        assert_eq!(before[1]["range"], Value::Null);
        let target = scratch.0.join("test.canvas");
        Notebook::create(&target, PageLayout::default())?.save_active(PageId::FIRST, editor.document())?;
        fs::remove_file(source)?;
        let restored = Notebook::open(&target)?.active_page()?.document;
        assert_eq!(restored.assets().next().unwrap().1.bytes.as_ref(), bytes);
        let mut reopened = Editor::new(restored, canvas_standard::contributions()?)?;
        assert_eq!(frames(&reopened)?, before);
        assert!(update(&mut reopened, first, json!({"page":2}))?);
        assert_eq!(frames(&reopened)?[0]["strokes"], json!([]));
        assert!(update(&mut reopened, first, json!({"page":4}))?);
        assert_eq!(frames(&reopened)?[0]["strokes"], before[0]["strokes"]);
        assert!(update(&mut reopened, first, json!({"stroke_page":4,"remove_last_stroke":true}))?);
        assert_eq!(frames(&reopened)?[0]["strokes"], json!([]));
        assert!(reopened.undo());
        assert_eq!(frames(&reopened)?[0]["strokes"], before[0]["strokes"]);
        assert!(reopened.redo());
        assert_eq!(frames(&reopened)?[0]["strokes"], json!([]));
        Ok(())
    }

    #[test]
    fn frame_provider_handles_resize_without_corrupting_page_or_resource() -> Result<()> {
        use canvas_core::PayloadEditing;
        let provider = canvas_media::pdf_frame::PdfFrameType;
        let value = json!({"source":2,"rect":[0.,0.,200.,300.],"page_count":10,"page":5});
        assert_eq!(provider.handles(1, &value)?.len(), 4);
        let next = provider.edit(1, &value, "nw", Point::new(-100.,-40.))?;
        assert_eq!(next["rect"], json!([-100.,-40.,300.,340.]));
        assert_eq!(next["source"], 2);
        assert_eq!(next["page"], 5);
        Ok(())
    }
}
