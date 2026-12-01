//! Build a local planar arrangement from plugin-provided parametric curves.
//! Polygonal samples seed crossing searches; the curve evaluator refines
//! native parameters. Finite endpoints and clip endpoints are distinct.
//! Unsupported degeneracies must fail rather than create invented faces.
use crate::{Point,Result,CurveSpan,ArrangementEdge,ArrangementFace};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug)]
pub struct SampledCurve{
    pub object_id:u64,
    pub feature:String,
    pub samples:Vec<(f64,Point)>,
    pub closed:bool,
    pub clipped:[bool;2],
}
#[derive(Clone,Debug)]
pub struct Arrangement{
    pub vertices:Vec<Point>,
    pub edges:Vec<ArrangementEdge>,
    pub faces:Vec<ArrangementFace>,
    /// Directed edge indices: positive = forward, negative = reversed;
    /// encode as +/- (index+1). Outer cycle followed by hole cycles.
    pub boundaries:Vec<Vec<Vec<i64>>>,
}
fn cross(a:kurbo::Vec2,b:kurbo::Vec2)->f64{a.x*b.y-a.y*b.x}
fn finite(p:Point)->bool{p.x.is_finite()&&p.y.is_finite()}
fn area(ring:&[Point])->f64{
    let Some(&origin)=ring.first()else{return 0.;};
    ring.iter().zip(ring.iter().cycle().skip(1)).map(|(&a,&b)|cross(a-origin,b-origin)).sum::<f64>()*0.5
}
fn inside(ring:&[Point],p:Point)->bool{
    let mut inside=false;
    for (&a,&b) in ring.iter().zip(ring.iter().cycle().skip(1)){
        if (a.y>p.y)!=(b.y>p.y)&&p.x<(b.x-a.x)*(p.y-a.y)/(b.y-a.y)+a.x{inside=!inside;}
    }
    inside
}
#[derive(Clone,Copy)]
struct Cut{t:f64,p:Point,clipped:bool}
#[derive(Clone,Copy)]
struct Chord{curve:usize,index:usize,a:Point,b:Point}
fn vertex(vertices:&mut Vec<Point>,clipped:&mut Vec<bool>,cut:Cut,eps:f64)->usize{
    if let Some(i)=vertices.iter().position(|&p|(p-cut.p).hypot()<=eps){
        clipped[i]&=cut.clipped;return i;
    }
    let i=vertices.len();vertices.push(cut.p);clipped.push(cut.clipped);i
}
fn chord_hit(a:Chord,b:Chord,eps:f64)->Result<Option<(f64,f64)>>{
    let d=a.b-a.a;let e=b.b-b.a;
    let det=cross(d,e);let len=d.hypot();let other=e.hypot();
    if len<=eps||other<=eps{return Ok(None);}
    if det.abs()<=1e-10*len*other{
        // Collinear overlap is a degenerate arrangement; don't silently
        // build duplicate parallel half-edges with ambiguous topology.
        if cross(b.a-a.a,d).abs()<=eps*len&&cross(b.b-a.a,d).abs()<=eps*len{
            let u=(b.a-a.a).dot(d)/(len*len);let v=(b.b-a.a).dot(d)/(len*len);
            if u.max(v).min(1.)-u.min(v).max(0.)>eps/len{return Err("overlapping coincident construction edges".into());}
        }
        return Ok(None);
    }
    let u=cross(b.a-a.a,e)/det;let v=cross(b.a-a.a,d)/det;
    let slack=(eps/len.min(other)).min(0.01);
    Ok((u>=-slack&&u<=1.+slack&&v>=-slack&&v<=1.+slack).then_some((u.clamp(0.,1.),v.clamp(0.,1.))))
}
/// Build bounded faces and native-parameter spans. The callback refines
/// seed crossings against the actual curves. The caller must report an
/// unresolved crossing rather than committing a false topology.
pub fn build_arrangement(curves:&[SampledCurve],eps:f64,
    mut refine:impl FnMut(usize,f64,usize,f64)->Result<Option<(f64,f64,Point)>>,
)->Result<Arrangement>{
    if !eps.is_finite()||eps<=0.{return Err("invalid arrangement tolerance".into());}
    let mut cuts:Vec<Vec<Cut>>=vec![];
    let mut chords=vec![];
    for (i,c) in curves.iter().enumerate(){
        if c.samples.len()<2||c.samples.iter().any(|(t,p)|!t.is_finite()||!finite(*p))||
            c.samples.windows(2).any(|w|w[0].0>=w[1].0){return Err("invalid sampled curve".into());}
        let (t0,p0)=c.samples[0];let (t1,p1)=*c.samples.last().unwrap();
        if c.closed&&((p0-p1).hypot()>eps||c.clipped[0]||c.clipped[1]){return Err("invalid closed curve seam".into());}
        cuts.push(vec![Cut{t:t0,p:p0,clipped:c.clipped[0]},Cut{t:t1,p:p1,clipped:c.clipped[1]}]);
        for (index,w) in c.samples.windows(2).enumerate(){
            chords.push(Chord{curve:i,index,a:w[0].1,b:w[1].1});
        }
    }
    if chords.len()>32768{return Err("construction arrangement exceeds sample budget".into());}
    // Sweep by x extent, keeping only potentially intersecting chords.
    chords.sort_by(|a,b|a.a.x.min(a.b.x).total_cmp(&b.a.x.min(b.b.x)).then(a.curve.cmp(&b.curve)).then(a.index.cmp(&b.index)));
    let mut active:Vec<Chord>=vec![];let mut comparisons=0usize;
    for c in chords{
        let left=c.a.x.min(c.b.x);
        active.retain(|p|p.a.x.max(p.b.x)+eps>=left);
        for &p in &active{
            comparisons+=1;if comparisons>2_000_000{return Err("construction arrangement exceeds crossing budget".into());}
            if p.a.y.max(p.b.y)+eps<c.a.y.min(c.b.y)||c.a.y.max(c.b.y)+eps<p.a.y.min(p.b.y){continue;}
            if p.curve==c.curve{
                let n=curves[c.curve].samples.len()-1;
                if p.index.abs_diff(c.index)<=1||(curves[c.curve].closed&&p.index.abs_diff(c.index)==n-1){continue;}
            }
            let Some((u,v))=chord_hit(p,c,eps)?else{continue;};
            let seed=|ch:Chord,t:f64|{let s=&curves[ch.curve].samples;s[ch.index].0+(s[ch.index+1].0-s[ch.index].0)*t};
            let Some((u,v,point))=refine(p.curve,seed(p,u),c.curve,seed(c,v))?else{return Err("unresolved construction crossing".into());};
            if !u.is_finite()||!v.is_finite()||!finite(point){return Err("invalid refined crossing".into());}
            for (ch,t) in [(p,u),(c,v)]{
                let s=&curves[ch.curve].samples;
                let lo=s[0].0;let hi=s.last().unwrap().0;
                let t=if curves[ch.curve].closed&&t<lo{t+1.}else{t};
                if t<lo-1e-8||t>hi+1e-8{return Err("crossing outside sampled domain".into());}
                cuts[ch.curve].push(Cut{t:t.clamp(lo,hi),p:point,clipped:false});
            }
        }
        active.push(c);
    }
    let mut vertices=vec![];let mut clipped=vec![];let mut edges=vec![];
    for (c,mut split) in curves.iter().zip(cuts){
        split.sort_by(|a,b|a.t.total_cmp(&b.t));
        split.dedup_by(|a,b|(a.t-b.t).abs()<=1e-10&&(a.p-b.p).hypot()<=eps);
        for w in split.windows(2){
            let (a,b)=(w[0],w[1]);if b.t<=a.t{continue;}
            let va=vertex(&mut vertices,&mut clipped,a,eps);let vb=vertex(&mut vertices,&mut clipped,b,eps);
            let mut samples=vec![vertices[va]];
            samples.extend(c.samples.iter().filter(|(t,_)|*t>a.t&&*t<b.t).map(|(_,p)|*p));
            samples.push(vertices[vb]);
            if samples.windows(2).all(|p|(p[1]-p[0]).hypot()<=eps){continue;}
            edges.push(ArrangementEdge{span:CurveSpan{object_id:c.object_id,feature:c.feature.clone(),start:a.t,end:b.t},vertices:[va,vb],samples});
        }
    }
    let mut arrangement=Arrangement{vertices,edges,faces:vec![],boundaries:vec![]};
    arrangement.extract_faces(&clipped,eps)?;
    Ok(arrangement)
}
fn directed_ring(edges:&[ArrangementEdge],cycle:&[usize])->Vec<Point>{
    let mut ring=vec![];
    for &h in cycle{
        let samples=&edges[h/2].samples;
        if h%2==0{ring.extend(samples.iter().take(samples.len()-1).copied());}
        else{ring.extend(samples.iter().rev().take(samples.len()-1).copied());}
    }
    ring
}
fn signed(cycle:&[usize])->Vec<i64>{cycle.iter().map(|&h|if h%2==0{(h/2+1) as i64}else{-((h/2+1) as i64)}).collect()}
impl Arrangement{
    fn extract_faces(&mut self,clipped:&[bool],eps:f64)->Result<()>{
        let n=self.edges.len()*2;
        let origin=|h:usize|self.edges[h/2].vertices[h%2];
        let angle=|h:usize|{
            let p=&self.edges[h/2].samples;
            let (start,end)=if h%2==0{(p[0],p.iter().copied().find(|q|(*q-p[0]).hypot()>eps).unwrap_or(p[1]))}
                else{let a=*p.last().unwrap();(a,p.iter().rev().copied().find(|q|(*q-a).hypot()>eps).unwrap_or(p[p.len()-2]))};
            (end.y-start.y).atan2(end.x-start.x)
        };
        let mut outgoing=vec![Vec::<usize>::new();self.vertices.len()];
        for h in 0..n{outgoing[origin(h)].push(h);}
        for list in &mut outgoing{list.sort_by(|&a,&b|angle(a).total_cmp(&angle(b)).then(a.cmp(&b)));}
        let mut next=vec![0usize;n];
        for h in 0..n{
            let at=&outgoing[origin(h^1)];
            let i=at.iter().position(|&x|x==h^1).ok_or("missing reverse edge")?;
            next[h]=at[(i+at.len()-1)%at.len()];
        }
        let mut seen=vec![false;n];let mut positive=vec![];let mut negative=vec![];
        for h in 0..n{
            if seen[h]{continue;}
            let mut cycle=vec![];let mut cursor=h;
            loop{
                if seen[cursor]{if cursor!=h{return Err("invalid arrangement cycle".into());}break;}
                seen[cursor]=true;cycle.push(cursor);cursor=next[cursor];
            }
            // Bridges and dangling construction branches do not enclose
            // an area. Cancel reverse pairs within the same face walk.
            let set:BTreeSet<_>=cycle.iter().copied().collect();
            cycle.retain(|h|!set.contains(&(h^1)));
            if cycle.is_empty()||cycle.iter().any(|&h|clipped[origin(h)]){continue;}
            let ring=directed_ring(&self.edges,&cycle);let a=area(&ring);
            if a>eps*eps{positive.push((a,cycle,ring));}
            else if a< -eps*eps{negative.push((-a,cycle,ring));}
        }
        for (_,cycle,ring) in &positive{
            self.faces.push(ArrangementFace{rings:vec![ring.clone()]});
            self.boundaries.push(vec![signed(cycle)]);
        }
        // A disconnected inner loop's negative exterior belongs to the
        // smallest enclosing positive face, not to its own reverse cycle.
        for (a,cycle,ring) in negative{
            let probe=ring[0];
            let owner=positive.iter().enumerate().filter(|(_, (b,_,r))|*b>a+eps*eps&&inside(r,probe))
                .min_by(|(_,x),(_,y)|x.0.total_cmp(&y.0)).map(|(i,_)|i);
            if let Some(i)=owner{self.faces[i].rings.push(ring);self.boundaries[i].push(signed(&cycle));}
        }
        Ok(())
    }
    /// Cancel internal edges when combining faces. Return oriented native
    /// spans, without changing source guides. A later boundary materializer
    /// connects these into rings, including holes and disconnected parts.
    pub fn selected_boundary(&self,faces:&BTreeSet<usize>)->Result<Vec<CurveSpan>>{
        let mut boundary=BTreeMap::<usize,i32>::new();
        for &face in faces{
            for ring in self.boundaries.get(face).ok_or("unknown arrangement face")?{
                for &edge in ring{
                    *boundary.entry(edge.unsigned_abs() as usize-1).or_default()+=if edge>0{1}else{-1};
                }
            }
        }
        let mut spans=vec![];
        for (index,winding) in boundary{
            if winding==0{continue;}
            if winding.abs()!=1{return Err("non-manifold area boundary".into());}
            let mut span=self.edges[index].span.clone();if winding<0{std::mem::swap(&mut span.start,&mut span.end);}
            spans.push(span);
        }
        Ok(spans)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::trace_area_faces;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn line(id:u64,a:Point,b:Point)->SampledCurve{SampledCurve{object_id:id,feature:"line".into(),samples:vec![(0.,a),(1.,b)],closed:false,clipped:[false;2]}}
    fn build(curves:&[SampledCurve])->Arrangement{
        build_arrangement(curves,1e-7,|i,u,_j,v|{
            let c=&curves[i];let point=c.samples.windows(2).find(|w|u>=w[0].0&&u<=w[1].0).map(|w|w[0].1+(w[1].1-w[0].1)*((u-w[0].0)/(w[1].0-w[0].0))).unwrap();
            Ok(Some((u,v,point)))
        }).unwrap()
    }
    #[test]fn crossed_rectangle_produces_four_faces_and_union_cancels_internal_edges(){
        let c=vec![line(1,p(0.,0.),p(20.,0.)),line(2,p(20.,0.),p(20.,20.)),line(3,p(20.,20.),p(0.,20.)),line(4,p(0.,20.),p(0.,0.)),
            line(5,p(10.,-5.),p(10.,25.)),line(6,p(-5.,10.),p(25.,10.))];
        let a=build(&c);assert_eq!(a.faces.len(),4);
        let hit=trace_area_faces(&a.faces,&[p(3.,5.),p(17.,5.)]).unwrap();assert_eq!(hit.len(),2);
        let boundary=a.selected_boundary(&hit).unwrap();assert_eq!(boundary.len(),6);
        assert!(boundary.iter().all(|s|s.object_id!=5));
    }
    #[test]fn nested_loops_have_a_hole_and_a_separate_inner_face(){
        let mut c=vec![];
        for (id,x,w) in [(1,0.,30.),(2,10.,10.)]{
            let points=[p(x,x),p(x+w,x),p(x+w,x+w),p(x,x+w),p(x,x)];
            c.push(SampledCurve{object_id:id,feature:"loop".into(),samples:points.into_iter().enumerate().map(|(i,p)|(i as f64/4.,p)).collect(),closed:true,clipped:[false;2]});
        }
        let a=build(&c);assert_eq!(a.faces.len(),2);
        assert_eq!(a.faces.iter().filter(|f|f.rings.len()==2).count(),1);
        assert_eq!(trace_area_faces(&a.faces,&[p(15.,15.)]).unwrap().len(),1);
        assert_eq!(trace_area_faces(&a.faces,&[p(5.,5.)]).unwrap().len(),1);
        assert_eq!(a.selected_boundary(&BTreeSet::from([0,1])).unwrap().len(),1);
    }
    #[test]fn coincident_overlap_is_not_an_invented_face(){
        let c=[line(1,p(0.,0.),p(20.,0.)),line(2,p(5.,0.),p(15.,0.))];
        assert!(build_arrangement(&c,1e-7,|_,_,_,_|Ok(None)).is_err());
    }
}
