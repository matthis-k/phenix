use canvas_core::notebook::Notebook;
use canvas_app::*;
use serde_json::{Value,json};
use std::ffi::{CStr,CString,c_char};

fn read(ptr:*mut c_char)->Value{
    assert!(!ptr.is_null());
    // SAFETY: Read the owned native JSON string before its sole release.
    unsafe {
        let value=serde_json::from_slice(CStr::from_ptr(ptr).to_bytes()).unwrap();
        canvas_free_string(ptr);
        value
    }
}
fn pen(x:f64,y:f64)->CanvasPointerSample{
    CanvasPointerSample{x,y,pressure:0.65,inclination:0.,azimuth:0.,time_ms:0.,input_speed:0.,flags:0}
}
fn action(tool:&CStr,value:Value){
    let value=CString::new(value.to_string()).unwrap();
    assert!(unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(tool.as_ptr(),value.as_ptr())
    });
}
fn stroke(tool:&CStr,points:&[CanvasPointerSample]){
    assert!(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `points` slice.
        canvas_commit_samples(tool.as_ptr(),points.as_ptr(),points.len())
    },"commit {tool:?}");
}
fn preview(tool:&CStr,points:&[CanvasPointerSample],epoch:i64)->Value{
    read(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `points` slice.
        canvas_preview_samples(tool.as_ptr(),points.as_ptr(),points.len(),epoch,0)
    })
}
fn ink_groups(packet:&Value)->Vec<Value>{
    packet["groups"].as_array().unwrap().iter().filter(|g|
        g["paths"].as_array().is_some_and(|p|p.iter().any(|entry|entry["stroke"]["color"]==json!([39,72,108])))
    ).map(|g|json!([g["transform"],g["paths"]])).collect()
}
fn save(path:&std::path::Path)->canvas_core::Result<canvas_core::Document>{
    assert!(canvas_save());
    Ok(Notebook::open(path)?.active_page()?.document)
}

