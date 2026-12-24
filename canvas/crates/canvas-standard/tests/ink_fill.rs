use canvas_core::{Document,Editor,Point,PointerSample,Result};
use serde_json::json;

fn gesture(e:&mut Editor, tool:&str, pts:&[(f64,f64)])->Result<bool>{
    let s:Vec<_>=pts.iter().enumerate().map(|(i,&(x,y))|
        PointerSample::new(Point::new(x,y),[0.55,0.8,0.4][i%3])).collect();
    e.apply_gesture(tool,0,&s)
}
fn pen(e:&mut Editor, pts:&[(f64,f64)])->Result<bool>{gesture(e,canvas_ink::TOOL,pts)}
fn fill(e:&mut Editor, p:(f64,f64))->Result<bool>{gesture(e,canvas_geometry::FILL_TOOL,&[p])}
fn fills(e:&Editor)->Vec<&canvas_core::Object>{
    e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.fill").collect()
}

#[test]
fn bucket_respects_open_and_adjacent_ink_and_preserves_paint_order()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    assert!(pen(&mut e,&[(100.,100.),(200.,100.),(200.,200.),(100.,200.),(100.,100.)])?);
    assert!(pen(&mut e,&[(220.,100.),(320.,100.),(320.,200.),(220.,200.),(220.,100.)])?);
    assert!(pen(&mut e,&[(340.,100.),(440.,100.),(440.,200.),(340.,200.),(340.,120.)])?);
    let initial:Vec<_>=e.document().objects().iter().map(|o|o.id).collect();
    assert_eq!(initial.len(),3);
    assert!(!fill(&mut e,(390.,150.))?);
    assert!(!fill(&mut e,(210.,150.))?);
    assert!(fills(&e).is_empty());
    assert!(fill(&mut e,(150.,150.))?);
    let first=fills(&e)[0].id;
    assert_eq!(e.document().objects()[0].id,first);
    assert_eq!(e.document().objects()[1].id,initial[0]);
    assert!(fills(&e)[0].path_source.is_none());
    let objects=e.document().objects().to_vec();
    let _=fill(&mut e,(150.,150.))?;
    assert_eq!(e.document().objects(),objects.as_slice());
    assert!(fill(&mut e,(270.,150.))?);
    assert_eq!(fills(&e).len(),2);
    assert!(e.undo());
    assert_eq!(fills(&e).len(),1);
    assert!(e.redo());
    assert_eq!(fills(&e).len(),2);
    let serialized=serde_json::to_value(e.document())?;
    let reopened=Editor::new(serde_json::from_value(serialized)?,canvas_standard::contributions()?)?;
    assert_eq!(reopened.document().objects(),e.document().objects());
    Ok(())
}

#[test]
fn bucket_paint_erases_separately_and_partial_ink_cut_still_works()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    assert!(pen(&mut e,&[(100.,100.),(200.,100.),(200.,200.),(100.,200.),(100.,100.)])?);
    assert!(fill(&mut e,(150.,150.))?);
    let erase=canvas_ink::ERASE;
    e.apply(erase,0,json!({"settings":{"mode":"partial","scope":"artwork","radius":5.}}))?;
    assert!(gesture(&mut e,erase,&[(150.,65.),(150.,110.),(150.,145.)])?);
    assert_eq!(fills(&e).len(),1);
    assert!(e.document().objects().iter().filter(|o|o.type_id==canvas_ink::TYPE).count()>1);
    assert!(e.undo());
    e.apply(erase,0,json!({"settings":{"mode":"stroke","scope":"artwork","radius":5.}}))?;
    assert!(gesture(&mut e,erase,&[(145.,150.),(155.,150.)])?);
    assert!(fills(&e).is_empty());
    assert_eq!(e.document().objects().len(),1);
    Ok(())
}
