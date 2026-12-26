//! Exercise the same native pen preview and commit entry points used by Qt.
use canvas_core::notebook::Notebook;
use canvas_app::*;
use serde_json::{json,Value};
use std::ffi::{CStr,CString};
use canvas_core::{Document,Point};

fn value(p:*mut std::ffi::c_char)->Value{
    assert!(!p.is_null());
    // SAFETY: Read the owned native JSON string before its sole release.
    unsafe{
        let v=serde_json::from_slice(CStr::from_ptr(p).to_bytes());
        canvas_free_string(p);
        v.expect("native JSON")
    }
}
fn pen(x:f64,y:f64)->CanvasPointerSample{
    CanvasPointerSample{x,y,pressure:0.7,inclination:0.,azimuth:0.,time_ms:0.,input_speed:0.,flags:0}
}
fn lines(d:&Document)->Vec<(u64,[Point;2])>{
    d.objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").map(|o|{
        let p=o.payload.as_ref();
        (o.id,[o.transform.apply(serde_json::from_value(p["start"].clone()).unwrap()),o.transform.apply(serde_json::from_value(p["end"].clone()).unwrap())])
    }).collect()
}

#[test]
fn construction_adjustment_consumes_one_gesture_unless_quick_draw()->canvas_core::Result<()>{
    let dir=std::env::temp_dir().join(format!("canvas-pending-guide-{}",std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let dir=Cleanup(dir);
    let path=dir.0.join("exercise.canvas");
    let file=CString::new(path.to_str().ok_or("invalid path")?)?;
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    let tool=c"phenix.geometry.construct.line";
    assert!(unsafe {
        // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
        canvas_activate_tool(tool.as_ptr())
    });
    let interaction=||value(unsafe {
        // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
        canvas_scene(tool.as_ptr())
    })["interaction"].clone();
    let drag=|samples:&[CanvasPointerSample]|assert!(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
        canvas_commit_samples(tool.as_ptr(),samples.as_ptr(),samples.len())
    });
    let preview=|samples:&[CanvasPointerSample],epoch|value(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
        canvas_preview_samples(tool.as_ptr(),samples.as_ptr(),samples.len(),epoch,0)
    });
    let save_lines=||{assert!(canvas_save());lines(&Notebook::open(&path).unwrap().active_page().unwrap().document)};
    let patch=|p:Value|{let v=CString::new(json!({"settings":p}).to_string()).unwrap();assert!(unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(tool.as_ptr(),v.as_ptr())
    })};
    patch(json!({"geometry_snap_distance":0.,"snap_property":"off"}));
    drag(&[pen(120.,130.),pen(260.,130.)]);
    let first=save_lines();
    assert_eq!(first.len(),1);
    assert!(!interaction()["accept_adjustment"].is_null());
    assert!(unsafe {
        // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
        canvas_control_hit(tool.as_ptr(),260.,130.)
    },"host sees the pending endpoint as a control");
    let hover=value(unsafe {
        // SAFETY: The tool id and initialized pen record both outlive this call.
        canvas_hover_sample(tool.as_ptr(),&pen(260.,130.))
    });
    assert!(hover["groups"][0]["paths"].as_array().is_some_and(|p|!p.is_empty()),"selected endpoint has hover feedback");
    let gesture=[pen(260.,130.),pen(285.,144.),pen(313.,171.)];
    let feedback=preview(&gesture,101);
    assert!(feedback["groups"].as_array().is_some_and(|g|!g.is_empty()),"drag previews the edited line");
    assert_eq!(save_lines(),first,"preview must not commit");
    drag(&gesture);
    let edited=save_lines();
    assert_eq!(edited,[(first[0].0,[Point::new(120.,130.),Point::new(313.,171.)])],"drag must edit the existing endpoint and not add a guide");
    assert!(!interaction()["accept_adjustment"].is_null());

    // A stroke starting in blank space must be wholly consumed, even if its
    // tail goes over the selected endpoint. The following stroke may draw.
    let away=[pen(420.,220.),pen(380.,195.),pen(313.,171.)];
    preview(&away,102);
    drag(&away);
    assert!(interaction()["accept_adjustment"].is_null());
    assert_eq!(save_lines(),edited);
    drag(&[pen(421.,224.),pen(500.,224.)]);
    assert_eq!(save_lines().len(),2);
    assert!(!interaction()["accept_adjustment"].is_null());
    drag(&[pen(800.,600.)]);
    assert!(interaction()["accept_adjustment"].is_null(),"tap away still accepts");
    assert_eq!(save_lines().len(),2);

    // From Free to Through point with an outstanding adjustment: settings
    // accept the previous result so the first tap can pick its source.
    drag(&[pen(630.,190.),pen(750.,190.)]);
    patch(json!({"line_method":"through_point","curve_angle":90.}));
    drag(&[pen(680.,190.)]);
    assert!(interaction()["hint"].as_str().is_some_and(|h|h.contains("through point")));
    drag(&[pen(680.,250.)]);
    assert_eq!(save_lines().len(),4);
    patch(json!({"line_method":"free"}));
    assert!(canvas_set_quick_draw(true));
    drag(&[pen(760.,340.),pen(840.,340.)]);
    assert!(interaction()["accept_adjustment"].is_null());
    drag(&[pen(760.,410.),pen(840.,410.)]);
    assert_eq!(save_lines().len(),6,"quick draw still permits consecutive strokes");
    Ok(())
}
