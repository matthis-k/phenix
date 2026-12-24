//! Build a local planar arrangement from plugin-provided parametric curves.
//! Polygonal samples seed crossing searches; the curve evaluator refines
//! native parameters. Finite endpoints and clip endpoints are distinct.
//! Proven shared straight boundaries are split and represented once.
//! Unsupported degeneracies must fail rather than create invented faces.
use crate::{Point,Result,Curve,Transform,CurveSpan,ArrangementEdge,ArrangementFace};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug)]
pub struct SampledCurve{
    pub object_id:u64,
    pub feature:String,
    pub samples:Vec<(f64,Point)>,
    pub closed:bool,
    pub clipped:[bool;2],
    /// The provider supplied an exact affine parameterization, not merely
    /// a sequence of chords that happens to look straight at this zoom.
    pub affine:bool,
}
/// Generic adaptive interaction sampling. The evaluator remains the
/// provider's curve; a sampled chord never becomes authoritative geometry.
/// Quarter probes and coarse initial subdivision avoid the common
/// midpoint-only failure on an S-curve or a full closed loop.
pub fn sample_arrangement_curve(object_id:u64,feature:&str,curve:&dyn Curve,transform:Transform,bounds:[f64;4],error:f64)->Result<Option<SampledCurve>>{
    if !error.is_finite()||error<=0.||!bounds.iter().all(|v|v.is_finite())||bounds[0]>=bounds[2]||bounds[1]>=bounds[3]{
        return Err("invalid curve sampling scope".into());
    }
    let domain=curve.domain();
    if !domain.valid(){return Err("invalid arrangement curve domain".into());}
    let (lo,hi,clipped)=if domain.min.is_finite()&&domain.max.is_finite(){
        (domain.min,domain.max,[false;2])
    }else{
        let Some((a,b))=curve.clipped_segment(transform,bounds)else{return Ok(None);};
        let u=curve.project(a,transform).ok_or("unresolved clipped curve endpoint")?.parameter;
        let v=curve.project(b,transform).ok_or("unresolved clipped curve endpoint")?.parameter;
        let lo=u.min(v);let hi=u.max(v);
        (lo,hi,[lo!=domain.min,hi!=domain.max])
    };
    if !lo.is_finite()||!hi.is_finite()||hi<=lo{return Ok(None);}
    let mut views=crate::RepresentationSet::default();
    curve.mathematical_views(transform,&mut views);
    let affine=!curve.closed()&&views.get::<crate::AffineParametric>().is_some();
    let samples=if affine{
        vec![(lo,transform.apply(curve.point_at(lo))),(hi,transform.apply(curve.point_at(hi)))]
    }else{sample_curve_interval(curve,transform,lo,hi,error)?};
    Ok(Some(SampledCurve{object_id,feature:feature.into(),samples,closed:curve.closed(),clipped,affine}))
}
/// Adaptive samples of an oriented native interval, including reversed
/// traversal and unwrapped closed-curve seams.
pub fn sample_curve_interval(curve:&dyn Curve,transform:Transform,lo:f64,hi:f64,error:f64)->Result<Vec<(f64,Point)>>{
    let domain=curve.domain();let span=(hi-lo).abs();
    if !domain.valid()||!lo.is_finite()||!hi.is_finite()||!span.is_finite()||span==0.||
        !error.is_finite()||error<=0.||(!curve.closed()&&(!domain.contains(lo)||!domain.contains(hi))){
        return Err("invalid curve interval sampling".into());
    }
    let at=|u|transform.apply(curve.point_at(curve.constrain_parameter(u)));
    fn distance(p:Point,a:Point,b:Point)->f64{
        let d=b-a;let w=p-a;let n=d.x.hypot(d.y);
        if n==0.{return w.x.hypot(w.y);}
        if !n.is_finite(){return f64::INFINITY;}
        let unit=d/n;let along=w.dot(unit);
        if !along.is_finite(){return f64::INFINITY;}
        if along<=0.{w.x.hypot(w.y)}
        else if along>=n{let v=p-b;v.x.hypot(v.y)}
        else{cross(w,unit).abs()}
    }
    fn refine(at:&impl Fn(f64)->Point,a:(f64,Point),b:(f64,Point),error:f64,depth:u32,out:&mut Vec<(f64,Point)>)->Result<()>{
        if out.len()>=8192{return Err("curve arrangement exceeds sampling budget".into());}
        let step=b.0-a.0;
        let probes=[0.25,0.5,0.75].map(|f|{let t=a.0+step*f;(t,at(t))});
        if !finite(a.1)||!finite(b.1)||probes.iter().any(|(_,p)|!finite(*p)){return Err("non-finite curve sample".into());}
        if probes.iter().all(|(_,p)|distance(*p,a.1,b.1)<=error){
            out.push(b);return Ok(());
        }
        if depth>=16||probes[1].0==a.0||probes[1].0==b.0{
            return Err("curve arrangement sampling did not converge".into());
        }
        refine(at,a,probes[1],error,depth+1,out)?;
        refine(at,probes[1],b,error,depth+1,out)
    }
    // Sample each turn independently even for smooth periodic curves.
    // A fixed number of probes across many revolutions can alias an
    // entire loop into coincident points. Keep the work limit explicit.
    let divisions=if curve.closed(){(span*16.).ceil().max(16.)}else{16.};
    if divisions>=8192.{return Err("curve arrangement exceeds sampling budget".into());}
    let divisions=divisions as usize;
    let low=lo.min(hi);let high=lo.max(hi);
    let mut cuts:Vec<f64>=(1..divisions).map(|i|lo+(hi-lo)*(i as f64/divisions as f64))
        .filter(|u|*u>low&&*u<high).collect();
    let joints=curve.breakpoints();
    if curve.closed(){
        let first=low.floor();let last=high.floor();
        for k in 0..=(last-first) as usize{
            let base=first+k as f64;
            for u in std::iter::once(0.).chain(joints.iter().copied()).filter(|u|*u>=0.&&*u<1.){
                let t=base+u;
                if t>low&&t<high{
                    if cuts.len()>=8191{return Err("curve arrangement exceeds sampling budget".into());}
                    cuts.push(t);
                }
            }
        }
    }else{
        cuts.extend(joints.into_iter().filter(|u|*u>low&&*u<high));
    }
    cuts.sort_by(f64::total_cmp);cuts.dedup();
    if hi<lo{cuts.reverse();}
    // Never reconstruct the requested endpoint by arithmetic: cancellation
    // can otherwise change a short endpoint following a huge interval.
    cuts.push(hi);
    let mut samples=vec![(lo,at(lo))];
    for t in cuts{
        let a=*samples.last().unwrap();
        refine(&at,a,(t,at(t)),error,0,&mut samples)?;
    }
    Ok(samples)
}
#[derive(Clone,Debug)]
pub struct Arrangement{
    pub vertices:Vec<Point>,
    /// True only at artificial viewport clipping endpoints.
    pub clipped_vertices:Vec<bool>,
    pub edges:Vec<ArrangementEdge>,
    /// Closed unit-period source features, supplied by their curve providers.
    /// Never infer periodicity from the numerical range of a span.
    pub periodic_features:BTreeMap<u64,BTreeSet<String>>,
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
enum ChordHit{Cross(f64,f64),Overlap([(f64,f64);2])}
fn chord_hit(a:Chord,b:Chord,eps:f64,affine:bool)->Result<Option<ChordHit>>{
    let d=a.b-a.a;let e=b.b-b.a;
    let len=d.hypot();let other=e.hypot();
    if !len.is_finite()||!other.is_finite()||len<=eps||other<=eps{return Ok(None);}
    let du=d/len;let eu=e/other;let det=cross(du,eu);
    if det.abs()<=1e-10{
        let side=cross(b.a-a.a,du).abs().max(cross(b.b-a.a,du).abs());
        if side<=eps{
            let u=(b.a-a.a).dot(du)/len;let v=(b.b-a.a).dot(du)/len;
            let lo=u.min(v).max(0.);let hi=u.max(v).min(1.);
            if hi-lo>eps/len{
                let scale=[a.a,a.b,b.a,b.b].into_iter().map(|p|p.x.abs().max(p.y.abs())).fold(1.,f64::max);
                let roundoff=(64.*f64::EPSILON*scale).min(eps*0.25);
                if !affine||side>roundoff{return Err("overlapping coincident construction edges".into());}
                let at=|s:f64|(s,((a.a+d*s-b.a).dot(eu)/other).clamp(0.,1.));
                return Ok(Some(ChordHit::Overlap([at(lo),at(hi)])));
            }
        }
        return Ok(None);
    }
    let u=(cross(b.a-a.a,eu)/det)/len;
    let v=(cross(b.a-a.a,du)/det)/other;
    let slack=(eps/len.min(other)).min(0.01);
    Ok((u>=-slack&&u<=1.+slack&&v>=-slack&&v<=1.+slack).then_some(ChordHit::Cross(u.clamp(0.,1.),v.clamp(0.,1.))))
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
    let mut coincident=BTreeSet::new();
    let pair=|a:usize,b:usize|(a.min(b),a.max(b));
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
            let affine=p.curve!=c.curve&&curves[p.curve].affine&&curves[c.curve].affine;
            let Some(hit)=chord_hit(p,c,eps,affine)?else{continue;};
            let seed=|ch:Chord,t:f64|{let s=&curves[ch.curve].samples;s[ch.index].0+(s[ch.index+1].0-s[ch.index].0)*t};
            let (u,v)=match hit{
                ChordHit::Cross(u,v)=>(u,v),
                ChordHit::Overlap(ends)=>{
                    coincident.insert(pair(p.curve,c.curve));
                    for (u,v) in ends{
                        let point=p.a+(p.b-p.a)*u;
                        let at_end=|ch:Chord|[0,1].into_iter().find(|&i|{
                            let curve=&curves[ch.curve];
                            let end=if i==0{curve.samples[0].1}else{curve.samples.last().unwrap().1};
                            (end-point).hypot()<=eps
                        }).map(|i|curves[ch.curve].clipped[i]);
                        let clipped=matches!((at_end(p),at_end(c)),(Some(true),None|Some(true))|(None,Some(true)));
                        cuts[p.curve].push(Cut{t:seed(p,u),p:point,clipped});
                        cuts[c.curve].push(Cut{t:seed(c,v),p:point,clipped});
                    }
                    continue;
                }
            };
            let pu=seed(p,u);let cv=seed(c,v);
            let Some((u,v,point))=refine(p.curve,pu,c.curve,cv)?else{
                return Err(format!("unresolved construction crossing: {}:{} at {:.9} versus {}:{} at {:.9}",
                    curves[p.curve].object_id,curves[p.curve].feature,pu,curves[c.curve].object_id,curves[c.curve].feature,cv).into());
            };
            if !u.is_finite()||!v.is_finite()||!finite(point){return Err("invalid refined crossing".into());}
            for (ch,t) in [(p,u),(c,v)]{
                let s=&curves[ch.curve].samples;
                let lo=s[0].0;let hi=s.last().unwrap().0;
                let t=if curves[ch.curve].closed&&t<lo-1e-8{t+1.}else if curves[ch.curve].closed&&t>hi+1e-8{t-1.}else{t};
                if t<lo-1e-8||t>hi+1e-8{return Err("crossing outside sampled domain".into());}
                cuts[ch.curve].push(Cut{t:t.clamp(lo,hi),p:point,clipped:false});
            }
        }
        active.push(c);
    }
    let mut vertices=vec![];let mut clipped=vec![];let mut edges:Vec<ArrangementEdge>=vec![];
    let mut straight_edges=BTreeMap::<(usize,usize),Vec<(usize,usize)>>::new();
    for (i,(c,mut split)) in curves.iter().zip(cuts).enumerate(){
        split.sort_by(|a,b|a.t.total_cmp(&b.t));
        split.dedup_by(|a,b|(a.t-b.t).abs()<=1e-10&&(a.p-b.p).hypot()<=eps);
        for w in split.windows(2){
            let (a,b)=(w[0],w[1]);if b.t<=a.t{continue;}
            let va=vertex(&mut vertices,&mut clipped,a,eps);let vb=vertex(&mut vertices,&mut clipped,b,eps);
            let mut samples=vec![vertices[va]];
            samples.extend(c.samples.iter().filter(|(t,_)|*t>a.t&&*t<b.t).map(|(_,p)|*p));
            samples.push(vertices[vb]);
            if samples.windows(2).all(|p|(p[1]-p[0]).hypot()<=eps){continue;}
            let edge=ArrangementEdge{span:CurveSpan{object_id:c.object_id,feature:c.feature.clone(),start:a.t,end:b.t},vertices:[va,vb],samples};
            if c.affine{
                let candidates=straight_edges.entry(pair(va,vb)).or_default();
                if let Some((prior,position))=candidates.iter_mut().find(|(prior,_)|coincident.contains(&pair(*prior,i))){
                    // Keep a deterministic, real source for reconciliation;
                    // a duplicate geometric boundary is not a second face.
                    let old=&edges[*position].span;
                    if (c.object_id,c.feature.as_str())<(old.object_id,old.feature.as_str()){
                        edges[*position]=edge;
                        *prior=i;
                    }
                    continue;
                }
                candidates.push((i,edges.len()));
            }
            edges.push(edge);
        }
    }
    let mut periodic_features=BTreeMap::<u64,BTreeSet<String>>::new();
    for c in curves.iter().filter(|c|c.closed){
        periodic_features.entry(c.object_id).or_default().insert(c.feature.clone());
    }
    let mut arrangement=Arrangement{vertices,clipped_vertices:clipped.clone(),edges,periodic_features,faces:vec![],boundaries:vec![]};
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
    /// Cancel oppositely oriented internal half-edges of a face union.
    fn boundary_edges(&self,faces:&BTreeSet<usize>)->Result<BTreeMap<usize,i32>>{
        let mut boundary=BTreeMap::<usize,i32>::new();
        for &face in faces{
            for ring in self.boundaries.get(face).ok_or("unknown arrangement face")?{
                for &edge in ring{
                    *boundary.entry(edge.unsigned_abs() as usize-1).or_default()+=if edge>0{1}else{-1};
                }
            }
        }
        boundary.retain(|_,w|*w!=0);
        if boundary.values().any(|w|w.abs()!=1){return Err("non-manifold area boundary".into());}
        Ok(boundary)
    }
    /// Recover the current arrangement membership of a persistent region.
    /// Subdivision may introduce new cuts; compare native intervals rather
    /// than transient edge indices or rounded coordinates.
    fn covers_edge(&self,s:&CurveSpan,e:&CurveSpan)->bool{
        if s.object_id!=e.object_id||s.feature!=e.feature{return false;}
        let (lo,hi)=(s.start.min(s.end),s.start.max(s.end));
        let (a,b)=(e.start.min(e.end),e.start.max(e.end));
        if ![lo,hi,a,b].iter().all(|v|v.is_finite()){return false;}
        const EPS:f64=1e-8;
        let periodic=self.periodic_features.get(&s.object_id).is_some_and(|names|names.contains(&s.feature));
        if !periodic{return a>=lo-EPS&&b<=hi+EPS;}
        let width=hi-lo;
        if width>1.+EPS{return false;}
        // A whole turn covers every edge regardless of where its seam lies.
        if width>=1.-EPS{return true;}
        // Compare both lifts adjacent to the lower bound. Keep the entire
        // edge in a single lift so a partial arc cannot claim a longer edge.
        let shift=(lo-a).floor();
        [shift,shift+1.].into_iter().any(|k|a+k>=lo-EPS&&b+k<=hi+EPS)
    }
    pub fn relation_edges(&self,relation:&crate::RegionRelation)->BTreeSet<usize>{
        self.edges.iter().enumerate().filter_map(|(i,e)|{
            relation.paths.iter().flat_map(|p|&p.spans)
                .any(|s|self.covers_edge(&s.span,&e.span)).then_some(i)
        }).collect()
    }
    /// Recover face membership via the oriented boundary and the dual
    /// graph. Across an unselected edge both incident faces must agree;
    /// at a selected boundary only the left-hand face is inside.
    pub fn relation_faces(&self,relation:&crate::RegionRelation)->Result<BTreeSet<usize>>{
        let mut boundary=BTreeMap::<usize,i32>::new();
        for (i,e) in self.edges.iter().enumerate(){
            let e=&e.span;
            for s in relation.paths.iter().flat_map(|p|&p.spans).map(|s|&s.span){
                if self.covers_edge(s,e){
                    *boundary.entry(i).or_default()+=if (s.end>s.start)==(e.end>e.start){1}else{-1};
                }
            }
        }
        let mut sides=vec![[None,None];self.edges.len()];
        for (face,rings) in self.boundaries.iter().enumerate(){
            for &h in rings.iter().flatten(){
                let slot=&mut sides[h.unsigned_abs() as usize-1][usize::from(h<0)];
                if slot.replace(face).is_some(){return Err("non-manifold arrangement".into());}
            }
        }
        let mut values=vec![None;self.faces.len()];
        let assign=|values:&mut [Option<bool>],face:Option<usize>,value:bool|->Result<bool>{
            let Some(i)=face else{if value{return Err("region crosses the arrangement exterior".into());}return Ok(false);};
            match values[i]{Some(old) if old!=value=>Err("region boundary changed topology".into()),Some(_)=>Ok(false),None=>{values[i]=Some(value);Ok(true)}}
        };
        let mut adjacent=vec![Vec::<usize>::new();self.faces.len()];
        for (i,[left,right]) in sides.into_iter().enumerate(){
            match boundary.get(&i).copied().unwrap_or(0){
                1=>{assign(&mut values,left,true)?;assign(&mut values,right,false)?;}
                -1=>{assign(&mut values,left,false)?;assign(&mut values,right,true)?;}
                0=>match (left,right){
                    (Some(a),Some(b))=>{adjacent[a].push(b);adjacent[b].push(a);}
                    (Some(a),None)|(None,Some(a))=>{assign(&mut values,Some(a),false)?;}
                    _=>{}
                },
                _=>return Err("non-manifold selected region".into())
            }
        }
        let mut pending:Vec<_>=values.iter().enumerate().filter_map(|(i,v)|v.map(|_|i)).collect();
        while let Some(i)=pending.pop(){
            let value=values[i].unwrap();
            for &j in &adjacent[i]{if assign(&mut values,Some(j),value)?{pending.push(j);}}
        }
        if values.iter().any(Option::is_none){return Err("unresolved region membership".into());}
        let hits:BTreeSet<_>=values.iter().enumerate().filter_map(|(i,v)|(*v==Some(true)).then_some(i)).collect();
        if hits.is_empty(){return Err("region is outside the current arrangement".into());}
        Ok(hits)
    }
    pub fn selected_boundary(&self,faces:&BTreeSet<usize>)->Result<Vec<CurveSpan>>{
        Ok(self.boundary_edges(faces)?.into_iter().map(|(index,winding)|{
            let mut span=self.edges[index].span.clone();
            if winding<0{std::mem::swap(&mut span.start,&mut span.end);}
            span
        }).collect())
    }
    pub fn directed_vertices(&self,edge:i64)->Result<[usize;2]>{
        let index=edge.unsigned_abs().checked_sub(1).ok_or("invalid directed edge")? as usize;
        let mut v=self.edges.get(index).ok_or("unknown directed edge")?.vertices;
        if edge<0{v.swap(0,1);}Ok(v)
    }
    /// Return closed boundary cycles in their original winding. At a
    /// vertex where islands touch, follow the clockwise-most outgoing
    /// selected half-edge from the reverse incoming tangent.
    pub fn selected_area_paths(&self,faces:&BTreeSet<usize>)->Result<Vec<Vec<i64>>>{
        let boundary=self.boundary_edges(faces)?;
        let mut outgoing=BTreeMap::<usize,Vec<i64>>::new();
        let mut remaining=BTreeSet::new();
        for (index,winding) in boundary{
            let h=(index as i64+1)*i64::from(winding);
            outgoing.entry(self.directed_vertices(h)?[0]).or_default().push(h);
            remaining.insert(h);
        }
        let angle=|h:i64|{
            let p=&self.edges[h.unsigned_abs() as usize-1].samples;
            let (a,b)=if h>0{(p[0],p.iter().copied().find(|q|*q!=p[0]).unwrap_or(p[1]))}
                else{let a=*p.last().unwrap();(a,p.iter().rev().copied().find(|q|*q!=a).unwrap_or(p[p.len()-2]))};
            (b.y-a.y).atan2(b.x-a.x)
        };
        let mut paths=vec![];
        while let Some(&first)=remaining.first(){
            let mut h=first;let mut path=vec![];
            loop{
                if !remaining.remove(&h){return Err("area boundary does not form independent cycles".into());}
                path.push(h);
                let end=self.directed_vertices(h)?[1];
                let reverse=angle(-h);
                let next=outgoing.get(&end).ok_or("open area boundary")?.iter().copied()
                    .min_by(|&a,&b|(reverse-angle(a)).rem_euclid(std::f64::consts::TAU)
                        .total_cmp(&(reverse-angle(b)).rem_euclid(std::f64::consts::TAU))).ok_or("open area boundary")?;
                if next==first{break;}h=next;
            }
            paths.push(path);
        }
        Ok(paths)
    }
    /// Decompose an undirected segment selection into maximal chains.
    /// Degree-two loops are closed outlines; at junctions keep separate
    /// paths rather than inventing a traversal or filling a branch.
    pub fn selected_edge_paths(&self,edges:&BTreeSet<usize>)->Result<Vec<(bool,Vec<i64>)>>{
        let mut incident=BTreeMap::<usize,Vec<i64>>::new();
        for &i in edges{
            let e=self.edges.get(i).ok_or("unknown selected segment")?;
            let h=i as i64+1;
            incident.entry(e.vertices[0]).or_default().push(h);
            incident.entry(e.vertices[1]).or_default().push(-h);
        }
        let mut remaining=edges.clone();let mut paths=vec![];
        let starts:Vec<i64>=incident.values().filter(|v|v.len()!=2).flatten().copied().collect();
        let walk=|first:i64,remaining:&mut BTreeSet<usize>|->Result<(bool,Vec<i64>)>{
            let mut h=first;let mut path=vec![];let start=self.directed_vertices(first)?[0];
            loop{
                if !remaining.remove(&(h.unsigned_abs() as usize-1)){return Err("repeated segment".into());}
                path.push(h);let end=self.directed_vertices(h)?[1];
                if end==start&&incident[&end].len()==2{return Ok((true,path));}
                if incident[&end].len()!=2{return Ok((false,path));}
                let Some(next)=incident[&end].iter().copied().find(|&q|remaining.contains(&(q.unsigned_abs() as usize-1)))else{return Ok((false,path));};
                h=next;
            }
        };
        for h in starts{
            if remaining.contains(&(h.unsigned_abs() as usize-1)){paths.push(walk(h,&mut remaining)?);}
        }
        while let Some(&i)=remaining.first(){paths.push(walk(i as i64+1,&mut remaining)?);}
        // Normalize nested closed outline winding for nonzero-fill renderers.
        // A loop's containment depth decides whether it bounds a hole.
        let rings:Vec<Vec<Point>>=paths.iter().map(|(_,p)|{
            let h:Vec<_>=p.iter().map(|&v|2*(v.unsigned_abs() as usize-1)+usize::from(v<0)).collect();
            directed_ring(&self.edges,&h)
        }).collect();
        for (i,(closed,path)) in paths.iter_mut().enumerate(){
            if !*closed{continue;}
            let signed_area=area(&rings[i]);
            if signed_area.abs()<=1e-12{return Err("degenerate closed outline".into());}
            let depth=rings.iter().enumerate().filter(|(j,r)|*j!=i&&area(r).abs()>signed_area.abs()&&inside(r,rings[i][0])).count();
            if (signed_area>0.)!=(depth%2==0){
                path.reverse();for h in path{*h= -*h;}
            }
        }
        Ok(paths)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::trace_area_faces;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn line(id:u64,a:Point,b:Point)->SampledCurve{SampledCurve{object_id:id,feature:"line".into(),samples:vec![(0.,a),(1.,b)],closed:false,clipped:[false;2],affine:true}}
    fn build(curves:&[SampledCurve])->Arrangement{
        build_arrangement(curves,1e-7,|i,u,_j,v|{
            let c=&curves[i];let point=c.samples.windows(2).find(|w|u>=w[0].0&&u<=w[1].0).map(|w|w[0].1+(w[1].1-w[0].1)*((u-w[0].0)/(w[1].0-w[0].0))).unwrap();
            Ok(Some((u,v,point)))
        }).unwrap()
    }
    #[test]fn periodic_region_membership_preserves_unwrapped_and_reversed_spans(){
        use crate::{RegionRelation,RegionPath,RegionSpan};
        let vertices=vec![p(0.,0.),p(10.,0.),p(10.,10.),p(0.,10.),p(0.,0.)];
        let loop_curve=SampledCurve{object_id:1,feature:"loop".into(),samples:vertices.into_iter().enumerate().map(|(i,p)|(i as f64/4.,p)).collect(),closed:true,clipped:[false;2],affine:false};
        let mut a=build(&[loop_curve]);
        assert_eq!(a.faces.len(),1);
        let relation=|start,end|RegionRelation{paths:vec![RegionPath{closed:true,spans:vec![RegionSpan{
            span:CurveSpan{object_id:1,feature:"loop".into(),start,end},crossings:[None,None]
        }]}],error:0.01};
        for start in [-1.25,0.,0.25,1.75]{
            let r=relation(start,start+1.);
            assert_eq!(a.relation_edges(&r),(0..a.edges.len()).collect());
            assert_eq!(a.relation_faces(&r).unwrap(),BTreeSet::from([0]));
        }
        let span=|start,end|CurveSpan{object_id:1,feature:"loop".into(),start,end};
        for (start,end) in [(0.75,1.25),(1.25,0.75),(-0.25,0.25)]{
            let s=span(start,end);
            assert!(a.covers_edge(&s,&span(0.,0.25)));
            assert!(a.covers_edge(&s,&span(0.75,1.)));
            assert!(!a.covers_edge(&s,&span(0.25,0.75)));
            assert!(!a.covers_edge(&s,&span(0.,0.5)));
        }
        // Open/unbounded curves with identical numbers are not periodic.
        a.periodic_features.clear();
        assert!(!a.covers_edge(&span(0.75,1.25),&span(0.,0.25)));
    }
    #[test]fn adaptive_samples_keep_exact_endpoints_and_reject_open_trim_escape(){
        use crate::{AffineCurve,CurveDomain};
        let line=AffineCurve{origin:p(0.,0.),direction_point:p(1.,0.),domain:CurveDomain::LINE};
        let transform=Transform::default();
        for (start,end) in [(-1e16,1.),(1.,-1e16),(0.1,0.3),(0.3,0.1)]{
            let samples=sample_curve_interval(&line,transform,start,end,1e-8).unwrap();
            assert_eq!(samples.first().unwrap().0,start);
            assert_eq!(samples.last().unwrap().0,end);
            assert!(samples.windows(2).all(|w|(w[1].0-w[0].0).signum()==(end-start).signum()&&w[1].0!=w[0].0));
        }
        let bounded=AffineCurve{domain:CurveDomain::UNIT,..line};
        assert!(sample_curve_interval(&bounded,transform,-0.1,0.5,1e-8).is_err());
        assert!(sample_curve_interval(&bounded,transform,1.1,0.5,1e-8).is_err());
    }
    #[test]fn periodic_sampling_does_not_alias_multiple_turns()->Result<()>{
        let curve=crate::EllipticArc::circular(p(0.,0.),1.,0.,std::f64::consts::TAU)?;
        let transform=Transform::default();
        for (start,end) in [(0.125,16.125),(16.125,0.125)]{
            let samples=sample_curve_interval(&curve,transform,start,end,0.01)?;
            assert_eq!(samples.first().unwrap().0,start);
            assert_eq!(samples.last().unwrap().0,end);
            assert!(samples.iter().any(|(t,_)|*t==1.));
            assert!(samples.iter().any(|(_,p)|p.x < -0.99));
            let length:f64=samples.windows(2).map(|w|(w[1].1-w[0].1).hypot()).sum();
            assert!((length-16.*std::f64::consts::TAU).abs()<1.);
        }
        assert!(sample_curve_interval(&curve,transform,0.,1024.,0.01).is_err());
        Ok(())
    }
    #[test]fn crossed_rectangle_produces_four_faces_and_union_cancels_internal_edges(){
        let c=vec![line(1,p(0.,0.),p(20.,0.)),line(2,p(20.,0.),p(20.,20.)),line(3,p(20.,20.),p(0.,20.)),line(4,p(0.,20.),p(0.,0.)),
            line(5,p(10.,-5.),p(10.,25.)),line(6,p(-5.,10.),p(25.,10.))];
        let a=build(&c);assert_eq!(a.faces.len(),4);
        let hit=trace_area_faces(&a.faces,&[p(3.,5.),p(17.,5.)]).unwrap();assert_eq!(hit.len(),2);
        let boundary=a.selected_boundary(&hit).unwrap();assert_eq!(boundary.len(),6);
        assert!(boundary.iter().all(|s|s.object_id!=5));
        let paths=a.selected_area_paths(&hit).unwrap();
        assert_eq!(paths.len(),1);assert_eq!(paths[0].len(),6);
        let edges=paths[0].iter().map(|h|h.unsigned_abs() as usize-1).collect();
        let outlines=a.selected_edge_paths(&edges).unwrap();
        assert_eq!(outlines.len(),1);assert!(outlines[0].0);
        let mut open=edges;open.pop_first();
        assert!(!a.selected_edge_paths(&open).unwrap()[0].0);
    }
    #[test]fn nested_loops_have_a_hole_and_a_separate_inner_face(){
        let mut c=vec![];
        for (id,x,w) in [(1,0.,30.),(2,10.,10.)]{
            let points=[p(x,x),p(x+w,x),p(x+w,x+w),p(x,x+w),p(x,x)];
            c.push(SampledCurve{object_id:id,feature:"loop".into(),samples:points.into_iter().enumerate().map(|(i,p)|(i as f64/4.,p)).collect(),closed:true,clipped:[false;2],affine:false});
        }
        let a=build(&c);assert_eq!(a.faces.len(),2);
        assert_eq!(a.faces.iter().filter(|f|f.rings.len()==2).count(),1);
        assert_eq!(trace_area_faces(&a.faces,&[p(15.,15.)]).unwrap().len(),1);
        assert_eq!(trace_area_faces(&a.faces,&[p(5.,5.)]).unwrap().len(),1);
        assert_eq!(a.selected_boundary(&BTreeSet::from([0,1])).unwrap().len(),1);
        let annulus=a.faces.iter().position(|f|f.rings.len()==2).unwrap();
        assert_eq!(a.selected_area_paths(&BTreeSet::from([annulus])).unwrap().len(),2);
        let outlines=a.selected_edge_paths(&(0..a.edges.len()).collect()).unwrap();
        assert_eq!(outlines.len(),2);assert!(outlines.iter().all(|(closed,_)|*closed));
    }
    #[test]fn overlapping_analytic_circles_and_axis_produce_six_faces(){
        use crate::{AffineCurve,CurveDomain,geometry::refine_curve_crossing};
        struct Circle(Point);
        impl Curve for Circle{
            fn closed(&self)->bool{true}
            fn point_at(&self,t:f64)->Point{
                let a=t*std::f64::consts::TAU;self.0+kurbo::Vec2::new(30.*a.cos(),30.*a.sin())
            }
        }
        let left=Circle(p(-15.,0.));let right=Circle(p(15.,0.));
        let axis=AffineCurve{origin:p(0.,0.),direction_point:p(1.,0.),domain:CurveDomain::LINE};
        let sources:[&dyn Curve;3]=[&left,&right,&axis];let t=Transform::default();
        let sampled:Vec<_>=sources.iter().enumerate().map(|(i,c)|
            sample_arrangement_curve(i as u64+1,"curve",*c,t,[-100.,-100.,100.,100.],0.015).unwrap().unwrap()).collect();
        let a=build_arrangement(&sampled,1e-6,|i,u,j,v|{
            Ok(refine_curve_crossing(sources[i],t,sources[j],t,u,v,1e-8).map(|(p,x,y,_)|{
                (if sources[i].closed(){x+(u-x).round()}else{x},if sources[j].closed(){y+(v-y).round()}else{y},p)
            }))
        }).unwrap();
        assert_eq!(a.faces.len(),6);
        let upper=trace_area_faces(&a.faces,&[p(-35.,-5.),p(35.,-5.)]).unwrap();
        assert_eq!(upper.len(),3);
        assert!(trace_area_faces(&a.faces,&[p(70.,-5.)]).unwrap().is_empty());
        for v in &a.vertices{
            if (v.x.abs()<1e-5)&&(v.y.abs()>1.){
                assert!(((v.x+15.).hypot(v.y)-30.).abs()<1e-6);
                assert!(((v.x-15.).hypot(v.y)-30.).abs()<1e-6);
            }
        }
        let boundary=a.selected_boundary(&upper).unwrap();
        assert!(!boundary.is_empty());
    }
    #[test]fn clipped_open_guides_do_not_create_artificial_faces(){
        let mut a=line(1,p(-10.,0.),p(10.,0.));a.clipped=[true;2];
        let mut b=line(2,p(0.,-10.),p(0.,10.));b.clipped=[true;2];
        let a=build(&[a,b]);assert!(a.faces.is_empty());assert_eq!(a.edges.len(),4);
    }
    #[test]fn coincident_overlap_is_not_an_invented_face(){
        let c=[line(1,p(0.,0.),p(20.,0.)),line(2,p(15.,0.),p(5.,0.))];
        let a=build_arrangement(&c,1e-7,|_,_,_,_|Ok(None)).unwrap();
        assert!(a.faces.is_empty());
        assert_eq!(a.edges.len(),3);
        assert!(a.edges.iter().all(|edge|edge.span.object_id==1));
        let mut unknown=c;
        unknown[1].affine=false;
        assert!(build_arrangement(&unknown,1e-7,|_,_,_,_|Ok(None)).is_err());
        let near=[line(1,p(0.,0.),p(20.,0.)),line(2,p(5.,1e-8),p(15.,1e-8))];
        assert!(build_arrangement(&near,1e-7,|_,_,_,_|Ok(None)).is_err(),
            "sampling tolerance must not turn a real gap into a shared boundary");
    }
}
