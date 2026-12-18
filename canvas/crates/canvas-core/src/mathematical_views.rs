//! Open mathematical views and typed, leased intersection strategies.
use crate::{Curve,Point,Transform,Object,LineEquation,ConicEquation,ImplicitEquation};
use std::{any::{Any,TypeId},collections::BTreeMap,marker::PhantomData,sync::Arc};
use kurbo::Vec2;

/// Immutable mathematical views of one exact geometry placement. Types
/// are mathematical capabilities, not semantic shape IDs. Plugins can
/// contribute new types without changing this catalog.
#[derive(Default)]
pub struct RepresentationSet{
    views:BTreeMap<TypeId,(Box<dyn Any+Send+Sync>,usize)>,
    components:Vec<RepresentationSet>,
}
impl RepresentationSet{
    pub fn insert<T:Any+Send+Sync>(&mut self,value:T){self.insert_with_heap_cost(value,0);}
    /// Include owned heap storage in the cache cost, beyond the inline value.
    pub fn insert_with_heap_cost<T:Any+Send+Sync>(&mut self,value:T,heap_bytes:usize){
        self.views.insert(TypeId::of::<T>(),(Box::new(value),std::mem::size_of::<T>().saturating_add(heap_bytes).saturating_add(64)));
    }
    pub fn get<T:Any+Send+Sync>(&self)->Option<&T>{self.views.get(&TypeId::of::<T>())?.0.downcast_ref()}
    fn bytes(&self)->usize{
        self.views.values().map(|(_,n)|*n).fold(0usize,usize::saturating_add)
            .saturating_add(self.components.capacity().saturating_mul(std::mem::size_of::<Self>()))
            .saturating_add(self.components.iter().map(Self::bytes).fold(0usize,usize::saturating_add))
    }
    /// Derive alternate exact views in breadth-first order. Provider-native
    /// views win; among equal-length conversion routes the resolved registry
    /// order wins. Failed conversions never reserve a destination.
    fn derive(&mut self,conversions:&[phenix_plugin::ContributionHandle<ConversionContribution>]){
        let mut remaining=64usize;
        for _ in 0..8{
            let mut next=BTreeMap::new();
            for conversion in conversions{
                let target=conversion.converter.target();
                if self.views.contains_key(&target)||next.contains_key(&target){continue;}
                if let Some(value)=conversion.converter.convert(self){
                    next.insert(target,value);
                    remaining-=1;
                    if remaining==0{break;}
                }
            }
            if next.is_empty(){break;}
            self.views.extend(next);
            if remaining==0{break;}
        }
    }
    /// Build views for the same immutable curve tree. Do not retain
    /// references to provider-owned curves in the cache.
    pub(crate) fn build(curve:&dyn Curve,transform:Transform,conversions:&[phenix_plugin::ContributionHandle<ConversionContribution>])->Self{
        fn visit(curve:&dyn Curve,t:Transform,depth:usize,budget:&mut usize,conversions:&[phenix_plugin::ContributionHandle<ConversionContribution>])->RepresentationSet{
            let mut out=RepresentationSet::default();
            if *budget==0{return out;}
            *budget-=1;curve.mathematical_views(t,&mut out);out.derive(conversions);
            if depth<16{
                let children=curve.components();
                if children.len()<=*budget{
                    for child in children{out.components.push(visit(child.curve,t,depth+1,budget,conversions));}
                }
            }
            out
        }
        visit(curve,transform,0,&mut 256,conversions)
    }
}

/// A mathematical child of a curve with an increasing affine map from
/// its native domain into the parent parameter interval. The decomposition
/// is calculation-only; document feature identities are unchanged.
#[derive(Clone,Copy)]
pub struct CurveComponent<'a>{
    pub curve:&'a dyn Curve,
    pub parent_start:f64,
    pub parent_end:f64,
}
impl CurveComponent<'_>{
    fn valid(&self)->bool{
        let d=self.curve.domain();
        self.parent_start.is_finite()&&self.parent_end.is_finite()&&self.parent_end>self.parent_start&&
            d.min.is_finite()&&d.max.is_finite()&&d.valid()
    }
    fn to_native(&self,t:f64)->f64{
        let d=self.curve.domain();d.min+(d.max-d.min)*((t-self.parent_start)/(self.parent_end-self.parent_start)).clamp(0.,1.)
    }
    fn to_parent(&self,t:f64)->f64{
        let d=self.curve.domain();self.parent_start+(self.parent_end-self.parent_start)*(t-d.min)/(d.max-d.min)
    }
}

/// Affine supporting parameterization, in document coordinates. Native
/// parameters and trim validation still belong to the originating curve.
#[derive(Clone,Copy,Debug)]
pub struct AffineParametric{pub origin:Point,pub direction:Vec2}

/// A directed elliptic arc in world coordinates with normalized-angle
/// native parameter. Unlike its supporting equation, this view retains
/// the trim, orientation and seam.
#[derive(Clone,Copy,Debug)]
pub struct EllipticArcView{center:Point,x:Vec2,y:Vec2,start:f64,sweep:f64}
impl EllipticArcView{
    pub fn new(center:Point,x:Vec2,y:Vec2,start:f64,sweep:f64)->Option<Self>{
        let det=x.x*y.y-x.y*y.x;
        ([center.x,center.y,x.x,x.y,y.x,y.y,start,sweep,det].iter().all(|v|v.is_finite())
            &&det!=0.&&sweep!=0.&&sweep.abs()<=std::f64::consts::TAU).then_some(Self{center,x,y,start,sweep})
    }
    pub fn at(self,t:f64)->Point{
        let (s,c)=(self.start+self.sweep*t).sin_cos();self.center+self.x*c+self.y*s
    }
    pub fn supporting_equation(self)->Option<ConicEquation>{
        ConicEquation::from_ellipse(self.center,self.x,self.y).ok()
    }
    /// At most quarter-turn spans keep every rational middle weight
    /// positive and well-conditioned. The arc stays a single document feature.
    pub fn rational(self)->Option<RationalArc>{
        let count=(self.sweep.abs()/std::f64::consts::FRAC_PI_2).ceil() as usize;
        let delta=self.sweep/count as f64;
        let half=delta*0.5;let weight=half.cos();
        if half==0.||!weight.is_finite()||weight<=0.{return None;}
        let radial=|a:f64|{let (s,c)=a.sin_cos();self.x*c+self.y*s};
        let mut pieces=Vec::with_capacity(count);
        for i in 0..count{
            let lo=i as f64/count as f64;let hi=(i+1) as f64/count as f64;
            let a=self.start+self.sweep*lo;
            // Do not claim a conversion if floating-point angle arithmetic
            // cannot resolve this span in the original representation.
            let end=self.start+self.sweep*hi;
            if a==end{return None;}
            let controls=[self.center+radial(a),self.center+radial(a+half)/weight,self.center+radial(end)];
            if !controls.iter().all(|p|p.x.is_finite()&&p.y.is_finite()){return None;}
            pieces.push(RationalArcPiece{controls,weight,half,lo,hi});
        }
        Some(RationalArc{pieces,closed:self.sweep.abs()==std::f64::consts::TAU})
    }
}

/// General rational quadratic Bernstein representation with strictly
/// positive finite weights. Parameter is its own unit Bézier coordinate.
/// No claim is made that this parameter equals an angular or length fraction.
#[derive(Clone,Copy,Debug)]
pub struct RationalQuadratic{controls:[Point;3],weights:[f64;3]}
impl RationalQuadratic{
    pub fn new(controls:[Point;3],mut weights:[f64;3])->Option<Self>{
        if !controls.iter().all(|p|p.x.is_finite()&&p.y.is_finite())
            ||!weights.iter().all(|w|w.is_finite()&&*w>0.){return None;}
        let scale=weights.iter().copied().fold(0.,f64::max);
        for w in &mut weights{*w/=scale;}
        weights.iter().all(|w|*w>0.).then_some(Self{controls,weights})
    }
    pub fn controls(&self)->[Point;3]{self.controls}
    pub fn weights(&self)->[f64;3]{self.weights}
    pub fn at(&self,u:f64)->Option<Point>{
        if !(0. ..=1.).contains(&u){return None;}
        if u==0.{return Some(self.controls[0]);}if u==1.{return Some(self.controls[2]);}
        let v=1.-u;let [w0,w1,w2]=self.weights;
        let a=v*v*w0;let b=2.*v*u*w1;let c=u*u*w2;let sum=a+b+c;
        let [p,q,r]=self.controls;
        let out=p+(q-p)*(b/sum)+(r-p)*(c/sum);
        (out.x.is_finite()&&out.y.is_finite()).then_some(out)
    }
    // Normalized triangle area is independent of uniform spatial scale.
    fn conditioning(&self)->f64{
        let [p,q,r]=self.controls;let x=q-p;let y=r-p;
        let scale=x.x.abs().max(x.y.abs()).max(y.x.abs()).max(y.y.abs());
        if !scale.is_finite()||scale==0.{return 0.;}
        let x=x/scale;let y=y/scale;
        (x.x*y.y-x.y*y.x).abs()
    }
    /// Implicitize using barycentric coordinates of the control triangle.
    /// For rational Bernstein weights the homogeneous equation is
    /// w0*w2*L1^2 - 4*w1^2*L0*L2 = 0. No sampled fitting is involved.
    /// Reject nearly collinear triangles and unrepresentable scales
    /// rather than mislabeling a degenerate or ill-conditioned conic.
    pub fn supporting_equation(&self)->Option<ConicEquation>{
        if self.conditioning()<=1e-10{return None;}
        let [p,q,r]=self.controls;let x=q-p;let y=r-p;
        let scale=x.x.abs().max(x.y.abs()).max(y.x.abs()).max(y.y.abs());
        let x=x/scale;let y=y/scale;
        let det=x.x*y.y-x.y*y.x;
        // Homogeneous barycentric forms: L1=a·(P-p), L2=b·(P-p),
        // L0=k-L1-L2. Avoid division by the triangle determinant.
        let k=det*scale;
        if !k.is_finite()||k==0.{return None;}
        let s=k.abs().max(x.x.abs()).max(x.y.abs()).max(y.x.abs()).max(y.y.abs());
        let a=Vec2::new(y.y,-y.x)/s;let b=Vec2::new(-x.y,x.x)/s;let k=k/s;
        let [w0,w1,w2]=self.weights;
        let c1=w0*w2;let c2=4.*w1*w1;
        if c1==0.||c2==0.||k==0.{return None;}
        let z=c1.max(c2);let c1=c1/z;let c2=c2/z;let h=a+b;
        let coefficients=[
            c1*a.x*a.x+c2*h.x*b.x,
            2.*c1*a.x*a.y+c2*(h.x*b.y+h.y*b.x),
            c1*a.y*a.y+c2*h.y*b.y,
            -c2*k*b.x,-c2*k*b.y,0.,
        ];
        // A nondegenerate conic must still contain a quadratic part and
        // a nonzero endpoint gradient after floating-point scaling.
        if coefficients[..3].iter().all(|x|*x==0.)||coefficients[3..5].iter().all(|x|*x==0.){return None;}
        ConicEquation::new(p,coefficients).ok()
    }
}

