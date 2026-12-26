//! Exercise the actual tool settings and gesture/scene ABI used by Qt.
use canvas_core::notebook::Notebook;
use canvas_app::*;
use serde_json::{json, Value};
use std::ffi::{c_char,CStr,CString};

fn value(ptr:*mut c_char)->Value{
    assert!(!ptr.is_null());
    // SAFETY: Read the owned native JSON string before its sole release.
    unsafe{
        let data=serde_json::from_slice(CStr::from_ptr(ptr).to_bytes());
        canvas_free_string(ptr);
        data.unwrap()
    }
}
fn pen(x:f64,y:f64)->CanvasPointerSample{
    CanvasPointerSample{x,y,pressure:0.6,inclination:0.,azimuth:0.,time_ms:0.,input_speed:0.,flags:0}
}
fn paths(scene:&Value)->impl Iterator<Item=&Value>{
    scene["groups"].as_array().unwrap().iter().flat_map(|group|group["paths"].as_array().unwrap())
}
fn action(tool:&CStr,command:Value)->bool{
    let command=CString::new(command.to_string()).unwrap();
    // SAFETY: The tool id and action stay NUL-terminated during dispatch.
    unsafe{canvas_action(tool.as_ptr(),command.as_ptr())}
}
fn scene(tool:&CStr)->Value{value(unsafe {
    // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
    canvas_scene(tool.as_ptr())
})}

