use canvas_core::{Color, ObjectType, PathCommand, Point, Primitive, Result, Stroke, Tool};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const TYPE: &str = "phenix.ink.stroke";
pub const TOOL: &str = "phenix.ink.pen";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample { pub position: Point, pub pressure: f64 }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ink {
    pub samples: Vec<Sample>, pub width: f64,
    #[serde(default)] pub smoothing: f64,
    #[serde(default = "default_color")] pub color: [u8;3],
    #[serde(default = "opaque")] pub opacity: f64,
    #[serde(default = "yes")] pub pressure: bool,
}
fn default_color()->[u8;3] { [39,72,108] }
fn opaque()->f64 { 1. }
fn yes()->bool { true }
fn decode(schema: u32, value: &Value) -> Result<Ink> {
    if schema != 1 { return Err("unsupported ink schema".into()); }
    let ink: Ink = serde_json::from_value(value.clone())?;
    if ink.samples.is_empty() || ink.samples.len()>20000 || !(0.01..=1.).contains(&ink.opacity) || !ink.width.is_finite() || ink.width <= 0. || !(0. ..=1.).contains(&ink.smoothing) || ink.samples.iter().any(|s| !s.position.x.is_finite() || !s.position.y.is_finite() || !(0. ..=1.).contains(&s.pressure)) { return Err("invalid ink".into()); }
    Ok(ink)
}
pub struct InkType;
impl ObjectType for InkType {
    fn id(&self) -> &'static str { TYPE }
    fn validate(&self, schema: u32, payload: &Value) -> Result<()> { decode(schema, payload).map(|_| ()) }
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        let ink = decode(schema, payload)?;
        let samples = smooth(&ink.samples, ink.smoothing);
        let [r,g,b]=ink.color;
        let color=Color(r,g,b);
        // Constant-width translucent ink uses one path, preventing dark overlap
        // at the joins of adjacent sample segments.
        if !ink.pressure || samples.len()==1 {
            let first=samples[0].position;
            let mut commands=vec![PathCommand::Move(first)];
            if samples.len()==1 { commands.push(PathCommand::Line(Point::new(first.x+0.001,first.y))); }
            else { commands.extend((0..samples.len()-1).map(|i|segment(&samples,i,ink.smoothing))); }
            out.push(Primitive::Path {commands,fill:None,stroke:Some(Stroke{color,width:if ink.pressure {ink.width*(0.1+0.9*samples[0].pressure)} else {ink.width},opacity:ink.opacity})});
        } else {
            for (i,pair) in samples.windows(2).enumerate() {
                out.push(Primitive::Path { commands: vec![PathCommand::Move(pair[0].position),segment(&samples,i,ink.smoothing)], fill: None, stroke: Some(Stroke { color, width: ink.width * (0.1 + 0.45 * (pair[0].pressure + pair[1].pressure)), opacity:ink.opacity }) });
            }
        }
        Ok(())
    }
}
#[derive(Clone,Serialize,Deserialize)]
struct PenSettings {width:f64,color:[u8;3],smoothing:f64}
impl Default for PenSettings{
    fn default()->Self{Self{width:4.,color:default_color(),smoothing:0.35}}
}
fn pen_settings(value:&Value)->Result<PenSettings>{
    let s=if value.is_null(){PenSettings::default()}else{serde_json::from_value(value.clone())?};
    if !(0.5..=32.).contains(&s.width)||!(0. ..=1.).contains(&s.smoothing){return Err("invalid pen settings".into());}
    Ok(s)
}
pub struct Pen;
impl Tool for Pen {
    fn id(&self) -> &'static str { TOOL }
    fn label(&self) -> &'static str { "Pen" }
    fn gesture(&self) -> Option<&dyn canvas_core::GestureTool> { Some(self) }
    fn has_menu(&self)->bool{true}
    fn menu(&self,ctx:&canvas_core::ToolRead<'_>)->Result<Option<canvas_core::ToolMenu>>{
        use canvas_core::{MenuChoice,ToolMenu};
        let current=pen_settings(ctx.settings)?;
        let mut choices=vec![];
        let mut add=|label:String,next:PenSettings|{choices.push(MenuChoice{label,input:serde_json::json!({"settings":next})});};
        for width in [1.5,3.,4.,7.,12.]{
            let mut next=current.clone();next.width=width;
            add(format!("{} Width: {width}",if width==current.width{"✓"}else{""}),next);
        }
        for (label,color) in [("Blue",default_color()),("Black",[25,25,25]),("Red",[185,45,45]),("Green",[36,107,93]),("Purple",[112,65,150])]{
            let mut next=current.clone();next.color=color;
            add(format!("{} {label}",if color==current.color{"✓"}else{""}),next);
        }
        for (label,smoothing) in [("Raw",0.),("Light smoothing",0.35),("Balanced smoothing",0.6),("Strong smoothing",1.)]{
            let mut next=current.clone();next.smoothing=smoothing;
            add(format!("{} {label}",if smoothing==current.smoothing{"✓"}else{""}),next);
        }
        Ok(Some(ToolMenu{title:"Pen settings".into(),choices}))
    }
    fn apply(&self, ctx: &mut canvas_core::ToolContext<'_>, input: Value) -> Result<()> {
        if let Some(settings)=input.get("settings"){*ctx.settings=serde_json::to_value(pen_settings(settings)?)?;return Ok(());}
        decode(1, &input)?;
        ctx.document.insert(ctx.layer, TYPE, 1, input)?;
        Ok(())
    }
}

