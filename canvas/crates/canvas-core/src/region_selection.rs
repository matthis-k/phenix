//! Shared gesture selection over a subdivided construction arrangement.
//! Geometry providers own curve mathematics. An arrangement producer supplies
//! intersections, stable edge identities and bounded-error samples. Samples
//! are for interaction only: a selected span retains native curve parameters.
use crate::{Point,Result};
use serde::{Deserialize,Serialize};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct CurveSpan{
    pub object_id:u64,
    pub feature:String,
    /// Unwrapped native parameters; a closed curve may cross its seam.
    pub start:f64,
    pub end:f64,
}
#[derive(Clone,Debug)]
pub struct ArrangementEdge{
    pub span:CurveSpan,
    pub vertices:[usize;2],
    /// In increasing traversal order from vertices[0] to vertices[1].
    pub samples:Vec<Point>,
}
#[derive(Clone,Debug)]
pub struct ArrangementFace{
    /// Outer boundary followed by zero or more holes. Ring orientation is
    /// irrelevant to hit testing; all edges are implicitly closed.
    pub rings:Vec<Vec<Point>>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum RegionSelectionMode{Replace,Add,Subtract,Toggle}
pub fn apply_region_selection(selection:&mut BTreeSet<usize>,hits:&BTreeSet<usize>,mode:RegionSelectionMode){
    match mode{
        RegionSelectionMode::Replace=>selection.clone_from(hits),
        RegionSelectionMode::Add=>selection.extend(hits),
        RegionSelectionMode::Subtract=>selection.retain(|i|!hits.contains(i)),
        RegionSelectionMode::Toggle=>for &i in hits{if !selection.remove(&i){selection.insert(i);}},
    }
}
fn finite(p:Point)->bool{p.x.is_finite()&&p.y.is_finite()}
fn cross(a:kurbo::Vec2,b:kurbo::Vec2)->f64{a.x*b.y-a.y*b.x}
fn project(p:Point,a:Point,b:Point)->(f64,f64){
    let d=b-a;let n=d.hypot2();
    let t=if n>0.{((p-a).dot(d)/n).clamp(0.,1.)}else{0.};
    ((p-(a+d*t)).hypot(),t)
}
fn contains_strict(ring:&[Point],p:Point)->bool{
    let mut inside=false;
    for (&a,&b) in ring.iter().zip(ring.iter().cycle().skip(1)){
        if project(p,a,b).0<=1e-8{return false;}
        if (a.y>p.y)!=(b.y>p.y)&&p.x<(b.x-a.x)*(p.y-a.y)/(b.y-a.y)+a.x{inside=!inside;}
    }
    inside
}
impl ArrangementFace{
    fn contains(&self,p:Point)->bool{
        // Hole boundaries are not part of either open face interior.
        self.rings.first().is_some_and(|r|contains_strict(r,p))
            &&!self.rings.iter().skip(1).any(|r|contains_strict(r,p)||
                r.iter().zip(r.iter().cycle().skip(1)).any(|(&a,&b)|project(p,a,b).0<=1e-8))
    }
    fn traversed(&self,a:Point,b:Point)->bool{
        if self.contains(a)||self.contains(b){return true;}
        let d=b-a;if d.hypot2()==0.{return false;}
        let mut cuts=vec![0.,1.];
        // Test open intervals of the gesture, not only sampled positions.
        // This finds thin regions between two sparse pointer observations
        // and excludes touching a corner or following a boundary.
        for ring in &self.rings{
            for (&p,&q) in ring.iter().zip(ring.iter().cycle().skip(1)){
                let e=q-p;let det=cross(d,e);
                if det.abs()<=1e-12*d.hypot()*e.hypot(){continue;}
                let t=cross(p-a,e)/det;let u=cross(p-a,d)/det;
                if (0. ..=1.).contains(&t)&&(0. ..=1.).contains(&u){cuts.push(t);}
            }
        }
        cuts.sort_by(f64::total_cmp);cuts.dedup_by(|a,b|(*a-*b).abs()<1e-10);
        cuts.windows(2).any(|w|self.contains(a+d*((w[0]+w[1])*0.5)))
    }
}
/// Return each crossed face once. An empty stroke selects nothing.
pub fn trace_area_faces(faces:&[ArrangementFace],stroke:&[Point])->Result<BTreeSet<usize>>{
    if stroke.iter().any(|&p|!finite(p)){return Err("non-finite region gesture".into());}
    let mut hits=BTreeSet::new();
    for (i,face) in faces.iter().enumerate(){
        if face.rings.is_empty()||face.rings.iter().any(|r|r.len()<3||r.iter().any(|&p|!finite(p))){
            return Err("invalid arrangement face".into());
        }
        if stroke.first().is_some_and(|&p|face.contains(p))||stroke.windows(2).any(|p|face.traversed(p[0],p[1])){hits.insert(i);}
    }
    Ok(hits)
}
#[derive(Clone,Copy,Debug)]
struct Observation{point:Point,direction:kurbo::Vec2}
fn observations(stroke:&[Point],step:f64)->Result<Vec<Observation>>{
    let mut out=vec![];
    if stroke.iter().any(|&p|!finite(p)){return Err("non-finite guide gesture".into());}
    if stroke.len()==1{out.push(Observation{point:stroke[0],direction:kurbo::Vec2::ZERO});return Ok(out);}
    for w in stroke.windows(2){
        let d=w[1]-w[0];let len=d.hypot();
        if !len.is_finite(){return Err("invalid guide gesture extent".into());}
        if len<=1e-10{continue;}
        let count=(len/step).ceil().max(1.);
        if count>16384.||out.len()+count as usize>16384{return Err("guide gesture exceeds work limit".into());}
        let n=count as usize;
        for i in 0..n{out.push(Observation{point:w[0]+d*((i as f64+0.5)/n as f64),direction:d/len});}
    }
    if out.is_empty(){if let Some(&p)=stroke.first(){out.push(Observation{point:p,direction:kurbo::Vec2::ZERO});}}
    Ok(out)
}
fn edge_cost(edge:&ArrangementEdge,o:Observation,tolerance:f64)->Option<f64>{
    let mut best=f64::INFINITY;
    for w in edge.samples.windows(2){
        let d=w[1]-w[0];let len=d.hypot();
        if len<=1e-12{continue;}
        let (distance,_)=project(o.point,w[0],w[1]);
        if distance>tolerance{continue;}
        let direction=if o.direction.hypot2()==0.{0.}else{1.-(o.direction.dot(d/len)).abs().min(1.)};
        // Direction helps disambiguate crossings; distance is still
        // dominant and allows imperfect hand-drawn gestures.
        best=best.min((distance/tolerance).powi(2)+0.8*direction);
    }
    best.is_finite().then_some(best)
}
fn transition(a:&ArrangementEdge,b:&ArrangementEdge,at:Point,tolerance:f64)->Option<f64>{
    for (i,v) in a.vertices.iter().enumerate(){
        if b.vertices.contains(v){
            let point=if i==0{a.samples[0]}else{*a.samples.last()?};
            let distance=(point-at).hypot()/tolerance;
            if distance<=2.{return Some(0.20+0.15*distance);}
        }
    }
    None
}
#[derive(Clone,Copy)]
struct State{cost:f64,previous:Option<usize>}
/// Viterbi-style best connected guide fit. Gaps are explicit; the gesture
/// may leave a guide and resume elsewhere, but cannot jump between nearby
/// unrelated curves without paying the gap cost. The output preserves
/// traversal order (including reversals); selection combines it as a set.
/// The bounded candidate beam keeps ambiguous crossings deterministic.
pub fn trace_curve_segments(edges:&[ArrangementEdge],stroke:&[Point],tolerance:f64)->Result<Vec<usize>>{
    if !tolerance.is_finite()||tolerance<=0.{return Err("invalid guide tolerance".into());}
    if edges.iter().any(|e|e.samples.len()<2||e.samples.iter().any(|&p|!finite(p))||
        !e.span.start.is_finite()||!e.span.end.is_finite()||e.span.start==e.span.end){
        return Err("invalid arrangement edge".into());
    }
    let obs=observations(stroke,(tolerance*0.5).max(1e-8))?;
    if obs.is_empty(){return Ok(vec![]);}
    // None is an explicit unmatched observation. Ordered keys give stable
    // tie resolution without depending on provider/hash iteration order.
    let mut layers:Vec<BTreeMap<Option<usize>,State>>=Vec::with_capacity(obs.len());
    for (i,&o) in obs.iter().enumerate(){
        let mut candidates:Vec<_>=edges.iter().enumerate().filter_map(|(j,e)|edge_cost(e,o,tolerance).map(|c|(j,c))).collect();
        candidates.sort_by(|a,b|a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));candidates.truncate(12);
        let mut next=BTreeMap::new();
        for (key,emission) in std::iter::once((None,1.15)).chain(candidates.into_iter().map(|(j,c)|(Some(j),c))){
            let state=if i==0{Some(State{cost:emission,previous:None})}else{
                let at=Point::new((obs[i-1].point.x+o.point.x)*0.5,(obs[i-1].point.y+o.point.y)*0.5);
                layers[i-1].iter().filter_map(|(&prior,s)|{
                    let penalty=match (prior,key){
                        (a,b) if a==b=>0.,
                        (Some(a),Some(b))=>transition(&edges[a],&edges[b],at,tolerance)?,
                        _=>0.65,
                    };
                    Some(State{cost:s.cost+penalty+emission,previous:prior})
                }).min_by(|a,b|a.cost.total_cmp(&b.cost))
            };
            if let Some(state)=state{next.insert(key,state);}
        }
        layers.push(next);
    }
    let mut key=layers.last().unwrap().iter().min_by(|a,b|a.1.cost.total_cmp(&b.1.cost)).unwrap().0.to_owned();
    let mut route=vec![];
    for layer in layers.iter().rev(){
        route.push(key);key=layer[&key].previous;
    }
    route.reverse();route.dedup();
    Ok(route.into_iter().flatten().collect())
}
#[cfg(test)]
mod tests{
    use super::*;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn square(x:f64,y:f64,w:f64)->Vec<Point>{vec![p(x,y),p(x+w,y),p(x+w,y+w),p(x,y+w)]}
    fn edge(id:u64,vertices:[usize;2],a:Point,b:Point)->ArrangementEdge{
        ArrangementEdge{span:CurveSpan{object_id:id,feature:"axis".into(),start:0.,end:1.},vertices,samples:vec![a,b]}
    }
    #[test]fn sparse_drag_collects_all_crossed_faces_and_not_corner_touches(){
        let faces=(0..4).map(|i|ArrangementFace{rings:vec![square(i as f64*10.,0.,10.)]}).collect::<Vec<_>>();
        let hits=trace_area_faces(&faces,&[p(-5.,5.),p(45.,5.)]).unwrap();
        assert_eq!(hits,BTreeSet::from([0,1,2,3]));
        assert!(trace_area_faces(&faces,&[p(-5.,0.),p(45.,0.)]).unwrap().is_empty());
        assert_eq!(trace_area_faces(&faces,&[p(15.,5.)]).unwrap(),BTreeSet::from([1]));
    }
    #[test]fn sparse_area_suffixes_preserve_crossings_and_corner_exclusion(){
        let faces=vec![ArrangementFace{rings:vec![square(0.,0.,10.)]},
            ArrangementFace{rings:vec![square(10.,0.,10.)]},
            ArrangementFace{rings:vec![square(0.,10.,10.)]},
            ArrangementFace{rings:vec![square(10.,10.,10.)]}];
        let stroke=[p(3.,3.),p(10.,10.),p(17.,17.),p(17.,3.)];
        let full=trace_area_faces(&faces,&stroke).unwrap();
        assert_eq!(trace_area_faces(&faces,&stroke[..3]).unwrap(),BTreeSet::from([0,3]));
        let mut cached=trace_area_faces(&faces,&stroke[..1]).unwrap();
        for n in 1..stroke.len(){cached.extend(trace_area_faces(&faces,&stroke[n-1..=n]).unwrap());}
        assert_eq!(cached,full);
        assert_eq!(full,BTreeSet::from([0,1,3]));
    }
    #[test]fn area_holes_and_add_subtract_are_not_ink(){
        let face=ArrangementFace{rings:vec![square(0.,0.,30.),square(10.,10.,10.)]};
        assert!(trace_area_faces(&[face.clone()],&[p(11.,15.),p(19.,15.)]).unwrap().is_empty());
        assert_eq!(trace_area_faces(&[face],&[p(5.,15.),p(25.,15.)]).unwrap(),BTreeSet::from([0]));
        let mut selected=BTreeSet::from([0,1]);
        apply_region_selection(&mut selected,&BTreeSet::from([1,2]),RegionSelectionMode::Add);
        assert_eq!(selected,BTreeSet::from([0,1,2]));
        apply_region_selection(&mut selected,&BTreeSet::from([1]),RegionSelectionMode::Subtract);
        assert_eq!(selected,BTreeSet::from([0,2]));
        apply_region_selection(&mut selected,&BTreeSet::from([0,3]),RegionSelectionMode::Toggle);
        assert_eq!(selected,BTreeSet::from([2,3]));
    }
    #[test]fn rough_trace_follows_direction_at_crossing_and_turns_at_vertex(){
        let edges=vec![edge(1,[0,1],p(0.,0.),p(30.,0.)),edge(1,[1,2],p(30.,0.),p(60.,0.)),
            edge(2,[1,3],p(30.,0.),p(30.,30.)),edge(2,[4,1],p(30.,-30.),p(30.,0.)),
            edge(3,[5,6],p(0.,5.),p(60.,5.))];
        assert_eq!(trace_curve_segments(&edges,&[p(2.,0.8),p(14.,1.2),p(30.,-0.8),p(58.,1.)],4.).unwrap(),vec![0,1]);
        assert_eq!(trace_curve_segments(&edges,&[p(2.,1.),p(24.,0.),p(30.,1.),p(29.,26.)],4.).unwrap(),vec![0,2]);
        assert_eq!(trace_curve_segments(&edges,&[p(2.,0.)],4.).unwrap(),vec![0]);
    }
    #[test]fn curved_samples_keep_native_span_and_reject_unmatched_stroke(){
        let mut arc=edge(9,[0,1],p(20.,0.),p(0.,20.));
        arc.span.feature="circle".into();arc.span.start=0.75;arc.span.end=1.;
        arc.samples=(0..=32).map(|i|{let a=i as f64/32.*std::f64::consts::FRAC_PI_2;p(20.*a.cos(),20.*a.sin())}).collect();
        let edges=[arc];
        assert_eq!(trace_curve_segments(&edges,&[p(20.,1.),p(19.,8.),p(13.,15.),p(1.,20.)],4.).unwrap(),vec![0]);
        assert!(trace_curve_segments(&edges,&[p(40.,40.),p(60.,60.)],4.).unwrap().is_empty());
        assert_eq!(edges[0].span.start,0.75);
    }
}
