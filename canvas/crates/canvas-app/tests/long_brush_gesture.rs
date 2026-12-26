//! Exercise the same numeric preview, commit, save, and undo entry points as Qt.
use canvas_core::notebook::Notebook;
use canvas_app::*;
use canvas_core::Result;
use serde_json::Value;
use std::ffi::{CStr, CString};

fn error() -> String {
    let ptr = canvas_take_error();
    if ptr.is_null() {
        return "no native error recorded".into();
    }
    // SAFETY: The non-null error string came from canvas_take_error. Copy the text before
    // returning ownership once.
    unsafe {
        let detail = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        canvas_free_string(ptr);
        detail
    }
}

fn packet(ptr: *mut CanvasGeometryPacket) -> (Value, usize) {
    assert!(!ptr.is_null(), "{}", error());
    // SAFETY: The live scene packet owns its metadata and geometry until both reads finish and
    // we release it once.
    unsafe {
        let metadata = serde_json::from_slice(CStr::from_ptr(canvas_geometry_metadata(ptr)).to_bytes());
        let count = canvas_geometry_count(ptr);
        canvas_geometry_free(ptr);
        (metadata.expect("valid geometry metadata"), count)
    }
}

#[test]
fn long_brush_preview_commit_and_undo_through_numeric_abi() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("canvas-long-brush-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    let dir = Cleanup(dir);
    let path = dir.0.join("long.canvas");
    let path_c = CString::new(path.to_str().ok_or("invalid test path")?)?;
    assert!(unsafe {
        // SAFETY: The local `path_c` CString holds the path until copied.
        canvas_open(path_c.as_ptr())
    }, "{}", error());

    // Distinct positions all the way to pen-up. Vary pressure and tilt so
    // this exercises real brush evaluation, not only transport retention.
    let samples: Vec<_> = (0..=64 * 1024).map(|i| CanvasPointerSample {
        x: 60. + i as f64 / 256.,
        y: 120. + (i % 31) as f64 / 256.,
        pressure: (1 + (i % 8)) as f64 / 8.,
        inclination: 0.5,
        azimuth: 0.6,
        time_ms: i as f64,
        input_speed: 0.,
        flags: 1 | 2 | 4, // tilt, azimuth, timestamp
    }).collect();
    for (brush, analytic) in [(canvas_ink::TOOL, false), (canvas_ink::PENCIL, true)] {
        let tool = CString::new(brush)?;
        assert!(canvas_contact_rendering(analytic), "{}", error());
        for len in [19_999, 20_000, 20_001] {
            let epoch = len as i64;
            let (prefix, prefix_data) = packet(unsafe {
                // SAFETY: The brush CString stays live and the initialized sample vector
                // contains at least 1024 records.
                canvas_preview_geometry(tool.as_ptr(), samples.as_ptr(), 1024, epoch, 0)
            });
            assert!(prefix_data > 0);
            let start = 1024;
            let (preview, preview_data) = packet(unsafe {
                // SAFETY: The brush id outlives the call and start..len is wholly within the
                // initialized sample vector.
                canvas_preview_geometry(tool.as_ptr(), samples[start..].as_ptr(), len - start, epoch, start)
            });
            assert!(preview_data > 0);
            let scene_before = packet(unsafe {
                // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
                canvas_scene_geometry(tool.as_ptr(), true, false)
            }).0;
            assert_eq!(scene_before["order"], serde_json::json!([]), "preview must not commit");
            assert!(unsafe {
                // SAFETY: The brush CString stays live and each tested len is within the
                // initialized sample vector.
                canvas_commit_samples(tool.as_ptr(), samples.as_ptr(), len)
            }, "{brush} at {len}: {}", error());
            let (scene, scene_data) = packet(unsafe {
                // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
                canvas_scene_geometry(tool.as_ptr(), true, false)
            });
            assert_eq!(scene["order"].as_array().unwrap().len(), 1);
            assert!(scene_data > 0);
            if analytic {
                assert!(prefix["groups"].as_array().unwrap().iter().any(|g| g.get("contacts").is_some()));
                assert!(preview["groups"].as_array().unwrap().iter().any(|g| g.get("contacts").is_some()));
                assert!(scene["groups"].as_array().unwrap().iter().any(|g| g.get("contacts").is_some()));
            }
            assert!(canvas_save(), "{}", error());
            let document = Notebook::open(&path)?.active_page()?.document;
            let ink: canvas_ink::Ink = serde_json::from_value(document.objects()[0].payload.as_ref().clone())?;
            assert_eq!(ink.samples.len(), len, "commit must not trim incoming samples");
            let last = &ink.samples[len - 1];
            assert_eq!(last.position.x, samples[len - 1].x);
            assert_eq!(last.position.y, samples[len - 1].y);
            assert_eq!(last.pressure, samples[len - 1].pressure);
            assert_eq!(last.time_ms, Some(samples[len - 1].time_ms));
            assert_eq!(last.tilt.unwrap().inclination, samples[len - 1].inclination);
            assert!(canvas_undo());
            let undone = packet(unsafe {
                // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
                canvas_scene_geometry(tool.as_ptr(), true, false)
            }).0;
            assert_eq!(undone["order"], serde_json::json!([]), "one undo removes the whole stroke");
        }
        let limit = samples.len();
        // SAFETY: The brush CString and the entire vector stay live. The oversized gesture
        // still supplies exactly limit records.
        let overeager = unsafe { canvas_preview_geometry(tool.as_ptr(), samples.as_ptr(), limit, 0, 0) };
        if !overeager.is_null() {
            // SAFETY: A non-null preview returned an owned packet. No borrowed views exist and
            // this is its only release.
            unsafe { canvas_geometry_free(overeager) };
            panic!("expected oversized freehand preview to fail");
        }
        assert_eq!(error(), "freehand stroke exceeds sample budget");
        assert!(!unsafe {
            // SAFETY: The policy limit is exceeded with a real, fully initialized vector of
            // exactly limit samples and a live brush id.
            canvas_commit_samples(tool.as_ptr(), samples.as_ptr(), limit)
        });
        assert_eq!(error(), "freehand stroke exceeds sample budget");
        assert!(!canvas_undo(), "rejected stroke must not add an undo entry");
    }
    Ok(())
}