impl canvas_core::GestureTool for Pen {
    fn input(&self, samples: &[canvas_core::PointerSample], ctx: &canvas_core::ToolRead<'_>) -> Result<Value> {
        let view=ctx.view;
        let mut samples:Vec<Sample> = samples.iter().map(|s| Sample { position: view.to_document(s.position), pressure: s.pressure }).collect();
        // Repeated stationary events do not change the centerline or filter.
        samples.dedup_by(|a,b|a.position==b.position);
        let settings=pen_settings(ctx.settings)?;
        let value = serde_json::to_value(Ink { samples, width: settings.width, smoothing: settings.smoothing, color:settings.color,opacity:1.,pressure:true })?;
        decode(1, &value)?;
        Ok(value)
    }
    fn preview(&self, ctx: &canvas_core::ToolRead<'_>, input: &Value) -> Result<canvas_core::GesturePreview> {
        let mut preview = canvas_core::GesturePreview::new(ctx.view);
        InkType.render(1, input, &mut preview.paths)?;
        Ok(preview)
    }
}

pub struct InkPlugin;
impl phenix_plugin::PluginInstance for InkPlugin {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        into.add(canvas_core::ObjectContribution(Box::new(InkType)))?;
        into.add(canvas_core::ToolContribution(Box::new(Pen)))?;
        into.add(canvas_core::ToolContribution(Box::new(GuidePen)))?;
        into.add(canvas_core::ToolContribution(Box::new(Highlighter)))?;
        into.add(canvas_core::ToolContribution(Box::new(Eraser)))?;
        into.add(canvas_core::Workspace::new("phenix.ink.notes", "Notes", &[TOOL,HIGHLIGHT,ERASE]))?;
        into.add(canvas_core::Workspace::new("phenix.ink.guides", "Guide drawing", &[GUIDE]))?;
        Ok(())
    }
}

// Interpolate the filtered centerline with shared tangents. Raw mode stays a
// polyline. Limit handle length to avoid large overshoot at tight corners.
fn segment(samples:&[Sample],i:usize,strength:f64)->PathCommand {
    let a=samples[i].position;
    let b=samples[i+1].position;
    let len=(b.x-a.x).hypot(b.y-a.y);
    if len==0. {return PathCommand::Line(Point::new(b.x+0.001,b.y));}
    if strength==0. {return PathCommand::Line(b);}
    let prev=samples[i.saturating_sub(1)].position;
    let next=samples[(i+2).min(samples.len()-1)].position;
    // A tangent at a shared sample depends only on its immediate neighbors.
    // Normalize the tangent by adjacent segment lengths so uneven sampling
    // cannot amplify the curve. Opposite directions produce a cusp.
    let tangent=|before:Point,at:Point,after:Point| {
        let l=(at.x-before.x).hypot(at.y-before.y);
        let r=(after.x-at.x).hypot(after.y-at.y);
        let sum=l+r;
        if sum==0. {Point::new(0.,0.)} else {Point::new((after.x-before.x)/sum,(after.y-before.y)/sum)}
    };
    let ta=tangent(prev,a,b);
    let tb=tangent(a,b,next);
    let dx=(b.x-a.x)/3.;
    let dy=(b.y-a.y)/3.;
    let k=strength;
    PathCommand::Cubic(
        Point::new(a.x+dx*(1.-k)+ta.x*len*k/3.,a.y+dy*(1.-k)+ta.y*len*k/3.),
        Point::new(b.x-dx*(1.-k)-tb.x*len*k/3.,b.y-dy*(1.-k)-tb.y*len*k/3.),b)
}
fn smooth(samples: &[Sample], strength: f64) -> Vec<Sample> {
    let mut result = samples.to_vec();
    // Symmetric local filter: endpoints stay fixed, pressure and raw samples survive.
    for (dst, window) in result.iter_mut().skip(1).zip(samples.windows(3)) {
        let mid = &window[1];
        dst.position = Point::new(
            mid.position.x*(1.-strength)+(window[0].position.x+window[2].position.x)*strength/2.,
            mid.position.y*(1.-strength)+(window[0].position.y+window[2].position.y)*strength/2.,
        );
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn smoothing_preserves_endpoints_and_pressure() {
        let samples=vec![Sample{position:Point::new(0.,0.),pressure:0.1},Sample{position:Point::new(1.,5.),pressure:0.9},Sample{position:Point::new(2.,0.),pressure:0.2}];
        let smoothed=smooth(&samples,0.5);
        assert_eq!(smoothed[0].position,samples[0].position);
        assert_eq!(smoothed[2].position,samples[2].position);
        assert_eq!(smoothed[1].position,Point::new(1.,2.5));
        assert_eq!(smoothed[1].pressure,0.9);
    }
}

pub const GUIDE:&str="phenix.ink.guide-pen";
pub struct GuidePen;
impl Tool for GuidePen {
    fn id(&self)-> &'static str { GUIDE }
    fn label(&self)-> &'static str { "Guide pen" }
    fn gesture(&self)->Option<&dyn canvas_core::GestureTool> { Some(self) }
    fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:Value)->Result<()> {
        Pen.apply(ctx,input)
    }
}
impl canvas_core::GestureTool for GuidePen {
    fn input(&self,samples:&[canvas_core::PointerSample],ctx:&canvas_core::ToolRead<'_>)->Result<Value> {
        let first=ctx.view.to_document(samples.first().ok_or("empty gesture")?.position);
        let guide=ctx.nearest_curve(first,20./ctx.view.scale)?.ok_or("start close to a geometry guide")?;
        let mut projected=Vec::with_capacity(samples.len());
        for sample in samples {
            let p=guide.project(ctx.view.to_document(sample.position)).ok_or("curve projection failed")?;
            projected.push(Sample { position:p.point,pressure:sample.pressure });
        }
        let value=serde_json::to_value(Ink { samples:projected,width:4.,smoothing:0.,color:default_color(),opacity:1.,pressure:true })?;
        decode(1,&value)?;
        Ok(value)
    }
    fn preview(&self,ctx:&canvas_core::ToolRead<'_>,input:&Value)->Result<canvas_core::GesturePreview> {
        let mut preview=canvas_core::GesturePreview::new(ctx.view);
        InkType.render(1,input,&mut preview.paths)?;
        Ok(preview)
    }
}

