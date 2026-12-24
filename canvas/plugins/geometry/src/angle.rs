//! An angle is two rays sharing one vertex. Its three control points are
//! independently attachable; the measurement is derived, never stored.
use canvas_core::{AffineCurve,CanvasControl,Capture,Color,Construction,Curve,CurveDomain,GeometryProvider,ObjectDraft,ObjectType,PathCommand,PayloadEditing,Point,Presentation,PresentationSubject,Primitive,Quantity,Result,Stroke};
use serde::{Serialize,Deserialize};
use serde_json::Value;
use std::collections::BTreeMap;
pub const ANGLE_TOOL:&str="phenix.geometry.construct.angle";
#[derive(Clone,Copy,Serialize,Deserialize)]
struct Angle{
    vertex:Point,first:Point,second:Point,
    #[serde(default,skip_serializing_if="std::ops::Not::not")]
    follow_baseline:bool,
}
struct AngleType;
fn decode(s:u32,v:&Value)->Result<Angle>{
    if s!=1{return Err("unsupported angle schema".into());}
    let a:Angle=serde_json::from_value(v.clone())?;
    if ![a.vertex,a.first,a.second].iter().all(|p|p.x.is_finite()&&p.y.is_finite())||a.vertex==a.first||a.vertex==a.second{return Err("invalid angle".into());}
    Ok(a)
}
impl Angle{
    fn set(&mut self,key:&str,p:Point)->Result<()>{
        match key{"vertex"=>self.vertex=p,"first"=>self.first=p,"second"=>self.second=p,_=>return Err("unknown angle handle".into())}Ok(())
    }
    fn arms(&self)->[AffineCurve;2]{
        [self.first,self.second].map(|direction_point|AffineCurve{origin:self.vertex,direction_point,domain:CurveDomain::RAY})
    }
}
impl ObjectType for AngleType{
    fn id(&self)->&'static str{"phenix.geometry.angle"}
    fn validate(&self,s:u32,v:&Value)->Result<()>{decode(s,v).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let a=decode(s,v)?;
        out.push(Primitive::Path{commands:vec![PathCommand::Move(a.first),PathCommand::Line(a.vertex),PathCommand::Line(a.second)],fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.,opacity:1.})});Ok(())
    }
    fn present(&self,s:PresentationSubject<'_>,out:&mut Presentation)->Result<()>{
        let a=decode(s.schema,s.payload)?;
        let v=s.transform.apply(a.vertex);let f=s.transform.apply(a.first);let b=s.transform.apply(a.second);
        let x=Point::new(f.x-v.x,f.y-v.y);let y=Point::new(b.x-v.x,b.y-v.y);
        let l=x.x.hypot(x.y);let m=y.x.hypot(y.y);
        if !l.is_finite()||!m.is_finite()||l<=0.||m<=0.{return Ok(());}
        let u=Point::new(x.x/l,x.y/l);let w=Point::new(y.x/m,y.y/m);
        let sweep=(u.x*w.y-u.y*w.x).atan2(u.x*w.x+u.y*w.y);
        let start=u.y.atan2(u.x);
        let radius=l.min(m)*0.35;
        let at=|t:f64,r:f64|Point::new(v.x+r*(start+sweep*t).cos(),v.y+r*(start+sweep*t).sin());
        out.measurement_origin=Some(v);
        out.measure(Quantity::Angle(sweep.abs()),"",at(0.5,radius),Point::new((start+sweep*0.5).cos(),(start+sweep*0.5).sin()),14.);
        let n=(sweep.abs()*16.).ceil().clamp(2.,128.) as usize;
        let mut commands=vec![PathCommand::Move(at(0.,radius))];
        for i in 1..=n{commands.push(PathCommand::Line(at(i as f64/n as f64,radius)));}
        out.guides.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.,opacity:0.7})});Ok(())
    }
}
impl GeometryProvider for AngleType{
    fn anchors(&self,s:u32,v:&Value)->Result<Vec<Point>>{let a=decode(s,v)?;Ok(vec![a.vertex,a.first,a.second])}
    fn curves(&self,s:u32,v:&Value)->Result<Vec<Box<dyn Curve>>>{Ok(decode(s,v)?.arms().into_iter().map(|c|Box::new(c) as Box<dyn Curve>).collect())}
    fn anchor_names(&self)->&[&str]{&["vertex","first","second"]}
    fn curve_names(&self)->&[&str]{&["first-arm","second-arm"]}
}
impl PayloadEditing for AngleType{
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{let a=decode(s,v)?;Ok(vec![CanvasControl::handle("vertex",a.vertex),CanvasControl::handle("first",a.first),CanvasControl::handle("second",a.second)])}
    fn guide_lines(&self,s:u32,v:&Value)->Result<Vec<(Point,Point)>>{let a=decode(s,v)?;Ok(vec![(a.vertex,a.first),(a.vertex,a.second)])}
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{let mut a=decode(s,v)?;a.set(key,p)?;let result=serde_json::to_value(a)?;decode(s,&result)?;Ok(result)}
    fn apply_geometry_points(&self,s:u32,v:&Value,points:&BTreeMap<String,Point>)->Result<Option<Value>>{
        let mut a=decode(s,v)?;
        let old=a;
        for (key,&p) in points{a.set(key,p)?;}
        if a.follow_baseline&&points.contains_key("vertex")&&points.contains_key("first")
            &&!points.contains_key("second")&&(a.vertex!=old.vertex||a.first!=old.first){
            let previous=old.first-old.vertex;
            let current=a.first-a.vertex;
            if current.hypot()>1e-12{
                let turn=current.y.atan2(current.x)-previous.y.atan2(previous.x);
                let free=old.second-old.vertex;
                let (sin,cos)=turn.sin_cos();
                a.second=Point::new(a.vertex.x+cos*free.x-sin*free.y,a.vertex.y+sin*free.x+cos*free.y);
            }
        }
        let result=serde_json::to_value(a)?;decode(s,&result)?;Ok(Some(result))
    }
}
impl Construction for AngleType{
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn scenario_position_only(&self)->bool{true}
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{ANGLE_TOOL}
    fn label(&self)->&'static str{"Angle"}
    fn icon(&self)->Option<&'static str>{Some("M 20.5 19.5 H 4 L 16 4.5 M 10.5 19.5 A 6.5 6.5 0 0 0 8.2 14.5")}
    fn capture_parameters(&self)->Vec<canvas_core::Parameter>{
        canvas_core::property_snap_parameters(vec![canvas_core::SnapProperty::angle(),canvas_core::SnapProperty::length()],"angle")
    }
    fn capture_mapping(&self,index:usize,p:&[Point],s:&Value,format:canvas_core::MeasurementFormat)->Option<canvas_core::CaptureSnap>{
        let origin=*p.first()?;
        let reference=if index==2{let arm=*p.get(1)?;(arm.y-origin.y).atan2(arm.x-origin.x).to_degrees()}else{0.};
        if index==1||index==2{canvas_core::endpoint_mapping(origin,reference,s,format)}else{None}
    }
    fn capture_flow(&self,_:&Value)->canvas_core::CaptureFlow{
        canvas_core::CaptureFlow::new(&[Capture::Endpoints,Capture::Point])
            .bind(&[(0,"vertex"),(1,"first"),(2,"second")])
            .crossing_point("phenix.geometry.guide.point")
            .reuse_baseline(canvas_core::BaselineInput::direction("Guide sets first arm · choose the second"))
    }
    fn capture_hint(&self,step:usize,_:&Value)->Option<&'static str>{Some(if step==0{"Tap a guide or drag the first arm"}else{"Choose second arm"})}
    fn scenario_points(&self,_:&Value)->Option<Vec<Point>>{Some(vec![Point::new(40.,100.),Point::new(120.,100.),Point::new(80.,60.)])}
    fn finish_attached_baseline(&self,shape:&mut ObjectDraft)->Result<()>{
        shape.payload["follow_baseline"]=Value::Bool(true);
        Ok(())
    }
    fn build(&self,p:&[Point],_:&Value)->Result<ObjectDraft>{
        if p.len()!=3{return Err("angle needs three points".into());}
        let v=serde_json::to_value(Angle{vertex:p[0],first:p[1],second:p[2],follow_baseline:false})?;decode(1,&v)?;Ok(ObjectDraft::local(v))
    }
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    canvas_core::register_reference(r,||AngleType,"phenix.geometry.guide.angle",ANGLE_TOOL,"Angle")
}