/// A rational quadratic Bézier span with weights [1,w,1]. Its local
/// Bézier coordinate is deliberately distinct from native normalized angle.
#[derive(Clone,Copy,Debug)]
pub struct RationalArcPiece{controls:[Point;3],weight:f64,half:f64,lo:f64,hi:f64}
impl RationalArcPiece{
    pub fn controls(&self)->[Point;3]{self.controls}
    pub fn weights(&self)->[f64;3]{[1.,self.weight,1.]}
    pub fn native_interval(&self)->[f64;2]{[self.lo,self.hi]}
    pub fn quadratic(&self)->Option<RationalQuadratic>{RationalQuadratic::new(self.controls,self.weights())}
    pub fn at(&self,u:f64)->Option<Point>{
        if !(0. ..=1.).contains(&u){return None;}
        let v=1.-u;let b=2.*v*u*self.weight;let c=u*u;let sum=v*v+b+c;
        let [p,q,r]=self.controls;
        // Evaluate relative to the first point, not the global origin.
        let out=p+((q-p)*b+(r-p)*c)/sum;
        (out.x.is_finite()&&out.y.is_finite()).then_some(out)
    }
    pub fn native_to_local(&self,t:f64)->Option<f64>{
        if !(self.lo..=self.hi).contains(&t){return None;}
        if t==self.lo{return Some(0.);}if t==self.hi{return Some(1.);}
        let fraction=(t-self.lo)/(self.hi-self.lo);
        let a=(self.half*fraction).sin();let b=(self.half*(1.-fraction)).sin();
        let u=a/(a+b);u.is_finite().then_some(u.clamp(0.,1.))
    }
    pub fn local_to_native(&self,u:f64)->Option<f64>{
        if !(0. ..=1.).contains(&u){return None;}
        if u==0.{return Some(self.lo);}if u==1.{return Some(self.hi);}
        let a=(u*self.half.sin()).atan2(1.-u+u*self.half.cos());
        let fraction=a/self.half;
        fraction.is_finite().then_some(self.lo+(self.hi-self.lo)*fraction.clamp(0.,1.))
    }
}

/// Exact rational representation with an explicit non-affine mapping to
/// the original arc parameter. Never treat piece-local u as a binding or
/// as the affine component parameter of a generic CompositeCurve.
#[derive(Clone,Debug)]
pub struct RationalArc{pieces:Vec<RationalArcPiece>,closed:bool}
impl RationalArc{
    pub fn pieces(&self)->&[RationalArcPiece]{&self.pieces}
    pub fn closed(&self)->bool{self.closed}
    pub fn heap_bytes(&self)->usize{self.pieces.capacity()*std::mem::size_of::<RationalArcPiece>()}
    /// All pieces share one supporting conic. Prefer the best-conditioned
    /// triangle, rather than relying on a particular seam or orientation.
    pub fn supporting_equation(&self)->Option<ConicEquation>{
        let mut candidates=self.pieces.iter().filter_map(RationalArcPiece::quadratic).collect::<Vec<_>>();
        candidates.sort_by(|a,b|b.conditioning().total_cmp(&a.conditioning()));
        candidates.iter().find_map(RationalQuadratic::supporting_equation)
    }
    pub fn at(&self,native:f64)->Option<Point>{
        if !(0. ..=1.).contains(&native){return None;}
        let piece=self.pieces.iter().find(|p|native<=p.hi)?;
        piece.at(piece.native_to_local(native)?)
    }
}

/// Cubic Bernstein control points in the native unit parameter domain.
/// Use Kurbo for evaluation rather than an alternative tessellation path.
#[derive(Clone,Copy,Debug)]
pub struct CubicBernstein{pub points:[Point;4]}
/// Endpoint derivatives are vectors with respect to the same unit
/// parameter, not normalized tangent directions.
#[derive(Clone,Copy,Debug)]
pub struct CubicHermite{pub start:Point,pub end:Point,pub start_derivative:Vec2,pub end_derivative:Vec2}
/// Origin plus vector coefficients in increasing polynomial order.
/// Horner evaluation keeps the document translation separate.
#[derive(Clone,Copy,Debug)]
pub struct CubicPower{pub origin:Point,pub linear:Vec2,pub quadratic:Vec2,pub cubic:Vec2}
/// Four exact interpolation samples at t = 0, 1/3, 2/3, 1.
/// Fixed sample parameters make the inverse unique; these are not
/// arc-length fractions or a general curve-fitting approximation.
#[derive(Clone,Copy,Debug)]
pub struct CubicInterpolation{pub points:[Point;4]}
impl CubicBernstein{
    pub fn transformed(self,t:Transform)->Self{Self{points:self.points.map(|p|t.apply(p))}}
    pub fn kurbo(self)->kurbo::CubicBez{
        let [a,b,c,d]=self.points.map(kurbo::Point::from);kurbo::CubicBez::new(a,b,c,d)
    }
    pub fn at(self,t:f64)->Point{
        use kurbo::ParamCurve;
        self.kurbo().eval(t).into()
    }
    pub fn derivative(self,t:f64)->Vec2{
        let [a,b,c,d]=self.points;let u=1.-t;
        (b-a)*(3.*u*u)+(c-b)*(6.*u*t)+(d-c)*(3.*t*t)
    }
    pub fn finite(self)->bool{self.points.iter().all(|p|p.x.is_finite()&&p.y.is_finite())}
}
impl From<CubicBernstein> for CubicHermite{
    fn from(value:CubicBernstein)->Self{
        let [a,b,c,d]=value.points;
        Self{start:a,end:d,start_derivative:(b-a)*3.,end_derivative:(d-c)*3.}
    }
}
impl From<CubicHermite> for CubicBernstein{
    fn from(v:CubicHermite)->Self{
        Self{points:[v.start,v.start+v.start_derivative/3.,v.end-v.end_derivative/3.,v.end]}
    }
}
impl From<CubicBernstein> for CubicPower{
    fn from(v:CubicBernstein)->Self{
        let [a,b,c,d]=v.points;let x=b-a;let y=c-b;let z=d-c;
        Self{origin:a,linear:x*3.,quadratic:(y-x)*3.,cubic:z-y*2.+x}
    }
}
impl From<CubicPower> for CubicBernstein{
    fn from(v:CubicPower)->Self{
        let a=v.origin;let b=a+v.linear/3.;
        let c=a+v.linear*(2./3.)+v.quadratic/3.;
        let d=a+v.linear+v.quadratic+v.cubic;
        Self{points:[a,b,c,d]}
    }
}
impl CubicPower{
    pub fn at(self,t:f64)->Point{self.origin+((self.cubic*t+self.quadratic)*t+self.linear)*t}
    pub fn derivative(self,t:f64)->Vec2{(self.cubic*(3.*t)+self.quadratic*2.)*t+self.linear}
}
impl From<CubicBernstein> for CubicInterpolation{
    fn from(v:CubicBernstein)->Self{
        Self{points:[v.points[0],v.at(1./3.),v.at(2./3.),v.points[3]]}
    }
}
impl From<CubicInterpolation> for CubicBernstein{
    fn from(v:CubicInterpolation)->Self{
        let [a,q,r,d]=v.points;
        // Solve the two-by-two Bernstein system relative to the origin
        // to avoid amplifying an unrelated document translation.
        let x=(q-a)*27.-(d-a);let y=(r-a)*27.-(d-a)*8.;
        Self{points:[a,a+(x*2.-y)/18.,a+(y*2.-x)/18.,d]}
    }
}
impl CubicHermite{
    pub fn finite(self)->bool{
        [self.start.x,self.start.y,self.end.x,self.end.y,self.start_derivative.x,self.start_derivative.y,self.end_derivative.x,self.end_derivative.y].iter().all(|v|v.is_finite())
    }
}
impl CubicPower{
    pub fn finite(self)->bool{
        [self.origin.x,self.origin.y,self.linear.x,self.linear.y,self.quadratic.x,self.quadratic.y,self.cubic.x,self.cubic.y].iter().all(|v|v.is_finite())
    }
}
/// A conversion is a pure change of mathematical representation in the
/// same spatial coordinate system. Native-coordinate views must preserve
/// parameters (or carry an explicit mapping). Supporting-locus views are
/// distinct capabilities and cannot replace native curve coordinates.
/// Approximate fitting and semantic edits do not belong here.
trait ErasedConversion:Send+Sync{
    fn target(&self)->TypeId;
    fn convert(&self,source:&RepresentationSet)->Option<(Box<dyn Any+Send+Sync>,usize)>;
}
struct TypedConversion<A,B,F>{convert:F,types:PhantomData<fn()->(A,B)>}
impl<A:Any+Send+Sync,B:Any+Send+Sync,F> ErasedConversion for TypedConversion<A,B,F>
where F:Fn(&A)->Option<(B,usize)>+Send+Sync+'static{
    fn target(&self)->TypeId{TypeId::of::<B>()}
    fn convert(&self,source:&RepresentationSet)->Option<(Box<dyn Any+Send+Sync>,usize)>{
        let (value,heap_bytes)=(self.convert)(source.get::<A>()?)?;
        Some((Box::new(value),std::mem::size_of::<B>().saturating_add(heap_bytes).saturating_add(64)))
    }
}
/// Leased conversion edge, independent of the originating shape provider.
/// Higher priority wins among equal-length routes; ID breaks equal priorities.
pub struct ConversionContribution{id:String,priority:i32,converter:Box<dyn ErasedConversion>}
impl ConversionContribution{
    pub fn typed<A:Any+Send+Sync,B:Any+Send+Sync,F>(id:impl Into<String>,priority:i32,convert:F)->Self
    where F:Fn(&A)->Option<B>+Send+Sync+'static{
        Self::typed_with_heap_cost::<A,B,_>(id,priority,move |a|convert(a).map(|b|(b,0)))
    }
    /// The returned heap cost is included in the existing snapshot LRU budget.
    pub fn typed_with_heap_cost<A:Any+Send+Sync,B:Any+Send+Sync,F>(id:impl Into<String>,priority:i32,convert:F)->Self
    where F:Fn(&A)->Option<(B,usize)>+Send+Sync+'static{
        Self{id:id.into(),priority,converter:Box::new(TypedConversion::<A,B,F>{convert,types:PhantomData})}
    }
    pub fn priority(&self)->i32{self.priority}
}
impl phenix_plugin::Contribution for ConversionContribution{
    const KIND:&'static str="canvas.math.conversion";
    fn id(&self)->&str{&self.id}
}

/// An analytic strategy supplies supporting-curve candidates, not a
/// claim about the originating trim, branch or topology. Empty Solved is
/// distinct from Inconclusive; the latter always permits another strategy.
pub enum SolverOutcome<T>{Solved(T),NotApplicable,Inconclusive}
pub trait IntersectionSolver<A,B>:Send+Sync+'static{
    fn calculate(&self,a:&A,b:&B)->SolverOutcome<Vec<Point>>;
}
trait ErasedIntersection:Send+Sync{
    fn calculate(&self,a:&RepresentationSet,b:&RepresentationSet)->SolverOutcome<Vec<Point>>;
}
struct TypedIntersection<A,B,S>{solver:S,types:PhantomData<fn()->(A,B)>}
impl<A:Any+Send+Sync,B:Any+Send+Sync,S:IntersectionSolver<A,B>> ErasedIntersection for TypedIntersection<A,B,S>{
    fn calculate(&self,a:&RepresentationSet,b:&RepresentationSet)->SolverOutcome<Vec<Point>>{
        if let (Some(a),Some(b))=(a.get::<A>(),b.get::<B>()){return self.solver.calculate(a,b);}
        if let (Some(a),Some(b))=(b.get::<A>(),a.get::<B>()){return self.solver.calculate(a,b);}
        SolverOutcome::NotApplicable
    }
}
/// Ordinary contribution; the existing plugin lifecycle owns its lease.
/// Higher priority is tried first; equal priority is resolved by stable ID.
pub struct IntersectionContribution{
    id:String,priority:i32,solver:Box<dyn ErasedIntersection>,
}
impl IntersectionContribution{
    pub fn typed<A:Any+Send+Sync,B:Any+Send+Sync,S:IntersectionSolver<A,B>>(id:impl Into<String>,priority:i32,solver:S)->Self{
        Self{id:id.into(),priority,solver:Box::new(TypedIntersection::<A,B,S>{solver,types:PhantomData})}
    }
    pub fn priority(&self)->i32{self.priority}
    pub fn candidates(&self,a:&RepresentationSet,b:&RepresentationSet)->SolverOutcome<Vec<Point>>{self.solver.calculate(a,b)}
}
impl phenix_plugin::Contribution for IntersectionContribution{
    const KIND:&'static str="canvas.math.intersection";
    fn id(&self)->&str{&self.id}
}

