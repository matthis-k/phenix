use canvas_core::notebook::Notebook;
use canvas_core::{Document,Editor,Point,PointerSample,Result,Transform};
use serde_json::json;

const LINE:&str="phenix.geometry.construct.line";
const ART_LINE:&str="phenix.geometry.line-tool";
const NORMAL:&str="phenix.selection.select";
fn gesture(a:(f64,f64),b:(f64,f64))->[PointerSample;2]{
    [a,b].map(|(x,y)|PointerSample::new(Point::new(x,y),0.5))
}
fn tap(e:&mut Editor, tool:&str, p:(f64,f64))->Result<bool>{e.apply_gesture(tool,0,&gesture(p,p))}
fn ends(e:&Editor,id:u64)->[Point;2]{
    let o=e.document().object(id).unwrap();
    ["start","end"].map(|k|o.transform.apply(serde_json::from_value(o.payload[k].clone()).unwrap()))
}
fn close(a:Point,b:Point){assert!((a-b).hypot()<1e-5,"expected {b:?}, got {a:?}");}

#[test]
fn tangent_and_normal_at_circle_follow_resize_live_and_survive_save()->Result<()>{
    let center=Point::new(300.,300.);
    let mut doc=Document::default();
    let circle=doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":center,"radius":100.,"definition":{"method":"radius","point":Point::new(400.,300.)}}))?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    // One drag on the top of the circle, followed by two taps on its left.
    e.apply(LINE,0,json!({"settings":{"line_method":"on_guide","curve_angle":0.}}))?;
    assert!(e.apply_gesture(LINE,0,&gesture((300.,200.),(420.,207.)))?);
    let tangent=e.document().objects().last().unwrap().id;
    let [a,b]=ends(&e,tangent);
    close(a,Point::new(300.,200.));close(b,Point::new(420.,200.));
    e.apply(LINE,0,json!({"construction":{"kind":"accept"}}))?;
    e.apply(LINE,0,json!({"settings":{"line_method":"on_guide","curve_angle":90.}}))?;
    tap(&mut e,LINE,(200.,300.))?;
    assert_eq!(e.document().objects().len(),2);
    assert!(tap(&mut e,LINE,(115.,317.))?);
    let normal=e.document().objects().last().unwrap().id;
    let [a,b]=ends(&e,normal);
    close(a,Point::new(200.,300.));close(b,Point::new(115.,300.));
    for id in [tangent,normal]{assert_eq!(e.document().object(id).unwrap().geometry_bindings["start"].object_id,circle);}

    e.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    tap(&mut e,NORMAL,(400.,300.))?;
    assert!(e.selection().contains(&circle));
    let before=e.document().clone();
    let resize=gesture((400.,300.),(440.,300.));
    let preview=e.preview(NORMAL,&resize)?;
    for id in [tangent,normal]{assert!(preview.hidden_objects.contains(&id)||preview.object_transforms.contains_key(&id));}
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(NORMAL,0,&resize)?);
    let [a,b]=ends(&e,tangent);close(a,Point::new(300.,160.));close(b,Point::new(420.,160.));
    let [a,b]=ends(&e,normal);close(a,Point::new(160.,300.));close(b,Point::new(75.,300.));
    let resized=e.document().clone();
    assert!(e.undo());
    assert_eq!(e.document(),&before);
    assert!(e.redo());
    assert_eq!(e.document(),&resized);
    let path=std::env::temp_dir().join(format!("canvas-curve-direction-{}.sqlite",std::process::id()));
    Notebook::create_with_document(&path,Default::default(),e.document())?;
    let loaded=Notebook::open(&path)?.active_page()?.document;
    std::fs::remove_file(path)?;
    assert_eq!(loaded,*e.document());
    Ok(())
}

