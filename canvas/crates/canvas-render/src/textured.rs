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
        let contact=Self::decode_wire(values)?;
        contact.bounds()?;Some(contact)
    }
    // Internal decoder: the mesh emitter validates each contact exactly once.
    fn decode_wire(values:&[f64])->Option<Self>{
        if values.len()!=Self::WIRE_STRIDE{return None;}
        let pair=|i:usize|[values[i] as f32,values[i+1] as f32];
        let quad=|i:usize|[values[i] as f32,values[i+1] as f32,values[i+2] as f32,values[i+3] as f32];
        Some(Self{start:pair(0),end:pair(2),axes:quad(4),transfer:quad(8),grain:quad(12),material:quad(16)})
    }
}
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Vertex{
    pub position:[f32;2],
    /// Affine contact-space coordinates and normalized segment length.
    /// Moving contacts use (along, perpendicular); taps use ellipse x/y.
    /// Interpolate the first two components, keep length constant per quad.
    pub sweep:[f32;3],
    pub transfer:[f32;4],
    pub grain:[f32;4],
    pub material:[f32;4],
}
// Single canonical topology for both indexed and expanded adapters.
const QUAD_INDICES:[u16;6]=[0,1,2,2,1,3];
fn quads(contacts:impl IntoIterator<Item=Option<Contact>>,mut emit:impl FnMut([Vertex;4]))->Option<()>{
    for c in contacts{
        let c=c?;
        c.bounds()?;
        if c.start==c.end&&c.grain[3]==0.{continue;}
        let frame=SweepFrame::new(&c);
        // Inverse-map the support of the shared analytic shader kernel.
        // Use the conservative orthogonal world box for poorly conditioned
        // transforms. No brush-specific code or topology is needed.
        let (corners,projected)=frame.tight_quad_projected().unwrap_or_else(||{
            let [a,b]=c.start;let [x,y]=c.end;
            let dx=x-a;let dy=y-b;let len=dx.hypot(dy);
            let (ux,uy)=if len>1e-6{(dx/len,dy/len)}else{(c.axes[2],c.axes[3])};
            let (vx,vy)=(-uy,ux);
            let support=|nx:f32,ny:f32|{
                (c.axes[0]*(nx*c.axes[2]+ny*c.axes[3])).hypot(c.axes[1]*(-nx*c.axes[3]+ny*c.axes[2]))
            };
            let along=support(ux,uy);let across=support(vx,vy);
            let corner=|px:f32,py:f32,s:f32,t:f32|[px+ux*along*s+vx*across*t,py+uy*along*s+vy*across*t];
            let corners=[corner(a,b,-1.,-1.),corner(x,y,1.,-1.),corner(a,b,-1.,1.),corner(x,y,1.,1.)];
            (corners,corners.map(|p|frame.project(p)))
        });
        let quad=std::array::from_fn(|i|Vertex{
            position:corners[i],sweep:projected[i],transfer:c.transfer,grain:c.grain,material:c.material
        });
        if quad.iter().any(|v|v.position.iter().chain(&v.sweep).any(|x|!x.is_finite())){return None;}
        emit(quad);
    }
    Some(())
}
pub fn mesh(contacts:&[Contact])->Option<Vec<Vertex>>{
    let mut out=Vec::with_capacity(contacts.len().checked_mul(6)?);
    quads(contacts.iter().copied().map(Some),|q|out.extend(QUAD_INDICES.map(|i|q[i as usize])))?;
    Some(out)
}
/// Bounded native GPU upload. Uses portable 16-bit indices; no backend
/// needs to know the topology or duplicate vertex attributes.
pub struct IndexedMesh{
    pub vertices:Vec<Vertex>,
    pub indices:&'static [u16],
}
const fn chunk_indices()->[u16;Contact::CHUNK*6]{
    let mut out=[0;Contact::CHUNK*6];
    let mut i=0;
    while i<out.len(){
        out[i]=(i/6*4) as u16+QUAD_INDICES[i%6];
        i+=1;
    }
    out
}
// Every chunk is a packed sequence of quads, so the index buffer is a
// prefix of one immutable table. All adapters can reuse its identity.
static CHUNK_INDICES:[u16;Contact::CHUNK*6]=chunk_indices();
pub fn indexed_chunk(contacts:&[Contact])->Option<IndexedMesh>{
    indexed_from_iter(contacts.len(),contacts.iter().copied().map(Some))
}
/// Build an indexed chunk directly from its borrowed numeric wire span.
/// No intermediate contact allocation or repeated validation is needed.
pub fn indexed_wire_chunk(values:&[f64])->Option<IndexedMesh>{
    if values.len()%Contact::WIRE_STRIDE!=0{return None;}
    indexed_from_iter(values.len()/Contact::WIRE_STRIDE,values.chunks_exact(Contact::WIRE_STRIDE).map(Contact::decode_wire))
}
fn indexed_from_iter(count:usize,contacts:impl IntoIterator<Item=Option<Contact>>)->Option<IndexedMesh>{
    if count>Contact::CHUNK{return None;}
    let mut vertices=Vec::with_capacity(count*4);
    quads(contacts,|q|vertices.extend(q))?;
    let indices=&CHUNK_INDICES[..vertices.len()/4*6];
    Some(IndexedMesh{vertices,indices})
}
/// Ordered source-over accumulation into a transparent, fixed-view target.
/// The retained target contains only a stable prefix, never the mutable
/// live suffix. Backends must invalidate on target loss, transform, DPR,
/// sample count, color format or blend/material changes. The caller provides
/// the verified common prefix against the snapshot actually accumulated.
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct AccumulationPlan{
    /// Clear the target before recording the stable range.
    pub clear:bool,
    /// Append these chunks into the persistent transparent target.
    pub accumulate:std::ops::Range<usize>,
    /// Draw these chunks on top, but do not modify the persistent target.
    pub live:std::ops::Range<usize>,
    /// Publish this checkpoint only after a successful target update.
    pub checkpoint:usize,
}
pub fn accumulation_plan(cached:Option<usize>,same_target:bool,common:usize,stable:usize,count:usize)->AccumulationPlan{
    let stable=stable.min(count);
    let retained=crate::composition::retained_prefix(cached,same_target,common,stable);
    AccumulationPlan{
        clear:retained.is_none(),
        accumulate:retained.unwrap_or(0)..stable,
        live:stable..count,
        checkpoint:stable,
    }
}