struct CachedViews{object:Object,views:Arc<RepresentationSet>}
/// Snapshot-keyed lazy view cache. The owning Contributions keeps provider
/// leases alive; entries are dropped before those leases. Exact payload Arc
/// identity and transform also distinguish uncommitted previews from commits.
pub(crate) struct RepresentationCache{storage:canvas_render::cache::Cache<(u64,usize),CachedViews>}
impl Default for RepresentationCache{
    fn default()->Self{Self{storage:canvas_render::cache::Cache::with_limits(8*1024*1024,2048)}}
}
impl RepresentationCache{
    pub(crate) fn get(&mut self,object:&Object,index:usize)->Option<Arc<RepresentationSet>>{
        let entry=self.storage.get(&(object.id,index))?;
        (entry.object.same_geometry(object)&&entry.object.transform==object.transform).then(||entry.views.clone())
    }
    pub(crate) fn put(&mut self,object:&Object,index:usize,views:Arc<RepresentationSet>){
        let cost=views.bytes().saturating_add(std::mem::size_of::<CachedViews>());
        self.storage.put((object.id,index),CachedViews{object:object.clone(),views},cost);
    }
    pub(crate) fn remove_object(&mut self,id:u64){self.storage.invalidate(|(key,_)|*key==id);}
}

/// Complete transverse roots for two full, circular views. Unlike a
/// general conic seed, a circle pair has at most one crossing of each
/// orientation, even when a single drag moves it far from its old seed.
pub(crate) fn circle_pair_crossings(a:&RepresentationSet,b:&RepresentationSet)->SolverOutcome<Vec<Point>>{
    fn circle(v:&EllipticArcView)->Option<(Point,f64)>{
        if v.sweep.abs()!=std::f64::consts::TAU{return None;}
        let rx=v.x.hypot();let ry=v.y.hypot();
        if !rx.is_finite()||!ry.is_finite()||rx<=0.||ry<=0.{return None;}
        let tolerance=32.*f64::EPSILON;
        if (rx-ry).abs()>tolerance*rx.max(ry)||(v.x/rx).dot(v.y/ry).abs()>tolerance{return None;}
        Some((v.center,rx))
    }
    let Some((a,ra))=a.get::<EllipticArcView>().and_then(circle)else{return SolverOutcome::Inconclusive;};
    let Some((b,rb))=b.get::<EllipticArcView>().and_then(circle)else{return SolverOutcome::Inconclusive;};
    let axis=b-a;
    let distance=axis.hypot();
    if !distance.is_finite(){return SolverOutcome::Inconclusive;}
    if distance==0.{return SolverOutcome::Solved(vec![]);}
    let scale=ra.max(rb).max(distance);
    let sum=ra/scale+rb/scale;
    let diff=(ra-rb)/scale;
    let d=distance/scale;
    let outside=sum-d;
    let inside=(distance-(ra-rb).abs())/scale;
    // Within floating-point uncertainty a tangent has no two distinct
    // oriented branches. Do not feed it to a residual-only fallback.
    let roundoff=8.*f64::EPSILON;
    if outside<=roundoff||inside<=roundoff*d.max(diff.abs()){return SolverOutcome::Solved(vec![]);}
    // Factored triangle area avoids subtracting two nearly equal squared
    // radii at either (internal or external) tangency.
    if d==0.{return SolverOutcome::Inconclusive;}
    let height=((sum+d)*outside).sqrt()*((1.+diff.abs()/d)*(inside/d)).sqrt()*0.5;
    let along=(d+(diff/d)*sum)*0.5;
    let unit=axis/distance;let perp=Vec2::new(-unit.y,unit.x);
    let foot=a+unit*(along*scale);
    let points=[foot+perp*(height*scale),foot-perp*(height*scale)];
    if points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return SolverOutcome::Inconclusive;}
    SolverOutcome::Solved(points.to_vec())
}

/// Intersection of two normalized implicit supporting lines.
pub struct LineLineSolver;
impl IntersectionSolver<LineEquation,LineEquation> for LineLineSolver{
    fn calculate(&self,a:&LineEquation,b:&LineEquation)->SolverOutcome<Vec<Point>>{
        let x=a.normal();let y=b.normal();let det=x.x*y.y-x.y*y.x;
        if !det.is_finite()||det.abs()<1e-7{return SolverOutcome::Inconclusive;}
        let offset=-b.value(a.origin());
        let delta=Vec2::new(-x.y,x.x)*(offset/det);
        let p=a.origin()+delta;
        if p.x.is_finite()&&p.y.is_finite(){SolverOutcome::Solved(vec![p])}else{SolverOutcome::Inconclusive}
    }
}
/// Substitute a normalized affine parameterization into a general conic.
/// The stable quadratic formula avoids cancellation in one of the roots.
/// Near tangencies and degenerate quadratics defer to the generic policy.
pub struct AffineConicSolver;
impl IntersectionSolver<AffineParametric,ConicEquation> for AffineConicSolver{
    fn calculate(&self,line:&AffineParametric,conic:&ConicEquation)->SolverOutcome<Vec<Point>>{
        let length=line.direction.hypot();
        if !length.is_finite()||length<=0.{return SolverOutcome::Inconclusive;}
        let d=line.direction/length;
        let [a,b,c,_,_,_]=conic.coefficients();
        let qa=a*d.x*d.x+b*d.x*d.y+c*d.y*d.y;
        let Some(gradient)=conic.gradient(line.origin)else{return SolverOutcome::Inconclusive;};
        let qb=gradient.dot(d);let qc=conic.value(line.origin);
        let scale=qa.abs().max(qb.abs()).max(qc.abs());
        if !scale.is_finite()||scale<=0.||qa==0.{return SolverOutcome::Inconclusive;}
        let (a,b,c)=(qa/scale,qb/scale,qc/scale);
        let disc=b*b-4.*a*c;
        let uncertainty=64.*f64::EPSILON*(b*b+(4.*a*c).abs());
        if disc< -uncertainty{return SolverOutcome::Solved(vec![]);}
        if !disc.is_finite()||disc<=uncertainty{return SolverOutcome::Inconclusive;}
        let q=-0.5*(b+disc.sqrt().copysign(b));
        if q==0.||a==0.{return SolverOutcome::Inconclusive;}
        let points=[q/a,c/q].map(|s|line.origin+d*s);
        if points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return SolverOutcome::Inconclusive;}
        SolverOutcome::Solved(points.to_vec())
    }
}

/// Real, transverse roots in the unit interval. The polynomial is
/// normalized before invoking Kurbo; coincident and poorly resolved roots
/// are deliberately inconclusive, leaving the existing numerical fallback.
fn unit_polynomial_roots(mut c:[f64;5],construction_scale:f64)->Option<Vec<f64>>{
    if !construction_scale.is_finite()||construction_scale<=0.||!c.iter().all(|v|v.is_finite()){return None;}
    let scale=c.iter().map(|x|x.abs()).fold(0.,f64::max);
    if scale<=128.*f64::EPSILON*construction_scale{return None;}
    for x in &mut c{*x/=scale;}
    let [a,b,d,e,f]=c;
    let roots:Vec<f64>=if f!=0.{kurbo::common::solve_quartic(a,b,d,e,f).into_iter().collect()}
        else if e!=0.{kurbo::common::solve_cubic(a,b,d,e).into_iter().collect()}
        else if d!=0.{kurbo::common::solve_quadratic(a,b,d).into_iter().collect()}
        else if b!=0.{vec![-a/b]}
        else{vec![]};
    let mut out:Vec<f64>=Vec::new();
    for root in roots{
        if !root.is_finite(){return None;}
        if !(-1e-10..=1.+1e-10).contains(&root){continue;}
        let mut t=root.clamp(0.,1.);
        // Polish a candidate, but never move it to a distant branch.
        let value=|t:f64|(((f*t+e)*t+d)*t+b)*t+a;
        let slope=|t:f64|((4.*f*t+3.*e)*t+2.*d)*t+b;
        for _ in 0..2{
            let s=slope(t);
            if !s.is_finite()||s.abs()<1e-10{return None;}
            let delta=value(t)/s;
            if !delta.is_finite()||delta.abs()>1e-6{return None;}
            t=(t-delta).clamp(0.,1.);
        }
        if value(t).abs()>1e-10||slope(t).abs()<1e-10{return None;}
        out.push(t);
    }
    out.sort_by(f64::total_cmp);
    // Duplicate/near-multiple roots are not reliable transverse hits.
    if out.windows(2).any(|w|(w[1]-w[0]).abs()<1e-9){return None;}
    Some(out)
}

/// Isolate roots on [0,1] via the real roots of the derivative. The
/// derivative partitions the interval into monotone sections, including
/// stationary roots. Degree is bounded by the cubic/conic substitution.
/// This is a numerical candidate generator, not a certified root count.
fn isolated_unit_roots(coefficients:&[f64])->Option<Vec<f64>>{
    if coefficients.len()>7||!coefficients.iter().all(|v|v.is_finite()){return None;}
    let n=coefficients.iter().rposition(|v|*v!=0.)?;
    if n==0{return Some(vec![]);}
    let scale=coefficients[..=n].iter().map(|v|v.abs()).fold(0.,f64::max);
    let c:Vec<f64>=coefficients[..=n].iter().map(|v|v/scale).collect();
    if n==1{
        let t=-c[0]/c[1];
        return Some(if (0. ..=1.).contains(&t){vec![t]}else{vec![]});
    }
    let derivative:Vec<f64>=c.iter().enumerate().skip(1).map(|(i,v)|*v*i as f64).collect();
    let mut breaks=vec![0.];
    breaks.extend(isolated_unit_roots(&derivative)?.into_iter().filter(|t|*t>0.&&*t<1.));
    breaks.push(1.);
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|a,b|*a==*b);
    let evaluate=|t:f64|c.iter().rev().fold(0.,|acc,v|acc*t+v);
    let mut roots=Vec::new();
    for &t in &breaks{
        if evaluate(t).abs()<=1e-12{roots.push(t);}
    }
    for interval in breaks.windows(2){
        let (mut lo,mut hi)=(interval[0],interval[1]);
        let mut a=evaluate(lo);let b=evaluate(hi);
        if a==0.||b==0.||a.is_sign_positive()==b.is_sign_positive(){continue;}
        for _ in 0..56{
            let mid=lo+(hi-lo)*0.5;
            if mid==lo||mid==hi{break;}
            let v=evaluate(mid);
            if v==0.{lo=mid;hi=mid;break;}
            if v.is_sign_positive()==a.is_sign_positive(){lo=mid;a=v;}else{hi=mid;}
        }
        roots.push(lo+(hi-lo)*0.5);
    }
    roots.sort_by(f64::total_cmp);
    roots.dedup_by(|a,b|(*a-*b).abs()<1e-12);
    Some(roots)
}

