//! Supporting implicit equations are mathematical views, not construction
//! definitions or trim boundaries. An equation may have more zeros than the
//! original curve domain; callers must retain native parameter validation.
use crate::{Point,Result,Transform};
use kurbo::Vec2;

/// Open scalar level-set capability F(p)=0 in the caller's coordinate frame.
/// Arbitrary plugin equations may implement only value; the derivative
/// fallback is numerical and does not imply a globally certified solver.
pub trait ImplicitEquation:Send+Sync{
    fn value(&self,p:Point)->f64;
    fn gradient(&self,p:Point)->Option<Vec2>{
        if !p.x.is_finite()||!p.y.is_finite(){return None;}
        let hx=f64::EPSILON.cbrt()*p.x.abs().max(1.);
        let hy=f64::EPSILON.cbrt()*p.y.abs().max(1.);
        let dx=(self.value(Point::new(p.x+hx,p.y))-self.value(Point::new(p.x-hx,p.y)))/(2.*hx);
        let dy=(self.value(Point::new(p.x,p.y+hy))-self.value(Point::new(p.x,p.y-hy)))/(2.*hy);
        (dx.is_finite()&&dy.is_finite()).then_some(Vec2::new(dx,dy))
    }
}

/// A normalized oriented line: n dot (p-origin) = 0. Keep the local
/// origin to avoid needless cancellation in large document coordinates.
#[derive(Clone,Copy,Debug)]
pub struct LineEquation{origin:Point,normal:Vec2}
impl LineEquation{
    pub fn from_points(a:Point,b:Point)->Result<Self>{
        let d=b-a;let n=d.hypot();
        if ![a.x,a.y,b.x,b.y,n].iter().all(|v|v.is_finite())||n<=0.{
            return Err("invalid supporting line".into());
        }
        Ok(Self{origin:a,normal:Vec2::new(-d.y/n,d.x/n)})
    }
    pub fn from_coefficients(a:f64,b:f64,c:f64)->Result<Self>{
        let n=a.hypot(b);
        if ![a,b,c,n].iter().all(|v|v.is_finite())||n<=0.{return Err("invalid line equation".into());}
        let normal=Vec2::new(a/n,b/n);let offset=c/n;
        let origin=Point::new(-offset*normal.x,-offset*normal.y);
        if !origin.x.is_finite()||!origin.y.is_finite(){return Err("invalid line origin".into());}
        Ok(Self{origin,normal})
    }
    pub fn origin(&self)->Point{self.origin}
    pub fn normal(&self)->Vec2{self.normal}
    /// Normalized global coefficients; may be unavailable at extreme scales.
    pub fn coefficients(&self)->Option<[f64;3]>{
        let c=-self.normal.dot(self.origin.to_vec2());
        c.is_finite().then_some([self.normal.x,self.normal.y,c])
    }
}
impl ImplicitEquation for LineEquation{
    fn value(&self,p:Point)->f64{self.normal.dot(p-self.origin)}
    fn gradient(&self,_:Point)->Option<Vec2>{Some(self.normal)}
}

/// A general degree-two implicit polynomial evaluated in a translated
/// frame: a*x*x+b*x*y+c*y*y+d*x+e*y+f=0. Coefficients are normalized
/// by a common positive scale; the original equation's sign is retained.
#[derive(Clone,Copy,Debug)]
pub struct ConicEquation{origin:Point,coefficients:[f64;6]}
impl ConicEquation{
    pub fn new(origin:Point,mut coefficients:[f64;6])->Result<Self>{
        let scale=coefficients.iter().map(|x|x.abs()).fold(0.,f64::max);
        if !origin.x.is_finite()||!origin.y.is_finite()||!coefficients.iter().all(|x|x.is_finite())||scale<=0.
            ||coefficients[..5].iter().all(|x|*x==0.){
            return Err("invalid conic equation".into());
        }
        for x in &mut coefficients{*x/=scale;}
        if coefficients[..5].iter().all(|x|*x==0.){return Err("conic coefficients underflowed".into());}
        Ok(Self{origin,coefficients})
    }
    /// Pull back the unit circle through the inverse of its affine frame.
    /// This describes the full supporting ellipse, even for a trimmed arc.
    pub fn from_ellipse(center:Point,x:Vec2,y:Vec2)->Result<Self>{
        let inverse=Transform([x.x,x.y,y.x,y.y,0.,0.]).inverse().ok_or("singular ellipse frame")?;
        let [a,b,c,d,_,_]=inverse.0;
        Self::new(center,[a*a+b*b,2.*(a*c+b*d),c*c+d*d,0.,0.,-1.])
    }
    pub fn origin(&self)->Point{self.origin}
    pub fn coefficients(&self)->[f64;6]{self.coefficients}
}
impl ImplicitEquation for ConicEquation{
    fn value(&self,p:Point)->f64{
        let v=p-self.origin;let [a,b,c,d,e,f]=self.coefficients;
        (a*v.x+b*v.y+d)*v.x+(c*v.y+e)*v.y+f
    }
    fn gradient(&self,p:Point)->Option<Vec2>{
        let v=p-self.origin;let [a,b,c,d,e,_]=self.coefficients;
        let q=Vec2::new(2.*a*v.x+b*v.y+d,b*v.x+2.*c*v.y+e);
        (q.x.is_finite()&&q.y.is_finite()).then_some(q)
    }
}

