//! Analytic rounded shapes and their independent construction tools.
use canvas_core::{Color,Curve,GeometryProvider,GesturePreview,GestureTool,MenuChoice,ObjectContribution,ObjectType,PathCommand,Point,PointerSample,Primitive,Result,Stroke,Tool,ToolContext,ToolContribution,ToolMenu,ToolRead,Transform};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};

pub const ELLIPSE_TOOL:&str="phenix.geometry.ellipse-tool";
pub const OVAL_TOOL:&str="phenix.geometry.oval-tool";
const ELLIPSE:&str="phenix.geometry.ellipse";
const OVAL:&str="phenix.geometry.oval";
const K:f64=0.5522847498307936;
fn finite(p:Point)->bool{p.x.is_finite()&&p.y.is_finite()}
fn delta(a:Point,b:Point)->Point{Point::new(b.x-a.x,b.y-a.y)}
fn length(p:Point)->f64{p.x.hypot(p.y)}
fn style()->Stroke{Stroke{color:Color(36,107,93),width:2.,opacity:1.}}
fn path(commands:Vec<PathCommand>)->Primitive{Primitive::Path{commands,fill:None,stroke:Some(style())}}
pub(super) fn cancel_menu(title:&str)->ToolMenu{ToolMenu{title:title.into(),choices:vec![MenuChoice{label:"Cancel pending construction".into(),input:json!({"cancel":true})}]}}
pub(super) fn marker(p:Point,scale:f64,out:&mut Vec<Primitive>){
    let r=4./scale;
    let commands=vec![PathCommand::Move(Point::new(p.x-r,p.y)),PathCommand::Line(Point::new(p.x+r,p.y)),PathCommand::Move(Point::new(p.x,p.y-r)),PathCommand::Line(Point::new(p.x,p.y+r))];
    out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(115,115,125),width:1./scale,opacity:1.})});
}
fn guide(a:Point,b:Point,scale:f64,out:&mut Vec<Primitive>){
    marker(a,scale,out);marker(b,scale,out);
    out.push(Primitive::Path{commands:vec![PathCommand::Move(a),PathCommand::Line(b)],fill:None,stroke:Some(Stroke{color:Color(115,115,125),width:1./scale,opacity:1.})});
}
fn snapped(samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<(Point,Point,bool)>{
    let a=ctx.view.to_document(samples.first().ok_or("empty gesture")?.position);
    let b=ctx.view.to_document(samples.last().ok_or("empty gesture")?.position);
    Ok((ctx.snap(a,8./ctx.view.scale)?,ctx.snap(b,8./ctx.view.scale)?,length(delta(a,b))*ctx.view.scale<=3.))
}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
struct Ellipse{center:Point,axis:Point,minor:f64}
impl Ellipse{
    fn at(self,x:f64,y:f64)->Point{
        let frame=Transform::axis_frame(self.center,self.axis).expect("validated ellipse");
        frame.apply(Point::new(x*length(self.axis),y*self.minor))
    }
}
fn ellipse(schema:u32,value:&Value)->Result<Ellipse>{
    if schema!=1{return Err("unsupported ellipse schema".into());}
    let e:Ellipse=serde_json::from_value(value.clone())?;
    let l=length(e.axis);
    if !finite(e.center)||!finite(e.axis)||!l.is_finite()||l<=0.||!e.minor.is_finite()||e.minor<=0.{
        return Err("invalid ellipse".into());
    }
    if ![e.at(1.,1.),e.at(-1.,-1.),e.at(-1.,1.),e.at(1.,-1.)].into_iter().all(finite){return Err("invalid ellipse".into());}
    Ok(e)
}
impl Curve for Ellipse{
    fn point_at(&self,t:f64)->Point{let angle=t*std::f64::consts::TAU;self.at(angle.cos(),angle.sin())}
}
struct EllipseType;
impl ObjectType for EllipseType{
    fn id(&self)->&'static str{ELLIPSE}
    fn validate(&self,s:u32,v:&Value)->Result<()>{ellipse(s,v).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let e=ellipse(s,v)?;let p=|x,y|e.at(x,y);
        out.push(path(vec![PathCommand::Move(p(1.,0.)),PathCommand::Cubic(p(1.,K),p(K,1.),p(0.,1.)),PathCommand::Cubic(p(-K,1.),p(-1.,K),p(-1.,0.)),PathCommand::Cubic(p(-1.,-K),p(-K,-1.),p(0.,-1.)),PathCommand::Cubic(p(K,-1.),p(1.,-K),p(1.,0.)),PathCommand::Close]));Ok(())
    }
}
impl GeometryProvider for EllipseType{
    fn anchors(&self,s:u32,v:&Value)->Result<Vec<Point>>{let e=ellipse(s,v)?;Ok(vec![e.center,e.at(1.,0.),e.at(-1.,0.),e.at(0.,1.),e.at(0.,-1.)])}
    fn curves(&self,s:u32,v:&Value)->Result<Vec<Box<dyn Curve>>>{Ok(vec![Box::new(ellipse(s,v)?)])}
}
#[derive(Clone,Copy,Serialize,Deserialize)]
struct Draft{center:Point,axis:Option<Point>}
fn draft(ctx:&ToolRead<'_>)->Result<Option<Draft>>{if ctx.settings.is_null(){Ok(None)}else{Ok(Some(serde_json::from_value(ctx.settings.clone())?))}}
fn draw_draft(d:Draft,scale:f64,out:&mut Vec<Primitive>){
    if let Some(a)=d.axis{guide(Point::new(d.center.x-a.x,d.center.y-a.y),Point::new(d.center.x+a.x,d.center.y+a.y),scale,out);}
    marker(d.center,scale,out);
}
fn constructed(ctx:&mut ToolContext<'_>,type_id:&str,input:&Value,provider:&dyn ObjectType)->Result<()>{
    let shape=input.get("shape").unwrap_or(input);
    provider.validate(1,shape)?;
    let frame:Transform=if let Some(t)=input.get("transform"){serde_json::from_value(t.clone())?}else{Transform::default()};
    let id=ctx.document.insert(ctx.layer,type_id,1,shape.clone())?;
    ctx.document.set_transform(id,frame)?;
    *ctx.settings=Value::Null;Ok(())
}
fn preview_constructed(ctx:&ToolRead<'_>,input:&Value,provider:&dyn ObjectType)->Result<GesturePreview>{
    let mut p=GesturePreview::new(ctx.view);p.replace_overlay=true;
    let shape=input.get("shape").unwrap_or(input);
    let frame:Transform=if let Some(t)=input.get("transform"){serde_json::from_value(t.clone())?}else{Transform::default()};
    provider.render(1,shape,&mut p.paths)?;
    for primitive in &mut p.paths{if let Primitive::Path{commands,..}=primitive{for c in commands{*c=c.transformed(frame);}}}
    marker(frame.apply(Point::new(0.,0.)),ctx.view.scale,&mut p.paths);
    Ok(p)
}
fn axes_input(samples:&[PointerSample],ctx:&ToolRead<'_>,shape:impl FnOnce(f64,f64)->Result<Value>)->Result<Value>{
    let (a,b,tap)=snapped(samples,ctx)?;
    if let Some(d)=draft(ctx)?{
        if let Some(axis)=d.axis{
            let frame=Transform::axis_frame(d.center,axis).ok_or("invalid first axis")?;
            let minor=frame.rigid_local(b).y.abs();
            return Ok(json!({"shape":shape(length(axis),minor)?,"transform":frame}));
        }
        let axis=delta(d.center,b);
        Ok(json!({"draft":Draft{center:d.center,axis:if length(axis)>0.{Some(axis)}else{None}}}))
    }else{
        let axis=delta(a,b);
        Ok(json!({"draft":Draft{center:a,axis:if tap||length(axis)==0.{None}else{Some(axis)}}}))
    }
}
fn axes_preview(ctx:&ToolRead<'_>,input:&Value,provider:&dyn ObjectType)->Result<GesturePreview>{
    if let Some(d)=input.get("draft"){
        let mut p=GesturePreview::new(ctx.view);p.replace_overlay=true;
        draw_draft(serde_json::from_value(d.clone())?,ctx.view.scale,&mut p.paths);Ok(p)
    }else{preview_constructed(ctx,input,provider)}
}
fn apply_draft(ctx:&mut ToolContext<'_>,input:&Value)->Result<bool>{
    if input.get("cancel").and_then(Value::as_bool)==Some(true){*ctx.settings=Value::Null;return Ok(true);}
    if let Some(d)=input.get("draft"){
        let d:Draft=serde_json::from_value(d.clone())?;
        if !finite(d.center)||d.axis.is_some_and(|a|!finite(a)||!length(a).is_finite()||length(a)<=0.){return Err("invalid construction".into());}
        *ctx.settings=serde_json::to_value(d)?;return Ok(true);
    }
    Ok(false)
}
struct EllipseTool;
impl Tool for EllipseTool{
    fn id(&self)->&'static str{ELLIPSE_TOOL}
    fn label(&self)->&'static str{"Ellipse"}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn has_menu(&self)->bool{true}
    fn menu(&self,_:&ToolRead<'_>)->Result<Option<ToolMenu>>{Ok(Some(cancel_menu("Ellipse: center, first axis, perpendicular radius")))}
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{if let Some(d)=draft(ctx)?{draw_draft(d,ctx.view.scale,out);}Ok(())}
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if apply_draft(ctx,&input)?{return Ok(());}
        constructed(ctx,ELLIPSE,&input,&EllipseType)
    }
}
impl GestureTool for EllipseTool{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value>{
        axes_input(samples,ctx,|major,minor|{
            let v=serde_json::to_value(Ellipse{center:Point::new(0.,0.),axis:Point::new(major,0.),minor})?;
            ellipse(1,&v)?;Ok(v)
        })
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{axes_preview(ctx,input,&EllipseType)}
}

// Oval is explicitly a stadium: two parallel segments and two semicircles.
// The rectangle's longer side determines orientation.
#[derive(Clone,Copy,Serialize,Deserialize)]
struct Oval{start:Point,end:Point}
#[derive(Clone,Copy)]
struct Stadium{center:Point,half:f64,r:f64,vertical:bool}
impl Stadium{
    fn at(self,x:f64,y:f64)->Point{
        let axis=if self.vertical{Point::new(0.,1.)}else{Point::new(1.,0.)};
        Transform::axis_frame(self.center,axis).expect("validated stadium").apply(Point::new(x,y))
    }
}
fn stadium(s:u32,v:&Value)->Result<Stadium>{
    if s!=1{return Err("unsupported oval schema".into());}
    let o:Oval=serde_json::from_value(v.clone())?;
    let w=(o.end.x-o.start.x).abs()/2.;let h=(o.end.y-o.start.y).abs()/2.;
    if !finite(o.start)||!finite(o.end)||!w.is_finite()||!h.is_finite()||w<=0.||h<=0.{return Err("invalid oval".into());}
    Ok(Stadium{center:Point::new(o.start.x/2.+o.end.x/2.,o.start.y/2.+o.end.y/2.),half:(w-h).abs(),r:w.min(h),vertical:h>w})
}
impl Curve for Stadium{
    fn point_at(&self,t:f64)->Point{
        let t=t.clamp(0.,1.)*4.;let h=self.half;let r=self.r;
        if t<1.{self.at(-h+2.*h*t,-r)}
        else if t<2.{let a=(t-1.)*std::f64::consts::PI;self.at(h+r*a.sin(),-r*a.cos())}
        else if t<3.{self.at(h-2.*h*(t-2.),r)}
        else{let a=(t-3.)*std::f64::consts::PI;self.at(-h-r*a.sin(),r*a.cos())}
    }
}
struct OvalType;
impl ObjectType for OvalType{
    fn id(&self)->&'static str{OVAL}
    fn validate(&self,s:u32,v:&Value)->Result<()>{stadium(s,v).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let o=stadium(s,v)?;let h=o.half;let r=o.r;let k=K*r;let p=|x,y|o.at(x,y);
        out.push(path(vec![PathCommand::Move(p(-h,-r)),PathCommand::Line(p(h,-r)),PathCommand::Cubic(p(h+k,-r),p(h+r,-k),p(h+r,0.)),PathCommand::Cubic(p(h+r,k),p(h+k,r),p(h,r)),PathCommand::Line(p(-h,r)),PathCommand::Cubic(p(-h-k,r),p(-h-r,k),p(-h-r,0.)),PathCommand::Cubic(p(-h-r,-k),p(-h-k,-r),p(-h,-r)),PathCommand::Close]));Ok(())
    }
}
impl GeometryProvider for OvalType{
    fn anchors(&self,s:u32,v:&Value)->Result<Vec<Point>>{let o=stadium(s,v)?;Ok(vec![o.center,o.at(-o.half-o.r,0.),o.at(o.half+o.r,0.),o.at(0.,-o.r),o.at(0.,o.r)])}
    fn curves(&self,s:u32,v:&Value)->Result<Vec<Box<dyn Curve>>>{Ok(vec![Box::new(stadium(s,v)?)])}
}
struct OvalTool;
impl Tool for OvalTool{
    fn id(&self)->&'static str{OVAL_TOOL}
    fn label(&self)->&'static str{"Oval"}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn has_menu(&self)->bool{true}
    fn menu(&self,_:&ToolRead<'_>)->Result<Option<ToolMenu>>{Ok(Some(cancel_menu("Oval: center, long axis, perpendicular radius")))}
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{if let Some(d)=draft(ctx)?{draw_draft(d,ctx.view.scale,out);}Ok(())}
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if apply_draft(ctx,&input)?{return Ok(());}
        constructed(ctx,OVAL,&input,&OvalType)
    }
}
impl GestureTool for OvalTool{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value>{
        axes_input(samples,ctx,|major,minor|{
            // Keep the first axis the long axis. Equal radii give a circle.
            if minor>major{return Err("oval perpendicular radius exceeds first radius".into());}
            let v=serde_json::to_value(Oval{start:Point::new(-major,-minor),end:Point::new(major,minor)})?;
            stadium(1,&v)?;Ok(v)
        })
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{axes_preview(ctx,input,&OvalType)}
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    r.add(ObjectContribution(Box::new(EllipseType)))?;
    r.add(ToolContribution(Box::new(EllipseTool)))?;
    r.add(ObjectContribution(Box::new(OvalType)))?;
    r.add(ToolContribution(Box::new(OvalTool)))
}
