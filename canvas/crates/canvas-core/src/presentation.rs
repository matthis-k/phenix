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
pub struct Presentation{pub labels:Vec<DetailLabel>,pub guides:Vec<Primitive>}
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
            Primitive::OverlayLabel{position,text,size,..}=>Some(label_bounds(*position,text,*size)),_=>None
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
                let bounds=label_bounds(position,&text,size);
                if occupied.iter().all(|b|!overlap(*b,bounds)){
                    occupied.push(bounds);out.push(Primitive::OverlayLabel{position,text,size,color:Color(35,90,145)});break;
                }
            }
        }
    }
}
// Conservative portable estimate; the frontend still measures glyphs for paint.
fn label_bounds(p:Point,text:&str,size:f64)->[f64;4]{
    let w=(text.chars().map(|c|if c.is_ascii(){0.75}else{1.2}).sum::<f64>()+0.6)*size/2.;
    let h=size*0.85;[p.x-w,p.y-h,p.x+w,p.y+h]
}
fn overlap(a:[f64;4],b:[f64;4])->bool{a[0]<b[2]&&b[0]<a[2]&&a[1]<b[3]&&b[1]<a[3]}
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
pub fn present_details(provider:&dyn ObjectType,subject:PresentationSubject<'_>,view:Viewport,format:MeasurementFormat,out:&mut Vec<Primitive>)->Result<()>{
    let mut p=Presentation::default();provider.present(subject,&mut p)?;p.emit(view,format,out);Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn format_and_screen_offset_are_independent_of_zoom(){
        let f=MeasurementFormat{radians:false,document_units_per_unit:10.,unit:"cm"};
        assert_eq!(f.format(Quantity::Length(40.)).unwrap(),"4.00 cm");
        assert_eq!(f.format(Quantity::Area(100.)).unwrap(),"1.00 cm²");
        assert_eq!(f.format(Quantity::Angle(std::f64::consts::PI)).unwrap(),"180.00°");
        let mut p=Presentation::default();p.measure(Quantity::Length(40.),"",Point::new(10.,10.),Point::new(0.,1.),12.);
        let mut out=vec![];p.emit(Viewport{offset:Point::new(0.,0.),scale:2.},f,&mut out);
        assert!(matches!(&out[0],Primitive::OverlayLabel{position,size,text,..} if *position==Point::new(10.,16.)&&*size==6.&&text=="4.00 cm"));
    }
}
