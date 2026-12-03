use canvas_core::{Brush,BrushTool,Parameter,PointerSample,ToolRead,Color, ObjectType, PathCommand, Point, Primitive, Result, Stroke, Tool};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub mod texture;
mod erase;
use texture::Texture;

pub const TYPE: &str = "phenix.ink.stroke";
pub const TOOL: &str = "phenix.ink.pen";
/// Stored ink samples use the same device-neutral representation as input.
pub type Sample=PointerSample;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ink {
    pub samples: Vec<Sample>, pub width: f64,
    #[serde(default)] pub smoothing: f64,
    #[serde(default = "default_color")] pub color: [u8;3],
    #[serde(default = "opaque")] pub opacity: f64,
    #[serde(default = "yes")] pub pressure: bool,
    #[serde(default)] pub pressure_opacity:f64,
    #[serde(default)] pub uniform_coverage:bool,
    /// Map raw normalized pressure into the brush's effective pressure range.
    #[serde(default="full_pressure_range")] pub pressure_range:[f64;2],
    #[serde(default = "opaque")] pub flow:f64,
    #[serde(default,skip_serializing_if="Option::is_none")] pub texture:Option<Texture>,
}
fn default_color()->[u8;3] { [39,72,108] }
fn opaque()->f64 { 1. }
fn full_pressure_range()->[f64;2]{[0.,1.]}
fn map_pressure(p:f64,[lo,hi]:[f64;2])->f64{
    lo+p.clamp(0.,1.)*(hi-lo)
}
fn yes()->bool { true }
fn decode(schema: u32, value: &Value) -> Result<Ink> {
    if schema != 1 { return Err("unsupported ink schema".into()); }
    let ink=Ink::deserialize(value)?;
    validate_ink(&ink)?;
    Ok(ink)
}
fn validate_ink(ink:&Ink)->Result<()>{
    if ink.samples.is_empty() || !(0.01..=1.).contains(&ink.opacity) || !(0. ..=1.).contains(&ink.pressure_opacity) || !(0.01..=1.).contains(&ink.flow) || !ink.width.is_finite() || ink.width <= 0. || !(0. ..=1.).contains(&ink.smoothing) || ink.samples.iter().any(|s|s.validate().is_err()) { return Err("invalid ink".into()); }
    let [lo,hi]=ink.pressure_range;
    if !(0. ..=1.).contains(&lo)||!(lo..=1.).contains(&hi){return Err("invalid pressure range".into());}
    if ink.uniform_coverage&&(ink.texture.is_some()||ink.pressure||ink.pressure_opacity!=0.){return Err("uniform coverage requires constant-width, constant-opacity ink".into());}
    if let Some(t)=ink.texture{
        t.validate()?;
        // Analytic contacts do not expand into explicit grain candidates.
        // Do not reject valid document data using the old dab-work estimate.
        // The portable dab renderer still enforces its own allocation guard.
        if analytic_contact_material(t){
            // Bound spatial footprint, not total traversed distance. A
            // million overlapping passes do not occupy a million tiles.
            // Retain a conservative document-space extent guard until
            // region-based portable evaluation can handle arbitrary extents.
            let first=ink.samples[0].position;
            let (mut l,mut r,mut top,mut bottom)=(first.x,first.x,first.y,first.y);
            for s in &ink.samples{
                l=l.min(s.position.x);r=r.max(s.position.x);
                top=top.min(s.position.y);bottom=bottom.max(s.position.y);
            }
            const MAX_SPATIAL_EXTENT:f64=1_000_000.;
            if (r-l).max(bottom-top).max(ink.width*(1.+t.tilt_gain))>MAX_SPATIAL_EXTENT{
                return Err("analytic stroke exceeds supported spatial extent".into());
            }
        }else{texture::validate_samples(t,ink.width,&ink.samples)?;}
    }
    Ok(())
}
fn analytic_contact_material(t:Texture)->bool{t.base==0.&&t.accumulation>0.}
pub struct InkType;
impl ObjectType for InkType {
    fn id(&self) -> &'static str { TYPE }
    fn erasable(&self)->bool{true}
    fn contact_segments(&self,schema:u32,payload:&Value)->Result<Option<Vec<canvas_render::textured::Contact>>>{
        textured_contacts(schema,payload)
    }
    fn paint_bounds(&self,schema:u32,payload:&Value)->Result<Option<[f64;4]>>{
        let ink=decode(schema,payload)?;
        let geometry=InkGeometry::update(&ink,None);
        let mut bounds=[f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY];
        let mut add=|p:Point|{bounds=[bounds[0].min(p.x),bounds[1].min(p.y),bounds[2].max(p.x),bounds[3].max(p.y)];};
        for s in geometry.samples.values(){add(s.position);}
        for segment in geometry.segments.values(){
            match segment{PathCommand::Move(p)|PathCommand::Line(p)=>add(*p),PathCommand::Cubic(a,b,c)=>{add(*a);add(*b);add(*c);},PathCommand::Close=>{}}
        }
        // Include texture dab jitter and cap radius, even for the CPU reference.
        let margin=ink.width*ink.texture.map_or(1.,|t|1.+t.tilt_gain)+ink.texture.map_or(0.,|t|t.grain)+0.01;
        Ok(Some([bounds[0]-margin,bounds[1]-margin,bounds[2]+margin,bounds[3]+margin]))
    }
    fn uniform_coverage(&self,schema:u32,payload:&Value)->bool{
        schema==1&&payload["uniform_coverage"].as_bool().unwrap_or(false)
    }
    fn validate(&self, schema: u32, payload: &Value) -> Result<()> { decode(schema, payload).map(|_| ()) }
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        render_ink(decode(schema,payload)?,out)
    }
}
type CenterPoint=(Point,f64);
use canvas_core::{ParameterProfile,ParameterSweep,SweepViewport};
struct InkStyle<'a>{ink:&'a Ink,profile:Option<&'a ParameterProfile<'a>>}
impl InkStyle<'_>{
    fn value(&self,key:&str,p:Point,base:f64)->f64{self.profile.map_or(base,|f|f.value(key,p.x,base))}
    fn width(&self,p:Point)->f64{self.value("width",p,self.ink.width)}
    fn contact_width(&self,(p,pressure):CenterPoint)->f64{
        self.width(p)*if self.ink.pressure{0.1+0.9*pressure}else{1.}
    }
    fn alpha(&self,(p,pressure):CenterPoint)->f64{
        let response=self.value("pressure_opacity",p,self.ink.pressure_opacity);
        self.value("opacity",p,self.ink.opacity)*self.ink.flow*(1.-response+response*(0.06+0.94*pressure))
    }
    fn texture(&self,p:Point)->Option<Texture>{
        let mut t=self.ink.texture?;
        t.grain=self.value("grain",p,t.grain);t.strength=self.value("texture_strength",p,t.strength);
        t.coverage=self.value("coverage",p,t.coverage);t.base=self.value("base",p,t.base);
        t.edge=self.value("edge",p,t.edge);t.variation=self.value("variation",p,t.variation);
        t.tilt_gain=self.value("tilt_gain",p,t.tilt_gain);t.pressure_width=self.value("pressure_width",p,t.pressure_width);t.accumulation=self.value("accumulation",p,t.accumulation);
        t.hardness=t.hardness.map(|h|self.value("hardness",p,h));
        Some(t)
    }
    fn base(&self,p:Point)->f64{self.texture(p).map_or(1.,Texture::base_factor)}
    fn smoothing(&self,p:Point)->f64{self.value("smoothing",p,self.ink.smoothing)}
}
#[derive(Clone,PartialEq)]
struct CurvePiece{start:Sample,end:Sample,command:PathCommand}
type GpuPolylineCache=canvas_core::LocalSequence<CurvePiece,std::sync::Arc<Vec<Sample>>>;
type GpuContactCache=canvas_core::LocalSequence<Sample,Option<canvas_render::textured::Contact>>;
struct InkGeometry {
    smoothing:f64,
    pressure_range:[f64;2],
    samples:canvas_core::LocalSequence<Sample,Sample>,
    segments:canvas_core::LocalSequence<Sample,PathCommand>,
    width:f64,
    pressure:bool,
    flattened:Option<canvas_core::LocalSequence<CurvePiece,std::sync::Arc<Vec<CenterPoint>>>>,
    ribbon_style:(f64,bool,f64,f64,f64,f64),
    ribbon_history:Option<std::sync::Arc<canvas_core::LocalSequence<CenterPoint,canvas_core::RibbonSection>>>,
    texture_style:Option<(Texture,f64,bool,f64,f64,f64)>,
    texture_history:Option<std::sync::Arc<texture::TextureHistory>>,
    gpu_polyline:Option<std::sync::Arc<GpuPolylineCache>>,
    gpu_flattened:Option<std::sync::Arc<canvas_core::FlattenedSequence<Sample>>>,
    gpu_contacts:Option<std::sync::Arc<GpuContactCache>>,
    gpu_color:[u8;3],
}
impl InkGeometry{
    fn update(ink:&Ink,previous:Option<&Self>)->Self{Self::update_profile(ink,previous,None)}
    fn update_profile(ink:&Ink,previous:Option<&Self>,profile:Option<&ParameterProfile<'_>>)->Self{
        let style=InkStyle{ink,profile};
        let previous=previous.filter(|p|profile.is_none()&&p.smoothing==ink.smoothing&&p.pressure_range==ink.pressure_range);
        let samples=canvas_core::LocalSequence::update(previous.map(|p|&p.samples),&ink.samples,ink.samples.len(),1,|i|{
            let mut sample=smooth_at(&ink.samples,i,style.smoothing(ink.samples[i].position));
            sample.pressure=map_pressure(sample.pressure,ink.pressure_range);
            sample
        });
        let points=samples.values();
        let segments=canvas_core::LocalSequence::update(previous.map(|p|&p.segments),points,points.len()-1,2,|i|segment(points,i,style.smoothing(points[i].position)));
        let has_base=ink.texture.map_or(1.,Texture::base_factor)>0.||profile.is_some_and(|p|p.parameter.key=="base");
        let varying=has_base&&points.len()>1&&(profile.is_some()||(ink.pressure||ink.pressure_opacity!=0.)&&points.iter().any(|p|p.pressure!=points[0].pressure));
        let flattened=if varying{
            let pieces:Vec<_>=points.windows(2).zip(segments.values()).map(|(w,c)|CurvePiece{start:w[0],end:w[1],command:c.clone()}).collect();
            let previous=previous.filter(|p|p.width==ink.width&&p.pressure==ink.pressure).and_then(|p|p.flattened.as_ref());
            Some(canvas_core::LocalSequence::update_independent(previous,&pieces,pieces.len(),0,|i|{
                let width=|p:f64|if ink.pressure{ink.width*(0.1+0.9*p)}else{ink.width};
                std::sync::Arc::new(flatten_piece(&pieces[i],width))
            }))
        }else{None};
        let texture_style=ink.texture.map(|t|(t,ink.width,ink.pressure,ink.opacity,ink.flow,ink.pressure_opacity));
        let texture_history=previous.filter(|p|p.texture_style==texture_style).and_then(|p|p.texture_history.clone());
        let gpu_polyline=previous.filter(|p|p.texture_style==texture_style).and_then(|p|p.gpu_polyline.clone());
        let gpu_flattened=previous.filter(|p|p.texture_style==texture_style).and_then(|p|p.gpu_flattened.clone());
        let gpu_contacts=previous.filter(|p|p.texture_style==texture_style&&p.gpu_color==ink.color).and_then(|p|p.gpu_contacts.clone());
        let ribbon_style=(ink.width,ink.pressure,ink.opacity,ink.flow,ink.pressure_opacity,ink.texture.map_or(1.,Texture::base_factor));
        let ribbon_history=previous.filter(|p|p.ribbon_style==ribbon_style).and_then(|p|p.ribbon_history.clone());
        Self{smoothing:ink.smoothing,pressure_range:ink.pressure_range,samples,segments,width:ink.width,pressure:ink.pressure,flattened,ribbon_style,ribbon_history,texture_style,texture_history,gpu_polyline,gpu_flattened,gpu_contacts,gpu_color:ink.color}
    }
}
fn render_ink(ink:Ink,out:&mut Vec<Primitive>)->Result<()>{
    let mut geometry=InkGeometry::update(&ink,None);
    render_geometry(&ink,&mut geometry,false,out)
}
fn render_geometry(ink:&Ink,geometry:&mut InkGeometry,retain:bool,out:&mut Vec<Primitive>)->Result<()>{
    render_profile(ink,geometry,None,retain,out)
}
fn render_profile(ink:&Ink,geometry:&mut InkGeometry,profile:Option<&ParameterProfile<'_>>,retain:bool,out:&mut Vec<Primitive>)->Result<()>{
        let style=InkStyle{ink,profile};
        let samples=geometry.samples.values();
        let segments=geometry.segments.values();
        let [r,g,b]=ink.color;
        let color=Color(r,g,b);
        let alpha=|point:CenterPoint|style.alpha(point)*style.base(point.0);
        let width_at=|point:CenterPoint|style.contact_width(point);
        let has_base=style.base(samples[0].position)>0.||profile.is_some_and(|p|p.parameter.key=="base");
        if has_base {
            // Constant native path is the fast path; the same ribbon used
            // for variable-pressure ink also supports spatial properties.
            // A stationary contact can contain multiple pressure updates.
            // A ribbon has no direction in this case and would be empty.
            let stationary=samples.iter().all(|s|s.position==samples[0].position);
            if stationary || (profile.is_none() && ((!ink.pressure && ink.pressure_opacity==0.) || samples.iter().all(|s|s.pressure==samples[0].pressure))) {
                let first=samples[0].position;
                let pressure=if stationary{samples.iter().map(|s|s.pressure).fold(0.,f64::max)}else{samples[0].pressure};
                let point=(first,pressure);
                let mut commands=vec![PathCommand::Move(first)];
                if stationary { commands.push(PathCommand::Line(Point::new(first.x+0.001,first.y))); }
                else { commands.extend_from_slice(segments); }
                out.push(Primitive::Path {commands,fill:None,stroke:Some(Stroke{color,width:width_at(point),opacity:alpha(point)})});
            } else {
                let (sections,history)=ribbon(samples,geometry.flattened.as_ref().ok_or("missing ribbon tessellation")?.values(),width_at,alpha,geometry.ribbon_history.as_deref());
                geometry.ribbon_history=retain.then(||std::sync::Arc::new(history));
                out.push(Primitive::Ribbon{sections,color});
            }
        }
        if let Some(t)=ink.texture{
            let local=|sample:Sample|texture::DepositStyle{
                texture:style.texture(sample.position).unwrap_or(t),
                width:style.width(sample.position),
                contact_width:style.contact_width((sample.position,sample.pressure)),
                alpha:style.alpha((sample.position,sample.pressure)),
            };
            let history=texture::render(t,samples,segments.iter().cloned(),color,ink.width,local,profile.is_some(),geometry.texture_history.as_deref(),retain,out)?;
            geometry.texture_history=history.map(std::sync::Arc::new);
        }
        Ok(())
}
/// Adaptive centerline tessellation follows the actual cubic, not the
/// sampling frequency. Pressure is interpolated along each segment.
fn flatten_piece(piece:&CurvePiece,width:impl Fn(f64)->f64)->Vec<CenterPoint>{
    fn mix(a:Point,b:Point,t:f64)->Point{Point::new(a.x+(b.x-a.x)*t,a.y+(b.y-a.y)*t)}
    fn dist(a:Point,b:Point)->f64{(a.x-b.x).hypot(a.y-b.y)}
    fn subdivide(a:Point,b:Point,c:Point,d:Point,t0:f64,t1:f64,tol:f64,depth:u32,out:&mut Vec<(Point,f64)>){
        let chord=dist(a,d);
        let error=(dist(a,b)+dist(b,c)+dist(c,d)-chord).max(0.);
        // Also test deviation from the chord, which catches long, shallow curves.
        let cross=|p:Point|if chord>0.{((p.x-a.x)*(d.y-a.y)-(p.y-a.y)*(d.x-a.x)).abs()/chord}else{dist(p,a)};
        if depth>=9||(error<=tol&&cross(b)<=tol&&cross(c)<=tol){out.push((d,t1));return;}
        let ab=mix(a,b,0.5);let bc=mix(b,c,0.5);let cd=mix(c,d,0.5);
        let abc=mix(ab,bc,0.5);let bcd=mix(bc,cd,0.5);let mid=mix(abc,bcd,0.5);let tm=(t0+t1)/2.;
        subdivide(a,ab,abc,mid,t0,tm,tol,depth+1,out);subdivide(mid,bcd,cd,d,tm,t1,tol,depth+1,out);
    }

    let a=piece.start;let b=piece.end;
    let mut points=vec![];
    match piece.command.clone(){
        PathCommand::Cubic(p,q,r)=>subdivide(a.position,p,q,r,0.,1.,(width(a.pressure).min(width(b.pressure))*0.015).clamp(0.005,0.15),0,&mut points),
        _=>points.push((b.position,1.))
    }
    points.into_iter().map(|(p,t)|(p,a.pressure+(b.pressure-a.pressure)*t)).collect()
}
fn ribbon(samples:&[Sample],pieces:&[std::sync::Arc<Vec<CenterPoint>>],width:impl Fn(CenterPoint)->f64,alpha:impl Fn(CenterPoint)->f64,previous:Option<&canvas_core::LocalSequence<CenterPoint,canvas_core::RibbonSection>>)->(Vec<canvas_core::RibbonSection>,canvas_core::LocalSequence<CenterPoint,canvas_core::RibbonSection>){
    use canvas_core::RibbonSection;
    fn dist(a:Point,b:Point)->f64{(a.x-b.x).hypot(a.y-b.y)}
    let mut points=Vec::with_capacity(samples.len());
    points.push((samples[0].position,samples[0].pressure));
    for piece in pieces{
        for &(p,pressure) in piece.iter(){
            if points.last().is_none_or(|(last,_)|dist(*last,p)>1e-8){points.push((p,pressure));}
        }
    }
    if points.len()<2{return (vec![],canvas_core::LocalSequence::update(None,&points,0,0,|_|unreachable!()));}
    let unit=|a:Point,b:Point|{let l=dist(a,b);Point::new((b.x-a.x)/l,(b.y-a.y)/l)};
    let offset=|p:Point,n:Point,r:f64|Point::new(p.x+n.x*r,p.y+n.y*r);
    let section=|p:Point,n:Point,r:f64,a:f64|RibbonSection{left:offset(p,n,r),right:offset(p,n,-r),opacity:a};
    let mut out=Vec::with_capacity(points.len()+24);
    let start=unit(points[0].0,points[1].0);
    let end=unit(points[points.len()-2].0,points[points.len()-1].0);
    let cap=|out:&mut Vec<RibbonSection>,p:Point,t:Point,r:f64,a:f64,start:bool|{
        let n=Point::new(-t.y,t.x);
        for i in 0..=12{
            let angle=(i as f64/12.)*std::f64::consts::FRAC_PI_2;
            let (long,wide)=if start{(-angle.cos(),angle.sin())}else{(angle.sin(),angle.cos())};
            out.push(section(offset(p,t,r*long),n,r*wide,a));
        }
    };
    cap(&mut out,points[0].0,start,width(points[0])/2.,alpha(points[0]),true);
    // The output at index i depends on center points i, i+1 and i+2.
    // The shared local-sequence cache therefore retains every interior
    // section whose complete three-point neighborhood is unchanged.
    let history=canvas_core::LocalSequence::update(previous,&points,points.len()-2,2,|index|{
        let i=index+1;
        let p=points[i].0;let before=unit(points[i-1].0,p);let after=unit(p,points[i+1].0);
        let n=Point::new(-before.y-after.y,before.x+after.x);
        let l=n.x.hypot(n.y);
        let n=if l>1e-8{Point::new(n.x/l,n.y/l)}else{Point::new(-after.y,after.x)};
        // Miter only at a true corner, with a bound against cusps.
        let m=(n.x*(-after.y)+n.y*after.x).abs().max(0.5);
        section(p,n,width(points[i])/(2.*m),alpha(points[i]))
    });
    out.extend_from_slice(history.values());
    let last=*points.last().unwrap();
    cap(&mut out,last.0,end,width(last)/2.,alpha(last),false);
    (out,history)
}
pub const FINELINER:&str="phenix.ink.fineline";
pub const PENCIL:&str="phenix.ink.pencil";
/// Presets are ordinary brush values. External brushes can instead supply
/// another ObjectType and any build/render algorithm they need.
#[derive(Clone,Copy)]
pub struct InkBrush{
    id:&'static str,label:&'static str,icon:&'static str,width:f64,color:[u8;3],
    opacity:f64,smoothing:f64,pressure:bool,pressure_opacity:f64,flow:f64,
    texture:Option<Texture>,
}
const PEN:InkBrush=InkBrush{id:TOOL,label:"Ink pen",icon:"M 3 21 L 5 14 L 15 4 Q 17 2 19 4 L 20 5 Q 22 7 20 9 L 10 19 Z M 5 14 L 10 19 M 13 6 L 18 11",width:4.,color:[39,72,108],opacity:1.,smoothing:0.75,pressure:true,pressure_opacity:0.,flow:1.,texture:None};
const FINE:InkBrush=InkBrush{id:FINELINER,label:"Fineliner",icon:"M 4 20 L 5 15 L 16 4 L 20 8 L 9 19 Z M 13 7 L 17 11 M 5 15 L 9 19",width:1.5,pressure:false,..PEN};
const GRAPHITE:InkBrush=InkBrush{id:PENCIL,label:"Graphite",icon:"M 3 21 L 6 13 L 16 3 L 21 8 L 11 18 Z M 6 13 L 11 18 M 14 5 L 19 10 M 3 21 L 7 19",width:3.5,color:[90,90,90],opacity:0.95,smoothing:0.35,pressure:false,pressure_opacity:1.,flow:0.9,
    texture:Some(Texture{strength:1.,grain:0.32,coverage:0.92,base:0.,edge:0.25,variation:0.55,seed:0,tilt_gain:2.8,pressure_width:0.15,accumulation:1.,hardness:Some(0.25)}),..PEN};
