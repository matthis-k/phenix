use canvas_core::{Brush,BrushTool,Parameter,PointerSample,ToolRead,Color, ObjectType, PathCommand, Point, Primitive, Result, Stroke};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub mod texture;
mod erase;
mod eraser_tool;
pub use eraser_tool::ERASE;
use texture::Texture;

pub const TYPE: &str = "phenix.ink.stroke";
pub const TOOL: &str = "phenix.ink.pen";
/// Stored ink samples use the same device-neutral representation as input.
pub type Sample=PointerSample;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ink {
    pub samples: Vec<Sample>, pub width: f64,
    /// Optional second pigment for a split nib. Ordinary ink stays unchanged.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub secondary_color:Option<[u8;3]>,
    #[serde(default)] pub smoothing: f64,
    /// Literal color, also the saved fallback of an explicitly linked slot.
    #[serde(default = "default_color")] pub color: [u8;3],
    #[serde(default,skip_serializing_if="Option::is_none")] pub color_slot:Option<String>,
    #[serde(default = "opaque")] pub opacity: f64,
    #[serde(default = "yes")] pub pressure: bool,
    #[serde(default)] pub pressure_opacity:f64,
    #[serde(default)] pub uniform_coverage:bool,
    /// Map raw normalized pressure into the brush's effective pressure range.
    #[serde(default="full_pressure_range")] pub pressure_range:[f64;2],
    /// Response between those endpoints: 0.5 is linear, lower needs a firmer
    /// press, higher reacts to a lighter one. Older strokes are linear.
    #[serde(default="linear_sensitivity")] pub pressure_sensitivity:f64,
    /// Share of the width that pressure controls for pressure ink.
    #[serde(default="legacy_pressure_width")] pub pressure_width:f64,
    #[serde(default = "opaque")] pub flow:f64,
    #[serde(default,skip_serializing_if="Option::is_none")] pub texture:Option<Texture>,
}
fn default_color()->[u8;3] { [39,72,108] }
fn opaque()->f64 { 1. }
fn full_pressure_range()->[f64;2]{[0.,1.]}
fn linear_sensitivity()->f64{0.5}
/// Strokes saved before the setting existed varied between 10% and 100%.
fn legacy_pressure_width()->f64{0.9}
/// The thinnest line at zero pressure. A ribbon needs some width to draw.
const MIN_PRESSURE_WIDTH:f64=0.02;
fn map_pressure(p:f64,sensitivity:f64,[lo,hi]:[f64;2])->f64{
    // Exponents 4 to 1/4, symmetric around the linear middle.
    let exponent=4_f64.powf(1.-2.*sensitivity);
    lo+p.clamp(0.,1.).powf(exponent)*(hi-lo)
}
fn pressure_width_factor(effect:f64,pressure:f64)->f64{
    (1.-effect*(1.-pressure)).max(MIN_PRESSURE_WIDTH)
}
impl Ink{
    fn effective_pressure(&self,raw:f64)->f64{map_pressure(raw,self.pressure_sensitivity,self.pressure_range)}
}
fn yes()->bool { true }
fn decode(schema: u32, value: &Value) -> Result<Ink> {
    if schema != 1 { return Err("unsupported ink schema".into()); }
    let ink=Ink::deserialize(value)?;
    validate_ink(&ink)?;
    Ok(ink)
}
fn validate_ink(ink:&Ink)->Result<()>{
    if let Some(key)=ink.color_slot.as_deref(){canvas_core::validate_named_color_key(key)?;}
    if ink.samples.is_empty() || !(0.01..=1.).contains(&ink.opacity) || !(0. ..=1.).contains(&ink.pressure_opacity) || !(0.01..=1.).contains(&ink.flow) || !ink.width.is_finite() || ink.width <= 0. || !(0. ..=1.).contains(&ink.smoothing) || ink.samples.iter().any(|s|s.validate().is_err()) { return Err("invalid ink".into()); }
    let [lo,hi]=ink.pressure_range;
    if !(0. ..=1.).contains(&lo)||!(lo..=1.).contains(&hi){return Err("invalid pressure range".into());}
    if !(0. ..=1.).contains(&ink.pressure_sensitivity)||!(0. ..=1.).contains(&ink.pressure_width){return Err("invalid pressure response".into());}
    if ink.uniform_coverage&&(ink.texture.is_some()||ink.pressure||ink.pressure_opacity!=0.){return Err("uniform coverage requires constant-width, constant-opacity ink".into());}
    if ink.secondary_color.is_some()&&(!ink.pressure||ink.texture.is_some()){
        return Err("split nib requires untextured pressure ink".into());
    }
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
    fn closed_paint_boundary(&self,schema:u32,payload:&Value)->Result<Option<Vec<PathCommand>>>{
        let ink=decode(schema,payload)?;
        if ink.texture.is_some()||ink.samples.len()<4{return Ok(None);}
        let first=ink.samples[0];
        let last=*ink.samples.last().unwrap();
        let style=InkStyle{ink:&ink,profile:None};
        let cap_diameter=|s:Sample|style.contact_width((s.position,ink.effective_pressure(s.pressure)));
        // Close only under overlapping endpoint caps, never merely
        // because a touch radius or zoom makes an open gap look small.
        let reach=(cap_diameter(first)+cap_diameter(last))*0.45;
        if (last.position-first.position).hypot()>reach{return Ok(None);}
        let samples:Vec<_>=(0..ink.samples.len()).map(|i|smooth_at(&ink.samples,i,ink.smoothing)).collect();
        let mut path=vec![PathCommand::Move(first.position)];
        path.extend((0..samples.len()-1).map(|i|segment(&samples,i,ink.smoothing,ink.pressure)));
        path.push(PathCommand::Close);
        Ok(Some(path))
    }
    fn named_color_binding<'a>(&self,schema:u32,payload:&'a Value)->Option<canvas_core::NamedColorBinding<'a>>{
        if schema!=1{return None;}
        let key=payload.get("color_slot")?.as_str()?;
        let fallback=payload.get("color").and_then(|v|<[u8;3]>::deserialize(v).ok()).unwrap_or_else(default_color);
        Some(canvas_core::NamedColorBinding{key,fallback})
    }
    fn edit_named_color_binding(&self,schema:u32,payload:&Value,key:Option<&str>)->Result<Value>{
        if schema!=1{return Err("unsupported ink schema".into());}
        let mut next=payload.clone();
        let fields=next.as_object_mut().ok_or("invalid ink payload")?;
        if let Some(key)=key{
            canvas_core::validate_named_color_key(key)?;
            fields.insert("color_slot".into(),Value::String(key.into()));
            // The fallback remains original authored RGB, never the active
            // palette sample. Make it explicit for older default-color ink.
            fields.entry("color").or_insert_with(||serde_json::json!(default_color()));
        }else{fields.remove("color_slot");}
        Ok(next)
    }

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
/// The radius response can be smoothed without changing pigment response.
type CenterPoint=(Point,f64,f64); // position, width pressure, opacity pressure
type RibbonHistory=canvas_core::LocalSequence<CenterPoint,RibbonJoin>;
#[derive(Clone)]
enum RibbonJoin{Single(canvas_core::RibbonSection),Round(std::sync::Arc<[canvas_core::RibbonSection]>)}
impl RibbonJoin{
    fn append(&self,out:&mut Vec<canvas_core::RibbonSection>){
        match self{Self::Single(section)=>out.push(*section),Self::Round(sections)=>out.extend_from_slice(sections)}
    }
}
use canvas_core::{ParameterProfile,ParameterSweep,SweepViewport};
struct InkStyle<'a>{ink:&'a Ink,profile:Option<&'a ParameterProfile<'a>>}
impl InkStyle<'_>{
    fn value(&self,key:&str,p:Point,base:f64)->f64{self.profile.map_or(base,|f|f.value(key,p.x,base))}
    fn width(&self,p:Point)->f64{self.value("width",p,self.ink.width)}
    fn contact_width(&self,(p,pressure):(Point,f64))->f64{
        self.width(p)*if self.ink.pressure{pressure_width_factor(self.value("pressure_width",p,self.ink.pressure_width),pressure)}else{1.}
    }
    fn alpha(&self,(p,pressure):(Point,f64))->f64{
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
#[derive(Clone,PartialEq)]
struct RibbonPiece{curve:CurvePiece,width_pressure:[f64;2]}
type GpuPolylineCache=canvas_core::LocalSequence<CurvePiece,std::sync::Arc<Vec<Sample>>>;
type GpuContactCache=canvas_core::LocalSequence<Sample,Option<canvas_render::textured::Contact>>;
struct InkGeometry {
    smoothing:f64,
    pressure_response:(f64,[f64;2]),
    samples:canvas_core::LocalSequence<Sample,Sample>,
    segments:canvas_core::LocalSequence<Sample,PathCommand>,
    width:f64,
    pressure:bool,
    flow_ink:bool,
    width_pressures:Option<canvas_core::LocalSequence<Sample,f64>>,
    flattened:Option<canvas_core::LocalSequence<RibbonPiece,std::sync::Arc<Vec<CenterPoint>>>>,
    pressure_width:f64,
    ribbon_style:(f64,bool,f64,f64,f64,f64,f64),
    ribbon_history:Option<std::sync::Arc<RibbonHistory>>,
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
        let previous=previous.filter(|p|profile.is_none()&&p.smoothing==ink.smoothing&&p.pressure_response==(ink.pressure_sensitivity,ink.pressure_range));
        let samples=canvas_core::LocalSequence::update(previous.map(|p|&p.samples),&ink.samples,ink.samples.len(),1,|i|{
            let mut sample=smooth_at(&ink.samples,i,style.smoothing(ink.samples[i].position));
            let sensitivity=style.value("pressure_sensitivity",ink.samples[i].position,ink.pressure_sensitivity);
            sample.pressure=map_pressure(sample.pressure,sensitivity,ink.pressure_range);
            sample
        });
        let points=samples.values();
        let flow_ink=ink.pressure&&ink.texture.is_none();
        let same_policy=previous.filter(|p|p.flow_ink==flow_ink);
        let segments=canvas_core::LocalSequence::update(same_policy.map(|p|&p.segments),points,points.len()-1,2,
            |i|segment(points,i,style.smoothing(points[i].position),flow_ink));
        let has_base=ink.texture.map_or(1.,Texture::base_factor)>0.||profile.is_some_and(|p|p.parameter.key=="base");
        let varying=has_base&&points.len()>1&&(ink.secondary_color.is_some()||profile.is_some()||(ink.pressure||ink.pressure_opacity!=0.)&&points.iter().any(|p|p.pressure!=points[0].pressure));
        let same_width=same_policy.filter(|p|p.width==ink.width&&p.pressure==ink.pressure&&p.pressure_width==ink.pressure_width);
        let width_pressures=(varying&&flow_ink).then(||{
            canvas_core::LocalSequence::update(same_width.and_then(|p|p.width_pressures.as_ref()),points,points.len(),WIDTH_NEIGHBORS,|i|{
                let p=points[i].position;
                smooth_width_pressure(points,i,style.width(p),style.smoothing(p))
            })
        });
        let width_pressure=|i:usize|width_pressures.as_ref().map_or(points[i].pressure,|pressures|pressures.values()[i]);
        let flattened=if varying{
            let pieces:Vec<_>=points.windows(2).zip(segments.values()).enumerate().map(|(i,(w,c))|RibbonPiece{
                curve:CurvePiece{start:w[0],end:w[1],command:c.clone()},width_pressure:[width_pressure(i),width_pressure(i+1)]
            }).collect();
            let previous=same_width.and_then(|p|p.flattened.as_ref());
            Some(canvas_core::LocalSequence::update_independent(previous,&pieces,pieces.len(),0,|i|{
                let width=|p:f64|if ink.pressure{ink.width*pressure_width_factor(ink.pressure_width,p)}else{ink.width};
                std::sync::Arc::new(flatten_piece(&pieces[i],width))
            }))
        }else{None};
        let texture_style=ink.texture.map(|t|(t,ink.width,ink.pressure,ink.opacity,ink.flow,ink.pressure_opacity));
        let texture_history=previous.filter(|p|p.texture_style==texture_style).and_then(|p|p.texture_history.clone());
        let gpu_polyline=previous.filter(|p|p.texture_style==texture_style).and_then(|p|p.gpu_polyline.clone());
        let gpu_flattened=previous.filter(|p|p.texture_style==texture_style).and_then(|p|p.gpu_flattened.clone());
        let gpu_contacts=previous.filter(|p|p.texture_style==texture_style&&p.gpu_color==ink.color).and_then(|p|p.gpu_contacts.clone());
        let ribbon_style=(ink.width,ink.pressure,ink.opacity,ink.flow,ink.pressure_opacity,ink.pressure_width,ink.texture.map_or(1.,Texture::base_factor));
        let ribbon_history=same_policy.filter(|p|p.ribbon_style==ribbon_style).and_then(|p|p.ribbon_history.clone());
        Self{smoothing:ink.smoothing,pressure_response:(ink.pressure_sensitivity,ink.pressure_range),pressure_width:ink.pressure_width,samples,segments,width:ink.width,pressure:ink.pressure,flow_ink,width_pressures,flattened,ribbon_style,ribbon_history,texture_style,texture_history,gpu_polyline,gpu_flattened,gpu_contacts,gpu_color:ink.color}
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
        let alpha=|(p,_,pressure):CenterPoint|style.alpha((p,pressure))*style.base(p);
        let width_at=|(p,pressure,_):CenterPoint|style.contact_width((p,pressure));
        let has_base=style.base(samples[0].position)>0.||profile.is_some_and(|p|p.parameter.key=="base");
        if has_base {
            // Constant native path is the fast path; the same ribbon used
            // for variable-pressure ink also supports spatial properties.
            // A stationary contact can contain multiple pressure updates.
            // A ribbon has no direction in this case and would be empty.
            let first=samples[0].position;
            let stationary=samples.iter().all(|s|s.position==first);
            let held=if geometry.flow_ink&&profile.is_none()&&!stationary&&
                samples.iter().all(|s|(s.position-first).hypot()<=ink.width*0.06){
                let pressure=samples.iter().map(|s|s.pressure).fold(0.,f64::max);
                let reach=0.06*style.contact_width((first,pressure));
                samples.iter().all(|s|(s.position-first).hypot()<=reach).then_some(pressure)
            }else{None};
            if let Some([r,g,b])=ink.secondary_color{
                let first_sample=samples[0];
                let sections=if stationary||held.is_some(){
                    // A dot gets a stable horizontal nib direction so a
                    // stationary pressure update cannot spin the pigments.
                    let pressure=held.unwrap_or_else(||samples.iter().map(|s|s.pressure).fold(0.,f64::max));
                    let end=Point::new(first.x+0.001,first.y);
                    let piece=std::sync::Arc::new(vec![(end,pressure,pressure)]);
                    ribbon((first,pressure,pressure),&[piece],width_at,alpha,None,true).0
                }else{
                    let pressure=geometry.width_pressures.as_ref().map_or(first_sample.pressure,|p|p.values()[0]);
                    let (sections,history)=ribbon((first,pressure,first_sample.pressure),
                        geometry.flattened.as_ref().ok_or("missing split-nib tessellation")?.values(),
                        width_at,alpha,geometry.ribbon_history.as_deref(),geometry.flow_ink);
                    geometry.ribbon_history=retain.then(||std::sync::Arc::new(history));
                    sections
                };
                paint_split_nib(sections,color,Color(r,g,b),out);
            } else if stationary || held.is_some() || (profile.is_none() && ((!ink.pressure && ink.pressure_opacity==0.) || samples.iter().all(|s|s.pressure==samples[0].pressure))) {
                let first=samples[0].position;
                let pressure=held.unwrap_or_else(||if stationary{samples.iter().map(|s|s.pressure).fold(0.,f64::max)}else{samples[0].pressure});
                let point=(first,pressure,pressure);
                let mut commands=vec![PathCommand::Move(first)];
                if stationary||held.is_some() { commands.push(PathCommand::Line(Point::new(first.x+0.001,first.y))); }
                else { commands.extend_from_slice(segments); }
                out.push(Primitive::Path {commands,fill:None,stroke:Some(Stroke{color,width:width_at(point),opacity:alpha(point)})});
            } else {
                let first=samples[0];
                let width_pressure=geometry.width_pressures.as_ref().map_or(first.pressure,|p|p.values()[0]);
                let (sections,history)=ribbon((first.position,width_pressure,first.pressure),
                    geometry.flattened.as_ref().ok_or("missing ribbon tessellation")?.values(),width_at,alpha,
                    geometry.ribbon_history.as_deref(),geometry.flow_ink);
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
fn paint_split_nib(sections:Vec<canvas_core::RibbonSection>,primary:Color,secondary:Color,out:&mut Vec<Primitive>){
    if primary==secondary{
        out.push(Primitive::Ribbon{sections,color:primary});
        return;
    }
    let middle=|s:&canvas_core::RibbonSection|s.left+(s.right-s.left)*0.5;
    let secondary_side=sections.iter().map(|s|canvas_core::RibbonSection{left:middle(s),right:s.right,opacity:s.opacity}).collect();
    // An opaque base makes the antialiased color seam blend into pigment
    // instead of the paper. For translucent ink use separate half-widths
    // so the combined stroke does not double its opacity.
    let primary_side=if sections.iter().all(|s|s.opacity==1.){sections}else{
        sections.iter().map(|s|canvas_core::RibbonSection{left:s.left,right:middle(s),opacity:s.opacity}).collect()
    };
    out.push(Primitive::Ribbon{sections:primary_side,color:primary});
    out.push(Primitive::Ribbon{sections:secondary_side,color:secondary});
}
/// Adaptive centerline tessellation follows the actual cubic, not the
/// sampling frequency. Pressure is interpolated along each segment.
fn flatten_piece(piece:&RibbonPiece,width:impl Fn(f64)->f64)->Vec<CenterPoint>{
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

    let a=piece.curve.start;let b=piece.curve.end;let [wa,wb]=piece.width_pressure;
    let mut points=vec![];
    match piece.curve.command.clone(){
        PathCommand::Cubic(p,q,r)=>subdivide(a.position,p,q,r,0.,1.,(width(wa).min(width(wb))*0.015).clamp(0.005,0.15),0,&mut points),
        _=>points.push((b.position,1.))
    }
    points.into_iter().map(|(p,t)|(p,wa+(wb-wa)*t,a.pressure+(b.pressure-a.pressure)*t)).collect()
}
fn round_steps(r:f64,angle:f64)->usize{
    // Bound the chord error of wide outlines, while keeping small brush
    // joins cheap. The ceiling bounds work for pathological imported widths.
    let max_angle=(2.*(1.-0.02/r.max(0.02)).acos()).min(std::f64::consts::PI/12.);
    (angle.abs()/max_angle).ceil().clamp(1.,64.) as usize
}
fn ribbon(first:CenterPoint,pieces:&[std::sync::Arc<Vec<CenterPoint>>],width:impl Fn(CenterPoint)->f64,
    alpha:impl Fn(CenterPoint)->f64,previous:Option<&RibbonHistory>,round:bool)
    ->(Vec<canvas_core::RibbonSection>,RibbonHistory){

    use canvas_core::RibbonSection;
    fn dist(a:Point,b:Point)->f64{(a.x-b.x).hypot(a.y-b.y)}
    let mut points=Vec::with_capacity(pieces.len()+1);
    points.push(first);
    for piece in pieces{
        for &point in piece.iter(){
            let last=points.last_mut().unwrap();
            if dist(last.0,point.0)>1e-8{points.push(point);}
            else if round&&point.1>last.1{*last=point;}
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
        let sweeps=if round{round_steps(r,std::f64::consts::FRAC_PI_2)}else{12};
        for i in 0..=sweeps{
            let angle=(i as f64/sweeps as f64)*std::f64::consts::FRAC_PI_2;
            let (long,wide)=if start{(-angle.cos(),angle.sin())}else{(angle.sin(),angle.cos())};
            out.push(section(offset(p,t,r*long),n,r*wide,a));
        }
    };
    let add_round=|out:&mut Vec<RibbonSection>,p:Point,t:Point,r:f64,a:f64,angle:f64|{
        let steps=round_steps(r,angle);
        for i in 0..=steps{
            let (s,c)=(angle*i as f64/steps as f64).sin_cos();
            out.push(section(p,Point::new(-t.y*c-t.x*s,t.x*c-t.y*s),r,a));
        }
    };
    let steep=|outer:CenterPoint,inner:CenterPoint|
        0.5*(width(outer)-width(inner))>dist(outer.0,inner.0);
    let first=points[0];let r=width(first)/2.;let a=alpha(first);
    cap(&mut out,first.0,start,r,a,true);
    if round&&steep(first,points[1]){
        add_round(&mut out,first.0,start,r,a,std::f64::consts::TAU);
    }
    // The output at index i depends on center points i, i+1 and i+2.
    // The shared local-sequence cache therefore retains every interior
    // section whose complete three-point neighborhood is unchanged.
    let history=canvas_core::LocalSequence::update(previous,&points,points.len()-2,2,|index|{
        let i=index+1;
        let p=points[i].0;let before=unit(points[i-1].0,p);let after=unit(p,points[i+1].0);
        let n=Point::new(-before.y-after.y,before.x+after.x);
        let l=n.x.hypot(n.y);
        let n=if l>1e-8{Point::new(n.x/l,n.y/l)}else{Point::new(-after.y,after.x)};
        let r=width(points[i])/2.;
        let a=alpha(points[i]);
        if round{
            let turn=(before.x*after.y-before.y*after.x).atan2(before.x*after.x+before.y*after.y);
            // Reversals can be real corners or subpixel pen jitter. The
            // swept round tip must never stick out beyond its local radius.
            // A pressure peak can fully contain the neighboring tip.
            // Retain a whole round contact at the peak, not a half-disc
            // cut across by a suddenly narrower strip.
            let peak=width(points[i])>=width(points[i-1])&&width(points[i])>=width(points[i+1])
                &&(steep(points[i],points[i-1])||steep(points[i],points[i+1]));
            if peak||turn.abs()>std::f64::consts::PI/8.{
                let sweep=if peak{turn+std::f64::consts::TAU.copysign(turn)}else{turn};
                let mut join=Vec::new();
                add_round(&mut join,p,before,r,a,sweep);
                return RibbonJoin::Round(join.into());
            }
            return RibbonJoin::Single(section(p,n,r,a));
        }
        let m=(n.x*(-after.y)+n.y*after.x).abs().max(0.5);
        RibbonJoin::Single(section(p,n,r/m,a))
    });
    for join in history.values(){join.append(&mut out);}
    let last=*points.last().unwrap();let r=width(last)/2.;let a=alpha(last);
    if round&&steep(last,points[points.len()-2]){
        add_round(&mut out,last.0,end,r,a,std::f64::consts::TAU);
    }
    cap(&mut out,last.0,end,r,a,false);
    (out,history)
}
pub const SPLIT:&str="phenix.ink.split";
pub const FINELINER:&str="phenix.ink.fineline";
pub const PENCIL:&str="phenix.ink.pencil";
/// Presets are ordinary brush values. External brushes can instead supply
/// another ObjectType and any build/render algorithm they need.
#[derive(Clone,Copy)]
pub struct InkBrush{
    id:&'static str,label:&'static str,icon:&'static str,color_sample:&'static str,width:f64,color:[u8;3],
    opacity:f64,smoothing:f64,pressure:bool,pressure_opacity:f64,flow:f64,
    texture:Option<Texture>,
}
/// Fountain-pen contrast: light strokes at 4% of the size, about 1:25.
const PEN_PRESSURE_WIDTH:f64=0.96;
/// Slightly firm, so ordinary writing stays thin and a press stands out.
const PEN_PRESSURE_SENSITIVITY:f64=0.35;
const PEN:InkBrush=InkBrush{id:TOOL,label:"Ink pen",icon:"M 8 17 Q 8.9 14.7 8.6 11.2 L 12 6.4 L 18 2.6 L 22.5 7.1 L 18.7 13.1 L 13.9 16.5 Q 10.6 16.2 8 17 Z M 12 6.4 L 18.7 13.1 M 8 17 L 11.9 13.1 M 12 11.3 Q 13 10.3 14 11.3 Q 15 12.3 14 13.3 Q 13 14.3 12 13.3 Q 11 12.3 12 11.3 Z",color_sample:"M 8.2 16.7 C 7.8 18 6.7 16.8 5.6 18.4 C 4.3 20.2 6.1 21.3 8 20.1 C 9.2 19.4 10.1 19 11.6 19.4 C 10.1 19.5 9.7 20 8.7 20.8 C 5.4 23.3 1.8 21.8 3.5 19 C 4.6 17.1 6.9 17.8 8.2 16.7 Z",width:4.,color:[39,72,108],opacity:1.,smoothing:0.75,pressure:true,pressure_opacity:0.,flow:1.,texture:None};
const SPLIT_NIB:InkBrush=InkBrush{id:SPLIT,label:"Split nib",width:12.,color:[40,119,197],
    icon:"M 5 19 L 6 13 L 15 3 L 21 9 L 12 19 Z M 5 19 L 15.5 8.5 M 10 14 L 13 17 M 13 11 L 16 14",..PEN};
const SPLIT_SECONDARY:[u8;3]=[221,107,48];
const FINE:InkBrush=InkBrush{id:FINELINER,label:"Fineliner",icon:"M 8.10 16.35 L 10.72 13.73 M 9.90 12.92 L 11.95 10.87 10.96 9.88 12.70 8.15 13.09 6.20 16.13 3.16 Q 16.76 2.53 17.43 3.20 L 21.25 7.02 Q 21.92 7.69 21.29 8.32 L 18.25 11.36 16.30 11.75 14.57 13.49 13.58 12.50 11.53 14.55 Z",color_sample:"M 8.8 16.7 Q 6.5 19.3 3.4 21.9 Q 2.8 22.45 2.3 21.85 Q 1.85 21.3 2.45 20.8 Q 5.4 18.35 7.7 15.8 Z",width:1.5,pressure:false,..PEN};
const GRAPHITE:InkBrush=InkBrush{id:PENCIL,label:"Graphite",icon:"M 7.80 17.10 L 11.23 6.67 14.98 2.92 Q 15.61 2.29 16.29 2.96 L 21.94 8.61 Q 22.61 9.29 21.98 9.92 L 18.23 13.67 Z M 9.38 12.31 L 12.59 15.52 M 11.23 6.67 Q 13.28 11.62 18.23 13.67 M 14.38 10.52 L 19.11 5.79",color_sample:"M 8.2 16.4 L 8.9 17.2 L 3.2 22 L 2.3 21.1 Z M 6.3 17.35 L 6.9 17.95 L 2.15 21.25 L 1.75 20.6 Z M 8.8 18.1 L 9.35 18.75 L 5.05 22.2 L 4.45 21.55 Z M 6.3 21.05 L 6.8 21.6 L 5.95 22.2 L 5.45 21.68 Z",width:3.5,color:[90,90,90],opacity:0.95,smoothing:0.35,pressure:false,pressure_opacity:1.,flow:0.9,
    texture:Some(Texture{crisp:false,strength:1.,grain:0.32,coverage:0.92,base:0.,edge:0.25,variation:0.55,seed:0,tilt_gain:2.8,pressure_width:0.15,accumulation:1.,hardness:Some(0.25)}),..PEN};
const MARKER:InkBrush=InkBrush{id:HIGHLIGHT,label:"Highlight",icon:"M 5.25 12.39 L 8.65 9.00 13.24 6.52 15.93 3.83 Q 16.64 3.13 17.35 3.83 L 20.32 6.80 Q 21.02 7.51 20.32 8.22 L 17.63 10.91 15.15 15.50 11.76 18.90 Q 11.44 19.21 10.89 18.92 L 4.97 13.73 Q 4.40 13.25 5.25 12.39 Z M 8.83 8.90 L 15.25 15.32",color_sample:"M 4.48 13.41 L 11.31 19.06 9.32 19.71 3.88 20.42 1.40 20.27 1.90 16.39 Z",width:16.,color:[244,207,45],opacity:0.32,smoothing:0.35,pressure:false,..PEN};
static INK_TYPE:InkType=InkType;
impl Brush for InkBrush{
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn tool_id(&self)->&'static str{self.id}
    fn label(&self)->&'static str{self.label}
    fn icon(&self)->Option<&'static str>{Some(self.icon)}
    fn icon_color_sample(&self)->Option<&'static str>{Some(self.color_sample)}
    fn palette_foreground(&self)->Option<&'static str>{(self.id!=HIGHLIGHT).then_some("color")}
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
            methods.push(canvas_core::ScenarioMethod::new("pigment-standard",&["pen"]));
            methods.push(canvas_core::ScenarioMethod::new("pigment-crisp",&["pen"]));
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
            for (method,crisp) in [("pigment-standard",false),("pigment-crisp",true)]{
                // Same document positions, dynamics and tilt in both modes.
                // Upright pressure ramp, tilted ramp, then crossed shading.
                let mut steps=vec![ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"width":11.,"crisp":crisp}})}];
                for (start,end,angle,ramp) in [
                    ([25.,32.],[220.,32.],0.,true),
                    ([25.,81.],[220.,81.],1.2,true),
                    ([44.,124.],[205.,163.],1.2,false),
                    ([44.,140.],[205.,123.],1.2,false),
                    ([44.,156.],[205.,141.],1.2,false),
                ]{
                    let samples=(0..97).map(|i|{
                        let t=i as f64/96.;
                        let mut sample=Sample::new(Point::new(start[0]+(end[0]-start[0])*t,start[1]+(end[1]-start[1])*t),if ramp{0.12+0.88*t}else{0.62});
                        sample.tilt=Some(canvas_core::PenTilt{inclination:angle,azimuth:Some(0.)});
                        sample.time_ms=Some(i as f64*8.);sample
                    }).collect();
                    steps.push(ScenarioStep::Gesture{tool:None,samples});
                }
                steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(5),object_type:Some(TYPE.into()),..Default::default()}));
                cases.push(ToolScenario{method:method.into(),device:"pen".into(),steps});
            }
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
            Parameter::number("width","Size",self.width,0.1,100.,&[0.5,1.,1.5,2.5,4.,7.,12.,16.,24.,40.]).logarithmic().slider_style("width").describe("Stroke width in document units before pressure or tilt effects.").quick("M 4 6 H 20 M 6 12 H 18 M 8 18 H 16"),
            Parameter::color("color",if self.id==SPLIT{"Primary"}else{"Color"},self.color).describe("Pigment color of new strokes.").quick("M 20 12 A 8 8 0 1 1 4 12 A 8 8 0 1 1 20 12 Z"),
            Parameter::number("opacity","Opacity",self.opacity*self.flow,0.01,1.,&[0.1,0.25,0.5,0.75,1.]).percent().slider_style("opacity").describe("Controls overall mark intensity. Hardness and pressure still affect graphite deposition.").quick("M 12 3.5 C 15 8.1 18.5 11.4 18.5 15 C 18.5 18.6 15.6 21 12 21 C 8.4 21 5.5 18.6 5.5 15 C 5.5 11.4 9 8.1 12 3.5 Z M 8.5 15 C 8.5 16.8 9.6 18 11 18.3"),
            {
                let range=Parameter::range("pressure_range","Pressure effect range",[0.,1.],0.,1.).percent().describe("Map physical pressure into these effective endpoints. Equal endpoints give constant pressure. Affects only pressure-driven brush properties.");
                if self.pressure||self.pressure_opacity>0.||self.texture.is_some(){range.quick("M 4 12 H 20 M 8 8 V 16 M 16 8 V 16")}else{range.advanced()}
            },
            {
                let sensitivity=Parameter::number("pressure_sensitivity","Pressure sensitivity",if self.pressure{PEN_PRESSURE_SENSITIVITY}else{linear_sensitivity()},0.,1.,&[0.,0.25,0.5,0.75,1.]).percent()
                    .marks(&[(0.,"Firm"),(0.5,"Linear"),(1.,"Light")]).describe("How hard to press for a strong mark. Firm keeps light strokes thin until you press down; Light reaches full strength early.");
                if self.pressure||self.texture.is_some(){sensitivity}else{sensitivity.advanced()}
            },
            Parameter::number("pressure_opacity","Pressure → opacity",self.pressure_opacity,0.,1.,&[0.,0.5,1.]).percent().advanced().describe("How strongly effective stylus pressure changes mark opacity, independently of width and lead hardness."),
        ];
        if self.pressure{
            // Next to the other pressure settings, before pressure opacity.
            values.insert(values.len()-1,Parameter::number("pressure_width","Pressure → width",PEN_PRESSURE_WIDTH,0.,1.,&[0.,0.5,0.9,1.]).percent()
                .describe("How much pressure changes the line width. 0% keeps the full size; 100% goes from a hairline to the full size."));
        }
        if self.id==SPLIT{
            values.insert(2,Parameter::color("secondary_color","Secondary",SPLIT_SECONDARY)
                .describe("Pigment on the other side of the split nib.")
                .quick("M 20 12 A 8 8 0 1 1 4 12 A 8 8 0 1 1 20 12 Z"));
        }
        values.push(Parameter::named_color_slot());
        let (stops,help):(&[f64],_)=if matches!(self.id,TOOL|SPLIT){
            (&[],"Smooths the path and pressure-driven width without changing pressure opacity. Increase it to reduce edge chatter.")
        }else{(&[0.,0.35,0.6,0.75,1.],"Filters input jitter and smooths the centerline. Higher values reduce small irregularities.")};
        values.push(Parameter::number("smoothing","Smoothing",self.smoothing,0.,1.,stops).percent().quick("M 4 16 C 7 16 7.5 8 11 8 C 14.5 8 15.5 16 19.5 11 L 20 10.5").describe(help));
        if self.id==HIGHLIGHT{
            // Highlighters have constant coverage, independently of stylus force.
            values.retain(|p|!matches!(p.key,"pressure_range"|"pressure_sensitivity"|"pressure_opacity"));
            values.push(Parameter::toggle("uniform_coverage","Uniform overlap",true).advanced().describe("Keep same-color overlaps at the strongest opacity instead of accumulating darkness. Different colors still mix."));
        }
        if let Some(t)=self.texture{
            if let Some(h)=t.hardness{
                values.push(Parameter::number("hardness","Lead hardness",h,0.,1.,&[0.,0.25,0.5,0.75,1.]).percent().marks(&[(0.,"6B"),(0.25,"3B"),(0.5,"HB"),(0.75,"3H"),(1.,"6H")]).describe("Soft lead transfers more pigment at light pressure; hard lead transfers less even under heavy pressure. Pencil grades are approximate reference points on the continuous scale."));
            }
            values.push(Parameter::toggle("crisp","Crisp pigment",t.crisp).describe("More defined graphite deposits and a shorter edge fade. Retains paper tooth, tilt shading and pigment buildup."));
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
        sample.pressure=ink.effective_pressure(sample.pressure);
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
    fn render_samples(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        render_ink(self.preview_ink(samples,settings,ctx)?,out)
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
        let ink=self.preview_ink(&samples,&settings,ctx)?;
        if let Some(contacts)=contacts_for_ink(&ink)?{
            return Ok(Some(ParameterSweep{scale,paths,contacts}));
        }
        render_ink(ink,&mut paths)?;
        Ok(Some(ParameterSweep{scale,paths,contacts:vec![]}))
    }
    fn parameter_sweep(&self,parameter:&Parameter,settings:&Value,viewport:SweepViewport,ctx:&ToolRead<'_>)->Result<Option<ParameterSweep>>{
        use canvas_core::PenTilt;
        let key=parameter.key;
        if !matches!(key,"width"|"opacity"|"pressure_opacity"|"pressure_sensitivity"|"smoothing"|"texture_strength"|"grain"|"coverage"|"base"|"edge"|"variation"|"tilt_gain"|"pressure_width"|"accumulation"|"hardness"){return Ok(None);}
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
            let mut s=PointerSample::new(Point::new(x,y),if matches!(key,"pressure_opacity"|"pressure_width"|"pressure_sensitivity"){0.35}else{0.75});
            s.time_ms=Some(i as f64*8.);
            if tilt>0.{s.tilt=Some(PenTilt{inclination:tilt,azimuth:Some(0.6)});}
            s
        }).collect::<Vec<_>>();
        let ink=self.preview_ink(&samples,&sample_settings,ctx)?;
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
    fn contact_samples(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>,previous:Option<&canvas_core::PreviewState>)->Result<Option<(Vec<canvas_render::textured::Contact>,Option<canvas_core::PreviewState>)>>{
        if self.texture.is_none(){return Ok(None);}
        let ink=self.preview_ink(samples,settings,ctx)?;
        if !ink.texture.is_some_and(analytic_contact_material){return Ok(None);}
        let mut geometry=InkGeometry::update(&ink,previous.and_then(|p|p.get::<InkGeometry>()));
        let contacts=contacts_for_geometry(&ink,&mut geometry,true)?;
        Ok(contacts.map(|contacts|(contacts,Some(canvas_core::PreviewState::new(geometry)))))
    }
    fn render_samples_incremental(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>,previous:Option<&canvas_core::PreviewState>,out:&mut Vec<Primitive>)->Result<Option<canvas_core::PreviewState>>{
        let ink=self.preview_ink(samples,settings,ctx)?;
        let mut geometry=InkGeometry::update(&ink,previous.and_then(|p|p.get::<InkGeometry>()));
        render_geometry(&ink,&mut geometry,true,out)?;
        Ok(Some(canvas_core::PreviewState::new(geometry)))
    }
}
impl InkBrush{
    fn preview_ink(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>)->Result<Ink>{
        let mut ink=self.ink(samples,settings)?;
        if let Some(key)=ink.color_slot.as_deref(){
            let Color(r,g,b)=ctx.document.named_palette().resolve(canvas_core::NamedColorBinding{key,fallback:ink.color}).color;
            ink.color=[r,g,b];
        }
        Ok(ink)
    }
    fn ink(&self,samples:&[PointerSample],settings:&Value)->Result<Ink>{
        let samples=samples.to_vec();
        let number=|key:&str|->Result<f64>{settings[key].as_f64().ok_or_else(||format!("missing parameter {key}").into())};
        let texture=if self.texture.is_some(){
            let first=samples.first().ok_or("empty texture stroke")?.position;
            Some(Texture{crisp:settings["crisp"].as_bool().unwrap_or(false),strength:number("texture_strength")?,grain:number("grain")?,coverage:number("coverage")?,
                base:number("base")?,edge:number("edge")?,variation:number("variation")?,
                seed:first.x.to_bits().rotate_left(17)^first.y.to_bits(),
                tilt_gain:number("tilt_gain")?,pressure_width:number("pressure_width")?,accumulation:number("accumulation")?,
                hardness:self.texture.and_then(|t|t.hardness).map(|_|number("hardness")).transpose()?})
        }else{None};
        let ink=Ink{samples,texture,width:number("width")?,color:serde_json::from_value(settings["color"].clone())?,
            secondary_color:if self.id==SPLIT{Some(serde_json::from_value(settings["secondary_color"].clone())?)}else{None},
            color_slot:settings["color_slot"].as_str().filter(|key|!key.is_empty()).map(str::to_owned),
            opacity:number("opacity")?,flow:1.,pressure:self.pressure,
            pressure_range:settings.get("pressure_range").map(|v|serde_json::from_value(v.clone())).transpose()?.unwrap_or_else(full_pressure_range),
            pressure_sensitivity:settings["pressure_sensitivity"].as_f64().unwrap_or_else(linear_sensitivity),
            pressure_width:if self.pressure{number("pressure_width")?}else{legacy_pressure_width()},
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
mod catalog;
pub struct InkPlugin;
impl phenix_plugin::PluginInstance for InkPlugin {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        into.add(canvas_core::ObjectContribution(Box::new(InkType)))?;
        into.add(canvas_core::ObjectContribution(Box::new(FinelinerPathType)))?;
        // Split nib stays in the development composition as a multi-color test brush.
        for brush in [PEN,FINE,GRAPHITE,MARKER,SPLIT_NIB]{into.add(canvas_core::ToolContribution(Box::new(BrushTool(brush))))?;}
        into.add(canvas_core::ToolContribution(Box::new(eraser_tool::Eraser)))?;
        into.add(canvas_core::Workspace::new("phenix.ink.notes", "Notes", &[TOOL,FINELINER,PENCIL,HIGHLIGHT,ERASE]))?;
        into.add(catalog::catalog())
    }
}

// Interpolate the filtered centerline with shared tangents. Raw mode stays a
// polyline. Limit handle length to avoid large overshoot at tight corners.
fn segment(samples:&[Sample],i:usize,strength:f64,continuous:bool)->PathCommand {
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
    let k=if continuous{strength+0.15*strength*(1.-strength)}else{0.15+0.85*strength};
    let k=k*len/3.;
    PathCommand::Cubic(Point::new(a.x+ta.x*k,a.y+ta.y*k),
        Point::new(b.x-tb.x*k,b.y-tb.y*k),b)
}
const WIDTH_NEIGHBORS:usize=4;
fn smooth_width_pressure(samples:&[Sample],i:usize,width:f64,strength:f64)->f64{
    let pressure=samples[i].pressure;
    if strength==0.{return pressure;}
    // Work in travelled document distance, not time or screen zoom. A
    // bounded symmetric neighborhood catches slow-pen pressure changes
    // without delaying the stroke or invalidating its stable preview.
    let reach=(width*0.22).clamp(0.5,20.);
    let mut sum=pressure;let mut total=1.;
    for direction in [-1,1]{
        let mut index=i;let mut distance=0.;
        for _ in 0..WIDTH_NEIGHBORS{
            let Some(j)=index.checked_add_signed(direction).filter(|j|*j<samples.len())else{break;};
            distance+=(samples[j].position-samples[index].position).hypot();
            if distance>=reach{break;}
            let weight=(1.-distance/reach).powi(2);
            sum+=weight*samples[j].pressure;total+=weight;
            index=j;
        }
    }
    pressure+(sum/total-pressure)*(0.85*strength)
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

#[cfg(test)]
mod typed_preview_tests{
    use super::*;

    #[test]
    fn pressure_range_maps_raw_input_and_preserves_stored_samples()->Result<()>{
        assert_eq!(map_pressure(0.,0.5,[0.2,0.8]),0.2);
        assert_eq!(map_pressure(1.,0.5,[0.2,0.8]),0.8);
        assert!((map_pressure(0.5,0.5,[0.2,0.8])-0.5).abs()<1e-12);
        assert_eq!(map_pressure(0.9,0.5,[0.4,0.4]),0.4);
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
    fn ribbon_widths(ink:Ink)->Result<Vec<f64>>{
        let ink_end=ink.samples[ink.samples.len()-1].position.x;
        let mut out=vec![];render_ink(ink,&mut out)?;
        let [Primitive::Ribbon{sections,..}]=out.as_slice()else{return Err("expected a ribbon".into());};
        // Leave out the rounded caps, which taper to a point.
        Ok(sections.iter().filter(|s|{let x=(s.left.x+s.right.x)/2.;x>1.&&x<ink_end-1.})
            .map(|s|(s.left.x-s.right.x).hypot(s.left.y-s.right.y)).collect())
    }
    #[test]
    fn strokes_saved_before_the_pressure_response_keep_their_look()->Result<()>{
        let samples:Vec<_>=(0..=10).map(|i|Sample::new(Point::new(i as f64*20.,0.),i as f64/10.)).collect();
        let settings=canvas_core::resolve_parameters(&PEN.parameters(),&Value::Null)?;
        let mut stored=serde_json::to_value(PEN.ink(&samples,&settings)?)?;
        let fields=stored.as_object_mut().unwrap();
        fields.remove("pressure_sensitivity");fields.remove("pressure_width");
        let old=decode(1,&stored)?;
        let style=InkStyle{ink:&old,profile:None};
        for s in &samples{
            let width=style.contact_width((s.position,old.effective_pressure(s.pressure)));
            assert!((width-old.width*(0.1+0.9*s.pressure)).abs()<1e-9);
        }
        Ok(())
    }
    #[test]
    fn sensitivity_bends_the_response_but_keeps_its_ends()->Result<()>{
        for sensitivity in [0.,0.25,0.5,0.75,1.]{
            assert_eq!(map_pressure(0.,sensitivity,[0.2,0.8]),0.2);
            assert!((map_pressure(1.,sensitivity,[0.2,0.8])-0.8).abs()<1e-12);
        }
        let middle=|s|map_pressure(0.5,s,[0.,1.]);
        assert!(middle(0.)<middle(0.25)&&middle(0.25)<0.5&&middle(0.5)==0.5&&0.5<middle(0.75)&&middle(0.75)<middle(1.));
        // Changing it mid-preview must not reuse the previous geometry.
        let samples=[Sample::new(Point::new(0.,0.),0.1),Sample::new(Point::new(20.,20.),0.9)];
        for (key,value) in [("pressure_sensitivity",0.1),("pressure_width",0.3)]{
            let mut settings=canvas_core::resolve_parameters(&PEN.parameters(),&Value::Null)?;
            let mut geometry=InkGeometry::update(&PEN.ink(&samples,&settings)?,None);
            render_geometry(&PEN.ink(&samples,&settings)?,&mut geometry,true,&mut vec![])?;
            settings[key]=serde_json::json!(value);
            let ink=PEN.ink(&samples,&settings)?;
            let mut next=InkGeometry::update(&ink,Some(&geometry));
            let mut actual=vec![];render_geometry(&ink,&mut next,true,&mut actual)?;
            let mut full=vec![];render_ink(ink,&mut full)?;
            assert_eq!(actual,full,"{key}");
        }
        Ok(())
    }
    #[test]
    fn pen_goes_from_a_hairline_to_the_full_size_and_can_be_constant()->Result<()>{
        let samples:Vec<_>=(0..=20).map(|i|Sample::new(Point::new(i as f64*20.,0.),i as f64/20.)).collect();
        let mut settings=canvas_core::resolve_parameters(&PEN.parameters(),&Value::Null)?;
        settings["width"]=serde_json::json!(20.);
        settings["smoothing"]=serde_json::json!(0.);
        for (effect,thinnest) in [(PEN_PRESSURE_WIDTH,0.8),(1.,20.*MIN_PRESSURE_WIDTH),(0.,20.)]{
            settings["pressure_width"]=serde_json::json!(effect);
            let widths=ribbon_widths(PEN.ink(&samples,&settings)?)?;
            let (min,max)=widths.iter().fold((f64::INFINITY,0_f64),|(lo,hi),w|(lo.min(*w),hi.max(*w)));
            assert!(min>=thinnest-1e-6&&min<thinnest+1.1,"{effect}: {min}");
            assert!(max>18.&&max<=20.+1e-6,"{effect}: {max}");
        }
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
    fn crisp_graphite_is_opt_in_and_committed_with_its_material()->Result<()>{
        use canvas_core::{resolve_parameters,scenario_samples};
        let samples=scenario_samples("pen",&[Point::new(0.,2.),Point::new(48.,2.)]);
        let settings=resolve_parameters(&GRAPHITE.parameters(),&Value::Null)?;
        let default=GRAPHITE.ink(&samples,&settings)?;
        assert!(serde_json::to_value(&default)?["texture"].get("crisp").is_none());
        let ordinary=contacts_for_ink(&default)?.ok_or("missing default contacts")?;
        assert!(ordinary.iter().all(|c|c.grain[3]<2.));
        let settings=resolve_parameters(&GRAPHITE.parameters(),&serde_json::json!({"crisp":true}))?;
        let marked=GRAPHITE.ink(&samples,&settings)?;
        let saved=serde_json::to_value(&marked)?;
        assert_eq!(saved["texture"]["crisp"],true);
        let reopened:Ink=serde_json::from_value(saved)?;
        let contacts=contacts_for_ink(&reopened)?.ok_or("missing crisp contacts")?;
        assert_eq!(contacts,contacts_for_ink(&marked)?.ok_or("missing initial crisp contacts")?);
        assert_eq!(ordinary.len(),contacts.len());
        for (mut plain,marked) in ordinary.into_iter().zip(contacts){
            plain.grain[3]+=2.;
            assert_eq!(plain,marked);
        }
        Ok(())
    }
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
            assert!((style.contact_width((point,0.75))-expected*(1.-PEN_PRESSURE_WIDTH*0.25)).abs()<1e-9);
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
            grain:[texture.grain.min(style.width(sample.position)).max(0.05) as f32,texture.variation as f32,(texture.seed%65521) as f32,canvas_render::textured::Contact::flags(dot,texture.crisp)],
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
    let mut ink=Ink{samples:samples.clone(),width:20.,smoothing:0.,color:GRAPHITE.color,secondary_color:None,color_slot:None,opacity:GRAPHITE.opacity,pressure:false,pressure_opacity:1.,uniform_coverage:false,pressure_range:[0.,1.],pressure_sensitivity:0.5,pressure_width:0.9,flow:GRAPHITE.flow,texture:Some(t)};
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
    let mut ink=Ink{samples:(0..64).map(|i|Sample::new(Point::new(i as f64*2.,(i as f64*0.2).sin()*20.),0.2+i as f64/100.)).collect(),width:20.,smoothing:0.75,color:GRAPHITE.color,secondary_color:None,color_slot:None,opacity:GRAPHITE.opacity,pressure:true,pressure_opacity:1.,uniform_coverage:false,pressure_range:[0.,1.],pressure_sensitivity:0.5,pressure_width:0.9,flow:GRAPHITE.flow,texture:GRAPHITE.texture};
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

#[cfg(test)]
mod flowing_outline_tests{
    use super::*;
    fn jitter()->Vec<Sample>{
        [(0.,0.,0.95),(0.14,0.03,1.),(0.01,-0.01,0.96),(-0.16,0.13,0.78),
         (0.03,0.08,0.98),(-0.02,-0.02,0.83),(-0.2,0.17,0.94)]
            .into_iter().map(|(x,y,p)|Sample::new(Point::new(x,y),p)).collect()
    }
    #[test]
    fn wide_ink_does_not_spike_during_nearly_stationary_reversal()->Result<()>{
        let mut settings=canvas_core::resolve_parameters(&PEN.parameters(),&Value::Null)?;
        settings["width"]=serde_json::json!(100.);
        let mut samples=jitter();
        // Keep the jitter within a real stroke, so it exercises the ribbon
        // geometry rather than being simplified into a stationary contact.
        samples.push(Sample::new(Point::new(0.8,9.),0.95));
        for strength in [0.,0.35,0.75,1.]{
            settings["smoothing"]=serde_json::json!(strength);
            let ink=PEN.ink(&samples,&settings)?;
            let mut out=vec![];
            render_ink(ink,&mut out)?;
            let [Primitive::Ribbon{sections,..}]=out.as_slice()else{panic!("expected a variable-width ribbon");};
            let extent=sections.iter().flat_map(|s|[s.left,s.right]).map(|p|p.x.abs()).fold(0.,f64::max);
            assert!(extent<=50.9,"static 50-unit radius inflated to {extent} at smoothing {strength}");
        }
        Ok(())
    }
    #[test]
    fn broad_held_contact_marks_a_single_round_peak_for_pressure_changes()->Result<()>{
        let mut settings=canvas_core::resolve_parameters(&PEN.parameters(),&Value::Null)?;
        settings["pressure_sensitivity"]=serde_json::json!(0.5);
        settings["width"]=serde_json::json!(100.);
        settings["smoothing"]=serde_json::json!(0.75);
        let samples=[Sample::new(Point::new(50.,50.),0.1),Sample::new(Point::new(50.7,51.2),0.9),
            Sample::new(Point::new(49.8,50.7),0.16)];
        let ink=PEN.ink(&samples,&settings)?;
        let mut out=vec![];render_ink(ink,&mut out)?;
        let [Primitive::Path{commands,stroke:Some(stroke),..}]=out.as_slice()else{panic!("expected one round native contact");};
        assert_eq!(commands.as_slice(),&[PathCommand::Move(samples[0].position),PathCommand::Line(Point::new(50.001,50.))]);
        assert!((stroke.width-(100.-PEN_PRESSURE_WIDTH*10.)).abs()<1e-10);
        Ok(())
    }
    #[test]
    fn smoothing_is_continuous_and_filters_radius_without_filtering_pigment()->Result<()>{
        let control=PEN.parameters().into_iter().find(|p|p.key=="smoothing").unwrap();
        assert!(matches!(control.kind,canvas_core::ParameterKind::Number{choices,..} if choices.is_empty()));
        let mut settings=canvas_core::resolve_parameters(&PEN.parameters(),&Value::Null)?;
        settings["pressure_sensitivity"]=serde_json::json!(0.5);
        settings["width"]=serde_json::json!(100.);
        settings["pressure_opacity"]=serde_json::json!(0.8);
        let samples:Vec<_>=(0..9).map(|i|Sample::new(Point::new(i as f64*1.1,0.),if i==4{0.95}else{0.3})).collect();
        let mut prior_width=1.;
        for strength in [0.,0.01,0.1,0.37,0.62,0.75,1.]{
            settings["smoothing"]=serde_json::json!(strength);
            let ink=PEN.ink(&samples,&settings)?;
            let geometry=InkGeometry::update(&ink,None);
            let width=geometry.width_pressures.as_ref().unwrap().values()[4];
            assert!(width<prior_width&&width>=0.3);
            prior_width=width;
            assert_eq!(geometry.samples.values().iter().map(|s|s.pressure).collect::<Vec<_>>(),
                samples.iter().map(|s|s.pressure).collect::<Vec<_>>());
        }
        Ok(())
    }
}

#[cfg(test)]
mod split_review_tests{
    use super::*;
    #[test]
    fn split_nib_has_a_complete_round_dot_and_opposite_sides()->Result<()>{
        let mut settings=canvas_core::resolve_parameters(&SPLIT_NIB.parameters(),&Value::Null)?;
        settings["opacity"]=serde_json::json!(0.7);
        let sample=|x,p|Sample::new(Point::new(x,40.),p);
        for samples in [vec![sample(20.,1.)],vec![sample(20.,1.),sample(95.,1.)]]{
            let mut out=vec![];
            render_ink(SPLIT_NIB.ink(&samples,&settings)?,&mut out)?;
            let [Primitive::Ribbon{sections:a,color:primary},Primitive::Ribbon{sections:b,color:secondary}]=out.as_slice()
                else{panic!("expected two solid pigments");};
            assert_ne!(primary,secondary);
            assert!(a.len()>=14,"expected both sampled semicircles");
            assert_eq!(a.len(),b.len());
            assert!(a.iter().zip(b).all(|(a,b)|a.right==b.left&&a.opacity==b.opacity));
            assert!(a.iter().any(|a|a.left.y>40.5));
            assert!(b.iter().any(|b|b.right.y<39.5));
        }
        Ok(())
    }
}
