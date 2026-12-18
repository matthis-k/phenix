use canvas_core::{Document,Editor,Point,Result,scenario_samples};
use serde_json::{json,Value};

const NORMAL: &str = "phenix.selection.select";
const SQUARE: &str = "phenix.geometry.construct.square";
const PARALLELOGRAM: &str = "phenix.geometry.construct.parallelogram";
const FREE: &str = "phenix.geometry.construct.quadrilateral";
const LINE: &str = "phenix.geometry.construct.line";

fn p(x:f64,y:f64)->Point {Point::new(x,y)}
fn gesture(e:&mut Editor, tool:&str, points:&[Point])->Result<()> {
    e.apply_gesture(tool,0,&scenario_samples("pen",points))?;
    Ok(())
}
fn corners(e:&Editor,id:u64)->[Point;4]{
    let o=e.document().object(id).unwrap();
    let local=serde_json::from_value::<[Point;4]>(o.payload["corners"].clone()).unwrap();
    local.map(|q|o.transform.apply(q))
}
fn select(e:&mut Editor,id:u64)->Result<()> {
    e.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply(NORMAL,0,json!({"context":"properties","object":id.to_string()}))?;
    Ok(())
}
fn new_editor()->Result<Editor>{
    Editor::new(Document::default(),canvas_standard::contributions()?)
}
fn selected(e:&Editor)->u64{*e.selection().first().unwrap()}
fn settings(e:&mut Editor,tool:&str, values:Value)->Result<()>{
    e.apply(tool,0,json!({"settings":values}))?;
    Ok(())
}
fn near(a:Point,b:Point){assert!((a-b).hypot()<1e-8,"{a:?} != {b:?}");}

#[test]
fn square_edge_capture_and_diagonal_handle_keep_four_equal_sides()->Result<()>{
    let mut e=new_editor()?;
    gesture(&mut e,SQUARE,&[p(100.,300.),p(220.,300.)])?;
    let id=selected(&e);
    assert_eq!(corners(&e,id),[p(100.,300.),p(220.,300.),p(220.,180.),p(100.,180.)]);
    select(&mut e,id)?;
    gesture(&mut e,NORMAL,&[p(220.,180.),p(255.,168.)])?;
    let [a,b,c,d]=corners(&e,id);
    near(a,p(100.,300.)); near(c,p(255.,168.));
    let (u,v)=(b-a,c-b);
    assert!((u.hypot()-v.hypot()).abs()<1e-8);
    assert!((u.x*v.x+u.y*v.y).abs()<1e-8);
    near(d,a+(c-b));
    // The same constraint applies to exact numeric changes.
    e.apply(NORMAL,0,json!({"context":"set-property","change":{"key":"c-x","value":282.}}))?;
    let [a,b,c,d]=corners(&e,id);
    near(a,p(100.,300.)); near(c,p(282.,168.));
    near(d,a+(c-b));
    Ok(())
}

#[test]
fn parallelogram_base_drag_and_corner_tap_infer_the_fourth_vertex()->Result<()>{
    let mut e=new_editor()?;
    let [a,b,c,d]=[p(100.,300.),p(275.,300.),p(315.,195.),p(140.,195.)];
    gesture(&mut e,PARALLELOGRAM,&[a,b])?;
    assert!(e.document().objects().is_empty(),"base drag should be pending");
    let pending=e.interaction_status(PARALLELOGRAM)?.unwrap();
    assert!(pending.pending&&pending.hint.contains("Tap corner C"));
    let draft=e.preview(PARALLELOGRAM,&scenario_samples("pen",&[c]))?;
    assert!(!draft.paths.is_empty(),"show the proposed boundary before release");
    gesture(&mut e,PARALLELOGRAM,&[c])?;
    let id=selected(&e);
    assert_eq!(corners(&e,id),[a,b,c,d]);
    select(&mut e,id)?;
    let next=p(350.,205.);
    gesture(&mut e,NORMAL,&[c,next])?;
    let [p,q,r,s]=corners(&e,id);
    near(p,a); near(q,b); near(r,next); near(s,a+(next-b));
    Ok(())
}

#[test]
fn borrowed_segment_moves_a_parallelogram_without_losing_its_offset()->Result<()>{
    let mut e=new_editor()?;
    settings(&mut e,LINE,json!({"snap_property":"off"}))?;
    let [a,b,c]=[p(120.,300.),p(320.,300.),p(370.,208.)];
    gesture(&mut e,LINE,&[a,b])?;
    let line=selected(&e);
    gesture(&mut e,PARALLELOGRAM,&[p(215.,300.)])?;
    let pending=e.interaction_status(PARALLELOGRAM)?.unwrap();
    assert!(pending.pending&&pending.hint.contains("Tap corner C"));
    gesture(&mut e,PARALLELOGRAM,&[c])?;
    let quad=selected(&e);
    let linked=e.document().object(quad).unwrap();
    assert_eq!(linked.geometry_bindings.len(),2,"borrowed baseline keeps two attachments");
    select(&mut e,line)?;
    let tip=p(330.,340.);
    gesture(&mut e,NORMAL,&[b,tip])?;
    let turn=(tip.y-a.y).atan2(tip.x-a.x);
    let (sn,cs)=turn.sin_cos();
    let v=c-b;
    let offset=(cs*v.x-sn*v.y,sn*v.x+cs*v.y);
    let [pa,pb,pc,pd]=corners(&e,quad);
    near(pa,a);near(pb,tip);near(pc,tip+offset);near(pd,a+offset);
    Ok(())
}

#[test]
fn free_four_sided_is_four_taps_and_one_corner_drags_independently()->Result<()>{
    let mut e=new_editor()?;
    let [a,b,c,d] = [p(95.,190.),p(230.,160.),p(272.,302.),p(116.,280.)];
    for at in [a,b,c,d]{gesture(&mut e,FREE,&[at])?;}
    let id=selected(&e);
    assert_eq!(corners(&e,id),[a,b,c,d]);
    select(&mut e,id)?;
    gesture(&mut e,NORMAL,&[b,p(249.,177.)])?;
    assert_eq!(corners(&e,id),[a,p(249.,177.),c,d]);
    e.apply(NORMAL,0,json!({"context":"break-boundary","object":id.to_string()}))?;
    assert!(e.document().objects().iter().all(|o|o.type_id!="phenix.geometry.guide.quadrilateral"));
    assert_eq!(e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").count(),4);
    assert_eq!(e.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.point").count(),4);
    Ok(())
}
