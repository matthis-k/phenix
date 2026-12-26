//! Identical native frontend replay can export before/after geometry.
use canvas_core::notebook::Notebook;
use canvas_app::*;
use serde_json::{json, Value};
use std::ffi::{CStr, CString};

fn value(ptr: *mut std::ffi::c_char) -> Value {
    assert!(!ptr.is_null());
    // SAFETY: Read the owned native JSON string before its sole release.
    unsafe {
        let v = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes()).unwrap();
        canvas_free_string(ptr);
        v
    }
}
fn action(tool: &CStr, input: Value) {
    let v = CString::new(input.to_string()).unwrap();
    assert!(unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(tool.as_ptr(), v.as_ptr())
    }, "{tool:?}: {input}");
}
fn pen(x: f64, y: f64) -> CanvasPointerSample {
    CanvasPointerSample { x, y, pressure:0.7, inclination:0., azimuth:0., time_ms:0., input_speed:0., flags:0 }
}
fn tap(tool: &CStr, x: f64, y: f64) {
    assert!(unsafe {
        // SAFETY: The tool id stays live and one initialized sample is borrowed for exactly one
        // record.
        canvas_commit_samples(tool.as_ptr(), &pen(x,y), 1)
    });
}
fn paths(scene: &Value) -> impl Iterator<Item=&Value> {
    scene["groups"].as_array().unwrap().iter().flat_map(|group|group["paths"].as_array().unwrap())
}

