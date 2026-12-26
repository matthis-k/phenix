use canvas_core::{Color,Curve,GeometryProvider,Capture,Construction,ConstructionTool,ObjectDraft,PayloadEditing,CanvasControl,ObjectContribution,ObjectType,PathCommand,Point, Primitive,Result,Stroke,ToolContribution,Workspace};
use serde::{Deserialize,Serialize};
use serde_json::Value;
const TYPE:&str="phenix.geometry.cubic";
pub const TOOL:&str="phenix.geometry.cubic-tool";
#[derive(Clone,Debug,Serialize,Deserialize)]
struct Cubic { points:[Point;4] }
fn decode(schema:u32,payload:&Value)->Result<Cubic> {
    if schema!=1 { return Err("unsupported cubic schema".into()); }
    let curve:Cubic=serde_json::from_value(payload.clone())?;
    if !curve.points.iter().all(|p|p.x.is_finite() && p.y.is_finite()) { return Err("invalid cubic".into()); }
    Ok(curve)
}
impl Cubic {
    fn bernstein(&self)->canvas_core::CubicBernstein{canvas_core::CubicBernstein{points:self.points}}
    fn math(&self)->canvas_core::KurboCurve<canvas_core::kurbo::CubicBez>{
        canvas_core::KurboCurve(self.bernstein().kurbo())
    }
}
impl Curve for Cubic {
    fn mathematical_views(&self,t:canvas_core::Transform,out:&mut canvas_core::RepresentationSet){
        let b=self.bernstein().transformed(t);
        if b.finite(){out.insert(b);}
    }
    fn derivative(&self,t:f64,transform:canvas_core::Transform)->Option<canvas_core::kurbo::Vec2>{
        let d=self.bernstein().derivative(t);
        let [a,b,c,d2,_,_]=transform.0;
        let world=canvas_core::kurbo::Vec2::new(a*d.x+c*d.y,b*d.x+d2*d.y);
        (world.x.is_finite()&&world.y.is_finite()).then_some(world)
    }
    fn point_at(&self,t:f64)->Point{self.math().point_at(t)}
    fn project(&self,q:Point,t:canvas_core::Transform)->Option<canvas_core::Projection>{self.math().project(q,t)}
    fn arc_length(&self,start:f64,end:f64,t:canvas_core::Transform)->f64{self.math().arc_length(start,end,t)}
}
struct CubicType;
impl ObjectType for CubicType {
    fn present(&self,s:canvas_core::PresentationSubject<'_>,out:&mut canvas_core::Presentation)->Result<()>{
        let c=decode(s.schema,s.payload)?;let [a,b,d,e]=c.points.map(|p|s.transform.apply(p));
        out.distance(a,b,"",Point::new(b.y-a.y,a.x-b.x));out.distance(e,d,"",Point::new(e.y-d.y,d.x-e.x));
        let at=|t|s.transform.apply(c.point_at(t));let len=c.arc_length(0.,1.,s.transform);
        let mid=at(0.5);out.measurement_origin=Some(mid);let before=at(0.49);let after=at(0.51);out.measure(canvas_core::Quantity::Length(len),"L ",mid,Point::new(after.y-before.y,before.x-after.x),14.);Ok(())
    }
    fn id(&self)-> &'static str { TYPE }
    fn erasable_outline(&self)->bool{true}
    fn equivalent_geometry_source_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.cubic")}
    fn apply_source_geometry(&self,s:u32,_payload:&Value,source_type:&str,source_schema:u32,source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.geometry.guide.cubic"{return Ok(None);}
        let payload=serde_json::to_value(decode(source_schema,source)?)?;
        self.validate(s,&payload)?;
        Ok(Some(payload))
    }
    fn edit_source_geometry(&self,s:u32,edited:&Value,source_type:&str,source_schema:u32,_source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.geometry.guide.cubic"||source_schema!=1{return Ok(None);}
        Ok(Some(serde_json::to_value(decode(s,edited)?)?))
    }
    fn validate(&self,schema:u32,payload:&Value)->Result<()> { decode(schema,payload).map(|_|()) }
    fn geometry(&self)->Option<&dyn GeometryProvider> { Some(self) }
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,schema:u32,payload:&Value,out:&mut Vec<Primitive>)->Result<()> {
        let [a,b,c,d]=decode(schema,payload)?.points;
        out.push(Primitive::Path { commands:vec![PathCommand::Move(a),PathCommand::Cubic(b,c,d)],fill:None,stroke:Some(Stroke {color:Color(100,72,160),width:2., opacity: 1. }) });
        Ok(())
    }
}
impl GeometryProvider for CubicType {
    fn anchor_names(&self)->&[&str]{&["start","end","midpoint"]}
    fn continuation_direction(&self,s:u32,v:&Value,f:&canvas_core::FeatureCoordinate)->Result<Option<Point>>{
        if !f.coordinate.is_null(){return Ok(None);}
        let [a,b,c,d]=decode(s,v)?.points;
        let (origin,inside)=match f.feature.as_str(){
            "start"=>(a,[b,c,d]),"end"=>(d,[c,b,a]),_=>return Ok(None),
        };
        Ok(inside.into_iter().map(|p|Point::new(origin.x-p.x,origin.y-p.y)).find(|v|v.x.hypot(v.y)>1e-12))
    }
    fn curve_names(&self)->&[&str]{&["curve"]}
    fn snap_bounds(&self,s:u32,p:&Value)->Result<Option<[f64;4]>>{
        let c=decode(s,p)?;Ok(Some(c.points.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)])))
    }
    fn anchors(&self,schema:u32,payload:&Value)->Result<Vec<Point>> {
        let curve=decode(schema,payload)?;
        Ok(vec![curve.points[0],curve.points[3],curve.point_at(0.5)])
    }
    fn curves(&self,schema:u32,payload:&Value)->Result<Vec<Box<dyn Curve>>> { Ok(vec![Box::new(decode(schema,payload)?)]) }
}
fn cubic_method(s:&Value)->&str{s["cubic_method"].as_str().unwrap_or("endpoint-tangents")}
impl Construction for CubicType{
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn scenario_position_only(&self)->bool{true}
    fn linked_reference_type(&self)->Option<&'static str>{Some("phenix.geometry.guide.cubic")}
    fn representations(&self)->Vec<(&'static str,Value)>{
        [("Endpoint tangents","endpoint-tangents"),("Control points","control-points"),("Four curve points","interpolate")].into_iter()
            .map(|(label,id)|(label,serde_json::json!({"cubic_method":id}))).collect()
    }
    fn representation_icons(&self)->Vec<canvas_core::ChoiceIcon>{
        const CURVE:&str="M 4 18 C 6.5 5 17.5 5 20 18";
        ["M 4 18 L 6.5 5 M 20 18 L 17.5 5","M 4 18 L 6.5 5 H 17.5 L 20 18","M 4 18 h .01 M 8 9 h .01 M 16 9 h .01 M 20 18 h .01"]
            .into_iter().map(|accent|canvas_core::ChoiceIcon{path:CURVE,accent:Some(accent)}).collect()
    }
    fn construction_parameters(&self)->Vec<canvas_core::Parameter>{
        vec![canvas_core::Parameter::choice("cubic_method","Construction method",serde_json::json!("endpoint-tangents"),
            self.representations().into_iter().map(|(label,v)|(label,v["cubic_method"].clone())).collect())]
    }
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Bézier"}
    fn icon(&self)->Option<&'static str>{Some("M 4.5 18 C 7 6 16.5 6 19.5 17 M 4.5 18 L 5.5 9 M 19.5 17 L 17.5 8 M 4.5 7 H 6.5 V 9 H 4.5 Z M 16.5 6 H 18.5 V 8 H 16.5 Z")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"})}
    fn outline_color(&self)->Option<[u8;3]>{Some([100,72,160])}
    fn capture_parameters(&self)->Vec<canvas_core::Parameter>{
        use canvas_core::Parameter;
        vec![
            Parameter::toggle("tangent_snap","Snap connected tangents",true).quick("M 4 17 C 7.5 17 10 14.5 12 12 C 14 9.5 16.5 7 20 7 M 7 16 L 17 8"),
            Parameter::number("tangent_acquire","Tangent capture angle (°)",5.,0.,90.,&[1.,3.,5.,10.,15.,20.]).advanced()
                .visible_when("tangent_snap",serde_json::json!(true)).describe("Acquire exact continuation when the measured angle is within this tolerance."),
            Parameter::number("tangent_release","Tangent release angle (°)",20.,1.,180.,&[10.,15.,20.,30.,45.,90.]).advanced()
                .visible_when("tangent_snap",serde_json::json!(true)).describe("Once aligned, release only beyond this angle; then the narrower capture range applies again."),
            Parameter::number("tangent_baseline","Minimum tangent measurement (px)",12.,1.,64.,&[4.,8.,12.,16.,24.,32.]).advanced()
                .visible_when("tangent_snap",serde_json::json!(true)).describe("Ignore angular changes too close to the pointer origin. The last reliable snap state remains active until the pointer is far enough away."),
        ]
    }
    fn interaction_defaults(&self,profile:canvas_core::InteractionProfile,parameters:&mut [canvas_core::Parameter]){
        if let Some(p)=parameters.iter_mut().find(|p|p.key=="tangent_snap"){p.default=serde_json::json!(profile.is_construction());}
    }
    fn constrain_tangent(&self,_index:usize,anchor:Point,raw:Point,target:Option<&canvas_core::GeometryAnchor>,samples:&[canvas_core::PointerSample],ctx:&canvas_core::ToolRead<'_>,s:&Value)->Result<Point>{
        if !s["tangent_snap"].as_bool().unwrap_or(true){return Ok(raw);}
        let Some(target)=target else{return Ok(raw);};
        let Some(dir)=ctx.continuation_direction(target)?else{return Ok(raw);};
        let Some(first)=samples.first()else{return Ok(raw);};
        let mut latch=canvas_core::SnapLatch::new(s["tangent_acquire"].as_f64().unwrap_or(5.),s["tangent_release"].as_f64().unwrap_or(20.));
        let baseline=s["tangent_baseline"].as_f64().unwrap_or(12.);
        // Use the original pointer origin, not consecutive event positions.
        // Near the origin there is insufficient angular evidence: preserve
        // the previous reliable latch state rather than flickering on jitter.
        // Replay raw samples so preview and commit agree.
        let mut aligned=false;
        for sample in samples.iter().skip(1){
            let displacement=Point::new(sample.position.x-first.position.x,sample.position.y-first.position.y);
            aligned=latch.update_direction(dir,displacement,baseline);
        }
        let length=(raw.x-anchor.x).hypot(raw.y-anchor.y);
        Ok(if aligned{Point::new(anchor.x+dir.x*length,anchor.y+dir.y*length)}else{raw})
    }
    fn capture_guides(&self,points:&[Point],settings:&Value,view:canvas_core::Viewport)->Option<Vec<Primitive>>{
        if cubic_method(settings)!="endpoint-tangents"{
            let r=3.5/view.scale;
            let mut out=vec![];
            for &p in points{
                out.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(p.x-r,p.y-r)),PathCommand::Line(Point::new(p.x+r,p.y-r)),PathCommand::Line(Point::new(p.x+r,p.y+r)),PathCommand::Line(Point::new(p.x-r,p.y+r)),PathCommand::Close],fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.5/view.scale,opacity:1.})});
            }
            if cubic_method(settings)=="control-points"&&points.len()>1{
                let commands=points.iter().enumerate().map(|(i,&p)|if i==0{PathCommand::Move(p)}else{PathCommand::Line(p)}).collect();
                out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1./view.scale,opacity:0.65})});
            }
            return Some(out);
        }
        // Explicit start/end anchors and hollow control points show the
        // actual cubic definition without suggesting extra ink strokes.
        let mut out=vec![];
        let color=Color(70,140,230);
        let stroke=|commands,width|Primitive::Path{commands,fill:None,stroke:Some(Stroke{color,width,opacity:0.9})};
        for pair in points.chunks_exact(2){
            let (a,b)=(pair[0],pair[1]);
            let r=3.5/view.scale;
            out.push(stroke(vec![PathCommand::Move(a),PathCommand::Line(b)],1./view.scale));
            out.push(stroke(vec![PathCommand::Move(Point::new(a.x-r,a.y-r)),PathCommand::Line(Point::new(a.x+r,a.y-r)),PathCommand::Line(Point::new(a.x+r,a.y+r)),PathCommand::Line(Point::new(a.x-r,a.y+r)),PathCommand::Close],1.5/view.scale));
            if (a.x-b.x).hypot(a.y-b.y)>r{
                let ring=(0..=16).map(|i|{let t=i as f64*std::f64::consts::TAU/16.;let p=Point::new(b.x+r*t.cos(),b.y+r*t.sin());if i==0{PathCommand::Move(p)}else{PathCommand::Line(p)}}).collect();
                out.push(stroke(ring,1.5/view.scale));
            }
        }
        Some(out)
    }
    fn capture_flow(&self,s:&Value)->canvas_core::CaptureFlow{
        use canvas_core::CaptureFlow;
        let flow=if cubic_method(s)=="endpoint-tangents"{
            CaptureFlow::new(&[Capture::Tangent,Capture::Tangent]).bind(&[(0,"start"),(2,"end")])
        }else{
            CaptureFlow::new(&[Capture::Point,Capture::Point,Capture::Point,Capture::Point])
                .bind(&[(0,"start"),(3,"end")])
        };
        flow.crossing_point("phenix.geometry.guide.point")
    }
    fn scenario_points(&self,s:&Value)->Option<Vec<Point>>{
        let b=canvas_core::CubicBernstein{points:[Point::new(25.,40.),Point::new(50.,15.),Point::new(155.,100.),Point::new(125.,75.)]};
        Some(match cubic_method(s){
            "control-points"=>b.points.to_vec(),
            "interpolate"=>canvas_core::CubicInterpolation::from(b).points.to_vec(),
            _=>vec![b.points[0],b.points[1],b.points[3],b.points[2]]
        })
    }
    fn capture_hint(&self,step:usize,s:&Value)->Option<&'static str>{
        Some(match cubic_method(s){
            "control-points"=>["Choose start","Choose outgoing control","Choose incoming control","Choose end"][step.min(3)],
            "interpolate"=>["Choose start","Choose first curve point","Choose second curve point","Choose end"][step.min(3)],
            _=>if step==0{"Drag from start anchor toward first handle"}else{"Drag from end anchor toward incoming handle · release to create"}
        })
    }
    fn build(&self,p:&[Point],settings:&Value)->Result<ObjectDraft>{
        let [a,b,c,d]:[Point;4]=p.try_into().map_err(|_|"incomplete cubic definition")?;
        let points=match cubic_method(settings){
            "control-points"=>[a,b,c,d],
            "interpolate"=>canvas_core::CubicBernstein::from(canvas_core::CubicInterpolation{points:[a,b,c,d]}).points,
            _=>[a,b,d,c]
        };
        let payload=serde_json::to_value(Cubic{points})?;
        decode(1,&payload)?;Ok(ObjectDraft::local(payload))
    }
}
impl PayloadEditing for CubicType{
    fn editing_representations(&self)->Vec<canvas_core::EditingRepresentation>{
        use canvas_core::EditingRepresentation as Mode;
        vec![Mode{id:"endpoint-tangents",label:"Endpoints + tangents"},Mode{id:"control-points",label:"Independent control points"},Mode{id:"interpolate",label:"Four curve points"}]
    }
    fn default_editing_representation(&self,_s:u32,_v:&Value,method:Option<&Value>)->Option<&'static str>{
        Some(match method.map(cubic_method){Some("control-points")=>"control-points",Some("interpolate")=>"interpolate",_=>"endpoint-tangents"})
    }
    fn representation_handles(&self,s:u32,v:&Value,method:Option<&Value>,_t:canvas_core::Transform)->Result<Vec<CanvasControl>>{
        if self.active_editing_representation(s,v,method)!=Some("interpolate"){return self.handles(s,v);}
        let samples=canvas_core::CubicInterpolation::from(decode(s,v)?.bernstein());
        Ok(["start","view-curve-1","view-curve-2","end"].into_iter().zip(samples.points).map(|(key,p)|CanvasControl::handle(key,p)).collect())
    }
    fn edit_in_representation(&self,s:u32,v:&Value,method:Option<&Value>,_t:canvas_core::Transform,key:&str,p:Point)->Result<Value>{
        let mut c=decode(s,v)?;
        match self.active_editing_representation(s,v,method){
            Some("control-points")=>{
                let i=["start","outgoing","incoming","end"].iter().position(|k|*k==key).ok_or("unknown control point")?;
                c.points[i]=p;
            }
            Some("interpolate")=>{
                let i=["start","view-curve-1","view-curve-2","end"].iter().position(|k|*k==key).ok_or("unknown interpolation point")?;
                let mut samples=canvas_core::CubicInterpolation::from(c.bernstein());
                samples.points[i]=p;
                c.points=canvas_core::CubicBernstein::from(samples).points;
            }
            _=>return self.edit(s,v,key,p)
        }
        let value=serde_json::to_value(c)?;decode(s,&value)?;Ok(value)
    }
    fn method_guides(&self,s:u32,v:&Value,method:Option<&Value>)->Result<Vec<(Point,Point)>>{
        match self.active_editing_representation(s,v,method){
            Some("interpolate")=>Ok(vec![]),
            Some("control-points")=>Ok(decode(s,v)?.points.windows(2).map(|w|(w[0],w[1])).collect()),
            _=>self.guide_lines(s,v)
        }
    }
    fn apply_geometry_points(&self,s:u32,v:&Value,points:&std::collections::BTreeMap<String,Point>)->Result<Option<Value>>{
        let mut c=decode(s,v)?;
        for (name,&p) in points{
            let (i,j)=match name.as_str(){"start"=>(0,1),"end"=>(3,2),_=>return Err("unknown Bézier attachment".into())};
            c.points[j].x+=p.x-c.points[i].x;c.points[j].y+=p.y-c.points[i].y;c.points[i]=p;
        }
        Ok(Some(serde_json::to_value(c)?))
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let c=decode(s,v)?;
        Ok(["start","outgoing","incoming","end"].into_iter().zip(c.points).map(|(key,p)|match key{
            "incoming"|"outgoing"=>CanvasControl::tangent_handle(key,p),_=>CanvasControl::handle(key,p)
        }).collect())
    }
    fn guide_lines(&self,s:u32,v:&Value)->Result<Vec<(Point,Point)>>{
        let [a,b,c,d]=decode(s,v)?.points;Ok(vec![(a,b),(d,c)])
    }
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        let mut c=decode(s,v)?;
        let i=["start","outgoing","incoming","end"].iter().position(|k|*k==key).ok_or("unknown Bézier handle")?;
        if i==0||i==3{
            let j=if i==0{1}else{2};
            c.points[j].x+=p.x-c.points[i].x;c.points[j].y+=p.y-c.points[i].y;
        }
        c.points[i]=p;Ok(serde_json::to_value(c)?)
    }
}
// Keep the stored phenix.geometry.* identifiers independent of package ownership.
pub(super) fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(), phenix_plugin::Failure> {
    use canvas_core::{ConversionContribution,CubicBernstein,CubicHermite,CubicPower,CubicInterpolation};
    r.add(ConversionContribution::typed::<CubicBernstein,CubicHermite,_>("phenix.math.bernstein-hermite",100,|v|{
        let out=CubicHermite::from(*v);out.finite().then_some(out)
    }))?;
    r.add(ConversionContribution::typed::<CubicHermite,CubicBernstein,_>("phenix.math.hermite-bernstein",100,|v|{
        let out=CubicBernstein::from(*v);out.finite().then_some(out)
    }))?;
    r.add(ConversionContribution::typed::<CubicBernstein,CubicPower,_>("phenix.math.bernstein-power",100,|v|{
        let out=CubicPower::from(*v);out.finite().then_some(out)
    }))?;
    r.add(ConversionContribution::typed::<CubicPower,CubicBernstein,_>("phenix.math.power-bernstein",100,|v|{
        let out=CubicBernstein::from(*v);out.finite().then_some(out)
    }))?;
    r.add(ConversionContribution::typed::<CubicBernstein,CubicInterpolation,_>("phenix.math.bernstein-interpolation",100,|v|{
        let out=CubicInterpolation::from(*v);(CubicBernstein{points:out.points}).finite().then_some(out)
    }))?;
    r.add(ConversionContribution::typed::<CubicInterpolation,CubicBernstein,_>("phenix.math.interpolation-bernstein",100,|v|{
        let out=CubicBernstein::from(*v);out.finite().then_some(out)
    }))?;
    r.add(ObjectContribution(Box::new(CubicType)))?;
    r.add(ToolContribution(Box::new(ConstructionTool(CubicType))))?;
    canvas_core::register_reference(r,||CubicType,"phenix.geometry.guide.cubic","phenix.geometry.construct.cubic","Construct Bézier")?;
    r.add(Workspace::new("phenix.geometry.vector","Vector",&[TOOL]))
}


