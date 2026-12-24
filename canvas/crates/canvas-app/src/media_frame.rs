//! Native placement bridge for optional platform media presentation.
use super::{result_string, session, string, Editor, Result, Session};
use canvas_media::{media_frame::{MediaFrame, TYPE}, IMPORT};
use serde_json::{json, Value};
use std::ffi::c_char;

fn create(editor: &mut Editor, source_path: String, request: Value) -> Result<u64> {
    let Value::Object(mut request) = request else {
        return Err("invalid media frame request".into());
    };
    request.insert("source_path".into(), Value::String(source_path));
    editor.apply(IMPORT, editor.active_layer(), json!({"media_frame_create":request}))?;
    let object = editor.document().objects().last().ok_or("media frame insertion failed")?;
    MediaFrame::from_object(object, editor.document())?;
    Ok(object.id)
}

fn frames(editor: &Editor, page: &str) -> Result<Value> {
    let mut frames = vec![];
    for (order, object) in editor.visible_objects().enumerate() {
        if object.type_id != TYPE { continue; }
        let frame = MediaFrame::from_object(object, editor.document())?;
        let editable = editor.document().editable_object(object.id).is_some();
        frames.push(json!({
            "id":object.id, "source":frame.source, "layer":object.layer, "order":order,
            "editable":editable, "rect":frame.rect, "transform":object.transform.0,
            "kind":frame.kind, "mime":frame.mime, "video_id":frame.video_id, "url":frame.url,
            "label":frame.label, "notebook_page":page,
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

/// Create a playback or web-image placement. Local sources are embedded
/// resources; remote descriptors never trigger I/O via this interface.
/// # Safety
/// Both pointers must reference NUL-terminated UTF-8. Use an empty source
/// path for remote descriptors. Free the result with canvas_free_string.
#[no_mangle]
pub unsafe extern "C" fn canvas_media_frame_create(
    source_path: *const c_char, input: *const c_char,
) -> *mut c_char {
    command(|s| {
        // SAFETY: The media source path stays NUL-terminated and readable until copied.
        let path = unsafe { string(source_path) }?;
        let request = serde_json::from_str(&unsafe {
            // SAFETY: The media descriptor JSON stays NUL-terminated and readable until copied.
            string(input)
        }?)?;
        let id = create(&mut s.editor, path, request)?;
        s.mark_recording_partial("media frame creation");
        s.dirty = true;
        Ok(json!({"ok":true,"id":id}))
    })
}

/// Visible playback and image descriptors in paint order. Geometry is
/// object-local; the transform maps local coordinates onto the notebook page.
#[no_mangle]
pub extern "C" fn canvas_media_frames() -> *mut c_char {
    command(|s| frames(&s.editor, &s.page.id.get().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas_core::{
        notebook::{Notebook, PageId, PageLayout}, Document, PayloadEditing, Point,
    };
    use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct Scratch(PathBuf);
    impl Scratch {
        fn create() -> Result<Self> {
            let path = std::env::temp_dir().join(format!(
                "canvas-media-frame-{}-{}",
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
    fn multimedia_roundtrips_with_shared_local_bytes_and_exact_remote_descriptors() -> Result<()> {
        let scratch = Scratch::create()?;
        let source = scratch.0.join("original.wav");
        // Valid empty PCM WAV container. Playback belongs to the platform.
        let bytes = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\0\0\0";
        fs::write(&source, bytes)?;
        let name = source.to_str().unwrap().to_owned();
        let mut editor = Editor::new(Document::default(), canvas_standard::contributions()?)?;
        let audio = json!({"kind":"audio","mime":"audio/wav","rect":[20.,30.,200.,70.],"label":"Recording"});
        let first = create(&mut editor, name.clone(), audio.clone())?;
        let second = create(&mut editor, name, audio)?;
        assert_ne!(first, second);
        create(&mut editor, "".into(), json!({
            "kind":"youtube","video_id":"aZ9v-2_M7cA","rect":[40.,200.,180.,150.],
        }))?;
        let signed = "https://images.example.com/demo.gif?signature=a%2Bb%25&expires=1730055500";
        create(&mut editor, "".into(), json!({
            "kind":"web_image","url":signed,"rect":[42.,200.,180.,150.],
        }))?;
        let before = frames(&editor, "1")?;
        assert_eq!(before[0]["source"], before[1]["source"]);
        assert_eq!(before[2]["source"], Value::Null);
        assert_eq!(before[2]["video_id"], "aZ9v-2_M7cA");
        assert_eq!(before[3]["url"], signed);
        assert_eq!(editor.document().assets().count(), 1);
        let target = scratch.0.join("multimedia.canvas");
        Notebook::create(&target, PageLayout::default())?.save_active(PageId::FIRST, editor.document())?;
        fs::remove_file(source)?;
        let restored = Notebook::open(&target)?.active_page()?.document;
        assert_eq!(restored.assets().next().unwrap().1.bytes.as_ref(), bytes);
        let reopened = Editor::new(restored, canvas_standard::contributions()?)?;
        assert_eq!(frames(&reopened, "1")?, before);
        Ok(())
    }

    #[test]
    fn rejects_credentials_non_https_and_nondefault_ports_without_mutating_document() -> Result<()> {
        let mut editor = Editor::new(Document::default(), canvas_standard::contributions()?)?;
        for url in [
            "http://images.example.com/test.png",
            "https://user@images.example.com/test.png",
            "https://user:pass@images.example.com/test.png",
            "https://images.example.com:8443/test.png",
            "https://user%40images.example.com/test.png",
            "https://images.example.com\\@other.example.com/test.png",
        ] {
            assert!(create(&mut editor, "".into(), json!({
                "kind":"web_image","url":url,"rect":[0.,0.,100.,100.],
            })).is_err(), "{url}");
        }
        for id in ["https://youtu.be/aZ9v-2_M7cA", "aZ9v-2_M7c!", "short"] {
            assert!(create(&mut editor, "".into(), json!({
                "kind":"youtube","video_id":id,"rect":[0.,0.,100.,100.],
            })).is_err(), "{id}");
        }
        assert!(editor.document().objects().is_empty());
        assert_eq!(editor.document().assets().count(), 0);
        let valid = json!({"kind":"web_image","url":"https://images.example.com:443/a.png","rect":[0.,0.,100.,100.]});
        create(&mut editor, "".into(), valid.clone())?;
        let provider = canvas_media::media_frame::MediaFrameType;
        let resized = provider.edit(1, &valid, "se", Point::new(220.,120.))?;
        assert_eq!(resized["rect"], json!([0.,0.,220.,120.]));
        assert_eq!(resized["url"], valid["url"]);
        Ok(())
    }
}
