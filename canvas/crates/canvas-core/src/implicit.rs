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
        Self::from_origin_direction(a,b-a)
    }
    /// Build from a point and a free vector, without constructing and
    /// subtracting a translated endpoint.
    pub fn from_origin_direction(origin:Point,direction:Vec2)->Result<Self>{
        let n=direction.x.hypot(direction.y);
        if ![origin.x,origin.y,n].iter().all(|v|v.is_finite())||n<=0.{
            return Err("invalid supporting line".into());
        }
        Ok(Self{origin,normal:Vec2::new(-direction.y/n,direction.x/n)})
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

    /// Recover a canonical parameterization of the real supporting locus.
    /// This does not recover the originating curve's trim, seam, branch,
    /// direction or parameterization. Ambiguous near-rank transitions and
    /// degenerate conics deliberately produce no derived representation.
    pub fn supporting_frame(&self)->Option<SupportingConic>{
        let [a,b,c,d,e,f]=self.coefficients;
        let scale=a.abs().max(b.abs()*0.5).max(c.abs());
        if scale==0.||!scale.is_finite(){return None;}
        let (a,h,c)=(a/scale,(b*0.5)/scale,c/scale);
        let linear=Vec2::new(d/scale,e/scale);let f=f/scale;
        if ![linear.x,linear.y,f].iter().all(|v|v.is_finite()){return None;}
        let determinant=a*c-h*h;
        let error=64.*f64::EPSILON*((a*c).abs()+h*h);
        if determinant!=0.&&determinant.abs()<=error{return None;}
        // Stable symmetric 2x2 eigensystem: use the larger-magnitude
        // eigenvalue first; derive the other via the determinant.
        let mean=(a+c)*0.5;
        let radius=((a-c)*0.5).hypot(h);
        let lambda=if mean>=0.{mean+radius}else{mean-radius};
        if lambda==0.||!lambda.is_finite(){return None;}
        let mut u=if h==0.{
            if (lambda-a).abs()<=(lambda-c).abs(){Vec2::new(1.,0.)}else{Vec2::new(0.,1.)}
        }else{
            let x=Vec2::new(h,lambda-a);let y=Vec2::new(lambda-c,h);
            if x.hypot()>y.hypot(){x}else{y}
        };
        let norm=u.hypot();if norm==0.||!norm.is_finite(){return None;}
        u=u/norm;
        // Fix a deterministic eigenvector sign without claiming it is
        // the orientation of any original shape.
        if (u.x.abs()>=u.y.abs()&&u.x<0.)||(u.x.abs()<u.y.abs()&&u.y<0.){u=-u;}
        let v=Vec2::new(-u.y,u.x);
        let lu=linear.dot(u);let lv=linear.dot(v);
        let du=-lu/(2.*lambda);
        if determinant==0.{
            // Rank-one quadratic: complete the square along u. A nonzero
            // linear coefficient along its null direction is essential.
            let null_error=64.*f64::EPSILON*linear.hypot();
            if lv.abs()<=null_error{return None;}
            let dv=-(f+0.5*lu*du)/lv;
            let vertex=self.origin+u*du+v*dv;
            let quadratic=v*(-lambda/lv);
            let result=SupportingConic::Parabola{vertex,lateral:u,quadratic};
            return result.valid().then_some(result);
        }
        let mu=determinant/lambda;
        if mu==0.||!mu.is_finite(){return None;}
        let dv=-lv/(2.*mu);
        let center=self.origin+u*du+v*dv;
        let shift_u=0.5*lu*du;let shift_v=0.5*lv*dv;
        let constant=f+shift_u+shift_v;
        let cancellation=64.*f64::EPSILON*(f.abs()+shift_u.abs()+shift_v.abs());
        if !constant.is_finite()||constant.abs()<=cancellation{return None;}
        let x=-constant/lambda;let y=-constant/mu;
        if !x.is_finite()||!y.is_finite()||x==0.||y==0.{return None;}
        let result=if x>0.&&y>0.{
            // Major axis first; keep a right-handed frame.
            if x>=y{SupportingConic::Ellipse{center,major:u*x.sqrt(),minor:v*y.sqrt()}}
            else{SupportingConic::Ellipse{center,major:v*y.sqrt(),minor:-u*x.sqrt()}}
        }else if x>0.&&y<0.{
            SupportingConic::Hyperbola{center,transverse:u*x.sqrt(),conjugate:v*(-y).sqrt()}
        }else if x<0.&&y>0.{
            SupportingConic::Hyperbola{center,transverse:v*y.sqrt(),conjugate:-u*(-x).sqrt()}
        }else{return None;};
        result.valid().then_some(result)
    }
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

/// A canonical full supporting conic, not a document curve. Axis vectors
/// include their semiaxis lengths. Parabolic t is lateral distance;
/// elliptic t is angle in radians; hyperbolic t is the hyperbolic angle.
#[derive(Clone,Copy,Debug)]
pub enum SupportingConic{
    Ellipse{center:Point,major:Vec2,minor:Vec2},
    Parabola{vertex:Point,lateral:Vec2,quadratic:Vec2},
    Hyperbola{center:Point,transverse:Vec2,conjugate:Vec2},
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum HyperbolaBranch{Positive,Negative}
#[derive(Clone,Copy,Debug)]
pub enum ConicParameter{
    EllipseAngle(f64),
    ParabolaDistance(f64),
    HyperbolaAngle{branch:HyperbolaBranch,angle:f64},
}
impl SupportingConic{
    fn valid(&self)->bool{
        let (p,a,b)=match *self{
            Self::Ellipse{center,major,minor}=>(center,major,minor),
            Self::Parabola{vertex,lateral,quadratic}=>(vertex,lateral,quadratic),
            Self::Hyperbola{center,transverse,conjugate}=>(center,transverse,conjugate),
        };
        [p.x,p.y,a.x,a.y,b.x,b.y].iter().all(|v|v.is_finite())
            &&a.hypot()>0.&&b.hypot()>0.&&a.hypot().is_finite()&&b.hypot().is_finite()
    }
    /// Evaluate only a matching, explicitly chosen coordinate system.
    /// Hyperbolic branch selection is mandatory; overflow fails closed.
    pub fn point_at(&self,parameter:ConicParameter)->Option<Point>{
        let point=match (*self,parameter){
            (Self::Ellipse{center,major,minor},ConicParameter::EllipseAngle(t))=>{
                let (s,c)=t.sin_cos();center+major*c+minor*s
            }
            (Self::Parabola{vertex,lateral,quadratic},ConicParameter::ParabolaDistance(t))=>{
                vertex+lateral*t+quadratic*t*t
            }
            (Self::Hyperbola{center,transverse,conjugate},ConicParameter::HyperbolaAngle{branch,angle})=>{
                let sign=if branch==HyperbolaBranch::Positive{1.}else{-1.};
                center+transverse*(sign*angle.cosh())+conjugate*angle.sinh()
            }
            _=>return None,
        };
        (point.x.is_finite()&&point.y.is_finite()).then_some(point)
    }
    /// An elliptic arc requires the caller to choose a new angular seam,
    /// directed sweep and trim. It must not be used to replace an existing
    /// curve's native coordinates without an explicit coordinate mapping.
    pub fn elliptic_arc(&self,start:f64,sweep:f64)->Option<crate::EllipticArcView>{
        let Self::Ellipse{center,major,minor}=*self else{return None;};
        crate::EllipticArcView::new(center,major,minor,start,sweep)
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

#[cfg(test)]
mod supporting_frame_tests{
    use super::*;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn on(eq:&ConicEquation,q:Point,tol:f64){
        let distance=eq.value(q).abs()/eq.gradient(q).unwrap().hypot();
        assert!(distance<tol,"{q:?} residual {distance}");
    }
    #[test]
    fn ellipse_axes_and_explicit_arc_are_consistent_with_support()->Result<()>{
        for sign in [1.,-1.]{
            for shift in [0.,1e8]{
                let center=p(shift+10.,-20.);
                let eq=ConicEquation::from_ellipse(center,Vec2::new(40.,12.),Vec2::new(5.,-17.))?;
                let coeff=eq.coefficients().map(|x|x*sign);
                let eq=ConicEquation::new(center,coeff)?;
                let frame=eq.supporting_frame().ok_or("missing ellipse")?;
                let SupportingConic::Ellipse{center:found,major,minor}=frame else{panic!("wrong conic family");};
                assert!((found-center).hypot()<1e-10);
                assert!(major.hypot()>=minor.hypot());
                assert!(major.dot(minor).abs()<1e-9);
                let arc=frame.elliptic_arc(0.7,-2.).ok_or("missing directed arc")?;
                for i in 0..=100{
                    let u=i as f64/100.;
                    on(&eq,frame.point_at(ConicParameter::EllipseAngle(6.28*u)).unwrap(),1e-6);
                    on(&eq,arc.at(u),1e-6);
                }
                assert!(frame.point_at(ConicParameter::ParabolaDistance(1.)).is_none());
            }
        }
        Ok(())
    }
    #[test]
    fn shifted_central_conics_complete_the_square()->Result<()>{
        let ellipse=ConicEquation::new(p(1e8,20.),[4.,0.,9.,-24.,36.,36.+36.-36.])?;
        let frame=ellipse.supporting_frame().ok_or("missing ellipse")?;
        let SupportingConic::Ellipse{center,major,minor}=frame else{panic!("wrong family");};
        assert_eq!(center,p(1e8+3.,18.));
        assert!((major.hypot()-3.).abs()<1e-10);
        assert!((minor.hypot()-2.).abs()<1e-10);
        for sign in [1.,-1.]{
            let eq=ConicEquation::new(p(1e8,20.),[1.,0.,-4.,-6.,16.,-11.].map(|x|x*sign))?;
            let frame=eq.supporting_frame().ok_or("missing hyperbola")?;
            for branch in [HyperbolaBranch::Positive,HyperbolaBranch::Negative]{
                for i in -20..=20{
                    let q=frame.point_at(ConicParameter::HyperbolaAngle{branch,angle:i as f64/10.}).unwrap();
                    on(&eq,q,1e-6);
                }
            }
            assert!(frame.elliptic_arc(0.,1.).is_none());
        }
        Ok(())
    }
    #[test]
    fn rank_one_parabola_uses_lateral_distance()->Result<()>{
        // (x+y)^2-x+y=0 retains exact rank after normalization,
        // exercises non-axis-aligned completion of the square.
        for sign in [1.,-1.]{
            let eq=ConicEquation::new(p(1e8,20.),[1.,2.,1.,-1.,1.,0.].map(|x|x*sign))?;
            let frame=eq.supporting_frame().ok_or("missing rotated parabola")?;
            let SupportingConic::Parabola{lateral,..}=frame else{panic!("wrong family");};
            assert!((lateral.hypot()-1.).abs()<1e-12);
            for i in -20..=20{on(&eq,frame.point_at(ConicParameter::ParabolaDistance(i as f64/10.)).unwrap(),1e-5);}
            let axis=ConicEquation::new(p(1e8,20.),[1.,0.,0.,-4.,-2.,6.].map(|x|x*sign))?;
            let frame=axis.supporting_frame().ok_or("missing rank-one parabola")?;
            for i in -20..=20{on(&axis,frame.point_at(ConicParameter::ParabolaDistance(i as f64/10.)).unwrap(),1e-6);}
        }
        Ok(())
    }
    #[test]
    fn degeneracies_and_ambiguous_rank_do_not_invent_frames()->Result<()>{
        for coeff in [
            [1.,0.,1.,0.,0.,1.], // empty ellipse
            [1.,0.,1.,0.,0.,0.], // point
            [1.,0.,-1.,0.,0.,0.], // intersecting lines
            [1.,0.,0.,0.,0.,-1.], // parallel lines
            [0.,0.,0.,1.,0.,0.], // line
            [1.,2.,1.+1e-15,0.,-1.,0.], // ambiguous rank
        ]{assert!(ConicEquation::new(p(0.,0.),coeff)?.supporting_frame().is_none(),"{coeff:?}");}
        Ok(())
    }
}
