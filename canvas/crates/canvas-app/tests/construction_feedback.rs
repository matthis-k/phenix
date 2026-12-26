//! Exercise the hover, numeric pen commit, and interaction state entry points used by Qt.
use canvas_core::notebook::Notebook;
use canvas_app::*;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};

fn value(ptr: *mut c_char) -> Value {
    assert!(!ptr.is_null());
    // Each native result is separately allocated and owned by the caller.
    // SAFETY: Read the owned native JSON string before its sole release.
    unsafe {
        let parsed = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes());
        canvas_free_string(ptr);
        parsed.expect("valid native JSON")
    }
}

fn pen(x: f64, y: f64) -> CanvasPointerSample {
    CanvasPointerSample {
        x, y, pressure: 0.7, inclination: 0., azimuth: 0.,
        time_ms: 0., input_speed: 0., flags: 0,
    }
}

fn commands(scene: &Value, color: [u8; 3]) -> Value {
    scene["groups"].as_array().unwrap().iter()
        .flat_map(|group| group["paths"].as_array().unwrap())
        .find(|path| path["stroke"]["color"] == json!(color))
        .map_or(Value::Null, |path| path["commands"].clone())
}

#[test]
fn point_and_draft_feedback_through_native_canvas() -> canvas_core::Result<()> {
    let dir = std::env::temp_dir().join(format!("canvas-construction-feedback-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    let dir = Cleanup(dir);
    let path = dir.0.join("feedback.canvas");
    let file = CString::new(path.to_str().ok_or("invalid test path")?)?;
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });

    let point = c"phenix.geometry.construct.point";
    let circle = c"phenix.geometry.construct.circle";
    let scene = |tool: &CStr| value(unsafe {
        // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
        canvas_scene(tool.as_ptr())
    });
    let hover = |x, y| value(unsafe {
        // SAFETY: The tool id and initialized pen record both outlive this call.
        canvas_hover_sample(point.as_ptr(), &pen(x, y))
    });
    let commit = |tool: &CStr, samples: &[CanvasPointerSample]| {
        assert!(unsafe {
            // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
            canvas_commit_samples(tool.as_ptr(), samples.as_ptr(), samples.len())
        });
    };
    let action = |tool: &CStr, json: &Value| {
        let text = CString::new(json.to_string()).unwrap();
        assert!(unsafe {
            // SAFETY: The tool id and action stay NUL-terminated during dispatch.
            canvas_action(tool.as_ptr(), text.as_ptr())
        });
    };

    let status = scene(point)["interaction"].clone();
    assert!(status["hint"].as_str().unwrap().starts_with("Tap to place a point"));
    assert_eq!(status["pending"], false);
    let free = commands(&hover(100., 120.), [25, 95, 190]);
    assert_eq!(free[0], json!(["M", 94., 120.]));
    assert_eq!(free[1], json!(["L", 106., 120.]));
    commit(point, &[pen(100., 120.)]);
    assert!(scene(point)["interaction"]["hint"].as_str().unwrap().starts_with("Drag the point"));
    assert!(commands(&hover(220., 180.), [25, 95, 190]).is_null(), "a tap away would dismiss, not place");
    commit(point, &[pen(100., 120.), pen(112., 132.)]);
    assert!(canvas_save());
    let adjusted = Notebook::open(&path)?.active_page()?.document;
    assert_eq!(adjusted.objects().len(), 1);
    assert_eq!(*adjusted.objects()[0].payload, json!({"x":112.,"y":132.}));
    commit(point, &[pen(112., 132.), pen(100., 120.)]);
    action(point, &scene(point)["interaction"]["accept_adjustment"]);

    // At 25% zoom the committed dot remains ten logical pixels wide.
    let quarter = c"{\"offset\":{\"x\":0,\"y\":0},\"scale\":0.25,\"rotation\":0}";
    assert!(unsafe {
        // SAFETY: The view JSON remains in a live, NUL-terminated CString throughout
        // navigation.
        canvas_view(quarter.as_ptr())
    });
    let point_scene = scene(point);
    let dot = point_scene["groups"].as_array().unwrap().iter()
        .flat_map(|group| group["paths"].as_array().unwrap())
        .find(|path| path["fill"] == json!([28, 73, 165])).unwrap_or_else(|| panic!("missing marker: {point_scene}"));
    assert_eq!(dot["commands"][0], json!(["M", 100., 100.]));

    // Hover and contact preview agree on the exact accepted existing point.
    // The point stays filled and the hover adds a ring instead of a diamond.
    assert!(canvas_set_quick_draw(true));
    let near = pen(27., 31.);
    let snap = commands(&hover(near.x, near.y), [28, 73, 165]);
    assert_eq!(snap[0], json!(["M", 100., 88.]));
    assert_eq!(snap[1][0], "C");
    let preview = value(unsafe {
        // SAFETY: The tool id stays live and one initialized sample is borrowed for exactly one
        // record.
        canvas_preview_samples(point.as_ptr(), &near, 1, 41, 0)
    });
    assert_eq!(commands(&preview, [28, 73, 165]), snap);
    commit(point, &[near]);
    assert!(canvas_save());
    let saved = Notebook::open(&path)?.active_page()?.document;
    assert_eq!(saved.objects().len(), 1);
    assert_eq!(*saved.objects()[0].payload, json!({"x":100.,"y":120.}));

    let normal = c"{\"offset\":{\"x\":0,\"y\":0},\"scale\":1,\"rotation\":0}";
    assert!(unsafe {
        // SAFETY: The view JSON remains in a live, NUL-terminated CString throughout
        // navigation.
        canvas_view(normal.as_ptr())
    });
    action(circle, &json!({"settings":{"circle_method":"square_bounds","geometry_snap_distance":0}}));
    commit(circle, &[pen(160., 160.)]);
    let capturing = scene(circle)["interaction"].clone();
    assert_eq!(capturing["hint"], "Tap the second point");
    assert_eq!(capturing["pending"], true);
    assert!(capturing["confirm"].is_null());

    commit(circle, &[pen(160., 160.)]);
    let invalid_scene = scene(circle);
    let invalid = invalid_scene["interaction"].clone();
    assert_eq!(commands(&invalid_scene, [178, 45, 38])[0], json!(["M",155.,155.]));
    assert!(invalid["hint"].as_str().unwrap().starts_with("Invalid draft"));
    assert_eq!(invalid["pending"], true);
    assert!(invalid["confirm"].is_null());
    assert!(invalid["accept_adjustment"].is_null());
    action(circle, &invalid["back"]);

    commit(circle, &[pen(160., 160.), pen(220., 220.)]);
    let ready = scene(circle)["interaction"].clone();
    assert_eq!(ready["hint"], "Adjust draft · Done to confirm");
    action(circle, &ready["accept_adjustment"]);
    assert_eq!(scene(circle)["interaction"]["pending"], false);
    assert!(canvas_save());
    assert_eq!(Notebook::open(&path)?.active_page()?.document.objects().len(), 2);
    Ok(())
}
