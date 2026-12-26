use canvas_core::{
    Capture, Color, Construction, ConstructionTool, ObjectContribution, ObjectDraft,
    ObjectType, PathCommand, Point, Presentation, PresentationSubject, Primitive, Result,
    ToolContribution, Transform,
};
use phenix_plugin::{Failure, PluginInstance, Registrar};
use serde_json::Value;

pub const OBJECT_ID: &str = "external.test.triangle";
pub const TOOL_ID: &str = "external.test.stamp";

pub struct Triangle;

impl ObjectType for Triangle {
    fn id(&self) -> &'static str { OBJECT_ID }

    fn validate(&self, schema: u32, payload: &Value) -> Result<()> {
        if schema == 1 && payload.is_null() { Ok(()) } else { Err("bad triangle".into()) }
    }

    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        self.validate(schema, payload)?;
        out.push(Primitive::Path {
            commands: vec![
                PathCommand::Move(Point::new(0., 0.)),
                PathCommand::Line(Point::new(30., 0.)),
                PathCommand::Line(Point::new(15., 20.)),
                PathCommand::Close,
            ],
            fill: Some(Color(0, 0, 0)),
            stroke: None,
        });
        Ok(())
    }

    fn present(&self, subject: PresentationSubject<'_>, out: &mut Presentation) -> Result<()> {
        out.label(
            "External metadata", subject.transform.apply(Point::new(15., 10.)),
            Point::new(0., -1.), 10.,
        );
        Ok(())
    }
}

impl Construction for Triangle {
    fn object(&self) -> &dyn ObjectType { self }
    fn tool_id(&self) -> &'static str { TOOL_ID }
    fn label(&self) -> &'static str { "Triangle" }
    fn capture_flow(&self, _: &Value) -> canvas_core::CaptureFlow {
        canvas_core::CaptureFlow::new(&[Capture::Point])
    }

    fn build(&self, points: &[Point], _: &Value) -> Result<ObjectDraft> {
        let [point] = points else { return Err("Triangle requires one point".into()) };
        Ok(ObjectDraft { payload: Value::Null, transform: Transform::translation(*point) })
    }
}

pub struct External;

impl PluginInstance for External {
    fn contribute(&self, registrar: &mut Registrar) -> std::result::Result<(), Failure> {
        registrar.add(ObjectContribution(Box::new(Triangle)))?;
        registrar.add(ToolContribution(Box::new(ConstructionTool(Triangle))))?;
        registrar.add(ObjectContribution(Box::new(BaseTriangle)))?;
        registrar.add(ToolContribution(Box::new(ConstructionTool(BaseTriangle))))?;
        Ok(())
    }
}

/// A separate plugin-contributed shape with no dependency on the standard
/// geometry plugin. Its only custom work is triangle math.
pub const BASE_TRIANGLE_ID: &str = "external.test.base-triangle";
pub const BASE_TRIANGLE_TOOL: &str = "external.test.construct-triangle";

struct BaseTriangle;

fn triangle_points(schema:u32,payload:&Value)->Result<[Point;3]>{
    let base=payload["base"].as_f64().filter(|n|n.is_finite()&&*n>0.).ok_or("invalid triangle base")?;
    let height=payload["height"].as_f64().filter(|n|n.is_finite()&&*n!=0.).ok_or("invalid triangle height")?;
    if schema!=1{return Err("invalid triangle schema".into());}
    Ok([Point::new(0.,0.),Point::new(base,0.),Point::new(base/2.,height)])
}

impl ObjectType for BaseTriangle{
    fn id(&self)->&'static str{BASE_TRIANGLE_ID}
    fn validate(&self,s:u32,p:&Value)->Result<()>{triangle_points(s,p).map(|_|())}
    fn render(&self,s:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let [a,b,c]=triangle_points(s,p)?;
        out.push(Primitive::Path{
            commands:vec![PathCommand::Move(a),PathCommand::Line(b),PathCommand::Line(c),PathCommand::Close],
            fill:Some(Color(40,120,190)),stroke:None,
        });
        Ok(())
    }
    fn editing(&self)->Option<&dyn canvas_core::PayloadEditing>{Some(self)}
    fn geometry(&self)->Option<&dyn canvas_core::GeometryProvider>{Some(self)}
}

impl canvas_core::GeometryProvider for BaseTriangle{
    fn anchors(&self,s:u32,p:&Value)->Result<Vec<Point>>{Ok(triangle_points(s,p)?.into())}
    fn anchor_names(&self)->&[&str]{&["left","right","tip"]}
    fn curve_names(&self)->&[&str]{&["base","right-side","left-side"]}
    fn curves(&self,s:u32,p:&Value)->Result<Vec<Box<dyn canvas_core::Curve>>>{
        use canvas_core::{AffineCurve,Curve,CurveDomain};
        let [a,b,c]=triangle_points(s,p)?;
        Ok([(a,b),(b,c),(c,a)].into_iter().map(|(origin,direction_point)|
            Box::new(AffineCurve{origin,direction_point,domain:CurveDomain::UNIT}) as Box<dyn Curve>).collect())
    }
}

impl canvas_core::PayloadEditing for BaseTriangle{
    fn handles(&self,s:u32,p:&Value)->Result<Vec<canvas_core::CanvasControl>>{
        Ok(vec![canvas_core::CanvasControl::axis_handle("height",triangle_points(s,p)?[2],Point::new(0.,1.))])
    }
    fn edit(&self,s:u32,p:&Value,key:&str,at:Point)->Result<Value>{
        if key!="height"{return Err("unknown triangle handle".into());}
        let mut next=p.clone();next["height"]=serde_json::json!(at.y);self.validate(s,&next)?;Ok(next)
    }
    fn apply_attached_axis(&self,s:u32,p:&Value,axis:canvas_core::CapturedAxis)->Result<Option<Value>>{
        let mut next=p.clone();next["base"]=serde_json::json!(axis.extent);self.validate(s,&next)?;Ok(Some(next))
    }
}

impl Construction for BaseTriangle{
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{BASE_TRIANGLE_TOOL}
    fn label(&self)->&'static str{"Triangle from base"}
    fn capture_flow(&self,_:&Value)->canvas_core::CaptureFlow{
        use canvas_core::{AxisCaptureOrigin,BaselineInput,CaptureFlow};
        CaptureFlow::new(&[Capture::Endpoints,Capture::Point])
            .reuse_baseline(BaselineInput::axis(AxisCaptureOrigin::Base,"Drag sideways to set triangle height"))
    }
    fn build(&self,points:&[Point],_:&Value)->Result<ObjectDraft>{
        let [a,b,c]=points else{return Err("triangle needs base and height".into());};
        let axis=canvas_core::CapturedAxis::new(*a,*b,canvas_core::AxisCaptureOrigin::Base)?;
        Ok(ObjectDraft{
            payload:serde_json::json!({"base":axis.extent,"height":axis.signed_extent(*c)}),transform:axis.frame,
        })
    }
}
