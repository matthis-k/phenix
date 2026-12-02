//! Analytic rounded shapes and their independent construction tools.
use canvas_core::{Color,Curve,GeometryProvider,Capture,Construction,ConstructionTool,ObjectDraft,PayloadEditing,CanvasControl,ObjectContribution,ObjectType,PathCommand,Point, Primitive,Result,Stroke,ToolContribution,Transform};
use serde::{Deserialize,Serialize};
use serde_json::Value;

pub const ELLIPSE_TOOL:&str="phenix.geometry.ellipse-tool";
pub const OVAL_TOOL:&str="phenix.geometry.oval-tool";
const ELLIPSE:&str="phenix.geometry.ellipse";
const OVAL:&str="phenix.geometry.oval";
fn mid(a:Point,b:Point)->Point{Point::new(a.x/2.+b.x/2.,a.y/2.+b.y/2.)}
fn free(s:&Value)->bool{s["free_orientation"].as_bool().unwrap_or(false)}
fn diameter(s:&Value)->bool{s["diameter"].as_bool().unwrap_or(false)}
fn representations()->Vec<(&'static str,Value)>{vec![("Quick diagonal",serde_json::json!({"free_orientation":false,"diameter":false,"boundaries":false})),("Boundaries",serde_json::json!({"free_orientation":false,"diameter":false,"boundaries":true})),("Radius and width",serde_json::json!({"free_orientation":true,"diameter":false,"boundaries":true})),("Diameter and width",serde_json::json!({"free_orientation":true,"diameter":true,"boundaries":true}))]}
fn representation_icons(path:&'static str)->Vec<canvas_core::ChoiceIcon>{
    ["M 2 5 L 22 19 M 2 5 h .01 M 22 19 h .01",
     "M 2 5 L 22 19 M 2 5 h .01 M 22 19 h .01 M 7 2 H 17 M 7 22 H 17 M 1 9 V 15 M 23 9 V 15",
     "M 12 12 H 22 M 12 12 V 5 M 12 12 h .01 M 22 12 h .01 M 12 5 h .01",
     "M 2 12 H 22 M 12 12 V 5 M 2 12 h .01 M 22 12 h .01 M 12 5 h .01"
    ].into_iter().map(|accent|canvas_core::ChoiceIcon{path,accent:Some(accent)}).collect()
}
fn orientation_parameters()->Vec<canvas_core::Parameter>{vec![
    canvas_core::Parameter::toggle("free_orientation","Free orientation",false).quick("M 3 3 L 21 3 L 21 21 L 3 21 Z M 3 21 L 21 3"),
    canvas_core::Parameter::toggle("diameter","First axis uses diameter",false),
    canvas_core::Parameter::toggle("boundaries","Adjust four boundaries",true),
]}
fn capture_mapping(index:usize,p:&[Point],s:&Value,format:canvas_core::MeasurementFormat)->Option<canvas_core::CaptureSnap>{
    if !free(s){return None;}
    let a=*p.first()?;
    match index{
        1=>canvas_core::endpoint_mapping(a,0.,s,format),
        2 if s["snap_property"]=="length"=>{
            let b=*p.get(1)?;let center=if diameter(s){mid(a,b)}else{a};
            Some(canvas_core::CaptureSnap::extent(center,Point::new(a.y-b.y,b.x-a.x),format))
        },_=>None
    }
}
fn axis_draft(center:Point,tip:Point,width:Point,shape:impl FnOnce(f64,f64)->Result<Value>)->Result<ObjectDraft>{
    let axis=Point::new(tip.x-center.x,tip.y-center.y);
    let transform=Transform::axis_frame(center,axis).ok_or("invalid axis")?;
    Ok(ObjectDraft{payload:shape(axis.x.hypot(axis.y),transform.rigid_local(width).y.abs())?,transform})
}
fn axes_input(p:&[Point],s:&Value)->[Point;3]{
    if free(s){[if diameter(s){mid(p[0],p[1])}else{p[0]},p[1],p[2]]}else{
        let c=mid(p[0],p[1]);
        [c,Point::new(c.x+(p[1].x-p[0].x).abs()/2.,c.y),Point::new(c.x,c.y+(p[1].y-p[0].y).abs()/2.)]
    }
}
/// Draw the actual constrained axes rather than the unconstrained pointer path.
fn axis_guides(p:&[Point],s:&Value,v:canvas_core::Viewport)->Option<Vec<Primitive>>{
    if !free(s)||p.len()<2{return None;}
    let center=if diameter(s){mid(p[0],p[1])}else{p[0]};
    let axis=Point::new(p[1].x-center.x,p[1].y-center.y);
    let frame=Transform::axis_frame(center,axis)?;
    let at=|x,y|frame.apply(Point::new(x,y));
    let stroke=|commands,width|Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width,opacity:1.})};
    let mut out=vec![stroke(vec![PathCommand::Move(p[0]),PathCommand::Line(p[1])],2./v.scale)];
    if let Some(&q)=p.get(2){
        let h=frame.rigid_local(q).y;let d=(7./v.scale).min(h.abs()/2.);let sign=h.signum();
        out.push(stroke(vec![PathCommand::Move(center),PathCommand::Line(at(0.,h)),PathCommand::Move(at(-d,h-sign*d)),PathCommand::Line(at(0.,h)),PathCommand::Line(at(d,h-sign*d))],1./v.scale));
    }
    Some(out)
}
/// Local bounding guides, independent of the object's document orientation.
fn box_guides(c:Point,x:f64,y:f64,boundaries:bool)->Vec<(Point,Point)>{
    let a=Point::new(c.x-x,c.y-y);let b=Point::new(c.x+x,c.y-y);
    let d=Point::new(c.x-x,c.y+y);let e=Point::new(c.x+x,c.y+y);
    if boundaries{vec![(a,b),(b,e),(e,d),(d,a)]}else{vec![(a,e)]}
}
const K:f64=0.5522847498307936;
fn finite(p:Point)->bool{p.x.is_finite()&&p.y.is_finite()}
fn length(p:Point)->f64{p.x.hypot(p.y)}
fn style()->Stroke{Stroke{color:Color(36,107,93),width:2.,opacity:1.}}
fn path(commands:Vec<PathCommand>)->Primitive{Primitive::Path{commands,fill:None,stroke:Some(style())}}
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
impl Ellipse{
    fn perimeter(self)->Result<canvas_core::EllipticArc>{
        let x=self.axis;let len=length(x);
        let y=Point::new(-x.y/len*self.minor,x.x/len*self.minor);
        canvas_core::EllipticArc::new(self.center,x,y,0.,std::f64::consts::TAU)
    }
}
struct EllipseType;
impl ObjectType for EllipseType{
    fn id(&self)->&'static str{ELLIPSE}
    fn equivalent_geometry_source_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.ellipse")}
    fn apply_source_geometry(&self,s:u32,_payload:&Value,source_type:&str,source_schema:u32,source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.geometry.guide.ellipse"{return Ok(None);}
        self.validate(source_schema,source)?;
        self.validate(s,source)?;
        Ok(Some(source.clone()))
    }
    fn edit_source_geometry(&self,s:u32,edited:&Value,source_type:&str,source_schema:u32,_source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.geometry.guide.ellipse"{return Ok(None);}
        self.validate(s,edited)?;
        self.validate(source_schema,edited)?;
        Ok(Some(edited.clone()))
    }
    fn present(&self,s:canvas_core::PresentationSubject<'_>,out:&mut canvas_core::Presentation)->Result<()>{
        let e=ellipse(s.schema,s.payload)?;let a=s.transform.apply(e.center);let b=s.transform.apply(e.at(1.,0.));let c=s.transform.apply(e.at(0.,1.));out.measurement_origin=Some(a);
        out.distance(a,b,"R ",Point::new(b.y-a.y,a.x-b.x));out.distance(a,c,"R ",Point::new(c.y-a.y,a.x-c.x));Ok(())
    }
    fn validate(&self,s:u32,v:&Value)->Result<()>{ellipse(s,v).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let e=ellipse(s,v)?;let p=|x,y|e.at(x,y);
        out.push(path(vec![PathCommand::Move(p(1.,0.)),PathCommand::Cubic(p(1.,K),p(K,1.),p(0.,1.)),PathCommand::Cubic(p(-K,1.),p(-1.,K),p(-1.,0.)),PathCommand::Cubic(p(-1.,-K),p(-K,-1.),p(0.,-1.)),PathCommand::Cubic(p(K,-1.),p(1.,-K),p(1.,0.)),PathCommand::Close]));Ok(())
    }
}
impl GeometryProvider for EllipseType{
    fn anchor_names(&self)->&[&str]{&["center","positive-first","negative-first","positive-second","negative-second"]}
    fn curve_names(&self)->&[&str]{&["perimeter"]}
    fn snap_bounds(&self,s:u32,v:&Value)->Result<Option<[f64;4]>>{
        let e=ellipse(s,v)?;let points=[e.at(1.,1.),e.at(-1.,1.),e.at(-1.,-1.),e.at(1.,-1.)];
        Ok(Some(points.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)])))
    }
    fn anchors(&self,s:u32,v:&Value)->Result<Vec<Point>>{let e=ellipse(s,v)?;Ok(vec![e.center,e.at(1.,0.),e.at(-1.,0.),e.at(0.,1.),e.at(0.,-1.)])}
    fn curves(&self,s:u32,v:&Value)->Result<Vec<Box<dyn Curve>>>{Ok(vec![Box::new(ellipse(s,v)?.perimeter()?)])}
}
impl Construction for EllipseType{
    fn scenario_position_only(&self)->bool{true}
    fn linked_reference_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.ellipse")}
    fn object(&self)->&dyn ObjectType{self}
    fn confirm_required(&self,s:&Value)->bool{crate::boundaries::enabled(s)}
    fn draft_rotation_bounds(&self,p:&[Point],s:&Value)->Option<[f64;4]>{if self.confirm_required(s){crate::boundaries::bounds(p)}else{None}}
    fn draft_controls(&self,p:&[Point],s:&Value,v:canvas_core::Viewport)->Vec<canvas_core::CanvasControl>{if self.confirm_required(s){crate::boundaries::controls(p,v)}else{vec![]}}
    fn edit_draft(&self,p:&[Point],key:&str,d:Point,_s:&Value)->Result<Vec<Point>>{crate::boundaries::edit(p,key,d)}

