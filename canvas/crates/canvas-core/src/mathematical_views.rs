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
}
impl RepresentationSet{
    pub fn insert<T:Any+Send+Sync>(&mut self,value:T){self.insert_with_heap_cost(value,0);}
    /// Include owned heap storage in the cache cost, beyond the inline value.
    pub fn insert_with_heap_cost<T:Any+Send+Sync>(&mut self,value:T,heap_bytes:usize){
        self.views.insert(TypeId::of::<T>(),(Box::new(value),std::mem::size_of::<T>().saturating_add(heap_bytes).saturating_add(64)));
    }
    pub fn get<T:Any+Send+Sync>(&self)->Option<&T>{self.views.get(&TypeId::of::<T>())?.0.downcast_ref()}
    fn bytes(&self)->usize{self.views.values().map(|(_,n)|*n).fold(0usize,usize::saturating_add)}
}

/// Affine supporting parameterization, in document coordinates. Native
/// parameters and trim validation still belong to the originating curve.
#[derive(Clone,Copy,Debug)]
pub struct AffineParametric{pub origin:Point,pub direction:Vec2}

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

/// Convert supporting candidates back into the authoritative native
/// coordinate systems. Validate trim membership, residual and locality.
/// If a candidate is outside the local branch neighborhood, leave the
/// existing bounded Newton refinement responsible for continuation.
pub(crate) fn candidate_seeds(a:&dyn Curve,ta:Transform,b:&dyn Curve,tb:Transform,u:f64,v:f64,error:f64,points:Vec<Point>)->Option<(f64,f64)>{
    let distance=|c:&dyn Curve,seed:f64,t:f64|{
        let d=(seed-t).abs();
        if c.closed(){let d=d.rem_euclid(1.);d.min(1.-d)}else{d}
    };
    let local=|c:&dyn Curve,seed:f64,t:f64|{
        let span=c.domain().max-c.domain().min;
        !span.is_finite()||distance(c,seed,t)<=0.2*span
    };
    let pa=ta.apply(a.point_at(a.constrain_parameter(u)));
    let pb=tb.apply(b.point_at(b.constrain_parameter(v)));
    let mut candidates=Vec::new();
    for p in points{
        let (Some(x),Some(y))=(a.project(p,ta),b.project(p,tb))else{continue;};
        if !a.domain().contains(x.parameter)||!b.domain().contains(y.parameter)||
            x.distance>error||y.distance>error||!local(a,u,x.parameter)||!local(b,v,y.parameter){continue;}
        let score=(p-pa).hypot()+(p-pb).hypot();
        if score.is_finite(){candidates.push((score,x.parameter,y.parameter));}
    }
    candidates.sort_by(|a,b|a.0.total_cmp(&b.0));
    let first=candidates.first()?;
    // Ambiguous supporting roots must not silently choose another branch.
    if candidates.get(1).is_some_and(|x|(x.0-first.0).abs()<=error){return None;}
    Some((first.1,first.2))
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{AffineCurve,CurveDomain,Document};
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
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
    fn candidate_validation_rejects_points_outside_native_trim(){
        let a=AffineCurve{origin:p(0.,0.),direction_point:p(1.,0.),domain:CurveDomain::UNIT};
        let b=AffineCurve{origin:p(2.,-1.),direction_point:p(2.,1.),domain:CurveDomain::UNIT};
        assert!(candidate_seeds(&a,Transform::default(),&b,Transform::default(),1.,0.5,1e-8,vec![p(2.,0.)]).is_none());
    }
}