/// A local projection onto an implicit level set. This is deliberately
/// not a global nearest-point operation. It can fail at singularities,
/// discontinuities, missing roots, or an exhausted iteration budget.
pub fn refine_level_set(equation:&dyn ImplicitEquation,mut p:Point,tolerance:f64,max_iterations:usize)->Option<Point>{
    if !tolerance.is_finite()||tolerance<=0.||!p.x.is_finite()||!p.y.is_finite(){return None;}
    for _ in 0..max_iterations{
        let value=equation.value(p);
        if !value.is_finite(){return None;}
        let gradient=equation.gradient(p)?;
        let magnitude=gradient.hypot();
        if !magnitude.is_finite()||magnitude<=0.{return None;}
        let step=value/magnitude;
        if !step.is_finite(){return None;}
        if step.abs()<=tolerance{return Some(p);}
        let next=p-gradient/magnitude*step;
        if !next.x.is_finite()||!next.y.is_finite(){return None;}
        p=next;
    }
    None
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{AffineCurve,Curve,CurveDomain,EllipticArc};
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    #[test]
    fn line_equation_is_independent_of_trim_and_original_points()->Result<()>{
        for domain in [CurveDomain::UNIT,CurveDomain::RAY,CurveDomain::LINE]{
            let line=AffineCurve{origin:p(10.,20.),direction_point:p(13.,24.),domain};
            let equation=line.implicit_equation(Transform::default()).unwrap();
            for t in [-2.,0.,0.7,1.,2.]{
                assert!(equation.value(line.point_at(t)).abs()<1e-10);
            }
            assert_eq!(line.domain(),domain);
            let derived=LineEquation::from_coefficients(-4.,3.,-20.)?;
            for t in [-2.,0.,1.,2.]{
                assert!(derived.value(line.point_at(t)).abs()<1e-10);
            }
            assert!((derived.normal().hypot()-1.).abs()<1e-12);
            assert!((refine_level_set(&derived,p(15.,20.),1e-10,8).unwrap()-p(11.8,22.4)).hypot()<1e-8);
        }
        Ok(())
    }
    #[test]
    fn affine_ellipse_and_implicit_conic_agree_even_outside_arc_trim()->Result<()>{
        let arc=EllipticArc::new(p(4.,8.),p(30.,4.),p(-3.,12.),0.4,1.7)?;
        let transform=Transform([1.2,0.3,-0.5,0.8,60.,100.]);
        let equation=arc.implicit_equation(transform).unwrap();
        for t in [-1.,0.,0.4,1.,2.]{
            let q=transform.apply(arc.point_at(t));
            assert!(equation.value(q).abs()<1e-9);
            let tangent=arc.tangent(t,transform).unwrap();
            assert!(equation.gradient(q).unwrap().dot(tangent).abs()<1e-9);
        }
        let q=transform.apply(arc.point_at(0.5));
        let n=equation.gradient(q).unwrap();
        let recovered=refine_level_set(equation.as_ref(),q+n/n.hypot()*0.1,1e-9,24).unwrap();
        assert!(equation.value(recovered).abs()<1e-9);
        assert!(arc.implicit_equation(Transform([1.,0.,0.,0.,0.,0.])).is_none());
        Ok(())
    }
    #[test]
    fn arbitrary_equation_can_use_numerical_gradient(){
        struct Custom;
        impl ImplicitEquation for Custom{fn value(&self,p:Point)->f64{p.x*p.x+p.y.sin()-3.}}
        let q=p(2.,0.3);let g=Custom.gradient(q).unwrap();
        assert!((g-Vec2::new(4.,0.3_f64.cos())).hypot()<1e-8);
        let root=refine_level_set(&Custom,q,1e-9,20).unwrap();
        assert!(Custom.value(root).abs()<1e-8);
    }
}