#[test]
fn start_and_end_arrowheads_preview_commit_and_follow_semantic_line()->canvas_core::Result<()>{
    let dir=std::env::temp_dir().join(format!("canvas-line-ends-{}",std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let dir=Cleanup(dir);
    let path=dir.0.join("lines.canvas");
    let file=CString::new(path.to_str().ok_or("invalid path")?)?;
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    assert!(canvas_set_quick_draw(true));
    let line=c"phenix.geometry.line-tool";
    let segment=c"phenix.geometry.construct.line";
    let ray=c"phenix.geometry.construct.ray";
    let infinite=c"phenix.geometry.construct.infinite-line";
    let color=[101,172,251];
    assert!(action(line,json!({"settings":{"arrow_start":true,"color":color,"stroke_distance":8.,"stroke_length":0.}})));
    assert!(action(line,json!({"settings":{"arrow_end":true}})));
    let menu=value(unsafe {
        // SAFETY: `line` remains a live, NUL-terminated tool id through this call.
        canvas_menu(line.as_ptr())
    });
    assert_eq!(menu["panel"]["values"]["arrow_start"],true);
    assert_eq!(menu["panel"]["values"]["arrow_end"],true);
    assert!(menu["panel"]["values"].get("arrowheads").is_none());
    let samples=[pen(240.,120.),pen(100.,120.)];
    let draw=|tool:&CStr,samples:&[CanvasPointerSample]|assert!(
        // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
        unsafe{canvas_commit_samples(tool.as_ptr(),samples.as_ptr(),samples.len())}
    );
    let heads=|result:&Value| paths(result).filter(|p|
        p["stroke"]["color"]==json!(color) && p["commands"].as_array().is_some_and(|x|x.len()==3))
        .map(|p|p["commands"][1].clone()).collect::<Vec<_>>();
    let preview=value(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `samples` slice.
        canvas_preview_samples(line.as_ptr(),samples.as_ptr(),samples.len(),1,0)
    });
    // Reversed drag still treats the pen-down point as Start.
    assert_eq!(heads(&preview),vec![json!(["L",240.,120.]),json!(["L",100.,120.])]);
    assert!(paths(&preview).any(|p|p["stroke"]["color"]==json!(color)
        &&p["commands"].as_array().is_some_and(|x|x.len()>6)));
    draw(line,&samples);
    assert_eq!(heads(&scene(line)),heads(&preview));
    assert!(canvas_save());

    let saved=Notebook::open(&path)?.active_page()?.document;
    let painted=saved.objects().iter().find(|o|o.type_id=="phenix.geometry.line").unwrap();
    assert_eq!(painted.payload["arrowheads"],"both");
    let source=painted.path_source.unwrap();
    let mut editor=canvas_core::Editor::new(saved,canvas_standard::contributions()?)?;
    let read=editor.read("phenix.selection.select");
    let source_paths=read.source_paths_world(source)?.unwrap();
    assert_eq!(source_paths,vec![vec![canvas_core::PathCommand::Move(canvas_core::Point::new(240.,120.)),
        canvas_core::PathCommand::Line(canvas_core::Point::new(100.,120.))]]);
    editor.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    editor.apply("phenix.selection.select",0,json!({"context":"properties","object":source.to_string()}))?;
    editor.apply("phenix.selection.select",0,json!({"context":"set-property","change":{"key":"length","value":170.,"reference":"start"}}))?;
    let painted=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.line").unwrap();
    assert_eq!(painted.payload["arrowheads"],"both");
    assert!((painted.payload["end"]["x"].as_f64().unwrap()-70.).abs()<1e-8);
    assert!((painted.payload["end"]["y"].as_f64().unwrap()-120.).abs()<1e-8);
    let painted_id=painted.id;
    let before=editor.document().object(source).unwrap().clone();
    let normal="phenix.selection.select";
    editor.apply(normal,0,json!({"context":"properties","object":painted_id.to_string()}))?;
    let fields=editor.read(normal).geometry_properties(painted_id)?;
    for key in ["arrow_start","arrow_end"]{
        let field=fields.iter().find(|field|field.key==key).unwrap();
        assert_eq!(field.value,1.);
        assert!(field.toggle&&field.choices.is_empty());
    }
    assert!(editor.apply(normal,0,json!({"context":"set-property","change":{"key":"arrow_start","value":0.}}))?);
    let after=editor.document().object(source).unwrap();
    assert_eq!(after.payload["arrowheads"],"end");
    assert_eq!(after.payload["start"],before.payload["start"]);
    assert_eq!(after.payload["end"],before.payload["end"]);
    assert_eq!(after.geometry_bindings,before.geometry_bindings);
    assert_eq!(editor.document().object(painted_id).unwrap().payload["arrowheads"],"end");

    // An arrow decoration on a parallel-through-point keeps the original
    // through point, exactly the same reference binding, and the same direction.
    let guide="phenix.geometry.construct.line";
    editor.apply(guide,0,json!({"settings":{"line_method":"through_point","curve_angle":0.,"lock_snaps":true}}))?;
    let p=|x,y|canvas_core::PointerSample::new(canvas_core::Point::new(x,y),0.);
    editor.apply_gesture(guide,0,&[p(153.,120.)])?;
    assert!(editor.apply_gesture(guide,0,&[p(177.,194.)])?);
    let constrained=editor.document().objects().iter().find(|o|o.construction.as_ref()
        .and_then(|v|v.get("attached_direction")).is_some()).unwrap().clone();
    assert!(!constrained.geometry_bindings.is_empty());
    editor.apply(normal,0,json!({"context":"properties","object":constrained.id.to_string()}))?;
    for key in ["arrow_start","arrow_end"]{
        assert!(editor.apply(normal,0,json!({"context":"set-property","change":{"key":key,"value":1.}}))?);
    }
    let decorated=editor.document().object(constrained.id).unwrap();
    assert_eq!(decorated.payload["arrowheads"],"both");
    assert_eq!(decorated.payload["start"],constrained.payload["start"]);
    assert_eq!(decorated.payload["end"],constrained.payload["end"]);
    assert_eq!(decorated.transform,constrained.transform);
    assert_eq!(decorated.construction,constrained.construction);
    assert_eq!(decorated.geometry_bindings,constrained.geometry_bindings);

    assert!(action(segment,json!({"settings":{"arrow_end":true}})));
    draw(segment,&[pen(90.,235.),pen(235.,235.)]);
    assert!(paths(&scene(segment)).any(|p|p["commands"][1]==json!(["L",235.,235.])
        &&p["commands"].as_array().is_some_and(|x|x.len()==3)));
    assert!(action(ray,json!({"settings":{"arrow_start":true}})));
    draw(ray,&[pen(150.,340.),pen(270.,340.)]);
    let ray_scene=scene(ray);
    assert!(paths(&ray_scene).any(|p|p["commands"][1]==json!(["L",150.,340.])
        &&p["commands"].as_array().is_some_and(|x|x.len()==3)));
    assert!(!action(ray,json!({"settings":{"arrow_end":true}})));
    assert!(!action(infinite,json!({"settings":{"arrow_start":true,"arrow_end":true}})));
    let settings=|tool:&CStr|value(unsafe {
        // SAFETY: `tool` remains a live, NUL-terminated tool id through this call.
        canvas_menu(tool.as_ptr())
    })["panel"]["values"].clone();
    assert!(settings(ray).get("arrow_start").is_some());
    assert!(settings(ray).get("arrow_end").is_none());
    assert!(settings(infinite).get("arrow_start").is_none());
    assert!(settings(infinite).get("arrow_end").is_none());
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    assert_eq!(heads(&scene(line)),heads(&preview));
    Ok(())
}
