//! Exercise the real Line tool through the same numeric C ABI used by Qt.
use canvas_core::notebook::Notebook;
use canvas_app::*;
use canvas_core::StrokePattern;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};

fn value(ptr: *mut c_char) -> Value {
    assert!(!ptr.is_null());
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

fn artwork(scene: &Value, color: [u8; 3]) -> Value {
    scene["groups"].as_array().unwrap().iter()
        .flat_map(|group| group["paths"].as_array().unwrap())
        .find(|path| path["stroke"]["color"] == json!(color))
        .unwrap_or_else(|| panic!("missing line in {scene}")).clone()
}

#[test]
fn line_pattern_retains_exact_geometry_and_round_trips() -> canvas_core::Result<()> {
    let dir = std::env::temp_dir().join(format!("canvas-line-pattern-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    let dir = Cleanup(dir);
    let path = dir.0.join("lines.canvas");
    let file = CString::new(path.to_str().ok_or("invalid test path")?)?;
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    assert!(canvas_set_quick_draw(true));

    let line = c"phenix.geometry.line-tool";
    let action = |tool: &CStr, command: Value| {
        let text = CString::new(command.to_string()).unwrap();
        assert!(unsafe {
            // SAFETY: The tool id and action stay NUL-terminated during dispatch.
            canvas_action(tool.as_ptr(), text.as_ptr())
        });
    };
    let draw = |samples: &[CanvasPointerSample]| {
        assert!(unsafe {
            // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
            canvas_commit_samples(line.as_ptr(), samples.as_ptr(), samples.len())
        });
    };

    let default = [pen(100.,120.),pen(250.,120.)];
    draw(&default);
    let original = artwork(&value(unsafe {
        // SAFETY: `line` remains a live, NUL-terminated tool id through this call.
        canvas_scene(line.as_ptr())
    }),[36,107,93]);
    assert_eq!(original["commands"],json!([["M",100.,120.],["L",250.,120.]]));

    let samples = [pen(100.,200.),pen(250.,200.)];
    action(line,json!({"settings":{"stroke_distance":8.,"stroke_length":0.,"width":4.,"opacity":0.8,"color":[25,95,190]}}));
    let live = value(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
        canvas_preview_samples(line.as_ptr(),samples.as_ptr(),samples.len(),42,0)
    });
    let dotted = artwork(&live,[25,95,190]);
    let commands = dotted["commands"].as_array().unwrap();
    assert!(commands.len()>=12);
    assert_eq!(dotted["stroke"]["width"],4.);
    assert_eq!(dotted["stroke"]["opacity"],0.8);
    for pair in commands.chunks_exact(2){
        assert_eq!(pair[0][0],"M");
        assert_eq!(pair[1][0],"L");
        assert_eq!(pair[0][2],200.);
        assert_eq!(pair[1][2],200.);
        assert!(pair[1][1].as_f64().unwrap()-pair[0][1].as_f64().unwrap()<0.3);
    }
    let pitch=commands[2][1].as_f64().unwrap()-commands[0][1].as_f64().unwrap();
    assert!((pitch-12.008).abs()<1e-10);
    draw(&samples);
    assert_eq!(artwork(&value(unsafe {
        // SAFETY: `line` remains a live, NUL-terminated tool id through this call.
        canvas_scene(line.as_ptr())
    }),[25,95,190]),dotted);
    let dash_samples = [pen(100., 260.), pen(250., 260.)];
    action(line,json!({"settings":{"stroke_distance":15.,"stroke_length":20.,"width":4.,"color":[190,90,25]}}));
    let live_dash = value(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `dash_samples` slice.
        canvas_preview_samples(line.as_ptr(),dash_samples.as_ptr(),dash_samples.len(),43,0)
    });
    let dashed = artwork(&live_dash,[190,90,25]);
    assert_eq!(dashed["commands"][0],json!(["M",102.,260.]));
    assert_eq!(dashed["commands"][1],json!(["L",122.,260.]));
    assert_eq!(dashed["commands"][2],json!(["M",141.,260.]));
    draw(&dash_samples);
    assert_eq!(artwork(&value(unsafe {
        // SAFETY: `line` remains a live, NUL-terminated tool id through this call.
        canvas_scene(line.as_ptr())
    }),[190,90,25]),dashed);
    // Zero distance overrides the previous dash length rather than making
    // touching round caps. It is the same unbroken path as the default Line.
    let reset_samples = [pen(100., 320.), pen(250., 320.)];
    action(line,json!({"settings":{"stroke_distance":0.,"stroke_length":20.,"width":4.,"color":[50,90,175]}}));
    let live_reset = value(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `reset_samples` slice.
        canvas_preview_samples(line.as_ptr(),reset_samples.as_ptr(),reset_samples.len(),44,0)
    });
    let reset = artwork(&live_reset,[50,90,175]);
    assert_eq!(reset["commands"],json!([["M",100.,320.],["L",250.,320.]]));
    draw(&reset_samples);
    assert_eq!(artwork(&value(unsafe {
        // SAFETY: `line` remains a live, NUL-terminated tool id through this call.
        canvas_scene(line.as_ptr())
    }),[50,90,175]),reset);
    let fit_color = [90,50,175];
    let fit_samples = [pen(100.,380.),pen(500.,380.)];
    action(line,json!({"settings":{"stroke_scale":"fit","stroke_sections":20,"stroke_coverage":0.6,"width":4.,"color":fit_color}}));
    let live_fit = |points: &[CanvasPointerSample], epoch| {
        artwork(&value(unsafe {
            // SAFETY: Live tool id and a pointer and length from the same `points` slice.
            canvas_preview_samples(line.as_ptr(),points.as_ptr(),points.len(),epoch,0)
        }),fit_color)
    };
    let fit = live_fit(&fit_samples,45);
    let stretched = live_fit(&[pen(100.,380.),pen(700.,380.)],46);
    for (sample,expected_visible) in [(&fit,12.),(&stretched,18.)] {
        let edges=sample["commands"].as_array().unwrap();
        assert_eq!(edges.len(),40);
        let cap_width=sample["stroke"]["width"].as_f64().unwrap();
        assert!((edges[1][1].as_f64().unwrap()-edges[0][1].as_f64().unwrap()+cap_width-expected_visible).abs()<1e-10);
    }
    draw(&fit_samples);
    assert_eq!(artwork(&value(unsafe {
        // SAFETY: `line` remains a live, NUL-terminated tool id through this call.
        canvas_scene(line.as_ptr())
    }),fit_color),fit);
    assert!(canvas_save());

    let saved=Notebook::open(&path)?.active_page()?.document;
    let painted:Vec<_>=saved.objects().iter().filter(|o|o.type_id=="phenix.geometry.line").collect();
    assert_eq!(painted.len(),5);
    assert_eq!(painted[0].outline.as_ref().unwrap().stroke_pattern,StrokePattern::Solid);
    assert_eq!(painted[1].outline.as_ref().unwrap().stroke_pattern,StrokePattern::Patterned {distance: 8., length: 0.});
    assert_eq!(painted[2].outline.as_ref().unwrap().stroke_pattern,StrokePattern::Patterned {distance: 15., length: 20.});
    assert_eq!(painted[3].outline.as_ref().unwrap().stroke_pattern,StrokePattern::Solid);
    assert_eq!(painted[4].outline.as_ref().unwrap().stroke_pattern,StrokePattern::Fit {sections: 20, coverage: 0.6});
    assert_eq!(*painted[1].payload,json!({"start":{"x":100.,"y":200.},"end":{"x":250.,"y":200.}}));
    let guide=saved.objects().iter().find(|o|o.type_id=="phenix.geometry.guide.line"&&o.payload==painted[1].payload).unwrap();
    assert!(guide.outline.is_none());
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    let reopened=value(unsafe {
        // SAFETY: `line` remains a live, NUL-terminated tool id through this call.
        canvas_scene(line.as_ptr())
    });
    assert_eq!(artwork(&reopened,[36,107,93]),original);
    assert_eq!(artwork(&reopened,[25,95,190]),dotted);
    assert_eq!(artwork(&reopened,[190,90,25]),dashed);
    assert_eq!(artwork(&reopened,[50,90,175]),reset);
    assert_eq!(artwork(&reopened,fit_color),fit);
    Ok(())
}
