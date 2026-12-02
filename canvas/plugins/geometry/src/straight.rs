//! Shared implementation for parameterized straight-edge shapes. Shape
//! definitions are static geometry; runtime contributions use the open traits.
use canvas_core::{Color,Curve,GeometryProvider,Capture,Construction,ConstructionTool,ObjectDraft,PayloadEditing,CanvasControl,ObjectContribution,ObjectType,PathCommand,Point, Primitive,Result,Stroke,ToolContribution,Transform};
use serde::{Serialize,Deserialize};
use serde_json::Value;
use std::marker::PhantomData;

pub const LINE_TOOL:&str="phenix.geometry.line-tool";
pub const RECT_TOOL:&str="phenix.geometry.rectangle-tool";
#[derive(Clone,Copy,Serialize,Deserialize)]
struct Ends{start:Point,end:Point}
trait Shape:Send+Sync+'static{
    const TYPE:&'static str;
    const TOOL:&'static str;
    const LABEL:&'static str;
    const ICON:&'static str;
    const HINT:&'static str;
    const LINKED_REFERENCE:Option<&'static str>=None;
    fn vertices(e:Ends)->Vec<Point>;
    fn closed()->bool;
    fn valid(e:Ends)->bool;
    fn oriented()->bool{false}
    fn domain()->canvas_core::CurveDomain{canvas_core::CurveDomain::UNIT}
}
struct Line;
impl Shape for Line{
    const TYPE:&'static str="phenix.geometry.line";
    const LINKED_REFERENCE:Option<&'static str>=Some("phenix.geometry.guide.line");
    const TOOL:&'static str=LINE_TOOL;
    const LABEL:&'static str="Line";
    const HINT:&'static str="Drag start to end";
    const ICON:&'static str="M 4 20 L 20 4";
    fn vertices(e:Ends)->Vec<Point>{vec![e.start,e.end]}
    fn closed()->bool{false}
    fn valid(e:Ends)->bool{e.start!=e.end}
}
pub const INFINITE_LINE_TOOL:&str="phenix.geometry.construct.infinite-line";
pub const RAY_TOOL:&str="phenix.geometry.construct.ray";
struct InfiniteLine;
impl Shape for InfiniteLine{
    const TYPE:&'static str="phenix.geometry.infinite-line";
    const TOOL:&'static str=INFINITE_LINE_TOOL;
    const LABEL:&'static str="Infinite line";
    const HINT:&'static str="Drag between two defining points";
    const ICON:&'static str="M 2 22 L 22 2 M 2 16 L 2 22 L 8 22 M 16 2 L 22 2 L 22 8";
    fn vertices(e:Ends)->Vec<Point>{vec![e.start,e.end]}
    fn closed()->bool{false}
    fn valid(e:Ends)->bool{e.start!=e.end}
    fn domain()->canvas_core::CurveDomain{canvas_core::CurveDomain::LINE}
}
struct Ray;
impl Shape for Ray{
    const TYPE:&'static str="phenix.geometry.ray";
    const TOOL:&'static str=RAY_TOOL;
    const LABEL:&'static str="Ray";
    const HINT:&'static str="Drag from origin in the ray direction";
    const ICON:&'static str="M 4 20 L 22 2 M 16 2 L 22 2 L 22 8";
    fn vertices(e:Ends)->Vec<Point>{vec![e.start,e.end]}
    fn closed()->bool{false}
    fn valid(e:Ends)->bool{e.start!=e.end}
    fn domain()->canvas_core::CurveDomain{canvas_core::CurveDomain::RAY}
}
struct Rectangle;
impl Shape for Rectangle{
    fn oriented()->bool{true}
    const TYPE:&'static str="phenix.geometry.rectangle";
    const LINKED_REFERENCE:Option<&'static str>=Some("phenix.geometry.guide.rectangle");
    const TOOL:&'static str=RECT_TOOL;
    const LABEL:&'static str="Rectangle";
    const HINT:&'static str="Drag between opposite corners";
    const ICON:&'static str="M 3 5 L 21 5 L 21 19 L 3 19 Z";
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
fn edge<S:Shape>(a:Point,b:Point)->canvas_core::AffineCurve{
    canvas_core::AffineCurve{origin:a,direction_point:b,domain:S::domain()}
}
struct Provider<S:Shape>(PhantomData<S>);
impl<S:Shape> ObjectType for Provider<S>{
    fn id(&self)-> &'static str{S::TYPE}
    fn equivalent_geometry_source_type(&self)->Option<&'static str>{S::LINKED_REFERENCE}
    fn apply_source_geometry(&self,s:u32,_payload:&Value,source_type:&str,source_schema:u32,source:&Value)->Result<Option<Value>>{
        if S::LINKED_REFERENCE!=Some(source_type){return Ok(None);}
        let payload=serde_json::to_value(decode::<S>(source_schema,source)?)?;
        self.validate(s,&payload)?;
        Ok(Some(payload))
    }
    fn edit_source_geometry(&self,s:u32,edited:&Value,source_type:&str,source_schema:u32,_source:&Value)->Result<Option<Value>>{
        if S::LINKED_REFERENCE!=Some(source_type)||source_schema!=1{return Ok(None);}
        Ok(Some(serde_json::to_value(decode::<S>(s,edited)?)?))
    }
    fn validate(&self,schema:u32,p:&Value)->Result<()>{decode::<S>(schema,p).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn present(&self,s:canvas_core::PresentationSubject<'_>,out:&mut canvas_core::Presentation)->Result<()>{
        let points=S::vertices(decode::<S>(s.schema,s.payload)?);let a=s.transform.apply(points[0]);let b=s.transform.apply(points[1]);out.measurement_origin=Some(if S::closed(){let c=s.transform.apply(points[2]);Point::new((a.x+c.x)/2.,(a.y+c.y)/2.)}else{Point::new((a.x+b.x)/2.,(a.y+b.y)/2.)});
        out.distance(a,b,"",Point::new(b.y-a.y,a.x-b.x));
        if S::closed(){let c=s.transform.apply(points[2]);out.distance(b,c,"",Point::new(c.y-b.y,b.x-c.x));}
        else{out.measure(canvas_core::Quantity::Angle((b.y-a.y).atan2(b.x-a.x)),"",a,Point::new(0.,-1.),20.);}
        Ok(())
    }
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,schema:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let points=S::vertices(decode::<S>(schema,p)?);
        let mut commands=vec![PathCommand::Move(points[0])];
        commands.extend(points.iter().skip(1).copied().map(PathCommand::Line));
        if S::closed(){commands.push(PathCommand::Close);}
        out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(36,107,93),width:2.,opacity:1.})});Ok(())
    }
}
impl<S:Shape> GeometryProvider for Provider<S>{
    fn defining_point_type(&self)->Option<&'static str>{if S::closed(){None}else{Some("phenix.geometry.guide.point")}}
    fn anchor_names(&self)->&[&str]{if S::closed(){&["start","corner-x","end","corner-y"]}else{&["start","end"]}}
    fn curve_names(&self)->&[&str]{if S::closed(){&["edge-start-x","edge-x-end","edge-end-y","edge-y-start"]}else if S::domain()==canvas_core::CurveDomain::UNIT{&["segment"]}else{&["axis"]}}
    fn snap_bounds(&self,s:u32,p:&Value)->Result<Option<[f64;4]>>{
        let e=decode::<S>(s,p)?;if S::domain()!=canvas_core::CurveDomain::UNIT{return Ok(None);}Ok(Some([e.start.x.min(e.end.x),e.start.y.min(e.end.y),e.start.x.max(e.end.x),e.start.y.max(e.end.y)]))
    }
    fn anchors(&self,schema:u32,p:&Value)->Result<Vec<Point>>{Ok(S::vertices(decode::<S>(schema,p)?))}
    fn curves(&self,schema:u32,p:&Value)->Result<Vec<Box<dyn Curve>>>{
        let points=S::vertices(decode::<S>(schema,p)?);
        let mut curves:Vec<Box<dyn Curve>>=points.windows(2).map(|w|Box::new(edge::<S>(w[0],w[1])) as Box<dyn Curve>).collect();
        if S::closed(){curves.push(Box::new(edge::<S>(*points.last().unwrap(),points[0])));}
        Ok(curves)
    }
}
impl<S:Shape> Construction for Provider<S>{
    fn scenario_position_only(&self)->bool{true}
    fn linked_reference_type(&self)->Option<&'static str>{S::LINKED_REFERENCE}
    fn attachment_handles(&self,s:&Value)->Vec<(usize,&'static str)>{if !S::oriented()||(!crate::boundaries::enabled(s)&&s["free_orientation"].as_bool()!=Some(true)){vec![(0,"start"),(1,"end")]}else{vec![]}}
    fn defining_point_type(&self)->Option<&'static str>{GeometryProvider::defining_point_type(self)}
    fn object(&self)->&dyn ObjectType{self}
    fn confirm_required(&self,s:&Value)->bool{S::oriented()&&crate::boundaries::enabled(s)}
    fn draft_rotation_bounds(&self,p:&[Point],s:&Value)->Option<[f64;4]>{if self.confirm_required(s){crate::boundaries::bounds(p)}else{None}}
    fn draft_controls(&self,p:&[Point],s:&Value,v:canvas_core::Viewport)->Vec<canvas_core::CanvasControl>{if self.confirm_required(s){crate::boundaries::controls(p,v)}else{vec![]}}
    fn edit_draft(&self,p:&[Point],key:&str,d:Point,_s:&Value)->Result<Vec<Point>>{crate::boundaries::edit(p,key,d)}

    fn capture_guides(&self,p:&[Point],s:&Value,v:canvas_core::Viewport)->Option<Vec<Primitive>>{
        if !S::oriented()||self.captures(s).len()!=2||p.len()<2{return None;}
        let a=p[0];let b=p[1];let axis=Point::new(b.x-a.x,b.y-a.y);
        let frame=Transform::axis_frame(a,axis)?;
        let commands=vec![PathCommand::Move(a),PathCommand::Line(b)];
        let mut out=vec![Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:2./v.scale,opacity:1.})}];
        if let Some(&q)=p.get(2){
            let h=frame.rigid_local(q).y;let x=axis.x.hypot(axis.y)/2.;let d=(7./v.scale).min(h.abs()/2.);let sign=h.signum();
            let at=|x,y|frame.apply(Point::new(x,y));
            out.push(Primitive::Path{commands:vec![PathCommand::Move(at(x,0.)),PathCommand::Line(at(x,h)),PathCommand::Move(at(x-d,h-sign*d)),PathCommand::Line(at(x,h)),PathCommand::Line(at(x+d,h-sign*d))],fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1./v.scale,opacity:1.})});
        }
        Some(out)
    }
    fn representations(&self)->Vec<(&'static str,Value)>{if S::oriented(){vec![("Quick diagonal",serde_json::json!({"free_orientation":false,"boundaries":false})),("Boundaries",serde_json::json!({"free_orientation":false,"boundaries":true})),("Base and height",serde_json::json!({"free_orientation":true,"boundaries":true}))]}else{vec![]}}
    fn representation_icons(&self)->Vec<canvas_core::ChoiceIcon>{
        if !S::oriented(){return vec![];}
        const RECT:&str="M 3 5 H 21 V 19 H 3 Z";
        ["M 3 5 L 21 19 M 3 5 h .01 M 21 19 h .01",
         "M 3 5 L 21 19 M 3 5 h .01 M 21 19 h .01 M 8 2 H 16 M 8 22 H 16 M 1 9 V 15 M 23 9 V 15",
         "M 3 19 H 21 M 12 19 V 5 M 9 8 L 12 5 L 15 8"
        ].into_iter().map(|accent|canvas_core::ChoiceIcon{path:RECT,accent:Some(accent)}).collect()
    }
    fn construction_parameters(&self)->Vec<canvas_core::Parameter>{if S::oriented(){vec![canvas_core::Parameter::toggle("free_orientation","Free orientation",false).quick("M 3 3 L 21 3 L 21 21 L 3 21 Z M 3 21 L 21 3"),canvas_core::Parameter::toggle("boundaries","Adjust four boundaries",true)]}else{vec![]}}
    fn interaction_defaults(&self,profile:canvas_core::InteractionProfile,parameters:&mut [canvas_core::Parameter]){
        if let Some(p)=parameters.iter_mut().find(|p|p.key=="boundaries"){p.default=serde_json::json!(profile.is_construction());}
    }
    fn capture_parameters(&self)->Vec<canvas_core::Parameter>{
        let mut properties=vec![canvas_core::SnapProperty::angle()];
        if S::domain()==canvas_core::CurveDomain::UNIT{properties.push(canvas_core::SnapProperty::length());}
        let mut parameters=canvas_core::property_snap_parameters(properties,if S::closed(){"off"}else{"angle"});
        if S::oriented(){parameters.extend(canvas_core::rotation_parameters().into_iter().map(|p|p.advanced()));}
        parameters
    }
    fn capture_mapping(&self,index:usize,p:&[Point],s:&Value,format:canvas_core::MeasurementFormat)->Option<canvas_core::CaptureSnap>{
        if S::closed()&&s["free_orientation"]!=true{return None;}
        match index{
            1=>canvas_core::endpoint_mapping(*p.first()?,0.,s,format),
            2 if S::closed()&&s["snap_property"]=="length"=>{
                let a=*p.first()?;let b=*p.get(1)?;
                Some(canvas_core::CaptureSnap::extent(a,Point::new(a.y-b.y,b.x-a.x),format))
            },_=>None
        }
    }
    fn captures(&self,s:&Value)->&'static [Capture]{if S::oriented()&&s["free_orientation"].as_bool()==Some(true){&[Capture::Endpoints,Capture::Point]}else{&[Capture::Endpoints]}}
    fn capture_hint(&self,step:usize,s:&Value)->Option<&'static str>{if self.captures(s).len()==2{Some(if step==0{"Drag first edge"}else{"Choose perpendicular height"})}else if S::oriented(){Some(if self.confirm_required(s){"Drag opposite corners, then adjust bounds or rotate"}else{"Drag opposite corners · release to create"})}else{Some(S::HINT)}}
    fn scenario_points(&self,s:&Value)->Option<Vec<Point>>{let mut p=vec![Point::new(30.,35.),Point::new(110.,if S::closed()&&self.captures(s).len()==1{65.}else{35.})];if self.captures(s).len()>1{p.push(Point::new(65.,115.));}Some(p)}
    fn build(&self,p:&[Point],s:&Value)->Result<ObjectDraft>{if self.captures(s).len()==1{return Ok(ObjectDraft::local(serde_json::to_value(Ends{start:p[0],end:p[1]})?));}
        let axis=Point::new(p[1].x-p[0].x,p[1].y-p[0].y);let frame=Transform::axis_frame(p[0],axis).ok_or("invalid edge")?;
        let h=frame.rigid_local(p[2]).y;Ok(ObjectDraft{payload:serde_json::to_value(Ends{start:Point::new(0.,0.),end:Point::new(axis.x.hypot(axis.y),h)})?,transform:frame})
    }
    fn tool_id(&self)->&'static str{S::TOOL}
    fn label(&self)->&'static str{S::LABEL}
    fn icon(&self)->Option<&'static str>{Some(S::ICON)}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"})}
    fn outline_color(&self)->Option<[u8;3]>{Some([36,107,93])}
}
fn origin_direction(method:Option<&Value>)->bool{
    method.and_then(|m|m.get("editing_representation")).and_then(Value::as_str)==Some("origin-direction")
}
impl<S:Shape> PayloadEditing for Provider<S>{
    fn editing_representations(&self)->Vec<canvas_core::EditingRepresentation>{
        use canvas_core::EditingRepresentation as Mode;
        if S::closed(){vec![]}else{vec![Mode{id:"endpoints",label:"Independent endpoints"},Mode{id:"origin-direction",label:"Origin + direction"}]}
    }
    fn representation_handles(&self,s:u32,v:&Value,method:Option<&Value>,transform:Transform)->Result<Vec<CanvasControl>>{
        let mut handles=self.handles(s,v)?;
        if !S::closed()&&origin_direction(method){
            let e=decode::<S>(s,v)?;
            let d=transform.apply(e.end)-transform.apply(e.start);let length=d.hypot();
            if length>0.&&length.is_finite(){
                let n=d/length;let side=Point::new(-n.y,n.x);
                let p=|x:f64,y:f64|Point::new(n.x*x+side.x*y,n.y*x+side.y*y);
                handles[1].icon=vec![PathCommand::Move(p(-0.75,0.)),PathCommand::Line(p(0.75,0.)),
                    PathCommand::Move(p(0.15,-0.5)),PathCommand::Line(p(0.75,0.)),PathCommand::Line(p(0.15,0.5))];
            }
        }
        Ok(handles)
    }
    fn edit_in_representation(&self,s:u32,v:&Value,method:Option<&Value>,transform:Transform,key:&str,p:Point)->Result<Value>{
        if S::closed()||!origin_direction(method){return self.edit(s,v,key,p);}
        let mut e=decode::<S>(s,v)?;
        match key{
            "start"=>{e.end=e.end+(p-e.start);e.start=p;},
            "end"=>{
                let a=transform.apply(e.start);let b=transform.apply(e.end);
                let d=transform.apply(p)-a;let length=d.hypot();
                if !length.is_finite()||length<=1e-12{return Ok(v.clone());}
                let inverse=transform.inverse().ok_or("invalid line placement")?;
                e.end=inverse.apply(a+d/length*(b-a).hypot());
            },
            _=>return Err("unknown direction control".into()),
        }
        let payload=serde_json::to_value(e)?;decode::<S>(s,&payload)?;Ok(payload)
    }
    fn properties(&self,s:&canvas_core::PropertySubject<'_>)->Result<Vec<canvas_core::GeometryProperty>>{
        use canvas_core::GeometryProperty as Field;
        if S::closed(){return Ok(vec![]);}
        let o=s.object;let e=decode::<S>(o.schema,&o.payload)?;
        let a=o.transform.apply(e.start);let b=o.transform.apply(e.end);
        let unit=s.format.unit;let scale=s.format.document_units_per_unit;
        let x=b.x-a.x;let y=b.y-a.y;
        let start=s.can_move("start");let end=s.can_move("end");
        let direction=origin_direction(o.construction.as_ref());
        let mut fields=vec![
            Field::number("start-x","Start X",a.x/scale,unit,start&&(!direction||end)),
            Field::number("start-y","Start Y",a.y/scale,unit,start&&(!direction||end)),
        ];
        if !direction{
            fields.extend([Field::number("end-x","End X",b.x/scale,unit,end),
                Field::number("end-y","End Y",b.y/scale,unit,end)]);
        }
        let mut references=vec![];
        if end{references.push(canvas_core::PropertyReference{key:"start",label:"Keep start fixed"});}
        if start&&!direction{references.push(canvas_core::PropertyReference{key:"end",label:"Keep end fixed"});}
        let editable=if direction{end}else{start||end};
        if S::domain()==canvas_core::CurveDomain::UNIT{
            fields.push(Field::number("length","Length",x.hypot(y)/scale,unit,editable).references(references.clone()));
        }
        fields.push(Field::number("angle","Angle",y.atan2(x).to_degrees(),"°",editable).references(references));
        Ok(fields)
    }
    fn edit_property(&self,s:&canvas_core::PropertySubject<'_>,change:&canvas_core::PropertyChange)->Result<Value>{
        if S::closed(){return Err("unsupported straight shape property".into());}
        let o=s.object;let e=decode::<S>(o.schema,&o.payload)?;
        let mut a=o.transform.apply(e.start);let mut b=o.transform.apply(e.end);
        let scale=s.format.document_units_per_unit;
        let v=change.value;let direction=origin_direction(o.construction.as_ref());
        match change.key.as_str(){
            "start-x"=>{if direction{b.x+=v*scale-a.x;}a.x=v*scale;},
            "start-y"=>{if direction{b.y+=v*scale-a.y;}a.y=v*scale;},
            "end-x"=>b.x=v*scale,"end-y"=>b.y=v*scale,
            "length"|"angle"=>{
                let x=b.x-a.x;let y=b.y-a.y;
                let length=if change.key=="length"{v*scale}else{x.hypot(y)};
                if !length.is_finite()||length<=0.{return Err("length must be positive".into());}
                let angle=if change.key=="angle"{v.to_radians()}else{y.atan2(x)};
                let dx=length*angle.cos();let dy=length*angle.sin();
                let reference=change.reference.as_deref().unwrap_or(if s.can_move("end"){"start"}else{"end"});
                if direction&&reference!="start"{return Err("direction representation retains the origin".into());}
                match reference{
                    "start" if s.can_move("end")=>b=Point::new(a.x+dx,a.y+dy),
                    "end" if s.can_move("start")=>a=Point::new(b.x-dx,b.y-dy),
                    _=>return Err("chosen reference leaves no movable endpoint".into()),
                }
            }
            _=>return Err("unknown straight shape property".into()),
        }
        let inv=o.transform.inverse().ok_or("invalid shape transform")?;
        let payload=serde_json::to_value(Ends{start:inv.apply(a),end:inv.apply(b)})?;
        decode::<S>(o.schema,&payload)?;
        Ok(payload)
    }
    fn apply_geometry_points(&self,s:u32,v:&Value,points:&std::collections::BTreeMap<String,Point>)->Result<Option<Value>>{
        let mut e=decode::<S>(s,v)?;
        for (key,&p) in points{
            match key.as_str(){"start"=>e.start=p,"end"=>e.end=p,_=>return Err("unknown associative endpoint".into())}
        }
        let payload=serde_json::to_value(e)?;
        decode::<S>(s,&payload)?;
        Ok(Some(payload))
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let e=decode::<S>(s,v)?;
        Ok(vec![CanvasControl::handle("start",e.start),CanvasControl::handle("end",e.end)])
    }
    fn method_guides(&self,s:u32,v:&Value,method:Option<&Value>)->Result<Vec<(Point,Point)>>{
        let e=decode::<S>(s,v)?;
        if S::oriented(){if let Some(m)=method{
            if m["free_orientation"].as_bool()==Some(true){let x=e.start.x/2.+e.end.x/2.;return Ok(vec![(e.start,Point::new(e.end.x,e.start.y)),(Point::new(x,e.start.y),Point::new(x,e.end.y))]);}
            if crate::boundaries::enabled(m){let p=S::vertices(e);return Ok((0..p.len()).map(|i|(p[i],p[(i+1)%p.len()])).collect());}
        }}
        self.guide_lines(s,v)
    }
    fn guide_lines(&self,s:u32,v:&Value)->Result<Vec<(Point,Point)>>{
        let e=decode::<S>(s,v)?;Ok(vec![(e.start,e.end)])
    }
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        let mut e=decode::<S>(s,v)?;
        match key{"start"=>e.start=p,"end"=>e.end=p,_=>return Err("unknown endpoint".into())}
        Ok(serde_json::to_value(e)?)
    }
}
fn register_shape<S:Shape>(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    r.add(ObjectContribution(Box::new(Provider::<S>(PhantomData))))?;
    r.add(ToolContribution(Box::new(ConstructionTool(Provider::<S>(PhantomData)))))
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    register_shape::<Line>(r)?;register_shape::<Rectangle>(r)?;
    canvas_core::register_reference(r,||Provider::<Line>(PhantomData),"phenix.geometry.guide.line","phenix.geometry.construct.line","Construct line")?;
    canvas_core::register_reference(r,||Provider::<Rectangle>(PhantomData),"phenix.geometry.guide.rectangle","phenix.geometry.construct.rectangle","Construct rectangle")?;
    canvas_core::register_reference(r,||Provider::<InfiniteLine>(PhantomData),"phenix.geometry.guide.infinite-line",INFINITE_LINE_TOOL,"Infinite line")?;
    canvas_core::register_reference(r,||Provider::<Ray>(PhantomData),"phenix.geometry.guide.ray",RAY_TOOL,"Ray")
}