/// A cubic substituted into a quadratic implicit equation yields a
/// polynomial of degree at most six. Work in the conic's translated
/// frame; normalize the polynomial before root isolation and reject
/// cancellation-dominated equations, tangencies and ambiguous roots.
pub struct CubicConicSolver;
impl IntersectionSolver<CubicPower,ConicEquation> for CubicConicSolver{
    fn calculate(&self,curve:&CubicPower,conic:&ConicEquation)->SolverOutcome<Vec<Point>>{
        let origin=curve.origin-conic.origin();
        let x=[origin.x,curve.linear.x,curve.quadratic.x,curve.cubic.x];
        let y=[origin.y,curve.linear.y,curve.quadratic.y,curve.cubic.y];
        let one=[1.,0.,0.,0.];
        let [a,b,c,d,e,f]=conic.coefficients();
        let mut coefficients=[0.;7];let mut scale=0.;
        for (factor,left,right) in [(a,x,x),(b,x,y),(c,y,y),(d,x,one),(e,y,one),(f,one,one)]{
            for i in 0..4{for j in 0..4{
                let term=factor*left[i]*right[j];
                if !term.is_finite(){return SolverOutcome::Inconclusive;}
                coefficients[i+j]+=term;
                scale+=term.abs();
            }}
        }
        let max=coefficients.iter().map(|v|v.abs()).fold(0.,f64::max);
        if !scale.is_finite()||!max.is_finite()||max<=128.*f64::EPSILON*scale{return SolverOutcome::Inconclusive;}
        for v in &mut coefficients{*v/=max;}
        let roots=if coefficients[5]==0.&&coefficients[6]==0.{
            unit_polynomial_roots([coefficients[0],coefficients[1],coefficients[2],coefficients[3],coefficients[4]],1.)
        }else{isolated_unit_roots(&coefficients)};
        let Some(roots)=roots else{return SolverOutcome::Inconclusive;};
        let value=|t:f64|coefficients.iter().rev().fold(0.,|acc,v|acc*t+v);
        let slope=|t:f64|coefficients.iter().enumerate().skip(1).rev().fold(0.,|acc,(i,v)|acc*t+*v*i as f64);
        let mut points=Vec::with_capacity(roots.len());
        for (i,t) in roots.iter().copied().enumerate(){
            if value(t).abs()>1e-10||slope(t).abs()<1e-10||
                (i>0&&t-roots[i-1]<1e-9){return SolverOutcome::Inconclusive;}
            let p=curve.at(t);
            if !p.x.is_finite()||!p.y.is_finite(){return SolverOutcome::Inconclusive;}
            points.push(p);
        }
        SolverOutcome::Solved(points)
    }
}

/// Bounded subdivision in the Bernstein control hull, followed by
/// local two-parameter Newton refinement. The hull rejects disjoint
/// spans without flattening the curve. Ill-conditioned or unresolved
/// overlapping spans deliberately defer to the existing crossing resolver.
pub struct CubicCubicSolver;
impl IntersectionSolver<CubicBernstein,CubicBernstein> for CubicCubicSolver{
    fn calculate(&self,a:&CubicBernstein,b:&CubicBernstein)->SolverOutcome<Vec<Point>>{
        use kurbo::ParamCurve;
        if !a.finite()||!b.finite(){return SolverOutcome::Inconclusive;}
        let origin=a.points[0];
        let scale=a.points.iter().chain(b.points.iter()).map(|p|{
            let d=*p-origin;d.x.abs().max(d.y.abs())
        }).fold(0.,f64::max);
        if scale<=0.||!scale.is_finite(){return SolverOutcome::Inconclusive;}
        let normalize=|curve:&CubicBernstein|CubicBernstein{points:curve.points.map(|p|{
            let d=(p-origin)/scale;Point::new(d.x,d.y)
        })};
        let (a,b)=(normalize(a),normalize(b));
        if !a.finite()||!b.finite(){return SolverOutcome::Inconclusive;}
        let mut reversed=b.points;reversed.reverse();
        if a.points==b.points||a.points==reversed{return SolverOutcome::Inconclusive;}
        #[derive(Clone,Copy)]
        struct Span{curve:kurbo::CubicBez,lo:f64,hi:f64}
        impl Span{
            fn hull(&self)->[f64;4]{
                let p=[self.curve.p0,self.curve.p1,self.curve.p2,self.curve.p3];
                [p.iter().map(|p|p.x).fold(f64::INFINITY,f64::min),
                 p.iter().map(|p|p.y).fold(f64::INFINITY,f64::min),
                 p.iter().map(|p|p.x).fold(f64::NEG_INFINITY,f64::max),
                 p.iter().map(|p|p.y).fold(f64::NEG_INFINITY,f64::max)]
            }
            fn split(self)->[Self;2]{
                let (left,right)=self.curve.subdivide();let mid=(self.lo+self.hi)*0.5;
                [Self{curve:left,lo:self.lo,hi:mid},Self{curve:right,lo:mid,hi:self.hi}]
            }
        }
        let cross=|a:Vec2,b:Vec2|a.x*b.y-a.y*b.x;
        let tolerance=1e-12;
        let width=1./262144.;
        let mut stack=vec![(Span{curve:a.kurbo(),lo:0.,hi:1.},Span{curve:b.kurbo(),lo:0.,hi:1.})];
        let mut roots:Vec<(f64,f64,Point)>=Vec::new();
        let mut work=0;
        while let Some((x,y))=stack.pop(){
            work+=1;if work>8192{return SolverOutcome::Inconclusive;}
            let (h,k)=(x.hull(),y.hull());
            if h[2]+tolerance<k[0]||k[2]+tolerance<h[0]||
                h[3]+tolerance<k[1]||k[3]+tolerance<h[1]{continue;}
            let (du,dv)=(x.hi-x.lo,y.hi-y.lo);
            if du<=width&&dv<=width{
                let (mut u,mut v)=((x.lo+x.hi)*0.5,(y.lo+y.hi)*0.5);
                let mut hit=None;
                for _ in 0..12{
                    let p=a.at(u);let q=b.at(v);let diff=q-p;
                    let da=a.derivative(u);let db=b.derivative(v);
                    let det=cross(da,db);let magnitude=da.hypot()*db.hypot();
                    if !det.is_finite()||!magnitude.is_finite()||magnitude<=0.||
                        det.abs()<=1e-7*magnitude{break;}
                    let step_u=cross(diff,db)/det;
                    let step_v=cross(diff,da)/det;
                    // Small positional residual alone is insufficient near
                    // a multiple root: a tangent can look transverse at a
                    // nearby parameter. Require a small Newton correction
                    // as well, so polishing reaches the conditioning check
                    // instead of accepting an approximate tangent contact.
                    if diff.hypot()<=tolerance&&step_u.abs()<=1e-10&&step_v.abs()<=1e-10{
                        if u>=x.lo-2.*du&&u<=x.hi+2.*du&&v>=y.lo-2.*dv&&v<=y.hi+2.*dv{
                            hit=Some((u,v,p+diff*0.5));
                        }
                        break;
                    }
                    let nu=u+step_u;let nv=v+step_v;
                    if !nu.is_finite()||!nv.is_finite()||nu< -2.*du||nu>1.+2.*du||nv< -2.*dv||nv>1.+2.*dv{break;}
                    u=nu.clamp(0.,1.);v=nv.clamp(0.,1.);
                }
                let Some(hit)=hit else{return SolverOutcome::Inconclusive;};
                if !roots.iter().any(|r|(r.0-hit.0).abs()<1e-8&&(r.1-hit.1).abs()<1e-8){
                    roots.push(hit);
                    if roots.len()>9{return SolverOutcome::Inconclusive;}
                }
            }else if du>=dv{
                for child in x.split(){stack.push((child,y));}
            }else{
                for child in y.split(){stack.push((x,child));}
            }
        }
        roots.sort_by(|a,b|a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let points:Vec<_>=roots.into_iter().map(|(_,_,p)|origin+p.to_vec2()*scale).collect();
        if points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return SolverOutcome::Inconclusive;}
        SolverOutcome::Solved(points)
    }
}

/// Substitute the cubic's power basis into the normalized line equation.
/// No semantic path or shape IDs are involved.
pub struct LineCubicSolver;
impl IntersectionSolver<LineEquation,CubicPower> for LineCubicSolver{
    fn calculate(&self,line:&LineEquation,curve:&CubicPower)->SolverOutcome<Vec<Point>>{
        let n=line.normal();
        let c=[line.value(curve.origin),n.dot(curve.linear),n.dot(curve.quadratic),n.dot(curve.cubic),0.];
        let scale=(curve.origin-line.origin()).hypot().max(curve.linear.hypot()).max(curve.quadratic.hypot()).max(curve.cubic.hypot());
        let Some(roots)=unit_polynomial_roots(c,scale)else{return SolverOutcome::Inconclusive;};
        let points:Vec<_>=roots.into_iter().map(|t|curve.at(t)).collect();
        if points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return SolverOutcome::Inconclusive;}
        SolverOutcome::Solved(points)
    }
}

/// Homogeneous substitution into the supporting conic. The denominator
/// is strictly positive on the rational span; clearing it adds no roots
/// there. The resulting polynomial has degree at most four.
fn rational_conic_roots(curve:&RationalQuadratic,conic:&ConicEquation)->Option<Vec<f64>>{
    let points=curve.controls();let weights=curve.weights();
    let delta=points.map(|p|p-conic.origin());
    let power=|v:[f64;3]|[v[0],2.*(v[1]-v[0]),v[0]-2.*v[1]+v[2]];
    let x=power(std::array::from_fn(|i|delta[i].x*weights[i]));
    let y=power(std::array::from_fn(|i|delta[i].y*weights[i]));
    let w=power(weights);
    let [a,b,c,d,e,f]=conic.coefficients();
    let mut coefficients=[0.;5];let mut scale=0.;
    for (factor,left,right) in [(a,x,x),(b,x,y),(c,y,y),(d,x,w),(e,y,w),(f,w,w)]{
        for i in 0..3{for j in 0..3{
            let term=factor*left[i]*right[j];
            if !term.is_finite(){return None;}
            coefficients[i+j]+=term;
            scale+=term.abs();
        }}
    }
    unit_polynomial_roots(coefficients,scale)
}
pub struct RationalConicSolver;
impl IntersectionSolver<RationalQuadratic,ConicEquation> for RationalConicSolver{
    fn calculate(&self,curve:&RationalQuadratic,conic:&ConicEquation)->SolverOutcome<Vec<Point>>{
        let Some(roots)=rational_conic_roots(curve,conic)else{return SolverOutcome::Inconclusive;};
        let Some(points)=roots.into_iter().map(|t|curve.at(t)).collect::<Option<Vec<_>>>()else{return SolverOutcome::Inconclusive;};
        SolverOutcome::Solved(points)
    }
}
/// Use every exact rational span, retaining its native angle coordinate
/// while merging duplicate seam roots. Parent trim/branch verification
/// remains the responsibility of the existing crossing resolver.
pub struct RationalArcConicSolver;
impl IntersectionSolver<RationalArc,ConicEquation> for RationalArcConicSolver{
    fn calculate(&self,arc:&RationalArc,conic:&ConicEquation)->SolverOutcome<Vec<Point>>{
        let mut hits:Vec<(f64,Point)>=Vec::new();
        for piece in arc.pieces(){
            let Some(curve)=piece.quadratic()else{return SolverOutcome::Inconclusive;};
            let Some(roots)=rational_conic_roots(&curve,conic)else{return SolverOutcome::Inconclusive;};
            for u in roots{
                let Some(t)=piece.local_to_native(u)else{return SolverOutcome::Inconclusive;};
                let Some(p)=piece.at(u)else{return SolverOutcome::Inconclusive;};
                hits.push((t,p));
            }
        }
        hits.sort_by(|a,b|a.0.total_cmp(&b.0));
        // Only merge numerical copies of the same piece joint.
        hits.dedup_by(|a,b|(a.0-b.0).abs()<1e-10);
        if arc.closed()&&hits.len()>1&&hits.first().unwrap().0<1e-10&&hits.last().unwrap().0>1.-1e-10{hits.pop();}
        SolverOutcome::Solved(hits.into_iter().map(|(_,p)|p).collect())
    }
}

