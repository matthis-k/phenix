use canvas_core::notebook::Notebook;
use canvas_core::{Document,Editor,Point,PointerSample,PathCommand,Primitive,Result};
use serde_json::json;

const ERASE:&str="phenix.ink.eraser";
const LINE:&str="phenix.geometry.line-tool";
const GUIDE:&str="phenix.geometry.construct.line";
const NORMAL:&str="phenix.selection.select";
fn gesture(points:&[(f64,f64)])->Vec<PointerSample>{
    points.iter().map(|&(x,y)|PointerSample::new(Point::new(x,y),0.5)).collect()
}
fn draw(e:&mut Editor,tool:&str,a:(f64,f64),b:(f64,f64))->Result<u64>{
    e.activate_tool(tool)?;
    assert!(e.apply_gesture(tool,0,&gesture(&[a,b]))?);
    Ok(e.document().objects().last().unwrap().id)
}
fn erase(e:&mut Editor,points:&[(f64,f64)])->Result<bool>{
    e.activate_tool(ERASE)?;
    e.apply_gesture(ERASE,0,&gesture(points))
}
fn segment_gap(paths:&[Primitive],a:Point,b:Point)->bool{
    paths.iter().any(|p|matches!(p,Primitive::Path{commands,..}
        if commands.windows(2).any(|w|matches!(w,[PathCommand::Line(x),PathCommand::Move(y)]
            if (*x-a).hypot()<1e-6&&(*y-b).hypot()<1e-6))))
}
#[test]
fn whole_erase_auto_art_removes_a_quick_shape_and_its_private_guide()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    let unrelated=draw(&mut e,GUIDE,(140.,390.),(440.,390.))?;
    let paint=draw(&mut e,LINE,(140.,220.),(440.,220.))?;
    let pair=e.document().object(paint).unwrap().path_source.unwrap();
    let before=e.document().clone();
    assert!(!erase(&mut e,&[(280.,360.),(280.,420.)])?);
    assert!(erase(&mut e,&[(280.,190.),(280.,250.)])?);
    assert!(e.document().object(pair).is_none());
    assert!(e.document().object(paint).is_none());
    assert!(e.document().object(unrelated).is_some());
    assert!(e.undo());
    assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn partial_erase_keeps_editable_geometry_but_cuts_both_painted_outlines()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    let paint=draw(&mut e,LINE,(140.,220.),(440.,220.))?;
    let pair=e.document().object(paint).unwrap().path_source.unwrap();
    let original=e.document().object(pair).unwrap().payload.clone();
    e.apply(ERASE,0,json!({"settings":{"mode":"partial","scope":"both","radius":10.}}))?;
    let samples=gesture(&[(280.,195.),(280.,245.)]);
    let preview=e.preview(ERASE,&samples)?;
    assert!(preview.hidden_objects.contains(&paint));
    assert!(preview.reference_overrides.contains(&pair));
    let (a,b)=(Point::new(269.,220.),Point::new(291.,220.));
    assert!(preview.groups.iter().any(|(_,paths)|segment_gap(paths,a,b)));
    assert!(segment_gap(&preview.paths,a,b));
    assert!(e.apply_gesture(ERASE,0,&samples)?);
    let source=e.document().object(pair).unwrap();
    assert_eq!(source.payload,original);
    assert_eq!(source.outline,e.document().object(paint).unwrap().outline);
    let scene=e.render()?;
    assert!(scene.groups.iter().any(|(_,paths,id)|*id==Some(paint)&&segment_gap(paths,a,b)));
    assert!(!erase(&mut e,&[(280.,220.)])?,"a repeated erase in an existing gap changed the document");
    assert!(e.undo());
    assert!(e.document().object(pair).unwrap().outline.is_none());
    Ok(())
}

#[test]
fn auto_scope_follows_latest_tool_then_can_be_overridden()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    let paint=draw(&mut e,LINE,(140.,220.),(440.,220.))?;
    let pair=e.document().object(paint).unwrap().path_source.unwrap();
    let guide=draw(&mut e,GUIDE,(140.,390.),(440.,390.))?;
    assert!(erase(&mut e,&[(280.,360.),(280.,420.)])?);
    assert!(e.document().object(paint).is_some());
    assert!(e.document().object(guide).is_none());
    // Targeting the paired construction side still erases both objects.
    assert!(erase(&mut e,&[(280.,190.),(280.,250.)])?);
    assert!(e.document().object(paint).is_none());
    assert!(e.document().object(pair).is_none());
    let guide=draw(&mut e,GUIDE,(140.,390.),(440.,390.))?;
    e.apply(ERASE,0,json!({"settings":{"scope":"artwork"}}))?;
    assert!(!erase(&mut e,&[(280.,360.),(280.,420.)])?);
    assert!(e.document().object(guide).is_some());
    Ok(())
}

#[test]
fn erasing_art_does_not_remove_a_guide_that_another_shape_uses()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    let paint=draw(&mut e,LINE,(160.,220.),(460.,220.))?;
    let pair=e.document().object(paint).unwrap().path_source.unwrap();
    e.apply(GUIDE,0,json!({"settings":{"line_method":"on_guide","curve_angle":90.}}))?;
    let dependent=draw(&mut e,GUIDE,(245.,220.),(245.,350.))?;
    assert_eq!(e.document().object(dependent).unwrap().geometry_bindings["start"].object_id,pair);
    e.apply(ERASE,0,json!({"settings":{"scope":"artwork"}}))?;
    assert!(erase(&mut e,&[(335.,200.),(335.,245.)])?);
    assert!(e.document().object(paint).is_none());
    assert!(e.document().object(pair).is_some());
    assert!(e.document().object(dependent).is_some());
    Ok(())
}

#[test]
fn partial_circle_preserves_vector_curves_and_round_trips()->Result<()>{
    let circle="phenix.geometry.circle-tool";
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    let paint=draw(&mut e,circle,(290.,280.),(390.,280.))?;
    let guide=e.document().object(paint).unwrap().path_source.unwrap();
    e.activate_tool(NORMAL)?;
    e.apply(ERASE,0,json!({"settings":{"mode":"partial","radius":10.}}))?;
    assert!(erase(&mut e,&[(290.,155.),(290.,205.)])?);
    assert!(e.document().object(guide).is_some());
    let scene=e.render()?;
    assert!(scene.groups.iter().any(|(_,paths,id)|*id==Some(paint)&&paths.iter().any(|p|
        matches!(p,Primitive::Path{commands,..} if commands.iter().any(|c|matches!(c,PathCommand::Cubic(..)))&&commands.iter().filter(|c|matches!(c,PathCommand::Move(..))).count()>1))));
    let path=std::env::temp_dir().join(format!("canvas-shape-erase-{}.sqlite",std::process::id()));
    Notebook::create_with_document(&path,Default::default(),e.document())?;
    let restored=Notebook::open(&path)?.active_page()?.document;
    std::fs::remove_file(path)?;
    assert_eq!(restored,*e.document());
    let reopened=Editor::new(restored,canvas_standard::development_contributions()?)?;
    assert_eq!(reopened.render()?.groups,scene.groups);
    Ok(())
}
