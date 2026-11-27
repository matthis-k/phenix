use canvas_core::{Color,Curve,GeometryProvider,GesturePreview,GestureTool,ObjectContribution,ObjectType,PathCommand,Point,PointerSample,Primitive,Result,Stroke,Tool,ToolContext,ToolContribution,ToolRead,Workspace};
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
    fn id(&self)-> &'static str { TYPE }
    fn validate(&self,schema:u32,payload:&Value)->Result<()> { decode(schema,payload).map(|_|()) }
    fn geometry(&self)->Option<&dyn GeometryProvider> { Some(self) }
    fn render(&self,schema:u32,payload:&Value,out:&mut Vec<Primitive>)->Result<()> {
        let [a,b,c,d]=decode(schema,payload)?.points;
        out.push(Primitive::Path { commands:vec![PathCommand::Move(a),PathCommand::Cubic(b,c,d)],fill:None,stroke:Some(Stroke {color:Color(100,72,160),width:2., opacity: 1. }) });
        Ok(())
    }
}
impl GeometryProvider for CubicType {
    fn anchors(&self,schema:u32,payload:&Value)->Result<Vec<Point>> {
        let curve=decode(schema,payload)?;
        Ok(vec![curve.points[0],curve.points[3],curve.point_at(0.5)])
    }
    fn curves(&self,schema:u32,payload:&Value)->Result<Vec<Box<dyn Curve>>> { Ok(vec![Box::new(decode(schema,payload)?)]) }
}
pub struct CubicTool;
impl Tool for CubicTool {
    fn id(&self)-> &'static str { TOOL }
    fn label(&self)-> &'static str { "Bézier" }
    fn gesture(&self)->Option<&dyn GestureTool> { Some(self) }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> {
        decode(1,&input)?; ctx.document.insert(ctx.layer,TYPE,1,input)?; Ok(())
    }
}
impl GestureTool for CubicTool {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value> {
        if samples.len()<2 { return Err("need a gesture".into()); }
        let last=samples.len()-1;
        let world=|index:usize|ctx.view.to_document(samples[index].position);
        let a=ctx.snap(world(0),8./ctx.view.scale)?;
        let d=ctx.snap(world(last),8./ctx.view.scale)?;
        // Experimental sketch-to-control-polygon interaction. Exact controls
        // are also accepted as ordinary command input.
        let (b,c)=if samples.len()>=4 { (world(last/3),world(last*2/3)) }
            else { (Point::new(a.x+(d.x-a.x)/3.,a.y+(d.y-a.y)/3.),Point::new(a.x+2.*(d.x-a.x)/3.,a.y+2.*(d.y-a.y)/3.)) };
        let value=serde_json::to_value(Cubic{points:[a,b,c,d]})?;
        decode(1,&value)?; Ok(value)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview> {
        let mut preview=GesturePreview::new(ctx.view);
        CubicType.render(1,input,&mut preview.paths)?;
        Ok(preview)
    }
}
pub struct PathsPlugin;
impl phenix_plugin::PluginInstance for PathsPlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure> {
        r.add(ObjectContribution(Box::new(CubicType)))?;
        r.add(ToolContribution(Box::new(CubicTool)))?;
        r.add(Workspace::new("phenix.paths.vector","Vector",&[TOOL]))
    }
}