const MARKER:InkBrush=InkBrush{id:HIGHLIGHT,label:"Highlight",icon:"M 3 17 L 12 8 L 18 14 L 9 23 L 3 23 Z M 12 8 L 16 4 Q 17 3 18 4 L 21 7 Q 22 8 21 9 L 18 14 M 3 20 L 6 23",width:16.,color:[244,207,45],opacity:0.32,smoothing:0.35,pressure:false,..PEN};
static INK_TYPE:InkType=InkType;
impl Brush for InkBrush{
    fn tool_id(&self)->&'static str{self.id}
    fn label(&self)->&'static str{self.label}
    fn icon(&self)->Option<&'static str>{Some(self.icon)}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.ink.brushes",label:"Brushes"})}
    fn object_type(&self)->&dyn ObjectType{&INK_TYPE}
    fn follow_guides_by_default(&self)->bool{self.id==FINELINER}
    fn uniform_coverage(&self,settings:&Value)->bool{
        self.id==HIGHLIGHT&&settings["uniform_coverage"].as_bool().unwrap_or(true)
    }
    fn scenario_methods(&self)->Vec<canvas_core::ScenarioMethod>{
        let mut methods:Vec<_>=["stroke","dot"].into_iter().map(canvas_core::ScenarioMethod::pointer).collect();
        if self.id==HIGHLIGHT{methods.push(canvas_core::ScenarioMethod::pointer("overlapping-strokes"));}
        if self.id==PENCIL{
            methods.push(canvas_core::ScenarioMethod::new("tilt-pressure",&["pen"]));
            methods.push(canvas_core::ScenarioMethod::pointer("pigment-buildup"));
            methods.push(canvas_core::ScenarioMethod::new("paper-contour",&["pen"]));
        }
        methods
    }
    fn scenarios(&self)->Vec<canvas_core::ToolScenario>{
        use canvas_core::{ScenarioStep,ScenarioExpectation,ToolScenario,POINTER_DEVICES,scenario_gesture};
        let mut cases=vec![];
        for (method,points) in [
            ("stroke",vec![Point::new(20.,40.),Point::new(40.,55.),Point::new(75.,35.),Point::new(110.,70.)]),
            ("dot",vec![Point::new(50.,50.)]),
        ]{
            for device in POINTER_DEVICES{
                cases.push(ToolScenario{method:method.into(),device:(*device).into(),steps:vec![
                    scenario_gesture(device,&points),
                    ScenarioStep::Expect(ScenarioExpectation{objects:Some(1),object_type:Some(TYPE.into()),..Default::default()})
                ]});
            }
        }
        if self.id==HIGHLIGHT{
            for device in POINTER_DEVICES{
                cases.push(ToolScenario{method:"overlapping-strokes".into(),device:(*device).into(),steps:vec![
                    scenario_gesture(device,&[Point::new(25.,50.),Point::new(120.,50.)]),
                    scenario_gesture(device,&[Point::new(70.,20.),Point::new(70.,85.)]),
                    ScenarioStep::Expect(ScenarioExpectation{objects:Some(2),object_type:Some(TYPE.into()),..Default::default()})
                ]});
            }
        }
        if self.id==PENCIL{
            // Rows compare the same pressure ramp under upright, intermediate
            // and side contact. All three are drawn by the actual brush.
            let mut steps=vec![];
            for (row,angle) in [0.,std::f64::consts::FRAC_PI_4,std::f64::consts::FRAC_PI_2].into_iter().enumerate(){
                let samples=(0..65).map(|i|{
                    let t=i as f64/64.;
                    let mut s=Sample::new(Point::new(25.+160.*t,35.+45.*row as f64),0.1+0.9*t);
                    s.tilt=Some(canvas_core::PenTilt{inclination:angle,azimuth:Some(std::f64::consts::FRAC_PI_2)});
                    s.time_ms=Some(i as f64*8.);s
                }).collect();
                steps.push(ScenarioStep::Gesture{tool:None,samples});
            }
            steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(3),object_type:Some(TYPE.into()),..Default::default()}));
            cases.push(ToolScenario{method:"tilt-pressure".into(),device:"pen".into(),steps});
            // Dedicated contour fixture: comparable long diagonal strokes,
            // different contact widths, same deterministic paper coordinates.
            let mut contour=vec![];
            for (row,width) in [5.,16.,32.].into_iter().enumerate(){
                contour.push(ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"width":width,"opacity":0.73,"hardness":0.35}})});
                let samples=(0..97).map(|i|{
                    let t=i as f64/96.;
                    let mut sample=Sample::new(Point::new(30.+180.*t,65.+65.*row as f64-38.*t),0.6);
                    sample.tilt=Some(canvas_core::PenTilt{inclination:1.05,azimuth:Some(1.0)});
                    sample.time_ms=Some(i as f64*8.);sample
                }).collect();
                contour.push(ScenarioStep::Gesture{tool:None,samples});
            }
            contour.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(3),object_type:Some(TYPE.into()),..Default::default()}));
            cases.push(ToolScenario{method:"paper-contour".into(),device:"pen".into(),steps:contour});
            // Repeated independent passes over one area. Undo/redo must
            // remove/restore only that pass while retaining the paper grain.
            for device in POINTER_DEVICES{
                let points=(0..65).map(|i|Point::new(30.+180.*i as f64/64.,60.)).collect::<Vec<_>>();
                let mut samples=canvas_core::scenario_samples(device,&points);
                if *device=="pen"{
                    for s in &mut samples{
                        s.pressure=0.4;
                        s.tilt=Some(canvas_core::PenTilt{inclination:1.2,azimuth:Some(std::f64::consts::FRAC_PI_2)});
                    }
                }
                let mut steps=vec![];
                for _ in 0..4{steps.push(ScenarioStep::Gesture{tool:None,samples:samples.clone()});}
                steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(4),object_type:Some(TYPE.into()),..Default::default()}));
                cases.push(ToolScenario{method:"pigment-buildup".into(),device:(*device).into(),steps});
            }
        }
        cases
    }
    fn parameters(&self)->Vec<Parameter>{
        let mut values=vec![
            Parameter::number("width","Size",self.width,0.1,100.,&[0.5,1.,1.5,2.5,4.,7.,12.,16.,24.,40.]).logarithmic().slider_style("width").describe("Stroke width in document units before pressure or tilt effects.").quick("M 3 5 L 21 5 M 3 12 L 21 12 M 3 19 L 21 19"),
            Parameter::color("color","Color",self.color).describe("Pigment color of new strokes.").quick("M 12 3 C 17 3 21 7 21 12 C 21 17 17 21 12 21 C 7 21 3 17 3 12 C 3 7 7 3 12 3 Z"),
            Parameter::number("opacity","Opacity",self.opacity*self.flow,0.01,1.,&[0.1,0.25,0.5,0.75,1.]).percent().slider_style("opacity").describe("Controls overall mark intensity. Hardness and pressure still affect graphite deposition.").quick("M 12 2 C 9 7 4 12 4 16 C 4 24 20 24 20 16 C 20 12 15 7 12 2 Z"),
            {
                let range=Parameter::range("pressure_range","Pressure effect range",[0.,1.],0.,1.).percent().describe("Map physical pressure into these effective endpoints. Equal endpoints give constant pressure. Affects only pressure-driven brush properties.");
                if self.pressure||self.pressure_opacity>0.||self.texture.is_some(){range}else{range.advanced()}
            },
            Parameter::number("pressure_opacity","Pressure → opacity",self.pressure_opacity,0.,1.,&[0.,0.5,1.]).percent().advanced().describe("How strongly effective stylus pressure changes mark opacity, independently of width and lead hardness."),
        ];
        values.push(Parameter::number("smoothing","Smoothing",self.smoothing,0.,1.,&[0.,0.35,0.6,0.75,1.]).percent().quick("M 3 16 Q 8 4 12 12 T 21 8").describe("Filters input jitter and smooths the centerline. Higher values reduce small irregularities."));
        if self.id==HIGHLIGHT{
            // Highlighters have constant coverage, independently of stylus force.
            values.retain(|p|!matches!(p.key,"pressure_range"|"pressure_opacity"));
            values.push(Parameter::toggle("uniform_coverage","Uniform overlap",true).advanced().describe("Keep same-color overlaps at the strongest opacity instead of accumulating darkness. Different colors still mix."));
        }
        if let Some(t)=self.texture{
            if let Some(h)=t.hardness{
                values.push(Parameter::number("hardness","Lead hardness",h,0.,1.,&[0.,0.25,0.5,0.75,1.]).percent().marks(&[(0.,"6B"),(0.25,"3B"),(0.5,"HB"),(0.75,"3H"),(1.,"6H")]).describe("Soft lead transfers more pigment at light pressure; hard lead transfers less even under heavy pressure. Pencil grades are approximate reference points on the continuous scale."));
            }
            values.extend([
                Parameter::number("texture_strength","Texture strength",t.strength,0.,1.,&[0.,0.25,0.5,0.75,1.]).percent().advanced().describe("Intensity of the grain deposits relative to the smooth base."),
                Parameter::number("grain","Grain size",t.grain,0.1,20.,&[0.2,0.5,1.,2.,4.]).advanced().describe("Size of individual pigment grains in document units."),
                Parameter::number("coverage","Coverage",t.coverage,0.,1.,&[0.25,0.5,0.75,1.]).percent().advanced().describe("Fraction of available paper contact sites that receive pigment."),
                Parameter::number("base","Smooth base",t.base,0.,if t.base==0.{0.}else{1.},if t.base==0.{&[0.]}else{&[0.,0.25,0.5,0.75,1.]}).percent().advanced().describe("Amount of smooth underlying pigment beneath the textured deposits."),
                Parameter::number("edge","Edge pigment",t.edge,0.,1.,&[0.,0.5,1.]).percent().advanced().describe("Reduces pigment toward the outer edges of the contact footprint."),
                Parameter::number("variation","Grain variation",t.variation,0.,1.,&[0.,0.5,1.]).percent().advanced().describe("Variation of pigment intensity caused by paper tooth."),
                Parameter::number("tilt_gain","Tilt shading",t.tilt_gain,0.,4.,&[0.,1.,2.,3.,4.]).advanced().describe("How much tilting the stylus expands the elliptical contact area."),
                Parameter::number("pressure_width","Upright pressure width effect",t.pressure_width,0.,0.5,&[0.,0.1,0.15,0.25,0.5]).percent().advanced().describe("Width variation from light to full pressure when upright. The effect fades to zero as the stylus tilts; pigment transfer remains pressure-sensitive."),
                Parameter::number("accumulation","Pigment buildup",t.accumulation,0.,1.,&[0.,0.5,1.]).percent().advanced().describe("How strongly retracing within one stroke builds up deposited pigment. Separate strokes also accumulate optically, approaching the pigment color."),
            ]);
        }
        values
    }
    // Preview and saved geometry use the same deposition model, grain and
    // resolution. Length may extend the tail but never replace its prefix.
    fn build(&self,samples:&[PointerSample],settings:&Value,_ctx:&ToolRead<'_>)->Result<Value>{
        Ok(serde_json::to_value(self.ink(samples,settings)?)?)
    }
    fn hover_footprint(&self,mut sample:PointerSample,settings:&Value,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        // Non-contact pressure is normally zero and does not predict
        // the next stroke. Show the maximum configured contact footprint.
        sample.pressure=1.;
        let ink=self.ink(&[sample],settings)?;
        sample.pressure=map_pressure(sample.pressure,ink.pressure_range);
        let style=InkStyle{ink:&ink,profile:None};
        let width=style.contact_width((sample.position,sample.pressure));
        let (major,minor)=ink.texture.map_or((width,width),|texture|texture.contact_axes(width,sample));
        let azimuth=sample.tilt.and_then(|t|t.azimuth);
        let minor=if azimuth.is_some(){minor}else{major};
        let a=azimuth.unwrap_or(0.);
        let (dx,dy)=(a.sin(),-a.cos());
        let commands=(0..=48).map(|i|{
            let angle=i as f64/48.*std::f64::consts::TAU;
            let x=major/2.*angle.cos();let y=minor/2.*angle.sin();
            let p=Point::new(sample.position.x+dx*x-dy*y,sample.position.y+dy*x+dx*y);
            if i==0{PathCommand::Move(p)}else{PathCommand::Line(p)}
        }).collect();
        out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(90,90,90),width:1./ctx.view.scale,opacity:0.85})});
        Ok(())
    }
    fn render_samples(&self,samples:&[PointerSample],settings:&Value,_ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        render_ink(self.ink(samples,settings)?,out)
    }
    fn settings_preview(&self,settings:&Value,viewport:SweepViewport,ctx:&ToolRead<'_>)->Result<Option<ParameterSweep>>{
        let width=settings["width"].as_f64().ok_or("missing preview width")?;
        let tilt_gain=settings["tilt_gain"].as_f64().unwrap_or(0.);
        let scale=(viewport.height*0.45/(width*(1.+tilt_gain))).min(ctx.view.scale);
        if !scale.is_finite()||scale<=0.{return Err("invalid preview scale".into());}
        let w=viewport.width/scale;let h=viewport.height/scale;
        let margin=(width*(1.+tilt_gain)/2.+2./scale).min(w*0.2);
        let samples=(0..65).map(|i|{
            let t=i as f64/64.;
            let x=margin+(w-2.*margin)*t;
            let y=h*(0.5+0.18*(t*std::f64::consts::TAU).sin())+0.5/scale*(i as f64*2.1).sin();
            let mut sample=Sample::new(Point::new(x,y),(std::f64::consts::PI*t).sin().clamp(0.,1.));
            if self.texture.is_some(){
                sample.tilt=Some(canvas_core::PenTilt{inclination:t*std::f64::consts::FRAC_PI_2,azimuth:Some(std::f64::consts::FRAC_PI_2)});
            }
            sample
        }).collect::<Vec<_>>();
        let mut paths=vec![];
        // The reference stroke has no captured guide, just like freehand
        // input beginning outside the snap radius.
        let mut settings=settings.clone();
        settings["follow_guides"]=Value::Bool(false);
        let ink=self.ink(&samples,&settings)?;
        if let Some(contacts)=contacts_for_ink(&ink)?{
            return Ok(Some(ParameterSweep{scale,paths,contacts}));
        }
        render_ink(ink,&mut paths)?;
        Ok(Some(ParameterSweep{scale,paths,contacts:vec![]}))
    }
    fn parameter_sweep(&self,parameter:&Parameter,settings:&Value,viewport:SweepViewport,ctx:&ToolRead<'_>)->Result<Option<ParameterSweep>>{
        use canvas_core::PenTilt;
        let key=parameter.key;
        if !matches!(key,"width"|"opacity"|"pressure_opacity"|"smoothing"|"texture_strength"|"grain"|"coverage"|"base"|"edge"|"variation"|"tilt_gain"|"pressure_width"|"accumulation"|"hardness"){return Ok(None);}
        // The help sample is freehand even when guide following is enabled.
        let mut sample_settings=settings.clone();
        sample_settings["follow_guides"]=Value::Bool(false);
        let width=if key=="width"{parameter.sweep_value(1.).ok_or("invalid width sweep")?}else{settings["width"].as_f64().ok_or("missing width")?};
        let tilt=if key=="tilt_gain"{0.7_f64}else{0.};
        let tilt_gain=if key=="tilt_gain"{parameter.sweep_value(1.).unwrap_or(0.)}else{settings["tilt_gain"].as_f64().unwrap_or(0.)};
        let scale=(viewport.height*0.7/(width*(1.+tilt_gain*tilt.sin().powi(2)))).min(ctx.view.scale);
        if !scale.is_finite()||scale<=0.{return Err("invalid preview scale".into());}
        let length=viewport.width/scale;
        let center=viewport.height/(2.*scale);
        let margin=width/2.;
        let count=129;
        let samples=(0..count).map(|i|{
            let t=i as f64/(count-1) as f64;
            let along=if key=="accumulation"{1.-(2.*t-1.).abs()}else{t};
            let x=along*(length+2.*margin)-margin;
            let y=if key=="smoothing"{center+((i as f64*2.1).sin()*2.+(t*std::f64::consts::TAU).sin()*2.)/scale}else{center};
            let mut s=PointerSample::new(Point::new(x,y),if matches!(key,"pressure_opacity"|"pressure_width"){0.35}else{0.75});
            s.time_ms=Some(i as f64*8.);
            if tilt>0.{s.tilt=Some(PenTilt{inclination:tilt,azimuth:Some(0.6)});}
            s
        }).collect::<Vec<_>>();
        let ink=self.ink(&samples,&sample_settings)?;
        let profile=ParameterProfile{parameter,start:0.,end:length};
        let mut geometry=InkGeometry::update_profile(&ink,None,Some(&profile));
        let mut paths=vec![];
        // A sweep must retain both endpoints' actual blend semantics.
        // Zero buildup and nonzero smooth base are outside the current
        // analytic contract, so those entire sweeps remain portable.
        if !matches!(key,"base"|"accumulation"){
            if let Some(contacts)=contacts_for_geometry_profile(&ink,&mut geometry,Some(&profile),false)?{
                return Ok(Some(ParameterSweep{scale,paths,contacts}));
            }
        }
        render_profile(&ink,&mut geometry,Some(&profile),false,&mut paths)?;
        Ok(Some(ParameterSweep{scale,paths,contacts:vec![]}))
    }
    fn contact_samples(&self,samples:&[PointerSample],settings:&Value,_ctx:&ToolRead<'_>,previous:Option<&canvas_core::PreviewState>)->Result<Option<(Vec<canvas_render::textured::Contact>,Option<canvas_core::PreviewState>)>>{
        if self.texture.is_none(){return Ok(None);}
        let ink=self.ink(samples,settings)?;
        if !ink.texture.is_some_and(analytic_contact_material){return Ok(None);}
        let mut geometry=InkGeometry::update(&ink,previous.and_then(|p|p.get::<InkGeometry>()));
        let contacts=contacts_for_geometry(&ink,&mut geometry,true)?;
        Ok(contacts.map(|contacts|(contacts,Some(canvas_core::PreviewState::new(geometry)))))
    }
    fn render_samples_incremental(&self,samples:&[PointerSample],settings:&Value,_ctx:&ToolRead<'_>,previous:Option<&canvas_core::PreviewState>,out:&mut Vec<Primitive>)->Result<Option<canvas_core::PreviewState>>{
        let ink=self.ink(samples,settings)?;
        let mut geometry=InkGeometry::update(&ink,previous.and_then(|p|p.get::<InkGeometry>()));
        render_geometry(&ink,&mut geometry,true,out)?;
        Ok(Some(canvas_core::PreviewState::new(geometry)))
    }
}
impl InkBrush{
    fn ink(&self,samples:&[PointerSample],settings:&Value)->Result<Ink>{
        let samples=samples.to_vec();
        let number=|key:&str|->Result<f64>{settings[key].as_f64().ok_or_else(||format!("missing parameter {key}").into())};
        let texture=if self.texture.is_some(){
            let first=samples.first().ok_or("empty texture stroke")?.position;
            Some(Texture{strength:number("texture_strength")?,grain:number("grain")?,coverage:number("coverage")?,
                base:number("base")?,edge:number("edge")?,variation:number("variation")?,
                seed:first.x.to_bits().rotate_left(17)^first.y.to_bits(),
                tilt_gain:number("tilt_gain")?,pressure_width:number("pressure_width")?,accumulation:number("accumulation")?,
                hardness:self.texture.and_then(|t|t.hardness).map(|_|number("hardness")).transpose()?})
        }else{None};
        let ink=Ink{samples,texture,width:number("width")?,color:serde_json::from_value(settings["color"].clone())?,
            opacity:number("opacity")?,flow:1.,pressure:self.pressure,
            pressure_range:settings.get("pressure_range").map(|v|serde_json::from_value(v.clone())).transpose()?.unwrap_or_else(full_pressure_range),
            uniform_coverage:self.uniform_coverage(settings),
            pressure_opacity:if self.id==HIGHLIGHT{0.}else{number("pressure_opacity")?},smoothing:if settings["follow_guides"].as_bool().unwrap_or(false){0.}else{number("smoothing")?}};
        validate_ink(&ink)?;
        Ok(ink)
    }
}
/// Constant-width Fineliner on exact contributed geometry. The source
/// path is materialized by core; style remains owned by this ink provider.
pub const FINELINER_PATH_TYPE:&str="phenix.ink.fineline-path";
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct FinelinerPath{
    pub paths:Vec<Vec<PathCommand>>,
    pub color:[u8;3],
    pub width:f64,
    pub opacity:f64,
}
impl Default for FinelinerPath{
    fn default()->Self{Self{paths:vec![],color:default_color(),width:FINE.width,opacity:1.}}
}
struct FinelinerPathType;
fn decode_fine_path(schema:u32,payload:&Value)->Result<FinelinerPath>{
    if schema!=1{return Err("unsupported fineliner path schema".into());}
    let path=FinelinerPath::deserialize(payload)?;
    if !path.width.is_finite()||path.width<=0.||!(0.01..=1.).contains(&path.opacity){return Err("invalid fineliner path style".into());}
    let finite=|p:Point|p.x.is_finite()&&p.y.is_finite();
    for commands in &path.paths{
        if !matches!(commands.first(),Some(PathCommand::Move(_))){return Err("path requires initial move".into());}
        for c in commands{
            if !match c{PathCommand::Move(p)|PathCommand::Line(p)=>finite(*p),PathCommand::Cubic(a,b,c)=>finite(*a)&&finite(*b)&&finite(*c),PathCommand::Close=>true}{
                return Err("invalid fineliner path coordinate".into());
            }
        }
    }
    Ok(path)
}
impl ObjectType for FinelinerPathType{
    fn id(&self)->&'static str{FINELINER_PATH_TYPE}
    fn validate(&self,s:u32,p:&Value)->Result<()>{decode_fine_path(s,p).map(|_|())}
    fn erasable(&self)->bool{true}
    fn render(&self,s:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let path=decode_fine_path(s,p)?;
        for commands in path.paths{
            out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(path.color[0],path.color[1],path.color[2]),width:path.width,opacity:path.opacity})});
        }
        Ok(())
    }
    fn apply_source_paths(&self,s:u32,p:&Value,paths:&[Vec<PathCommand>])->Result<Option<Value>>{
        let mut path=decode_fine_path(s,p)?;
        path.paths=paths.to_vec();
        let payload=serde_json::to_value(path)?;
        self.validate(s,&payload)?;
        Ok(Some(payload))
    }
}
pub struct InkPlugin;
impl phenix_plugin::PluginInstance for InkPlugin {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        into.add(canvas_core::ObjectContribution(Box::new(InkType)))?;
        into.add(canvas_core::ObjectContribution(Box::new(FinelinerPathType)))?;
        for brush in [PEN,FINE,GRAPHITE,MARKER]{into.add(canvas_core::ToolContribution(Box::new(BrushTool(brush))))?;}
        into.add(canvas_core::ToolContribution(Box::new(Eraser)))?;
        into.add(canvas_core::Workspace::new("phenix.ink.notes", "Notes", &[TOOL,FINELINER,PENCIL,HIGHLIGHT,ERASE]))?;
        Ok(())
    }
}

