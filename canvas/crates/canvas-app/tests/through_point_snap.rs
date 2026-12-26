//! Exercise the same native pointer and preview entry points used by Qt.
use canvas_core::notebook::Notebook;
use canvas_app::*;
use canvas_core::{Object, Point, Result};
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};

const SEGMENT: &CStr = c"phenix.geometry.construct.line";
const POINT: &CStr = c"phenix.geometry.construct.point";
const RAY: &CStr = c"phenix.geometry.construct.ray";
const INFINITE: &CStr = c"phenix.geometry.construct.infinite-line";

fn pen(x: f64, y: f64) -> CanvasPointerSample {
    CanvasPointerSample { x, y, pressure:0.6, inclination:0., azimuth:0., time_ms:0., input_speed:0., flags:0 }
}
fn value(ptr: *mut c_char) -> Value {
    assert!(!ptr.is_null());
    // SAFETY: Read the owned native JSON string before its sole release.
    unsafe {
        let v = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes());
        canvas_free_string(ptr);
        v.unwrap()
    }
}
fn action(tool: &CStr, settings: Value) {
    let v = CString::new(json!({"settings":settings}).to_string()).unwrap();
    assert!(unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(tool.as_ptr(), v.as_ptr())
    });
}
fn gesture(tool: &CStr, s: &[CanvasPointerSample]) {
    assert!(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `s` slice.
        canvas_commit_samples(tool.as_ptr(), s.as_ptr(), s.len())
    });
}
fn near(p: Point, expected: (f64, f64)) {
    assert!((p - Point::new(expected.0, expected.1)).hypot() < 1e-8, "{p:?} ≠ {expected:?}");
}
fn point(coordinates: &Value) -> Point {
    Point::new(coordinates[1].as_f64().unwrap(), coordinates[2].as_f64().unwrap())
}
fn expect_preview_line(scene: &Value, a: (f64, f64), b: (f64, f64)) {
    let matches = scene["groups"].as_array().unwrap().iter().flat_map(|group|group["paths"].as_array().unwrap())
        .filter_map(|path| path["commands"].as_array())
        .any(|cs| cs.len()==2 && cs[0][0]=="M" && cs[1][0]=="L" &&
            (point(&cs[0])-Point::new(a.0,a.1)).hypot()<1e-8 &&
            (point(&cs[1])-Point::new(b.0,b.1)).hypot()<1e-8);
    assert!(matches, "missing expected preview {a:?} → {b:?}: {scene}");
}
fn endpoints(object: &Object, a: (f64, f64), b: (f64, f64)) {
    for (field, expected) in [("start",a), ("end",b)] {
        let p: Point = serde_json::from_value(object.payload[field].clone()).unwrap();
        near(object.transform.apply(p), expected);
    }
}

