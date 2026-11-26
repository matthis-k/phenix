use canvas_core::{Color, ObjectType, PathCommand, Point, Primitive, Result, Stroke, Tool};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const TYPE: &str = "phenix.ink.stroke";
pub const TOOL: &str = "phenix.ink.pen";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample { pub position: Point, pub pressure: f64 }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ink { pub samples: Vec<Sample>, pub width: f64, #[serde(default)] pub smoothing: f64 }
fn decode(schema: u32, value: &Value) -> Result<Ink> {
    if schema != 1 { return Err("unsupported ink schema".into()); }
    let ink: Ink = serde_json::from_value(value.clone())?;
    if ink.samples.len() < 2 || !ink.width.is_finite() || ink.width <= 0. || !(0. ..=1.).contains(&ink.smoothing) || ink.samples.iter().any(|s| !s.position.x.is_finite() || !s.position.y.is_finite() || !(0. ..=1.).contains(&s.pressure)) { return Err("invalid ink".into()); }
    Ok(ink)
}
pub struct InkType;
impl ObjectType for InkType {
    fn id(&self) -> &'static str { TYPE }
    fn validate(&self, schema: u32, payload: &Value) -> Result<()> { decode(schema, payload).map(|_| ()) }
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        let ink = decode(schema, payload)?;
        let samples = smooth(&ink.samples, ink.smoothing);
        for pair in samples.windows(2) {
            out.push(Primitive::Path { commands: vec![PathCommand::Move(pair[0].position),PathCommand::Line(pair[1].position)], fill: None, stroke: Some(Stroke { color: Color(39,72,108), width: ink.width * (0.1 + 0.45 * (pair[0].pressure + pair[1].pressure)) }) });
        }
        Ok(())
    }
}
pub struct Pen;
impl Tool for Pen {
    fn id(&self) -> &'static str { TOOL }
    fn label(&self) -> &'static str { "Pen" }
    fn gesture(&self) -> Option<&dyn canvas_core::GestureTool> { Some(self) }
    fn apply(&self, ctx: &mut canvas_core::ToolContext<'_>, input: Value) -> Result<()> {
        decode(1, &input)?;
        ctx.document.insert(ctx.layer, TYPE, 1, input)?;
        Ok(())
    }
}

impl canvas_core::GestureTool for Pen {
    fn input(&self, samples: &[canvas_core::PointerSample], ctx: &canvas_core::ToolRead<'_>) -> Result<Value> {
        let view=ctx.view;
        let samples = samples.iter().map(|s| Sample { position: view.to_document(s.position), pressure: s.pressure }).collect();
        let value = serde_json::to_value(Ink { samples, width: 4., smoothing: 0.35 })?;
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
        into.add(canvas_core::Workspace::new("phenix.ink.notes", "Notes", &[TOOL]))?;
        into.add(canvas_core::Workspace::new("phenix.ink.guides", "Guide drawing", &[GUIDE]))?;
        Ok(())
    }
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
        let value=serde_json::to_value(Ink { samples:projected,width:4.,smoothing:0. })?;
        decode(1,&value)?;
        Ok(value)
    }
    fn preview(&self,ctx:&canvas_core::ToolRead<'_>,input:&Value)->Result<canvas_core::GesturePreview> {
        let mut preview=canvas_core::GesturePreview::new(ctx.view);
        InkType.render(1,input,&mut preview.paths)?;
        Ok(preview)
    }
}
