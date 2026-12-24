//! Portable, non-destructive clipping of painted strokes. The underlying
//! construction never sees these masks or their render-time subdivisions.
use crate::{PathCommand,Point,Result,Transform};
use kurbo::{CubicBez,ParamCurve};
use serde::{Deserialize,Serialize};

type Interval=(f64,f64);
fn dot(a:Point,b:Point)->f64{a.x*b.x+a.y*b.y}
fn sub(a:Point,b:Point)->Point{Point::new(a.x-b.x,a.y-b.y)}
fn slab(origin:f64,delta:f64,lo:f64,hi:f64)->Option<Interval>{
    if delta.abs()<1e-12{return (origin>=lo&&origin<=hi).then_some((0.,1.));}
    let a=(lo-origin)/delta;let b=(hi-origin)/delta;
    let l=a.min(b).max(0.);let h=a.max(b).min(1.);
    (l<=h).then_some((l,h))
}
fn disk(a:Point,d:Point,c:Point,r:f64)->Option<Interval>{
    let q=sub(a,c);let aa=dot(d,d);let cc=dot(q,q)-r*r;
    if aa<1e-24{return (cc<=0.).then_some((0.,1.));}
    let bb=dot(q,d);let discriminant=bb*bb-aa*cc;
    if discriminant<0.{return None;}
    let root=discriminant.sqrt();
    let l=((-bb-root)/aa).max(0.);let h=((-bb+root)/aa).min(1.);
    (l<=h).then_some((l,h))
}
pub(crate) fn capsule(a:Point,b:Point,c:Point,e:Point,r:f64)->Option<Interval>{
    // A capsule is convex: the intervals from its rectangle and endpoint
    // disks form one continuous interval on the candidate line.
    if a.x.min(b.x)>c.x.max(e.x)+r||a.x.max(b.x)<c.x.min(e.x)-r
        ||a.y.min(b.y)>c.y.max(e.y)+r||a.y.max(b.y)<c.y.min(e.y)-r{return None;}
    let d=sub(b,a);let axis=sub(e,c);let len=axis.x.hypot(axis.y);
    if len<1e-12{return disk(a,d,c,r);}
    let u=Point::new(axis.x/len,axis.y/len);let n=Point::new(-u.y,u.x);
    let q=sub(a,c);
    let middle=slab(dot(q,u),dot(d,u),0.,len).zip(slab(dot(q,n),dot(d,n),-r,r))
        .and_then(|(x,y)|{let l=x.0.max(y.0);let h=x.1.min(y.1);(l<=h).then_some((l,h))});
    [disk(a,d,c,r),middle,disk(a,d,e,r)].into_iter().flatten()
        .reduce(|x,y|(x.0.min(y.0),x.1.max(y.1)))
}
pub fn swept_capsule_intervals(a:Point,b:Point,sweep:&[Point],radius:f64)->Vec<Interval>{
    if sweep.len()==1{return capsule(a,b,sweep[0],sweep[0],radius).into_iter().collect();}
    let mut cuts:Vec<_>=sweep.windows(2).filter_map(|w|capsule(a,b,w[0],w[1],radius)).collect();
    cuts.sort_by(|a,b|a.0.total_cmp(&b.0));
    let mut merged:Vec<Interval>=vec![];
    for cut in cuts{
        if let Some(last)=merged.last_mut().filter(|x|cut.0<=x.1+1e-10){last.1=last.1.max(cut.1);}
        else{merged.push(cut);}
    }
    merged
}
/// An eraser sweep in the object's original local metric. No document IDs,
/// and therefore no links to remap when an outline is copied.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct OutlineErasePass{
    metric:Transform,
    sweep:Vec<Point>,
    radius:f64,
}
impl OutlineErasePass{
    pub(crate) fn validate(&self)->Result<()>{
        if self.sweep.is_empty()||self.sweep.len()>16_384||
            self.sweep.iter().any(|p|!p.x.is_finite()||!p.y.is_finite())||
            !self.radius.is_finite()||self.radius<=0.||self.metric.inverse().is_none(){
            return Err("invalid outline erasure".into());
        }
        Ok(())
    }
    pub(crate) fn capture(world:Transform,points:&[Point],radius:f64)->Result<Self>{
        let mut metric=world;metric.0[4]=0.;metric.0[5]=0.;
        let offset=kurbo::Vec2::new(world.0[4],world.0[5]);
        let mut sweep:Vec<Point>=Vec::with_capacity(points.len().min(16384));
        // Keep the endpoint of a run of collinear segments. A reversal is
        // significant and remains in the sweep.
        for point in points.iter().map(|&p|p-offset){
            if sweep.last()==Some(&point){continue;}
            if sweep.len()>=2{
                let n=sweep.len()-1;
                let (a,b)=(sweep[n]-sweep[n-1],point-sweep[n]);
                if a.cross(b).abs()<=1e-8 && a.dot(b)>=0.{sweep[n]=point;continue;}
            }
            sweep.push(point);
        }
        let pass=Self{metric,sweep,radius};
        pass.validate()?;Ok(pass)
    }
    pub(crate) fn append(&mut self,mut next:Self)->bool{
        if self.metric!=next.metric||self.radius!=next.radius||self.sweep.last()!=next.sweep.first()||
            self.sweep.len()+next.sweep.len()>16_384{return false;}
        self.sweep.extend(next.sweep.drain(1..));
        true
    }
    pub(crate) fn sample_count(&self)->usize{self.sweep.len()}
    pub(crate) fn is_extension_of(&self,old:&Self)->bool{
        self.metric==old.metric&&self.radius==old.radius&&self.sweep.starts_with(&old.sweep)
    }
    fn bounds(&self,pad:f64)->[f64;4]{
        self.sweep.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|b,p|
            [b[0].min(p.x-pad),b[1].min(p.y-pad),b[2].max(p.x+pad),b[3].max(p.y+pad)])
    }
    fn pad(&self,width:f64)->f64{
        let [a,b,c,d,_,_]=self.metric.0;
        let (x,y,z)=(a*a+b*b,c*c+d*d,a*c+b*d);
        let scale=((x+y+((x-y).powi(2)+4.*z*z).sqrt())/2.).sqrt();
        self.radius+width*scale/2.
    }
}

