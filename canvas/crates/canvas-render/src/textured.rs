//! Generic GPU swept-contact mesh. No window system or shader backend.
//! Each segment contributes one quad, not a list of material deposits.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Contact{
    pub start:[f32;2],pub end:[f32;2],
    /// Elliptical semiaxes and unit major-axis direction.
    pub axes:[f32;4],
    /// Recruitment, tooth loss, optical mass, edge attenuation.
    pub transfer:[f32;4],
    /// Grain size, variation, seed, standalone contact flag.
    pub grain:[f32;4],
    /// Straight RGB, optical accumulation strength in alpha.
    pub material:[f32;4],
}
impl Contact{
    pub const WIRE_STRIDE:usize=20;
    pub const CHUNK:usize=128;
    pub fn bounds(&self)->Option<[f32;4]>{
        if self.start.iter().chain(&self.end).chain(&self.axes).chain(&self.transfer).chain(&self.grain).chain(&self.material).any(|v|!v.is_finite())||
            self.axes[0]<=0.||self.axes[1]<=0.||self.grain[0]<=0.||
            (self.axes[2].hypot(self.axes[3])-1.).abs()>1e-3{return None;}
        let r=self.axes[0].max(self.axes[1]);
        let [a,b]=self.start;let [x,y]=self.end;
        let bounds=[a.min(x)-r,b.min(y)-r,a.max(x)+r,b.max(y)+r];
        bounds.iter().all(|v|v.is_finite()).then_some(bounds)
    }
    pub fn wire(self)->impl Iterator<Item=f64>{
        self.start.into_iter().chain(self.end).chain(self.axes).chain(self.transfer).chain(self.grain).chain(self.material).map(f64::from)
    }
    pub fn from_wire(values:&[f64])->Option<Self>{
        if values.len()!=Self::WIRE_STRIDE{return None;}
        let pair=|i:usize|[values[i] as f32,values[i+1] as f32];
        let quad=|i:usize|[values[i] as f32,values[i+1] as f32,values[i+2] as f32,values[i+3] as f32];
        let contact=Self{start:pair(0),end:pair(2),axes:quad(4),transfer:quad(8),grain:quad(12),material:quad(16)};
        contact.bounds()?;Some(contact)
    }
}
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Vertex{
    pub position:[f32;2],
    pub endpoints:[f32;4],
    pub axes:[f32;4],
    pub transfer:[f32;4],
    pub grain:[f32;4],
    pub material:[f32;4],
}
pub fn mesh(contacts:&[Contact])->Option<Vec<Vertex>>{
    let mut out=Vec::with_capacity(contacts.len().checked_mul(6)?);
    for c in contacts{
        let [l,t,right,bottom]=c.bounds()?;
        if c.start==c.end&&c.grain[3]==0.{continue;}
        let [a,b]=c.start;let [x,y]=c.end;
        for position in [[l,t],[right,t],[l,bottom],[l,bottom],[right,t],[right,bottom]]{
            out.push(Vertex{position,endpoints:[a,b,x,y],axes:c.axes,transfer:c.transfer,grain:c.grain,material:c.material});
        }
    }
    Some(out)
}
/// Reference integral of a unit circular contact kernel along a finite
/// segment. This is additive under splitting of a collinear segment,
/// unlike overlapping round-ended dabs.
pub fn integrated_contact(along:f64,perpendicular:f64,length:f64)->f64{
    if ![along,perpendicular,length].iter().all(|v|v.is_finite())||length<=0.||perpendicular.abs()>=1.{return 0.;}
    let radius=(1.-perpendicular*perpendicular).sqrt();
    ((along+radius).min(length)-(along-radius).max(0.)).max(0.)*0.5
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn contact_integral_is_distance_based_and_additive(){
        for x in [-0.5,0.,0.7,1.,1.5,2.5,3.]{
            for y in [0.,0.4,0.9,1.1]{
                let whole=integrated_contact(x,y,3.);
                let split=integrated_contact(x,y,1.)+integrated_contact(x-1.,y,2.);
                assert!((whole-split).abs()<1e-12);
            }
        }
        assert_eq!(integrated_contact(0.,0.,0.),0.);
    }
    #[test] fn mesh_size_does_not_depend_on_grain_density(){
        let mut c=Contact{start:[1.,2.],end:[1000.,2.],axes:[2.,1.,1.,0.],transfer:[0.5,0.5,1.,0.5],grain:[0.1,0.5,0.,0.],material:[0.,0.,0.,1.]};
        assert_eq!(mesh(&[c]).unwrap().len(),6);
        let wire:Vec<_>=c.wire().collect();
        assert_eq!(wire.len(),Contact::WIRE_STRIDE);
        assert_eq!(Contact::from_wire(&wire),Some(c));
        assert!(Contact::from_wire(&wire[..19]).is_none());
        c.grain[0]=0.001;
        assert_eq!(mesh(&[c]).unwrap().len(),6);
        c.end=c.start;
        assert!(mesh(&[c]).unwrap().is_empty());
        c.grain[3]=1.;
        assert_eq!(mesh(&[c]).unwrap().len(),6);
    }
}
