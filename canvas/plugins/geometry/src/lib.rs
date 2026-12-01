use canvas_core::{Color, ObjectType, PathCommand, Point, Primitive, Result, Stroke, Capture, Construction, ConstructionTool, ObjectDraft, PayloadEditing, CanvasControl};
use serde::{Deserialize, Serialize};
use serde_json::Value;
mod straight;
mod rounded;
mod boundaries;
mod calibration;
mod point;
mod angle;
mod regions;
pub use regions::{SEGMENT_TOOL,AREA_TOOL,FILL_TOOL,OUTLINE_TOOL};
pub use angle::ANGLE_TOOL;
pub use point::POINT_TOOL;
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
    fn geometry(&self)->Option<&dyn canvas_core::GeometryProvider> { Some(self) }
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn id(&self) -> &'static str { TYPE }
    fn equivalent_geometry_source_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.circle")}
    fn apply_source_geometry(&self,s:u32,_payload:&Value,source_type:&str,source_schema:u32,source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.geometry.guide.circle"{return Ok(None);}
        let circle=decode(source_schema,source)?;
        let payload=serde_json::to_value(circle)?;
        self.validate(s,&payload)?;
        Ok(Some(payload))
    }
    fn edit_source_geometry(&self,s:u32,edited:&Value,source_type:&str,source_schema:u32,_source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.geometry.guide.circle"||source_schema!=1{return Ok(None);}
        Ok(Some(serde_json::to_value(decode(s,edited)?)?))
    }
    fn present(&self,s:canvas_core::PresentationSubject<'_>,out:&mut canvas_core::Presentation)->Result<()>{
        let c=decode(s.schema,s.payload)?;let a=s.transform.apply(c.center);let b=s.transform.apply(Point::new(c.center.x+c.radius,c.center.y));out.measurement_origin=Some(a);
        out.distance(a,b,"R ",Point::new(b.y-a.y,a.x-b.x));Ok(())
    }
    fn validate(&self, schema: u32, payload: &Value) -> Result<()> { decode(schema, payload).map(|_| ()) }
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        let c = decode(schema, payload)?;
        let r = c.radius; let k = r * 0.5522847498307936;
        let p = |x,y| Point::new(c.center.x+x,c.center.y+y);
        out.push(Primitive::Path { commands: vec![PathCommand::Move(p(r,0.)),PathCommand::Cubic(p(r,k),p(k,r),p(0.,r)),PathCommand::Cubic(p(-k,r),p(-r,k),p(-r,0.)),PathCommand::Cubic(p(-r,-k),p(-k,-r),p(0.,-r)),PathCommand::Cubic(p(k,-r),p(r,-k),p(r,0.)),PathCommand::Close], fill: None, stroke: Some(Stroke { color: Color(36,107,93), width: 2., opacity: 1. }) });
        Ok(())
    }
}
impl Construction for CircleType{
    fn scenario_position_only(&self)->bool{true}
    fn linked_reference_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.circle")}
    fn attachment_handles(&self,s:&Value)->Vec<(usize,&'static str)>{if s["circle_method"].as_str().is_none_or(|v|v=="radius"){vec![(0,"center")]}else{vec![]}}
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Circle"}
    fn icon(&self)->Option<&'static str>{Some("M 12 3 C 17 3 21 7 21 12 C 21 17 17 21 12 21 C 7 21 3 17 3 12 C 3 7 7 3 12 3 Z")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"})}
    fn outline_color(&self)->Option<[u8;3]>{Some([36,107,93])}
    fn representations(&self)->Vec<(&'static str,Value)>{
        ["radius","diameter","three_points"].into_iter().zip(["Radius","Diameter","Three points"]).map(|(id,label)|(label,serde_json::json!({"circle_method":id}))).collect()
    }
    fn representation_icons(&self)->Vec<canvas_core::ChoiceIcon>{
        const C:&str="M 21 12 A 9 9 0 1 0 3 12 A 9 9 0 1 0 21 12 Z";
        [ "M 12 12 H 21 M 12 12 h .01 M 21 12 h .01",
          "M 3 12 H 21 M 3 12 h .01 M 21 12 h .01",
          "M 12 3 h .01 M 4.2 16.5 h .01 M 19.8 16.5 h .01"
        ].into_iter().map(|accent|canvas_core::ChoiceIcon{path:C,accent:Some(accent)}).collect()
    }
    fn construction_parameters(&self)->Vec<canvas_core::Parameter>{
        vec![canvas_core::Parameter::choice("circle_method","Construction method",serde_json::json!("radius"),
            self.representations().into_iter().map(|(label,v)|(label,v["circle_method"].clone())).collect())]
    }
    fn capture_parameters(&self)->Vec<canvas_core::Parameter>{
        let mut length=canvas_core::SnapProperty::length();
        length.label="Radius / diameter";
        canvas_core::property_snap_parameters(vec![length],"off")
    }
    fn capture_mapping(&self,index:usize,p:&[Point],s:&Value,format:canvas_core::MeasurementFormat)->Option<canvas_core::CaptureSnap>{
        (index==1&&s["circle_method"]!="three_points").then(||p.first().copied()).flatten()
            .map(|origin|canvas_core::CaptureSnap::radial(origin,format))
    }
    fn captures(&self,s:&Value)->&'static [Capture]{
        if s["circle_method"]=="three_points"{&[Capture::Point,Capture::Point,Capture::Point]}else{&[Capture::Endpoints]}
    }
    fn scenario_points(&self,s:&Value)->Option<Vec<Point>>{
        Some(if s["circle_method"]=="three_points"{vec![Point::new(100.,50.),Point::new(150.,100.),Point::new(100.,150.)]}else{vec![Point::new(40.,40.),Point::new(100.,70.)]})
    }
    fn capture_hint(&self,step:usize,s:&Value)->Option<&'static str>{
        Some(match s["circle_method"].as_str(){
            Some("diameter")=>"Drag between opposite points",
            Some("three_points")=>["Choose first circumference point","Choose second circumference point","Choose third circumference point"][step.min(2)],
            _=>"Drag center to radius",
        })
    }
    fn build(&self,p:&[Point],s:&Value)->Result<ObjectDraft>{
        let a=p[0];let b=p[1];
        let center=match s["circle_method"].as_str(){
            Some("diameter")=>Point::new(a.x/2.+b.x/2.,a.y/2.+b.y/2.),
            Some("three_points")=>{
                let c=p[2];let x=b.x-a.x;let y=b.y-a.y;let u=c.x-a.x;let v=c.y-a.y;
                let d=2.*(x*v-y*u);let q=x*x+y*y;let w=u*u+v*v;
                if d.abs()<=1e-12*q.max(w){return Err("circle points must not be collinear".into());}
                Point::new(a.x+(q*v-w*y)/d,a.y+(x*w-u*q)/d)
            },
            _=>a,
        };
        let radius=if s["circle_method"]=="three_points"{(a.x-center.x).hypot(a.y-center.y)}else{(b.x-center.x).hypot(b.y-center.y)};
        Ok(ObjectDraft::local(serde_json::to_value(Circle{center,radius})?))
    }
    fn capture_guides(&self,p:&[Point],s:&Value,v:canvas_core::Viewport)->Option<Vec<Primitive>>{
        if p.is_empty(){return None;}
        let mut commands=vec![];
        let r=2./v.scale;
        for a in p{commands.extend([PathCommand::Move(Point::new(a.x-r,a.y)),PathCommand::Line(Point::new(a.x+r,a.y)),PathCommand::Move(Point::new(a.x,a.y-r)),PathCommand::Line(Point::new(a.x,a.y+r))]);}
        if p.len()>=2&&s["circle_method"]!="three_points"{commands.extend([PathCommand::Move(p[0]),PathCommand::Line(p[1])]);}
        Some(vec![Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.5/v.scale,opacity:1.})}])
    }
}
impl PayloadEditing for CircleType{
    fn apply_geometry_points(&self,s:u32,v:&Value,points:&std::collections::BTreeMap<String,Point>)->Result<Option<Value>>{
        let mut c=decode(s,v)?;
        for (key,&p) in points{if key=="center"{c.center=p;}else{return Err("unknown circle attachment".into());}}
        Ok(Some(serde_json::to_value(c)?))
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let c=decode(s,v)?;
        Ok(vec![CanvasControl::handle("radius",Point::new(c.center.x+c.radius,c.center.y))])
    }
    fn guide_lines(&self,s:u32,v:&Value)->Result<Vec<(Point,Point)>>{
        let c=decode(s,v)?;Ok(vec![(c.center,Point::new(c.center.x+c.radius,c.center.y))])
    }
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        let mut c=decode(s,v)?;
        if key!="radius"{return Err("unknown circle handle".into());}
        c.radius=(p.x-c.center.x).hypot(p.y-c.center.y);
        Ok(serde_json::to_value(c)?)
    }
}
pub struct GeometryPlugin;
impl phenix_plugin::PluginInstance for GeometryPlugin {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        into.add(canvas_core::ObjectContribution(Box::new(CircleType)))?;
        into.add(canvas_core::ToolContribution(Box::new(ConstructionTool(CircleType))))?;
        canvas_core::register_reference(into,||CircleType,"phenix.geometry.guide.circle","phenix.geometry.construct.circle","Construct circle")?;
        straight::register(into)?;
        rounded::register(into)?;
        calibration::register(into)?;
        point::register(into)?;
        angle::register(into)?;
        regions::register(into)?;
        into.add(canvas_core::Workspace::new("phenix.geometry.technical", "Technical", &[TOOL,rounded::ELLIPSE_TOOL,rounded::OVAL_TOOL,straight::LINE_TOOL,straight::RECT_TOOL]))?;
        Ok(())
    }
}