// Interpolate the filtered centerline with shared tangents. Raw mode stays a
// polyline. Limit handle length to avoid large overshoot at tight corners.
fn segment(samples:&[Sample],i:usize,strength:f64)->PathCommand {
    let a=samples[i].position;
    let b=samples[i+1].position;
    let len=(b.x-a.x).hypot(b.y-a.y);
    if len==0. {return PathCommand::Line(Point::new(b.x+0.001,b.y));}
    if strength==0. {return PathCommand::Line(b);}
    let prev=samples[i.saturating_sub(1)].position;
    let next=samples[(i+2).min(samples.len()-1)].position;
    // A tangent at a shared sample depends only on its immediate neighbors.
    // Normalize the tangent by adjacent segment lengths so uneven sampling
    // cannot amplify the curve. Opposite directions produce a cusp.
    let tangent=|before:Point,at:Point,after:Point| {
        let l=(at.x-before.x).hypot(at.y-before.y);
        let r=(after.x-at.x).hypot(after.y-at.y);
        let sum=l+r;
        if sum==0. {Point::new(0.,0.)} else {Point::new((after.x-before.x)/sum,(after.y-before.y)/sum)}
    };
    let ta=tangent(prev,a,b);
    let tb=tangent(a,b,next);
    // Both neighboring segments use the same tangent direction.
    // Strength controls handle length, not a blend with two different
    // chord directions (which introduced visible tangent discontinuities).
    let k=(0.15+0.85*strength)*len/3.;
    PathCommand::Cubic(Point::new(a.x+ta.x*k,a.y+ta.y*k),
        Point::new(b.x-tb.x*k,b.y-tb.y*k),b)
}
fn smooth_at(samples:&[Sample],i:usize,strength:f64)->Sample{
    let mut dst=samples[i];
    if i==0||i+1==samples.len(){return dst;}
    let mid=&samples[i];
    let a=samples[i-1].position;let b=samples[i+1].position;
    let left=(mid.position.x-a.x).hypot(mid.position.y-a.y);
    let right=(b.x-mid.position.x).hypot(b.y-mid.position.y);
    // Preserve an exactly stationary sample (including non-integer coordinates).
    if left+right==0.{return dst;}
    let t=left/(left+right);
    dst.position=Point::new(mid.position.x*(1.-strength)+(a.x+(b.x-a.x)*t)*strength,
        mid.position.y*(1.-strength)+(a.y+(b.y-a.y)*t)*strength);
    dst
}
#[cfg(test)]
fn smooth(samples:&[Sample],strength:f64)->Vec<Sample>{(0..samples.len()).map(|i|smooth_at(samples,i,strength)).collect()}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn smoothing_preserves_endpoints_and_pressure() {
        let samples=vec![Sample::new(Point::new(0.,0.),0.1),Sample::new(Point::new(1.,5.),0.9),Sample::new(Point::new(2.,0.),0.2)];
        let smoothed=smooth(&samples,0.5);
        assert_eq!(smoothed[0].position,samples[0].position);
        assert_eq!(smoothed[2].position,samples[2].position);
        assert_eq!(smoothed[1].position,Point::new(1.,2.5));
        assert_eq!(smoothed[1].pressure,0.9);
    }
}