#[test]
fn construction_marker_replay() -> canvas_core::Result<()> {
    let scratch=std::env::temp_dir().join(format!("canvas-marker-replay-{}",std::process::id()));
    std::fs::create_dir(&scratch)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);} }
    let scratch=Cleanup(scratch);
    let output=std::env::var_os("CANVAS_MARKER_EVIDENCE").map(std::path::PathBuf::from);
    if let Some(p)=&output{std::fs::create_dir_all(p)?;}
    let baseline=std::env::var_os("CANVAS_MARKER_BASELINE").is_some();
    let line=c"phenix.geometry.construct.line";
    let circle=c"phenix.geometry.construct.circle";
    let point=c"phenix.geometry.construct.point";
    let bezier=c"phenix.geometry.construct.cubic";
    let scene=|tool:&CStr|value(unsafe {
        // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
        canvas_scene(tool.as_ptr())
    });
    for (name,[r,g,b],accent,linked) in [
        ("light",[248,251,255],[28,73,165],[148,77,32]),
        ("dark",[22,34,56],[163,203,255],[255,202,117])
    ] {
        let path=scratch.0.join(format!("{name}.canvas"));
        let file=CString::new(path.to_str().ok_or("invalid path")?)?;
        assert!(unsafe {
            // SAFETY: The local `file` CString holds the path until copied.
            canvas_open_with_paper(file.as_ptr(),r,g,b)
        });
        assert!(canvas_set_quick_draw(true));
        action(point,json!({"settings":{"lock_snaps":true}}));
        tap(point,48.,55.);
        for [start,end] in [
            [[42.,132.],[322.,132.]], [[104.,211.],[256.,53.]],
            [[42.,180.],[315.,204.]], [[42.,105.],[321.,72.]],
        ]{
            action(line,json!({"start":{"x":start[0],"y":start[1]},"end":{"x":end[0],"y":end[1]}}));
        }
        action(circle,json!({"center":{"x":172.,"y":122.},"radius":62.}));
        action(bezier,json!({"points":[{"x":53.,"y":218.},{"x":122.,"y":148.},{"x":218.,"y":246.},{"x":308.,"y":170.}]}));
        let unplaced=scene(point);
        let intersects=value(unsafe {
            // SAFETY: The tool id and initialized pen record both outlive this call.
            canvas_hover_sample(point.as_ptr(),&pen(180.,132.))
        });
        if !baseline {
            let at_top=json!(["M",180.,127.]);
            assert!(!paths(&unplaced).any(|p|p["fill"]==json!(accent)&&p["commands"][0]==at_top));
            assert!(paths(&intersects).any(|p|p["stroke"]["color"]==json!(accent)&&
                p["commands"][0]==json!(["M",173.6,125.6])&&p["commands"][2][0]=="M"));
        }
        tap(point,180.,132.);
        assert!(canvas_save());
        let doc=Notebook::open(&path)?.active_page()?.document;
        let derived=doc.objects().iter().find(|o|o.intersection.is_some()).expect("locked crossing has two real parents");
        let p=&*derived.payload;
        let x=p["x"].as_f64().unwrap();
        let y=p["y"].as_f64().unwrap();
        assert!((x-180.).abs()<1e-6&&(y-132.).abs()<1e-6);
        let resting=scene(point);
        let reuse=value(unsafe {
            // SAFETY: The tool id and initialized pen record both outlive this call.
            canvas_hover_sample(point.as_ptr(),&pen(179.,131.))
        });
        if !baseline {
            let at_top=json!(["M",180.,127.]);
            let strokes:Vec<_>=paths(&resting).collect();
            let index=strokes.iter().position(|p|p["fill"]==json!(accent)&&p["commands"][0]==at_top).unwrap();
            let cross=strokes[index+1];
            assert_eq!(cross["stroke"]["color"],json!([r,g,b]));
            assert_eq!(cross["commands"].as_array().unwrap().len(),4);
            assert!(paths(&reuse).any(|p|p["stroke"]["color"]==json!(accent)&&p["commands"][0]==json!(["M",180.,124.])));
        }
        let select = |tool: &CStr, id| action(tool,json!({"construction":{"kind":"select","id":id}}));
        select(point,derived.id);
        let selected=scene(point);
        let circle_id=doc.objects().iter().find(|o|o.type_id=="phenix.geometry.guide.circle").unwrap().id;
        select(circle,circle_id);
        let circle_selected=scene(circle);
        let bezier_id=doc.objects().iter().find(|o|o.type_id=="phenix.geometry.guide.cubic").unwrap().id;
        select(bezier,bezier_id);
        let bezier_selected=scene(bezier);
        if !baseline {
            assert_eq!(selected["interaction"]["hint"],"Follows both guides");
            assert_eq!(selected["interaction"]["secondary"]["label"],"Detach");
            assert!(paths(&selected).any(|p|p["stroke"]["width"]==1.25&&p["commands"][0]==json!(["M",180.,124.])));
            for scene in [&selected,&reuse] {
                assert_eq!(paths(scene).filter(|p|p["stroke"]["width"]==2.5&&p["stroke"]["color"]==json!(linked)).count(),2);
            }
            assert!(!paths(&selected).any(|p|p["label"]=="Move parent guides"));
            let active_circle=paths(&circle_selected).filter(|p|p["stroke"]["width"]==3.&&p["stroke"]["color"]==json!(accent)).count();
            assert!(active_circle>=1);
            let round_handles=paths(&bezier_selected).filter(|p|p["fill"]==json!([250,250,250])&&p["commands"][1][0]=="C").count();
            assert_eq!(round_handles,2);
        }
        if !baseline {
            select(point,derived.id);
            let attached=scene(point);
            action(point,attached["interaction"]["secondary"]["input"].clone());
            let detached=scene(point);
            assert!(detached["interaction"]["secondary"].is_null());
            assert!(!paths(&detached).any(|p|p["stroke"]["color"]==json!(linked)));
            assert!(canvas_save());
            let updated=Notebook::open(&path)?.active_page()?.document;
            let free=updated.object(derived.id).unwrap();
            assert!(free.intersection.is_none());
            assert_eq!(free.payload,derived.payload);
            assert_eq!(free.transform,derived.transform);
            assert!(paths(&detached).any(|p|p["fill"]==json!(accent)&&p["commands"][0]==json!(["M",180.,127.])));
            if let Some(out)=&output{
                std::fs::write(out.join(format!("{name}-detached.json")),serde_json::to_vec(&detached)?)?;
            }
        }
        if let Some(out)=&output {
            for (state,payload) in [("before-place",intersects),("resting",resting),("reuse",reuse),("selected",selected),("circle-selected",circle_selected),("bezier-selected",bezier_selected)] {
                std::fs::write(out.join(format!("{name}-{state}.json")),serde_json::to_vec(&payload)?)?;
            }
        }
    }
    if !baseline {
        let path=scratch.0.join("unstyled.canvas");
        let file=CString::new(path.to_str().ok_or("invalid path")?)?;
        assert!(unsafe {
            // SAFETY: The local `file` CString holds the path until copied.
            canvas_open(file.as_ptr())
        });
        assert!(canvas_set_quick_draw(true));
        tap(point,48.,55.);
        assert!(paths(&scene(point)).any(|p|p["fill"]==json!([28,73,165])));
        assert!(canvas_set_fallback_paper(22,34,56));
        assert!(paths(&scene(point)).any(|p|p["fill"]==json!([163,203,255])));
        assert!(!canvas_set_fallback_paper(22,34,56));
        assert!(canvas_save());
        assert!(Notebook::open(&path)?.active_page()?.document.paint_catalog().paper.is_none());
    }
    Ok(())
}