/// Convert supporting candidates back into the authoritative native
/// coordinate systems. Validate trim membership, residual and locality.
/// If a candidate is outside the local branch neighborhood, leave the
/// existing bounded Newton refinement responsible for continuation.
pub(crate) fn candidate_seeds(a:&dyn Curve,ta:Transform,b:&dyn Curve,tb:Transform,u:f64,v:f64,error:f64,points:Vec<Point>)->Option<(f64,f64)>{
    if !u.is_finite()||!v.is_finite()||!error.is_finite()||error<=0.||!a.domain().valid()||!b.domain().valid(){return None;}
    let distance=|c:&dyn Curve,seed:f64,t:f64|{
        let d=(seed-t).abs();
        if c.closed(){let d=d.rem_euclid(1.);d.min(1.-d)}else{d}
    };
    let local=|c:&dyn Curve,seed:f64,t:f64|{
        let span=c.domain().max-c.domain().min;
        !span.is_finite()||distance(c,seed,t)<=0.2*span
    };
    let at=|c:&dyn Curve,transform:Transform,t:f64|transform.apply(c.point_at(c.constrain_parameter(t)));
    let finite=|p:Point|p.x.is_finite()&&p.y.is_finite();
    let pa=at(a,ta,u);let pb=at(b,tb,v);
    if !finite(pa)||!finite(pb){return None;}
    let mut candidates=Vec::new();
    for p in points{
        if !finite(p){continue;}
        let (Some(x),Some(y))=(a.project(p,ta),b.project(p,tb))else{continue;};
        if !a.domain().contains(x.parameter)||!b.domain().contains(y.parameter)||
            !x.distance.is_finite()||!y.distance.is_finite()||x.distance<0.||y.distance<0.||
            x.distance>error||y.distance>error||!local(a,u,x.parameter)||!local(b,v,y.parameter){continue;}
        // A provider projection is an optimization, not authority. Check
        // the actual native curve evaluation as well as reported distance.
        let (qa,qb)=(at(a,ta,x.parameter),at(b,tb,y.parameter));
        if !finite(qa)||!finite(qb)||(qa-p).hypot()>error||(qb-p).hypot()>error{continue;}
        let score=(p-pa).hypot()+(p-pb).hypot();
        if score.is_finite(){candidates.push((score,x.parameter,y.parameter));}
    }
    candidates.sort_by(|a,b|a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2)));
    let first=candidates.first()?;
    // Multiple algebraic copies of the same native root (including a
    // closed seam) are not ambiguity; genuinely different branches are.
    let same=|c:&dyn Curve,x:f64,y:f64|{
        let span=c.domain().max-c.domain().min;
        let tolerance=if span.is_finite(){span*1e-10}else{1e-10};
        distance(c,x,y)<=tolerance
    };
    if candidates.iter().skip(1).any(|x|(x.0-first.0).abs()<=error&&
        (!same(a,x.1,first.1)||!same(b,x.2,first.2))){return None;}
    Some((first.1,first.2))
}