    fn interaction_defaults(&self,profile:canvas_core::InteractionProfile,parameters:&mut [canvas_core::Parameter]){
        if let Some(p)=parameters.iter_mut().find(|p|p.key=="boundaries"){p.default=serde_json::json!(profile.is_construction());}
    }
    fn capture_parameters(&self)->Vec<canvas_core::Parameter>{
        let mut parameters=canvas_core::property_snap_parameters(vec![canvas_core::SnapProperty::angle(),canvas_core::SnapProperty::length()],"off");
        parameters.extend(canvas_core::rotation_parameters().into_iter().map(|p|p.advanced()));
        parameters
    }
    fn capture_mapping(&self,index:usize,p:&[Point],s:&Value,format:canvas_core::MeasurementFormat)->Option<canvas_core::CaptureSnap>{
        capture_mapping(index,p,s,format)
    }
    fn capture_guides(&self,p:&[Point],s:&Value,v:canvas_core::Viewport)->Option<Vec<Primitive>>{axis_guides(p,s,v)}
    fn representations(&self)->Vec<(&'static str,Value)>{representations()}
    fn representation_icons(&self)->Vec<canvas_core::ChoiceIcon>{representation_icons(self.icon().unwrap_or(""))}
    fn construction_parameters(&self)->Vec<canvas_core::Parameter>{orientation_parameters()}
    fn captures(&self,s:&Value)->&'static [Capture]{if free(s){&[Capture::Endpoints,Capture::Point]}else{&[Capture::Endpoints]}}
    fn capture_hint(&self,step:usize,s:&Value)->Option<&'static str>{Some(if !free(s){if self.confirm_required(s){"Drag opposite corners, then adjust bounds or rotate"}else{"Drag opposite corners · release to create"}}else if step>0{"Choose perpendicular radius"}else if diameter(s){"Drag across first diameter"}else{"Drag center to first radius"})}

    fn tool_id(&self)->&'static str{ELLIPSE_TOOL}
    fn label(&self)->&'static str{"Ellipse"}
    fn icon(&self)->Option<&'static str>{Some("M 22 12 C 22 8 17 5 12 5 C 6 5 2 8 2 12 C 2 16 6 19 12 19 C 17 19 22 16 22 12 Z")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"})}
    fn outline_color(&self)->Option<[u8;3]>{Some([36,107,93])}
    fn scenario_points(&self,s:&Value)->Option<Vec<Point>>{let mut p=vec![Point::new(40.,40.),Point::new(120.,if self.captures(s).len()>1{40.}else{65.})];if self.captures(s).len()>1{p.push(Point::new(65.,115.));}Some(p)}
    fn build(&self,p:&[Point],s:&Value)->Result<ObjectDraft>{
        let [center,tip,width]=axes_input(p,s);
        axis_draft(center,tip,width,|major,minor|Ok(serde_json::to_value(Ellipse{center:Point::new(0.,0.),axis:Point::new(major,0.),minor})?))
    }
}
// Rounded shapes share local-frame editing mathematics. The oriented
// bounding frame is derived on demand, never a second mutable definition.
#[derive(Clone,Copy)]
struct RoundedFrame{frame:Transform,x:f64,y:f64}
impl RoundedFrame{
    fn from_ellipse(e:Ellipse)->Result<Self>{
        Ok(Self{frame:Transform::axis_frame(e.center,e.axis).ok_or("invalid ellipse frame")?,x:length(e.axis),y:e.minor})
    }
    fn from_oval(o:Oval)->Self{
        let center=mid(o.start,o.end);
        Self{frame:Transform::translation(center),x:(o.end.x-o.start.x).abs()/2.,y:(o.end.y-o.start.y).abs()/2.}
    }
    fn at(self,x:f64,y:f64)->Point{self.frame.apply(Point::new(x,y))}
    fn modes()->Vec<canvas_core::EditingRepresentation>{
        use canvas_core::EditingRepresentation as Mode;
        vec![Mode{id:"symmetric-extents",label:"Symmetric extents"},Mode{id:"center-axes",label:"Center + axes"},Mode{id:"corners",label:"Opposite corners"},Mode{id:"four-boundaries",label:"Four boundaries"}]
    }
    fn controls(self,mode:&str)->Vec<CanvasControl>{
        let x=Point::new(self.frame.0[0],self.frame.0[1]);let y=Point::new(self.frame.0[2],self.frame.0[3]);
        match mode{
            "center-axes"=>vec![CanvasControl::handle("view-center",self.at(0.,0.)),CanvasControl::axis_handle("view-positive-x",self.at(self.x,0.),x),CanvasControl::axis_handle("view-positive-y",self.at(0.,self.y),y)],
            "corners"=>vec![CanvasControl::handle("view-corner-a",self.at(-self.x,-self.y)),CanvasControl::handle("view-corner-b",self.at(self.x,self.y))],
            "four-boundaries"=>vec![CanvasControl::axis_handle("view-left",self.at(-self.x,0.),x),CanvasControl::axis_handle("view-right",self.at(self.x,0.),x),CanvasControl::axis_handle("view-top",self.at(0.,-self.y),y),CanvasControl::axis_handle("view-bottom",self.at(0.,self.y),y)],
            _=>vec![],
        }
    }
    fn edited(self,key:&str,p:Point)->Result<Self>{
        let q=self.frame.rigid_local(p);
        let(mut l,mut r,mut t,mut b)=(-self.x,self.x,-self.y,self.y);
        match key{
            "view-center"=>{l+=q.x;r+=q.x;t+=q.y;b+=q.y;},
            "view-positive-x"=>{r=q.x.abs();l=-r;},
            "view-positive-y"=>{b=q.y.abs();t=-b;},
            "view-corner-a"=>{l=q.x;t=q.y;},
            "view-corner-b"=>{r=q.x;b=q.y;},
            "view-left"=>l=q.x,"view-right"=>r=q.x,"view-top"=>t=q.y,"view-bottom"=>b=q.y,
            _=>return Err("unknown rounded geometry editing handle".into()),
        }
        let x=(r-l).abs()/2.;let y=(b-t).abs()/2.;
        if !x.is_finite()||!y.is_finite()||x<=0.||y<=0.{return Err("rounded geometry needs positive extents".into());}
        let center=self.at(l/2.+r/2.,t/2.+b/2.);
        let frame=Transform::axis_frame(center,Point::new(self.frame.0[0],self.frame.0[1])).ok_or("invalid edited frame")?;
        Ok(Self{frame,x,y})
    }
    fn guides(self,mode:&str)->Option<Vec<(Point,Point)>>{
        match mode{
            "center-axes"=>Some(vec![(self.at(0.,0.),self.at(self.x,0.)),(self.at(0.,0.),self.at(0.,self.y))]),
            "corners"|"four-boundaries"=>Some(box_guides(Point::new(0.,0.),self.x,self.y,mode=="four-boundaries").into_iter().map(|(a,b)|(self.frame.apply(a),self.frame.apply(b))).collect()),
            _=>None,
        }
    }
    fn ellipse(self)->Ellipse{Ellipse{center:self.at(0.,0.),axis:Point::new(self.frame.0[0]*self.x,self.frame.0[1]*self.x),minor:self.y}}
    fn oval(self)->Oval{Oval{start:self.at(-self.x,-self.y),end:self.at(self.x,self.y)}}
}
fn rounded_mode(method:Option<&Value>)->&str{
    method.and_then(|m|m.get("editing_representation")).and_then(Value::as_str).unwrap_or("symmetric-extents")
}
impl PayloadEditing for EllipseType{
    fn editing_representations(&self)->Vec<canvas_core::EditingRepresentation>{RoundedFrame::modes()}
    fn representation_handles(&self,s:u32,v:&Value,method:Option<&Value>,_transform:Transform)->Result<Vec<CanvasControl>>{
        let mode=rounded_mode(method);
        if mode=="symmetric-extents"{return self.handles(s,v);}
        Ok(RoundedFrame::from_ellipse(ellipse(s,v)?)?.controls(mode))
    }
    fn edit_in_representation(&self,s:u32,v:&Value,method:Option<&Value>,_transform:Transform,key:&str,p:Point)->Result<Value>{
        if rounded_mode(method)=="symmetric-extents"{return self.edit(s,v,key,p);}
        let next=RoundedFrame::from_ellipse(ellipse(s,v)?)?.edited(key,p)?.ellipse();
        let value=serde_json::to_value(next)?;ellipse(s,&value)?;Ok(value)
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let e=ellipse(s,v)?;
        Ok(vec![CanvasControl::axis_handle("first",e.at(1.,0.),e.axis),CanvasControl::axis_handle("second",e.at(0.,1.),Point::new(-e.axis.y,e.axis.x))])
    }
    fn method_guides(&self,s:u32,v:&Value,method:Option<&Value>)->Result<Vec<(Point,Point)>>{
        let Some(m)=method else{return self.guide_lines(s,v);};
        let e=ellipse(s,v)?;
        if let Some(g)=RoundedFrame::from_ellipse(e)?.guides(rounded_mode(Some(m))){return Ok(g);}
        if !free(m){
            let frame=Transform::axis_frame(e.center,e.axis).ok_or("invalid axis")?;
            return Ok(box_guides(Point::new(0.,0.),length(e.axis),e.minor,crate::boundaries::enabled(m)).into_iter().map(|(a,b)|(frame.apply(a),frame.apply(b))).collect());
        }
        Ok(vec![(if diameter(m){e.at(-1.,0.)}else{e.center},e.at(1.,0.)),(e.center,e.at(0.,1.))])
    }
    fn guide_lines(&self,s:u32,v:&Value)->Result<Vec<(Point,Point)>>{
        let e=ellipse(s,v)?;Ok(vec![(e.at(-1.,0.),e.at(1.,0.)),(e.at(0.,-1.),e.at(0.,1.))])
    }
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        let mut e=ellipse(s,v)?;
        let frame=Transform::axis_frame(e.center,e.axis).ok_or("invalid ellipse")?;
        let q=frame.rigid_local(p);
        match key{
            "first"=>{let major=q.x.abs();e.axis=Point::new(frame.0[0]*major,frame.0[1]*major);},
            "second"=>e.minor=q.y.abs(),_=>return Err("unknown ellipse handle".into())
        }
        Ok(serde_json::to_value(e)?)
    }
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
impl Stadium{
    fn perimeter(self)->Result<canvas_core::CompositeCurve>{
        use canvas_core::{AffineCurve,CurveDomain,EllipticArc};
        use std::f64::consts::{PI,FRAC_PI_2};
        // Keep the four local-axis corner arcs and straight sides named
        // independently of which axis is longer. The zero-length sides
        // survive aspect changes and recover their original fractions if
        // they expand again. Start at the positive local-X extremum.
        let (x,y)=if self.vertical{(0.,self.half)}else{(self.half,0.)};
        let r=self.r;let c=self.center;
        let p=|u,v|Point::new(c.x+u,c.y+v);
        let line=|name:&str,a:Point,b:Point|(name.to_owned(),Box::new(AffineCurve{origin:a,direction_point:b,domain:CurveDomain::UNIT}) as Box<dyn Curve>);
        let arc=|name:&str,u:f64,v:f64,start:f64|->Result<(String,Box<dyn Curve>)>{
            Ok((name.to_owned(),Box::new(EllipticArc::circular(p(u,v),r,start,FRAC_PI_2)?)))
        };
        canvas_core::CompositeCurve::named(vec![
            line("right-positive",p(x+r,0.),p(x+r,y)),
            arc("arc-positive-x-positive-y",x,y,0.)?,
            line("positive-y",p(x,y+r),p(-x,y+r)),
            arc("arc-negative-x-positive-y",-x,y,FRAC_PI_2)?,
            line("negative-x",p(-x-r,y),p(-x-r,-y)),
            arc("arc-negative-x-negative-y",-x,-y,PI)?,
            line("negative-y",p(-x,-y-r),p(x,-y-r)),
            arc("arc-positive-x-negative-y",x,-y,3.*FRAC_PI_2)?,
            line("right-negative",p(x+r,-y),p(x+r,0.)),
        ],true)
    }
}
struct OvalType;
impl ObjectType for OvalType{
    fn id(&self)->&'static str{OVAL}
    fn equivalent_geometry_source_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.oval")}
    fn apply_source_geometry(&self,s:u32,_payload:&Value,source_type:&str,source_schema:u32,source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.geometry.guide.oval"{return Ok(None);}
        self.validate(source_schema,source)?;
        self.validate(s,source)?;
        Ok(Some(source.clone()))
    }
    fn edit_source_geometry(&self,s:u32,edited:&Value,source_type:&str,source_schema:u32,_source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.geometry.guide.oval"{return Ok(None);}
        self.validate(s,edited)?;
        self.validate(source_schema,edited)?;
        Ok(Some(edited.clone()))
    }
    fn present(&self,s:canvas_core::PresentationSubject<'_>,out:&mut canvas_core::Presentation)->Result<()>{
        let o=stadium(s.schema,s.payload)?;let a=s.transform.apply(o.at(-o.half-o.r,0.));let b=s.transform.apply(o.at(o.half+o.r,0.));let c=s.transform.apply(o.at(0.,-o.r));let d=s.transform.apply(o.at(0.,o.r));out.measurement_origin=Some(s.transform.apply(o.center));
        out.distance(a,b,"",Point::new(b.y-a.y,a.x-b.x));out.distance(c,d,"",Point::new(d.y-c.y,c.x-d.x));Ok(())
    }
    fn validate(&self,s:u32,v:&Value)->Result<()>{stadium(s,v).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let o=stadium(s,v)?;let h=o.half;let r=o.r;let k=K*r;let p=|x,y|o.at(x,y);
        out.push(path(vec![PathCommand::Move(p(-h,-r)),PathCommand::Line(p(h,-r)),PathCommand::Cubic(p(h+k,-r),p(h+r,-k),p(h+r,0.)),PathCommand::Cubic(p(h+r,k),p(h+k,r),p(h,r)),PathCommand::Line(p(-h,r)),PathCommand::Cubic(p(-h-k,r),p(-h-r,k),p(-h-r,0.)),PathCommand::Cubic(p(-h-r,-k),p(-h-k,-r),p(-h,-r)),PathCommand::Close]));Ok(())
    }
}
impl GeometryProvider for OvalType{
    fn snap_bounds(&self,s:u32,v:&Value)->Result<Option<[f64;4]>>{
        let o=stadium(s,v)?;let r=o.half+o.r;let (x,y)=if o.vertical{(o.r,r)}else{(r,o.r)};
        Ok(Some([o.center.x-x,o.center.y-y,o.center.x+x,o.center.y+y]))
    }
    // The perimeter uses a stable local-axis seam; extrema also keep
    // their identity when the longer side changes.
    fn curve_names(&self)->&[&str]{&["perimeter"]}
    fn anchor_names(&self)->&[&str]{&["center","negative-x","positive-x","negative-y","positive-y"]}
    fn anchors(&self,s:u32,v:&Value)->Result<Vec<Point>>{
        let o=stadium(s,v)?;let r=o.half+o.r;
        let (x,y)=if o.vertical{(o.r,r)}else{(r,o.r)};
        let c=o.center;
        Ok(vec![c,Point::new(c.x-x,c.y),Point::new(c.x+x,c.y),Point::new(c.x,c.y-y),Point::new(c.x,c.y+y)])
    }
    fn curves(&self,s:u32,v:&Value)->Result<Vec<Box<dyn Curve>>>{Ok(vec![Box::new(stadium(s,v)?.perimeter()?)])}
    fn capture_curve(&self,s:u32,v:&Value,index:usize,t:f64)->Result<Option<canvas_core::FeatureCoordinate>>{
        if index!=0||!canvas_core::CurveDomain::UNIT.contains(t){return Ok(None);}
        let curve=stadium(s,v)?.perimeter()?;
        // By stadium symmetry the four cardinal extrema always have
        // these exact traversal fractions, independently of aspect.
        let cardinal=(t*4.-(t*4.).round()).abs()<=1e-12;
        let coordinate=if cardinal{Some(Value::from(t))}else{curve.capture_coordinate(t)};
        Ok(coordinate.map(|coordinate|canvas_core::FeatureCoordinate{feature:"perimeter".into(),coordinate}))
    }
}
impl Construction for OvalType{
    fn scenario_position_only(&self)->bool{true}
    fn linked_reference_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.oval")}
    fn object(&self)->&dyn ObjectType{self}
    fn confirm_required(&self,s:&Value)->bool{crate::boundaries::enabled(s)}
    fn draft_rotation_bounds(&self,p:&[Point],s:&Value)->Option<[f64;4]>{if self.confirm_required(s){crate::boundaries::bounds(p)}else{None}}
    fn draft_controls(&self,p:&[Point],s:&Value,v:canvas_core::Viewport)->Vec<canvas_core::CanvasControl>{if self.confirm_required(s){crate::boundaries::controls(p,v)}else{vec![]}}
    fn edit_draft(&self,p:&[Point],key:&str,d:Point,_s:&Value)->Result<Vec<Point>>{crate::boundaries::edit(p,key,d)}

