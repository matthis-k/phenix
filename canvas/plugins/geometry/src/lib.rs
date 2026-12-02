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
/// Construction parameters survive independently of the supporting circle.
/// Formula-defined circles need no captured definition. For constructed
/// circles center/radius are the validated materialized mathematical view.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag="method",rename_all="snake_case")]
enum CircleDefinition{
    Radius{point:Point},
    Diameter{first:Point,second:Point},
    ThreePoints{first:Point,second:Point,third:Point},
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Circle {
    pub center: Point,
    pub radius: f64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    definition:Option<CircleDefinition>,
}
impl Circle{
    fn from_definition(center:Point,definition:CircleDefinition)->Result<Self>{
        let (center,radius)=match &definition{
            CircleDefinition::Radius{point}=>(center,(*point-center).hypot()),
            CircleDefinition::Diameter{first,second}=>{
                let center=Point::new(first.x/2.+second.x/2.,first.y/2.+second.y/2.);
                (center,(*first-center).hypot())
            },
            CircleDefinition::ThreePoints{first,second,third}=>{
                let a=*first;let b=*second-a;let c=*third-a;
                let d=2.*(b.x*c.y-b.y*c.x);let q=b.hypot2();let w=c.hypot2();
                if !d.is_finite()||d.abs()<=1e-12*q.max(w){return Err("circle points must not be collinear".into());}
                let center=Point::new(a.x+(q*c.y-w*b.y)/d,a.y+(b.x*w-c.x*q)/d);
                (center,(a-center).hypot())
            }
        };
        let c=Self{center,radius,definition:Some(definition)};
        c.validate_math()?;Ok(c)
    }
    fn validate_math(&self)->Result<()>{
        if !self.center.x.is_finite()||!self.center.y.is_finite()||!self.radius.is_finite()||self.radius<=0.||
            ![self.center.x+self.radius,self.center.x-self.radius,self.center.y+self.radius,self.center.y-self.radius].iter().all(|v|v.is_finite()){
            return Err("invalid circle".into());
        }
        Ok(())
    }
    fn defining_points(&self)->Vec<(&'static str,Point)>{
        match &self.definition{
            Some(CircleDefinition::Radius{point})=>vec![("radius",*point)],
            Some(CircleDefinition::Diameter{first,second})=>vec![("radius",*first),("point-2",*second)],
            Some(CircleDefinition::ThreePoints{first,second,third})=>vec![("radius",*first),("point-2",*second),("point-3",*third)],
            None=>vec![("radius",Point::new(self.center.x+self.radius,self.center.y))],
        }
    }
    fn with_points(&self,points:&std::collections::BTreeMap<String,Point>)->Result<Self>{
        let get=|key:&str,old:Point|points.get(key).copied().unwrap_or(old);
        let allowed=self.defining_points();
        let allows_center=matches!(self.definition.as_ref(),None|Some(CircleDefinition::Radius{..}));
        if points.keys().any(|key|!(key=="center"&&allows_center)&&!allowed.iter().any(|(name,_)|*name==key.as_str())){
            return Err("unknown circle attachment".into());
        }
        let center=get("center",self.center);
        let definition=match &self.definition{
            Some(CircleDefinition::Diameter{first,second})=>CircleDefinition::Diameter{first:get("radius",*first),second:get("point-2",*second)},
            Some(CircleDefinition::ThreePoints{first,second,third})=>CircleDefinition::ThreePoints{
                first:get("radius",*first),second:get("point-2",*second),third:get("point-3",*third)},
            _=>{
                // An unconstrained radius point follows its center.
                // A bound radius point instead determines the new radius.
                let old=allowed[0].1;
                let point=get("radius",old+(center-self.center));
                if self.definition.is_none()&&!points.contains_key("radius"){
                    let c=Self{center,radius:self.radius,definition:None};
                    c.validate_math()?;return Ok(c);
                }
                CircleDefinition::Radius{point}
            }
        };
        Self::from_definition(center,definition)
    }
}
fn decode(schema: u32, value: &Value) -> Result<Circle> {
    if schema != 1 { return Err("unsupported circle schema".into()); }
    let c: Circle = serde_json::from_value(value.clone())?;
    c.validate_math()?;
    if let Some(definition)=&c.definition{
        let derived=Circle::from_definition(c.center,definition.clone())?;
        let scale=c.radius.max(derived.radius).max(1.);
        if (c.center-derived.center).hypot()>1e-9*scale||(c.radius-derived.radius).abs()>1e-9*scale{
            return Err("circle definition and mathematical view disagree".into());
        }
        return Ok(derived);
    }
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
        let c=decode(s.schema,s.payload)?;let a=s.transform.apply(c.center);let b=s.transform.apply(c.defining_points()[0].1);out.measurement_origin=Some(a);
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
    fn intersection_point_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.point")}
    fn attachment_handles(&self,s:&Value)->Vec<(usize,&'static str)>{
        match s["circle_method"].as_str(){
            Some("diameter")=>vec![(0,"radius"),(1,"point-2")],
            Some("three_points")=>vec![(0,"radius"),(1,"point-2"),(2,"point-3")],
            _=>vec![(0,"center"),(1,"radius")],
        }
    }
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
        let a=*p.first().ok_or("missing first circle point")?;
        let b=*p.get(1).ok_or("missing second circle point")?;
        let definition=match s["circle_method"].as_str(){
            Some("diameter")=>CircleDefinition::Diameter{first:a,second:b},
            Some("three_points")=>CircleDefinition::ThreePoints{first:a,second:b,third:*p.get(2).ok_or("missing third circle point")?},
            _=>CircleDefinition::Radius{point:b},
        };
        Ok(ObjectDraft::local(serde_json::to_value(Circle::from_definition(a,definition)?)?))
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
        Ok(Some(serde_json::to_value(decode(s,v)?.with_points(points)?)?))
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let c=decode(s,v)?;
        Ok(c.defining_points().into_iter().map(|(key,p)|CanvasControl::handle(key,p)).collect())
    }
    fn guide_lines(&self,s:u32,v:&Value)->Result<Vec<(Point,Point)>>{
        let c=decode(s,v)?;
        Ok(match &c.definition{
            Some(CircleDefinition::Diameter{first,second})=>vec![(*first,*second)],
            _=>c.defining_points().into_iter().map(|(_,p)|(c.center,p)).collect(),
        })
    }
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        Ok(serde_json::to_value(decode(s,v)?.with_points(&std::collections::BTreeMap::from([(key.to_owned(),p)]))?)?)
    }
}
pub struct GeometryPlugin;
impl phenix_plugin::PluginInstance for GeometryPlugin {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        use canvas_core::{IntersectionContribution,LineEquation,LineLineSolver,AffineParametric,ConicEquation,AffineConicSolver};
        into.add(IntersectionContribution::typed::<LineEquation,LineEquation,_>("phenix.math.line-line",100,LineLineSolver))?;
        into.add(IntersectionContribution::typed::<AffineParametric,ConicEquation,_>("phenix.math.affine-conic",100,AffineConicSolver))?;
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

impl Circle{
    fn perimeter(&self)->canvas_core::EllipticArc{
        canvas_core::EllipticArc::circular(self.center,self.radius,0.,std::f64::consts::TAU).expect("validated circle")
    }
}
impl canvas_core::Curve for Circle {
    fn closed(&self)->bool{true}
    fn mathematical_views(&self,t:canvas_core::Transform,out:&mut canvas_core::RepresentationSet){
        canvas_core::Curve::mathematical_views(&self.perimeter(),t,out);
    }
    fn implicit_equation(&self,t:canvas_core::Transform)->Option<Box<dyn canvas_core::ImplicitEquation>>{
        canvas_core::Curve::implicit_equation(&self.perimeter(),t)
    }
    fn traversal_property(&self,id:&str,start:f64,end:f64,t:canvas_core::Transform,format:canvas_core::MeasurementFormat)->Option<f64>{
        if id=="length"{return Some(self.arc_length(start,end,t)/format.document_units_per_unit);}
        let [a,b,c,d,_,_]=t.0;let u=a.hypot(b);let v=c.hypot(d);
        let uniform=u>0.&&(u-v).abs()<=1e-10*u.max(v)&&(a*c+b*d).abs()<=1e-10*u*v;
        (id=="angle"&&uniform).then_some((end-start).abs()*360.)
    }
    fn arc_length(&self,start:f64,end:f64,t:canvas_core::Transform)->f64{
        canvas_core::Curve::arc_length(&self.perimeter(),start,end,t)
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
        canvas_core::Curve::point_at(&self.perimeter(),t)
    }
    fn project(&self,query:Point,transform:canvas_core::Transform)->Option<canvas_core::Projection> {
        canvas_core::Curve::project(&self.perimeter(),query,transform)
    }
}
impl canvas_core::GeometryProvider for CircleType {
    fn anchor_names(&self)->&[&str]{&["center","positive-x","negative-x","positive-y","negative-y","radius","point-2","point-3"]}
    fn curve_names(&self)->&[&str]{&["circumference"]}
    fn snap_bounds(&self,s:u32,p:&Value)->Result<Option<[f64;4]>>{
        let c=decode(s,p)?;let r=c.radius;Ok(Some([c.center.x-r,c.center.y-r,c.center.x+r,c.center.y+r]))
    }
    fn anchors(&self,schema:u32,payload:&Value)->Result<Vec<Point>> {
        let c=decode(schema,payload)?;
        let mut anchors=vec![c.center,Point::new(c.center.x+c.radius,c.center.y),Point::new(c.center.x-c.radius,c.center.y),Point::new(c.center.x,c.center.y+c.radius),Point::new(c.center.x,c.center.y-c.radius)];
        anchors.extend(c.defining_points().into_iter().map(|(_,p)|p));
        Ok(anchors)
    }
    fn curves(&self,schema:u32,payload:&Value)->Result<Vec<Box<dyn canvas_core::Curve>>> { Ok(vec![Box::new(decode(schema,payload)?)]) }
}


#[cfg(test)]
mod circle_definition_tests{
    use super::*;
    use canvas_core::GeometryProvider;
    use std::collections::BTreeMap;
    use serde_json::json;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn close(a:Point,b:Point){assert!((a-b).hypot()<1e-8,"{a:?} != {b:?}");}
    #[test]
    fn captured_radius_point_survives_center_and_radius_edits()->Result<()>{
        let t=CircleType;
        let draft=t.build(&[p(10.,20.),p(13.,24.)],&json!({"circle_method":"radius"}))?;
        let point=t.capture_anchor(1,&draft.payload,5)?.ok_or("missing radius anchor")?;
        close(t.evaluate_feature(1,&draft.payload,&point)?.unwrap(),p(13.,24.));
        close(t.handles(1,&draft.payload)?[0].position,p(13.,24.));
        let moved=t.apply_geometry_points(1,&draft.payload,&BTreeMap::from([("center".into(),p(20.,40.))]))?.unwrap();
        close(t.evaluate_feature(1,&moved,&point)?.unwrap(),p(23.,44.));
        assert_eq!(decode(1,&moved)?.radius,5.);
        let bound=t.apply_geometry_points(1,&moved,&BTreeMap::from([("center".into(),p(25.,40.)),("radius".into(),p(25.,50.))]))?.unwrap();
        close(t.evaluate_feature(1,&bound,&point)?.unwrap(),p(25.,50.));
        assert_eq!(decode(1,&bound)?.radius,10.);
        let edited=t.edit(1,&bound,"radius",p(19.,48.))?;
        close(t.evaluate_feature(1,&edited,&point)?.unwrap(),p(19.,48.));
        Ok(())
    }
    #[test]
    fn diameter_and_three_point_definitions_retain_every_capture()->Result<()>{
        let t=CircleType;
        for (method,points) in [("diameter",vec![p(10.,10.),p(18.,16.)]),("three_points",vec![p(10.,10.),p(18.,16.),p(10.,20.)])]{
            let draft=t.build(&points,&json!({"circle_method":method}))?;
            for (i,&p) in points.iter().enumerate(){
                let feature=t.capture_anchor(1,&draft.payload,5+i)?.unwrap();
                close(t.evaluate_feature(1,&draft.payload,&feature)?.unwrap(),p);
                close(t.handles(1,&draft.payload)?[i].position,p);
            }
            let edited=t.edit(1,&draft.payload,"radius",p(9.,10.))?;
            let circle=decode(1,&edited)?;
            for (_,point) in circle.defining_points(){assert!(((point-circle.center).hypot()-circle.radius).abs()<1e-8);}
            close(circle.defining_points()[0].1,p(9.,10.));
            for (i,&point) in points.iter().enumerate().skip(1){close(circle.defining_points()[i].1,point);}
        }
        Ok(())
    }
}