/// Descend only into components near the local seed. Prefer the
/// containing interval, then its immediate neighbors, including the seam.
/// A shared work limit prevents nested composites from exploding into an
/// unbounded Cartesian product. Unresolved pairs use the outer fallback.
pub(crate) fn optimized_crossing(
    solvers:&[phenix_plugin::ContributionHandle<IntersectionContribution>],
    a:&dyn Curve,ta:Transform,ra:&RepresentationSet,
    b:&dyn Curve,tb:Transform,rb:&RepresentationSet,u:f64,v:f64,error:f64,
)->Option<(Point,f64,f64,i8)>{
    #[derive(Clone,Copy)]
    struct Input<'a>{curve:&'a dyn Curve,transform:Transform,views:&'a RepresentationSet,seed:f64}
    fn children<'a>(input:Input<'a>)->Vec<(CurveComponent<'a>,Input<'a>)>{
        if input.views.components.is_empty(){return vec![];}
        let components=input.curve.components();
        if components.len()!=input.views.components.len(){return vec![];}
        let t=input.curve.constrain_parameter(input.seed);
        let domain=input.curve.domain();
        let span=domain.max-domain.min;
        if !span.is_finite()||span<=0.{return vec![];}
        let slack=0.02*span;
        let mut out=Vec::new();
        for (i,c) in components.into_iter().enumerate(){
            if !c.valid(){continue;}
            let distance=|x:f64|if x<c.parent_start{c.parent_start-x}else if x>c.parent_end{x-c.parent_end}else{0.};
            let mut nearest=t;let mut gap=distance(t);
            if input.curve.closed(){
                for x in [t-1.,t+1.]{let d=distance(x);if d<gap{nearest=x;gap=d;}}
            }
            if gap<=slack{
                out.push((gap,c,Input{curve:c.curve,transform:input.transform,views:&input.views.components[i],seed:c.to_native(nearest)}));
            }
        }
        out.sort_by(|a,b|a.0.total_cmp(&b.0));
        out.truncate(3);
        out.into_iter().map(|(_,c,i)|(c,i)).collect()
    }
    fn visit(solvers:&[phenix_plugin::ContributionHandle<IntersectionContribution>],a:Input<'_>,b:Input<'_>,error:f64,depth:usize,budget:&mut usize)->Option<(Point,f64,f64,i8)>{
        if depth>16||*budget==0{return None;}
        *budget-=1;
        let verify=|u,v|crate::geometry::refine_curve_crossing(a.curve,a.transform,b.curve,b.transform,u,v,error);
        for solver in solvers{
            if *budget==0{return None;}
            *budget-=1;
            if let SolverOutcome::Solved(points)=solver.candidates(a.views,b.views){
                if let Some((u,v))=candidate_seeds(a.curve,a.transform,b.curve,b.transform,a.seed,b.seed,error,points){
                    if let Some(hit)=verify(u,v){return Some(hit);}
                }
            }
        }
        let ca=children(a);let cb=children(b);
        // Keep native trim validation at each leaf, then lift coordinates
        // through every parent. Validate the map before running refinement;
        // never repair a wrong component mapping by jumping to another root.
        let at=|i:Input<'_>,t:f64|i.transform.apply(i.curve.point_at(i.curve.constrain_parameter(t)));
        let pa=at(a,a.seed);let pb=at(b,b.seed);
        let mut hits=Vec::new();
        let mut lift=|point:Point,u:f64,v:f64|{
            if (at(a,u)-point).hypot()>error||(at(b,v)-point).hypot()>error{return;}
            if let Some(hit)=verify(u,v){
                let score=(hit.0-pa).hypot()+(hit.0-pb).hypot();
                if score.is_finite(){hits.push((score,hit));}
            }
        };
        if !ca.is_empty()&&!cb.is_empty(){
            for (ma,x) in &ca{for (mb,y) in &cb{
                if let Some((p,u,v,_))=visit(solvers,*x,*y,error,depth+1,budget){
                    lift(p,ma.to_parent(u),mb.to_parent(v));
                }
            }}
        }else if !ca.is_empty(){
            for (map,x) in ca{
                if let Some((p,u,v,_))=visit(solvers,x,b,error,depth+1,budget){
                    lift(p,map.to_parent(u),v);
                }
            }
        }else{
            for (map,y) in cb{
                if let Some((p,u,v,_))=visit(solvers,a,y,error,depth+1,budget){
                    lift(p,u,map.to_parent(v));
                }
            }
        }
        hits.sort_by(|a,b|a.0.total_cmp(&b.0));
        let (score,hit)=*hits.first()?;
        // Equal-score distinct native branches remain ambiguous, even
        // at a self-intersection with coincident world positions.
        let diff=|c:&dyn Curve,x:f64,y:f64|{
            let d=(x-y).abs();if c.closed(){let d=d.rem_euclid(1.);d.min(1.-d)}else{d}
        };
        if hits.iter().skip(1).any(|(s,h)|(*s-score).abs()<=error&&
            ((h.0-hit.0).hypot()>error||diff(a.curve,h.1,hit.1)>1e-8||diff(b.curve,h.2,hit.2)>1e-8)){return None;}
        Some(hit)
    }
    visit(solvers,Input{curve:a,transform:ta,views:ra,seed:u},Input{curve:b,transform:tb,views:rb,seed:v},error,0,&mut 64)
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{AffineCurve,CurveDomain,Document};
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    #[test]
    fn complete_circle_pair_classifies_both_tangencies_without_a_dead_zone(){
        let arc=|x,rx,ry,sweep|{
            let mut views=RepresentationSet::default();
            views.insert(EllipticArcView::new(p(x,0.),Vec2::new(rx,0.),Vec2::new(0.,ry),0.,sweep).unwrap());
            views
        };
        let turn=std::f64::consts::TAU;
        let a=arc(0.,5.,5.,turn);
        for (x,count) in [(2.-1e-10,0),(2.,0),(2.+1e-10,2),(8.-1e-10,2),(8.,0),(8.+1e-10,0)]{
            let b=arc(x,3.,3.,turn);
            let SolverOutcome::Solved(points)=circle_pair_crossings(&a,&b)else{panic!("circle pair was inconclusive");};
            assert_eq!(points.len(),count,"center distance {x}");
            for point in points{
                assert!(((point-p(0.,0.)).hypot()-5.).abs()<1e-12);
                assert!(((point-p(x,0.)).hypot()-3.).abs()<1e-12);
            }
        }
        assert!(matches!(circle_pair_crossings(&a,&arc(4.,3.,2.,turn)),SolverOutcome::Inconclusive));
        assert!(matches!(circle_pair_crossings(&a,&arc(4.,3.,3.,turn/2.)),SolverOutcome::Inconclusive));
    }
    #[test]
    fn typed_strategy_supports_swapped_capabilities_and_all_conic_roots(){
        let mut a=RepresentationSet::default();let mut b=RepresentationSet::default();
        a.insert(AffineParametric{origin:p(0.,0.),direction:Vec2::new(1.,0.)});
        b.insert(ConicEquation::from_ellipse(p(0.,0.),Vec2::new(3.,0.),Vec2::new(0.,2.)).unwrap());
        let solver=IntersectionContribution::typed::<AffineParametric,ConicEquation,_>("test",1,AffineConicSolver);
        for (x,y) in [(&a,&b),(&b,&a)]{
            let SolverOutcome::Solved(mut points)=solver.candidates(x,y)else{panic!("missing conic roots");};
            points.sort_by(|a,b|a.x.total_cmp(&b.x));
            assert!((points[0]-p(-3.,0.)).hypot()<1e-9);
            assert!((points[1]-p(3.,0.)).hypot()<1e-9);
        }
        assert!(matches!(solver.candidates(&a,&a),SolverOutcome::NotApplicable));
    }
    #[test]
    fn normalized_lines_intersect_in_document_coordinates(){
        let a=LineEquation::from_points(p(10.,20.),p(20.,20.)).unwrap();
        let b=LineEquation::from_points(p(16.,10.),p(16.,30.)).unwrap();
        let SolverOutcome::Solved(points)=LineLineSolver.calculate(&a,&b)else{panic!("missing line intersection");};
        assert!((points[0]-p(16.,20.)).hypot()<1e-9);
        assert!(matches!(LineLineSolver.calculate(&a,&a),SolverOutcome::Inconclusive));
    }
    #[test]
    fn cache_does_not_confuse_preview_transform_payload_or_undo(){
        let mut doc=Document::default();
        let id=doc.insert(0,"test",1,serde_json::json!({"x":1})).unwrap();
        let original=doc.object(id).unwrap().clone();
        let mut cache=RepresentationCache::default();
        let mut views=RepresentationSet::default();views.insert(42_u32);let views=Arc::new(views);
        cache.put(&original,0,views.clone());
        assert!(Arc::ptr_eq(&cache.get(&original,0).unwrap(),&views));
        assert!(cache.get(&original,1).is_none());
        let mut moved=original.clone();moved.transform=Transform::translation(p(5.,6.));
        assert!(cache.get(&moved,0).is_none());
        let mut edited=original.clone();edited.payload=Arc::new(serde_json::json!({"x":2}));
        assert!(cache.get(&edited,0).is_none());
        cache.put(&edited,0,Arc::new(RepresentationSet::default()));
        assert!(cache.get(&original,0).is_none());
        cache.remove_object(id);assert!(cache.get(&edited,0).is_none());
    }
    #[test]
    fn nested_composites_use_contributed_primitive_strategies_and_lift_native_parameters()->crate::Result<()>{
        use crate::{CompositeCurve,EllipticArc,Contributions};
        use phenix_plugin::{PluginCatalog,PluginInstance,Registrar,Failure};
        struct MathPlugin;
        impl PluginInstance for MathPlugin{
            fn contribute(&self,r:&mut Registrar)->std::result::Result<(),Failure>{
                r.add(IntersectionContribution::typed::<LineEquation,LineEquation,_>("test.line-line",100,LineLineSolver))?;
                r.add(IntersectionContribution::typed::<AffineParametric,ConicEquation,_>("test.affine-conic",100,AffineConicSolver))
            }
        }
        let mut catalog=PluginCatalog::new();
        let plugin=catalog.register("test.math",|()|Ok(MathPlugin))?;
        let mut set=catalog.instance();set.load(&plugin,())?;
        let c=Contributions::resolve(&set)?;
        let line=|a,b|Box::new(AffineCurve{origin:a,direction_point:b,domain:CurveDomain::UNIT}) as Box<dyn Curve>;
        let arc=EllipticArc::circular(p(10.,5.),5.,-std::f64::consts::FRAC_PI_2,std::f64::consts::PI)?;
        let nested=CompositeCurve::new(vec![line(p(0.,0.),p(10.,0.)),Box::new(arc)],false)?;
        let chain=CompositeCurve::new(vec![Box::new(nested),line(p(10.,10.),p(0.,10.))],false)?;
        let cross=CompositeCurve::new(vec![line(p(13.,-2.),p(13.,6.)),line(p(13.,6.),p(18.,6.))],false)?;
        let t=Transform::default();let a=RepresentationSet::build(&chain,t,&[]);let b=RepresentationSet::build(&cross,t,&[]);
        assert!(a.get::<ConicEquation>().is_none());assert_eq!(a.components.len(),2);
        assert!(a.components[0].components[1].get::<ConicEquation>().is_some());
        // The lower intersection is at (13,1); the other supporting
        // circle root lies outside the first cutter segment.
        let expected=p(13.,1.);
        let u=chain.project(expected,t).unwrap().parameter;
        let v=cross.project(expected,t).unwrap().parameter;
        let hit=optimized_crossing(&c.intersection_solvers,&chain,t,&a,&cross,t,&b,u+0.001,v-0.001,1e-8).ok_or("no specialized composite crossing")?;
        assert!((hit.0-expected).hypot()<1e-8);
        assert!((chain.point_at(hit.1)-expected).hypot()<1e-8);
        assert!((cross.point_at(hit.2)-expected).hypot()<1e-8);
        let swapped=optimized_crossing(&c.intersection_solvers,&cross,t,&b,&chain,t,&a,v,u,1e-8).ok_or("no swapped composite crossing")?;
        assert!((swapped.0-expected).hypot()<1e-8);assert_eq!(hit.3,-swapped.3);
        // An unsupported provider remains outside this optimized path.
        struct Custom;
        impl Curve for Custom{fn point_at(&self,t:f64)->Point{p(13.,-2.+8.*t)}}
        let custom=Custom;let empty=RepresentationSet::build(&custom,t,&[]);
        assert!(optimized_crossing(&c.intersection_solvers,&chain,t,&a,&custom,t,&empty,u,0.375,1e-8).is_none());
        assert!(crate::geometry::refine_curve_crossing(&chain,t,&custom,t,u,0.375,1e-8).is_some());
        Ok(())
    }
    /// Compare the full cached-view dispatch/refinement path against
    /// direct numerical refinement. Timings are observational, while
    /// native coordinate and point parity are hard requirements.
    #[test]
    #[ignore = "observational release-mode intersection benchmark"]
    fn intersection_dispatch_benchmark()->crate::Result<()>{
        use crate::{CompositeCurve,EllipticArc,Contributions};
        use phenix_plugin::{PluginCatalog,PluginInstance,Registrar,Failure};
        use std::{hint::black_box,time::Instant};
        struct MathPlugin;
        impl PluginInstance for MathPlugin{
            fn contribute(&self,r:&mut Registrar)->std::result::Result<(),Failure>{
                r.add(IntersectionContribution::typed::<LineEquation,LineEquation,_>("bench.line-line",100,LineLineSolver))?;
                r.add(IntersectionContribution::typed::<AffineParametric,ConicEquation,_>("bench.affine-conic",100,AffineConicSolver))
            }
        }
        let mut catalog=PluginCatalog::new();
        let plugin=catalog.register("bench.math",|()|Ok(MathPlugin))?;
        let mut set=catalog.instance();set.load(&plugin,())?;
        let contributions=Contributions::resolve(&set)?;
        let line=|a,b|AffineCurve{origin:a,direction_point:b,domain:CurveDomain::UNIT};
        let horizontal=line(p(0.,0.),p(10.,0.));
        let vertical=line(p(5.,-5.),p(5.,5.));
        let ellipse=EllipticArc::circular(p(0.,1.),3.,0.,std::f64::consts::TAU)?;
        let cutter=line(p(0.,-5.),p(0.,5.));
        let arc=EllipticArc::circular(p(10.,5.),5.,-std::f64::consts::FRAC_PI_2,std::f64::consts::PI)?;
        let inner=CompositeCurve::new(vec![Box::new(line(p(0.,0.),p(10.,0.))),Box::new(arc)],false)?;
        let composite=CompositeCurve::new(vec![Box::new(inner),Box::new(line(p(10.,10.),p(0.,10.)))],false)?;
        let cross=line(p(13.,-2.),p(13.,6.));
        let cases:[(&str,&dyn Curve,&dyn Curve,Point);3]=[
            ("line_line",&horizontal,&vertical,p(5.,0.)),
            ("line_circle",&cutter,&ellipse,p(0.,4.)),
            ("nested_composite",&composite,&cross,p(13.,1.)),
        ];
        let t=Transform::default();let error=1e-8;
        const BATCH:usize=256;const REPEATS:usize=7;
        println!("intersection_bench\tcase\tstrategy\titerations_per_batch\tmedian_ns_per_crossing");
        for (name,a,b,expected) in cases{
            let ra=RepresentationSet::build(a,t,&[]);let rb=RepresentationSet::build(b,t,&[]);
            let u=a.project(expected,t).ok_or("missing benchmark seed a")?.parameter;
            let v=b.project(expected,t).ok_or("missing benchmark seed b")?.parameter;
            let seed=|i:usize|{
                let d=(i%17) as f64/16.*0.02-0.01;
                (a.constrain_parameter(u+d),b.constrain_parameter(v-d))
            };
            let run=|optimized:bool,i:usize|{
                let (u,v)=black_box(seed(i));
                let hit=if optimized{
                    optimized_crossing(&contributions.intersection_solvers,a,t,&ra,b,t,&rb,u,v,error)
                }else{crate::geometry::refine_curve_crossing(a,t,b,t,u,v,error)};
                black_box(hit)
            };
            for i in 0..BATCH{
                let x=run(true,i).ok_or("specialized benchmark crossing failed")?;
                let y=run(false,i).ok_or("numerical benchmark crossing failed")?;
                assert!((x.0-expected).hypot()<=error&&(y.0-expected).hypot()<=error);
                assert!((a.point_at(x.1)-a.point_at(y.1)).hypot()<=2.*error);
                assert!((b.point_at(x.2)-b.point_at(y.2)).hypot()<=2.*error);
                assert_eq!(x.3,y.3);
            }
            let mut timings=[Vec::new(),Vec::new()];
            // Alternate order to reduce systematic warm-cache bias.
            for repeat in 0..REPEATS{for index in [repeat%2,1-repeat%2]{
                let start=Instant::now();
                for i in 0..BATCH{assert!(run(index==0,i).is_some());}
                timings[index].push(start.elapsed().as_nanos() as f64/BATCH as f64);
            }}
            for (index,strategy) in ["cached_dispatch","numerical_refinement"].into_iter().enumerate(){
                timings[index].sort_by(f64::total_cmp);
                println!("intersection_bench\t{name}\t{strategy}\t{BATCH}\t{:.1}",timings[index][REPEATS/2]);
            }
        }
        Ok(())
    }
    #[test]
    fn candidate_validation_rejects_untrusted_projection_and_duplicate_roots_are_not_ambiguous(){
        struct BadProjection{distance:f64}
        impl Curve for BadProjection{
            fn point_at(&self,t:f64)->Point{p(t,10.)}
            fn project(&self,q:Point,_:Transform)->Option<crate::Projection>{
                Some(crate::Projection{point:q,distance:self.distance,parameter:0.5})
            }
        }
        let a=AffineCurve{origin:p(0.,0.),direction_point:p(1.,0.),domain:CurveDomain::UNIT};
        let b=AffineCurve{origin:p(0.5,-1.),direction_point:p(0.5,1.),domain:CurveDomain::UNIT};
        let t=Transform::default();let point=p(0.5,0.);
        for distance in [f64::NAN,-1.,0.]{
            assert!(candidate_seeds(&a,t,&BadProjection{distance},t,0.5,0.5,1e-8,vec![point]).is_none());
        }
        assert_eq!(candidate_seeds(&a,t,&b,t,0.5,0.5,1e-8,vec![point,point,p(f64::NAN,0.)]),Some((0.5,0.5)));
        assert!(candidate_seeds(&a,t,&b,t,0.5,0.5,f64::NAN,vec![point]).is_none());
    }
    #[test]
    fn candidate_validation_rejects_points_outside_native_trim(){
        let a=AffineCurve{origin:p(0.,0.),direction_point:p(1.,0.),domain:CurveDomain::UNIT};
        let b=AffineCurve{origin:p(2.,-1.),direction_point:p(2.,1.),domain:CurveDomain::UNIT};
        assert!(candidate_seeds(&a,Transform::default(),&b,Transform::default(),1.,0.5,1e-8,vec![p(2.,0.)]).is_none());
    }
}


#[cfg(test)]
mod cubic_conversion_tests{
    use super::*;
    #[test]
    fn exact_cubic_views_preserve_parameters_derivatives_and_endpoints(){
        for shift in [0.,1e8]{
            let original=CubicBernstein{points:[Point::new(shift+10.,20.),Point::new(shift-20.,80.),Point::new(shift+150.,-40.),Point::new(shift+100.,35.)]};
            let h=CubicHermite::from(original);
            let power=CubicPower::from(original);
            let samples=CubicInterpolation::from(original);
            for restored in [CubicBernstein::from(h),CubicBernstein::from(power),CubicBernstein::from(samples)]{
                for (a,b) in restored.points.into_iter().zip(original.points){assert!((a-b).hypot()<1e-6);}
                for i in 0..=32{
                    let t=i as f64/32.;
                    assert!((restored.at(t)-original.at(t)).hypot()<1e-6);
                    assert!((power.at(t)-original.at(t)).hypot()<1e-6);
                    assert!((power.derivative(t)-original.derivative(t)).hypot()<1e-6);
                }
            }
            assert_eq!(h.start_derivative,original.derivative(0.));
            assert_eq!(h.end_derivative,original.derivative(1.));
        }
    }
}

