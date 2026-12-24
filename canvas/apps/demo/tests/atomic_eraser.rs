use canvas_core::{Document,Editor,FeatureCoordinate,GeometryAnchor,Point,PointerSample,Result};
use serde_json::{json,Value};

const RECT:&str="phenix.geometry.rectangle-tool";
const GUIDE_RECT:&str="phenix.geometry.construct.rectangle";
const GUIDE_LINE:&str="phenix.geometry.construct.line";
const POINT:&str="phenix.geometry.guide.point";
const ERASE:&str="phenix.ink.eraser";
const NORMAL:&str="phenix.selection.select";
fn gesture(a:(f64,f64),b:(f64,f64))->[PointerSample;2]{
    [a,b].map(|(x,y)|PointerSample::new(Point::new(x,y),0.5))
}
fn editor(d:Document)->Result<Editor>{Editor::new(d,canvas_standard::development_contributions()?)}
fn count(e:&Editor,ty:&str)->usize{e.document().objects().iter().filter(|o|o.type_id==ty).count()}
fn erase_target(e:&mut Editor,target:&str,scope:&str)->Result<()>{
    e.apply(ERASE,0,json!({"settings":{"target":target,"scope":scope}}))?;Ok(())
}

#[test]
fn default_erases_the_whole_rectangle_but_parts_erases_only_the_touched_edge()->Result<()>{
    for mode in [None,Some("parts")]{
        let mut e=editor(Document::default())?;
        e.activate_tool(RECT)?;
        assert!(e.apply_gesture(RECT,0,&gesture((160.,200.),(420.,400.)))?);
        let paint=e.document().objects().last().unwrap().id;
        let guide=e.document().object(paint).unwrap().path_source.unwrap();
        let original=e.document().clone();
        if let Some(mode)=mode{erase_target(&mut e,mode,"both")?;}
        let swipe=gesture((300.,180.),(300.,220.));
        let preview=e.preview(ERASE,&swipe)?;
        assert!(preview.hidden_objects.contains(&paint));
        if mode.is_some(){
            assert!(preview.reference_overrides.contains(&guide));
            assert_eq!(preview.groups.len(),1);
            assert_eq!(preview.groups[0].1.len(),3);
        }else{assert!(preview.groups.is_empty());}
        assert!(e.apply_gesture(ERASE,0,&swipe)?);
        assert!(e.document().object(paint).is_none());
        assert!(e.document().object(guide).is_none());
        if mode.is_some(){
            assert_eq!(count(&e,POINT),4);
            assert_eq!(count(&e,"phenix.geometry.guide.line"),3);
            assert_eq!(count(&e,"phenix.geometry.line"),3);
        }else{assert!(e.document().objects().is_empty());}
        assert!(e.undo());
        assert_eq!(e.document().objects(),original.objects());
    }
    Ok(())
}

#[test]
fn incremental_parts_accumulates_edges_without_orphaning_shared_points()->Result<()>{
    let mut e=editor(Document::default())?;
    e.apply(GUIDE_RECT,0,json!({"settings":{"boundaries":false}}))?;
    assert!(e.apply_gesture(GUIDE_RECT,0,&gesture((160.,200.),(420.,400.)))?);
    erase_target(&mut e,"parts","construction")?;
    let samples=[(300.,165.),(300.,250.),(450.,300.)].map(|(x,y)|PointerSample::new(Point::new(x,y),0.5));
    let first=e.preview(ERASE,&samples[..2])?;
    let incremental=e.preview_incremental(ERASE,&samples,Some(&first.history(2)))?;
    let full=e.preview(ERASE,&samples)?;
    assert_eq!(incremental.paths,full.paths);
    assert_eq!(incremental.reference_overrides,full.reference_overrides);
    assert!(e.apply_gesture_incremental(ERASE,0,&samples,Some(&incremental.history(3)))?);
    assert_eq!(count(&e,"phenix.geometry.guide.line"),2);
    assert_eq!(count(&e,POINT),3);
    Ok(())
}

#[test]
fn delete_prunes_last_owned_endpoints_but_keeps_manual_and_shared_points()->Result<()>{
    let mut e=editor(Document::default())?;
    let first=gesture((180.,300.),(340.,300.));
    assert!(e.apply_gesture(GUIDE_LINE,0,&first)?);
    let line=e.document().objects().last().unwrap().id;
    let original=e.document().object(line).unwrap().geometry_bindings.clone();
    e.apply(GUIDE_LINE,0,json!({"construction":{"kind":"accept"}}))?;
    let second=gesture((340.,300.),(500.,340.));
    assert!(e.apply_gesture(GUIDE_LINE,0,&second)?);
    let other=e.document().objects().last().unwrap().id;
    assert_eq!(e.document().object(other).unwrap().geometry_bindings["start"],original["end"]);
    e.apply(NORMAL,0,json!({"context":"delete","ids":[line]}))?;
    assert!(e.document().object(original["start"].object_id).is_none());
    assert!(e.document().object(original["end"].object_id).is_some());
    e.apply(NORMAL,0,json!({"context":"delete","ids":[other]}))?;
    assert!(e.document().objects().is_empty());

    assert!(e.apply_gesture("phenix.geometry.construct.point",0,&gesture((260.,270.),(260.,270.)))?);
    let manual=e.document().objects().last().unwrap().id;
    assert!(e.apply_gesture(GUIDE_LINE,0,&gesture((260.,270.),(440.,260.)))?);
    let line=e.document().objects().last().unwrap().id;
    e.apply(NORMAL,0,json!({"context":"delete","ids":[line]}))?;
    assert_eq!(e.document().objects().iter().map(|o|o.id).collect::<Vec<_>>(),[manual]);
    Ok(())
}