#[cfg(test)]
mod representation_tests{
    use super::*;
    use canvas_core::{CubicBernstein,CubicHermite,CubicInterpolation,Transform};
    use serde_json::json;
    #[test]
    fn cubic_creation_modes_and_editing_semantics_share_exact_geometry()->Result<()>{
        let t=CubicType;
        let original=CubicBernstein{points:[Point::new(20.,40.),Point::new(50.,10.),Point::new(110.,110.),Point::new(150.,70.)]};
        let [a,b,c,d]=original.points;
        let tangent=t.build(&[a,b,d,c],&json!({"cubic_method":"endpoint-tangents"}))?;
        let controls=t.build(&[a,b,c,d],&json!({"cubic_method":"control-points"}))?;
        let samples=t.build(&CubicInterpolation::from(original).points,&json!({"cubic_method":"interpolate"}))?;
        assert_eq!(tangent.payload,controls.payload);
        let close=|a:Point,b:Point|assert!((a-b).hypot()<1e-8,"{a:?} != {b:?}");
        for (x,y) in decode(1,&samples.payload)?.points.into_iter().zip(original.points){close(x,y);}
        let moved=Point::new(10.,70.);
        let independent=t.edit_in_representation(1,&controls.payload,Some(&json!({"editing_representation":"control-points"})),Transform::default(),"start",moved)?;
        assert_eq!(decode(1,&independent)?.points,[moved,b,c,d]);
        let hermite=t.edit_in_representation(1,&tangent.payload,None,Transform::default(),"start",moved)?;
        let h=CubicHermite::from(decode(1,&hermite)?.bernstein());
        assert_eq!(h.start_derivative,CubicHermite::from(original).start_derivative);
        let mode=json!({"editing_representation":"interpolate"});
        let before=t.representation_handles(1,&tangent.payload,Some(&mode),Transform::default())?;
        let target=Point::new(60.,100.);
        let edited=t.edit_in_representation(1,&tangent.payload,Some(&mode),Transform::default(),"view-curve-1",target)?;
        let after=t.representation_handles(1,&edited,Some(&mode),Transform::default())?;
        close(after[1].position,target);
        for i in [0,2,3]{close(before[i].position,after[i].position);}
        Ok(())
    }
}
