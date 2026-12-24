use canvas_core::{Document,Editor,Point,Result,scenario_samples};
use serde_json::json;

const FREE:&str="phenix.geometry.construct.polygon";
const REGULAR:&str="phenix.geometry.construct.regular-polygon";
const EQUAL:&str="phenix.geometry.construct.equiangular-polygon";
const NORMAL:&str="phenix.selection.select";
fn p(x:f64,y:f64)->Point{Point::new(x,y)}
fn editor()->Result<Editor>{
    Editor::new(Document::default(),canvas_standard::contributions()?)
}
fn put(e:&mut Editor,tool:&str,points:&[Point])->Result<bool>{
    e.apply_gesture(tool,0,&scenario_samples("pen",points))
}
fn corners(e:&Editor,id:u64)->Vec<Point>{
    let o=e.document().object(id).unwrap();
    let local:Vec<Point>=serde_json::from_value(o.payload["corners"].clone()).unwrap();
    local.into_iter().map(|p|o.transform.apply(p)).collect()
}
fn configured(e:&mut Editor,tool:&str,n:usize)->Result<()>{
    e.apply(tool,0,json!({"settings":{"polygon_sides":n,"geometry_snap_distance":0.}}))?;
    Ok(())
}
fn select(e:&mut Editor,id:u64)->Result<()>{
    e.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply(NORMAL,0,json!({"context":"properties","object":id.to_string()}))?;
    Ok(())
}
fn shape(e:&Editor)->u64{*e.selection().first().unwrap()}
fn lengths(p:&[Point])->Vec<f64>{
    (0..p.len()).map(|i|(p[(i+1)%p.len()]-p[i]).hypot()).collect()
}
fn even_turns(p:&[Point]){
    let n=p.len();
    let want=(std::f64::consts::TAU/n as f64).cos();
    for i in 0..n{
        let a=p[(i+1)%n]-p[i];
        let b=p[(i+2)%n]-p[(i+1)%n];
        assert!(((a/a.hypot()).dot(b/b.hypot())-want).abs()<1e-8);
    }
}
fn near(a:Point,b:Point){assert!((a-b).hypot()<1e-5,"expected {b:?}, got {a:?}");}

#[test]
fn free_starts_at_four_and_uses_exactly_n_corner_taps()->Result<()>{
    let mut e=editor()?;
    assert_eq!(e.parameter_panel(FREE)?.unwrap().values["polygon_sides"].as_f64(),Some(4.));
    assert_eq!(e.parameter_panel(REGULAR)?.unwrap().values["polygon_sides"].as_f64(),Some(4.));
    configured(&mut e,FREE,5)?;
    let v=[p(110.,140.),p(220.,120.),p(260.,200.),p(195.,176.),p(135.,245.)];
    for (i,&at) in v.iter().enumerate(){
        assert_eq!(put(&mut e,FREE,&[at])?,i==4);
        assert_eq!(e.interaction_status(FREE)?.unwrap().pending,i<4);
    }
    let id=shape(&e);
    assert_eq!(corners(&e,id),v);
    e.apply(FREE,0,json!({"settings":{"polygon_sides":3}}))?;
    assert_eq!(corners(&e,id),v,"changing the next placement must not resize existing polygons");
    select(&mut e,id)?;
    let c=p(267.,204.);
    assert!(put(&mut e,NORMAL,&[v[2],c])?);
    assert_eq!(corners(&e,id),[v[0],v[1],c,v[3],v[4]]);
    let hit=e.read(NORMAL).nearest_selectable_reference(p(165.,210.5),10.)?;
    // The full object still offers constituent analytic line segments.
    assert!(hit.is_some());
    e.apply(NORMAL,0,json!({"context":"break-boundary","object":id.to_string()}))?;
    assert_eq!(e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").count(),5);
    Ok(())
}

#[test]
fn regular_hexagon_stays_regular_with_opposite_corner_fixed()->Result<()>{
    let mut e=editor()?;
    e.apply(REGULAR,0,json!({"settings":{"polygon_sides":6.0,"geometry_snap_distance":0.}}))?;
    assert!(put(&mut e,REGULAR,&[p(180.,370.),p(300.,370.)])?);
    let id=shape(&e);
    let original=corners(&e,id);
    assert_eq!(original.len(),6);
    select(&mut e,id)?;
    let moved=p(145.,382.);
    assert!(put(&mut e,NORMAL,&[original[0],moved])?);
    let result=corners(&e,id);
    near(result[0],moved);near(result[3],original[3]);
    even_turns(&result);
    let edges=lengths(&result);
    assert!(edges.iter().all(|length|(*length-edges[0]).abs()<1e-6));
    Ok(())
}

#[test]
fn equal_angle_hexagon_allows_unequal_sides_and_keeps_angles_on_edit()->Result<()>{
    let mut e=editor()?;
    configured(&mut e,EQUAL,6)?;
    assert!(!put(&mut e,EQUAL,&[p(180.,360.),p(300.,360.)])?);
    assert!(e.interaction_status(EQUAL)?.unwrap().pending);
    assert!(put(&mut e,EQUAL,&[p(240.,128.)])?);
    let id=shape(&e);
    let old=corners(&e,id);
    assert_eq!(old.len(),6);
    near(old[0],p(180.,360.));
    near(old[1],p(300.,360.));
    assert!(lengths(&old).iter().any(|length|(*length-120.).abs()>10.));
    even_turns(&old);
    select(&mut e,id)?;
    let moved=old[3]+canvas_core::kurbo::Vec2::new(8.,7.);
    assert!(put(&mut e,NORMAL,&[old[3],moved])?);
    let updated=corners(&e,id);
    near(updated[3],moved);
    near(updated[0],old[0]);
    even_turns(&updated);
    Ok(())
}