#[test]
fn corner_requires_a_side_and_normal_is_orthogonal_in_document_space()->Result<()>{
    let mut doc=Document::default();
    let rect=doc.insert(0,"phenix.geometry.guide.rectangle",1,json!({"start":{"x":200.,"y":200.},"end":{"x":380.,"y":360.}}))?;
    let curve=doc.insert(0,"phenix.geometry.guide.cubic",1,json!({"points":[
        {"x":0.,"y":0.},{"x":30.,"y":120.},{"x":90.,"y":-80.},{"x":120.,"y":0.}
    ]}))?;
    let transform=Transform([1.5,0.2,0.6,0.9,520.,270.]);
    doc.set_transform(curve,transform)?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    e.apply(LINE,0,json!({"settings":{"line_method":"on_guide","curve_angle":0.}}))?;
    assert!(!e.apply_gesture(LINE,0,&gesture((200.,200.),(330.,200.)))?);
    assert_eq!(e.document().objects().len(),2);
    assert!(e.apply_gesture(LINE,0,&gesture((225.,200.),(330.,197.)))?);
    let line=e.document().objects().last().unwrap();
    assert_eq!(line.geometry_bindings["start"].object_id,rect);
    assert_eq!(&line.geometry_bindings["start"].feature.feature,"edge-start-x");

    // Same construction adapter supports an inked line with opt-in attachment.
    e.apply(ART_LINE,0,json!({"settings":{"line_method":"on_guide","curve_angle":90.,"lock_snaps":true}}))?;
    let at=transform.apply(Point::new(60.,15.));
    let slope=transform.apply(Point::new(135.,-150.))-transform.apply(Point::ZERO);
    let normal=canvas_core::kurbo::Vec2::new(-slope.y,slope.x)/slope.hypot();
    let end=at+normal*90.;
    assert!(e.apply_gesture(ART_LINE,0,&gesture((at.x,at.y),(end.x,end.y)))?);
    let art=e.document().objects().last().unwrap();
    let guide=e.document().object(art.path_source.unwrap()).unwrap();
    assert_eq!(guide.geometry_bindings["start"].object_id,curve);
    let [a,b]=ends(&e,art.id);
    close(a,at); close(b,end);
    Ok(())
}

#[test]
fn placement_only_is_independent_and_free_mode_does_not_require_a_curve()->Result<()>{
    let mut doc=Document::default();
    doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":{"x":300.,"y":300.},"radius":100.}))?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    e.apply(LINE,0,json!({"settings":{"line_method":"on_guide","curve_angle":90.}}))?;
    tap(&mut e,LINE,(400.,300.))?;
    // Changing Stay attached while a contact is staged must not discard it.
    e.apply(LINE,0,json!({"settings":{"lock_snaps":false}}))?;
    assert!(tap(&mut e,LINE,(500.,310.))?);
    let line=e.document().objects().last().unwrap();
    assert!(line.geometry_bindings.is_empty());
    assert!(line.construction.as_ref().unwrap().get("attached_direction").is_none());
    let [a,b]=ends(&e,line.id);
    close(a,Point::new(400.,300.));close(b,Point::new(500.,300.));
    e.apply(LINE,0,json!({"construction":{"kind":"accept"}}))?;
    e.apply(LINE,0,json!({"settings":{"line_method":"free","snap_property":"off"}}))?;
    assert!(e.apply_gesture(LINE,0,&gesture((510.,410.),(610.,460.)))?);
    let [a,b]=ends(&e,e.document().objects().last().unwrap().id);
    close(a,Point::new(510.,410.)); close(b,Point::new(610.,460.));
    Ok(())
}

#[test]
fn stadium_join_and_ellipse_seam_use_named_perimeters()->Result<()>{
    let mut doc=Document::default();
    let oval=doc.insert(0,"phenix.geometry.guide.oval",1,json!({"start":{"x":200.,"y":200.},"end":{"x":420.,"y":300.}}))?;
    let ellipse=doc.insert(0,"phenix.geometry.guide.ellipse",1,json!({"center":{"x":650.,"y":300.},"axis":{"x":90.,"y":0.},"minor":45.}))?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    e.apply(LINE,0,json!({"settings":{"line_method":"on_guide","curve_angle":0.}}))?;
    for (a,b,expected,id) in [((370.,200.),(320.,208.),Point::new(320.,200.),oval),
                              ((740.,300.),(745.,385.),Point::new(740.,385.),ellipse)]{
        assert!(e.apply_gesture(LINE,0,&gesture(a,b))?);
        let line=e.document().objects().last().unwrap();
        assert_eq!(line.geometry_bindings["start"].object_id,id);
        assert_eq!(&line.geometry_bindings["start"].feature.feature,"perimeter");
        close(ends(&e,line.id)[1],expected);
        e.apply(LINE,0,json!({"construction":{"kind":"accept"}}))?;
    }
    Ok(())
}

#[test]
fn normal_tool_can_slide_contact_adjust_length_and_detach()->Result<()>{
    let mut doc=Document::default();
    doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":{"x":300.,"y":300.},"radius":100.}))?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    e.apply(LINE,0,json!({"settings":{"line_method":"on_guide","curve_angle":0.}}))?;
    e.apply_gesture(LINE,0,&gesture((300.,200.),(400.,200.)))?;
    let line=e.document().objects().last().unwrap().id;
    e.apply(LINE,0,json!({"construction":{"kind":"accept"}}))?;
    e.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    tap(&mut e,NORMAL,(380.,200.))?;
    assert!(e.selection().contains(&line));
    assert!(e.apply_gesture(NORMAL,0,&gesture((400.,200.),(445.,207.)))?);
    let [a,b]=ends(&e,line);
    close(a,Point::new(300.,200.));close(b,Point::new(445.,200.));
    assert!(e.apply_gesture(NORMAL,0,&gesture((300.,200.),(370.71067811865476,229.28932188134524)))?);
    let [a,b]=ends(&e,line);
    close(a,Point::new(370.71067811865476,229.28932188134524));
    assert!(((b-a).hypot()-145.).abs()<1e-5);
    assert!((b-a).dot(a-Point::new(300.,300.)).abs()<1e-5);
    e.apply(LINE,0,json!({"construction":{"kind":"unlock","id":line,"handle":"start"}}))?;
    let detached=e.document().object(line).unwrap();
    assert!(detached.geometry_bindings.is_empty());
    assert!(detached.construction.as_ref().unwrap().get("attached_direction").is_none());
    assert_eq!(ends(&e,line),[a,b]);
    Ok(())
}