fn gaps(mut cuts:Vec<Interval>)->Vec<Interval>{
    cuts.sort_by(|a,b|a.0.total_cmp(&b.0));
    let mut keep=vec![]; let mut start=0.;
    for (a,b) in cuts{
        if a>start+1e-9{keep.push((start,a));}
        start=start.max(b);
    }
    if start<1.-1e-9{keep.push((start,1.));}
    keep
}

fn cut_cubic(c:CubicBez,t0:f64,t1:f64,depth:u8,cut:&OutlineErasePass,pad:f64,bounds:[f64;4],out:&mut Vec<Interval>){
    let hull=[c.p0,c.p1,c.p2,c.p3];
    if hull.iter().all(|p|p.x<bounds[0])||hull.iter().all(|p|p.x>bounds[2])||
       hull.iter().all(|p|p.y<bounds[1])||hull.iter().all(|p|p.y>bounds[3]){return;}
    let axis=c.p3-c.p0;
    let size=axis.hypot2();
    let distance=|p:Point|{
        let v=p-c.p0;
        if size<=1e-20{v.hypot()}
        else{(v-axis*(v.dot(axis)/size).clamp(0.,1.)).hypot()}
    };
    if depth<12&&distance(c.p1).max(distance(c.p2))>0.15{
        let (left,right)=c.subdivide();let m=(t0+t1)/2.;
        cut_cubic(left,t0,m,depth+1,cut,pad,bounds,out);
        cut_cubic(right,m,t1,depth+1,cut,pad,bounds,out);
        return;
    }
    out.extend(swept_capsule_intervals(c.p0,c.p3,&cut.sweep,pad).into_iter()
        .map(|(a,b)|(t0+(t1-t0)*a,t0+(t1-t0)*b)));
}

/// The split replaces only the erased ranges. Untouched cubic spans are
/// emitted as cubics, and outlines keep their original paint and dash phase.
pub(crate) fn clip_outline(commands:&[PathCommand],width:f64,passes:&[OutlineErasePass])->Option<Vec<PathCommand>>{
    if passes.is_empty(){return None;}
    use PathCommand::*;
    let passes:Vec<_>=passes.iter().map(|pass|{
        let pad=pass.pad(width);
        (pass,pad,pass.bounds(pad))
    }).collect();
    let mut out=vec![];
    let mut at=Point::ZERO;
    let mut start=Point::ZERO;
    let mut connected=false;
    let mut subpath_cut=false;
    let mut changed=false;
    for command in commands.iter().cloned(){
        let (end,cubic,close)=match command{
            Move(p)=>{at=p;start=p;connected=false;subpath_cut=false;continue;}
            Line(p)=>(p,None,false),
            Cubic(b,c,p)=>(p,Some(CubicBez::new(at,b,c,p)),false),
            Close=>(start,None,true),
        };
        let mut cuts=vec![];
        for &(pass,pad,bounds) in &passes{
            let f=|p|pass.metric.apply(p);
            if let Some(c)=cubic{
                cut_cubic(CubicBez::new(f(c.p0),f(c.p1),f(c.p2),f(c.p3)),0.,1.,0,pass,pad,bounds,&mut cuts);
            }else{
                cuts.extend(swept_capsule_intervals(f(at),f(end),&pass.sweep,pad));
            }
        }
        let untouched=cuts.is_empty();
        changed|=!untouched;subpath_cut|=!untouched;
        let retained=gaps(cuts);
        if close&&!subpath_cut&&connected{
            out.push(Close);
        }else{
            for (lo,hi) in retained.iter().copied(){
                let from=at.lerp(end,lo);
                if let Some(c)=cubic{
                    let span=c.subsegment(lo..hi);
                    if !connected||lo>0.{out.push(Move(span.p0));}
                    out.push(Cubic(span.p1,span.p2,span.p3));
                }else{
                    if !connected||lo>0.{out.push(Move(from));}
                    out.push(Line(at.lerp(end,hi)));
                }
                connected=hi==1.;
            }
            if retained.is_empty()||retained.last().is_some_and(|(_,hi)|*hi<1.){connected=false;}
        }
        at=end;
    }
    changed.then_some(out)
}
