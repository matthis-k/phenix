mod arcs;
mod quadrilateral;
mod polygon;
mod polygon_equal;
pub use polygon::{FREE as POLYGON_FREE_TOOL,REGULAR as REGULAR_POLYGON_TOOL,EQUAL as EQUAL_POLYGON_TOOL};
mod fill_paint;
use canvas_core::{Color, ObjectType, PathCommand, Point, Primitive, Result, Stroke, Capture, Construction, ConstructionTool, ObjectDraft, PayloadEditing, CanvasControl};
use serde::{Deserialize, Serialize};
use serde_json::Value;
mod straight;
mod rounded;
mod boundaries;
mod bezier;
mod bezier_chain;
mod calibration;
mod point;
mod angle;
mod regions;
mod symmetry;
pub use symmetry::TOOL as SYMMETRY_TOOL;
pub use regions::{SEGMENT_TOOL,AREA_TOOL,FILL_TOOL,OUTLINE_TOOL};
pub use angle::ANGLE_TOOL;
pub use point::POINT_TOOL;
pub use bezier::TOOL as BEZIER_TOOL;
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
    /// Optional edited three-point view for circles constructed by another
    /// method. Angles are relative to the retained first circumference
    /// point, so alternate views remain synchronized after geometry edits.
    /// No storage is allocated merely by displaying or selecting a view.
    #[serde(default,skip_serializing_if="Option::is_none")]
    three_point_angles:Option<[f64;2]>,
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
        let c=Self{center,radius,definition:Some(definition),three_point_angles:None};
        c.validate_math()?;Ok(c)
    }
    fn validate_math(&self)->Result<()>{
        if !self.center.x.is_finite()||!self.center.y.is_finite()||!self.radius.is_finite()||self.radius<=0.||
            ![self.center.x+self.radius,self.center.x-self.radius,self.center.y+self.radius,self.center.y-self.radius].iter().all(|v|v.is_finite()){
            return Err("invalid circle".into());
        }
        if self.three_point_angles.is_some_and(|angles|angles.iter().any(|a|!a.is_finite())){
            return Err("invalid three-point editing coordinates".into());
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
    /// Initialization policy: prefer actual captured coordinates. Only
    /// circles with no captured direction use the local positive X axis.
    fn first_point(&self)->Point{
        match &self.definition{
            Some(CircleDefinition::Radius{point})=>*point,
            Some(CircleDefinition::Diameter{first,..}|CircleDefinition::ThreePoints{first,..})=>*first,
            None=>Point::new(self.center.x+self.radius,self.center.y),
        }
    }
    fn diameter_points(&self)->[Point;2]{
        if let Some(CircleDefinition::Diameter{first,second})=&self.definition{
            return [*first,*second];
        }
        let first=self.first_point();
        [first,self.center-(first-self.center)]
    }
    fn angle_point(&self,offset:f64)->Point{
        let d=self.first_point()-self.center;
        let angle=d.y.atan2(d.x)+offset;
        self.center+canvas_core::kurbo::Vec2::new(angle.cos(),angle.sin())*self.radius
    }
    fn three_points(&self)->[Point;3]{
        if let Some(CircleDefinition::ThreePoints{first,second,third})=&self.definition{
            return [*first,*second,*third];
        }
        // A missing view is initialized lazily with the best-conditioned
        // symmetric layout. Previously edited relative angles take priority.
        const DEFAULT_ANGLES:[f64;2]=[std::f64::consts::TAU/3.,2.*std::f64::consts::TAU/3.];
        let [a,b]=self.three_point_angles.unwrap_or(DEFAULT_ANGLES);
        [self.first_point(),self.angle_point(a),self.angle_point(b)]
    }
    /// Recompute the supporting circle while preserving original capture
    /// identities and their angular relations. The first captured point
    /// is shared by all editing views, not replaced by a cardinal point.
    fn reframe(&self,center:Point,first:Point)->Result<Self>{
        let old=self.first_point()-self.center;let new=first-center;
        let radius=new.hypot();
        if !radius.is_finite()||radius<=0.{return Err("invalid circle radius".into());}
        let a=old/old.hypot();let b=new/radius;
        let cosine=a.dot(b);let sine=a.x*b.y-a.y*b.x;
        let map=|p:Point|{
            let d=(p-self.center)/self.radius;
            center+canvas_core::kurbo::Vec2::new(d.x*cosine-d.y*sine,d.x*sine+d.y*cosine)*radius
        };
        let definition=match &self.definition{
            Some(CircleDefinition::Diameter{..})=>CircleDefinition::Diameter{first,second:center-(first-center)},
            Some(CircleDefinition::ThreePoints{second,third,..})=>CircleDefinition::ThreePoints{first,second:map(*second),third:map(*third)},
            _=>CircleDefinition::Radius{point:first},
        };
        let mut next=Self::from_definition(center,definition)?;
        next.three_point_angles=self.three_point_angles;
        next.validate_math()?;Ok(next)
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
                    let c=Self{center,radius:self.radius,definition:None,three_point_angles:self.three_point_angles};
                    c.validate_math()?;return Ok(c);
                }
                CircleDefinition::Radius{point}
            }
        };
        let mut next=Self::from_definition(center,definition)?;
        next.three_point_angles=self.three_point_angles;
        next.validate_math()?;Ok(next)
    }
}
fn decode(schema: u32, value: &Value) -> Result<Circle> {
    if schema != 1 { return Err("unsupported circle schema".into()); }
    let c: Circle = serde_json::from_value(value.clone())?;
    c.validate_math()?;
    if let Some(definition)=&c.definition{
        let mut derived=Circle::from_definition(c.center,definition.clone())?;
        derived.three_point_angles=c.three_point_angles;
        derived.validate_math()?;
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
    fn erasable_outline(&self)->bool{true}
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
fn square_method(s:&Value)->bool{
    matches!(s["circle_method"].as_str(),Some("square_diagonal"|"square_bounds"))
}
impl Construction for CircleType{
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn confirm_required(&self,s:&Value)->bool{s["circle_method"]=="square_bounds"}
    fn draft_controls(&self,p:&[Point],s:&Value,v:canvas_core::Viewport)->Vec<CanvasControl>{
        if self.confirm_required(s){boundaries::square_controls(p,v)}else{vec![]}
    }
    fn edit_draft(&self,p:&[Point],key:&str,d:Point,s:&Value)->Result<Vec<Point>>{
        if self.confirm_required(s){boundaries::edit_square(p,key,d)}else{Err("unknown circle draft control".into())}
    }
    fn scenario_position_only(&self)->bool{true}
    fn linked_reference_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.circle")}
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Circle"}
    fn icon(&self)->Option<&'static str>{Some("M 20 12 A 8 8 0 1 1 4 12 A 8 8 0 1 1 20 12 Z")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"})}
    fn offers_solid_fill(&self)->bool{true}
    fn outline_color(&self)->Option<[u8;3]>{Some([36,107,93])}
    fn representations(&self)->Vec<(&'static str,Value)>{
        ["radius","diameter","three_points","square_diagonal","square_bounds"].into_iter().zip(["Radius","Diameter","Three points","Quick diagonal","Boundaries"]).map(|(id,label)|(label,serde_json::json!({"circle_method":id}))).collect()
    }
    fn representation_icons(&self)->Vec<canvas_core::ChoiceIcon>{
        const C:&str="M 20 12 A 8 8 0 1 1 4 12 A 8 8 0 1 1 20 12 Z";
        [ "M 12 12 H 20 M 12 12 h .01 M 20 12 h .01",
          "M 4 12 H 20 M 4 12 h .01 M 20 12 h .01",
          "M 12 4 h .01 M 5.1 16 h .01 M 18.9 16 h .01",
          "M 4 4 L 20 20 M 4 4 h .01 M 20 20 h .01",
          "M 6 4 H 18 Q 20 4 20 6 V 18 Q 20 20 18 20 H 6 Q 4 20 4 18 V 6 Q 4 4 6 4 Z M 2 10 V 14 M 22 10 V 14 M 10 2 H 14 M 10 22 H 14"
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
        (index==1&&!square_method(s)&&s["circle_method"]!="three_points").then(||p.first().copied()).flatten()
            .map(|origin|canvas_core::CaptureSnap::radial(origin,format))
    }
    fn capture_flow(&self,s:&Value)->canvas_core::CaptureFlow{
        use canvas_core::{BaselineInput,CaptureFlow};
        let pair=CaptureFlow::new(&[Capture::Endpoints]);
        let flow=match s["circle_method"].as_str(){
            Some("diameter")=>pair.bind(&[(0,"radius"),(1,"point-2")])
                .reuse_baseline(BaselineInput::segment("Use segment as diameter")),
            Some("three_points")=>CaptureFlow::new(&[Capture::Point,Capture::Point,Capture::Point])
                .bind(&[(0,"radius"),(1,"point-2"),(2,"point-3")]),
            // A corner used as a placement aid is not a circle point.
            Some("square_diagonal"|"square_bounds")=>pair,
            _=>pair.bind(&[(0,"center"),(1,"radius")]),
        };
        flow.crossing_point("phenix.geometry.guide.point")
    }
    fn scenario_points(&self,s:&Value)->Option<Vec<Point>>{
        Some(if s["circle_method"]=="three_points"{vec![Point::new(100.,50.),Point::new(150.,100.),Point::new(100.,150.)]}else{vec![Point::new(40.,40.),Point::new(100.,70.)]})
    }
    fn capture_hint(&self,step:usize,s:&Value)->Option<&'static str>{
        Some(match s["circle_method"].as_str(){
            Some("diameter")=>"Tap a segment or drag between opposite points",
            Some("square_diagonal")=>"Drag opposite corners of the square",
            Some("square_bounds")=>"Drag opposite corners, then adjust square bounds",
            Some("three_points")=>["Choose first circumference point","Choose second circumference point","Choose third circumference point"][step.min(2)],
            _=>"Drag center to radius",
        })
    }
    fn build(&self,p:&[Point],s:&Value)->Result<ObjectDraft>{
        let a=*p.first().ok_or("missing first circle point")?;
        let b=*p.get(1).ok_or("missing second circle point")?;
        if square_method(s){
            let [l,r]=boundaries::square(&[a,b]).ok_or("invalid square diagonal")?;
            let center=Point::new(l.x/2.+r.x/2.,l.y/2.+r.y/2.);
            let radius=(r.x-l.x)/2.;
            let circle=Circle{center,radius,definition:None,three_point_angles:None};
            circle.validate_math()?;
            return Ok(ObjectDraft::local(serde_json::to_value(circle)?));
        }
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
        if let Some([a,b])=if square_method(s){boundaries::square(p)}else{None}{
            commands.extend([PathCommand::Move(a),PathCommand::Line(Point::new(b.x,a.y)),PathCommand::Line(b),PathCommand::Line(Point::new(a.x,b.y)),PathCommand::Close,PathCommand::Move(a),PathCommand::Line(b)]);
        }else if p.len()>=2&&s["circle_method"]!="three_points"{commands.extend([PathCommand::Move(p[0]),PathCommand::Line(p[1])]);}
        Some(vec![Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.5/v.scale,opacity:1.})}])
    }
}
impl PayloadEditing for CircleType{
    fn editing_representations(&self)->Vec<canvas_core::EditingRepresentation>{
        use canvas_core::EditingRepresentation as Mode;
        vec![Mode{id:"radius",label:"Center + radius point"},Mode{id:"diameter",label:"Diameter endpoints"},Mode{id:"three_points",label:"Three circumference points"},Mode{id:"square_diagonal",label:"Opposite corners"},Mode{id:"square_bounds",label:"Four coupled boundaries"}]
    }
    fn default_editing_representation(&self,s:u32,v:&Value,method:Option<&Value>)->Option<&'static str>{
        // Also honor the existing construction-method conversion action.
        match method.and_then(|m|m.get("circle_method")).and_then(Value::as_str){
            Some("radius")=>return Some("radius"),
            Some("diameter")=>return Some("diameter"),
            Some("three_points")=>return Some("three_points"),
            Some("square_diagonal")=>return Some("square_diagonal"),
            Some("square_bounds")=>return Some("square_bounds"),
            _=>{}
        }
        let c=decode(s,v).ok()?;
        Some(match c.definition{
            Some(CircleDefinition::Diameter{..})=>"diameter",
            Some(CircleDefinition::ThreePoints{..})=>"three_points",
            _=>"radius",
        })
    }
    fn validates_representation_constraints(&self,_method:Option<&Value>)->bool{true}
    fn representation_handles(&self,s:u32,v:&Value,method:Option<&Value>,_transform:canvas_core::Transform)->Result<Vec<CanvasControl>>{
        let c=decode(s,v)?;let first=c.first_point();
        let mode=self.active_editing_representation(s,v,method);
        if matches!(mode,Some("square_diagonal"|"square_bounds")){
            let frame=canvas_core::ExtentFrame::from_corners(Point::new(c.center.x-c.radius,c.center.y-c.radius),Point::new(c.center.x+c.radius,c.center.y+c.radius));
            let mut controls=frame.controls(if mode==Some("square_diagonal"){"corners"}else{"four-boundaries"});
            if mode==Some("square_diagonal"){for h in &mut controls{h.gesture=canvas_core::ControlGesture::DragAlong{axis:Point::new(1.,1.)};}}
            return Ok(controls);
        }
        let controls=match mode{
            Some("diameter")=>{
                let [a,b]=c.diameter_points();
                vec![("radius",a),("view-diameter-opposite",b)]
            },
            Some("three_points")=>{
                let [a,b,d]=c.three_points();
                vec![("radius",a),("view-three-2",b),("view-three-3",d)]
            }
            _=>vec![("radius",first),("center",c.center)],
        };
        Ok(controls.into_iter().map(|(key,p)|CanvasControl::handle(key,p)).collect())
    }
    fn edit_in_representation(&self,s:u32,v:&Value,method:Option<&Value>,_transform:canvas_core::Transform,key:&str,p:Point)->Result<Value>{
        let c=decode(s,v)?;
        let next=match self.active_editing_representation(s,v,method){
            Some("square_diagonal"|"square_bounds")=>{
                let a=Point::new(c.center.x-c.radius,c.center.y-c.radius);
                let b=Point::new(c.center.x+c.radius,c.center.y+c.radius);
                let (boundary,origin)=match key{
                    "view-corner-a"=>("top_left",a),"view-corner-b"=>("bottom_right",b),
                    "view-left"=>("left",Point::new(a.x,c.center.y)),
                    "view-right"=>("right",Point::new(b.x,c.center.y)),
                    "view-top"=>("top",Point::new(c.center.x,a.y)),
                    "view-bottom"=>("bottom",Point::new(c.center.x,b.y)),
                    _=>return Err("unknown circle bounds handle".into())
                };
                let delta=p-origin;
                let edited=boundaries::edit_square(&[a,b],boundary,Point::new(delta.x,delta.y))?;
                let center=Point::new(edited[0].x/2.+edited[1].x/2.,edited[0].y/2.+edited[1].y/2.);
                let radius=(edited[1].x-edited[0].x)/2.;
                c.reframe(center,center+(c.first_point()-c.center)/c.radius*radius)?
            }
            Some("diameter")=>{
                let [mut a,mut b]=c.diameter_points();
                match key{"radius"=>a=p,"view-diameter-opposite"=>b=p,_=>return Err("unknown diameter handle".into())}
                let center=Point::new(a.x/2.+b.x/2.,a.y/2.+b.y/2.);
                c.reframe(center,a)?
            }
            Some("three_points")=>{
                let [mut a,mut b,mut d]=c.three_points();
                match key{"radius"=>a=p,"view-three-2"=>b=p,"view-three-3"=>d=p,_=>return Err("unknown three-point handle".into())}
                let solved=Circle::from_definition(c.center,CircleDefinition::ThreePoints{first:a,second:b,third:d})?;
                if matches!(c.definition.as_ref(),Some(CircleDefinition::ThreePoints{..})){
                    solved
                }else{
                    let mut next=c.reframe(solved.center,a)?;
                    let angle=|p:Point|{let v=p-next.center;v.y.atan2(v.x)};
                    let phase=angle(a);
                    next.three_point_angles=Some([(angle(b)-phase).rem_euclid(std::f64::consts::TAU),(angle(d)-phase).rem_euclid(std::f64::consts::TAU)]);
                    next
                }
            }
            _=>match key{
                "center"=>c.reframe(p,c.first_point()+(p-c.center))?,
                "radius"=>c.reframe(c.center,p)?,
                _=>return Err("unknown radius handle".into())
            }
        };
        next.validate_math()?;Ok(serde_json::to_value(next)?)
    }
    fn method_guides(&self,s:u32,v:&Value,method:Option<&Value>)->Result<Vec<(Point,Point)>>{
        let c=decode(s,v)?;let first=c.first_point();
        Ok(match self.active_editing_representation(s,v,method){
            Some("square_diagonal"|"square_bounds")=>{
                let frame=canvas_core::ExtentFrame::from_corners(Point::new(c.center.x-c.radius,c.center.y-c.radius),Point::new(c.center.x+c.radius,c.center.y+c.radius));
                frame.guides(if self.active_editing_representation(s,v,method)==Some("square_diagonal"){"corners"}else{"four-boundaries"}).unwrap_or_default()
            }
            Some("diameter")=>{let [a,b]=c.diameter_points();vec![(a,b)]},
            Some("three_points")=>c.three_points().into_iter().map(|p|(c.center,p)).collect(),
            _=>vec![(c.center,first)]
        })
    }
    fn apply_geometry_points(&self,s:u32,v:&Value,points:&std::collections::BTreeMap<String,Point>)->Result<Option<Value>>{
        Ok(Some(serde_json::to_value(decode(s,v)?.with_points(points)?)?))
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let c=decode(s,v)?;
        let mut handles:Vec<_>=c.defining_points().into_iter().map(|(key,p)|CanvasControl::handle(key,p)).collect();
        // Canonical binding handles are independent of visible editing
        // controls. Include center when it can be an authoritative input.
        if matches!(c.definition.as_ref(),None|Some(CircleDefinition::Radius{..})){
            handles.push(CanvasControl::handle("center",c.center));
        }
        Ok(handles)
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
mod catalog;
pub use catalog::GROUP;
pub struct GeometryPlugin;
impl phenix_plugin::PluginInstance for GeometryPlugin {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        use canvas_core::{IntersectionContribution,LineEquation,LineLineSolver,AffineParametric,ConicEquation,AffineConicSolver};
        use canvas_core::{ConversionContribution,EllipticArcView,RationalArc,RationalQuadratic,SupportingConic};
        into.add(ConversionContribution::typed_with_heap_cost::<EllipticArcView,RationalArc,_>("phenix.math.elliptic-rational",100,|arc|{
            let value=arc.rational()?;let cost=value.heap_bytes();Some((value,cost))
        }))?;
        into.add(ConversionContribution::typed::<RationalQuadratic,ConicEquation,_>("phenix.math.rational-quadratic-implicit",100,|curve|curve.supporting_equation()))?;
        into.add(ConversionContribution::typed::<RationalArc,ConicEquation,_>("phenix.math.rational-arc-implicit",100,|curve|curve.supporting_equation()))?;
        into.add(ConversionContribution::typed::<ConicEquation,SupportingConic,_>("phenix.math.implicit-supporting-frame",100,|equation|equation.supporting_frame()))?;
        use canvas_core::{CubicPower,CubicBernstein,LineCubicSolver,RationalConicSolver,RationalArcConicSolver,CubicConicSolver,CubicCubicSolver};
        into.add(IntersectionContribution::typed::<CubicBernstein,CubicBernstein,_>("phenix.math.cubic-cubic",100,CubicCubicSolver))?;
        into.add(IntersectionContribution::typed::<CubicPower,ConicEquation,_>("phenix.math.cubic-conic",100,CubicConicSolver))?;
        into.add(IntersectionContribution::typed::<LineEquation,CubicPower,_>("phenix.math.line-cubic",100,LineCubicSolver))?;
        into.add(IntersectionContribution::typed::<RationalQuadratic,ConicEquation,_>("phenix.math.rational-conic",100,RationalConicSolver))?;
        into.add(IntersectionContribution::typed::<RationalArc,ConicEquation,_>("phenix.math.rational-arc-conic",100,RationalArcConicSolver))?;
        into.add(IntersectionContribution::typed::<LineEquation,LineEquation,_>("phenix.math.line-line",100,LineLineSolver))?;
        into.add(IntersectionContribution::typed::<AffineParametric,ConicEquation,_>("phenix.math.affine-conic",100,AffineConicSolver))?;
        into.add(canvas_core::ObjectContribution(Box::new(CircleType)))?;
        into.add(canvas_core::ToolContribution(Box::new(ConstructionTool(CircleType))))?;
        canvas_core::register_reference(into,||CircleType,"phenix.geometry.guide.circle","phenix.geometry.construct.circle","Construct circle")?;
        straight::register(into)?;
        rounded::register(into)?;
        arcs::register(into)?;
        quadrilateral::register(into)?;
        polygon::register(into)?;
        bezier::register(into)?;
        bezier_chain::register(into)?;
        calibration::register(into)?;
        point::register(into)?;
        angle::register(into)?;
        regions::register(into)?;
        symmetry::register(into)?;
        into.add(canvas_core::Workspace::new("phenix.geometry.technical", "Technical", &[TOOL,rounded::ELLIPSE_TOOL,rounded::OVAL_TOOL,straight::LINE_TOOL,straight::RECT_TOOL]))?;
        into.add(catalog::catalog())
    }
}