pub const HIGHLIGHT:&str="phenix.ink.highlighter";
pub const ERASE:&str="phenix.ink.eraser";
pub struct Highlighter;
impl Tool for Highlighter {
    fn id(&self)-> &'static str { HIGHLIGHT }
    fn label(&self)-> &'static str { "Highlight" }
    fn gesture(&self)->Option<&dyn canvas_core::GestureTool> { Some(self) }
    fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:Value)->Result<()> { Pen.apply(ctx,input) }
}
impl canvas_core::GestureTool for Highlighter {
    fn input(&self,samples:&[canvas_core::PointerSample],ctx:&canvas_core::ToolRead<'_>)->Result<Value> {
        let samples=samples.iter().map(|s|Sample{position:ctx.view.to_document(s.position),pressure:s.pressure}).collect();
        let value=serde_json::to_value(Ink{samples,width:16.,smoothing:0.35,color:[244,207,45],opacity:0.32,pressure:false})?;
        decode(1,&value)?; Ok(value)
    }
    fn preview(&self,ctx:&canvas_core::ToolRead<'_>,input:&Value)->Result<canvas_core::GesturePreview> {
        let mut preview=canvas_core::GesturePreview::new(ctx.view);
        InkType.render(1,input,&mut preview.paths)?; Ok(preview)
    }
}
fn erased(ctx:&canvas_core::ToolRead<'_>,points:&[Point])->Result<std::collections::BTreeSet<u64>> {
    let hits=ctx.hits_along(points,10./ctx.view.scale)?;
    Ok(ctx.document.objects().iter().filter(|o|o.type_id==TYPE&&hits.contains(&o.id)).map(|o|o.id).collect())
}
pub struct Eraser;
impl Tool for Eraser {
    fn id(&self)-> &'static str { ERASE }
    fn label(&self)-> &'static str { "Erase" }
    fn gesture(&self)->Option<&dyn canvas_core::GestureTool> { Some(self) }
    fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:Value)->Result<()> {
        let points:Vec<Point>=serde_json::from_value(input)?;
        let ids=erased(&ctx.read(),&points)?;
        for id in ids { ctx.document.remove(id)?; }
        Ok(())
    }
}
impl canvas_core::GestureTool for Eraser {
    fn input(&self,samples:&[canvas_core::PointerSample],ctx:&canvas_core::ToolRead<'_>)->Result<Value> {
        Ok(serde_json::to_value(samples.iter().map(|s|ctx.view.to_document(s.position)).collect::<Vec<_>>())?)
    }
    fn preview(&self,ctx:&canvas_core::ToolRead<'_>,input:&Value)->Result<canvas_core::GesturePreview> {
        let points:Vec<Point>=serde_json::from_value(input.clone())?;
        let mut p=canvas_core::GesturePreview::new(ctx.view);
        p.hidden_objects=erased(ctx,&points)?;
        if let Some(&last)=points.last() {
            let radius=10./ctx.view.scale;
            let commands=(0..=24).map(|n| {
                let theta=n as f64/24.*std::f64::consts::TAU;
                let q=Point::new(last.x+radius*theta.cos(),last.y+radius*theta.sin());
                if n==0 {PathCommand::Move(q)} else {PathCommand::Line(q)}
            }).collect();
            p.paths.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(120,120,120),width:1./ctx.view.scale,opacity:1.})});
        }
        Ok(p)
    }
}
