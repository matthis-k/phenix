use canvas_core::{Color, Document, ObjectType, PathCommand, Point, Primitive, Result, Stroke, Tool};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub const TYPE: &str = "phenix.geometry.circle";
pub const TOOL: &str = "phenix.geometry.circle-tool";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Circle { pub center: Point, pub radius: f64 }
fn decode(schema: u32, value: &Value) -> Result<Circle> {
    if schema != 1 { return Err("unsupported circle schema".into()); }
    let c: Circle = serde_json::from_value(value.clone())?;
    if !c.center.x.is_finite() || !c.center.y.is_finite() || !c.radius.is_finite() || c.radius <= 0. || ![c.center.x+c.radius,c.center.x-c.radius,c.center.y+c.radius,c.center.y-c.radius].iter().all(|v| v.is_finite()) { return Err("invalid circle".into()); }
    Ok(c)
}
pub struct CircleType;
impl ObjectType for CircleType {
    fn id(&self) -> &'static str { TYPE }
    fn validate(&self, schema: u32, payload: &Value) -> Result<()> { decode(schema, payload).map(|_| ()) }
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        let c = decode(schema, payload)?;
        let r = c.radius; let k = r * 0.5522847498307936;
        let p = |x,y| Point::new(c.center.x+x,c.center.y+y);
        out.push(Primitive::Path { commands: vec![PathCommand::Move(p(r,0.)),PathCommand::Cubic(p(r,k),p(k,r),p(0.,r)),PathCommand::Cubic(p(-k,r),p(-r,k),p(-r,0.)),PathCommand::Cubic(p(-r,-k),p(-k,-r),p(0.,-r)),PathCommand::Cubic(p(k,-r),p(r,-k),p(r,0.)),PathCommand::Close], fill: None, stroke: Some(Stroke { color: Color(36,107,93), width: 2. }) });
        Ok(())
    }
}
pub struct CircleTool;
impl Tool for CircleTool {
    fn id(&self) -> &'static str { TOOL }
    fn apply(&self, document: &mut Document, layer: u64, input: Value) -> Result<u64> {
        decode(1, &input)?;
        document.insert(layer, TYPE, 1, input)
    }
}

impl canvas_core::GestureTool for CircleTool {
    fn id(&self) -> &'static str { TOOL }
    fn label(&self) -> &'static str { "Circle" }
    fn input(&self, samples: &[canvas_core::PointerSample]) -> Result<Value> {
        let center = samples.first().ok_or("empty gesture")?.position;
        let end = samples.last().ok_or("empty gesture")?.position;
        let radius = (end.x - center.x).hypot(end.y - center.y);
        let value = serde_json::to_value(Circle { center, radius })?;
        decode(1, &value)?;
        Ok(value)
    }
    fn preview(&self, samples: &[canvas_core::PointerSample], out: &mut Vec<Primitive>) -> Result<()> {
        CircleType.render(1, &self.input(samples)?, out)
    }
}

pub struct GeometryPlugin;
impl phenix_plugin::PluginInstance for GeometryPlugin {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        into.add(canvas_core::ObjectContribution(Box::new(CircleType)))?;
        into.add(canvas_core::ToolContribution(Box::new(CircleTool)))?;
        into.add(canvas_core::GestureContribution(Box::new(CircleTool)))?;
        Ok(())
    }
}