#[test]
fn signed_custom_angle_can_change_after_picking_contact()->Result<()>{
    let mut doc=Document::default();
    let circle=doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":{"x":300.,"y":300.},"radius":100.}))?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    e.apply(LINE,0,json!({"settings":{"line_method":"on_guide"}}))?;
    tap(&mut e,LINE,(300.,200.))?;
    e.apply(LINE,0,json!({"settings":{"curve_angle":-30.}}))?;
    let at=Point::new(300.,200.);
    let end=at+canvas_core::kurbo::Vec2::new(-30_f64.to_radians().cos(),0.5)*75.;
    assert!(tap(&mut e,LINE,(end.x,end.y))?);
    let line=e.document().objects().last().unwrap();
    assert_eq!(line.geometry_bindings["start"].object_id,circle);
    assert_eq!(line.construction.as_ref().unwrap()["attached_direction"]["degrees"],-30.);
    let [a,b]=ends(&e,line.id);
    close(a,at); close(b,end);
    Ok(())
}

#[test]
fn one_guide_angle_applies_in_either_drag_direction()->Result<()>{
    let mut doc=Document::default();
    let source=doc.insert(0,"phenix.geometry.guide.rectangle",1,json!({"start":{"x":100.,"y":300.},"end":{"x":1000.,"y":600.}}))?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    for (tool,start,end,expected,degrees) in [
        (LINE,(200.,300.),(285.,306.),(285.,300.),0.),
        (LINE,(400.,300.),(320.,306.),(320.,300.),0.),
        ("phenix.geometry.construct.ray",(600.,300.),(608.,200.),(600.,200.),90.),
        ("phenix.geometry.construct.infinite-line",(810.,300.),(802.,420.),(810.,420.),90.),
    ]{
        e.apply(tool,0,json!({"settings":{"line_method":"on_guide","curve_angle":degrees}}))?;
        let before=e.document().clone();
        let pointer=gesture(start,end);
        let preview=e.preview(tool,&pointer)?;
        assert_eq!(e.document(),&before);
        assert!(preview.paths.iter().any(|p|matches!(p,canvas_core::Primitive::Path{commands,..}
            if matches!(commands.as_slice(),[canvas_core::PathCommand::Move(a),canvas_core::PathCommand::Line(b)]
                if (*a-Point::new(start.0,start.1)).hypot()<1e-5&&(*b-Point::new(expected.0,expected.1)).hypot()<1e-5))));
        assert!(e.apply_gesture(tool,0,&pointer)?);
        let line=e.document().objects().last().unwrap();
        assert_eq!(line.geometry_bindings["start"].object_id,source);
        assert_eq!(line.construction.as_ref().unwrap()["attached_direction"]["degrees"],degrees);
        let [a,b]=ends(&e,line.id);
        close(a,Point::new(start.0,start.1));
        close(b,Point::new(expected.0,expected.1));
        e.apply(tool,0,json!({"construction":{"kind":"accept"}}))?;
    }
    Ok(())
}

#[test]
fn prescribed_angle_does_not_change_with_the_drag_trajectory()->Result<()>{
    let mut doc=Document::default();
    doc.insert(0,"phenix.geometry.guide.rectangle",1,json!({"start":{"x":100.,"y":300.},"end":{"x":1000.,"y":600.}}))?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    e.apply(LINE,0,json!({"settings":{"line_method":"on_guide","curve_angle":30.}}))?;
    let samples=[(300.,300.),(360.,350.),(388.,306.)]
        .map(|(x,y)|PointerSample::new(Point::new(x,y),0.5));
    assert!(e.apply_gesture(LINE,0,&samples)?);
    let obj=e.document().objects().last().unwrap();
    let [a,b]=ends(&e,obj.id);
    assert_eq!(obj.construction.as_ref().unwrap()["attached_direction"]["degrees"],30.);
    assert!(((b-a).y.atan2((b-a).x).to_degrees()-30.).abs()<1e-8);
    Ok(())
}
