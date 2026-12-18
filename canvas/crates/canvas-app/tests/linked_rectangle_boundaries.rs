use canvas_core::{scenario_samples, Document, Editor, Point, Result};
use serde_json::json;

const RECT: &str = "phenix.geometry.construct.rectangle";

fn point(x: f64, y: f64) -> Point { Point::new(x, y) }
fn drag(editor: &mut Editor, a: Point, b: Point) -> Result<()> {
    editor.apply_gesture(RECT, 0, &scenario_samples("pen", &[a,b]))?;
    Ok(())
}
fn confirm(editor: &mut Editor) -> Result<u64> {
    assert!(editor.apply(RECT, 0, json!({"construction":{"kind":"confirm"}}))?);
    Ok(*editor.selection().first().unwrap())
}
fn selected(editor: &mut Editor, id: u64) -> Result<()> {
    editor.apply(RECT, 0, json!({"construction":{"kind":"select","id":id}}))?;
    assert!(editor.selection().contains(&id));
    Ok(())
}
fn endpoints(editor: &Editor, id: u64, start: Point, end: Point) {
    let o = editor.document().object(id).unwrap();
    for (key, expected) in [("start",start), ("end",end)] {
        let actual=o.transform.apply(serde_json::from_value(o.payload[key].clone()).unwrap());
        assert!((actual-expected).hypot()<1e-8,"{key}: {actual:?} != {expected:?}");
    }
}

#[test]
fn confirmed_bounds_keep_two_edge_incidence_anchors() -> Result<()> {
    let mut e = Editor::new(Document::default(),canvas_standard::contributions()?)?;
    e.apply(RECT, 0, json!({"settings":{"boundaries":true,"lock_snaps":true,"geometry_snap_distance":8.0}}))?;
    drag(&mut e,point(240.,240.),point(900.,620.))?;
    let parent=confirm(&mut e)?;
    e.apply(RECT,0,json!({"construction":{"kind":"accept"}}))?;
    assert!(e.selection().is_empty());

    // Reverse capture. A diagonal endpoint should follow each parent edge,
    // even though neither is coincident with an existing parent corner.
    drag(&mut e,point(700.,617.),point(370.,243.))?;
    let child=confirm(&mut e)?;
    let original=e.document().object(child).unwrap().geometry_bindings.clone();
    assert_eq!(original.len(),2);
    assert!(original.values().all(|target|target.object_id==parent && target.weak));
    endpoints(&e,child,point(700.,620.),point(370.,240.));

    selected(&mut e,parent)?;
    drag(&mut e,point(900.,620.),point(900.,690.))?;
    assert_eq!(e.document().object(child).unwrap().geometry_bindings,original);
    endpoints(&e,child,point(700.,690.),point(370.,240.));
    assert!(e.undo());
    endpoints(&e,child,point(700.,620.),point(370.,240.));
    assert!(e.redo());
    endpoints(&e,child,point(700.,690.),point(370.,240.));
    Ok(())
}
