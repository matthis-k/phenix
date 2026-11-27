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
    fn has_menu(&self)->bool { true }
    fn menu(&self,_ctx:&ToolRead<'_>)->Result<Option<canvas_core::ToolMenu>> {
        Ok(Some(canvas_core::ToolMenu{title:"Bézier: drag start, then drag end".into(),choices:vec![
            canvas_core::MenuChoice{label:"Cancel pending curve".into(),input:serde_json::json!({"cancel":true})}
        ]}))
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()> {
        if let Some(handle)=pending(ctx)? { draw_handle(handle,ctx.view.scale,out); }
        Ok(())
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> {
        if input.get("cancel").and_then(Value::as_bool)==Some(true) {
            *ctx.settings=Value::Null; return Ok(());
        }
        if let Some(start)=input.get("start") {
            let handle:Handle=serde_json::from_value(start.clone())?;
            if ![handle.anchor,handle.tip].iter().all(|p|p.x.is_finite()&&p.y.is_finite()) {return Err("invalid handle".into());}
            *ctx.settings=serde_json::to_value(handle)?; return Ok(());
        }
        decode(1,&input)?; ctx.document.insert(ctx.layer,TYPE,1,input)?;
        *ctx.settings=Value::Null;
        Ok(())
    }
}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
struct Handle { anchor:Point, tip:Point }
fn pending(ctx:&ToolRead<'_>)->Result<Option<Handle>> {
    if ctx.settings.is_null() {Ok(None)} else {Ok(Some(serde_json::from_value(ctx.settings.clone())?))}
}
fn draw_handle(h:Handle,scale:f64,out:&mut Vec<Primitive>) {
    let color=Color(115,115,125);
    out.push(Primitive::Path{commands:vec![PathCommand::Move(h.anchor),PathCommand::Line(h.tip)],fill:None,stroke:Some(Stroke{color,width:1./scale,opacity:1.})});
    for point in [h.anchor,h.tip] {
        out.push(Primitive::Path{commands:vec![PathCommand::Move(point),PathCommand::Line(Point::new(point.x+0.001/scale,point.y))],fill:None,stroke:Some(Stroke{color,width:6./scale,opacity:1.})});
    }
}
impl GestureTool for CubicTool {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value> {
        let first=ctx.view.to_document(samples.first().ok_or("empty gesture")?.position);
        let last=ctx.view.to_document(samples.last().ok_or("empty gesture")?.position);
        let anchor=ctx.snap(first,8./ctx.view.scale)?;
        // Snapping moves the anchor, not the direction or length of its handle.
        let tip=Point::new(anchor.x+last.x-first.x,anchor.y+last.y-first.y);
        let handle=Handle{anchor,tip};
        if let Some(start)=pending(ctx)? {
            // Classical pen interaction: drag in the outgoing direction at both
            // anchors; the incoming handle at the end is its reflection.
            let incoming=Point::new(2.*anchor.x-tip.x,2.*anchor.y-tip.y);
            let value=serde_json::to_value(Cubic{points:[start.anchor,start.tip,incoming,anchor]})?;
            decode(1,&value)?; Ok(value)
        } else { Ok(serde_json::json!({"start":handle})) }
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview> {
        let mut preview=GesturePreview::new(ctx.view);
        if let Some(start)=input.get("start") {
            draw_handle(serde_json::from_value(start.clone())?,ctx.view.scale,&mut preview.paths);
        } else {
            CubicType.render(1,input,&mut preview.paths)?;
            let [_,_,incoming,anchor]=decode(1,input)?.points;
            draw_handle(Handle{anchor,tip:Point::new(2.*anchor.x-incoming.x,2.*anchor.y-incoming.y)},ctx.view.scale,&mut preview.paths);
        }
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
