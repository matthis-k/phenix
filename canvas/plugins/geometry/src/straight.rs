//! Shared implementation for parameterized straight-edge shapes. Shape
//! definitions are static geometry; runtime contributions use the open traits.
use canvas_core::{Color,Curve,GeometryProvider,GesturePreview,GestureTool,ObjectContribution,ObjectType,PathCommand,Point,PointerSample,Primitive,Projection,Result,Stroke,Tool,ToolContext,ToolContribution,ToolRead,Transform};
use serde::{Serialize,Deserialize};
use serde_json::{Value,json};
use std::marker::PhantomData;

pub const LINE_TOOL:&str="phenix.geometry.line-tool";
pub const RECT_TOOL:&str="phenix.geometry.rectangle-tool";
#[derive(Clone,Copy,Serialize,Deserialize)]
struct Ends{start:Point,end:Point}
trait Shape:Send+Sync+'static{
    const TYPE:&'static str;
    const TOOL:&'static str;
    const LABEL:&'static str;
    fn vertices(e:Ends)->Vec<Point>;
    fn closed()->bool;
    fn valid(e:Ends)->bool;
}
struct Line;
impl Shape for Line{
    const TYPE:&'static str="phenix.geometry.line";
    const TOOL:&'static str=LINE_TOOL;
    const LABEL:&'static str="Line";
    fn vertices(e:Ends)->Vec<Point>{vec![e.start,e.end]}
    fn closed()->bool{false}
    fn valid(e:Ends)->bool{e.start!=e.end}
}
struct Rectangle;
impl Shape for Rectangle{
    const TYPE:&'static str="phenix.geometry.rectangle";
    const TOOL:&'static str=RECT_TOOL;
    const LABEL:&'static str="Rectangle";
    fn vertices(e:Ends)->Vec<Point>{
        vec![e.start,Point::new(e.end.x,e.start.y),e.end,Point::new(e.start.x,e.end.y)]
    }
    fn closed()->bool{true}
    fn valid(e:Ends)->bool{e.start.x!=e.end.x&&e.start.y!=e.end.y}
}
fn decode<S:Shape>(schema:u32,value:&Value)->Result<Ends>{
    if schema!=1{return Err("unsupported shape schema".into());}
    let e:Ends=serde_json::from_value(value.clone())?;
    if ![e.start.x,e.start.y,e.end.x,e.end.y].iter().all(|v|v.is_finite()) || !S::valid(e){return Err("invalid shape".into());}
    Ok(e)
}
struct Edge(Point,Point);
impl Curve for Edge{
    fn point_at(&self,t:f64)->Point{Point::new(self.0.x+(self.1.x-self.0.x)*t,self.0.y+(self.1.y-self.0.y)*t)}
    fn project(&self,q:Point,t:Transform)->Option<Projection>{
        let a=t.apply(self.0);let b=t.apply(self.1);let dx=b.x-a.x;let dy=b.y-a.y;
        let len=dx*dx+dy*dy;let u=if len>0.{((q.x-a.x)*dx+(q.y-a.y)*dy)/len}else{0.}.clamp(0.,1.);
        Some(Projection::new(Point::new(a.x+u*dx,a.y+u*dy),q))
    }
}
struct Provider<S:Shape>(PhantomData<S>);
impl<S:Shape> ObjectType for Provider<S>{
    fn id(&self)-> &'static str{S::TYPE}
    fn validate(&self,schema:u32,p:&Value)->Result<()>{decode::<S>(schema,p).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn render(&self,schema:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let points=S::vertices(decode::<S>(schema,p)?);
        let mut commands=vec![PathCommand::Move(points[0])];
        commands.extend(points.iter().skip(1).copied().map(PathCommand::Line));
        if S::closed(){commands.push(PathCommand::Close);}
        out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(36,107,93),width:2.,opacity:1.})});Ok(())
    }
}
impl<S:Shape> GeometryProvider for Provider<S>{
    fn anchors(&self,schema:u32,p:&Value)->Result<Vec<Point>>{Ok(S::vertices(decode::<S>(schema,p)?))}
    fn curves(&self,schema:u32,p:&Value)->Result<Vec<Box<dyn Curve>>>{
        let points=S::vertices(decode::<S>(schema,p)?);
        let mut curves:Vec<Box<dyn Curve>>=points.windows(2).map(|w|Box::new(Edge(w[0],w[1])) as Box<dyn Curve>).collect();
        if S::closed(){curves.push(Box::new(Edge(*points.last().unwrap(),points[0])));}
        Ok(curves)
    }
}
struct Draw<S:Shape>(PhantomData<S>);
impl<S:Shape> Tool for Draw<S>{
    fn id(&self)-> &'static str{S::TOOL}
    fn label(&self)-> &'static str{S::LABEL}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        decode::<S>(1,&input)?;ctx.document.insert(ctx.layer,S::TYPE,1,input)?;Ok(())
    }
}
impl<S:Shape> GestureTool for Draw<S>{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value>{
        let first=samples.first().ok_or("empty gesture")?;
        let last=samples.last().ok_or("empty gesture")?;
        let e=Ends{start:ctx.snap(ctx.view.to_document(first.position),8./ctx.view.scale)?,end:ctx.snap(ctx.view.to_document(last.position),8./ctx.view.scale)?};
        let input=serde_json::to_value(e)?;decode::<S>(1,&input)?;Ok(input)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let mut p=GesturePreview::new(ctx.view);
        Provider::<S>(PhantomData).render(1,input,&mut p.paths)?;Ok(p)
    }
}
fn register_shape<S:Shape>(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    r.add(ObjectContribution(Box::new(Provider::<S>(PhantomData))))?;
    r.add(ToolContribution(Box::new(Draw::<S>(PhantomData))))
}
// Rectangle dimensions are established in the unrotated coordinate system.
// The second gesture is a rigid transform, not a different shape formula.
struct RectangleTool;
fn rect_center(e:Ends)->Point{Point::new(e.start.x/2.+e.end.x/2.,e.start.y/2.+e.end.y/2.)}
fn rect_draft(ctx:&ToolRead<'_>)->Result<Option<Ends>>{
    if ctx.settings.is_null(){Ok(None)}else{Ok(Some(decode::<Rectangle>(1,ctx.settings)?))}
}
fn rect_paths(e:Ends,t:Transform,out:&mut Vec<Primitive>)->Result<()>{
    let mut paths=vec![];Provider::<Rectangle>(PhantomData).render(1,&serde_json::to_value(e)?,&mut paths)?;
    for mut primitive in paths.drain(..){
        if let Primitive::Path{commands,..}=&mut primitive{for c in commands{*c=c.transformed(t);}}
        out.push(primitive);
    }
    Ok(())
}
impl Tool for RectangleTool{
    fn id(&self)->&'static str{RECT_TOOL}
    fn label(&self)->&'static str{"Rectangle"}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn has_menu(&self)->bool{true}
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<canvas_core::ToolMenu>>{
        let mut menu=super::rounded::cancel_menu("Rectangle: draw, then rotate or tap to finish");
        if let Some(e)=rect_draft(ctx)?{
            menu.choices.insert(0,canvas_core::MenuChoice{label:"Finish axis-aligned".into(),input:json!({"shape":e,"angle":0.})});
        }
        Ok(Some(menu))
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        if let Some(e)=rect_draft(ctx)?{rect_paths(e,Transform::default(),out)?;super::rounded::marker(rect_center(e),ctx.view.scale,out);}
        Ok(())
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if input.get("cancel").and_then(Value::as_bool)==Some(true){*ctx.settings=Value::Null;return Ok(());}
        if let Some(draft)=input.get("draft"){decode::<Rectangle>(1,draft)?;*ctx.settings=draft.clone();return Ok(());}
        let shape=input.get("shape").unwrap_or(&input);
        let e=decode::<Rectangle>(1,shape)?;
        let angle=input.get("angle").and_then(Value::as_f64).unwrap_or(0.);
        let id=ctx.document.insert(ctx.layer,Rectangle::TYPE,1,shape.clone())?;
        ctx.document.set_transform(id,Transform::rotation_about(rect_center(e),angle))?;
        *ctx.settings=Value::Null;Ok(())
    }
}
impl GestureTool for RectangleTool{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value>{
        if let Some(e)=rect_draft(ctx)?{
            let a=ctx.view.to_document(samples.first().ok_or("empty gesture")?.position);
            let b=ctx.view.to_document(samples.last().ok_or("empty gesture")?.position);
            let angle=if (a.x-b.x).hypot(a.y-b.y)*ctx.view.scale<=3.{0.}else{Transform::angle_between(rect_center(e),a,b).unwrap_or(0.)};
            Ok(json!({"shape":e,"angle":angle}))
        }else{Ok(json!({"draft":Draw::<Rectangle>(PhantomData).input(samples,ctx)?}))}
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let mut p=GesturePreview::new(ctx.view);
        let shape=input.get("draft").or_else(||input.get("shape")).ok_or("missing rectangle")?;
        let e=decode::<Rectangle>(1,shape)?;
        let angle=input.get("angle").and_then(Value::as_f64).unwrap_or(0.);
        p.replace_overlay=true;
        rect_paths(e,Transform::rotation_about(rect_center(e),angle),&mut p.paths)?;
        super::rounded::marker(rect_center(e),ctx.view.scale,&mut p.paths);Ok(p)
    }
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    register_shape::<Line>(r)?;
    r.add(ObjectContribution(Box::new(Provider::<Rectangle>(PhantomData))))?;
    r.add(ToolContribution(Box::new(RectangleTool)))
}