impl Circle{
    fn perimeter(&self)->canvas_core::EllipticArc{
        canvas_core::EllipticArc::circular(self.center,self.radius,0.,std::f64::consts::TAU).expect("validated circle")
    }
}
impl canvas_core::Curve for Circle {
    fn closed(&self)->bool{true}
    fn derivative(&self,t:f64,transform:canvas_core::Transform)->Option<canvas_core::kurbo::Vec2>{
        canvas_core::Curve::derivative(&self.perimeter(),t,transform)
    }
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
    fn alternate_three_point_view_is_lazy_evenly_spaced_and_retains_edits()->Result<()>{
        use canvas_core::Transform;
        let t=CircleType;
        let draft=t.build(&[p(10.,20.),p(13.,24.)],&json!({"circle_method":"radius"}))?;
        let original=draft.payload;
        let method=json!({"editing_representation":"three_points"});
        let handles=t.representation_handles(1,&original,Some(&method),Transform::default())?;
        assert_eq!(handles.len(),3);
        close(handles[0].position,p(13.,24.));
        let distance=5.*3_f64.sqrt();
        for i in 0..3{
            assert!(((handles[i].position-handles[(i+1)%3].position).hypot()-distance).abs()<1e-8);
        }
        assert!(original.get("three_point_angles").is_none());
        let moved=handles[1].position+canvas_core::kurbo::Vec2::new(1.5,-2.);
        let edited=t.edit_in_representation(1,&original,Some(&method),Transform::default(),"view-three-2",moved)?;
        assert!(edited.get("three_point_angles").is_some());
        assert_eq!(edited["definition"]["method"],"radius");
        let next=t.representation_handles(1,&edited,Some(&method),Transform::default())?;
        close(next[0].position,handles[0].position);
        close(next[1].position,moved);
        close(next[2].position,handles[2].position);
        let radius=json!({"editing_representation":"radius"});
        let before=decode(1,&edited)?;
        let shifted=t.edit_in_representation(1,&edited,Some(&radius),Transform::default(),"center",before.center+canvas_core::kurbo::Vec2::new(20.,30.))?;
        let again=t.representation_handles(1,&shifted,Some(&method),Transform::default())?;
        for i in 0..3{close(again[i].position,next[i].position+canvas_core::kurbo::Vec2::new(20.,30.));}
        Ok(())
    }
    #[test]
    fn initialization_defaults_prefer_captures_then_local_x_axis_without_storage()->Result<()>{
        use canvas_core::Transform;
        let t=CircleType;
        let formula=json!({"center":{"x":10.,"y":20.},"radius":5.});
        let diameter=json!({"editing_representation":"diameter"});
        let three=json!({"editing_representation":"three_points"});
        // Local-axis default follows object placement, rather than resetting
        // to document X when the object has been rotated.
        let transform=Transform::rotation(std::f64::consts::FRAC_PI_2);
        let handles=t.representation_handles(1,&formula,Some(&diameter),transform)?;
        close(handles[0].position,p(15.,20.));close(handles[1].position,p(5.,20.));
        close(transform.apply(handles[0].position),p(-20.,15.));
        close(transform.apply(handles[1].position),p(-20.,5.));
        let h=t.representation_handles(1,&formula,Some(&three),transform)?;
        close(h[0].position,p(15.,20.));
        close(h[1].position,p(7.5,20.+2.5*3_f64.sqrt()));
        close(h[2].position,p(7.5,20.-2.5*3_f64.sqrt()));
        assert!(formula.get("definition").is_none());
        assert!(formula.get("three_point_angles").is_none());
        let captured=t.build(&[p(13.,24.),p(7.,16.)],&json!({"circle_method":"diameter"}))?.payload;
        let h=t.representation_handles(1,&captured,Some(&diameter),transform)?;
        close(h[0].position,p(13.,24.));close(h[1].position,p(7.,16.));
        let h=t.representation_handles(1,&captured,Some(&three),transform)?;
        close(h[0].position,p(13.,24.));
        for i in 0..3{
            assert!(((h[i].position-h[(i+1)%3].position).hypot()-5.*3_f64.sqrt()).abs()<1e-8);
        }
        assert!(captured.get("three_point_angles").is_none());
        let original=decode(1,&captured)?;
        close(original.diameter_points()[1],p(7.,16.));
        Ok(())
    }
    #[test]
    fn square_capture_and_editing_keep_aspect_and_original_radius_direction()->Result<()>{
        use canvas_core::Transform;
        let t=CircleType;
        let settings=json!({"circle_method":"square_diagonal"});
        let draft=t.build(&[p(10.,20.),p(90.,60.)],&settings)?;
        let c=decode(1,&draft.payload)?;
        close(c.center,p(40.,50.));assert_eq!(c.radius,30.);
        assert!(c.definition.is_none());
        assert!(t.capture_flow(&settings).bindings().is_empty());
        let points=boundaries::edit_square(&[p(10.,20.),p(90.,60.)],"right",p(20.,0.))?;
        close(points[0],p(10.,10.));close(points[1],p(90.,90.));
        let captured=t.build(&[p(10.,20.),p(13.,24.)],&json!({"circle_method":"radius"}))?.payload;
        let mode=json!({"editing_representation":"square_bounds"});
        let controls=t.representation_handles(1,&captured,Some(&mode),Transform::default())?;
        assert_eq!(controls.len(),4);
        let edited=t.edit_in_representation(1,&captured,Some(&mode),Transform::default(),"view-right",p(25.,20.))?;
        let c=decode(1,&edited)?;
        close(c.center,p(15.,20.));assert_eq!(c.radius,10.);
        close(c.first_point(),p(21.,28.));
        Ok(())
    }
    #[test]
    fn original_three_point_view_never_regenerates_captured_points()->Result<()>{
        use canvas_core::Transform;
        let t=CircleType;let points=[p(10.,10.),p(18.,16.),p(10.,20.)];
        let draft=t.build(&points,&json!({"circle_method":"three_points"}))?;
        assert_eq!(t.active_editing_representation(1,&draft.payload,None),Some("three_points"));
        let handles=t.representation_handles(1,&draft.payload,None,Transform::default())?;
        for i in 0..3{close(handles[i].position,points[i]);}
        let moved=p(19.,17.);
        let edited=t.edit_in_representation(1,&draft.payload,None,Transform::default(),"view-three-2",moved)?;
        let next=t.representation_handles(1,&edited,None,Transform::default())?;
        close(next[0].position,points[0]);close(next[1].position,moved);close(next[2].position,points[2]);
        assert!(edited.get("three_point_angles").is_none());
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
