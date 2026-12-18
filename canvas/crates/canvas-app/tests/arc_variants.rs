use canvas_core::{Document,Editor,Point,PointerSample,Result};
use serde_json::json;

const ARC:&str="phenix.geometry.construct.arc";
const ELLIPTICAL_ARC:&str="phenix.geometry.construct.elliptical-arc";
const NORMAL:&str="phenix.selection.select";
fn p(x:f64,y:f64)->Point{Point::new(x,y)}
fn gesture(editor:&mut Editor, tool:&str, points:&[Point])->Result<bool>{
    let samples:Vec<_>=points.iter().copied().map(|p|PointerSample::new(p,1.)).collect();
    editor.apply_gesture(tool,0,&samples)
}
#[test]
fn elliptical_arc_normal_properties_and_endpoints_share_one_geometry()->Result<()>{
    let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    assert!(gesture(&mut editor,ELLIPTICAL_ARC,&[p(100.,100.),p(500.,320.)])?);
    let arc=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.elliptical-arc").ok_or("missing arc")?;
    let id=arc.id;
    assert_eq!(arc.payload["start"],0.);
    assert_eq!(arc.payload["end"],90.);
    editor.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    editor.apply(NORMAL,0,json!({"context":"clear"}))?;
    gesture(&mut editor,NORMAL,&[p(441.42135623731,287.78174593052)])?;
    assert!(editor.selection().contains(&id));
    let before=editor.read(NORMAL).object_property_panel(id)?;
    assert_eq!(before["fields"][0]["label"],"Start angle");
    assert_eq!(before["fields"][2]["choices"][1]["label"],"Counterclockwise");

    // Move the existing End handle round the ellipse with a normal gesture.
    assert!(gesture(&mut editor,NORMAL,&[p(300.,320.),p(357.735026919,310.)])?);
    let fields=editor.read(NORMAL).geometry_properties(id)?;
    assert!((fields[1].value-60.).abs()<1e-8);
    assert_eq!(fields[0].value,0.);
    let set_property=|editor:&mut Editor,key:&str,value:f64|editor.apply(NORMAL,0,
        json!({"context":"set-property","object":id.to_string(),"change":{"key":key,"value":value}}));
    assert!(set_property(&mut editor,"start",10.)?);
    assert!(set_property(&mut editor,"end",90.)?);
    assert!(set_property(&mut editor,"sweep_direction",-1.)?);
    assert!(set_property(&mut editor,"sweep_direction",0.).is_err());
    let arc=editor.document().object(id).ok_or("missing edited arc")?;
    assert_eq!(arc.payload["start"],10.);
    assert_eq!(arc.payload["end"],90.);
    assert_eq!(arc.payload["clockwise"],false);
    assert_eq!(arc.payload["x_radius"],200.);
    assert_eq!(arc.payload["y_radius"],110.);
    Ok(())
}

#[test]
fn circular_variant_authors_only_the_requested_arc()->Result<()>{
    let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    editor.apply(ARC,0,json!({"settings":{"start":350.,"end":10.}}))?;
    assert!(gesture(&mut editor,ARC,&[p(250.,250.),p(325.,250.)])?);
    let object=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.arc").ok_or("missing circle trim")?;
    assert_eq!(object.payload["start"],350.);
    assert_eq!(object.payload["end"],10.);
    assert_eq!(object.payload["x_radius"],object.payload["y_radius"]);
    assert!(editor.read(ARC).nearest_selectable_reference(p(325.,250.),6.)?.is_some());
    assert!(editor.read(ARC).nearest_selectable_reference(p(175.,250.),6.)?.is_none());
    Ok(())
}
