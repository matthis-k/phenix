//! Oriented selection geometry, independent of tool, viewport and backend.
use super::*;
use std::sync::Arc;
fn cross(a:Point,b:Point,c:Point)->f64{(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x)}
fn dot(p:Point,d:Point)->f64{p.x*d.x+p.y*d.y}
fn finite(p:Point)->bool{p.x.is_finite()&&p.y.is_finite()}
/// Monotone chain. Collinear points reduce to the two endpoints.
pub fn convex_hull(mut points:Vec<Point>)->Vec<Point>{
    points.retain(|p|finite(*p));
    points.sort_by(|a,b|a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len()<3{return points;}
    let chain=|iter:&mut dyn Iterator<Item=Point>|{
        let mut out:Vec<Point>=vec![];
        for p in iter{
            while out.len()>=2&&cross(out[out.len()-2],out[out.len()-1],p)<=0.{out.pop();}
            out.push(p);
        }
        out.pop();out
    };
    let mut hull=chain(&mut points.iter().copied());
    hull.extend(chain(&mut points.iter().rev().copied()));
    hull
}
fn midpoint(a:Point,b:Point)->Point{Point::new(a.x*0.5+b.x*0.5,a.y*0.5+b.y*0.5)}
// Subdivide control hulls to tighten curve enclosure, never replace them
// with an inscribed polyline. Relative flatness avoids a viewport dependency.
fn cubic_hull(a:Point,b:Point,c:Point,d:Point,depth:u8,out:&mut Vec<Point>){
    let span=(d.x-a.x).hypot(d.y-a.y);
    let deviation=(b.x-a.x-(d.x-a.x)/3.).hypot(b.y-a.y-(d.y-a.y)/3.)
        .max((c.x-a.x-(d.x-a.x)*2./3.).hypot(c.y-a.y-(d.y-a.y)*2./3.));
    if depth>=6||deviation<=0.001*span.max(1.){
        out.extend([a,b,c,d]);return;
    }
    let ab=midpoint(a,b);let bc=midpoint(b,c);let cd=midpoint(c,d);
    let abc=midpoint(ab,bc);let bcd=midpoint(bc,cd);let m=midpoint(abc,bcd);
    cubic_hull(a,ab,abc,m,depth+1,out);cubic_hull(m,bcd,cd,d,depth+1,out);
}
/// A conservative convex footprint of the ordinary portable paint vocabulary.
/// Images and polygonal fills are exact. Curves use subdivided control
/// hulls; stroked paths use a circumscribed round-stroke footprint, matching
/// the canvas's round caps/joins. No raster scan or plugin-specific branch.
pub fn paint_hull(paths:&[Primitive])->Vec<Point>{
    let mut all=vec![];
    for p in paths{
        match p{
            Primitive::Image{rect:[x,y,w,h],..}=>all.extend([Point::new(*x,*y),Point::new(x+w,*y),Point::new(x+w,y+h),Point::new(*x,y+h)]),
            Primitive::Ribbon{sections,..}=>for s in sections{all.extend([s.left,s.right]);},
            Primitive::Path{commands,..}|Primitive::PaintedPath{commands,..}=>{
                let mut points=vec![];let mut last=None;let mut first=None;
                for cmd in commands{
                    match *cmd{
                        PathCommand::Move(p)=>{points.push(p);last=Some(p);first=Some(p);},
                        PathCommand::Line(p)=>{points.push(p);last=Some(p);},
                        PathCommand::Cubic(b,c,d)=>{cubic_hull(last.unwrap_or(d),b,c,d,0,&mut points);last=Some(d);},
                        PathCommand::Close=>last=first,
                    }
                }
                if let Some(s)=match p{Primitive::Path{stroke,..}=>stroke.as_ref().filter(|s|s.width>0.),_=>None}{
                    // Minkowski sum of the centerline hull and an outer
                    // 16-gon of the stroke disk (under 2% radius overhead).
                    let radius=s.width*0.5/(std::f64::consts::PI/16.).cos();
                    // The stroke disk is identical for every hull vertex.
                    // Compute its offsets once rather than evaluating trig
                    // for every vertex of a detailed centerline.
                    let offsets:[Point;16]=std::array::from_fn(|i|{
                        let a=(i as f64+0.5)*std::f64::consts::TAU/16.;
                        Point::new(radius*a.cos(),radius*a.sin())
                    });
                    for p in convex_hull(points){
                        all.extend(offsets.iter().map(|offset|Point::new(p.x+offset.x,p.y+offset.y)));
                    }
                }else{all.extend(points);}
            }
            Primitive::OverlayLabel{..}=>{}
        }
    }
    convex_hull(all)
}
/// Linear rotating-calipers search on a CCW convex hull. Each extremum
/// advances monotonically as edge direction rotates. Tie-break against a
/// preferred object axis so squares don't arbitrarily flip their handles.
pub fn enclosing_frame(hull:&[Point],preferred:Point)->Option<SelectionFrame>{
    let origin=*hull.first()?;
    let preferred_len=preferred.x.hypot(preferred.y);
    let pref=if preferred_len>0.&&preferred_len.is_finite(){Point::new(preferred.x/preferred_len,preferred.y/preferred_len)}else{Point::new(1.,0.)};
    if hull.len()==1{return Some(SelectionFrame{bounds:[0.;4],transform:Transform::axis_frame(origin,pref)?});}
    let points:Vec<_>=hull.iter().map(|p|Point::new(p.x-origin.x,p.y-origin.y)).collect();
    let n=points.len();
    let mut indices=[0usize;4];let mut best:Option<(f64,f64,SelectionFrame)>=None;
    for i in 0..n{
        let a=points[i];let b=points[(i+1)%n];let len=(b.x-a.x).hypot(b.y-a.y);
        if len<=0.||!len.is_finite(){continue;}
        let u=Point::new((b.x-a.x)/len,(b.y-a.y)/len);
        let v=Point::new(-u.y,u.x);
        let dirs=[u,v,Point::new(-u.x,-u.y),Point::new(-v.x,-v.y)];
        for j in 0..4{
            if i==0{
                indices[j]=(0..n).max_by(|a,b|dot(points[*a],dirs[j]).total_cmp(&dot(points[*b],dirs[j]))).unwrap();
            }else{
                for _ in 0..n{
                    let next=(indices[j]+1)%n;
                    if dot(points[next],dirs[j])<=dot(points[indices[j]],dirs[j]){break;}
                    indices[j]=next;
                }
            }
        }
        let b=[-dot(points[indices[2]],dirs[2]),-dot(points[indices[3]],dirs[3]),dot(points[indices[0]],u),dot(points[indices[1]],v)];
        let area=(b[2]-b[0]).max(0.)*(b[3]-b[1]).max(0.);
        if !area.is_finite(){continue;}
        let alignment=dot(u,pref).abs().max(dot(v,pref).abs());
        let (axis,bounds)=if dot(v,pref).abs()>dot(u,pref).abs(){(v,[b[1],-b[2],b[3],-b[0]])}else{(u,b)};
        let (axis,bounds)=if dot(axis,pref)<0.{(Point::new(-axis.x,-axis.y),[-bounds[2],-bounds[3],-bounds[0],-bounds[1]])}else{(axis,bounds)};
        if best.as_ref().is_none_or(|(old,score,_)|area<*old-1e-10*old.abs().max(1.)||((area-*old).abs()<=1e-10*old.abs().max(1.)&&alignment>*score+1e-10)){
            best=Some((area,alignment,SelectionFrame{bounds,transform:Transform::axis_frame(origin,axis)?}));
        }
    }
    let (_,_,mut frame)=best?;
    // Reproject once to guard roundoff in the support walk and axis changes.
    let inv=frame.transform.inverse()?;
    let mut b=[f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY];
    for p in hull{let p=inv.apply(*p);b=[b[0].min(p.x),b[1].min(p.y),b[2].max(p.x),b[3].max(p.y)];}
    frame.bounds=b;Some(frame)
}
const HULL_BYTES:usize=8*1024*1024;
struct HullEntry{object:Object,hull:Arc<Vec<Point>>}
pub(crate) struct HullCache{storage:canvas_render::cache::Cache<u64,HullEntry>}
impl Default for HullCache{
    fn default()->Self{Self{storage:canvas_render::cache::Cache::with_limits(HULL_BYTES,1024)}}
}
impl HullCache{
    pub(crate) fn get(&mut self,o:&Object)->Option<Arc<Vec<Point>>>{
        let e=self.storage.get(&o.id)?;e.object.same_geometry(o).then(||e.hull.clone())
    }
    pub(crate) fn put(&mut self,o:&Object,hull:Arc<Vec<Point>>){
        let bytes=hull.capacity().saturating_mul(std::mem::size_of::<Point>()).saturating_add(std::mem::size_of::<HullEntry>());
        self.storage.put(o.id,HullEntry{object:o.clone(),hull},bytes);
    }
    pub(crate) fn remove(&mut self,id:u64){self.storage.remove(&id);}
}
#[cfg(test)]
mod tests{
    use super::*;
    fn area(f:SelectionFrame)->f64{(f.bounds[2]-f.bounds[0])*(f.bounds[3]-f.bounds[1])}
    #[test]fn rotated_image_and_diagonal_line_are_tight(){
        let p=Primitive::Image{asset:1,rect:[0.,0.,100.,40.]};
        let t=Transform::rotation(0.63);
        let h=convex_hull(paint_hull(&[p]).into_iter().map(|p|t.apply(p)).collect());
        let f=enclosing_frame(&h,t.apply(Point::new(1.,0.))).unwrap();
        assert!((area(f)-4000.).abs()<1e-8);
        let p=Primitive::Path{commands:vec![PathCommand::Move(Point::new(0.,0.)),PathCommand::Line(Point::new(100.,100.))],fill:None,stroke:Some(Stroke{color:Color(0,0,0),width:2.,opacity:1.})};
        let h=paint_hull(&[p]);let f=enclosing_frame(&h,Point::new(1.,0.)).unwrap();
        let width=f.bounds[2]-f.bounds[0];let height=f.bounds[3]-f.bounds[1];
        assert!(width.min(height)<=2.05&&width.min(height)>=2.-1e-8);
        assert!(width.max(height)>141.);
        let h=convex_hull(vec![Point::new(2.,3.),Point::new(10.,11.)]);
        assert!(area(enclosing_frame(&h,Point::new(1.,0.)).unwrap()).abs()<1e-8);
    }
    #[test]fn calipers_match_exhaustive_edge_search(){
        let mut seed=12u64;
        for _ in 0..200{
            let h=convex_hull((0..60).map(|_|{
                seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);let x=(seed>>32) as f64/1e6;
                seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);let y=(seed>>32) as f64/1e7;
                Point::new(x,y)
            }).collect());
            let f=enclosing_frame(&h,Point::new(1.,0.)).unwrap();
            let mut min=f64::INFINITY;
            for i in 0..h.len(){
                let a=h[i];let b=h[(i+1)%h.len()];
                let inv=Transform::axis_frame(a,Point::new(b.x-a.x,b.y-a.y)).unwrap().inverse().unwrap();
                let mut bounds=[f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY];
                for p in &h{let p=inv.apply(*p);bounds=[bounds[0].min(p.x),bounds[1].min(p.y),bounds[2].max(p.x),bounds[3].max(p.y)];}
                min=min.min((bounds[2]-bounds[0])*(bounds[3]-bounds[1]));
            }
            assert!((area(f)-min).abs()<=1e-7*min.max(1.));
        }
    }
}
