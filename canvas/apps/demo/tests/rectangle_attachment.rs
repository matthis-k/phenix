use canvas_core::{Document, Editor, PathCommand, Point, PointerSample, Primitive, Result};
use serde_json::json;

fn drag(a:(f64,f64),b:(f64,f64))->[PointerSample;2]{
    [PointerSample::new(Point::new(a.0,a.1),0.5),PointerSample::new(Point::new(b.0,b.1),0.5)]
}

#[test]
fn quick_rectangle_tracks_snapped_height_in_both_diagonal_directions()->Result<()>{
    let tool="phenix.geometry.rectangle-tool";
    let select="phenix.selection.select";
    // Try both forms shown in the tablet screenshots, with a corner
    // target on one end and a position on the opposite edge on the other.
    for (reverse,lock) in [(false,Some(true)),(true,Some(true)),(false,None),(true,None),(false,Some(false))]{
        let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
        assert!(e.apply_gesture(tool,0,&drag((150.,200.),(850.,320.)))?);
        let parent=e.document().objects().last().unwrap().id;
        let parent_source=e.document().object(parent).unwrap().path_source.unwrap();
        e.apply(tool,0,json!({"construction":{"kind":"accept"}}))?;
        if let Some(lock)=lock{e.apply(tool,0,json!({"settings":{"lock_snaps":lock}}))?;}
        let (a,b)=if reverse{((151.,319.),(372.,202.))}else{((151.,202.),(372.,319.))};
        assert!(e.apply_gesture(tool,0,&drag(a,b))?);
        let child=e.document().objects().last().unwrap().id;
        assert_ne!(parent,child);
        let source=e.document().object(child).unwrap().path_source.unwrap();
        let attached=lock!=Some(false);
        let bindings=&e.document().object(source).unwrap().geometry_bindings;
        assert_eq!(bindings.len(),if attached{2}else{0},"reverse={reverse} lock={lock:?}");
        if attached{
            assert!(bindings.values().all(|target|target.object_id==parent_source));
            assert_eq!(bindings.values().filter(|target|!target.feature.coordinate.is_null()).count(),1);
        }
        let world_ends=|e:&Editor,id|{
            let o=e.document().object(id).unwrap();
            ["start","end"].map(|k|o.transform.apply(serde_json::from_value(o.payload[k].clone()).unwrap()))
        };
        let original=world_ends(&e,child);
        assert_eq!((original[0].y-original[1].y).abs(),120.);
        e.apply(select,0,json!({"settings":{"scope":"artwork","alignment_distance":0.}}))?;
        e.apply_gesture(select,0,&drag((850.,320.),(850.,320.)))?;
        assert!(e.selection().contains(&parent));
        let before=e.document().clone();
        let resize=drag((850.,320.),(850.,460.));
        let preview=e.preview(select,&resize)?;
        let expected_height=if attached{260.}else{120.};
        if attached{
            assert!(preview.hidden_objects.contains(&child));
            assert!(preview.groups.iter().any(|(t,primitives)| primitives.iter().any(|p|matches!(p,
                Primitive::Path{commands,..} if commands.iter().any(|c|matches!(c,
                    PathCommand::Line(q) if (t.apply(*q).y-460.).abs()<1e-8&&(t.apply(*q).x-372.).abs()<1e-8))))));
        }else{assert!(!preview.hidden_objects.contains(&child));}
        assert_eq!(e.document(),&before);
        assert!(e.apply_gesture(select,0,&resize)?);
        let updated=world_ends(&e,child);
        assert_eq!((updated[0].y-updated[1].y).abs(),expected_height);
        assert_eq!((updated[0].x-updated[1].x).abs(),(original[0].x-original[1].x).abs());
        assert_eq!(updated[0].y.min(updated[1].y),200.);
        assert!(e.undo());
        assert_eq!(e.document(),&before);
    }
    Ok(())
}
