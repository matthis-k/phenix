use canvas_core::{Document, Editor, PathCommand, Point, PointerSample, Primitive, Result};
use serde_json::json;

fn gesture(a:(f64,f64),b:(f64,f64))->[PointerSample;2] {
    [PointerSample::new(Point::new(a.0,a.1),0.5),PointerSample::new(Point::new(b.0,b.1),0.5)]
}

#[test]
fn circle_intersection_chord_survives_drag_until_actual_tangency()->Result<()>{
    let mut doc=Document::default();
    let center=Point::new(380.,680.);
    let fixed=Point::new(373.,456.);
    let distance=(fixed-center).hypot();
    let fixed_radius=224.;
    let tangent_radius=distance+fixed_radius;
    let initial_radius=tangent_radius-200.;
    let dir=canvas_core::kurbo::Vec2::new(0.6,-0.8);
    let first=center+dir*initial_radius;
    let circle=doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":center,"radius":initial_radius,"definition":{"method":"radius","point":first}}))?;
    doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":fixed,"radius":fixed_radius}))?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    let line="phenix.geometry.construct.line";
    let select="phenix.selection.select";
    e.apply(line,0,json!({"settings":{"snap_property":"off","lock_snaps":true}}))?;
    let crossings=|radius:f64|{
        let axis=(fixed-center)/distance;
        let normal=canvas_core::kurbo::Vec2::new(-axis.y,axis.x);
        let x=(radius*radius-fixed_radius*fixed_radius+distance*distance)/(2.*distance);
        let h=((radius-x)*(radius+x)).max(0.).sqrt();
        [center+axis*x+normal*h,center+axis*x-normal*h]
    };
    let [a,b]=crossings(initial_radius);
    let at=|p:Point|(p.x,p.y);
    assert!(e.apply_gesture(line,0,&gesture(at(a),at(b)))?);
    let chord=e.document().objects().last().unwrap().id;
    let links=["start","end"].map(|key| e.document().object(chord).unwrap().geometry_bindings[key].object_id);
    let orientations=links.map(|id|e.document().object(id).unwrap().intersection.as_ref().unwrap().orientation);
    e.apply(select,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    let handle=|r| at(center+dir*r);
    let before=e.document().clone();
    // A held gesture evaluates against the original seed on each motion.
    for room in [18.,9.,4.,1.,0.1,0.001,1e-5,1e-6,1e-7,1e-8,1e-9,0.,-0.00001,-0.1,0.001,9.]{
        e.apply_gesture(select,0,&gesture(handle(initial_radius),handle(initial_radius)))?;
        assert!(e.selection().contains(&circle));
        let r=tangent_radius-room;
        let drag=gesture(handle(initial_radius),handle(r));
        let preview=e.preview(select,&drag)?;
        // Both preview and pen-up must use the same physical branch.
        if room>0.{
            let [a,b]=crossings(r);
            let close=|p:Point,q:Point|(p-q).hypot()<1e-4;
            assert!(preview.paths.iter().any(|p|matches!(p,Primitive::Path{commands,..}
                if matches!(commands.as_slice(),[PathCommand::Move(x),PathCommand::Line(y)]
                    if (close(*x,a)&&close(*y,b))||(close(*x,b)&&close(*y,a))))),
                "live overlay dropped the chord with {room} units of overlap");
        }
        assert_eq!(e.document(),&before);
        assert!(e.apply_gesture(select,0,&drag)?);
        let moved=e.document().object(circle).unwrap();
        assert!((moved.payload["radius"].as_f64().unwrap()-r).abs()<1e-6,"remaining {room}: expected {r}, got {:?}",moved.payload);
        for (i,id) in links.into_iter().enumerate(){
            let point=e.document().object(id).unwrap();
            assert_eq!(point.geometry_unavailable,room<=0.,"intersection {i}, remaining {room}");
            assert_eq!(point.intersection.as_ref().unwrap().orientation,orientations[i]);
            if room>0.{
                let p=point.transform.apply(serde_json::from_value((*point.payload).clone())?);
                assert!((p-crossings(r)[i]).hypot()<1e-4,"wrong branch, remaining {room}: {p:?}");
            }
        }
        assert_eq!(e.document().object(chord).unwrap().geometry_unavailable,room<=0.,"chord, remaining {room}");
        assert!(preview.hidden_objects.contains(&chord)||preview.object_transforms.contains_key(&chord),"stale preview, remaining {room}");
        assert!(e.undo());
        assert_eq!(e.document(),&before);
    }
    // Cross the boundary in committed edits, then reverse without undoing.
    // The same constraint objects must become visible again.
    let mut current=initial_radius;
    for room in [9.,-1.,9.]{
        let r=tangent_radius-room;
        e.apply_gesture(select,0,&gesture(handle(current),handle(current)))?;
        assert!(e.selection().contains(&circle));
        e.apply_gesture(select,0,&gesture(handle(current),handle(r)))?;
        assert_eq!(e.document().object(chord).unwrap().geometry_unavailable,room<0.);
        for (i,id) in links.into_iter().enumerate(){
            let point=e.document().object(id).unwrap();
            assert_eq!(point.geometry_unavailable,room<0.);
            assert_eq!(point.intersection.as_ref().unwrap().orientation,orientations[i]);
        }
        current=r;
    }
    Ok(())
}