#[cfg(test)]
mod conversion_registry_tests{
    use super::*;
    use crate::{Contributions,AffineCurve,CurveDomain,CompositeCurve};
    use phenix_plugin::{PluginCatalog,PluginInstance,Registrar,Failure};
    #[derive(Clone,Copy,Debug,PartialEq)] struct Seed(u32);
    #[derive(Clone,Copy,Debug,PartialEq)] struct Mid(u32);
    #[derive(Clone,Copy,Debug,PartialEq)] struct End(u32);
    #[derive(Clone,Copy,Debug,PartialEq)] struct Other(u32);
    struct Math;
    impl PluginInstance for Math{
        fn contribute(&self,r:&mut Registrar)->std::result::Result<(),Failure>{
            // Deliberately register in non-priority order.
            r.add(ConversionContribution::typed::<Seed,End,_>("test.direct-z",10,|s|Some(End(s.0+9))))?;
            r.add(ConversionContribution::typed::<Seed,End,_>("test.direct-a",10,|s|Some(End(s.0+2))))?;
            r.add(ConversionContribution::typed::<Seed,End,_>("test.failure",100,|_|None))?;
            r.add(ConversionContribution::typed::<Seed,Mid,_>("test.mid",10,|s|Some(Mid(s.0+1))))?;
            r.add(ConversionContribution::typed::<Mid,End,_>("test.indirect",200,|s|Some(End(s.0+100))))?;
            r.add(ConversionContribution::typed::<End,Other,_>("test.other",10,|s|Some(Other(s.0+1))))?;
            r.add(ConversionContribution::typed::<Other,Seed,_>("test.cycle",10,|s|Some(Seed(s.0+1000))))?;
            // Use an existing mathematical capability to check derived child views.
            r.add(ConversionContribution::typed::<AffineParametric,Seed,_>("test.affine",10,|_|Some(Seed(7))))
        }
    }
    #[test]
    fn exact_conversion_graph_respects_native_views_route_length_priority_and_cycles()->crate::Result<()>{
        let mut catalog=PluginCatalog::new();
        let plugin=catalog.register("test.math.conversions",|()|Ok(Math))?;
        let mut set=catalog.instance();set.load(&plugin,())?;
        let c=Contributions::resolve(&set)?;
        let mut views=RepresentationSet::default();
        views.insert(Seed(5));views.derive(&c.mathematical_conversions);
        assert_eq!(views.get::<Seed>(),Some(&Seed(5)));
        assert_eq!(views.get::<Mid>(),Some(&Mid(6)));
        assert_eq!(views.get::<End>(),Some(&End(7)));
        assert_eq!(views.get::<Other>(),Some(&Other(8)));
        let mut native=RepresentationSet::default();
        native.insert(Seed(5));native.insert(End(99));native.derive(&c.mathematical_conversions);
        assert_eq!(native.get::<End>(),Some(&End(99)));
        assert_eq!(native.get::<Other>(),Some(&Other(100)));
        let mut indirect=RepresentationSet::default();indirect.insert(Mid(1));
        indirect.derive(&c.mathematical_conversions);
        assert_eq!(indirect.get::<End>(),Some(&End(101)));
        let empty=RepresentationSet::default();assert!(empty.get::<Seed>().is_none());
        let line=AffineCurve{origin:Point::new(0.,0.),direction_point:Point::new(2.,0.),domain:CurveDomain::UNIT};
        let second=AffineCurve{origin:Point::new(2.,0.),direction_point:Point::new(2.,2.),domain:CurveDomain::UNIT};
        let composite=CompositeCurve::new(vec![Box::new(line),Box::new(second)],false)?;
        let built=RepresentationSet::build(&composite,Transform::default(),&c.mathematical_conversions);
        assert!(built.get::<Seed>().is_none());
        assert_eq!(built.components[0].get::<End>(),Some(&End(9)));
        Ok(())
    }
}

#[cfg(test)]
mod rational_arc_tests{
    use super::*;
    #[test]
    fn exact_rational_arc_preserves_directed_native_coordinates(){
        for shift in [0.,1e8]{
            for sweep in [0.2,std::f64::consts::FRAC_PI_2,4.3,std::f64::consts::TAU,-0.2,-4.3,-std::f64::consts::TAU]{
                // General affine frame including reflection and shear.
                let arc=EllipticArcView::new(Point::new(shift+10.,20.),Vec2::new(40.,12.),Vec2::new(5.,-17.),0.4,sweep).unwrap();
                let rational=arc.rational().unwrap();
                let implicit=arc.supporting_equation().unwrap();
                assert!((1..=4).contains(&rational.pieces().len()));
                for piece in rational.pieces(){
                    let [lo,hi]=piece.native_interval();
                    let weights=piece.weights();
                    assert_eq!(weights[0],1.);assert_eq!(weights[2],1.);
                    assert!(weights[1]>=std::f64::consts::FRAC_1_SQRT_2-1e-14);
                    for i in 0..=32{
                        let u=i as f64/32.;
                        let t=piece.local_to_native(u).unwrap();
                        assert!(t>=lo&&t<=hi);
                        assert!((piece.native_to_local(t).unwrap()-u).abs()<1e-12);
                        let q=piece.at(u).unwrap();
                        assert!((q-arc.at(t)).hypot()<1e-6);
                        assert!(implicit.value(q).abs()<1e-7);
                    }
                }
                for i in 0..=100{
                    let t=i as f64/100.;
                    assert!((rational.at(t).unwrap()-arc.at(t)).hypot()<1e-6);
                }
                assert!(rational.at(-0.1).is_none());
                assert!(rational.at(f64::NAN).is_none());
            }
        }
    }
    #[test]
    fn rational_conversion_is_available_for_nested_arc_snapshots()->crate::Result<()>{
        use crate::{Contributions,CompositeCurve,EllipticArc};
        use phenix_plugin::{PluginCatalog,PluginInstance,Registrar,Failure};
        struct Math;
        impl PluginInstance for Math{
            fn contribute(&self,r:&mut Registrar)->std::result::Result<(),Failure>{
                r.add(ConversionContribution::typed_with_heap_cost::<EllipticArcView,RationalArc,_>("test.rational",100,|arc|{
                    let value=arc.rational()?;let cost=value.heap_bytes();Some((value,cost))
                }))
            }
        }
        let mut catalog=PluginCatalog::new();
        let plugin=catalog.register("test.rational.conversion",|()|Ok(Math))?;
        let mut set=catalog.instance();set.load(&plugin,())?;
        let c=Contributions::resolve(&set)?;
        let arc=EllipticArc::circular(Point::new(1.,2.),10.,0.,std::f64::consts::FRAC_PI_2)?;
        let t=Transform([1.2,0.3,-0.5,0.8,60.,100.]);
        let raw=RepresentationSet::build(&arc,t,&[]);
        assert!(raw.get::<EllipticArcView>().is_some());
        assert!(raw.get::<RationalArc>().is_none());
        let chain=CompositeCurve::new(vec![Box::new(arc)],false)?;
        let views=RepresentationSet::build(&chain,t,&c.mathematical_conversions);
        assert!(views.get::<RationalArc>().is_none());
        let child=&views.components[0];
        let rational=child.get::<RationalArc>().ok_or("missing rational child view")?;
        assert!(child.bytes()>=rational.heap_bytes());
        for i in 0..=20{
            let u=i as f64/20.;
            assert!((rational.at(u).unwrap()-t.apply(arc.point_at(u))).hypot()<1e-10);
        }
        Ok(())
    }
    #[test]
    fn quarter_circle_weights_and_control_polygon_are_exact(){
        let arc=EllipticArcView::new(Point::new(0.,0.),Vec2::new(1.,0.),Vec2::new(0.,1.),0.,std::f64::consts::FRAC_PI_2).unwrap();
        let rational=arc.rational().unwrap();
        let p=&rational.pieces()[0];
        let [a,b,c]=p.controls();
        assert!((a-Point::new(1.,0.)).hypot()<1e-14);
        assert!((b-Point::new(1.,1.)).hypot()<1e-14);
        assert!((c-Point::new(0.,1.)).hypot()<1e-14);
        assert!((p.weights()[1]-std::f64::consts::FRAC_1_SQRT_2).abs()<1e-14);
        let u=0.25;let t=p.local_to_native(u).unwrap();
        assert!((t-u).abs()>1e-3);
        assert!((p.at(u).unwrap()-arc.at(t)).hypot()<1e-14);
        assert!(EllipticArcView::new(Point::new(0.,0.),Vec2::new(1.,0.),Vec2::new(2.,0.),0.,1.).is_none());
    }
}

#[cfg(test)]
mod rational_implicit_tests{
    use super::*;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn assert_on(eq:&ConicEquation,q:Point,tolerance:f64){
        let grad=eq.gradient(q).unwrap().hypot();
        assert!(grad>0.);
        assert!(eq.value(q).abs()/grad<tolerance,"residual at {q:?}: {}",eq.value(q).abs()/grad);
    }
    #[test]
    fn implicitization_supports_ellipse_parabola_hyperbola_and_nonuniform_weights(){
        for shift in [0.,1e8]{
            let points=[p(shift+1.,0.),p(shift+1.,1.),p(shift,1.)];
            for (weights,kind) in [
                ([1.,std::f64::consts::FRAC_1_SQRT_2,1.],-1),
                ([1.,1.,1.],0),
                ([1.,2.,1.],1),
                ([2.,3.,5.],-1),
            ]{
                let rational=RationalQuadratic::new(points,weights).unwrap();
                let eq=rational.supporting_equation().unwrap();
                let [a,b,c,_,_,_]=eq.coefficients();
                let discriminant=b*b-4.*a*c;
                if kind==0{assert!(discriminant.abs()<1e-12);}
                else{assert!(discriminant*(kind as f64)>0.);}
                for i in 0..=100{
                    let t=i as f64/100.;
                    assert_on(&eq,rational.at(t).unwrap(),1e-7);
                }
                // Away from the curve, the implicit equation must not
                // collapse to the identically-zero polynomial.
                assert!(eq.value(points[1]).abs()>1e-5);
            }
        }
    }
    #[test]
    fn rational_arc_supporting_equation_recovers_the_entire_transformed_ellipse(){
        for shift in [0.,1e8]{
            for sweep in [0.2,1.7,-1.7,std::f64::consts::TAU,-std::f64::consts::TAU]{
                let arc=EllipticArcView::new(p(shift+10.,20.),Vec2::new(40.,12.),Vec2::new(5.,-17.),0.4,sweep).unwrap();
                let rational=arc.rational().unwrap();let eq=rational.supporting_equation().unwrap();
                // Check the supporting equation beyond the original trim.
                let full=EllipticArcView::new(arc.center,arc.x,arc.y,arc.start,std::f64::consts::TAU).unwrap();
                for i in 0..=100{
                    let t=i as f64/100.;
                    assert_on(&eq,rational.at(t).unwrap(),1e-5);
                    assert_on(&eq,full.at(t),1e-3);
                }
            }
        }
    }
    #[test]
    fn registry_can_derive_implicit_from_rational_only_provider()->crate::Result<()>{
        use crate::Contributions;
        use phenix_plugin::{PluginCatalog,PluginInstance,Registrar,Failure};
        struct Math;
        impl PluginInstance for Math{
            fn contribute(&self,r:&mut Registrar)->std::result::Result<(),Failure>{
                r.add(ConversionContribution::typed::<RationalQuadratic,ConicEquation,_>("test.rational-implicit",100,|q|q.supporting_equation()))
            }
        }
        let mut catalog=PluginCatalog::new();
        let plugin=catalog.register("test.rational.only",|()|Ok(Math))?;
        let mut set=catalog.instance();set.load(&plugin,())?;
        let c=Contributions::resolve(&set)?;
        let q=RationalQuadratic::new([p(1.,0.),p(1.,1.),p(0.,1.)],[1.,std::f64::consts::FRAC_1_SQRT_2,1.]).unwrap();
        let mut views=RepresentationSet::default();views.insert(q);
        assert!(views.get::<ConicEquation>().is_none());
        views.derive(&c.mathematical_conversions);
        let equation=views.get::<ConicEquation>().ok_or("missing derived conic")?;
        assert_on(equation,p(-1.,0.),1e-12);
        assert_on(equation,q.at(0.3).unwrap(),1e-12);
        let mut degenerate=RepresentationSet::default();
        degenerate.insert(RationalQuadratic::new([p(0.,0.),p(1.,0.),p(2.,0.)],[1.,1.,1.]).unwrap());
        degenerate.derive(&c.mathematical_conversions);
        assert!(degenerate.get::<ConicEquation>().is_none());
        Ok(())
    }
    #[test]
    fn degeneracy_is_not_reported_as_a_conic(){
        let line=RationalQuadratic::new([p(0.,0.),p(1.,0.),p(2.,0.)],[1.,1.,1.]).unwrap();
        assert!(line.supporting_equation().is_none());
        let near=RationalQuadratic::new([p(0.,0.),p(1.,1e-13),p(2.,0.)],[1.,1.,1.]).unwrap();
        assert!(near.supporting_equation().is_none());
        assert!(RationalQuadratic::new([p(0.,0.),p(1.,1.),p(2.,0.)],[1.,0.,1.]).is_none());
        assert!(RationalQuadratic::new([p(0.,0.),p(1.,1.),p(2.,0.)],[1.,f64::NAN,1.]).is_none());
    }
}