pub const HIGHLIGHT:&str="phenix.ink.highlighter";
pub const ERASE:&str="phenix.ink.eraser";
use std::collections::{BTreeMap,BTreeSet};
fn eraser_parameters()->Vec<Parameter>{
    use canvas_core::ChoiceIcon;
    vec![
        Parameter::icon_choices("mode","Erase mode",serde_json::json!("stroke"),vec![
            ("Whole stroke",serde_json::json!("stroke"),ChoiceIcon{path:"M 2 17 C 8 4 15 5 22 15",accent:Some("M 8 5 L 16 19 M 16 5 L 8 19")}),
            ("Partial stroke",serde_json::json!("partial"),ChoiceIcon{path:"M 2 17 Q 5 9 9 9 M 16 9 Q 20 11 22 15",accent:Some("M 9 7 L 16 7 M 9 12 L 16 12 M 12 5 V 14")}),
        ]),
        Parameter::number("radius","Size",10.,1.,100.,&[2.,5.,10.,20.,40.]).logarithmic().slider_style("width").quick("M 12 3 A 9 9 0 1 0 12 21 A 9 9 0 1 0 12 3").describe("Eraser radius in screen pixels, independent of zoom."),
        Parameter::toggle("selection_only","Selected objects only",false).quick("M 3 8 V 3 H 8 M 16 3 H 21 V 8 M 21 16 V 21 H 16 M 8 21 H 3 V 16").describe("Do not erase objects outside the current selection. An empty selection erases nothing."),
    ]
}
fn erase_settings(ctx:&ToolRead<'_>)->Result<Value>{canvas_core::resolve_parameters(&eraser_parameters(),ctx.settings)}
fn may_erase(ctx:&ToolRead<'_>,id:u64,settings:&Value)->bool{
    ctx.document.editable_object(id).is_some()&&ctx.erasable(id)&&(!settings["selection_only"].as_bool().unwrap_or(false)||ctx.selection.contains(&id))
}
// Immutable individual fragments allow repeated eraser sweeps to share
// unaffected pieces, including their potentially large sample arrays.
struct EraseFragment{
    ink:Ink,
    // Conservative bounds of the raw centerline and its maximum contact
    // radius, matching the splitter (not a substitute for paint hit tests).
    bounds:[f64;4],
    rendered:std::sync::OnceLock<Vec<Primitive>>,
    contacts:std::sync::OnceLock<Vec<canvas_render::textured::Contact>>,
}
impl EraseFragment{
    fn new(ink:Ink,transform:canvas_core::Transform)->Self{
        let bounds=erase::fragment_bounds(&ink,transform);
        Self{ink,bounds,rendered:Default::default(),contacts:Default::default()}
    }
    fn overlaps(&self,sweep:[f64;4],radius:f64)->bool{
        // Nonfinite bounds must never cull a candidate.
        if !self.bounds.iter().chain(sweep.iter()).all(|v|v.is_finite()){return true;}
        self.bounds[0]<=sweep[2]+radius&&self.bounds[2]>=sweep[0]-radius&&
        self.bounds[1]<=sweep[3]+radius&&self.bounds[3]>=sweep[1]-radius
    }
    fn paths(&self)->Result<&[Primitive]>{
        if self.rendered.get().is_none(){
            let mut paths=vec![];render_ink(self.ink.clone(),&mut paths)?;
            let _=self.rendered.set(paths);
        }
        Ok(self.rendered.get().unwrap())
    }
    fn contact_geometry(&self)->Result<&[canvas_render::textured::Contact]>{
        if self.contacts.get().is_none(){
            let contacts=contacts_for_ink(&self.ink)?.ok_or("unsupported fragment material")?;
            let _=self.contacts.set(contacts);
        }
        Ok(self.contacts.get().unwrap())
    }
}
type Fragments=BTreeMap<u64,std::sync::Arc<Vec<std::sync::Arc<EraseFragment>>>>;
#[derive(Clone,Default)]
struct EraseState{fragments:Fragments,rendered:BTreeMap<u64,std::sync::Arc<Vec<Primitive>>>,contacts:BTreeMap<u64,std::sync::Arc<Vec<canvas_render::textured::Contact>>>}
pub struct Eraser;
impl Tool for Eraser {
    fn radial_layout(&self,_:&ToolRead<'_>)->canvas_core::RadialLayout{
        use canvas_core::{RadialControl,RadialLayout};
        RadialLayout::Custom{controls:[("radius",120.),("mode",120.),("selection_only",120.)].into_iter().map(|(key,angle)|RadialControl::new(key,angle)).collect(),palette:None}
    }
    fn id(&self)-> &'static str { ERASE }
    fn scenario_methods(&self)->Result<Vec<canvas_core::ScenarioMethod>>{
        Ok(["tap","sweep","miss","retrace-multiple","partial-crossing","partial-long-sweep","partial-retrace-complete","partial-retrace-gaps","selected-only"].into_iter().map(canvas_core::ScenarioMethod::pointer).collect())
    }
    fn scenarios(&self)->Result<Vec<canvas_core::ToolScenario>>{
        use canvas_core::{ScenarioStep,ScenarioExpectation,ToolScenario,POINTER_DEVICES,scenario_gesture,scenario_samples};
        let mut out=vec![];
        for device in POINTER_DEVICES{
            let mut steps=Vec::new();
            for i in 0..12{
                let y=30.+i as f64*30.;
                steps.push(ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,y),Point::new(130.,y)])});
            }
            steps.push(ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"mode":"partial","radius":10.}})});
            let sweep:Vec<_>=(0..=120).map(|i|Point::new(80.,10.+i as f64*3.)).collect();
            steps.push(scenario_gesture(device,&sweep));
            steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(24),object_type:Some(TYPE.into()),..Default::default()}));
            out.push(ToolScenario{method:"partial-long-sweep".into(),device:(*device).into(),steps});
            out.push(ToolScenario{method:"partial-retrace-complete".into(),device:(*device).into(),steps:vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(60.,40.),Point::new(70.,40.)])},
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(60.,100.),Point::new(70.,100.)])},
                ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"mode":"partial","radius":20.}})},
                scenario_gesture(device,&[Point::new(65.,20.),Point::new(65.,60.),Point::new(65.,20.),Point::new(65.,120.),Point::new(65.,20.)]),
                ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),..Default::default()})
            ]});
            // A long retrace crosses already erased gaps and cuts a second
            // location; untouched fragments must not be regenerated.
            let mut gap_steps=vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(20.,100.),Point::new(220.,100.)])},
                ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"mode":"partial","radius":8.}})},
            ];
            let mut retrace=vec![Point::new(70.,60.)];
            for i in 0..24{retrace.push(Point::new(70.,if i%2==0{140.}else{60.}));}
            retrace.extend([Point::new(170.,60.),Point::new(170.,140.)]);
            gap_steps.push(scenario_gesture(device,&retrace));
            gap_steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(3),object_type:Some(TYPE.into()),..Default::default()}));
            out.push(ToolScenario{method:"partial-retrace-gaps".into(),device:(*device).into(),steps:gap_steps});
            out.push(ToolScenario{method:"partial-crossing".into(),device:(*device).into(),steps:vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,40.),Point::new(130.,40.)])},
                ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"mode":"partial"}})},
                scenario_gesture(device,&[Point::new(80.,10.),Point::new(80.,70.)]),
                ScenarioStep::Expect(ScenarioExpectation{objects:Some(2),object_type:Some(TYPE.into()),..Default::default()})
            ]});
            out.push(ToolScenario{method:"selected-only".into(),device:(*device).into(),steps:vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,40.),Point::new(100.,40.)])},
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,100.),Point::new(100.,100.)])},
                ScenarioStep::Gesture{tool:Some("phenix.selection.select".into()),samples:scenario_samples(device,&[Point::new(65.,40.)])},
                ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"selection_only":true}})},
                scenario_gesture(device,&[Point::new(65.,15.),Point::new(65.,125.)]),
                ScenarioStep::Expect(ScenarioExpectation{objects:Some(1),object_type:Some(TYPE.into()),..Default::default()})
            ]});
            out.push(ToolScenario{method:"retrace-multiple".into(),device:(*device).into(),steps:vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,40.),Point::new(100.,40.)])},
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,100.),Point::new(100.,100.)])},
                scenario_gesture(device,&[Point::new(65.,15.),Point::new(65.,125.),Point::new(65.,15.)]),
                ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),..Default::default()})
            ]});
            for method in ["tap","sweep","miss"]{
                let points=match method{"tap"=>vec![Point::new(65.,40.)],"sweep"=>vec![Point::new(65.,15.),Point::new(65.,65.)],_=>vec![Point::new(65.,100.),Point::new(95.,110.)]};
                out.push(ToolScenario{method:method.into(),device:(*device).into(),steps:vec![
                    ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,40.),Point::new(100.,40.)])},
                    scenario_gesture(device,&points),
                    ScenarioStep::Expect(ScenarioExpectation{objects:Some(if method=="miss"{1}else{0}),..Default::default()})
                ]});
            }
        }
        Ok(out)
    }
    fn label(&self)-> &'static str { "Erase" }
    fn icon(&self)->Option<&'static str>{Some("M 4 13 L 13 4 Q 15 2 17 4 L 21 8 Q 23 10 21 12 L 12 21 H 9 L 4 16 Q 2.5 14.5 4 13 Z M 8 9 L 17 18 M 12 21 H 22")}
    fn gesture(&self)->Option<&dyn canvas_core::GestureTool> { Some(self) }
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<canvas_core::ParameterPanel>>{
        canvas_core::ParameterPanel::new(eraser_parameters(),ctx.settings)
    }
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<canvas_core::ToolMenu>>{
        Ok(Some(canvas_core::ToolMenu{title:"Eraser settings".into(),choices:canvas_core::parameter_choices(&eraser_parameters(),ctx.settings)?}))
    }
    fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:Value)->Result<()>{
        if let Some(settings)=input.get("settings"){*ctx.settings=canvas_core::update_parameters(&eraser_parameters(),ctx.settings,settings)?;return Ok(());}
        let settings=erase_settings(&ctx.read())?;
        let ids:BTreeSet<u64>=serde_json::from_value(input["ids"].clone())?;
        if ids.iter().any(|id|!may_erase(&ctx.read(),*id,&settings)){return Err("object not erasable".into());}
        if let Some(value)=input.get("fragments"){
            let fragments:BTreeMap<u64,Vec<Value>>=serde_json::from_value(value.clone())?;
            if settings["mode"]!="partial"||fragments.keys().copied().collect::<BTreeSet<_>>()!=ids{return Err("invalid partial erase".into());}
            for (id,pieces) in fragments{
                if ctx.document.object(id).is_none_or(|o|o.type_id!=TYPE){return Err("unsupported partial erase object".into());}
                for payload in &pieces{INK_TYPE.validate(1,payload)?;}
                let selected=ctx.selection.contains(&id);
                let new_ids=ctx.document.replace_fragments(id,pieces)?;
                if selected{ctx.selection.extend(new_ids);}
            }
            Ok(())
        }else{ctx.document.remove_many(&ids)}
    }
}
fn eraser_hits(ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&canvas_core::PreviewHistory>)->Result<(Option<Point>,BTreeSet<u64>,EraseState)>{
    let settings=erase_settings(ctx)?;
    let partial=settings["mode"]=="partial";
    let radius=settings["radius"].as_f64().ok_or("invalid eraser size")?/ctx.view.scale;
    let previous=previous.filter(|p|p.sample_count>0&&p.sample_count<=samples.len());
    let start=previous.map_or(0,|p|p.sample_count-1);
    let points:Vec<_>=samples[start..].iter().map(|s|ctx.view.to_document(s.position)).collect();
    let mut hidden=previous.map_or_else(BTreeSet::new,|p|p.hidden_objects.clone());
    let mut state=previous.and_then(|p|p.state.as_ref()).and_then(|p|p.get::<EraseState>()).cloned().unwrap_or_default();
    if previous.is_none_or(|p|p.sample_count<samples.len()){
        let sweep=points.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|b,p|
            [b[0].min(p.x),b[1].min(p.y),b[2].max(p.x),b[3].max(p.y)]);
        let hits=ctx.hits_along_where(&points,radius,|object|{
            // A whole-stroke hit is terminal. In partial mode only a
            // completely removed source is terminal; surviving fragments
            // may still be cut by a subsequent sweep.
            if partial{
                if object.type_id!=TYPE||object.attachment.is_some()||!object.geometry_bindings.is_empty()||
                    state.fragments.get(&object.id).is_some_and(|pieces|!pieces.iter().any(|piece|piece.overlaps(sweep,radius))){return false;}
            }else if hidden.contains(&object.id){return false;}
            may_erase(ctx,object.id,&settings)
        })?;
        for id in hits{
            if !partial{hidden.insert(id);continue;}
            let Some(o)=ctx.document.object(id).filter(|o|o.type_id==TYPE)else{continue;};
            if o.attachment.is_some()||!o.geometry_bindings.is_empty(){continue;}
            let old=match state.fragments.get(&id){
                Some(pieces) if pieces.is_empty()=>continue,
                Some(pieces)=>pieces.clone(),
                None=>std::sync::Arc::new(vec![std::sync::Arc::new(EraseFragment::new(decode(o.schema,&o.payload)?,o.transform))]),
            };
            let mut pieces=vec![];let mut changed=false;
            for piece in old.iter(){
                if piece.overlaps(sweep,radius){
                    if let Some(next)=erase::split(&piece.ink,o.transform,&points,radius){
                        pieces.extend(next.into_iter().map(|ink|std::sync::Arc::new(EraseFragment::new(ink,o.transform))));
                        changed=true;continue;
                    }
                }
                pieces.push(piece.clone());
            }
            if changed{hidden.insert(id);state.fragments.insert(id,std::sync::Arc::new(pieces));state.rendered.remove(&id);state.contacts.remove(&id);}
        }
    }
    Ok((points.last().copied(),hidden,state))
}
fn fragment_values(state:&EraseState)->Result<BTreeMap<u64,Vec<Value>>>{
    state.fragments.iter().map(|(id,pieces)|Ok((*id,pieces.iter().map(|p|serde_json::to_value(&p.ink)).collect::<std::result::Result<Vec<_>,_>>()?))).collect()
}
impl canvas_core::GestureTool for Eraser {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{self.commit_input(samples,ctx,None)}
    fn commit_input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>,previous:Option<&canvas_core::PreviewHistory>)->Result<Option<Value>>{
        let (last,ids,state)=eraser_hits(ctx,samples,previous)?;
        if ids.is_empty(){return Ok(None);}
        let mut input=serde_json::json!({"ids":ids,"last":last});
        if erase_settings(ctx)?["mode"]=="partial"{input["fragments"]=serde_json::to_value(fragment_values(&state)?)?;}
        Ok(Some(input))
    }
    fn contact_preview(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&canvas_core::PreviewHistory>)->Result<Option<canvas_core::GesturePreview>>{
        let (last,hidden,state)=eraser_hits(ctx,samples,previous)?;
        Ok(Some(eraser_preview(ctx,last,hidden,state,true)?))
    }
    fn preview_samples(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&canvas_core::PreviewHistory>)->Result<canvas_core::GesturePreview>{
        let (last,hidden,state)=eraser_hits(ctx,samples,previous)?;
        eraser_preview(ctx,last,hidden,state,false)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<canvas_core::GesturePreview>{
        let mut state=EraseState::default();
        if let Some(value)=input.get("fragments"){
            let pieces:BTreeMap<u64,Vec<Value>>=serde_json::from_value(value.clone())?;
            for (id,values) in pieces{
                let transform=ctx.document.object(id).ok_or("missing fragment source")?.transform;
                state.fragments.insert(id,std::sync::Arc::new(values.iter().map(|v|decode(1,v).map(|ink|std::sync::Arc::new(EraseFragment::new(ink,transform)))).collect::<Result<Vec<_>>>()?));
            }
        }
        eraser_preview(ctx,serde_json::from_value(input["last"].clone())?,serde_json::from_value(input["ids"].clone())?,state,false)
    }
}
fn eraser_preview(ctx:&ToolRead<'_>,last:Option<Point>,hidden:BTreeSet<u64>,mut state:EraseState,accelerated:bool)->Result<canvas_core::GesturePreview>{
    let mut p=canvas_core::GesturePreview::new(ctx.view);p.hidden_objects=hidden;
    for (id,pieces) in &state.fragments{
        let Some(o)=ctx.document.object(*id)else{continue;};
        // All fragments share the original material. Use the same
        // negotiated representation as the committed object and keep its
        // layer/stack position. Empty fragment lists need no geometry.
        if pieces.is_empty(){continue;}
        if accelerated&&o.outline.is_none()&&pieces.iter().all(|piece|piece.ink.texture.is_some_and(analytic_contact_material)){
            if !state.contacts.contains_key(id){
                let mut contacts=vec![];
                for piece in pieces.iter(){
                    contacts.extend_from_slice(piece.contact_geometry()?);
                }
                state.contacts.insert(*id,std::sync::Arc::new(contacts));
            }
            p.contact_groups.push(canvas_core::ContactPreviewGroup{source:Some(*id),transform:o.transform,contacts:state.contacts[id].as_ref().clone()});
            continue;
        }
        if !state.rendered.contains_key(id){
            let mut paths=vec![];
            for piece in pieces.iter(){paths.extend_from_slice(piece.paths()?);}
            state.rendered.insert(*id,std::sync::Arc::new(paths));
        }
        // The preview transport still owns its group vector; reuse the
        // expensive brush tessellation for every unchanged erased object.
        p.replacement_sources.insert(p.groups.len(),*id);
        p.groups.push((o.transform,state.rendered[id].as_ref().clone()));
    }
    p.state=Some(canvas_core::PreviewState::new(state));
    if let Some(last)=last {
        let radius=erase_settings(ctx)?["radius"].as_f64().ok_or("invalid eraser size")?/ctx.view.scale;
        let commands=(0..=24).map(|n| {
            let theta=n as f64/24.*std::f64::consts::TAU;
            let q=Point::new(last.x+radius*theta.cos(),last.y+radius*theta.sin());
            if n==0 {PathCommand::Move(q)} else {PathCommand::Line(q)}
        }).collect();
        p.paths.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(120,120,120),width:1./ctx.view.scale,opacity:1.})});
    }
    Ok(p)
}

