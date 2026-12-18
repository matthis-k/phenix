//! Generic GPU swept-contact mesh. No window system or shader backend.
//! Each segment contributes one quad, not a list of material deposits.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Contact{
    pub start:[f32;2],pub end:[f32;2],
    /// Elliptical semiaxes and unit major-axis direction.
    pub axes:[f32;4],
    /// Recruitment, tooth loss, optical mass, edge attenuation.
    pub transfer:[f32;4],
    /// Grain size, variation, seed, flags (1 = standalone contact, 2 = crisp pigment).
    pub grain:[f32;4],
    /// Straight RGB, optical accumulation strength in alpha.
    pub material:[f32;4],
}
impl Contact{
    pub const WIRE_STRIDE:usize=20;
    pub const CHUNK:usize=128;
    pub fn flags(tap:bool,crisp:bool)->f32{(u8::from(tap)+2*u8::from(crisp)) as f32}
    fn tap(&self)->bool{self.grain[3] as u8 & 1 != 0}
    fn crisp(&self)->bool{self.grain[3]>=2.}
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
    /// Grain size, variation, normalized paper-rim depth, tap flag.
    pub grain:[f32;4],
    pub material:[f32;4],
}
// Single canonical topology for both indexed and expanded adapters.
const QUAD_INDICES:[u16;6]=[0,1,2,2,1,3];
fn quads(contacts:impl IntoIterator<Item=Option<Contact>>,mut emit:impl FnMut([Vertex;4]))->Option<()>{
    for c in contacts{
        let c=c?;
        c.bounds()?;
        if c.start==c.end&&!c.tap(){continue;}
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
        // The wire retains the material seed. The analytic shader uses
        // this otherwise unused vertex channel for the derived rim depth.
        let mut grain=c.grain;grain[2]=frame.rim_depth(c.grain[0]);
        let quad=std::array::from_fn(|i|Vertex{
            position:corners[i],sweep:projected[i],transfer:c.transfer,grain,material:c.material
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
        Self{start:c.start,axes:c.axes,direction,length,tap:c.tap()}
    }
    fn rim_depth(&self,grain:f32)->f32{
        // Express a paper-scale inward erosion in normalized coordinates,
        // capped for fine strokes. Never enlarge conservative mesh bounds.
        let [major,minor,_,_]=self.axes;
        let [ux,uy]=self.direction;
        let gradient=if self.tap{1./major.min(minor)}else{(uy/major).hypot(ux/minor)};
        (1.8*grain*gradient).clamp(0.,0.20)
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
// CPU reference for the same analytic material used by the native contact
// shader. Evaluate at pixel centers in paper space; no explicit pigment
// dabs, and no allocation proportional to traveled stroke length.
// Keep the shader coefficients in sync with contact.frag.
fn fract(x:f32)->f32{x-x.floor()}
fn mix(a:f32,b:f32,t:f32)->f32{a*(1.-t)+b*t}
fn smoothstep(a:f32,b:f32,x:f32)->f32{
    let t=((x-a)/(b-a)).clamp(0.,1.);t*t*(3.-2.*t)
}
fn paper_hash(p:[f32;2])->f32{
    let mut q=[fract(p[0]*0.1031),fract(p[1]*0.1031),fract(p[0]*0.1031)];
    let d=q[0]*(q[1]+33.33)+q[1]*(q[2]+33.33)+q[2]*(q[0]+33.33);
    for v in &mut q{*v+=d;}
    fract((q[0]+q[1])*q[2])
}
fn paper_noise(p:[f32;2])->f32{
    let i=p.map(f32::floor);
    let t=p.map(|v|{let v=fract(v);v*v*(3.-2.*v)});
    mix(mix(paper_hash(i),paper_hash([i[0]+1.,i[1]]),t[0]),
        mix(paper_hash([i[0],i[1]+1.]),paper_hash([i[0]+1.,i[1]+1.]),t[0]),t[1])
}
// Match contact.frag: only resolved paper valleys erode the rim.
// This factor is independent of stroke length and segment endpoints.
fn paper_rim_transfer(edge:f32,broad:f32,broad_lod:f32,roughness:f32)->f32{
    1.-roughness.clamp(0.,1.)*(1.-broad_lod)*
        (1.-smoothstep(0.2,0.8,broad))*smoothstep(0.72,0.96,edge)
}
// A valley removes a small, paper-sized portion of the contact support.
// Use the same field for all pieces of a stroke so subdivision remains
// additive, and fade unresolved features continuously with the LOD.
fn paper_rim_offset(edge:f32,tooth:f32,lod:f32,roughness:f32,depth:f32)->f32{
    depth*roughness.clamp(0.,1.)*(1.-lod)*
        (1.-smoothstep(0.18,0.82,tooth))*smoothstep(0.72,0.91,edge)
}
// Candidate only: retain tooth peaks above a threshold that increases
// toward the boundary. Narrow soft comparison avoids a binary aliasing
// transition; unresolved grain fades back to the existing smooth support.
fn paper_rim_threshold(edge:f32,tooth:f32,lod:f32,roughness:f32,depth:f32)->f32{
    if depth<=0.||roughness<=0.||edge<=1.-depth{return 1.;}
    let band=smoothstep(1.-depth,1.,edge);
    let cutoff=band*(0.5+0.5*roughness.clamp(0.,1.));
    let accepted=smoothstep(cutoff-0.045,cutoff+0.045,tooth);
    mix(1.,accepted,(1.-lod)*smoothstep(0.,0.08,cutoff))
}
// Preserve the support while moving the shoulder closer to the outline.
fn contact_shoulder(edge:f32)->f32{
    let t=((edge-0.8)*5.).max(0.);
    edge-0.12*t*(1.-t)
}
fn contact_dose(along:f32,edge:f32,length:f32,tap:bool)->f32{
    let radius=(1.-edge*edge).max(0.).sqrt();
    if tap{smoothstep(0.,0.25,(1.-edge*edge).max(0.))}
    else if length>0.000001{0.5*((along+radius).min(length)-(along-radius).max(0.)).max(0.)/radius.max(0.5)}
    else{0.}
}
struct CpuContact<'a>{contact:&'a Contact,frame:SweepFrame,rim_depth:f32}
impl<'a> CpuContact<'a>{
    fn new(contact:&'a Contact)->Option<Self>{
        contact.bounds()?;
        let frame=SweepFrame::new(contact);
        if !frame.length.is_finite(){return None;}
        let rim_depth=frame.rim_depth(contact.grain[0]);
        Some(Self{contact,frame,rim_depth})
    }
    // fwidth of paper coordinates divided by grain size. For an
    // axis-aligned grid this is max(pixel_width,pixel_height)/grain.
    fn sample(&self,paper:[f32;2],footprint:f32)->[f32;4]{
        self.sample_rim::<true,false>(paper,footprint)
    }
    // Constant specialization: production always selects erosion alone.
    // Other combinations are only instantiated by the offline experiment.
    fn sample_rim<const ERODE:bool,const THRESHOLD:bool>(&self,paper:[f32;2],footprint:f32)->[f32;4]{
        let c=self.contact;
        let [along,across,length]=self.frame.project(paper);
        let edge=if self.frame.tap{along.hypot(across)}else{across.abs()};
        let crisp=c.crisp();
        let shoulder=if crisp{contact_shoulder(edge)}else{edge};
        let mut dose=contact_dose(along,shoulder,length,self.frame.tap);
        if dose<=0.{return [0.;4];}
        let grain=c.grain[0].max(0.0001);
        let cell=paper.map(|p|p/grain);
        let lod=smoothstep(0.35,1.5,footprint);
        let broad_lod=smoothstep(0.35,1.5,footprint*0.18);
        let mean=(c.transfer[0]*(1.-0.5*c.transfer[1])).clamp(0.,1.);
        let mut pigment=mean*(1.-0.5*c.grain[1]);
        let mut rim_tooth=0.5;
        if lod<0.999{
            let tooth=paper_noise([cell[0]*0.73+13.7,cell[1]*0.73+29.1]);
            let fine=paper_noise([cell[0]*1.67+71.,cell[1]*1.67+19.]);
            let relief=(if crisp{tooth*0.84+fine*0.16}else{tooth*0.72+fine*0.28}).clamp(0.,1.);
            rim_tooth=relief;
            let threshold=1.-mean;
            let spread=if crisp{0.105}else{0.16}+0.12*lod;
            let recruited=smoothstep(threshold-spread,threshold+spread,relief);
            let rough=1.-c.grain[1]*(1.-relief);
            let squared=mean*mean;
            let floor_dose=0.025+0.35*squared*squared;
            pigment=mix(mix(floor_dose,1.,recruited)*rough,pigment,lod);
        }
        let mut broad=0.5;
        if broad_lod<0.999{
            broad=paper_noise([cell[0]*0.18+43.1,cell[1]*0.18+83.7]);
            pigment*=1.+0.65*c.grain[1]*(2.*broad-1.)*(1.-broad_lod);
        }
        // Recompute the finite integral only near the rim. Use the same
        // effective cross-section for each segment, not random stamps.
        let tooth=mix(broad,rim_tooth,0.65*(1.-lod));
        if ERODE{
            let depth=self.rim_depth*if crisp{0.75}else{1.};
            let offset=paper_rim_offset(edge,tooth,broad_lod,c.grain[1],depth);
            if offset>0.{dose=contact_dose(along,shoulder+offset,length,self.frame.tap);}
        }
        // Experimental threshold is evaluated against the ORIGINAL
        // cross-section, not per-segment longitudinal end caps. Thus
        // subdividing a straight sweep cannot invent new paper boundaries.
        // Taps use radial distance. Keep all center deposition unchanged.
        if THRESHOLD{
            dose*=paper_rim_threshold(edge,tooth,broad_lod,c.grain[1],self.rim_depth);
        }
        if dose<=0.{return [0.;4];}
        // Match the native shader's post-band valley transfer floor.
        pigment=pigment.max(mean*(0.25+0.65*mean));
        let rim=smoothstep(if crisp{0.94}else{0.85},1.,edge);
        let rim_roughness=c.grain[1]*if crisp{0.7}else{1.};
        let mass=(c.transfer[2]*(1.-c.transfer[3]*rim).max(0.)*pigment*
            paper_rim_transfer(edge,broad,broad_lod,rim_roughness))*if crisp{1.16}else{1.};
        let alpha=1.-(-dose*mass*c.material[3]).exp();
        [c.material[0]*alpha,c.material[1]*alpha,c.material[2]*alpha,alpha]
    }
}
/// Reference pixel evaluation of the analytic contact, with premultiplied
/// RGBA at full item opacity. `paper_fwidth` is the maximum component of
/// fwidth(paper) in document units, not a document zoom factor.
/// Float arithmetic and derivatives may differ slightly on native GPUs.
pub fn contact_pixel(contact:&Contact,paper:[f32;2],paper_fwidth:f32)->Option<[f32;4]>{
    if !paper.iter().all(|v|v.is_finite())||!paper_fwidth.is_finite()||paper_fwidth<=0.{return None;}
    Some(CpuContact::new(contact)?.sample(paper,paper_fwidth/contact.grain[0].max(0.0001)))
}
/// Paint an ordered suffix into a caller-owned, axis-aligned paper tile.
/// Origin denotes the top-left pixel corner; pixel size is positive.
pub fn paint_contact_tile(contacts:&[Contact],origin:[f64;2],pixel_size:[f64;2],
    width:usize,height:usize,pixels:&mut [[f32;4]])->Result<(),&'static str>{
    if !pixel_size.iter().all(|v|v.is_finite()&&*v>0.){return Err("invalid contact pixel size");}
    paint_contact_affine(contacts,crate::plan::Affine{
        xx:pixel_size[0],xy:0.,yx:0.,yy:pixel_size[1],tx:origin[0],ty:origin[1]
    },width,height,pixels)
}
/// The affine maps physical pixel coordinates to local paper coordinates.
/// Existing premultiplied pixels are retained for ordered source-over.
/// No intermediate allocations proportional to stroke length or tile area.
/// Rotations, reflection, nonuniform scaling and skew use the same material.
pub fn paint_contact_affine(contacts:&[Contact],paper_from_pixel:crate::plan::Affine,
    width:usize,height:usize,pixels:&mut [[f32;4]])->Result<(),&'static str>{
    paint_contact_affine_rim::<true,false>(contacts,paper_from_pixel,width,height,pixels)
}
fn paint_contact_affine_rim<const ERODE:bool,const THRESHOLD:bool>(contacts:&[Contact],paper_from_pixel:crate::plan::Affine,
    width:usize,height:usize,pixels:&mut [[f32;4]])->Result<(),&'static str>{
    if width.checked_mul(height)!=Some(pixels.len()){return Err("invalid contact tile length");}
    let pixel_from_paper=paper_from_pixel.inverse().ok_or("invalid contact tile transform")?;
    let t=paper_from_pixel;
    // fwidth is the sum of absolute derivatives per paper component,
    // then max across components, exactly as in the fragment shader.
    let fwidth=(t.xx.abs()+t.yx.abs()).max(t.xy.abs()+t.yy.abs()) as f32;
    if !fwidth.is_finite()||fwidth<=0.{return Err("invalid contact tile footprint");}
    for (x,y) in [(0.,0.),(width as f64,0.),(0.,height as f64),(width as f64,height as f64)]{
        let (px,py)=t.point(x,y);
        if !(px as f32).is_finite()||!(py as f32).is_finite(){return Err("invalid contact tile extent");}
    }
    if contacts.iter().any(|c|CpuContact::new(c).is_none()){return Err("invalid analytic contact");}
    if width==0||height==0{return Ok(());}
    for contact in contacts{
        let evaluator=CpuContact::new(contact).expect("prevalidated contact");
        let [major,minor,ux,uy]=contact.axes.map(f64::from);
        let radius=major.max(minor)/ux.hypot(uy);
        let a=contact.start.map(f64::from);
        let b=if evaluator.frame.tap{a}else{contact.end.map(f64::from)};
        // Conservative local support with f32 rounding margin; map all
        // four corners to device pixels using the core affine geometry.
        let pad=a.iter().chain(&b).map(|v|v.abs()).fold(radius,f64::max)*8.*f64::from(f32::EPSILON);
        let r=radius+pad;
        let bounds=pixel_from_paper.bounds(crate::damage::Rect{
            left:a[0].min(b[0])-r,top:a[1].min(b[1])-r,
            right:a[0].max(b[0])+r,bottom:a[1].max(b[1])+r
        });
        let range=|lo:f64,hi:f64,limit:usize|{
            // If inversion overflows for remote geometry, conservatively
            // visit the bounded tile instead of dropping possible pixels.
            if !lo.is_finite()||!hi.is_finite(){return 0..limit;}
            lo.floor().clamp(0.,limit as f64) as usize..hi.ceil().clamp(0.,limit as f64) as usize
        };
        let xs=range(bounds.left,bounds.right,width);
        let ys=range(bounds.top,bounds.bottom,height);
        let footprint=fwidth/contact.grain[0].max(0.0001);
        for y in ys{for x in xs.clone(){
            let (px,py)=t.point(x as f64+0.5,y as f64+0.5);
            let source=evaluator.sample_rim::<ERODE,THRESHOLD>([px as f32,py as f32],footprint);
            let dest=&mut pixels[y*width+x];
            for i in 0..4{dest[i]=source[i]+dest[i]*(1.-source[3]);}
        }}
    }
    Ok(())
}