#[test]
fn through_point_snaps_pen_down_preview_and_commit_without_steering_the_tip() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("canvas-through-point-snap-{}",std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self) { let _=std::fs::remove_dir_all(&self.0); } }
    let dir=Cleanup(dir);
    let path=dir.0.join("lines.canvas");
    let file=CString::new(path.to_str().ok_or("invalid path")?)?;
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    assert!(canvas_set_quick_draw(true));

    // The chosen straight guide is horizontal and 100 units long;
    // through-point output should remain independent of where it was picked.
    action(SEGMENT,json!({"lock_snaps":false}));
    gesture(SEGMENT,&[pen(60.,70.),pen(160.,70.)]);
    for (x,y) in [(240.,135.),(355.,255.),(359.,184.),(465.,195.),(553.,210.)] {
        gesture(POINT,&[pen(x,y)]);
    }

    action(SEGMENT,json!({"line_method":"through_point","curve_angle":90.,"lock_snaps":true,"geometry_snap_distance":8.}));
    gesture(SEGMENT,&[pen(100.,70.)]);
    let h=value(unsafe {
        // SAFETY: `SEGMENT` remains a live, NUL-terminated tool id through this call.
        canvas_hover(SEGMENT.as_ptr(),243.,138.)
    });
    expect_preview_line(&h,(240.,135.),(240.,235.));
    let tap=[pen(243.,138.)];
    let preview=value(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `tap` slice.
        canvas_preview_samples(SEGMENT.as_ptr(),tap.as_ptr(),tap.len(),1,0)
    });
    expect_preview_line(&preview,(240.,135.),(240.,235.));
    gesture(SEGMENT,&tap);

    // Drag upward near a decoy point at the tip. It must not steer or
    // change the projected extent; the first sample supplies the snap.
    action(RAY,json!({"line_method":"through_point","curve_angle":90.,"lock_snaps":false,"geometry_snap_distance":8.}));
    gesture(RAY,&[pen(115.,70.)]);
    let drag=[pen(357.,258.),pen(360.,181.)];
    let preview=value(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `drag` slice.
        canvas_preview_samples(RAY.as_ptr(),drag.as_ptr(),drag.len(),2,0)
    });
    expect_preview_line(&preview,(355.,255.),(355.,178.));
    gesture(RAY,&drag);

    action(INFINITE,json!({"line_method":"through_point","curve_angle":0.,"lock_snaps":true,"geometry_snap_distance":8.}));
    gesture(INFINITE,&[pen(115.,70.)]);
    gesture(INFINITE,&[pen(468.,198.)]);

    // Setting geometry snap distance to zero disables the origin snap,
    // but leaves the intentional direction-source pick accessible.
    action(SEGMENT,json!({"geometry_snap_distance":0.}));
    gesture(SEGMENT,&[pen(115.,70.)]);
    gesture(SEGMENT,&[pen(555.,212.)]);

    assert!(canvas_save());
    let saved=Notebook::open(&path)?.active_page()?.document;
    let segments:Vec<_>=saved.objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").collect();
    assert_eq!(segments.len(),3);
    let source=segments[0];
    endpoints(segments[1],(240.,135.),(240.,235.));
    endpoints(segments[2],(555.,212.),(555.,312.));
    let ray=saved.objects().iter().find(|o|o.type_id=="phenix.geometry.guide.ray").unwrap();
    endpoints(ray,(355.,255.),(355.,178.));
    assert!(ray.geometry_bindings.is_empty());
    let infinite=saved.objects().iter().find(|o|o.type_id=="phenix.geometry.guide.infinite-line").unwrap();
    endpoints(infinite,(465.,195.),(565.,195.));
    for (made,position) in [(segments[1],(240.,135.)),(infinite,(465.,195.))] {
        let start=made.geometry_bindings.get("start").expect("snapped through point must stay linked");
        let anchor=saved.object(start.object_id).unwrap();
        assert_eq!(anchor.type_id,"phenix.geometry.guide.point");
        near(anchor.transform.apply(serde_json::from_value((*anchor.payload).clone())?),position);
        let direction=made.geometry_bindings.get("direction").unwrap();
        assert_eq!(direction.object_id,source.id);
        assert!(direction.weak);
    }
    assert_eq!(segments[2].geometry_bindings.len(),1);
    assert_eq!(segments[2].geometry_bindings["start"].object_id,source.id);

    // Move the existing point through a separate input path, then undo and
    // redo: the origin and full signed extent travel together.
    let attached=segments[1].id;
    let point_id=segments[1].geometry_bindings["start"].object_id;
    let select=CString::new(json!({"construction":{"kind":"select","id":point_id}}).to_string())?;
    assert!(unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(POINT.as_ptr(),select.as_ptr())
    });
    gesture(POINT,&[pen(240.,135.),pen(280.,155.)]);
    assert!(canvas_save());
    let moved=Notebook::open(&path)?.active_page()?.document;
    endpoints(moved.object(attached).unwrap(),(280.,155.),(280.,255.));
    assert_eq!(moved.object(attached).unwrap().geometry_bindings,segments[1].geometry_bindings);
    assert!(canvas_undo());
    assert!(canvas_save());
    endpoints(Notebook::open(&path)?.active_page()?.document.object(attached).unwrap(),(240.,135.),(240.,235.));
    assert!(canvas_redo());
    assert!(canvas_save());
    endpoints(Notebook::open(&path)?.active_page()?.document.object(attached).unwrap(),(280.,155.),(280.,255.));

    let select=CString::new(json!({"construction":{"kind":"select","id":attached}}).to_string())?;
    assert!(unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(SEGMENT.as_ptr(),select.as_ptr())
    });
    let unlock=CString::new(json!({"construction":{"kind":"unlock","id":attached,"handle":"start"}}).to_string())?;
    assert!(unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(SEGMENT.as_ptr(),unlock.as_ptr())
    });
    assert!(canvas_save());
    let unlocked=Notebook::open(&path)?.active_page()?.document;
    assert!(!unlocked.object(attached).unwrap().geometry_bindings.contains_key("start"));
    assert_eq!(unlocked.object(attached).unwrap().geometry_bindings["direction"].object_id,source.id);
    assert!(unlocked.object(point_id).is_some());
    endpoints(unlocked.object(attached).unwrap(),(280.,155.),(280.,255.));
    assert!(canvas_undo());

    // Removing only the direction guide leaves the origin anchor active,
    // with the last direction frozen rather than treating the point as a guide.
    let remove=CString::new(json!({"construction":{"kind":"remove","id":source.id}}).to_string())?;
    assert!(unsafe {
        // SAFETY: The tool id and action stay NUL-terminated during dispatch.
        canvas_action(SEGMENT.as_ptr(),remove.as_ptr())
    });
    assert!(canvas_save());
    let detached=Notebook::open(&path)?.active_page()?.document;
    let detached=detached.object(attached).unwrap();
    assert_eq!(detached.geometry_bindings.len(),1);
    assert_eq!(detached.geometry_bindings["start"].object_id,point_id);
    endpoints(detached,(280.,155.),(280.,255.));
    Ok(())
}