/// A prefix's native texture can be reused only if it corresponds to the
/// same material evaluation and exact target transform. This helper limits
/// initial allocation without changing the authoritative geometry path.
/// Four bytes per pixel is the minimum RGBA8 payload; backends account for
/// actual format, multisampling and driver overhead independently.
pub fn accumulation_target_bytes(width:u32,height:u32,bytes_per_pixel:usize,budget:usize)->Option<usize>{
    if width==0||height==0||bytes_per_pixel==0{return None;}
    let bytes=(width as usize).checked_mul(height as usize)?.checked_mul(bytes_per_pixel)?;
    (bytes<=budget).then_some(bytes)
}

// This is a backend-independent affine transform. Project at mesh vertices
// and let the rasterizer interpolate it, rather than evaluating elliptical
// divisions, segment length and direction for every fragment.
struct SweepFrame{
    start:[f32;2],axes:[f32;4],direction:[f32;2],length:f32,tap:bool,
}
impl SweepFrame{
    fn ellipse(axes:[f32;4],p:[f32;2])->[f32;2]{
        let [major,minor,ux,uy]=axes;
        [(p[0]*ux+p[1]*uy)/major,(-p[0]*uy+p[1]*ux)/minor]
    }
    fn new(c:&Contact)->Self{
        let d=Self::ellipse(c.axes,[c.end[0]-c.start[0],c.end[1]-c.start[1]]);
        let length=d[0].hypot(d[1]);
        let direction=if length>1e-6{[d[0]/length,d[1]/length]}else{[1.,0.]};
        Self{start:c.start,axes:c.axes,direction,length,tap:c.grain[3]>0.5}
    }
    fn unproject(&self,p:[f64;2])->[f32;2]{
        let [major,minor,ax,ay]=self.axes.map(f64::from);
        let [ux,uy]=self.direction.map(f64::from);
        let (x,y)=if self.tap{(p[0],p[1])}else{
            let norm=ux*ux+uy*uy;
            ((p[0]*ux-p[1]*uy)/norm,(p[0]*uy+p[1]*ux)/norm)
        };
        // Invert the actual basis, including the tolerated deviation
        // from unit length in externally supplied contact directions.
        let norm=ax*ax+ay*ay;
        [(f64::from(self.start[0])+(x*major*ax-y*minor*ay)/norm) as f32,
         (f64::from(self.start[1])+(x*major*ay+y*minor*ax)/norm) as f32]
    }
    #[cfg(test)]
    fn tight_quad(&self)->Option<[[f32;2];4]>{self.tight_quad_projected().map(|(q,_)|q)}
    fn tight_quad_projected(&self)->Option<([[f32;2];4],[[f32;3];4])>{
        let right=if self.tap{1.}else{f64::from(self.length)+1.};
        if !right.is_finite(){return None;}
        let target=[[-1.,-1.],[right,-1.],[-1.,1.],[right,1.]];
        // Conservative small margin in normalized space. Check the
        // actual rounded, projected vertices before accepting the quad.
        // An ill-conditioned or large-coordinate input falls back.
        let pad=0.001;
        let q=[[-1.-pad,-1.-pad],[right+pad,-1.-pad],[-1.-pad,1.+pad],[right+pad,1.+pad]].map(|p|self.unproject(p));
        let projected=q.map(|p|self.project(p));
        if projected.iter().flatten().any(|x|!x.is_finite()){return None;}
        for (i,j) in [(0,1),(1,3),(3,2),(2,0)]{
            let a=projected[i].map(f64::from);let b=projected[j].map(f64::from);
            for p in target{
                let cross=(b[0]-a[0])*(p[1]-a[1])-(b[1]-a[1])*(p[0]-a[0]);
                if !cross.is_finite()||cross<=0.{return None;}
            }
        }
        Some((q,projected))
    }
    fn project(&self,p:[f32;2])->[f32;3]{
        let [x,y]=Self::ellipse(self.axes,[p[0]-self.start[0],p[1]-self.start[1]]);
        let [ux,uy]=self.direction;
        if self.tap{[x,y,self.length]}else{[x*ux+y*uy,-x*uy+y*ux,self.length]}
    }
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
    #[test] fn accumulated_prefix_never_contains_mutable_suffix(){
        let initial=accumulation_plan(None,true,0,3,4);
        assert_eq!(initial,AccumulationPlan{clear:true,accumulate:0..3,live:3..4,checkpoint:3});
        let append=accumulation_plan(Some(initial.checkpoint),true,3,5,6);
        assert_eq!(append,AccumulationPlan{clear:false,accumulate:3..5,live:5..6,checkpoint:5});
        let unchanged=accumulation_plan(Some(5),true,6,5,6);
        assert_eq!(unchanged.accumulate,5..5);
        assert!(!unchanged.clear);
        for plan in [
            accumulation_plan(Some(5),true,4,6,7),
            accumulation_plan(Some(5),false,6,6,7),
            accumulation_plan(Some(5),true,6,4,4),
        ]{assert!(plan.clear);assert_eq!(plan.accumulate.start,0);}
        assert_eq!(accumulation_plan(Some(5),true,5,999,6).live,6..6);
        assert_eq!(accumulation_plan(Some(5),true,0,0,0).checkpoint,0);
    }
    #[test] fn accumulation_replay_preserves_order_and_avoids_prefix_draws(){
        // A CPU reference for premultiplied source-over. Different colors
        // ensure incorrect reordering or duplicate replay cannot pass.
        let over=|a:[f64;4],b:[f64;4]|std::array::from_fn(|i|b[i]+a[i]*(1.-b[3]));
        let mut contacts:Vec<[f64;4]>=(0..1024).map(|i|{
            let alpha=0.001+0.005*(i%7) as f64;
            [alpha*(i%3) as f64/2.,alpha*0.3,alpha*0.7,alpha]
        }).collect();
        let mut target=[0.;4];let mut checkpoint=None;let mut replayed=0;
        for count in (16..=1024).step_by(16){
            let stable=count-1;
            let plan=accumulation_plan(checkpoint,true,checkpoint.unwrap_or(0),stable,count);
            if plan.clear{target=[0.;4];}
            replayed+=plan.accumulate.len()+plan.live.len();
            for &p in &contacts[plan.accumulate.clone()]{target=over(target,p);}
            let actual=contacts[plan.live].iter().copied().fold(target,over);
            assert_eq!(actual,contacts[..count].iter().copied().fold([0.;4],over));
            checkpoint=Some(plan.checkpoint);
        }
        assert_eq!(replayed,1024+63);
        contacts[20]=[0.1,0.,0.,0.1];
        let plan=accumulation_plan(checkpoint,true,20,1023,1024);
        assert!(plan.clear);
        let target=contacts[plan.accumulate].iter().copied().fold([0.;4],over);
        assert_eq!(contacts[plan.live].iter().copied().fold(target,over),contacts.iter().copied().fold([0.;4],over));
    }
    #[test] fn accumulation_allocation_is_bounded(){
        assert_eq!(accumulation_target_bytes(1024,1024,4,4*1024*1024),Some(4*1024*1024));
        assert!(accumulation_target_bytes(1024,1024,8,4*1024*1024).is_none());
        assert!(accumulation_target_bytes(u32::MAX,u32::MAX,8,usize::MAX).is_none());
        assert!(accumulation_target_bytes(0,1024,4,usize::MAX).is_none());
    }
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
    #[test] fn diagonal_sweep_mesh_avoids_empty_axis_aligned_area(){
        let c=Contact{start:[0.,0.],end:[1000.,1000.],axes:[2.,1.,1.,0.],transfer:[0.5,0.5,1.,0.5],grain:[0.1,0.5,0.,0.],material:[0.,0.,0.,1.]};
        let m=mesh(&[c]).unwrap();
        let a=m[0].position;let b=m[1].position;let d=m[2].position;
        let area=((b[0]-a[0])*(d[1]-a[1])-(b[1]-a[1])*(d[0]-a[0])).abs();
        assert!(area<6000.);
        assert!(area>4000.);
    }
    #[test] fn oblique_anisotropic_contacts_reduce_fragment_footprint(){
        let c=Contact{start:[0.,0.],end:[6.,6.],axes:[20.,1.,1.,0.],transfer:[0.5,0.5,1.,0.5],grain:[0.1,0.5,0.,0.],material:[0.,0.,0.,1.]};
        let frame=SweepFrame::new(&c);
        let q=frame.tight_quad().unwrap();
        let area=|q:[[f32;2];4]|{
            let [a,b,d,_]=q;
            ((b[0]-a[0])*(d[1]-a[1])-(b[1]-a[1])*(d[0]-a[0])).abs()
        };
        let support=(200.5f32).sqrt();
        let old=(6f32.hypot(6.)+2.*support)*2.*support;
        assert!(area(q)<old*0.65);
        assert!(area(q)>=4.*20.+2.*20.*frame.length);
        let tap=Contact{end:c.start,grain:[0.1,0.5,0.,1.],..c};
        let q=SweepFrame::new(&tap).tight_quad().unwrap();
        assert!((area(q)-80.).abs()<1.);
        let almost_unit=Contact{axes:[20.,1.,0.9995,0.],..c};
        assert!(SweepFrame::new(&almost_unit).tight_quad().is_some());
        // A large origin may round away a very small contact. Do not
        // publish an unverified narrower footprint in that case.
        let far=Contact{start:[1e8,1e8],end:[1e8,1e8],axes:[0.01,0.01,1.,0.],grain:[0.1,0.5,0.,1.],..c};
        assert!(SweepFrame::new(&far).tight_quad().is_none());
    }
    #[test] fn sweep_coordinates_interpolate_and_preserve_reference_dose(){
        let c=Contact{start:[12.,-5.],end:[48.,23.],axes:[5.,2.,0.6,0.8],transfer:[0.5,0.5,1.,0.5],grain:[0.1,0.5,0.,0.],material:[0.,0.,0.,1.]};
        let frame=SweepFrame::new(&c);
        let mesh=mesh(&[c]).unwrap();
        assert_eq!(std::mem::size_of::<Vertex>(),68);
        for triangle in mesh.chunks_exact(3){
            let weights=[0.2,0.3,0.5];
            let mut position=[0.;2];let mut sweep=[0.;3];
            for (v,w) in triangle.iter().zip(weights){
                for i in 0..2{position[i]+=v.position[i]*w;}
                for i in 0..3{sweep[i]+=v.sweep[i]*w;}
            }
            let expected=frame.project(position);
            for i in 0..3{assert!((expected[i]-sweep[i]).abs()<1e-4);}
            let [x,y,len]=expected.map(f64::from);
            let reference=integrated_contact(x,y,len);
            let [x,y,len]=sweep.map(f64::from);
            assert!((reference-integrated_contact(x,y,len)).abs()<1e-4);
        }
        let endpoint=frame.project(c.end);
        assert!((endpoint[0]-endpoint[2]).abs()<1e-5);
        assert!(endpoint[1].abs()<1e-5);
        let tap=Contact{end:c.start,grain:[0.1,0.5,0.,1.],..c};
        let frame=SweepFrame::new(&tap);
        assert_eq!(frame.project(tap.start),[0.,0.,0.]);
        let p=[tap.start[0]+3.,tap.start[1]+4.];
        let [x,y,_]=frame.project(p);
        assert!((x.hypot(y)-1.).abs()<1e-5);
    }
    #[test] fn indexed_chunks_preserve_exact_triangle_order_and_bounds(){
        let c=Contact{start:[1.,2.],end:[20.,30.],axes:[2.,1.,1.,0.],transfer:[0.5,0.5,1.,0.5],grain:[0.1,0.5,0.,0.],material:[0.,0.,0.,1.]};
        let skipped=Contact{end:c.start,..c};
        let tap=Contact{grain:[0.1,0.5,0.,1.],..skipped};
        let contacts=[c,skipped,tap,c];
        let indexed=indexed_chunk(&contacts).unwrap();
        assert_eq!(indexed.vertices.len(),12);
        assert_eq!(indexed.indices.len(),18);
        assert_eq!(indexed.indices.iter().map(|&i|indexed.vertices[i as usize]).collect::<Vec<_>>(),mesh(&contacts).unwrap());
        let full=indexed_chunk(&[c;Contact::CHUNK]).unwrap();
        assert_eq!(full.vertices.len(),512);
        assert_eq!(full.indices.iter().copied().max(),Some(511));
        assert_eq!(indexed.indices.as_ptr(),full.indices.as_ptr());
        assert_eq!(indexed.indices,&full.indices[..indexed.indices.len()]);
        assert!(indexed_chunk(&[c;Contact::CHUNK+1]).is_none());
        assert!(indexed_chunk(&[Contact{axes:[0.,1.,1.,0.],..c}]).is_none());
        assert!(indexed_chunk(&[]).unwrap().indices.is_empty());
        assert_eq!(4*std::mem::size_of::<Vertex>()+6*std::mem::size_of::<u16>(),284);
    }
    #[test] fn borrowed_wire_chunks_match_decoded_chunks_and_reject_invalid_inputs(){
        let c=Contact{start:[1.,2.],end:[20.,30.],axes:[2.,1.,1.,0.],transfer:[0.5,0.5,1.,0.5],grain:[0.1,0.5,0.,0.],material:[0.,0.,0.,1.]};
        let skipped=Contact{end:c.start,..c};
        let tap=Contact{grain:[0.1,0.5,0.,1.],..skipped};
        let contacts=[c,skipped,tap,c];
        let mut wire:Vec<_>=contacts.into_iter().flat_map(Contact::wire).collect();
        let direct=indexed_wire_chunk(&wire).unwrap();
        let decoded=indexed_chunk(&contacts).unwrap();
        assert_eq!(direct.vertices,decoded.vertices);
        assert_eq!(direct.indices,decoded.indices);
        assert!(indexed_wire_chunk(&wire[..wire.len()-1]).is_none());
        assert!(indexed_wire_chunk(&wire.repeat(Contact::CHUNK)).is_none());
        assert!(indexed_wire_chunk(&[]).unwrap().vertices.is_empty());
        wire[Contact::WIRE_STRIDE*3+4]=0.;
        assert!(indexed_wire_chunk(&wire).is_none());
        wire[Contact::WIRE_STRIDE*3+4]=f64::NAN;
        assert!(indexed_wire_chunk(&wire).is_none());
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
