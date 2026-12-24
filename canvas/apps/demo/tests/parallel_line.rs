use canvas_core::{Document,Editor,Point,PointerSample,Result};
use serde_json::json;

const CONSTRUCT:&str="phenix.geometry.construct.line";
const ART:&str="phenix.geometry.line-tool";
const NORMAL:&str="phenix.selection.select";
fn gesture(a:(f64,f64),b:(f64,f64))->[PointerSample;2]{
    [a,b].map(|(x,y)|PointerSample::new(Point::new(x,y),0.5))
}
fn tap(e:&mut Editor, tool:&str,p:(f64,f64))->Result<bool>{e.apply_gesture(tool,0,&gesture(p,p))}
fn close(a:Point,b:Point){assert!((a-b).hypot()<1e-5,"expected {b:?}, got {a:?}");}
fn ends(e:&Editor,id:u64)->[Point;2]{
    let o=e.document().object(id).unwrap();
    ["start","end"].map(|k|o.transform.apply(serde_json::from_value(o.payload[k].clone()).unwrap()))
}
fn straight(d:&mut Document,kind:&str)->Result<u64>{
    d.insert(0,&format!("phenix.geometry.guide.{kind}"),1,json!({"start":{"x":200.,"y":250.},"end":{"x":420.,"y":250.}}))
}

#[test]
fn segment_ray_and_infinite_line_can_be_borrowed_and_the_target_is_independent()->Result<()>{
    for (source,tool,degrees,endpoint,stored_feature) in [
        ("line",CONSTRUCT,0.,Point::new(720.,390.),"segment"),
        ("ray","phenix.geometry.construct.ray",90.,Point::new(500.,466.),"axis"),
        ("infinite-line","phenix.geometry.construct.infinite-line",0.,Point::new(576.,390.),"axis"),
        ("line",ART,90.,Point::new(500.,610.),"segment"),
    ]{
        let mut d=Document::default();
        let base=straight(&mut d,source)?;
        let mut e=Editor::new(d,canvas_standard::development_contributions()?)?;
        e.apply(tool,0,json!({"settings":{"line_method":"through_point","curve_angle":degrees,"lock_snaps":true}}))?;
        tap(&mut e,tool,(300.,254.))?;
        assert_eq!(e.document().objects().len(),1);
        assert!(tap(&mut e,tool,(500.,390.))?);
        let target=e.document().objects().last().unwrap();
        let definition=e.document().object(target.path_source.unwrap_or(target.id)).unwrap();
        assert_eq!(definition.geometry_bindings["start"].object_id,base);
        assert_eq!(&definition.geometry_bindings["start"].feature.feature,stored_feature);
        assert!(definition.geometry_bindings["start"].weak);
        assert_eq!(definition.construction.as_ref().unwrap()["attached_direction"]["through_point"],true);
        let [a,b]=ends(&e,target.id);close(a,Point::new(500.,390.));close(b,endpoint);
        let count=e.document().objects().len();
        // Guide outputs support a pending edit. Accept before picking a new
        // source. The painted tool retains its existing quick placement flow.
        if tool!=ART{
            assert!(!tap(&mut e,tool,(850.,670.))?);
            assert!(e.selection().is_empty(),"{tool} should accept its selected output");
            assert_eq!(e.document().objects().len(),count);
        }
        tap(&mut e,tool,(350.,250.))?;
        assert!(tap(&mut e,tool,(595.,630.))?);
        assert!(e.document().objects().len()>count);
    }
    Ok(())
}

#[test]
fn attached_parallel_follows_live_rotation_but_its_through_point_is_free()->Result<()>{
    let mut d=Document::default();
    let base=straight(&mut d,"line")?;
    let mut e=Editor::new(d,canvas_standard::development_contributions()?)?;
    e.apply(CONSTRUCT,0,json!({"settings":{"line_method":"through_point","curve_angle":0.}}))?;
    tap(&mut e,CONSTRUCT,(300.,250.))?;
    let placement=gesture((500.,410.),(445.,420.));
    assert!(e.apply_gesture(CONSTRUCT,0,&placement)?);
    let target=e.document().objects().last().unwrap().id;
    let [a,b]=ends(&e,target);
    close(a,Point::new(500.,410.));close(b,Point::new(445.,410.));
    e.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    tap(&mut e,NORMAL,(300.,250.))?;
    assert!(e.selection().contains(&base));
    let before=e.document().clone();
    let turn=gesture((420.,250.),(420.,470.));
    let preview=e.preview(NORMAL,&turn)?;
    assert!(preview.hidden_objects.contains(&target)||preview.reference_overrides.contains(&target));
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(NORMAL,0,&turn)?);
    let [a,b]=ends(&e,target);
    close(a,Point::new(500.,410.));
    assert!(((b-a).hypot()-55.).abs()<1e-6);
    let [start,end]=ends(&e,base);
    assert!((b-a).cross(end-start).abs()<1e-5);
    e.apply(NORMAL,0,json!({"context":"clear"}))?;
    tap(&mut e,NORMAL,(475.,385.))?;
    assert!(e.selection().contains(&target));
    assert!(e.apply_gesture(NORMAL,0,&gesture((500.,410.),(531.,409.)))?);
    let [a,b]=ends(&e,target);
    close(a,Point::new(531.,409.));
    assert!((b-a).cross(end-start).abs()<1e-5);
    assert_eq!(ends(&e,base),[start,end]);
    Ok(())
}

#[test]
fn perpendicular_ignores_curves_and_can_be_position_only()->Result<()>{
    let mut d=Document::default();
    d.insert(0,"phenix.geometry.guide.circle",1,json!({"center":{"x":660.,"y":420.},"radius":80.}))?;
    straight(&mut d,"line")?;
    let mut e=Editor::new(d,canvas_standard::development_contributions()?)?;
    e.apply(CONSTRUCT,0,json!({"settings":{"line_method":"through_point","curve_angle":90.,"lock_snaps":false}}))?;
    assert!(!tap(&mut e,CONSTRUCT,(740.,420.))?);
    assert!(!tap(&mut e,CONSTRUCT,(520.,420.))?);
    assert_eq!(e.document().objects().len(),2);
    tap(&mut e,CONSTRUCT,(300.,250.))?;
    assert!(tap(&mut e,CONSTRUCT,(520.,430.))?);
    let result=e.document().objects().last().unwrap();
    assert!(result.geometry_bindings.is_empty());
    let [a,b]=ends(&e,result.id);
    close(a,Point::new(520.,430.));
    close(b,Point::new(520.,650.));
    Ok(())
}


#[test]
fn offset_placement_uses_the_same_numeric_angle_as_on_guide_placement()->Result<()> {
    let mut doc=Document::default();
    let guide=straight(&mut doc,"line")?;
    let mut e=Editor::new(doc,canvas_standard::development_contributions()?)?;
    e.apply(CONSTRUCT,0,json!({"settings":{"line_method":"through_point"}}))?;
    tap(&mut e,CONSTRUCT,(300.,250.))?;
    e.apply(CONSTRUCT,0,json!({"settings":{"curve_angle":30.}}))?;
    assert!(tap(&mut e,CONSTRUCT,(500.,390.))?);
    let object=e.document().objects().last().unwrap();
    assert_eq!(object.geometry_bindings["start"].object_id,guide);
    assert_eq!(object.construction.as_ref().unwrap()["attached_direction"]["degrees"],30.);
    let [a,b]=ends(&e,object.id);
    close(a,Point::new(500.,390.));
    close(b,Point::new(500.+220.*30_f64.to_radians().cos(),500.));
    Ok(())
}
