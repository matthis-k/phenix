use canvas_core::{Color, GesturePreview, GestureTool, PathCommand, Point, PointerSample, Primitive, Result, Stroke, Tool, ToolContext, ToolContribution, ToolRead, Viewport};
use serde_json::{Value,json};
pub const SELECT:&str="phenix.selection.select";
pub struct Select;
fn target(ctx:&ToolRead<'_>,a:Point)->Result<Option<u64>>{
    // Once selected, the interior of its outline is also a drag handle.
    for &id in ctx.selection {
        if !ctx.document.objects().iter().any(|o|o.id==id&&ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible&&!l.locked)){continue;}
        if let Some([x,y,r,b])=ctx.bounds(id)?{
            let pad=4./ctx.view.scale;
            if a.x>=x-pad&&a.x<=r+pad&&a.y>=y-pad&&a.y<=b+pad{return Ok(Some(id));}
        }
    }
    ctx.hit_test(a,8./ctx.view.scale)
}
fn decode(input:&Value)->Result<(Point,Point)> {
    Ok((serde_json::from_value(input["start"].clone())?,serde_json::from_value(input["end"].clone())?))
}
fn outline(bounds:[f64;4],delta:Point,view:Viewport)->Primitive {
    let [x,y,max_x,max_y]=bounds; let pad=4./view.scale;
    let p=|a,b|Point::new(a+delta.x,b+delta.y);
    Primitive::Path { commands:vec![PathCommand::Move(p(x-pad,y-pad)),PathCommand::Line(p(max_x+pad,y-pad)),PathCommand::Line(p(max_x+pad,max_y+pad)),PathCommand::Line(p(x-pad,max_y+pad)),PathCommand::Close],fill:None,stroke:Some(Stroke {color:Color(70,140,230),width:1.5/view.scale, opacity: 1. }) }
}
impl Tool for Select {
    fn id(&self)-> &'static str { SELECT }
    fn label(&self)-> &'static str { "Select" }
    fn gesture(&self)->Option<&dyn GestureTool> { Some(self) }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> {
        let (a,b)=decode(&input)?;
        let hit=target(&ctx.read(),a)?;
        ctx.selection.clear();
        if let Some(id)=hit {
            ctx.selection.insert(id);
            let delta=Point::new(b.x-a.x,b.y-a.y);
            if delta.x.hypot(delta.y)*ctx.view.scale>3. { ctx.document.translate(id,delta)?; }
        }
        Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()> {
        for id in ctx.selection {
            if let Some(bounds)=ctx.bounds(*id)? { out.push(outline(bounds,Point::new(0.,0.),ctx.view)); }
        }
        Ok(())
    }
}
impl GestureTool for Select {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value> {
        let view=ctx.view;
        let a=view.to_document(samples.first().ok_or("empty gesture")?.position);
        let b=view.to_document(samples.last().ok_or("empty gesture")?.position);
        Ok(json!({"start":a,"end":b}))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview> {
        let (a,b)=decode(input)?;
        let mut preview=GesturePreview::new(ctx.view);
        preview.replace_overlay=true;
        if let Some(id)=target(ctx,a)? {
            let mut delta=Point::new(b.x-a.x,b.y-a.y);
            if delta.x.hypot(delta.y)*ctx.view.scale<=3. {delta=Point::new(0.,0.);}
            if let Some(object)=ctx.document.objects().iter().find(|o|o.id==id){
                let mut transform=object.transform;
                transform.0[4]+=delta.x;transform.0[5]+=delta.y;
                preview.object_transforms.insert(id,transform);
            }
            if let Some(bounds)=ctx.bounds(id)? { preview.paths.push(outline(bounds,delta,ctx.view)); }
        }
        Ok(preview)
    }
}
pub struct SelectionPlugin;
impl phenix_plugin::PluginInstance for SelectionPlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure> {
        r.add(ToolContribution(Box::new(Select)))?;
        r.add(ToolContribution(Box::new(Delete)))?;
        r.add(canvas_core::Workspace::new("phenix.selection.workspace", "Selection", &[SELECT,DELETE]))
    }
}

pub const DELETE:&str="phenix.selection.delete";
pub struct Delete;
impl Tool for Delete {
    fn id(&self)-> &'static str { DELETE }
    fn label(&self)-> &'static str { "Delete" }
    fn apply(&self,ctx:&mut ToolContext<'_>,_:Value)->Result<()> {
        for id in ctx.selection.clone() { ctx.document.remove(id)?; }
        ctx.selection.clear(); Ok(())
    }
}