#[test]
fn symmetry_is_page_local_live_and_one_undo_per_gesture()->canvas_core::Result<()>{
    let dir=std::env::temp_dir().join(format!("canvas-symmetry-{}",std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let dir=Cleanup(dir);
    let path=dir.0.join("symmetric.canvas");
    let file=CString::new(path.to_str().unwrap())?;
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    let guide=c"phenix.geometry.symmetry";
    let ink=c"phenix.ink.fineline";
    let highlight=c"phenix.ink.highlighter";
    let pencil=c"phenix.ink.pencil";
    let samples=[pen(450.,300.),pen(470.,317.),pen(478.,345.)];
    stroke(guide,&[pen(400.,400.)]);
    let mirror=ink_groups(&preview(ink,&samples,6));
    assert_eq!(mirror.len(),2);
    stroke(ink,&samples);
    let scene=read(unsafe {
        // SAFETY: `ink` remains a live, NUL-terminated tool id through this call.
        canvas_scene(ink.as_ptr())
    });
    assert_eq!(ink_groups(&scene),mirror);
    let stored=save(&path)?;
    assert_eq!(stored.objects().len(),3);
    let mirrored=stored.objects()[2].transform.apply(canvas_core::Point::new(450.,300.));
    assert!((mirrored-canvas_core::Point::new(350.,300.)).hypot()<1e-8);
    assert!(canvas_undo());
    assert_eq!(save(&path)?.objects().len(),1);
    assert!(canvas_redo());
    assert_eq!(save(&path)?.objects().len(),3);

    // Updating or moving the guide must affect only new strokes, even with cached previews.
    action(guide,json!({"settings":{"mode":"radial","sectors":2,"step":0.}}));
    stroke(guide,&[pen(400.,400.),pen(410.,430.)]);
    let point=preview(ink,&samples,7);
    assert_eq!(ink_groups(&point).len(),2);
    stroke(ink,&samples);
    let stored=save(&path)?;
    let turn=stored.objects()[4].transform.apply(canvas_core::Point::new(450.,300.));
    assert_eq!(turn,canvas_core::Point::new(370.,560.));
    assert_eq!(stored.objects()[2].transform.apply(canvas_core::Point::new(450.,300.)),mirrored);

    let saved_point=dir.0.join("saved-point.canvas");
    std::fs::copy(&path,&saved_point)?;
    let saved_point=CString::new(saved_point.to_str().unwrap())?;
    action(guide,json!({"settings":{"mode":"radial","sectors":6,"step":60.}}));
    assert_eq!(ink_groups(&preview(ink,&samples,8)).len(),6);
    action(guide,json!({"settings":{"step":180.}}));
    assert_eq!(ink_groups(&preview(ink,&samples,9)).len(),2);
    action(guide,json!({"settings":{"mode":"kaleidoscope","sectors":6}}));
    let coverage=preview(highlight,&samples,10);
    assert_eq!(coverage["groups"].as_array().unwrap().iter().filter(|g|g["coverage_count"]==1).count(),12);
    assert!(canvas_contact_rendering(true));
    let contacts=|points:&[CanvasPointerSample],start|unsafe{
        // SAFETY: The pencil id and full sample slice stay live. Metadata is parsed from the
        // retained packet before its single release.
        let packet=canvas_preview_geometry(pencil.as_ptr(),points.as_ptr(),points.len(),11,start);
        assert!(!packet.is_null());
        let meta:Value=serde_json::from_slice(CStr::from_ptr(canvas_geometry_metadata(packet)).to_bytes()).unwrap();
        canvas_geometry_free(packet);
        meta["groups"].as_array().unwrap().iter().filter(|g|g.get("contacts").is_some()).count()
    };
    assert_eq!(contacts(&samples,0),12);
    assert_eq!(contacts(&[pen(480.,355.)],samples.len()),12);
    assert!(unsafe {
        // SAFETY: The local `saved_point` CString holds the path until copied.
        canvas_open(saved_point.as_ptr())
    });
    assert_eq!(ink_groups(&preview(ink,&samples,12)).len(),2); // saved two-sector rotation
    action(guide,json!({"op":"add"}));
    action(guide,json!({"settings":{"mode":"radial","sectors":6,"radius":60.}}));
    // Both pivots are at (410,430). The small guide must win only when the
    // stroke starts in its disk, even if its tail crosses the boundary.
    stroke(guide,&[pen(410.,430.)]);
    let inside=[pen(425.,402.),pen(500.,315.)];
    assert_eq!(ink_groups(&preview(ink,&inside,13)).len(),6);
    assert_eq!(ink_groups(&preview(ink,&samples,14)).len(),2);
    stroke(ink,&inside);
    let numbered_path=dir.0.join("saved-point.canvas");
    let stored=save(&numbered_path)?;
    let guides:Vec<_>=stored.objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.symmetry").collect();
    assert_eq!(guides.len(),2);
    assert_eq!(guides[0].payload["number"],1);
    assert_eq!(guides[1].payload["number"],2);
    assert_eq!(guides[0].payload["center"],guides[1].payload["center"]);
    assert_eq!(guides[1].payload["options"]["radius"],60.);
    let end=stored.objects().len();
    assert!(stored.objects()[end-6..].iter().all(|o|o.payload==stored.objects()[end-1].payload));
    assert!(canvas_undo());
    assert_eq!(save(&numbered_path)?.objects().len(),end-6);
    assert!(canvas_redo());

    // Grab guide 2's fanned-out badge, not guide 1 at the same pivot.
    stroke(guide,&[pen(422.5,430.),pen(452.5,430.)]);
    let moved=save(&numbered_path)?;
    let unchanged=moved.object(guides[0].id).unwrap();
    let edited=moved.object(guides[1].id).unwrap();
    assert_eq!(unchanged.payload["center"],json!({"x":410.,"y":430.}));
    assert_eq!(edited.payload["center"],json!({"x":440.,"y":430.}));
    assert_eq!(ink_groups(&preview(ink,&[pen(490.,430.),pen(520.,440.)],15)).len(),6);
    action(guide,json!({"settings":{"guide":1}}));
    action(guide,json!({"settings":{"enabled":false}}));
    assert_eq!(ink_groups(&preview(ink,&samples,16)).len(),1);
    assert_eq!(ink_groups(&preview(ink,&[pen(490.,430.),pen(520.,440.)],17)).len(),6);
    action(guide,json!({"op":"remove","id":edited.id}));
    assert_eq!(ink_groups(&preview(ink,&inside,18)).len(),1);
    let blank=dir.0.join("blank.canvas");
    let blank=CString::new(blank.to_str().unwrap())?;
    assert!(unsafe {
        // SAFETY: The local `blank` CString holds the path until copied.
        canvas_open(blank.as_ptr())
    });
    assert_eq!(ink_groups(&preview(ink,&samples,14)).len(),1);
    // A guide in one sector is repeated as a guide, not just used as
    // an independent local override. Six local rotations x six parent sites.
    use canvas_core::{Point,Transform};
    let core=Point::new(400.,400.);
    let child_center=Point::new(400.,260.);
    action(guide,json!({"settings":{"mode":"radial","sectors":6}}));
    stroke(guide,&[pen(core.x,core.y)]);
    let parent_id=save(std::path::Path::new(blank.to_str().unwrap()))?.objects()[0].id;
    action(guide,json!({"op":"add","parent":parent_id}));
    action(guide,json!({"settings":{"mode":"radial","sectors":6,"radius":40.}}));
    stroke(guide,&[pen(child_center.x,child_center.y)]);
    let p=Point::new(400.,240.);
    let q=Point::new(414.,234.);
    let ghost=Transform::rotation_about(core,std::f64::consts::TAU/6.);
    let (a,b)=(ghost.apply(p),ghost.apply(q));

    let starts=|data:Value,start:Point|{
        ink_groups(&data).into_iter().map(|g|{
            let transform:Transform=serde_json::from_value(g[0].clone()).unwrap();
            transform.apply(start)
        }).collect::<Vec<_>>()
    };
    let authored=[pen(p.x,p.y),pen(q.x,q.y)];
    let at_ghost=[pen(a.x,a.y),pen(b.x,b.y)];
    let canonical=starts(preview(ink,&authored,19),p);
    let repeated=starts(preview(ink,&at_ghost,20),a);
    assert_eq!(canonical.len(),36);
    assert_eq!(repeated.len(),36);
    assert!(canonical.iter().all(|c|repeated.iter().any(|r|(*c-*r).hypot()<1e-8)));
    for i in 0..6{
        let center=Transform::rotation_about(core,std::f64::consts::TAU*f64::from(i)/6.).apply(child_center);
        assert_eq!(canonical.iter().filter(|p|(**p-center).hypot()<25.).count(),6);
    }
    stroke(ink,&at_ghost);
    let composed_file=std::path::Path::new(blank.to_str().unwrap());
    let composed=save(composed_file)?;
    assert_eq!(composed.objects().len(),38);
    let child=&composed.objects()[1];
    assert_eq!(child.payload["parent"],parent_id);
    assert!(canvas_undo());
    assert_eq!(save(composed_file)?.objects().len(),2);

    action(guide,json!({"settings":{"guide":1}}));
    let attempt=CString::new(json!({"settings":{"repeat_with":child.id.to_string()}}).to_string())?;
    assert!(!unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(guide.as_ptr(),attempt.as_ptr())
    });
    assert_eq!(starts(preview(ink,&authored,21),p).len(),36);
    action(guide,json!({"settings":{"guide":2}}));
    action(guide,json!({"settings":{"angle":60.}}));
    let repeated_pivot=ghost.apply(child_center);
    let new_position=ghost.apply(Point::new(410.,260.));
    stroke(guide,&[pen(repeated_pivot.x,repeated_pivot.y),pen(new_position.x,new_position.y)]);
    let moved=save(composed_file)?;
    let center=&moved.object(child.id).unwrap().payload["center"];
    assert!((center["x"].as_f64().unwrap()-410.).abs()<1e-7);
    assert!((center["y"].as_f64().unwrap()-260.).abs()<1e-7);
    assert_eq!(moved.object(child.id).unwrap().payload["options"]["angle"],60.);
    // A linked child may sit exactly on its parent. Equal sixfold rotations
    // are the same six placements, not six overpainted copies of each.
    stroke(guide,&[pen(410.,260.),pen(core.x,core.y)]);
    let concentric=save(composed_file)?;
    let actual_center:Point=serde_json::from_value(concentric.object(child.id).unwrap().payload["center"].clone())?;
    assert!((actual_center-core).hypot()<1e-8);
    assert_eq!(concentric.object(child.id).unwrap().payload["parent"],parent_id);
    let at_shared_center=[pen(414.,389.),pen(426.,381.)];
    assert_eq!(ink_groups(&preview(ink,&at_shared_center,22)).len(),6);
    Ok(())
}
