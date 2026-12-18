//! Reusable curve mathematics, independent of semantic shape or tool types.
use crate::{Curve,CurveDomain,Point,Projection,Result,Transform,curve_length,sampled_projection};
use std::f64::consts::TAU;

/// An affine image of a circular arc. Axes are vectors, not endpoints.
/// The parameter is normalized angle; a full turn has a closed unit domain.
#[derive(Clone,Copy,Debug)]
pub struct EllipticArc {
    center:Point,
    x_axis:Point,
    y_axis:Point,
    start:f64,
    sweep:f64,
    support_coordinates:bool,
}
impl EllipticArc {
    pub fn new(center:Point,x_axis:Point,y_axis:Point,start:f64,sweep:f64)->Result<Self>{
        let det=x_axis.x*y_axis.y-x_axis.y*y_axis.x;
        if ![center.x,center.y,x_axis.x,x_axis.y,y_axis.x,y_axis.y,start,sweep,det].iter().all(|v|v.is_finite())
            ||det==0.||sweep==0.||sweep.abs()>TAU{
            return Err("invalid elliptic arc".into());
        }
        Ok(Self{center,x_axis,y_axis,start,sweep,support_coordinates:false})
    }
    pub fn circular(center:Point,radius:f64,start:f64,sweep:f64)->Result<Self>{
        if !radius.is_finite()||radius<=0.{return Err("invalid arc radius".into());}
        Self::new(center,Point::new(radius,0.),Point::new(0.,radius),start,sweep)
    }
    /// Keep a point at its angular location when a trimmed arc's limits move.
    /// Existing full-curve providers continue to use normalized unit coordinates.
    pub fn with_support_coordinates(mut self)->Self{
        self.support_coordinates=true;
        self
    }
    fn world_frame(&self,t:Transform)->(Point,kurbo::Vec2,kurbo::Vec2){
        let [a,b,c,d,_,_]=t.0;
        let v=|p:Point|kurbo::Vec2::new(a*p.x+c*p.y,b*p.x+d*p.y);
        (t.apply(self.center),v(self.x_axis),v(self.y_axis))
    }
    fn circular_radius(x:kurbo::Vec2,y:kurbo::Vec2)->Option<f64>{
        let a=x.hypot();let b=y.hypot();
        (a.is_finite()&&b.is_finite()&&a>0.&&(a-b).abs()<=1e-10*a.max(b)&&x.dot(y).abs()<=1e-10*a*b).then_some(a)
    }
}
impl Curve for EllipticArc{
    fn closed(&self)->bool{self.sweep.abs()==TAU}
    fn capture_coordinate(&self,t:f64)->Option<serde_json::Value>{
        if !CurveDomain::UNIT.contains(t){return None;}
        if !self.support_coordinates{return Some(serde_json::Value::from(t));}
        // Store the exact traversal parameter for unchanged trims. Re-deriving
        // it from a rounded angle ever so slightly moves short-arc samples.
        Some(serde_json::json!({"angle":self.start+self.sweep*t,"t":t,"start":self.start,"sweep":self.sweep}))
    }
    fn resolve_coordinate(&self,coordinate:&serde_json::Value)->Option<f64>{
        if !self.support_coordinates{return coordinate.as_f64().filter(|t|CurveDomain::UNIT.contains(*t));}
        let angle=coordinate.get("angle")?.as_f64()?;
        let t=coordinate.get("t")?.as_f64()?;
        let original_start=coordinate.get("start")?.as_f64()?;
        let original_sweep=coordinate.get("sweep")?.as_f64()?;
        if !CurveDomain::UNIT.contains(t)||!angle.is_finite()||!original_start.is_finite()||!original_sweep.is_finite()||
            (angle-(original_start+original_sweep*t)).abs()>32.*f64::EPSILON*TAU{return None;}
        if original_start==self.start&&original_sweep==self.sweep{return Some(t);}
        let error=32.*f64::EPSILON*TAU;
        let mut offset=((angle-self.start)*self.sweep.signum()).rem_euclid(TAU);
        if TAU-offset<=error{offset=0.;}
        (offset<=self.sweep.abs()+error).then_some((offset/self.sweep.abs()).clamp(0.,1.))
    }
    fn mathematical_views(&self,t:Transform,out:&mut crate::RepresentationSet){
        let (center,x,y)=self.world_frame(t);
        if let Some(arc)=crate::EllipticArcView::new(center,x,y,self.start,self.sweep){out.insert(arc);}
        if let Ok(conic)=crate::ConicEquation::from_ellipse(center,x,y){out.insert(conic);}
    }
    fn implicit_equation(&self,t:Transform)->Option<Box<dyn crate::ImplicitEquation>>{
        let (center,x,y)=self.world_frame(t);
        Some(Box::new(crate::ConicEquation::from_ellipse(center,x,y).ok()?))
    }
    fn point_at(&self,t:f64)->Point{
        let (s,c)=(self.start+self.sweep*t).sin_cos();
        Point::new(self.center.x+self.x_axis.x*c+self.y_axis.x*s,self.center.y+self.x_axis.y*c+self.y_axis.y*s)
    }
    fn derivative(&self,t:f64,transform:Transform)->Option<kurbo::Vec2>{
        let (_,x,y)=self.world_frame(transform);
        let (s,c)=(self.start+self.sweep*t).sin_cos();
        let d=(y*c-x*s)*self.sweep;
        (d.x.is_finite()&&d.y.is_finite()).then_some(d)
    }
    fn arc_length(&self,start:f64,end:f64,t:Transform)->f64{
        let (_,x,y)=self.world_frame(t);
        if let Some(r)=Self::circular_radius(x,y){r*self.sweep.abs()*(end-start).abs()}
        else{curve_length(self,start,end,t)}
    }
    fn project(&self,q:Point,t:Transform)->Option<Projection>{
        let (center,x,y)=self.world_frame(t);
        let Some(r)=Self::circular_radius(x,y)else{return sampled_projection(self,q,t);};
        let delta=q-center;
        let angle=delta.dot(y/r).atan2(delta.dot(x/r));
        let travel=((angle-self.start)*self.sweep.signum()).rem_euclid(TAU);
        let u=travel/self.sweep.abs();
        // An arc's nearest point can be either endpoint; only accept the
        // radial projection when its angle belongs to the directed arc.
        [0.,1.,u].into_iter().filter(|v|CurveDomain::UNIT.contains(*v))
            .map(|v|Projection::new(t.apply(self.point_at(v)),q,if self.closed()&&v==1.{0.}else{v}))
            .filter(|p|p.distance.is_finite()).min_by(|a,b|a.distance.total_cmp(&b.distance).then(a.parameter.total_cmp(&b.parameter)))
    }
}