#[cfg(test)]
mod typed_preview_tests{
    use super::*;
    #[test]
    fn retained_eraser_fragment_has_conservative_bounds_and_reuses_geometry()->Result<()>{
        use canvas_core::Transform;
        let ink=Ink{samples:(0..=1000).map(|i|Sample::new(Point::new(i as f64,0.),0.6)).collect(),
            width:2.,smoothing:0.,color:[25,40,55],opacity:0.8,pressure:false,pressure_opacity:0.,
            uniform_coverage:false,pressure_range:[0.,1.],flow:0.7,texture:None};
        let transform=Transform::rotation(0.3).then(Transform::translation(Point::new(25.,70.)));
        let piece=EraseFragment::new(ink,transform);
        let point=transform.apply(Point::new(750.,0.));
        let miss=transform.apply(Point::new(750.,1000.));
        assert!(piece.overlaps([point.x,point.y,point.x,point.y],5.));
        assert!(!piece.overlaps([miss.x,miss.y,miss.x,miss.y],5.));
        let shared=std::sync::Arc::new(piece);
        let alias=shared.clone();
        let paths=shared.paths()?;
        assert!(!paths.is_empty());
        assert!(std::ptr::eq(paths,alias.paths()?));
        let cut=erase::split(&shared.ink,transform,&[point],5.).ok_or("missing cut")?;
        assert_eq!(cut.len(),2);
        let pieces:Vec<_>=cut.into_iter().map(|ink|EraseFragment::new(ink,transform)).collect();
        let start=transform.apply(Point::new(50.,0.));
        let query=[start.x,start.y,start.x,start.y];
        assert!(pieces[0].overlaps(query,5.));
        assert!(!pieces[1].overlaps(query,5.));
        Ok(())
    }

