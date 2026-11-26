use canvas_core::{Color, Document, ObjectType, PathCommand, Point, Primitive, Result, Stroke, Tool};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const TYPE: &str = "phenix.ink.stroke";
pub const TOOL: &str = "phenix.ink.pen";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample { pub position: Point, pub pressure: f64 }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ink { pub samples: Vec<Sample>, pub width: f64 }
fn decode(schema: u32, value: &Value) -> Result<Ink> {
    if schema != 1 { return Err("unsupported ink schema".into()); }
    let ink: Ink = serde_json::from_value(value.clone())?;
    if ink.samples.len() < 2 || !ink.width.is_finite() || ink.width <= 0. || ink.samples.iter().any(|s| !s.position.x.is_finite() || !s.position.y.is_finite() || !(0. ..=1.).contains(&s.pressure)) { return Err("invalid ink".into()); }
    Ok(ink)
}
pub struct InkType;
impl ObjectType for InkType {
    fn id(&self) -> &'static str { TYPE }
    fn validate(&self, schema: u32, payload: &Value) -> Result<()> { decode(schema, payload).map(|_| ()) }
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        let ink = decode(schema, payload)?;
        for pair in ink.samples.windows(2) {
            out.push(Primitive::Path { commands: vec![PathCommand::Move(pair[0].position),PathCommand::Line(pair[1].position)], fill: None, stroke: Some(Stroke { color: Color(39,72,108), width: ink.width * (0.1 + 0.45 * (pair[0].pressure + pair[1].pressure)) }) });
        }
        Ok(())
    }
}
pub struct Pen;
impl Tool for Pen {
    fn id(&self) -> &'static str { TOOL }
    fn apply(&self, document: &mut Document, layer: u64, input: Value) -> Result<u64> {
        decode(1, &input)?;
        document.insert(layer, TYPE, 1, input)
    }
}

impl canvas_core::GestureTool for Pen {
    fn id(&self) -> &'static str { TOOL }
    fn label(&self) -> &'static str { "Pen" }
    fn input(&self, samples: &[canvas_core::PointerSample]) -> Result<Value> {
        let samples = samples.iter().map(|s| Sample { position: s.position, pressure: s.pressure }).collect();
        let value = serde_json::to_value(Ink { samples, width: 4. })?;
        decode(1, &value)?;
        Ok(value)
    }
    fn preview(&self, samples: &[canvas_core::PointerSample], out: &mut Vec<Primitive>) -> Result<()> {
        InkType.render(1, &self.input(samples)?, out)
    }
}

pub struct InkPlugin;
impl phenix_plugin::PluginInstance for InkPlugin {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        into.add(canvas_core::ObjectContribution(Box::new(InkType)))?;
        into.add(canvas_core::ToolContribution(Box::new(Pen)))?;
        into.add(canvas_core::GestureContribution(Box::new(Pen)))?;
        Ok(())
    }
}
