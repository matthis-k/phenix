use canvas_core::{Color,Curve,GeometryProvider,Capture,Construction,ConstructionTool,ObjectDraft,PayloadEditing,CanvasControl,ObjectContribution,ObjectType,PathCommand,Point, Primitive,Result,Stroke,ToolContribution,Workspace};
use serde::{Deserialize,Serialize};
use serde_json::Value;
pub const TYPE:&str="phenix.paths.cubic";
pub const TOOL:&str="phenix.paths.cubic-tool";
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Cubic { pub points:[Point;4] }
fn decode(schema:u32,payload:&Value)->Result<Cubic> {
    if schema!=1 { return Err("unsupported cubic schema".into()); }
    let curve:Cubic=serde_json::from_value(payload.clone())?;
    if !curve.points.iter().all(|p|p.x.is_finite() && p.y.is_finite()) { return Err("invalid cubic".into()); }
    Ok(curve)
}
impl Cubic {
    fn math(&self)->canvas_core::KurboCurve<canvas_core::kurbo::CubicBez>{
        use canvas_core::kurbo::{CubicBez,Point as MathPoint};
        let [a,b,c,d]=self.points.map(MathPoint::from);
        canvas_core::KurboCurve(CubicBez::new(a,b,c,d))
    }
}
impl Curve for Cubic {
    fn point_at(&self,t:f64)->Point{self.math().point_at(t)}
    fn project(&self,q:Point,t:canvas_core::Transform)->Option<canvas_core::Projection>{self.math().project(q,t)}
    fn arc_length(&self,start:f64,end:f64,t:canvas_core::Transform)->f64{self.math().arc_length(start,end,t)}
}
pub struct CubicType;
impl ObjectType for CubicType {
    fn present(&self,s:canvas_core::PresentationSubject<'_>,out:&mut canvas_core::Presentation)->Result<()>{
        let c=decode(s.schema,s.payload)?;let [a,b,d,e]=c.points.map(|p|s.transform.apply(p));
        out.distance(a,b,"",Point::new(b.y-a.y,a.x-b.x));out.distance(e,d,"",Point::new(e.y-d.y,d.x-e.x));
        let at=|t|s.transform.apply(c.point_at(t));let len=c.arc_length(0.,1.,s.transform);
        let mid=at(0.5);out.measurement_origin=Some(mid);let before=at(0.49);let after=at(0.51);out.measure(canvas_core::Quantity::Length(len),"L ",mid,Point::new(after.y-before.y,before.x-after.x),14.);Ok(())
    }
    fn id(&self)-> &'static str { TYPE }
    fn equivalent_geometry_source_type(&self)->Option<&'static str>{Some("phenix.paths.guide.cubic")}
    fn apply_source_geometry(&self,s:u32,_payload:&Value,source_type:&str,source_schema:u32,source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.paths.guide.cubic"{return Ok(None);}
        let payload=serde_json::to_value(decode(source_schema,source)?)?;
        self.validate(s,&payload)?;
        Ok(Some(payload))
    }
    fn edit_source_geometry(&self,s:u32,edited:&Value,source_type:&str,source_schema:u32,_source:&Value)->Result<Option<Value>>{
        if source_type!="phenix.paths.guide.cubic"||source_schema!=1{return Ok(None);}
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
impl Construction for CubicType{
    fn scenario_position_only(&self)->bool{true}
    fn linked_reference_type(&self)->Option<&'static str>{Some("phenix.paths.guide.cubic")}
    fn attachment_handles(&self,_:&Value)->Vec<(usize,&'static str)>{vec![(0,"start"),(2,"end")]}
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Bézier"}
    fn icon(&self)->Option<&'static str>{Some("M 3 20 C 5 3 17 3 21 17 M 3 20 L 5 3 M 17 3 L 21 17 M 3 20 L 3 20 M 21 17 L 21 17")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"})}
    fn outline_color(&self)->Option<[u8;3]>{Some([100,72,160])}
    fn capture_parameters(&self)->Vec<canvas_core::Parameter>{
        use canvas_core::Parameter;
        vec![
            Parameter::toggle("tangent_snap","Snap connected tangents",true).quick("M 2 18 Q 8 18 12 12 Q 16 6 22 6 M 6 18 L 18 6"),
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
    fn capture_guides(&self,points:&[Point],_:&Value,view:canvas_core::Viewport)->Option<Vec<Primitive>>{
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
    fn captures(&self,_settings:&Value)->&'static [Capture]{&[Capture::Tangent,Capture::Tangent]}
    fn scenario_points(&self,_:&Value)->Option<Vec<Point>>{Some(vec![Point::new(25.,40.),Point::new(50.,15.),Point::new(125.,75.),Point::new(155.,100.)])}
    fn capture_hint(&self,step:usize,_settings:&Value)->Option<&'static str>{Some(if step==0{"Drag from start anchor toward first handle"}else{"Drag from end anchor toward incoming handle · release to create"})}
    fn build(&self,p:&[Point],_settings:&Value)->Result<ObjectDraft>{
        Ok(ObjectDraft::local(serde_json::to_value(Cubic{points:[p[0],p[1],p[3],p[2]]})?))
    }
}
impl PayloadEditing for CubicType{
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
        Ok(["start","outgoing","incoming","end"].into_iter().zip(c.points).map(|(key,p)|CanvasControl::handle(key,p)).collect())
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
pub struct PathsPlugin;
impl phenix_plugin::PluginInstance for PathsPlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure> {
        r.add(ObjectContribution(Box::new(CubicType)))?;
        r.add(ToolContribution(Box::new(ConstructionTool(CubicType))))?;
        canvas_core::register_reference(r,||CubicType,"phenix.paths.guide.cubic","phenix.paths.construct.cubic","Construct Bézier")?;
        r.add(Workspace::new("phenix.paths.vector","Vector",&[TOOL]))
    }
}