struct Piece{name:Option<String>,curve:Box<dyn Curve>,start:f64,end:f64}
/// An ordered continuous chain of finite unit-domain curves, exposed as one
/// semantic feature. Child intervals are weighted by their local lengths;
/// the resulting parameter is exact normalized length for constant-speed
/// children (lines and circular arcs), not for arbitrary variable-speed ones.
/// Plugins choose the seam by ordering/splitting their mathematical pieces.
pub struct CompositeCurve{pieces:Vec<Piece>,closed:bool}
impl CompositeCurve{
    pub fn new(curves:Vec<Box<dyn Curve>>,closed:bool)->Result<Self>{
        Self::build(curves.into_iter().map(|curve|(None,curve)).collect(),closed)
    }
    /// Stable names are supplied by the semantic provider, not generated
    /// from order or length. A named zero-length piece is retained as a
    /// collapsed feature but excluded from mathematical decomposition.
    pub fn named(curves:Vec<(String,Box<dyn Curve>)>,closed:bool)->Result<Self>{
        let mut seen=std::collections::BTreeSet::new();
        if curves.iter().any(|(name,_)|name.is_empty()||!seen.insert(name.as_str())){
            return Err("invalid or duplicate composite component name".into());
        }
        Self::build(curves.into_iter().map(|(name,curve)|(Some(name),curve)).collect(),closed)
    }
    fn build(curves:Vec<(Option<String>,Box<dyn Curve>)>,closed:bool)->Result<Self>{
        let mut pieces:Vec<Piece>=Vec::new();let mut total=0.;
        let joins=|a:Point,b:Point|{
            let scale=a.x.abs().max(a.y.abs()).max(b.x.abs()).max(b.y.abs()).max(1.);
            (a-b).hypot()<=1e-9+1e-12*scale
        };
        for (name,curve) in curves{
            if curve.domain()!=CurveDomain::UNIT{return Err("composite needs finite unit-domain pieces".into());}
            let a=curve.point_at(0.);let b=curve.point_at(1.);
            let len=curve.arc_length(0.,1.,Transform::default());
            if ![a.x,a.y,b.x,b.y,len].iter().all(|v|v.is_finite())||len<0.||
                (len==0.&&(name.is_none()||a!=b||curve.point_at(0.5)!=a)){
                return Err("invalid composite piece".into());
            }
            if pieces.last().is_some_and(|p|!joins(p.curve.point_at(1.),a)){
                return Err("disconnected composite pieces".into());
            }
            let end=total+len;
            if !end.is_finite()||(len>0.&&end<=total){return Err("invalid composite length".into());}
            pieces.push(Piece{name,curve,start:total,end});total=end;
        }
        let first=pieces.first().ok_or("empty composite curve")?;
        if closed&&!joins(pieces.last().unwrap().curve.point_at(1.),first.curve.point_at(0.)){
            return Err("open composite seam".into());
        }
        if total<=0.{return Err("empty composite length".into());}
        for piece in &mut pieces{
            let positive=piece.end>piece.start;
            piece.start/=total;piece.end/=total;
            if positive&&piece.end<=piece.start{return Err("composite interval collapsed".into());}
        }
        Ok(Self{pieces,closed})
    }
    fn locate(&self,t:f64)->(&Piece,f64){
        let t=self.constrain_parameter(t);
        let i=self.pieces.partition_point(|p|p.end<=t);
        let p=self.pieces.get(i).filter(|p|p.end>p.start)
            .or_else(||self.pieces.iter().rev().find(|p|p.end>p.start)).expect("validated positive composite length");
        (p,((t-p.start)/(p.end-p.start)).clamp(0.,1.))
    }
    fn length_inside(&self,lo:f64,hi:f64,t:Transform)->f64{
        self.pieces.iter().filter_map(|p|{
            let a=lo.max(p.start);let b=hi.min(p.end);
            (b>a).then(||p.curve.arc_length((a-p.start)/(p.end-p.start),(b-p.start)/(p.end-p.start),t))
        }).sum()
    }
}
impl Curve for CompositeCurve{
    fn closed(&self)->bool{self.closed}
    fn components(&self)->Vec<crate::CurveComponent<'_>>{
        self.pieces.iter().filter(|p|p.end>p.start).map(|p|crate::CurveComponent{curve:p.curve.as_ref(),parent_start:p.start,parent_end:p.end}).collect()
    }
    fn capture_coordinate(&self,t:f64)->Option<serde_json::Value>{
        if !self.domain().contains(t){return None;}
        let (piece,u)=self.locate(t);
        match &piece.name{
            Some(name)=>Some(serde_json::json!({"component":name,"coordinate":piece.curve.capture_coordinate(u)?})),
            None=>Some(serde_json::Value::from(t)),
        }
    }
    fn resolve_coordinate(&self,coordinate:&serde_json::Value)->Option<f64>{
        // A scalar explicitly denotes normalized parent traversal.
        if let Some(t)=coordinate.as_f64(){return self.domain().contains(t).then_some(t);}
        let name=coordinate.get("component")?.as_str()?;
        let piece=self.pieces.iter().find(|p|p.name.as_deref()==Some(name))?;
        let u=piece.curve.resolve_coordinate(coordinate.get("coordinate")?)?;
        if !CurveDomain::UNIT.contains(u){return None;}
        Some(piece.start+(piece.end-piece.start)*u)
    }
    fn resolve_crossing_coordinate(&self,coordinate:&serde_json::Value)->Option<f64>{
        // Unnamed composite coordinates explicitly refer to the current
        // parent traversal. Named coordinates refer to a particular child.
        if let Some(t)=coordinate.as_f64(){return self.domain().contains(t).then_some(t);}
        let name=coordinate.get("component")?.as_str()?;
        let piece=self.pieces.iter().find(|p|p.name.as_deref()==Some(name))?;
        if piece.end<=piece.start{return None;}
        let u=piece.curve.resolve_crossing_coordinate(coordinate.get("coordinate")?)?;
        if !CurveDomain::UNIT.contains(u){return None;}
        let t=piece.start+(piece.end-piece.start)*u;
        self.domain().contains(t).then_some(t)
    }
    fn point_at(&self,t:f64)->Point{let (p,u)=self.locate(t);p.curve.point_at(u)}
    /// Chain rule through the current child interval. At a join use the
    /// same one-sided child as point_at/capture_coordinate, not an average
    /// of unrelated tangents across a sharp corner.
    fn derivative(&self,t:f64,transform:Transform)->Option<kurbo::Vec2>{
        if !t.is_finite(){return None;}
        let (p,u)=self.locate(t);
        let width=p.end-p.start;
        if width<=0.||!width.is_finite(){return None;}
        let d=p.curve.derivative(u,transform)?/width;
        (d.x.is_finite()&&d.y.is_finite()).then_some(d)
    }
    fn breakpoints(&self)->Vec<f64>{
        let mut out=Vec::new();
        for p in self.pieces.iter().filter(|p|p.end>p.start){
            if p.start>0.{out.push(p.start);}
            out.extend(p.curve.breakpoints().into_iter().filter(|u|*u>0.&&*u<1.).map(|u|p.start+(p.end-p.start)*u));
        }
        out.sort_by(f64::total_cmp);out.dedup();out
    }
    fn arc_length(&self,start:f64,end:f64,t:Transform)->f64{
        if !start.is_finite()||!end.is_finite(){return f64::NAN;}
        let lo=start.min(end);let hi=start.max(end);
        if !self.closed{return self.length_inside(lo.clamp(0.,1.),hi.clamp(0.,1.),t);}
        let span=hi-lo;let turns=span.floor();let rest=span-turns;
        let a=lo.rem_euclid(1.);let b=a+rest;
        let full=if turns>0.{turns*self.length_inside(0.,1.,t)}else{0.};
        full+self.length_inside(a,b.min(1.),t)+if b>1.{self.length_inside(0.,b-1.,t)}else{0.}
    }
    fn project(&self,q:Point,t:Transform)->Option<Projection>{
        self.pieces.iter().filter(|p|p.end>p.start).filter_map(|p|{
            let mut hit=p.curve.project(q,t)?;
            if !CurveDomain::UNIT.contains(hit.parameter)||!hit.distance.is_finite(){return None;}
            hit.parameter=self.constrain_parameter(p.start+(p.end-p.start)*hit.parameter);
            Some(hit)
        }).min_by(|a,b|a.distance.total_cmp(&b.distance).then(a.parameter.total_cmp(&b.parameter)))
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::AffineCurve;
    fn line(a:Point,b:Point)->Box<dyn Curve>{Box::new(AffineCurve{origin:a,direction_point:b,domain:CurveDomain::UNIT})}
    #[test]
    fn arc_chain_preserves_native_coordinates_and_exact_length()->Result<()>{
        let a=Point::new(0.,0.);let b=Point::new(10.,0.);
        let arc=EllipticArc::circular(Point::new(10.,5.),5.,-TAU/4.,TAU/2.)?;
        let chain=CompositeCurve::new(vec![line(a,b),Box::new(arc),line(Point::new(10.,10.),Point::new(0.,10.))],false)?;
        let len=20.+5.*TAU/2.;
        assert!((chain.arc_length(0.,1.,Transform::default())-len).abs()<1e-9);
        assert!((chain.point_at(10./len)-b).hypot()<1e-9);
        let h=chain.project(Point::new(16.,5.),Transform::default()).unwrap();
        assert!((h.point-Point::new(15.,5.)).hypot()<1e-9);
        assert!((h.parameter-0.5).abs()<1e-9);
        assert_eq!(chain.breakpoints().len(),2);
        assert!(CompositeCurve::new(vec![line(a,b),line(a,Point::new(0.,10.))],false).is_err());
        let reflected=Transform([-2.,0.,0.,2.,3.,4.]);
        let hit=chain.project(reflected.apply(Point::new(16.,5.)),reflected).unwrap();
        assert!((hit.parameter-0.5).abs()<1e-9);
        assert!((hit.distance-2.).abs()<1e-9);
        Ok(())
    }
    #[test]
    fn named_nested_coordinates_survive_length_changes_and_collapsed_pieces()->Result<()>{
        let make=|width:f64|->Result<CompositeCurve>{
            let inner=CompositeCurve::named(vec![
                ("horizontal".into(),line(Point::new(0.,0.),Point::new(width,0.))),
                ("vertical".into(),line(Point::new(width,0.),Point::new(width,10.))),
            ],false)?;
            CompositeCurve::named(vec![
                ("inner".into(),Box::new(inner) as Box<dyn Curve>),
                ("tail".into(),line(Point::new(width,10.),Point::new(width+10.,10.))),
            ],false)
        };
        let original=make(10.)?;
        let coordinate=original.capture_coordinate(0.25/3.).unwrap();
        assert_eq!(coordinate["component"],"inner");
        assert_eq!(coordinate["coordinate"]["component"],"horizontal");
        for width in [20.,0.,40.]{
            let chain=make(width)?;
            let t=chain.resolve_coordinate(&coordinate).ok_or("lost named component")?;
            assert!((chain.point_at(t)-Point::new(width*0.25,0.)).hypot()<1e-8);
            if width==0.{
                assert!(chain.resolve_crossing_coordinate(&coordinate).is_none());
            }else{
                assert_eq!(chain.resolve_crossing_coordinate(&coordinate),Some(t));
            }
        }
        let missing=serde_json::json!({"component":"removed","coordinate":0.5});
        assert!(original.resolve_coordinate(&missing).is_none());
        assert!(CompositeCurve::named(vec![("duplicate".into(),line(Point::new(0.,0.),Point::new(1.,0.))),("duplicate".into(),line(Point::new(1.,0.),Point::new(2.,0.)))],false).is_err());
        Ok(())
    }
    #[test]
    fn derivative_composes_native_intervals_and_uses_one_sided_join()->Result<()>{
        let p=Point::new;
        let inner=CompositeCurve::new(vec![line(p(0.,0.),p(1.,0.)),line(p(1.,0.),p(1.,9.))],false)?;
        let chain=CompositeCurve::new(vec![Box::new(inner) as Box<dyn Curve>,line(p(1.,9.),p(11.,9.))],false)?;
        let t=Transform([2.,1.,0.,3.,1e15,-1e15]);
        for (u,expected) in [
            (0.,kurbo::Vec2::new(40.,20.)),
            (0.025,kurbo::Vec2::new(40.,20.)),
            (0.05,kurbo::Vec2::new(0.,60.)),
            (0.2,kurbo::Vec2::new(0.,60.)),
            (0.5,kurbo::Vec2::new(40.,20.)),
            (1.,kurbo::Vec2::new(40.,20.)),
        ]{
            let d=chain.derivative(u,t).unwrap();
            assert!((d-expected).hypot()<1e-8,"u={u}, d={d:?}");
        }
        assert!(chain.derivative(f64::NAN,t).is_none());
        Ok(())
    }
    #[test]
    fn closed_chain_supports_reversed_and_unwrapped_spans()->Result<()>{
        let center=Point::new(0.,0.);
        let chain=CompositeCurve::new(vec![Box::new(EllipticArc::circular(center,2.,0.,TAU/2.)?),Box::new(EllipticArc::circular(center,2.,TAU/2.,TAU/2.)?)],true)?;
        for (a,b,len) in [(0.,1.,2.*TAU),(0.9,1.1,0.4*TAU),(1.1,0.9,0.4*TAU),(-0.25,2.25,5.*TAU)]{
            assert!((chain.arc_length(a,b,Transform::default())-len).abs()<1e-9);
        }
        assert!((chain.point_at(-0.25)-chain.point_at(0.75)).hypot()<1e-9);
        Ok(())
    }
}
