//! What the PDF frame view asks for. Placement goes through the media tool,
//! so it takes part in history like any other edit.
use crate::{pdf_frame::{PdfFrame, TYPE}, PDF_IMPORT};
use canvas_core::{Editor, PluginRequest, Result};
use serde_json::{json, Value};

pub const REQUESTS: [PluginRequest; 3] = [
    // Visible frames in paint order. Geometry is object-local; the transform
    // maps it onto the notebook page.
    PluginRequest { id: "media.pdf.frames", handle: |editor, context, _| frames(editor, context.page) },
    // Copies the chosen local file into the document once.
    PluginRequest { id: "media.pdf.create", handle: |editor, _, request| Ok(json!(create(editor, request)?)) },
    // Changes page, range, bounds or authored ink.
    PluginRequest { id: "media.pdf.update", handle: |editor, context, mut request| {
        let page = request.as_object_mut().and_then(|v| v.remove("notebook_page"));
        if page.is_some_and(|page| page != context.page) {
            return Err("notebook page changed during the PDF gesture".into());
        }
        Ok(json!(update(editor, request)?))
    } },
];

fn create(editor: &mut Editor, request: Value) -> Result<u64> {
    editor.apply(PDF_IMPORT, editor.active_layer(), json!({"frame_create":request}))?;
    let object = editor.document().objects().last().ok_or("PDF frame insertion failed")?;
    PdfFrame::from_object(object)?;
    Ok(object.id)
}

fn update(editor: &mut Editor, request: Value) -> Result<bool> {
    editor.apply(PDF_IMPORT, editor.active_layer(), json!({"frame_update":request}))
}

fn frames(editor: &Editor, page: &str) -> Result<Value> {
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
            "strokes":frame.active_strokes(), "notebook_page":page,
        }));
    }
    Ok(json!(frames))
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
        let bytes = include_bytes!("../fixtures/page.pdf");
        fs::write(&source, bytes)?;
        let name = source.to_str().unwrap().to_owned();
        let mut editor = Editor::new(Document::default(), crate::contributions()?)?;
        let first = create(&mut editor, json!({"source":name,
            "rect":[20.,30.,200.,300.],"page_count":10,"page":3,"range":[1,4],
        }))?;
        let second = create(&mut editor, json!({"source":name,
            "rect":[280.,30.,200.,300.],"page_count":10,"page":7,
        }))?;
        assert_ne!(first, second);
        assert_eq!(editor.document().assets().count(), 1);
        assert!(update(&mut editor, json!({"id":first,"page":4}))?);
        assert!(update(&mut editor, json!({"id":first,
            "stroke_page":4,"stroke":{"points":[[0.,0.],[0.2,0.3]],"color":[130,20,120],"width":0.004},
        }))?);
        assert!(!update(&mut editor, json!({"id":first,"page":4}))?);
        assert!(update(&mut editor, json!({"id":first,"page":9})).is_err());
        assert!(update(&mut editor, json!({"id":first,"range":[8,1]})).is_err());
        assert!(update(&mut editor, json!({"id":first,
            "stroke_page":3,"stroke":{"points":[[0.7,0.2]],"color":[0,0,0],"width":0.004},
        })).is_err());
        assert!(update(&mut editor, json!({"id":first,
            "stroke_page":4,"stroke":{"points":[[1.1,0.2]],"color":[0,0,0],"width":0.004},
        })).is_err());
        assert!(update(&mut editor, json!({"id":second,"range":[2,6]}))?);
        assert!(update(&mut editor, json!({"id":second,"range":null}))?);
        assert!(update(&mut editor, json!({"id":first,"rect":[30.,40.,100.,250.]}))?);
        let before = frames(&editor, "1")?;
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
        let mut reopened = Editor::new(restored, crate::contributions()?)?;
        assert_eq!(frames(&reopened, "1")?, before);
        assert!(update(&mut reopened, json!({"id":first,"page":2}))?);
        assert_eq!(frames(&reopened, "1")?[0]["strokes"], json!([]));
        assert!(update(&mut reopened, json!({"id":first,"page":4}))?);
        assert_eq!(frames(&reopened, "1")?[0]["strokes"], before[0]["strokes"]);
        assert!(update(&mut reopened, json!({"id":first,"stroke_page":4,"remove_last_stroke":true}))?);
        assert_eq!(frames(&reopened, "1")?[0]["strokes"], json!([]));
        assert!(reopened.undo());
        assert_eq!(frames(&reopened, "1")?[0]["strokes"], before[0]["strokes"]);
        assert!(reopened.redo());
        assert_eq!(frames(&reopened, "1")?[0]["strokes"], json!([]));
        Ok(())
    }

    #[test]
    fn frame_provider_handles_resize_without_corrupting_page_or_resource() -> Result<()> {
        use canvas_core::PayloadEditing;
        let provider = crate::pdf_frame::PdfFrameType;
        let value = json!({"source":2,"rect":[0.,0.,200.,300.],"page_count":10,"page":5});
        assert_eq!(provider.handles(1, &value)?.len(), 4);
        let next = provider.edit(1, &value, "nw", Point::new(-100.,-40.))?;
        assert_eq!(next["rect"], json!([-100.,-40.,300.,340.]));
        assert_eq!(next["source"], 2);
        assert_eq!(next["page"], 5);
        Ok(())
    }
}
