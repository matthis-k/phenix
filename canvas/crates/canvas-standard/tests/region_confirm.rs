use canvas_core::{Document,Editor,Point,PointerSample,Result};
use serde_json::json;

const FILL:&str="phenix.geometry.fill";
const AREA:&str="phenix.geometry.construct.area";
const OUTLINE:&str="phenix.geometry.outline";

fn tap(e:&mut Editor, tool:&str)->Result<bool>{
    e.apply_gesture(tool,0,&[PointerSample::new(Point::new(150.,120.),0.5)])
}
fn count(e:&Editor,t:&str)->usize{e.document().objects().iter().filter(|o|o.type_id==t).count()}

#[test]
fn fill_through_area_and_fill_through_tap_are_deduplicated_in_both_orders()->Result<()>{
    for area_first in [true,false]{
        let mut e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
        e.apply("phenix.geometry.construct.circle",0,json!({"center":{"x":150.,"y":120.},"radius":50.}))?;
        let mut first=None;
        if !area_first{
            assert!(tap(&mut e,FILL)?);
            first=e.selection().first().copied();
        }
        assert!(tap(&mut e,AREA)?);
        let area=*e.selection().first().unwrap();
        let confirm=e.interaction_status(FILL)?.unwrap().confirm.unwrap();
        e.apply(FILL,0,confirm)?;
        let selected=e.selection().first().copied();
        if area_first{
            assert_eq!(e.document().object(selected.unwrap()).unwrap().path_source,Some(area));
            let _=tap(&mut e,FILL)?;
            assert_eq!(e.selection().first().copied(),selected);
        }else{
            assert_eq!(selected,first);
        }
        assert_eq!(count(&e,FILL),1);
    }
    Ok(())
}

#[test]
fn traced_outline_is_complete_and_confirm_does_not_duplicate_source_paint()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    e.apply("phenix.geometry.construct.line",0,json!({"start":{"x":70.,"y":120.},"end":{"x":230.,"y":120.}}))?;
    let guide=e.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.line").unwrap().id;
    let gesture=[Point::new(72.,121.),Point::new(140.,120.),Point::new(228.,119.)]
        .map(|p|PointerSample::new(p,0.5));
    assert!(e.apply_gesture(OUTLINE,0,&gesture)?);
    let result=*e.selection().first().unwrap();
    assert!(e.interaction_status(OUTLINE)?.unwrap().confirm.is_none());
    e.apply(OUTLINE,0,json!({"source":result}))?;
    assert_eq!(count(&e,OUTLINE),1);
    assert!(e.undo());
    e.apply(OUTLINE,0,json!({"source":guide}))?;
    e.apply(OUTLINE,0,json!({"source":guide}))?;
    assert_eq!(count(&e,OUTLINE),1);
    Ok(())
}