impl canvas_core::Curve for Circle {
    fn closed(&self)->bool{true}
    fn traversal_property(&self,id:&str,start:f64,end:f64,t:canvas_core::Transform,format:canvas_core::MeasurementFormat)->Option<f64>{
        if id=="length"{return Some(self.arc_length(start,end,t)/format.document_units_per_unit);}
        let [a,b,c,d,_,_]=t.0;let u=a.hypot(b);let v=c.hypot(d);
        let uniform=u>0.&&(u-v).abs()<=1e-10*u.max(v)&&(a*c+b*d).abs()<=1e-10*u*v;
        (id=="angle"&&uniform).then_some((end-start).abs()*360.)
    }
    fn arc_length(&self,start:f64,end:f64,t:canvas_core::Transform)->f64{
        let [a,b,c,d,_,_]=t.0;let u=a.hypot(b);let v=c.hypot(d);
        if u>0.&&(u-v).abs()<=1e-10*u.max(v)&&(a*c+b*d).abs()<=1e-10*u*v{
            self.radius*u*(end-start).abs()*std::f64::consts::TAU
        }else{canvas_core::curve_length(self,start,end,t)}
    }
    fn traversal_details(&self,start:f64,end:f64,t:canvas_core::Transform,view:canvas_core::Viewport,out:&mut canvas_core::Presentation){
        use canvas_core::{Quantity,Curve};
        let at=|u:f64|t.apply(self.point_at(u));let center=t.apply(self.center);let mid=at((start+end)/2.);let radial=Point::new(mid.x-center.x,mid.y-center.y);
        let [a,b,c,d,_,_]=t.0;let u=a.hypot(b);let v=c.hypot(d);
        let uniform=u>0.&&(u-v).abs()<=1e-10*u.max(v)&&(a*c+b*d).abs()<=1e-10*u*v;
        let sweep=(end-start).abs()*std::f64::consts::TAU;
        let len=if uniform{self.radius*u*sweep}else{canvas_core::curve_length(self,start,end,t)};
        out.measure(Quantity::Length(len),"",mid,radial,18.);
        if uniform&&sweep>1e-6{
            let r=self.radius*u;let inner=(22./view.scale).min(r*0.35);let label_r=(inner+11./view.scale).min(r*0.75);
            let to=|p:Point,r:f64|Point::new(center.x+(p.x-center.x)*r/(self.radius*u),center.y+(p.y-center.y)*r/(self.radius*u));
            out.measure(Quantity::Angle(sweep),"",to(mid,label_r),Point::new(0.,0.),0.);
            let a=at(start);let b=at(end);let mut commands=vec![PathCommand::Move(a),PathCommand::Line(center),PathCommand::Line(b),PathCommand::Move(to(a,inner))];
            let n=(sweep*16.).ceil().clamp(2.,512.) as usize;for i in 1..=n{commands.push(PathCommand::Line(to(at(start+(end-start)*i as f64/n as f64),inner)));}
            out.guides.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1./view.scale,opacity:0.7})});
        }
    }
    fn point_at(&self,t:f64)->Point {
        let angle=t*std::f64::consts::TAU;
        Point::new(self.center.x+self.radius*angle.cos(),self.center.y+self.radius*angle.sin())
    }
    fn project(&self,query:Point,transform:canvas_core::Transform)->Option<canvas_core::Projection> {
        let [a,b,c,d,_,_]=transform.0;
        let u=a.hypot(b); let v=c.hypot(d);
        // Exact for translation/rotation/reflection/uniform scaling.
        if u>0. && (u-v).abs()<=1e-10*u.max(v) && (a*c+b*d).abs()<=1e-10*u*v {
            let center=transform.apply(self.center);
            let dx=query.x-center.x; let dy=query.y-center.y;
            let length=dx.hypot(dy);
            let r=self.radius*u;
            let p=if length>0. { Point::new(center.x+dx/length*r,center.y+dy/length*r) } else { Point::new(center.x+r,center.y) };
            let local=transform.inverse()?.apply(p);let parameter=((local.y-self.center.y).atan2(local.x-self.center.x)/std::f64::consts::TAU).rem_euclid(1.);
            Some(canvas_core::Projection::new(p,query,parameter))
        } else { canvas_core::sampled_projection(self,query,transform) }
    }
}
impl canvas_core::GeometryProvider for CircleType {
    fn anchor_names(&self)->&[&str]{&["center","positive-x","negative-x","positive-y","negative-y"]}
    fn curve_names(&self)->&[&str]{&["circumference"]}
    fn snap_bounds(&self,s:u32,p:&Value)->Result<Option<[f64;4]>>{
        let c=decode(s,p)?;let r=c.radius;Ok(Some([c.center.x-r,c.center.y-r,c.center.x+r,c.center.y+r]))
    }
    fn anchors(&self,schema:u32,payload:&Value)->Result<Vec<Point>> {
        let c=decode(schema,payload)?;
        Ok(vec![c.center,Point::new(c.center.x+c.radius,c.center.y),Point::new(c.center.x-c.radius,c.center.y),Point::new(c.center.x,c.center.y+c.radius),Point::new(c.center.x,c.center.y-c.radius)])
    }
    fn curves(&self,schema:u32,payload:&Value)->Result<Vec<Box<dyn canvas_core::Curve>>> { Ok(vec![Box::new(decode(schema,payload)?)]) }
}