#[cfg(test)]
mod cpu_contact_tests{
    use super::*;
    fn contact()->Contact{
        Contact{start:[2.,4.],end:[14.,4.],axes:[2.,1.5,1.,0.],
            transfer:[0.9,0.2,3.,0.7],grain:[0.4,0.6,0.,0.],material:[0.1,0.3,0.5,0.8]}
    }
    #[test]fn crisp_contact_extends_pigment_toward_edge_without_removing_paper_tooth(){
        let mut ordinary=contact();
        ordinary.start=[0.,0.];ordinary.end=[120.,0.];ordinary.axes=[5.,5.,1.,0.];
        let mut crisp=ordinary;crisp.grain[3]=Contact::flags(false,true);
        assert!(Contact::from_wire(&crisp.wire().collect::<Vec<_>>()).is_some_and(|c|c.crisp()&&!c.tap()));
        let density=|contact:&Contact,y| (12..220).map(|i|
            contact_pixel(contact,[i as f32*0.5,y],0.06).unwrap()[3]).collect::<Vec<_>>();
        let stats=|values:&[f32]| {
            let mean=values.iter().sum::<f32>()/values.len() as f32;
            let range=values.iter().copied().fold(f32::NEG_INFINITY,f32::max)-
                values.iter().copied().fold(f32::INFINITY,f32::min);
            (mean,range)
        };
        let norm=|c:&Contact,y|stats(&density(c,y)).0/stats(&density(c,0.)).0;
        assert!(norm(&crisp,4.7)>norm(&ordinary,4.7)+0.05);
        assert!(stats(&density(&crisp,4.7)).1>0.04);
        assert!(stats(&density(&crisp,0.)).1>0.05);
        assert!(density(&crisp,5.).into_iter().all(|v|v==0.));
        let mut tap=crisp;tap.end=tap.start;tap.grain[3]=Contact::flags(true,true);
        assert!(contact_pixel(&tap,[0.,0.],0.06).unwrap()[3]>0.);
        Some(tap).filter(|c|c.crisp()&&c.tap()).expect("crisp tap flags");
    }
    #[test]fn paper_tooth_erodes_only_resolved_contact_rims(){
        for tooth in [0.,0.5,1.]{
            assert_eq!(paper_rim_transfer(0.72,tooth,0.,0.6),1.);
            assert_eq!(paper_rim_transfer(0.96,tooth,1.,0.6),1.);
            assert_eq!(paper_rim_transfer(0.96,tooth,0.,0.),1.);
        }
        let valley=paper_rim_transfer(0.96,0.1,0.,0.6);
        let peak=paper_rim_transfer(0.96,0.9,0.,0.6);
        assert!(valley>0.&&valley<0.5&&peak==1.);
        assert!(paper_rim_transfer(0.96,0.1,0.5,0.6)>valley);
    }
    #[test]fn paper_contour_erosion_is_local_and_resolves_with_grain(){
        let c=contact();let f=SweepFrame::new(&c);
        let depth=f.rim_depth(c.grain[0]);
        assert!(depth>0.&&depth<=0.20);
        assert_eq!(paper_rim_offset(0.6,0.,0.,1.,depth),0.);
        assert_eq!(paper_rim_offset(0.99,0.,1.,1.,depth),0.);
        assert_eq!(paper_rim_offset(0.99,1.,0.,1.,depth),0.);
        let offset=paper_rim_offset(0.99,0.,0.,1.,depth);
        assert!(offset>0.);
        assert_eq!(contact_dose(2.,0.99+offset,8.,false),0.);
        assert!(contact_dose(2.,0.99,8.,false)>0.);
        let wide=Contact{axes:[20.,15.,1.,0.],..c};
        assert!(SweepFrame::new(&wide).rim_depth(c.grain[0])<depth);
        // Same derived material data in the CPU evaluator and native mesh.
        assert_eq!(mesh(&[c]).unwrap()[0].grain[2],depth);
    }
    #[test]fn graphite_tap_rim_candidates_preserve_center_and_finite_support(){
        let c=contact();
        let tap=Contact{end:c.start,grain:[c.grain[0],c.grain[1],c.grain[2],1.],..c};
        let evaluator=CpuContact::new(&tap).unwrap();
        assert!(evaluator.frame.tap);
        assert_eq!(mesh(&[tap]).unwrap().len(),6);
        for footprint in [0.05,0.4,2.,10.]{
            let center=evaluator.sample_rim::<false,false>(tap.start,footprint);
            assert!(center[3]>0.);
            assert_eq!(center,evaluator.sample_rim::<true,true>(tap.start,footprint));
            for x in [0.,0.5,1.,1.5,1.9,2.,2.1,3.]{
                let p=[tap.start[0]+x,tap.start[1]];
                let baseline=evaluator.sample_rim::<false,false>(p,footprint);
                let eroded=evaluator.sample_rim::<true,false>(p,footprint);
                let threshold=evaluator.sample_rim::<false,true>(p,footprint);
                let combined=evaluator.sample_rim::<true,true>(p,footprint);
                assert!(eroded[3]<=baseline[3]+1e-6&&threshold[3]<=baseline[3]+1e-6);
                assert!(combined[3]<=eroded[3]+1e-6);
                if x>=2.{assert_eq!(baseline,[0.;4]);assert_eq!(combined,[0.;4]);}
            }
        }
        let empty=Contact{grain:c.grain,..tap};
        assert_eq!(contact_pixel(&empty,tap.start,0.1),Some([0.;4]));
        assert!(mesh(&[empty]).unwrap().is_empty());
    }
    #[test]fn candidate_threshold_is_local_and_preserves_sweep_subdivision(){
        let c=contact();
        assert_eq!(paper_rim_threshold(0.7,0.,0.,1.,0.2),1.);
        assert_eq!(paper_rim_threshold(0.99,0.,1.,1.,0.2),1.);
        assert!(paper_rim_threshold(0.99,0.2,0.,1.,0.2)<paper_rim_threshold(0.99,1.,0.,1.,0.2));
        let a=Contact{end:[8.,4.],..c};let b=Contact{start:[8.,4.],..c};
        let full=CpuContact::new(&c).unwrap();
        let first=CpuContact::new(&a).unwrap();
        let second=CpuContact::new(&b).unwrap();
        for fwidth in [0.05,0.4,2.,10.]{
            for y in [2.4,2.65,3.,4.,5.35,5.48,5.6]{
                for x in [0.,2.,6.,8.,9.,14.,16.]{
                    let p=[x,y];let lod=fwidth/c.grain[0];
                    let baseline=full.sample_rim::<false,false>(p,lod);
                    let threshold=full.sample_rim::<false,true>(p,lod);
                    let combined=full.sample_rim::<true,true>(p,lod);
                    assert!(threshold[3]<=baseline[3]+1e-6);
                    assert!(combined[3]<=full.sample(p,lod)[3]+1e-6);
                    if y==4.{assert_eq!(baseline,threshold);assert_eq!(baseline,combined);}
                    let x1=first.sample_rim::<true,true>(p,lod);
                    let x2=second.sample_rim::<true,true>(p,lod);
                    for i in 0..4{assert!((combined[i]-(x2[i]+x1[i]*(1.-x2[3]))).abs()<2e-5);}
                }
            }
        }
    }

    // Opt-in comparison artifact; uses the exact production affine tile
    // evaluator, source-over and paper field, not a second renderer.
    // Representative graphite contact coefficients, not calibrated pencil
    // grades or recorded tablet input. No alternative production brush mode.
    #[test]
    #[ignore="explicit experimental rendering artifact"]
    fn graphite_rim_experiment(){
        use std::{fs,io::{BufWriter,Write},time::Instant};
        let dir=std::env::var_os("PHENIX_GRAPHITE_EXPERIMENT_DIR").expect("set artifact directory");
        let dir=std::path::PathBuf::from(dir);
        fs::create_dir_all(&dir).unwrap();
        let mut metrics=BufWriter::new(fs::File::create(dir.join("metrics.tsv")).unwrap());
        writeln!(metrics,"variant\tzoom\twidth\tpasses\tms\tmean_alpha\tcovered_fraction\tfixture").unwrap();
        fn render<const E:bool,const T:bool>(dir:&std::path::Path,metrics:&mut impl Write,name:&str,zoom:f64){
            let width=(240.*zoom) as usize;
            let height=(360.*zoom) as usize;
            let mut image=vec![[0.;4];width*height];
            for (row,(diameter,fixture)) in [(5.,"straight"),(16.,"straight"),(32.,"straight"),(16.,"taps"),(16.,"curved-pressure")].into_iter().enumerate(){
                for (col,passes) in [1,8].into_iter().enumerate(){
                    // Both columns use identical paper coordinates so
                    // differences reflect buildup, not another noise sample.
                    let t=crate::plan::Affine{xx:1./zoom,xy:0.,yx:0.,yy:1./zoom,tx:-120.*col as f64,ty:0.};
                    let x=8.;let y=36.+72.*row as f32;
                    let c=Contact{start:[x+12.,y+9.],end:[x+92.,y-9.],
                        axes:[diameter*0.65,diameter*0.5,0.8,0.6],
                        transfer:[0.78,0.325,2.2,0.25],
                        grain:[0.32,0.55,0.,0.],material:[90./255.,90./255.,90./255.,1.]};
                    // Analytic contacts, not synthetic screen drawings:
                    // a radial tap and a curved chain with increasing
                    // transfer and footprint share the same engine as the
                    // straight reference. All variants use identical data.
                    let contacts:Vec<Contact>=match fixture{
                        "taps"=>[0.35_f32,0.65,0.95].into_iter().enumerate().map(|(i,pressure)|{
                            let p=[24.+32.*i as f32,y];
                            Contact{start:p,end:p,axes:[diameter*(0.4+0.25*pressure),diameter*(0.3+0.2*pressure),0.8,0.6],
                                transfer:[pressure,c.transfer[1],c.transfer[2],c.transfer[3]],
                                grain:[c.grain[0],c.grain[1],c.grain[2],1.],..c}
                        }).collect(),
                        "curved-pressure"=>{
                            let point=|u:f32|[20.+80.*u,y+16.*(u*std::f32::consts::TAU).sin()];
                            (0..24).map(|i|{
                                let u=i as f32/24.;let v=(i+1) as f32/24.;
                                let pressure=0.25+0.7*(u+v)*0.5;
                                Contact{start:point(u),end:point(v),
                                    axes:[diameter*(0.4+0.25*pressure),diameter*(0.3+0.2*pressure),0.8,0.6],
                                    transfer:[pressure,c.transfer[1],c.transfer[2],c.transfer[3]],..c}
                            }).collect()
                        }
                        _=>vec![c],
                    };
                    let mut pixels=vec![[0.;4];width*height];
                    let timer=Instant::now();
                    for _ in 0..passes{paint_contact_affine_rim::<E,T>(&contacts,t,width,height,&mut pixels).unwrap();}
                    let elapsed=timer.elapsed().as_secs_f64()*1000.;
                    let mut total=0.;let mut covered=0usize;let mut samples=0usize;
                    let bounds=contacts.iter().map(|c|c.bounds().unwrap()).reduce(|a,b|[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]).unwrap();
                    for py in 0..height{for px in 0..width{
                        let i=py*width+px;let source=pixels[i];
                        if source[3]>0.{image[i]=source;}
                        let wx=(px as f64+0.5)/zoom+t.tx;let wy=(py as f64+0.5)/zoom;
                        if wx>=bounds[0] as f64&&wx<=bounds[2] as f64&&wy>=bounds[1] as f64&&wy<=bounds[3] as f64{
                            total+=source[3] as f64;covered+=usize::from(source[3]>=0.1);samples+=1;
                        }
                    }}
                    assert!(samples>0&&covered>0&&total>0.,"blank {name}/{fixture}/{zoom}x/{passes} passes");
                    writeln!(metrics,"{name}\t{zoom}\t{diameter}\t{passes}\t{elapsed:.3}\t{:.6}\t{:.6}\t{fixture}",total/samples as f64,covered as f64/samples as f64).unwrap();
                }
            }
            let mut file=BufWriter::new(fs::File::create(dir.join(format!("{name}-{zoom}x.ppm"))).unwrap());
            write!(file,"P6\n{width} {height}\n255\n").unwrap();
            for p in image{
                let rgb=[250.,249.,244.];
                let color=std::array::from_fn::<u8,3,_>(|i|(p[i]*255.+rgb[i]*(1.-p[3])).round().clamp(0.,255.) as u8);
                file.write_all(&color).unwrap();
            }
        }
        for zoom in [0.5,1.,4.]{
            render::<false,false>(&dir,&mut metrics,"baseline",zoom);
            render::<true,false>(&dir,&mut metrics,"erosion",zoom);
            render::<false,true>(&dir,&mut metrics,"threshold",zoom);
            render::<true,true>(&dir,&mut metrics,"combined",zoom);
        }
    }

    #[test]fn finite_sweep_is_additive_and_repeated_passes_fill(){
        let c=contact();
        let a=Contact{end:[8.,4.],..c};let b=Contact{start:[8.,4.],..c};
        for fwidth in [0.05,0.4,2.,10.]{
            for y in [2.,2.65,3.,4.,4.9,5.35,6.]{
                for x in [0.,2.,6.,8.,9.,14.,16.]{
                    let p=[x,y];
                    let whole=contact_pixel(&c,p,fwidth).unwrap();
                    let first=contact_pixel(&a,p,fwidth).unwrap();
                    let second=contact_pixel(&b,p,fwidth).unwrap();
                    for i in 0..4{
                        assert!((whole[i]-(second[i]+first[i]*(1.-second[3]))).abs()<2e-6);
                    }
                }
            }
        }
        let one=contact_pixel(&c,[8.,4.],0.4).unwrap()[3];
        assert!(one>0.&&one<1.);
        assert!(one+one*(1.-one)>one);
        assert_eq!(contact_pixel(&c,[8.,10.],0.4),Some([0.;4]));
        let tap=Contact{end:c.start,grain:[0.4,0.6,0.,1.],..c};
        assert!(contact_pixel(&tap,c.start,0.4).unwrap()[3]>0.);
    }
    #[test]fn wide_loaded_graphite_fills_valleys_at_each_resolution(){
        // Wide, high-recruitment contact, like a shaded region rather than
        // the earlier narrow centerline fixture. Measure all central
        // samples, including the lowest-transfer sites, not just mean.
        let base=Contact{start:[-160.,0.],end:[160.,0.],axes:[48.,48.,1.,0.],
            transfer:[0.92,0.15,6.5,0.25],grain:[0.32,0.55,0.,0.],material:[0.35,0.35,0.35,1.]};
        for fwidth in [0.025,0.10,0.32,1.,4.]{
            let mut min_one=1_f32;let mut max_one=0_f32;
            let mut min_five=1_f32;let mut max_five=0_f32;
            for y in -12..=12{for x in -60..=60{
                let p=[x as f32*0.137,y as f32*0.193];
                let a=contact_pixel(&base,p,fwidth).unwrap()[3];
                let five=1.-(1.-a).powi(5);
                min_one=min_one.min(a);max_one=max_one.max(a);
                min_five=min_five.min(five);max_five=max_five.max(five);
            }}
            assert!(min_five>=0.999,"unfilled valley at {fwidth}: {min_five}");
            assert!(max_five-min_five<=max_one-min_one+1e-6);
            let light=Contact{transfer:[0.4,0.65,0.4,0.25],..base};
            let a=contact_pixel(&light,[0.,0.],fwidth).unwrap()[3];
            assert!(a>0.&&a<0.4);
        }
    }
    #[test]fn tiled_replay_append_and_full_pixel_reference_agree(){
        let c=contact();let d=Contact{material:[0.8,0.2,0.1,0.6],..c};
        let mut full=vec![[0.;4];16*8];
        paint_contact_tile(&[c,d],[0.,0.],[1.,1.],16,8,&mut full).unwrap();
        let mut incremental=vec![[0.;4];16*8];
        for item in [c,d]{paint_contact_tile(&[item],[0.,0.],[1.,1.],16,8,&mut incremental).unwrap();}
        assert_eq!(full,incremental);
        let mut right=vec![[0.;4];8*8];
        paint_contact_tile(&[c,d],[8.,0.],[1.,1.],8,8,&mut right).unwrap();
        for y in 0..8{assert_eq!(right[y*8..(y+1)*8],full[y*16+8..(y+1)*16]);}
        for y in 0..8{for x in 0..16{
            let p=[x as f32+0.5,y as f32+0.5];
            let a=contact_pixel(&c,p,1.).unwrap();let b=contact_pixel(&d,p,1.).unwrap();
            let expected: [f32;4]=std::array::from_fn(|i|b[i]+a[i]*(1.-b[3]));
            assert_eq!(full[y*16+x],expected);
        }}
        let mut reverse=vec![[0.;4];16*8];
        paint_contact_tile(&[d,c],[0.,0.],[1.,1.],16,8,&mut reverse).unwrap();
        assert_ne!(reverse,full);
    }
    #[test]fn affine_tiles_match_unclipped_pixel_reference(){
        use crate::plan::Affine;
        let c=contact();
        let contacts=[c,Contact{end:c.start,grain:[0.4,0.6,0.,1.],..c}];
        for t in [
            Affine{xx:0.,xy:0.5,yx:-0.5,yy:0.,tx:16.,ty:0.},
            Affine{xx:-0.5,xy:0.1,yx:0.2,yy:0.8,tx:14.,ty:-2.},
            Affine{xx:0.3,xy:0.2,yx:0.4,yy:0.9,tx:0.,ty:-3.},
        ]{
            let mut pixels=vec![[0.;4];32*32];
            paint_contact_affine(&contacts,t,32,32,&mut pixels).unwrap();
            let footprint=(t.xx.abs()+t.yx.abs()).max(t.xy.abs()+t.yy.abs()) as f32;
            assert!(pixels.iter().any(|p|p[3]>0.));
            for y in 0..32{for x in 0..32{
                let (px,py)=t.point(x as f64+0.5,y as f64+0.5);
                let mut expected=[0.;4];
                for c in contacts{
                    let p=contact_pixel(&c,[px as f32,py as f32],footprint).unwrap();
                    for i in 0..4{expected[i]=p[i]+expected[i]*(1.-p[3]);}
                }
                assert_eq!(pixels[y*32+x],expected);
            }}
            let before=pixels.clone();
            assert!(paint_contact_affine(&contacts,Affine{xx:0.,xy:0.,..t},32,32,&mut pixels).is_err());
            assert_eq!(pixels,before);
        }
    }
    #[test]fn long_overlap_does_not_expand_dabs_or_discard_data(){
        let c=contact();let strokes=vec![c;20_001];
        let mut pixels=[[0.;4];4];
        paint_contact_tile(&strokes,[7.,3.],[1.,1.],2,2,&mut pixels).unwrap();
        assert!(pixels.iter().all(|p|p[3]>0.99&&p.iter().all(|v|v.is_finite())));
        let before=pixels;
        let invalid=Contact{axes:[0.,1.,1.,0.],..c};
        assert!(paint_contact_tile(&[c,invalid],[7.,3.],[1.,1.],2,2,&mut pixels).is_err());
        assert_eq!(pixels,before);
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