    #[test]
    fn pressure_range_maps_raw_input_and_preserves_stored_samples()->Result<()>{
        assert_eq!(map_pressure(0.,[0.2,0.8]),0.2);
        assert_eq!(map_pressure(1.,[0.2,0.8]),0.8);
        assert!((map_pressure(0.5,[0.2,0.8])-0.5).abs()<1e-12);
        assert_eq!(map_pressure(0.9,[0.4,0.4]),0.4);
        let samples=[Sample::new(Point::new(0.,0.),0.1),Sample::new(Point::new(20.,20.),0.9)];
        let mut settings=canvas_core::resolve_parameters(&PEN.parameters(),&Value::Null)?;
        let original=PEN.ink(&samples,&settings)?;
        let previous=InkGeometry::update(&original,None);
        settings["pressure_range"]=serde_json::json!([0.5,0.5]);
        let ink=PEN.ink(&samples,&settings)?;
        assert_eq!(ink.samples,samples.to_vec());
        let mut next=InkGeometry::update(&ink,Some(&previous));
        assert!(next.samples.values().iter().all(|s|s.pressure==0.5));
        let mut actual=vec![];render_geometry(&ink,&mut next,true,&mut actual)?;
        let mut expected=vec![];render_ink(ink.clone(),&mut expected)?;
        assert_eq!(actual,expected);
        let mut before=vec![];render_ink(original.clone(),&mut before)?;
        assert_ne!(actual,before);
        assert_eq!(settings["smoothing"],serde_json::json!(0.75));
        let mut stored=serde_json::to_value(&original)?;
        stored.as_object_mut().unwrap().remove("pressure_range");
        assert_eq!(decode(1,&stored)?.pressure_range,[0.,1.]);
        Ok(())
    }
    #[test]
    fn highlighter_coverage_is_default_and_optional_without_changing_stroke_geometry()->Result<()>{
        let samples=[Sample::new(Point::new(20.,30.),0.1),Sample::new(Point::new(80.,30.),0.9)];
        let mut settings=canvas_core::resolve_parameters(&MARKER.parameters(),&Value::Null)?;
        let ink=MARKER.ink(&samples,&settings)?;
        assert!(INK_TYPE.uniform_coverage(1,&serde_json::to_value(&ink)?));
        let mut uniform=vec![];render_ink(ink,&mut uniform)?;
        settings["uniform_coverage"]=serde_json::json!(false);
        let ink=MARKER.ink(&samples,&settings)?;
        assert!(!INK_TYPE.uniform_coverage(1,&serde_json::to_value(&ink)?));
        let mut ordinary=vec![];render_ink(ink,&mut ordinary)?;
        assert_eq!(uniform,ordinary);
        Ok(())
    }
    #[test]
    fn stationary_pressure_updates_render_a_contact_for_solid_brushes()->Result<()>{
        for brush in [PEN,FINE,MARKER]{
            let settings=canvas_core::resolve_parameters(&brush.parameters(),&Value::Null)?;
            let p=Point::new(20.,30.);
            let samples=[Sample::new(p,0.2),Sample::new(p,0.9),Sample::new(p,0.1)];
            let ink=brush.ink(&samples,&settings)?;
            let mut actual=vec![];render_ink(ink,&mut actual)?;
            let mut expected=vec![];render_ink(brush.ink(&[samples[1]],&settings)?,&mut expected)?;
            assert!(!actual.is_empty());
            assert_eq!(actual,expected,"{}",brush.id);
        }
        Ok(())
    }
    #[test]
    fn direct_ink_render_matches_serialized_render_for_every_brush()->Result<()>{
        use canvas_core::{scenario_samples,resolve_parameters};
        let points:Vec<_>=(0..256).map(|n|Point::new(n as f64*0.8,40.+(n as f64*0.03).sin()*12.)).collect();
        for brush in [PEN,FINE,GRAPHITE,MARKER]{
            for device in ["mouse","pen"]{
                let samples=scenario_samples(device,&points);
                let settings=resolve_parameters(&brush.parameters(),&Value::Null)?;
                let ink=brush.ink(&samples,&settings)?;
                let payload=serde_json::to_value(&ink)?;
                let mut direct=vec![];let mut persisted=vec![];
                render_ink(ink,&mut direct)?;
                INK_TYPE.render(1,&payload,&mut persisted)?;
                assert_eq!(direct,persisted,"{} {device}",brush.id);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod incremental_geometry_tests{
    use super::*;
    #[test]
    fn ribbon_join_cache_retains_stable_neighborhoods_and_rebuilds_style()->Result<()>{
        use canvas_core::{scenario_samples,resolve_parameters};
        let points:Vec<_>=(0..512).map(|n|Point::new(n as f64*0.8,40.+(n as f64*0.07).sin()*12.)).collect();
        let samples=scenario_samples("pen",&points);
        let settings=resolve_parameters(&PEN.parameters(),&Value::Null)?;
        let mut previous=None;
        for (n,style_change) in [(256,false),(272,false),(192,false),(320,true),(512,true)]{
            let mut ink=PEN.ink(&samples[..n],&settings)?;
            if style_change{ink.width*=1.4;ink.pressure_opacity=0.6;}
            let mut next=InkGeometry::update(&ink,previous.as_ref());
            let mut actual=vec![];render_geometry(&ink,&mut next,true,&mut actual)?;
            let mut full=vec![];render_ink(ink,&mut full)?;
            assert_eq!(actual,full);
            let retained=next.ribbon_history.as_ref().ok_or("missing retained ribbon joins")?.retained();
            if n==272||n==192||n==512{assert!(retained>0);}
            if n==320{assert_eq!(retained,0);}
            previous=Some(next);
        }
        Ok(())
    }
    #[test]
    fn incremental_geometry_matches_full_for_all_brushes()->Result<()>{
        use canvas_core::{scenario_samples,resolve_parameters};
        let points:Vec<_>=(0..128).map(|n|Point::new(n as f64*0.8,40.+(n as f64*0.1).sin()*12.)).collect();
        for brush in [PEN,FINE,GRAPHITE,MARKER]{
            let samples=scenario_samples("pen",&points);
            let settings=resolve_parameters(&brush.parameters(),&Value::Null)?;
            let mut previous=None;
            for n in [1,2,7,32,64,128,40,80]{
                let ink=brush.ink(&samples[..n],&settings)?;
                let mut geometry=InkGeometry::update(&ink,previous.as_ref());
                let mut actual=vec![];render_geometry(&ink,&mut geometry,true,&mut actual)?;
                let mut full=vec![];render_ink(ink,&mut full)?;
                assert_eq!(actual,full,"{} {n}",brush.id);
                previous=Some(geometry);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod spatial_profile_tests{
    use super::*;
    #[test]
    fn constant_graphite_profile_matches_normal_pigment_exactly()->Result<()>{
        let samples=(0..129).map(|i|Sample::new(Point::new(i as f64*0.75,24.),0.75)).collect::<Vec<_>>();
        let settings=canvas_core::resolve_parameters(&GRAPHITE.parameters(),&Value::Null)?;
        let ink=GRAPHITE.ink(&samples,&settings)?;
        let descriptor=Parameter::number("unchanged","Unchanged",1.,1.,1.,&[]);
        let profile=ParameterProfile{parameter:&descriptor,start:0.,end:96.};
        let mut ordinary=vec![];render_ink(ink.clone(),&mut ordinary)?;
        let mut geometry=InkGeometry::update_profile(&ink,None,Some(&profile));
        let mut actual=vec![];render_profile(&ink,&mut geometry,Some(&profile),false,&mut actual)?;
        assert!(!ordinary.is_empty());
        assert_eq!(ordinary,actual);
        Ok(())
    }
    #[test]
    fn profile_width_and_opacity_are_independent()->Result<()>{
        let samples=[Sample::new(Point::new(0.,20.),0.75),Sample::new(Point::new(100.,20.),0.75)];
        let settings=canvas_core::resolve_parameters(&PEN.parameters(),&Value::Null)?;
        let ink=PEN.ink(&samples,&settings)?;
        let descriptor=PEN.parameters().into_iter().find(|p|p.key=="width").unwrap();
        let profile=ParameterProfile{parameter:&descriptor,start:0.,end:100.};
        let style=InkStyle{ink:&ink,profile:Some(&profile)};
        for x in [0.,25.,50.,75.,100.]{
            let point=Point::new(x,20.);
            let expected=descriptor.sweep_value(x/100.).unwrap();
            assert!((style.contact_width((point,0.75))-expected*0.775).abs()<1e-9);
            assert_eq!(style.alpha((point,0.75)),ink.opacity*ink.flow);
        }
        Ok(())
    }
}

 /// Experimental alternate rendering contribution for a textured ink payload.
 /// Pigment behavior stays in the plugin; mesh generation is renderer-neutral.
 /// No CPU pigment sites or draw calls are generated here.
pub fn textured_contacts(schema:u32,payload:&Value)->Result<Option<Vec<canvas_render::textured::Contact>>>{
    contacts_for_ink(&decode(schema,payload)?)
}
fn contacts_for_ink(ink:&Ink)->Result<Option<Vec<canvas_render::textured::Contact>>>{
    if !ink.texture.is_some_and(analytic_contact_material){return Ok(None);}
    contacts_for_geometry(ink,&mut InkGeometry::update(ink,None),false)
}
fn contacts_for_geometry(ink:&Ink,geometry:&mut InkGeometry,retain:bool)->Result<Option<Vec<canvas_render::textured::Contact>>>{
    contacts_for_geometry_profile(ink,geometry,None,retain)
}
fn contacts_for_geometry_profile(ink:&Ink,geometry:&mut InkGeometry,profile:Option<&ParameterProfile<'_>>,retain:bool)->Result<Option<Vec<canvas_render::textured::Contact>>>{
    let Some(texture)=ink.texture else{return Ok(None);};
    // Spatial profiles are independent one-shot previews, not live
    // sequence identities. Use the same material equations below.
    let retain=retain&&profile.is_none();
    // Until base pigment and non-accumulating blends are supported by the
    // shader, retain the reference renderer for these configurations.
    if !analytic_contact_material(texture){return Ok(None);}
    let style=InkStyle{ink,profile};
    let samples=geometry.samples.values();
    let segments=geometry.segments.values();
    // Subdivision is local to each smoothed curve. The same core sequence
    // mechanism used for ribbon geometry avoids re-evaluating stable curves
    // on every append. Preserve the exact reference sample order, including
    // interpolated endpoint metadata, by skipping each piece's first sample.
    let full_polyline;
    let polyline=if retain{
        let pieces:Vec<_>=samples.windows(2).zip(segments).map(|(w,c)|CurvePiece{start:w[0],end:w[1],command:c.clone()}).collect();
        let cache=canvas_core::LocalSequence::update_independent(geometry.gpu_polyline.as_deref(),&pieces,pieces.len(),0,|i|{
            let p=&pieces[i];
            std::sync::Arc::new(texture::gpu_contact_polyline(&[p.start,p.end],std::slice::from_ref(&p.command),ink.width,texture))
        });
        let flat=canvas_core::FlattenedSequence::update(geometry.gpu_flattened.as_deref(),&cache,samples[0],|piece|&piece[1..]);
        geometry.gpu_polyline=Some(std::sync::Arc::new(cache));
        geometry.gpu_flattened=Some(std::sync::Arc::new(flat));
        geometry.gpu_flattened.as_ref().unwrap().values()
    }else{
        // Use the narrowest footprint in a width sweep as the conservative
        // curve tolerance and the largest tilt response for subdivision.
        let width=profile.map_or(ink.width,|p|style.width(Point::new(p.start,0.)).min(style.width(Point::new(p.end,0.))));
        let mut subdivision=texture;
        if let Some(p)=profile{subdivision.tilt_gain=style.texture(Point::new(p.start,0.)).unwrap_or(texture).tilt_gain.max(style.texture(Point::new(p.end,0.)).unwrap_or(texture).tilt_gain);}
        full_polyline=texture::gpu_contact_polyline(samples,segments,width,subdivision);
        full_polyline.as_slice()
    };
    let make=|a:Sample,b:Sample,sample:Sample,dot:bool|{
        let texture=style.texture(sample.position).unwrap_or(texture);
        let (major,minor)=texture.contact_axes(style.contact_width((sample.position,sample.pressure)),sample);
        let (x,y)=sample.tilt.and_then(|t|t.azimuth).map_or((1.,0.),|a|(a.sin(),-a.cos()));
        let (recruitment,tooth_loss,mass)=texture.swept_transfer(sample.pressure);
        let side=1.+texture.tilt_gain*sample.tilt.map_or(0.,|t|t.inclination.sin().powi(2));
        let color=ink.color.map(|c|c as f32/255.);
        canvas_render::textured::Contact{
            start:[a.position.x as f32,a.position.y as f32],end:[b.position.x as f32,b.position.y as f32],
            axes:[(major*0.5) as f32,(minor*0.5) as f32,x as f32,y as f32],
            transfer:[(texture.coverage*recruitment) as f32,tooth_loss as f32,(style.alpha((sample.position,sample.pressure))*texture.strength*mass/side.sqrt()) as f32,texture.edge as f32],
            grain:[texture.grain.min(style.width(sample.position)).max(0.05) as f32,texture.variation as f32,(texture.seed%65521) as f32,if dot{1.}else{0.}],
            material:[color[0],color[1],color[2],texture.accumulation as f32],
        }
    };
    let pair_contact=|a:Sample,b:Sample|{
        (a.position!=b.position).then(||make(a,b,a.interpolate(b,0.5),false))
    };
    // Contacts depend on two adjacent flattened samples. Retain their
    // evaluated pressure, tilt and material coefficients as well as curves.
    // LocalSequence invalidates the left neighbor when a sample changes.
    let mut contacts:Vec<_>=if retain{
        let flat=geometry.gpu_flattened.as_deref().ok_or("missing flattened contact sequence")?;
        let cache=canvas_core::LocalSequence::update_independent_flattened(
            geometry.gpu_contacts.as_deref(),flat,polyline.len().saturating_sub(1),1,
            |i|pair_contact(polyline[i],polyline[i+1]));
        let contacts=cache.values().iter().copied().flatten().collect();
        geometry.gpu_contacts=Some(std::sync::Arc::new(cache));
        contacts
    }else{
        polyline.windows(2).filter_map(|pair|pair_contact(pair[0],pair[1])).collect()
    };
    if contacts.is_empty(){
        let sample=polyline.iter().copied().max_by(|a,b|a.pressure.total_cmp(&b.pressure)).ok_or("empty contact")?;
        contacts.push(make(sample,sample,sample,true));
    }
    if contacts.iter().any(|c|c.bounds().is_none()){return Err("invalid contact segment".into());}
    Ok(Some(contacts))
}
/// Mesh expansion is deliberately late; the portable scene transport
/// keeps one compact record per swept contact.
pub fn textured_contact_mesh(schema:u32,payload:&Value)->Result<Option<Vec<canvas_render::textured::Vertex>>>{
    textured_contacts(schema,payload)?.map(|contacts|canvas_render::textured::mesh(&contacts).ok_or_else(||"invalid contact mesh".into())).transpose()
}

#[cfg(test)]
#[test]
fn textured_mesh_preserves_pressure_tilt_and_stationary_contact(){
    let mut samples=vec![Sample::new(Point::new(10.,20.),0.2),Sample::new(Point::new(110.,20.),0.8)];
    let t=GRAPHITE.texture.unwrap();
    let mut ink=Ink{samples:samples.clone(),width:20.,smoothing:0.,color:GRAPHITE.color,opacity:GRAPHITE.opacity,pressure:false,pressure_opacity:1.,uniform_coverage:false,pressure_range:[0.,1.],flow:GRAPHITE.flow,texture:Some(t)};
    let original_contacts=contacts_for_ink(&ink).unwrap().unwrap();
    let original=textured_contact_mesh(1,&serde_json::to_value(&ink).unwrap()).unwrap().unwrap();
    // A pressure ramp requires more than one contact even on a straight
    // centerline. Every contact still expands to exactly six vertices.
    assert!(original.len()>6&&original.len()%6==0);
    assert!(original.last().unwrap().transfer[2]>original[0].transfer[2]);
    samples[1].tilt=Some(canvas_core::PenTilt{inclination:1.,azimuth:Some(0.)});
    samples[0].tilt=samples[1].tilt;
    ink.samples=samples.clone();
    let tilted=contacts_for_ink(&ink).unwrap().unwrap();
    assert!(tilted[0].axes[0]>original_contacts[0].axes[0]);
    ink.samples=vec![samples[0];128];
    let single=textured_contact_mesh(1,&serde_json::to_value(&ink).unwrap()).unwrap().unwrap();
    assert_eq!(single.len(),6);
    assert_eq!(single[0].grain[3],1.);
}

#[cfg(test)]
#[test]
fn gpu_preview_retains_subdivision_and_matches_full_rebuild()->Result<()>{
    let mut ink=Ink{samples:(0..64).map(|i|Sample::new(Point::new(i as f64*2.,(i as f64*0.2).sin()*20.),0.2+i as f64/100.)).collect(),width:20.,smoothing:0.75,color:GRAPHITE.color,opacity:GRAPHITE.opacity,pressure:true,pressure_opacity:1.,uniform_coverage:false,pressure_range:[0.,1.],flow:GRAPHITE.flow,texture:GRAPHITE.texture};
    let mut previous=None;
    for step in 0..6{
        let mut geometry=InkGeometry::update(&ink,previous.as_ref());
        let actual=contacts_for_geometry(&ink,&mut geometry,true)?;
        assert_eq!(actual,contacts_for_ink(&ink)?);
        let retained=geometry.gpu_polyline.as_ref().unwrap().retained();
        let contact_retained=geometry.gpu_contacts.as_ref().unwrap().retained();
        if step==1||step==2{assert!(retained>0);assert!(contact_retained>0);}
        if step==3{assert_eq!(retained,0);assert_eq!(contact_retained,0);}
        if step==4{assert!(retained>0);assert_eq!(contact_retained,0);}
        previous=Some(geometry);
        match step{
            0=>ink.samples.push(Sample::new(Point::new(128.,-5.),0.8)),
            1=>ink.samples.truncate(40),
            2=>ink.width=10.,
            3=>ink.color=[23,42,99],
            4=>ink.samples=vec![Sample::new(Point::new(2.,4.),0.7);3],
            _=>{}
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn long_analytic_zigzag_is_not_rejected_by_dab_allocation_budget()->Result<()>{
    let samples=(0..20001).map(|i|{
        let mut s=Sample::new(Point::new(if i%2==0{60.}else{580.},120.+(i%31) as f64),0.7);
        s.tilt=Some(canvas_core::PenTilt{inclination:0.8,azimuth:Some(0.6)});
        s
    }).collect::<Vec<_>>();
    let mut settings=canvas_core::resolve_parameters(&GRAPHITE.parameters(),&Value::Null)?;
    settings["width"]=serde_json::json!(24.);
    settings["smoothing"]=serde_json::json!(0.);
    let ink=GRAPHITE.ink(&samples,&settings)?;
    assert!(texture::validate_samples(ink.texture.unwrap(),ink.width,&samples).is_err(),
        "fixture crosses the old explicit dab budget");
    let payload=serde_json::to_value(&ink)?;
    INK_TYPE.validate(1,&payload)?;
    let full=INK_TYPE.contact_segments(1,&payload)?.ok_or("missing analytic contacts")?;
    assert_eq!(full.len(),samples.len()-1);
    let mut previous=None;
    for n in [1024,2048,4096,19999,20000,20001]{
        let prefix=GRAPHITE.ink(&samples[..n],&settings)?;
        let mut geometry=InkGeometry::update(&prefix,previous.as_ref());
        let actual=contacts_for_geometry(&prefix,&mut geometry,true)?.unwrap();
        assert_eq!(actual,full[..n-1]);
        previous=Some(geometry);
    }
    Ok(())
}