#[cfg(test)]
mod analytic_polynomial_tests{
    use super::*;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn circle(center:Point,r:f64)->ConicEquation{
        ConicEquation::from_ellipse(center,Vec2::new(r,0.),Vec2::new(0.,r)).unwrap()
    }
    fn ellipse(center:Point,x:f64,y:f64)->RationalArc{
        EllipticArcView::new(center,Vec2::new(x,0.),Vec2::new(0.,y),0.,std::f64::consts::TAU).unwrap().rational().unwrap()
    }
    #[test]
    fn line_cubic_finds_three_transverse_unit_roots(){
        for shift in [0.,1e8]{
            let line=LineEquation::from_points(p(shift,0.),p(shift+1.,0.)).unwrap();
            let curve=CubicPower{origin:p(shift,-0.08),linear:Vec2::new(1.,0.66),quadratic:Vec2::new(0.,-1.5),cubic:Vec2::new(0.,1.)};
            let SolverOutcome::Solved(hits)=LineCubicSolver.calculate(&line,&curve)else{panic!("missing cubic roots");};
            assert_eq!(hits.len(),3);
            for (hit,t) in hits.into_iter().zip([0.2,0.5,0.8]){
                assert!((hit-p(shift+t,0.)).hypot()<1e-7);
            }
            let coincident=CubicPower{origin:p(shift,0.),linear:Vec2::new(1.,0.),quadratic:Vec2::ZERO,cubic:Vec2::ZERO};
            assert!(matches!(LineCubicSolver.calculate(&line,&coincident),SolverOutcome::Inconclusive));
        }
    }
    #[test]
    fn rational_arcs_find_two_four_and_seam_intersections(){
        let arc=ellipse(p(0.,0.),5.,5.);
        let SolverOutcome::Solved(hits)=RationalArcConicSolver.calculate(&arc,&circle(p(4.,0.),5.))else{panic!("missing circle roots");};
        assert_eq!(hits.len(),2);
        for hit in hits{assert!((hit.x-2.).abs()<1e-8);assert!((hit.y.abs()-21_f64.sqrt()).abs()<1e-8);}
        let eq=ConicEquation::from_ellipse(p(0.,0.),Vec2::new(2.,0.),Vec2::new(0.,3.)).unwrap();
        let SolverOutcome::Solved(hits)=RationalArcConicSolver.calculate(&ellipse(p(0.,0.),3.,2.),&eq)else{panic!("missing ellipse roots");};
        assert_eq!(hits.len(),4);
        for hit in hits{assert!((hit.x.abs()-(36_f64/13.).sqrt()).abs()<1e-8);assert!((hit.y.abs()-hit.x.abs()).abs()<1e-8);}
        let SolverOutcome::Solved(hits)=RationalArcConicSolver.calculate(&arc,&circle(p(5.,5.),5.))else{panic!("missing seam roots");};
        assert_eq!(hits.len(),2);
        assert!(hits.iter().any(|q|(*q-p(5.,0.)).hypot()<1e-8));
        assert!(hits.iter().any(|q|(*q-p(0.,5.)).hypot()<1e-8));
        assert!(matches!(RationalArcConicSolver.calculate(&arc,&circle(p(0.,0.),5.)),SolverOutcome::Inconclusive));
        let trimmed=EllipticArcView::new(p(0.,0.),Vec2::new(5.,0.),Vec2::new(0.,5.),0.,std::f64::consts::FRAC_PI_2).unwrap().rational().unwrap();
        assert!(!trimmed.closed());assert!(arc.closed());
        let SolverOutcome::Solved(hits)=RationalArcConicSolver.calculate(&trimmed,&circle(p(4.,0.),5.))else{panic!("missing trimmed root");};
        assert_eq!(hits.len(),1);assert!(hits[0].y>0.);
        let SolverOutcome::Solved(hits)=RationalArcConicSolver.calculate(&arc,&circle(p(20.,0.),5.))else{panic!("missing disjoint result");};
        assert!(hits.is_empty());
    }
    #[test]
    fn rational_quadratic_uses_its_own_trim_and_symmetric_dispatch(){
        let curve=RationalQuadratic::new([p(1.,0.),p(1.,1.),p(0.,1.)],[1.,std::f64::consts::FRAC_1_SQRT_2,1.]).unwrap();
        let conic=circle(p(1.,1.),1.);
        let mut a=RepresentationSet::default();a.insert(curve);
        let mut b=RepresentationSet::default();b.insert(conic);
        let solver=IntersectionContribution::typed::<RationalQuadratic,ConicEquation,_>("test",1,RationalConicSolver);
        for (x,y) in [(&a,&b),(&b,&a)]{
            let SolverOutcome::Solved(hits)=solver.candidates(x,y)else{panic!("missing rational roots");};
            assert_eq!(hits.len(),2);
            assert!((hits[0]-p(1.,0.)).hypot()<1e-8);
            assert!((hits[1]-p(0.,1.)).hypot()<1e-8);
        }
    }
}

#[cfg(test)]
mod cubic_conic_tests{
    use super::*;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    #[test]
    fn degree_six_cubic_conic_has_six_transverse_roots(){
        for shift in [0.,1e8]{
            let curve=CubicPower{origin:p(shift,-0.08),linear:Vec2::new(1.,0.66),quadratic:Vec2::new(0.,-1.5),cubic:Vec2::new(0.,1.)};
            let equation=ConicEquation::from_ellipse(p(shift+0.5,0.),Vec2::new(100.,0.),Vec2::new(0.,0.004)).unwrap();
            let SolverOutcome::Solved(hits)=CubicConicSolver.calculate(&curve,&equation)else{panic!("missing sextic roots");};
            assert_eq!(hits.len(),6);
            for (hit,sign) in hits.iter().zip([-1.,1.,1.,-1.,-1.,1.]){
                assert!(hit.y*sign>0.);
                assert!(equation.value(*hit).abs()/equation.gradient(*hit).unwrap().hypot()<1e-7);
                assert!(hit.x>=shift&&hit.x<=shift+1.);
            }
            assert!(hits.windows(2).all(|w|w[0].x<w[1].x));
        }
    }
    #[test]
    fn cubic_conic_reuses_lower_degree_solver_and_rejects_tangencies(){
        let line=CubicPower{origin:p(-2.,0.),linear:Vec2::new(4.,0.),quadratic:Vec2::ZERO,cubic:Vec2::ZERO};
        let circle=ConicEquation::from_ellipse(p(0.,0.),Vec2::new(1.,0.),Vec2::new(0.,1.)).unwrap();
        let SolverOutcome::Solved(hits)=CubicConicSolver.calculate(&line,&circle)else{panic!("missing quadratic roots");};
        assert_eq!(hits.len(),2);assert!((hits[0]-p(-1.,0.)).hypot()<1e-9);assert!((hits[1]-p(1.,0.)).hypot()<1e-9);
        let tangent=CubicPower{origin:p(-2.,1.),..line};
        assert!(matches!(CubicConicSolver.calculate(&tangent,&circle),SolverOutcome::Inconclusive));
        let disjoint=CubicPower{origin:p(-2.,2.),..line};
        assert!(matches!(CubicConicSolver.calculate(&disjoint,&circle),SolverOutcome::Solved(h) if h.is_empty()));
    }
}

#[cfg(test)]
mod cubic_cubic_tests{
    use super::*;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    #[test]
    fn cubic_pair_finds_three_transverse_roots_and_is_symmetric(){
        for shift in [0.,1e8]{
            let power=CubicPower{origin:p(shift,-0.08),linear:Vec2::new(1.,0.66),quadratic:Vec2::new(0.,-1.5),cubic:Vec2::new(0.,1.)};
            let a=CubicBernstein::from(power);
            let b=CubicBernstein{points:a.points.map(|q|p(q.x,-q.y))};
            for (x,y) in [(&a,&b),(&b,&a)]{
                let SolverOutcome::Solved(hits)=CubicCubicSolver.calculate(x,y)else{panic!("missing cubic pair roots");};
                assert_eq!(hits.len(),3);
                for (hit,t) in hits.into_iter().zip([0.2,0.5,0.8]){
                    assert!((hit-p(shift+t,0.)).hypot()<1e-7);
                }
            }
            let disjoint=CubicBernstein{points:b.points.map(|q|q+Vec2::new(0.,10.))};
            assert!(matches!(CubicCubicSolver.calculate(&a,&disjoint),SolverOutcome::Solved(h) if h.is_empty()));
            assert!(matches!(CubicCubicSolver.calculate(&a,&a),SolverOutcome::Inconclusive));
            let mut reversed=a.points;reversed.reverse();
            assert!(matches!(CubicCubicSolver.calculate(&a,&CubicBernstein{points:reversed}),SolverOutcome::Inconclusive));
        }
    }
    #[test]
    fn cubic_pair_handles_shared_endpoint_and_rejects_tangent_contact(){
        let a=CubicBernstein{points:[p(0.,0.),p(1.,0.),p(2.,0.),p(3.,0.)]};
        let b=CubicBernstein{points:[p(0.,0.),p(0.,1.),p(0.,2.),p(0.,3.)]};
        let SolverOutcome::Solved(hits)=CubicCubicSolver.calculate(&a,&b)else{panic!("missing endpoint");};
        assert_eq!(hits.len(),1);assert!((hits[0]-p(0.,0.)).hypot()<1e-9);
        let tangent=CubicBernstein{points:[p(0.,0.),p(1.,0.),p(2.,1.),p(3.,1.)]};
        assert!(matches!(CubicCubicSolver.calculate(&a,&tangent),SolverOutcome::Inconclusive));
        assert!(matches!(CubicCubicSolver.calculate(&tangent,&a),SolverOutcome::Inconclusive));
        // A degree-elevated parabola y=(t-0.5)^2 has interior tangent
        // contact with the horizontal segment. Small residuals away
        // from the exact contact must not count as transverse roots.
        let interior=CubicBernstein{points:[p(0.,0.25),p(1.,-1./12.),p(2.,-1./12.),p(3.,0.25)]};
        assert!(matches!(CubicCubicSolver.calculate(&a,&interior),SolverOutcome::Inconclusive));
        assert!(matches!(CubicCubicSolver.calculate(&interior,&a),SolverOutcome::Inconclusive));
    }
}