    fn interaction_defaults(&self,profile:canvas_core::InteractionProfile,parameters:&mut [canvas_core::Parameter]){
        if let Some(p)=parameters.iter_mut().find(|p|p.key=="boundaries"){p.default=serde_json::json!(profile.is_construction());}
    }
    fn capture_parameters(&self)->Vec<canvas_core::Parameter>{
        let mut parameters=canvas_core::property_snap_parameters(vec![canvas_core::SnapProperty::angle(),canvas_core::SnapProperty::length()],"off");
        parameters.extend(canvas_core::rotation_parameters().into_iter().map(|p|p.advanced()));
        parameters
    }
    fn capture_mapping(&self,index:usize,p:&[Point],s:&Value,format:canvas_core::MeasurementFormat)->Option<canvas_core::CaptureSnap>{
        capture_mapping(index,p,s,format)
    }
    fn capture_guides(&self,p:&[Point],s:&Value,v:canvas_core::Viewport)->Option<Vec<Primitive>>{axis_guides(p,s,v)}
    fn representations(&self)->Vec<(&'static str,Value)>{representations()}
    fn representation_icons(&self)->Vec<canvas_core::ChoiceIcon>{representation_icons(self.icon().unwrap_or(""))}
    fn construction_parameters(&self)->Vec<canvas_core::Parameter>{orientation_parameters()}
    fn captures(&self,s:&Value)->&'static [Capture]{if free(s){&[Capture::Endpoints,Capture::Point]}else{&[Capture::Endpoints]}}
    fn capture_hint(&self,step:usize,s:&Value)->Option<&'static str>{Some(if !free(s){if self.confirm_required(s){"Drag opposite corners, then adjust bounds or rotate"}else{"Drag opposite corners · release to create"}}else if step>0{"Choose perpendicular radius"}else if diameter(s){"Drag across first diameter"}else{"Drag center to first radius"})}

    fn tool_id(&self)->&'static str{OVAL_TOOL}
    fn label(&self)->&'static str{"Oval"}
    fn icon(&self)->Option<&'static str>{Some("M 8 5 L 16 5 C 24 5 24 19 16 19 L 8 19 C 0 19 0 5 8 5 Z")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"})}
    fn outline_color(&self)->Option<[u8;3]>{Some([36,107,93])}
    fn scenario_points(&self,s:&Value)->Option<Vec<Point>>{let mut p=vec![Point::new(40.,40.),Point::new(120.,if self.captures(s).len()>1{40.}else{65.})];if self.captures(s).len()>1{p.push(Point::new(65.,115.));}Some(p)}
    fn build(&self,p:&[Point],s:&Value)->Result<ObjectDraft>{
        let [center,tip,width]=axes_input(p,s);
        axis_draft(center,tip,width,|major,minor|{
            Ok(serde_json::to_value(Oval{start:Point::new(-major,-minor),end:Point::new(major,minor)})?)
        })
    }
}
impl PayloadEditing for OvalType{
    fn editing_representations(&self)->Vec<canvas_core::EditingRepresentation>{RoundedFrame::modes()}
    fn representation_handles(&self,s:u32,v:&Value,method:Option<&Value>,_transform:Transform)->Result<Vec<CanvasControl>>{
        let mode=rounded_mode(method);
        if mode=="symmetric-extents"{return self.handles(s,v);}
        stadium(s,v)?;
        let raw:Oval=serde_json::from_value(v.clone())?;
        Ok(RoundedFrame::from_oval(raw).controls(mode))
    }
    fn edit_in_representation(&self,s:u32,v:&Value,method:Option<&Value>,_transform:Transform,key:&str,p:Point)->Result<Value>{
        if rounded_mode(method)=="symmetric-extents"{return self.edit(s,v,key,p);}
        stadium(s,v)?;
        let raw:Oval=serde_json::from_value(v.clone())?;
        let next=RoundedFrame::from_oval(raw).edited(key,p)?.oval();
        let value=serde_json::to_value(next)?;stadium(s,&value)?;Ok(value)
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let o=stadium(s,v)?;
        let axis=if o.vertical{Point::new(0.,1.)}else{Point::new(1.,0.)};
        Ok(vec![CanvasControl::axis_handle("length",o.at(o.half+o.r,0.),axis),CanvasControl::axis_handle("width",o.at(0.,o.r),Point::new(-axis.y,axis.x))])
    }
    fn method_guides(&self,s:u32,v:&Value,method:Option<&Value>)->Result<Vec<(Point,Point)>>{
        let Some(m)=method else{return self.guide_lines(s,v);};
        let o=stadium(s,v)?;
        let raw:Oval=serde_json::from_value(v.clone())?;
        if let Some(g)=RoundedFrame::from_oval(raw).guides(rounded_mode(Some(m))){return Ok(g);}
        let x=(raw.end.x-raw.start.x).abs()/2.;let y=(raw.end.y-raw.start.y).abs()/2.;
        if !free(m){return Ok(box_guides(o.center,x,y,crate::boundaries::enabled(m)));}
        Ok(vec![(if diameter(m){Point::new(o.center.x-x,o.center.y)}else{o.center},Point::new(o.center.x+x,o.center.y)),(o.center,Point::new(o.center.x,o.center.y+y))])
    }
    fn guide_lines(&self,s:u32,v:&Value)->Result<Vec<(Point,Point)>>{
        let o=stadium(s,v)?;Ok(vec![(o.at(-o.half-o.r,0.),o.at(o.half+o.r,0.)),(o.at(0.,-o.r),o.at(0.,o.r))])
    }
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        let o=stadium(s,v)?;
        let axis=if o.vertical{Point::new(0.,1.)}else{Point::new(1.,0.)};
        let frame=Transform::axis_frame(o.center,axis).ok_or("invalid oval")?;
        let q=frame.rigid_local(p);
        let (major,minor)=match key{"length"=>(q.x.abs(),o.r),"width"=>(o.half+o.r,q.y.abs()),_=>return Err("unknown oval handle".into())};
        let (w,h)=if o.vertical{(minor,major)}else{(major,minor)};
        Ok(serde_json::to_value(Oval{start:Point::new(o.center.x-w,o.center.y-h),end:Point::new(o.center.x+w,o.center.y+h)})?)
    }
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    r.add(ObjectContribution(Box::new(EllipseType)))?;
    r.add(ToolContribution(Box::new(ConstructionTool(EllipseType))))?;
    r.add(ObjectContribution(Box::new(OvalType)))?;
    r.add(ToolContribution(Box::new(ConstructionTool(OvalType))))?;
    canvas_core::register_reference(r,||EllipseType,"phenix.geometry.guide.ellipse","phenix.geometry.construct.ellipse","Construct ellipse")?;
    canvas_core::register_reference(r,||OvalType,"phenix.geometry.guide.oval","phenix.geometry.construct.oval","Construct oval")
}

#[cfg(test)]
mod stable_feature_tests{
    use super::*;
    #[test]
    fn rounded_editing_modes_preserve_opposite_boundaries_and_local_axes()->Result<()>{
        let t=Transform::default();
        let check=|a:Point,b:Point|assert!((a-b).hypot()<1e-8,"{a:?} != {b:?}");
        let mode=|id:&str|serde_json::json!({"editing_representation":id});
        let e=Ellipse{center:Point::new(30.,40.),axis:Point::new(12.,16.),minor:8.};
        let original=serde_json::to_value(e)?;
        let frame=RoundedFrame::from_ellipse(e)?;
        let corners=mode("corners");
        let handles=EllipseType.representation_handles(1,&original,Some(&corners),t)?;
        check(handles[0].position,frame.at(-20.,-8.));
        check(handles[1].position,frame.at(20.,8.));
        let target=frame.at(30.,12.);
        let edited=EllipseType.edit_in_representation(1,&original,Some(&corners),t,"view-corner-b",target)?;
        let result=RoundedFrame::from_ellipse(ellipse(1,&edited)?)?;
        check(result.at(-result.x,-result.y),handles[0].position);
        check(result.at(result.x,result.y),target);
        assert!((result.x-25.).abs()<1e-8&&(result.y-10.).abs()<1e-8);
        let axes=mode("center-axes");
        let center=result.at(0.,0.);
        let moved=EllipseType.edit_in_representation(1,&edited,Some(&axes),t,"view-center",center+canvas_core::kurbo::Vec2::new(5.,7.))?;
        let moved=ellipse(1,&moved)?;
        check(moved.center,center+canvas_core::kurbo::Vec2::new(5.,7.));
        assert!((length(moved.axis)-25.).abs()<1e-8&&(moved.minor-10.).abs()<1e-8);
        // Vertical oval must use stable local axes, not a renumbered
        // major/minor frame, when changing aspect ratio.
        let oval=serde_json::to_value(Oval{start:Point::new(-5.,-20.),end:Point::new(5.,20.)})?;
        let sides=mode("four-boundaries");
        let controls=OvalType.representation_handles(1,&oval,Some(&sides),t)?;
        assert_eq!(controls.len(),4);check(controls[0].position,Point::new(-5.,0.));
        let edited=OvalType.edit_in_representation(1,&oval,Some(&sides),t,"view-right",Point::new(45.,0.))?;
        let result=RoundedFrame::from_oval(serde_json::from_value(edited.clone())?);
        check(result.at(-result.x,-result.y),Point::new(-5.,-20.));
        check(result.at(result.x,result.y),Point::new(45.,20.));
        assert!(!stadium(1,&edited)?.vertical);
        let moved=OvalType.edit_in_representation(1,&edited,Some(&axes),t,"view-center",Point::new(100.,100.))?;
        let result=RoundedFrame::from_oval(serde_json::from_value(moved)?);
        check(result.at(0.,0.),Point::new(100.,100.));
        assert_eq!((result.x,result.y),(25.,20.));
        Ok(())
    }
    #[test]
    fn oval_extrema_keep_local_axis_identity_across_aspect_change()->Result<()>{
        let wide=serde_json::to_value(Oval{start:Point::new(-20.,-5.),end:Point::new(20.,5.)})?;
        let tall=serde_json::to_value(Oval{start:Point::new(-5.,-20.),end:Point::new(5.,20.)})?;
        let feature=OvalType.capture_anchor(1,&wide,2)?.ok_or("missing stable anchor")?;
        assert_eq!(OvalType.evaluate_feature(1,&wide,&feature)?,Some(Point::new(20.,0.)));
        assert_eq!(OvalType.evaluate_feature(1,&tall,&feature)?,Some(Point::new(5.,0.)));
        // The oval now exposes a named, arc-length perimeter with a
        // positive-X seam. Its opposite point must stay on the local
        // negative-X extremum even when the major axis changes.
        let perimeter=OvalType.capture_curve(1,&wide,0,0.5)?.ok_or("missing oval perimeter")?;
        for (payload,x) in [(&wide,-20.),(&tall,-5.)]{
            let p=OvalType.evaluate_feature(1,payload,&perimeter)?.ok_or("missing perimeter point")?;
            assert!((p.x-x).abs()<1e-9&&p.y.abs()<1e-9);
        }
        Ok(())
    }
    #[test]
    fn oval_component_coordinates_survive_resizing_and_circle_transition()->Result<()>{
        let shape=|w:f64,h:f64|serde_json::to_value(Oval{start:Point::new(-w,-h),end:Point::new(w,h)});
        let wide=shape(20.,5.)?;
        let curve=stadium(1,&wide)?.perimeter()?;
        let t=curve.project(Point::new(7.5,5.),Transform::default()).unwrap().parameter;
        let coord=OvalType.capture_curve(1,&wide,0,t)?.ok_or("missing straight coordinate")?;
        assert_eq!(coord.coordinate["component"],"positive-y");
        for (w,h,expected) in [(40.,5.,Point::new(17.5,5.)),(5.,5.,Point::new(0.,5.)),(5.,20.,Point::new(0.,20.)),(20.,5.,Point::new(7.5,5.))]{
            let p=OvalType.evaluate_feature(1,&shape(w,h)?,&coord)?.ok_or("lost oval side")?;
            assert!((p-expected).hypot()<1e-8,"{p:?} != {expected:?}");
        }
        let q=Point::new(15.+5./2_f64.sqrt(),5./2_f64.sqrt());
        let t=curve.project(q,Transform::default()).unwrap().parameter;
        let coord=OvalType.capture_curve(1,&wide,0,t)?.unwrap();
        assert_eq!(coord.coordinate["component"],"arc-positive-x-positive-y");
        let tall=shape(5.,20.)?;
        let p=OvalType.evaluate_feature(1,&tall,&coord)?.unwrap();
        let expected=Point::new(5./2_f64.sqrt(),15.+5./2_f64.sqrt());
        assert!((p-expected).hypot()<1e-8);
        Ok(())
    }
    #[test]
    fn ellipse_perimeter_coordinate_survives_axis_edit()->Result<()>{
        let a=serde_json::to_value(Ellipse{center:Point::new(0.,0.),axis:Point::new(20.,0.),minor:5.})?;
        let b=serde_json::to_value(Ellipse{center:Point::new(0.,0.),axis:Point::new(30.,0.),minor:10.})?;
        let feature=EllipseType.capture_curve(1,&a,0,0.25)?.ok_or("missing perimeter")?;
        let p=EllipseType.evaluate_feature(1,&b,&feature)?.ok_or("missing point")?;
        assert!(p.x.abs()<1e-9&&(p.y-10.).abs()<1e-9);
        Ok(())
    }
}

#[cfg(test)]
mod oval_arrangement_tests{
    use super::*;
    #[test]
    fn stadium_perimeter_is_named_and_continuous_across_axis_change(){
        let center=Point::new(0.,0.);
        let shapes=[Stadium{center,half:0.00001,r:20.,vertical:false},
            Stadium{center,half:0.,r:20.,vertical:false},
            Stadium{center,half:0.00001,r:20.,vertical:true}];
        assert_eq!(OvalType.curve_names(),&["perimeter"]);
        let circle=shapes[1].perimeter().unwrap();
        for c in shapes{
            let curve=c.perimeter().unwrap();
            assert!((curve.point_at(0.)-Point::new(if c.vertical{c.r}else{c.r+c.half},0.)).hypot()<1e-8);
            for i in 0..64{
                let t=i as f64/64.;
                assert!((curve.point_at(t)-circle.point_at(t)).hypot()<0.0001);
                assert!((curve.point_at(t)-curve.point_at(t+1./64.)).hypot()>0.1);
                let hit=curve.project(curve.point_at(t),Transform::default()).unwrap();
                assert!(hit.distance<1e-8);
            }
        }
    }
}
