use canvas_core::{GesturePreview, GestureTool, Point, PointerSample, Result, Tool, ToolContext, ToolContribution, ToolRead, Viewport};
use serde_json::Value;

pub const PAN: &str = "phenix.navigation.pan";
pub const ZOOM: &str = "phenix.navigation.zoom";

pub struct Pan;
pub struct Zoom;
fn endpoints(samples: &[PointerSample]) -> Result<(Point,Point)> {
    Ok((samples.first().ok_or("empty gesture")?.position,samples.last().ok_or("empty gesture")?.position))
}
fn decode(input:&Value)->Result<Viewport> {
    let view:Viewport=serde_json::from_value(input.clone())?;
    view.validate()?; Ok(view)
}
impl Tool for Pan {
    fn id(&self)-> &'static str { PAN }
    fn label(&self)-> &'static str { "Pan" }
    fn gesture(&self)->Option<&dyn GestureTool> { Some(self) }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> { *ctx.view=decode(&input)?; Ok(()) }
}
impl GestureTool for Pan {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value> {
        let mut view=ctx.view;
        let (a,b)=endpoints(samples)?;
        view.offset.x+=b.x-a.x; view.offset.y+=b.y-a.y;
        view.validate()?; Ok(serde_json::to_value(view)?)
    }
    fn preview(&self,_:&ToolRead<'_>,input:&Value)->Result<GesturePreview> { Ok(GesturePreview::new(decode(input)?)) }
}
impl Tool for Zoom {
    fn id(&self)-> &'static str { ZOOM }
    fn label(&self)-> &'static str { "Zoom" }
    fn gesture(&self)->Option<&dyn GestureTool> { Some(self) }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> { *ctx.view=decode(&input)?; Ok(()) }
}
impl GestureTool for Zoom {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value> {
        let mut view=ctx.view;
        let (a,b)=endpoints(samples)?;
        let anchor=view.to_document(a);
        view.scale=(view.scale*((a.y-b.y)/180.).exp()).clamp(0.01,100.);
        view.offset=Point::new(a.x-anchor.x*view.scale,a.y-anchor.y*view.scale);
        view.validate()?; Ok(serde_json::to_value(view)?)
    }
    fn preview(&self,_:&ToolRead<'_>,input:&Value)->Result<GesturePreview> { Ok(GesturePreview::new(decode(input)?)) }
}
pub struct NavigationPlugin;
impl phenix_plugin::PluginInstance for NavigationPlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure> {
        r.add(ToolContribution(Box::new(Pan)))?;
        r.add(ToolContribution(Box::new(Zoom)))?;
        r.add(canvas_core::Workspace::new("phenix.navigation.workspace", "Navigation", &[PAN, ZOOM]))?;
        Ok(())
    }
}
