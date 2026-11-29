use canvas_core::{Color,Curve,GeometryProvider,Capture,Construction,ConstructionTool,ObjectDraft,PayloadEditing,CanvasControl,ObjectContribution,ObjectType,PathCommand,Point, Primitive,Result,Stroke,ToolContribution,Workspace};
use serde::{Deserialize,Serialize};
use serde_json::Value;
pub const TYPE:&str="phenix.paths.cubic";
pub const TOOL:&str="phenix.paths.cubic-tool";
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Cubic { pub points:[Point;4] }
fn decode(schema:u32,payload:&Value)->Result<Cubic> {
    if schema!=1 { return Err("unsupported cubic schema".into()); }
    let curve:Cubic=serde_json::from_value(payload.clone())?;
    if !curve.points.iter().all(|p|p.x.is_finite() && p.y.is_finite()) { return Err("invalid cubic".into()); }
    Ok(curve)
}
impl Curve for Cubic {
    fn point_at(&self,t:f64)->Point {
        let [a,b,c,d]=self.points; let u=1.-t;
        Point::new(u*u*u*a.x+3.*u*u*t*b.x+3.*u*t*t*c.x+t*t*t*d.x,u*u*u*a.y+3.*u*u*t*b.y+3.*u*t*t*c.y+t*t*t*d.y)
    }
}
pub struct CubicType;
impl ObjectType for CubicType {
    fn present(&self,s:canvas_core::PresentationSubject<'_>,out:&mut canvas_core::Presentation)->Result<()>{
        let c=decode(s.schema,s.payload)?;let [a,b,d,e]=c.points.map(|p|s.transform.apply(p));
        out.distance(a,b,"",Point::new(b.y-a.y,a.x-b.x));out.distance(e,d,"",Point::new(e.y-d.y,d.x-e.x));
        let at=|t|s.transform.apply(c.point_at(t));let mut len=0.;let mut prev=at(0.);for i in 1..=128{let p=at(i as f64/128.);len+=(p.x-prev.x).hypot(p.y-prev.y);prev=p;}
        let mid=at(0.5);out.measurement_origin=Some(mid);let before=at(0.49);let after=at(0.51);out.measure(canvas_core::Quantity::Length(len),"L ",mid,Point::new(after.y-before.y,before.x-after.x),14.);Ok(())
    }
    fn id(&self)-> &'static str { TYPE }
    fn validate(&self,schema:u32,payload:&Value)->Result<()> { decode(schema,payload).map(|_|()) }
    fn geometry(&self)->Option<&dyn GeometryProvider> { Some(self) }
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,schema:u32,payload:&Value,out:&mut Vec<Primitive>)->Result<()> {
        let [a,b,c,d]=decode(schema,payload)?.points;
        out.push(Primitive::Path { commands:vec![PathCommand::Move(a),PathCommand::Cubic(b,c,d)],fill:None,stroke:Some(Stroke {color:Color(100,72,160),width:2., opacity: 1. }) });
        Ok(())
    }
}
impl GeometryProvider for CubicType {
    fn anchor_names(&self)->&[&str]{&["start","end","midpoint"]}
    fn curve_names(&self)->&[&str]{&["curve"]}
    fn snap_bounds(&self,s:u32,p:&Value)->Result<Option<[f64;4]>>{
        let c=decode(s,p)?;Ok(Some(c.points.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)])))
    }
    fn anchors(&self,schema:u32,payload:&Value)->Result<Vec<Point>> {
        let curve=decode(schema,payload)?;
        Ok(vec![curve.points[0],curve.points[3],curve.point_at(0.5)])
    }
    fn curves(&self,schema:u32,payload:&Value)->Result<Vec<Box<dyn Curve>>> { Ok(vec![Box::new(decode(schema,payload)?)]) }
}
impl Construction for CubicType{
    fn attachment_handles(&self,_:&Value)->Vec<(usize,&'static str)>{vec![(0,"start"),(2,"end")]}
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Bézier"}
    fn icon(&self)->Option<&'static str>{Some("M 3 20 C 5 3 17 3 21 17 M 3 20 L 5 3 M 17 3 L 21 17 M 3 20 L 3 20 M 21 17 L 21 17")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"})}
    fn outline_color(&self)->Option<[u8;3]>{Some([100,72,160])}
    fn captures(&self,_settings:&Value)->&'static [Capture]{&[Capture::Tangent,Capture::Tangent]}
    fn scenario_points(&self,_:&Value)->Option<Vec<Point>>{Some(vec![Point::new(25.,40.),Point::new(50.,15.),Point::new(125.,75.),Point::new(155.,100.)])}
    fn capture_hint(&self,step:usize,_settings:&Value)->Option<&'static str>{Some(if step==0{"Drag start anchor and tangent"}else{"Drag end anchor toward curve"})}
    fn build(&self,p:&[Point],_settings:&Value)->Result<ObjectDraft>{
        Ok(ObjectDraft::local(serde_json::to_value(Cubic{points:[p[0],p[1],p[3],p[2]]})?))
    }
}
impl PayloadEditing for CubicType{
    fn apply_geometry_points(&self,s:u32,v:&Value,points:&std::collections::BTreeMap<String,Point>)->Result<Option<Value>>{
        let mut c=decode(s,v)?;
        for (name,&p) in points{
            let (i,j)=match name.as_str(){"start"=>(0,1),"end"=>(3,2),_=>return Err("unknown Bézier attachment".into())};
            c.points[j].x+=p.x-c.points[i].x;c.points[j].y+=p.y-c.points[i].y;c.points[i]=p;
        }
        Ok(Some(serde_json::to_value(c)?))
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let c=decode(s,v)?;
        Ok(["start","outgoing","incoming","end"].into_iter().zip(c.points).map(|(key,p)|CanvasControl::handle(key,p)).collect())
    }
    fn guide_lines(&self,s:u32,v:&Value)->Result<Vec<(Point,Point)>>{
        let [a,b,c,d]=decode(s,v)?.points;Ok(vec![(a,b),(d,c)])
    }
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        let mut c=decode(s,v)?;
        let i=["start","outgoing","incoming","end"].iter().position(|k|*k==key).ok_or("unknown Bézier handle")?;
        if i==0||i==3{
            let j=if i==0{1}else{2};
            c.points[j].x+=p.x-c.points[i].x;c.points[j].y+=p.y-c.points[i].y;
        }
        c.points[i]=p;Ok(serde_json::to_value(c)?)
    }
}
pub struct PathsPlugin;
impl phenix_plugin::PluginInstance for PathsPlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure> {
        r.add(ObjectContribution(Box::new(CubicType)))?;
        r.add(ToolContribution(Box::new(ConstructionTool(CubicType))))?;
        canvas_core::register_reference(r,||CubicType,"phenix.paths.guide.cubic","phenix.paths.construct.cubic","Construct Bézier")?;
        r.add(Workspace::new("phenix.paths.vector","Vector",&[TOOL]))
    }
}
