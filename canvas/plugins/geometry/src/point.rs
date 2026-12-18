//! Zero-dimensional semantic construction feature.
use canvas_core::{CanvasControl,Capture,Color,Construction,GeometryProvider,ObjectDraft,ObjectType,PathCommand,PayloadEditing,Point,Primitive,Result,Stroke};
use serde_json::Value;
use std::collections::BTreeMap;
pub const POINT_TOOL:&str="phenix.geometry.construct.point";
struct PointType;
fn decode(s:u32,v:&Value)->Result<Point>{
    if s!=1{return Err("unsupported point schema".into());}
    let p:Point=serde_json::from_value(v.clone())?;
    if !p.x.is_finite()||!p.y.is_finite(){return Err("invalid point".into());}
    Ok(p)
}
impl ObjectType for PointType{
    fn id(&self)->&'static str{"phenix.geometry.point"}
    fn validate(&self,s:u32,v:&Value)->Result<()>{decode(s,v).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let p=decode(s,v)?;let r=3.;
        out.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(p.x-r,p.y)),PathCommand::Line(Point::new(p.x+r,p.y)),PathCommand::Move(Point::new(p.x,p.y-r)),PathCommand::Line(Point::new(p.x,p.y+r))],fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.,opacity:1.})});Ok(())
    }
}
impl GeometryProvider for PointType{
    fn snap_bounds(&self,s:u32,v:&Value)->Result<Option<[f64;4]>>{let p=decode(s,v)?;Ok(Some([p.x,p.y,p.x,p.y]))}
    fn anchors(&self,s:u32,v:&Value)->Result<Vec<Point>>{Ok(vec![decode(s,v)?])}
    fn curves(&self,_:u32,_:&Value)->Result<Vec<Box<dyn canvas_core::Curve>>>{Ok(vec![])}
    fn anchor_names(&self)->&[&str]{&["point"]}
    fn independent_point_handle(&self)->Option<&str>{Some("point")}
    fn create_independent_point(&self,position:Point)->Result<Option<(u32,Value)>>{
        Ok(Some((1,serde_json::to_value(position)?)))
    }
}
impl PayloadEditing for PointType{
    fn properties(&self,s:&canvas_core::PropertySubject<'_>)->Result<Vec<canvas_core::GeometryProperty>>{
        let o=s.object;let p=o.transform.apply(decode(o.schema,&o.payload)?);
        let scale=s.format.document_units_per_unit;let free=s.can_move("point");
        Ok(vec![canvas_core::GeometryProperty::number("x","X",p.x/scale,s.format.unit,free),
            canvas_core::GeometryProperty::number("y","Y",p.y/scale,s.format.unit,free)])
    }
    fn edit_property(&self,s:&canvas_core::PropertySubject<'_>,change:&canvas_core::PropertyChange)->Result<Value>{
        let o=s.object;let mut p=o.transform.apply(decode(o.schema,&o.payload)?);
        match change.key.as_str(){
            "x"=>p.x=change.value*s.format.document_units_per_unit,
            "y"=>p.y=change.value*s.format.document_units_per_unit,
            _=>return Err("unknown point property".into()),
        }
        self.edit(o.schema,&o.payload,"point",o.transform.inverse().ok_or("invalid point transform")?.apply(p))
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{Ok(vec![CanvasControl::handle("point",decode(s,v)?)])}
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        decode(s,v)?;
        if key!="point"||!p.x.is_finite()||!p.y.is_finite(){return Err("invalid point edit".into());}
        Ok(serde_json::to_value(p)?)
    }
    fn apply_geometry_points(&self,s:u32,v:&Value,points:&BTreeMap<String,Point>)->Result<Option<Value>>{
        if points.len()!=1{return Err("expected one point attachment".into());}
        Ok(Some(self.edit(s,v,"point",*points.get("point").ok_or("unknown point attachment")?)?))
    }
}
impl Construction for PointType{
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn scenario_position_only(&self)->bool{true}
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{POINT_TOOL}
    fn label(&self)->&'static str{"Point"}
    fn icon(&self)->Option<&'static str>{Some("M 12 4.5 V 19.5 M 4.5 12 H 19.5")}
    fn capture_flow(&self,_:&Value)->canvas_core::CaptureFlow{
        canvas_core::CaptureFlow::new(&[Capture::Point]).bind(&[(0,"point")])
    }
    fn capture_hint(&self,_:usize,_:&Value)->Option<&'static str>{Some("Tap to place a point · the outline marks a snap target")}
    fn scenario_points(&self,_:&Value)->Option<Vec<Point>>{Some(vec![Point::new(60.,60.)])}
    fn build(&self,p:&[Point],_:&Value)->Result<ObjectDraft>{Ok(ObjectDraft::local(serde_json::to_value(p[0])?))}
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    canvas_core::register_reference(r,||PointType,"phenix.geometry.guide.point",POINT_TOOL,"Point")
}
