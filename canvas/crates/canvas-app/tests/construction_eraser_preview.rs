use canvas_core::notebook::Notebook;
use canvas_app::*;
use serde_json::Value;
use std::ffi::{CStr, CString};

fn pen(x: f64, y: f64, time_ms: f64) -> CanvasPointerSample {
    CanvasPointerSample{x,y,time_ms,pressure:0.7,inclination:0.,azimuth:0.,input_speed:0.,flags:0}
}

#[test]
fn accelerated_quick_eraser_keeps_surviving_guides_visible() -> canvas_core::Result<()> {
    let dir=std::env::temp_dir().join(format!("canvas-construction-eraser-preview-{}",std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);} }
    let dir=Cleanup(dir);
    let path=dir.0.join("erase.canvas");
    let file=CString::new(path.to_str().ok_or("invalid path")?)?;
    let line=c"phenix.geometry.construct.line";
    let erase=c"phenix.ink.eraser";
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    assert!(canvas_screen_extent(400.,240.));
    assert!(canvas_set_quick_draw(true));
    assert!(unsafe {
        // SAFETY: `line` remains a live, NUL-terminated tool id through this call.
        canvas_activate_tool(line.as_ptr())
    });
    let commit=|tool:&CStr,samples:&[CanvasPointerSample]| {
        assert!(unsafe {
            // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
            canvas_commit_samples(tool.as_ptr(),samples.as_ptr(),samples.len())
        });
    };
    for y in [60.,140.] {
        commit(line,&[pen(50.,y,0.),pen(300.,y,20.)]);
    }
    assert!(canvas_save());
    let saved=Notebook::open(&path)?.active_page()?.document;
    let lines:Vec<_>=saved.objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").collect();
    assert_eq!(lines.len(),2,"{:?}",saved.objects().iter().map(|o|&o.type_id).collect::<Vec<_>>());
    let erased_id=lines[0].id;
    let kept_id=lines[1].id;
    let samples=[pen(160.,30.,0.),pen(160.,87.,16.)];
    for accelerated in [false,true] {
        assert!(canvas_contact_rendering(accelerated));
        // Erase is an invoked gesture, not a change to the selected Line
        // tool. Auto must continue to use its Construction context.
        assert!(unsafe {
            // SAFETY: The eraser id and null JSON are terminated C strings that outlive the
            // invocation.
            canvas_gesture_invocation(erase.as_ptr(),c"null".as_ptr())
        });
        // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
        let packet=unsafe{canvas_preview_geometry(erase.as_ptr(),samples.as_ptr(),samples.len(),38,0)};
        assert!(!packet.is_null());
        // SAFETY: The checked packet owns the metadata string. Parsing finishes before the sole
        // packet release.
        let meta:Value=unsafe{
            let value=serde_json::from_slice(CStr::from_ptr(canvas_geometry_metadata(packet)).to_bytes());
            canvas_geometry_free(packet);value?
        };
        assert_eq!(meta["replace_overlay"],true);
        assert!(meta["hidden_objects"].as_array().unwrap().iter().any(|id| id==erased_id));
        assert!(!meta["hidden_objects"].as_array().unwrap().iter().any(|id| id==kept_id));
        let overlay=meta["groups"].as_array().unwrap().last().unwrap();
        assert!(overlay["paths"].as_array().unwrap().len()>=2,"surviving guide and eraser pointer; accelerated = {accelerated}: {meta}");
        let max_y=overlay["bounds"][3].as_f64().unwrap();
        assert!((140. ..147.).contains(&max_y),"the surviving guide reaches y=140, not the erased line: {meta}");
    }
    commit(erase,&samples);
    assert!(canvas_save());
    let saved=Notebook::open(&path)?.active_page()?.document;
    let lines:Vec<_>=saved.objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").map(|o|o.id).collect();
    assert_eq!(lines,[kept_id]);
    Ok(())
}
