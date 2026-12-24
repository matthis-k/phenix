use canvas_core::{Document, Editor, PathCommand, Point, PointerSample, Result};
use serde_json::json;

fn gesture(a:(f64,f64),b:(f64,f64))->[PointerSample;2]{
    [PointerSample::new(Point::new(a.0,a.1),0.5),PointerSample::new(Point::new(b.0,b.1),0.5)]
}

#[test]
fn area_segments_and_fill_work_on_rectangles_that_share_edges()->Result<()>{
    let quick="phenix.geometry.rectangle-tool";
    let select="phenix.selection.select";
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    assert!(e.apply_gesture(quick,0,&gesture((150.,200.),(850.,320.)))?);
    let parent=e.document().objects().last().unwrap().id;
    e.apply(quick,0,json!({"construction":{"kind":"accept"}}))?;
    assert!(e.apply_gesture(quick,0,&gesture((151.,201.),(372.,319.)))?);
    let drawing=e.document().clone();
    let bounds=|editor:&Editor,id:u64|->Result<[f64;4]>{
        let o=editor.document().object(id).unwrap();
        let paths:Vec<Vec<PathCommand>>=serde_json::from_value(o.payload["paths"].clone())?;
        let mut b=[f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY];
        for p in paths.iter().flatten().filter_map(|c|match c{PathCommand::Move(p)|PathCommand::Line(p)=>Some(o.transform.apply(*p)),_=>None}){
            b=[b[0].min(p.x),b[1].min(p.y),b[2].max(p.x),b[3].max(p.y)];
        }
        Ok(b)
    };
    let close=|actual:[f64;4],expected:[f64;4]|assert!(actual.iter().zip(expected).all(|(a,b)|(*a-b).abs()<1e-5),"{actual:?} != {expected:?}");
    for tool in ["phenix.geometry.construct.area","phenix.geometry.fill"]{
        for (x,l,r) in [(240.,150.,372.),(600.,372.,850.)]{
            let mut editor=Editor::new(drawing.clone(),canvas_standard::development_contributions()?)?;
            let tap=gesture((x,250.),(x,250.));
            assert!(!editor.preview(tool,&tap)?.paths.is_empty());
            assert!(editor.apply_gesture(tool,0,&tap)?);
            let area=editor.document().objects().last().unwrap().id;
            assert!(editor.document().object(area).unwrap().region_source.is_some());
            close(bounds(&editor,area)?,[l,200.,r,320.]);
            editor.apply(select,0,json!({"settings":{"scope":"artwork","alignment_distance":0.}}))?;
            editor.apply(select,0,json!({"context":"clear"}))?;
            editor.apply_gesture(select,0,&gesture((850.,320.),(850.,320.)))?;
            assert!(editor.selection().contains(&parent));
            assert!(editor.apply_gesture(select,0,&gesture((850.,320.),(850.,460.)))?);
            assert!(!editor.document().object(area).unwrap().geometry_unavailable);
            close(bounds(&editor,area)?,[l,200.,r,460.]);
        }
    }
    Ok(())
}