#[test]
fn inferred_corner_follows_a_surviving_vertex_without_owning_it()->Result<()>{
    let mut d=Document::default();
    let rect=d.insert(0,"phenix.geometry.guide.rectangle",1,json!({"start":{"x":160.,"y":200.},"end":{"x":420.,"y":400.}}))?;
    let outside=d.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":420.,"y":200.},"end":{"x":530.,"y":140.}}))?;
    d.bind_geometry(outside,"start",GeometryAnchor{weak:true,object_id:rect,
        feature:FeatureCoordinate{feature:"corner-x".into(),coordinate:Value::Null}})?;
    let mut e=editor(d)?;
    erase_target(&mut e,"parts","construction")?;
    assert!(e.apply_gesture(ERASE,0,&gesture((300.,180.),(300.,220.)))?);
    let binding=e.document().object(outside).unwrap().geometry_bindings["start"].clone();
    assert!(binding.weak);
    assert_eq!(e.document().object(binding.object_id).unwrap().type_id,POINT);
    assert_eq!(count(&e,POINT),4);
    e.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply_gesture(NORMAL,0,&gesture((420.,200.),(420.,200.)))?;
    assert!(e.selection().contains(&binding.object_id));
    assert!(e.apply_gesture(NORMAL,0,&gesture((420.,200.),(438.,175.)))?);
    assert_eq!(e.document().object(outside).unwrap().payload["start"],json!({"x":438.,"y":175.}));
    e.apply(NORMAL,0,json!({"context":"delete","ids":[outside]}))?;
    assert!(e.document().object(binding.object_id).is_some());
    assert_eq!(count(&e,"phenix.geometry.guide.line"),3);
    Ok(())
}

#[test]
fn deleting_a_weak_use_alone_does_not_consume_its_source_point()->Result<()>{
    let mut d=Document::default();
    let point=d.insert(0,POINT,1,json!({"x":250.,"y":220.}))?;
    d.set_object_lifetime(point,canvas_core::ObjectLifetime::OwnedByGeometryUsers)?;
    let line=d.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":250.,"y":220.},"end":{"x":400.,"y":220.}}))?;
    d.bind_geometry(line,"start",GeometryAnchor{weak:true,object_id:point,
        feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null}})?;
    let mut e=editor(d)?;
    e.apply(NORMAL,0,json!({"context":"delete","ids":[line]}))?;
    assert!(e.document().object(point).is_some());
    Ok(())
}


#[test]
fn individual_parts_keeps_edges_atomic_even_when_ink_erasing_is_partial()->Result<()>{
    let mut e=editor(Document::default())?;
    assert!(e.apply_gesture(GUIDE_LINE,0,&gesture((160.,200.),(420.,200.)))?);
    let line=e.document().objects().last().unwrap().id;
    e.apply(ERASE,0,json!({"settings":{"target":"parts","mode":"partial","scope":"construction"}}))?;
    let swipe=gesture((300.,180.),(300.,220.));
    assert!(e.preview(ERASE,&swipe)?.reference_overrides.contains(&line));
    assert!(e.apply_gesture(ERASE,0,&swipe)?);
    assert!(e.document().objects().is_empty());
    Ok(())
}

#[test]
fn brushing_an_edge_near_its_shared_endpoint_does_not_erase_the_point_marker()->Result<()>{
    let mut e=editor(Document::default())?;
    assert!(e.apply_gesture(GUIDE_LINE,0,&gesture((180.,300.),(340.,300.)))?);
    let line=e.document().objects().last().unwrap().id;
    let shared=e.document().object(line).unwrap().geometry_bindings["end"].object_id;
    e.apply(GUIDE_LINE,0,json!({"construction":{"kind":"accept"}}))?;
    assert!(e.apply_gesture(GUIDE_LINE,0,&gesture((340.,300.),(340.,450.)))?);
    let other=e.document().objects().last().unwrap().id;
    e.apply(ERASE,0,json!({"settings":{"target":"parts","scope":"construction","radius":8.5}}))?;
    let swipe=gesture((310.,297.),(331.,297.));
    assert!(e.apply_gesture(ERASE,0,&swipe)?);
    assert!(e.document().object(line).is_none());
    assert!(e.document().object(shared).is_some());
    assert_eq!(e.document().object(other).unwrap().geometry_bindings["start"].object_id,shared);
    Ok(())
}
