//! Transient, object-independent presentation. Providers choose semantic
//! values and anchors; the engine owns units, screen sizing and rendering.
use super::*;

#[derive(Clone,Copy)]
pub struct PresentationSubject<'a>{pub schema:u32,pub payload:&'a Value,pub transform:Transform}
#[derive(Clone,Copy,Debug)]
pub enum Quantity{Length(f64),Angle(f64),Area(f64),Scalar(f64)}
#[derive(Clone,Debug)]
pub enum LabelContent{Text(String),Measurement{value:Quantity,prefix:&'static str}}
#[derive(Clone,Debug)]
pub struct DetailLabel{
    pub content:LabelContent,pub anchor:Point,
    /// World-space direction; offset is a constant number of screen dp.
    pub direction:Point,pub offset_dp:f64,
}
#[derive(Default)]
pub struct Presentation{pub labels:Vec<DetailLabel>,pub guides:Vec<Primitive>,pub measurement_origin:Option<Point>}
impl Presentation{
    pub fn measure(&mut self,value:Quantity,prefix:&'static str,anchor:Point,direction:Point,offset_dp:f64){
        self.labels.push(DetailLabel{content:LabelContent::Measurement{value,prefix},anchor,direction,offset_dp});
    }
    pub fn label(&mut self,text:impl Into<String>,anchor:Point,direction:Point,offset_dp:f64){
        self.labels.push(DetailLabel{content:LabelContent::Text(text.into()),anchor,direction,offset_dp});
    }
    pub fn distance(&mut self,a:Point,b:Point,prefix:&'static str,direction:Point){
        self.measure(Quantity::Length((b.x-a.x).hypot(b.y-a.y)),prefix,Point::new(a.x/2.+b.x/2.,a.y/2.+b.y/2.),direction,14.);
    }
    pub fn emit(self,view:Viewport,format:MeasurementFormat,out:&mut Vec<Primitive>){
        out.extend(self.guides);
        let mut occupied:Vec<[f64;4]>=out.iter().filter_map(|p|match p{
            Primitive::OverlayLabel{position,text,size,..}=>Some(screen_label_bounds(view,*position,text,*size)),_=>None
        }).collect();
        let mut labels=self.labels;
        labels.sort_by_key(|l|l.direction.x!=0.||l.direction.y!=0.);
        for l in labels{
            let text=match l.content{LabelContent::Text(text)=>text,LabelContent::Measurement{value,prefix}=>{let Some(v)=format.format(value)else{continue;};format!("{prefix}{v}")}};
            if text.is_empty()||text.chars().count()>256{continue;}
            let len=l.direction.x.hypot(l.direction.y);
            let size=12./view.scale;
            let direction=if len>0.{Point::new(l.direction.x/len,l.direction.y/len)}else{Point::new(0.,0.)};
            let offsets=if len>0.{&[0.,16.,32.,48.][..]}else{&[0.][..]};
            for extra in offsets{
                let shift=(l.offset_dp+extra)/view.scale;
                let position=Point::new(l.anchor.x+direction.x*shift,l.anchor.y+direction.y*shift);
                if !position.x.is_finite()||!position.y.is_finite(){continue;}
                let bounds=screen_label_bounds(view,position,&text,size);
                if occupied.iter().all(|b|!overlap(*b,bounds)){
                    occupied.push(bounds);out.push(Primitive::OverlayLabel{position,text,size,color:Color(35,90,145)});break;
                }
            }
        }
    }
}
// Keep upright label collision bounds in screen space, independent of
// the camera angle. Preserve the existing unrotated coordinate arithmetic.
fn screen_label_bounds(view:Viewport,p:Point,text:&str,size:f64)->[f64;4]{
    if view.rotation==0.{label_bounds(p,text,size)}
    else{label_bounds(view.to_screen(p),text,size*view.scale)}
}
// Conservative portable estimate; the frontend still measures glyphs for paint.
fn label_bounds(p:Point,text:&str,size:f64)->[f64;4]{
    let w=(text.chars().map(|c|if c.is_ascii(){0.75}else{1.2}).sum::<f64>()+0.6)*size/2.;
    let h=size*0.85;[p.x-w,p.y-h,p.x+w,p.y+h]
}
fn overlap(a:[f64;4],b:[f64;4])->bool{a[0]<b[2]&&b[0]<a[2]&&a[1]<b[3]&&b[1]<a[3]}
/// Physical units are a closed formatting vocabulary, not tool kinds.
/// Calibration is stored in document units per millimeter, independent of display unit.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum LengthUnit{#[default] Canvas,Mm,Cm,M,In}
impl LengthUnit{
    pub fn suffix(self)->&'static str{match self{Self::Canvas=>"u",Self::Mm=>"mm",Self::Cm=>"cm",Self::M=>"m",Self::In=>"in"}}
    pub fn millimeters(self)->Option<f64>{match self{Self::Canvas=>None,Self::Mm=>Some(1.),Self::Cm=>Some(10.),Self::M=>Some(1000.),Self::In=>Some(25.4)}}
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub struct MeasurementSettings{pub unit:LengthUnit,pub units_per_mm:f64}
impl Default for MeasurementSettings{fn default()->Self{Self{unit:LengthUnit::Canvas,units_per_mm:1.}}}
impl MeasurementSettings{
    pub fn validate(self)->Result<()>{validate_scale(self.units_per_mm)}
    pub fn format(self,scale:f64,radians:bool)->MeasurementFormat{
        MeasurementFormat{radians,document_units_per_unit:self.unit.millimeters().map_or(1.,|mm|mm*scale),unit:self.unit.suffix()}
    }
}
pub fn validate_scale(scale:f64)->Result<()>{if (1e-9..=1e9).contains(&scale){Ok(())}else{Err("invalid measurement scale".into())}}
#[derive(Clone,Copy,Debug)]
pub struct MeasurementRegion{pub rect:[f64;4],pub units_per_mm:Option<f64>}
impl ToolRead<'_>{
    /// Resolve a single context for an entire presentation/gesture. Visible
    /// overlapping regions follow document paint order (topmost wins).
    pub fn measurement_region_at(&self,at:Point)->Result<Option<(u64,MeasurementRegion)>>{
        for layer in self.document.scoped_layers(self.document.layer_scope(self.active_layer)).rev().filter(|l|self.document.layer_access(l.id,false)){
            for o in self.document.objects().iter().rev().filter(|o|o.layer==layer.id){
                let Some(provider)=self.contributions.objects.get(&o.type_id)else{continue;};
                let Some(region)=provider.0.measurement_region(o.schema,&o.payload)?else{continue;};
                let Some(inv)=o.transform.inverse()else{continue;};
                let p=inv.apply(at);let [x,y,w,h]=region.rect;
                if [x,y,w,h].iter().all(|v|v.is_finite())&&w>0.&&h>0.&&p.x>=x&&p.x<=x+w&&p.y>=y&&p.y<=y+h{
                    if let Some(scale)=region.units_per_mm{validate_scale(scale)?;}return Ok(Some((o.id,region)));
                }
            }
        }
        Ok(None)
    }
    pub fn measurement_format_at(&self,at:Point,radians:bool)->Result<MeasurementFormat>{
        let settings=self.document.measurement();
        let scale=if settings.unit==LengthUnit::Canvas{settings.units_per_mm}else{self.measurement_region_at(at)?.and_then(|(_,r)|r.units_per_mm).unwrap_or(settings.units_per_mm)};
        Ok(settings.format(scale,radians))
    }
}
#[derive(Clone,Copy,Debug)]
pub struct MeasurementFormat{pub radians:bool,pub document_units_per_unit:f64,pub unit:&'static str}
impl Default for MeasurementFormat{fn default()->Self{Self{radians:false,document_units_per_unit:1.,unit:"u"}}}
impl MeasurementFormat{
    pub fn format(self,q:Quantity)->Option<String>{
        let scale=self.document_units_per_unit;
        if !scale.is_finite()||scale<=0.{return None;}
        let (n,suffix)=match q{
            Quantity::Length(v)=>(v/scale,format!(" {}",self.unit)),
            Quantity::Area(v)=>(v/(scale*scale),format!(" {}²",self.unit)),
            Quantity::Angle(v) if self.radians=>(v," rad".into()),
            Quantity::Angle(v)=>(v.to_degrees(),"°".into()),
            Quantity::Scalar(v)=>(v,String::new()),
        };
        n.is_finite().then(||format!("{n:.2}{suffix}"))
    }
}
pub fn present_details(provider:&dyn ObjectType,subject:PresentationSubject<'_>,ctx:&ToolRead<'_>,radians:bool,out:&mut Vec<Primitive>)->Result<()>{
    let mut p=Presentation::default();provider.present(subject,&mut p)?;
    let origin=p.measurement_origin.or_else(||p.labels.first().map(|l|l.anchor)).unwrap_or_else(||subject.transform.apply(Point::new(0.,0.)));
    p.emit(ctx.view,ctx.measurement_format_at(origin,radians)?,out);Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn upright_label_collision_uses_rotated_screen_axes(){
        let view=Viewport{rotation:std::f64::consts::FRAC_PI_2,..Viewport::default()};
        let f=MeasurementFormat{radians:false,document_units_per_unit:1.,unit:"u"};
        let mut p=Presentation::default();
        p.label("A long horizontal label",Point::new(0.,0.),Point::new(0.,0.),0.);
        p.label("Another horizontal label",Point::new(40.,0.),Point::new(0.,0.),0.);
        let mut out=vec![];p.emit(view,f,&mut out);
        assert_eq!(out.len(),2,"world X separation becomes screen Y separation");
        let mut p=Presentation::default();
        p.label("A long horizontal label",Point::new(0.,0.),Point::new(0.,0.),0.);
        p.label("Another horizontal label",Point::new(0.,40.),Point::new(0.,0.),0.);
        let mut out=vec![];p.emit(view,f,&mut out);
        assert_eq!(out.len(),1,"world Y separation becomes screen X overlap");
    }
    #[test]fn format_and_screen_offset_are_independent_of_zoom(){
        let f=MeasurementFormat{radians:false,document_units_per_unit:10.,unit:"cm"};
        assert_eq!(f.format(Quantity::Length(40.)).unwrap(),"4.00 cm");
        assert_eq!(f.format(Quantity::Area(100.)).unwrap(),"1.00 cm²");
        assert_eq!(f.format(Quantity::Angle(std::f64::consts::PI)).unwrap(),"180.00°");
        let mut p=Presentation::default();p.measure(Quantity::Length(40.),"",Point::new(10.,10.),Point::new(0.,1.),12.);
        let mut out=vec![];p.emit(Viewport{offset:Point::new(0.,0.),scale:2.,..Viewport::default()},f,&mut out);
        assert!(matches!(&out[0],Primitive::OverlayLabel{position,size,text,..} if *position==Point::new(10.,16.)&&*size==6.&&text=="4.00 cm"));
    }
}
