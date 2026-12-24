use canvas_core::{Document,Editor,Point,PointerSample,Result};
use serde_json::json;
use std::collections::BTreeSet;

const GUIDE:&str="phenix.geometry.construct.rectangle";
const RECT:&str="phenix.geometry.rectangle-tool";
const NORMAL:&str="phenix.selection.select";
const ERASE:&str="phenix.ink.eraser";
fn gesture(a:(f64,f64),b:(f64,f64))->[PointerSample;2]{
    [a,b].map(|(x,y)|PointerSample::new(Point::new(x,y),0.5))
}

#[test]
fn direct_corners_keep_the_rectangle_then_break_releases_four_shared_points()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    e.apply(GUIDE,0,json!({"settings":{"boundaries":false}}))?;
    assert!(e.apply_gesture(GUIDE,0,&gesture((160.,200.),(420.,400.)))?);
    let id=e.document().objects().last().unwrap().id;
    e.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply_gesture(NORMAL,0,&gesture((420.,200.),(420.,200.)))?;
    assert!(e.selection().contains(&id));
    assert!(e.apply_gesture(NORMAL,0,&gesture((420.,200.),(455.,175.)))?);
    let rect=e.document().object(id).unwrap();
    assert_eq!(rect.payload["start"],json!({"x":160.,"y":175.}));
    assert_eq!(rect.payload["end"],json!({"x":455.,"y":400.}));
    let before=e.document().clone();

    e.apply(NORMAL,0,json!({"context":"break-boundary","ids":[id]}))?;
    assert!(e.document().object(id).is_none());
    let points:BTreeSet<_>=e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.point").map(|o|o.id).collect();
    let lines:BTreeSet<_>=e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").map(|o|o.id).collect();
    assert_eq!(points.len(),4);assert_eq!(lines.len(),4);
    for &point in &points{
        assert_eq!(lines.iter().filter(|&&id|e.document().object(id).unwrap().geometry_bindings.values().any(|b|b.object_id==point)).count(),2);
    }
    e.apply(NORMAL,0,json!({"context":"clear"}))?;
    e.apply_gesture(NORMAL,0,&gesture((455.,175.),(455.,175.)))?;
    let point=*e.selection().first().unwrap();
    assert!(points.contains(&point));
    assert!(e.apply_gesture(NORMAL,0,&gesture((455.,175.),(478.,149.)))?);
    let updated=Point::new(478.,149.);
    let touched=lines.iter().filter(|&&id|{
        let o=e.document().object(id).unwrap();
        ["start","end"].into_iter().any(|k|serde_json::from_value::<Point>(o.payload[k].clone()).ok()==Some(updated))
    }).count();
    assert_eq!(touched,2);
    e.apply(ERASE,0,json!({"settings":{"scope":"construction"}}))?;
    assert!(e.apply_gesture(ERASE,0,&gesture((300.,380.),(300.,425.)))?);
    assert_eq!(points.iter().filter(|&&id|e.document().object(id).is_some()).count(),4);
    assert_eq!(lines.iter().filter(|&&id|e.document().object(id).is_some()).count(),3);
    assert!(e.undo());assert!(e.undo());assert!(e.undo());assert_eq!(e.document().objects(),before.objects());
    Ok(())
}

#[test]
fn quick_rectangle_break_keeps_art_on_each_edge_and_releases_only_one_pair_at_a_time()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    e.activate_tool(RECT)?;
    assert!(e.apply_gesture(RECT,0,&gesture((160.,200.),(420.,400.)))?);
    let paint=e.document().objects().last().unwrap().id;
    e.apply(NORMAL,0,json!({"context":"break-boundary","object":paint.to_string()}))?;
    let painted:Vec<_>=e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.line").map(|o|o.id).collect();
    assert_eq!(painted.len(),4);
    assert!(painted.iter().all(|id|e.document().object(*id).unwrap().path_source.is_some()));
    e.apply(ERASE,0,json!({"settings":{"scope":"artwork"}}))?;
    assert!(e.apply_gesture(ERASE,0,&gesture((300.,180.),(300.,220.)))?);
    assert_eq!(painted.iter().filter(|&&id|e.document().object(id).is_some()).count(),3);
    assert_eq!(e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").count(),3);
    assert_eq!(e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.point").count(),4);
    Ok(())
}
