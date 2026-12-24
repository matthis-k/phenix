//! Optional, open geometry capabilities. No built-in semantic shape types.
use super::*;
use kurbo::{ParamCurve,ParamCurveArclen,ParamCurveNearest};

impl From<Transform> for kurbo::Affine{
    fn from(t:Transform)->Self{Self::new(t.0)}
}
impl From<kurbo::Affine> for Transform{
    fn from(t:kurbo::Affine)->Self{Self(t.as_coeffs())}
}

/// Gesture-local hysteresis: enter at a narrow threshold, release only
/// beyond a wider threshold. The caller supplies a nonnegative error.
#[derive(Clone,Copy,Debug)]
pub struct SnapLatch{pub acquire:f64,pub release:f64,engaged:bool}
impl SnapLatch{
    pub fn new(acquire:f64,release:f64)->Self{
        let release=release.max(0.);
        Self{acquire:acquire.max(0.).min(release),release,engaged:false}
    }
    pub fn update(&mut self,error:f64)->bool{
        if error.is_finite(){self.engaged=if self.engaged{error<=self.release}else{error<=self.acquire};}
        self.engaged
    }
    /// Direction comparisons are ill-conditioned over short baselines.
    /// Keep the last latch state until there is enough displacement to
    /// infer intent. Use vectors in the same coordinate frame; callers
    /// choose a meaningful reference (a fixed anchor or a longer chord).
    /// The baseline is a reliability gate, not a geometry constraint.
    pub fn update_direction(&mut self,reference:Point,displacement:Point,min_baseline:f64)->bool{
        let len=displacement.x.hypot(displacement.y);
        let ref_len=reference.x.hypot(reference.y);
        if !len.is_finite()||!ref_len.is_finite()||len<min_baseline.max(1e-9)||ref_len<1e-12{return self.engaged;}
        let a=Point::new(reference.x/ref_len,reference.y/ref_len);
        let b=Point::new(displacement.x/len,displacement.y/len);
        self.update((a.x*b.y-a.y*b.x).atan2(a.x*b.x+a.y*b.y).abs().to_degrees())
    }
}
#[test]
fn snap_latch_acquires_releases_and_reacquires(){
    let mut latch=SnapLatch::new(18.,90.);
    for (error,expected) in [(45.,false),(17.,true),(45.,true),(90.,true),(91.,false),(45.,false),(18.,true)]{
        assert_eq!(latch.update(error),expected);
    }
}

#[test]
fn magnetic_direction_ignores_unreliable_baselines_and_keeps_intent(){
    let mut latch=SnapLatch::new(5.,20.);
    let axis=Point::new(1.,0.);
    let vector=|angle:f64,len:f64|{let(s,c)=angle.to_radians().sin_cos();Point::new(c*len,s*len)};
    for (angle,len,expected) in [
        (0.,2.,false),(4.,40.,true),(15.,40.,true),
        (170.,1.,true),(90.,5.,true),(21.,40.,false),
        (0.,2.,false),(15.,40.,false),(4.,40.,true),
    ]{assert_eq!(latch.update_direction(axis,vector(angle,len),12.),expected);}
}

/// Scalar quantization independent of the property being constrained.
/// A period is optional (e.g. directions repeat every 360 degrees).
#[derive(Clone,Debug)]
pub struct ScalarSnap {
    pub step:f64,
    pub targets:Vec<f64>,
    pub tolerance:f64,
    pub period:Option<f64>,
}
impl ScalarSnap{
    pub fn snap(&self,value:f64)->f64{
        if !value.is_finite(){return value;}
        let period=self.period.filter(|p|p.is_finite()&&*p>0.);
        let n=period.map_or(value,|p|value.rem_euclid(p));
        let delta=|target:f64|period.map_or(target-n,|p|(target-n+p/2.).rem_euclid(p)-p/2.);
        if let Some(d)=self.targets.iter().copied().filter(|v|v.is_finite()).map(delta)
            .min_by(|a,b|a.abs().total_cmp(&b.abs())).filter(|d|d.abs()<=self.tolerance){
            return value+d;
        }
        if self.step.is_finite()&&self.step>0.{
            let lower=(n/self.step).floor()*self.step;
            let upper=period.map_or(lower+self.step,|p|(lower+self.step).min(p));
            let snapped=value+if (n-lower).abs()<=(upper-n).abs(){lower-n}else{upper-n};
            if snapped.is_finite(){return snapped;}
        }
        value
    }
}
/// Open property identifiers and plugin-supplied parameter descriptors.
/// The property owner supplies the value-to-geometry mapping.
pub struct SnapProperty{
    pub id:&'static str,
    pub label:&'static str,
    pub icon:ChoiceIcon,
    pub step:Parameter,
    pub targets:Parameter,
    pub tolerance:Parameter,
    pub period:Option<f64>,
}
impl SnapProperty{
    pub fn parameters(self)->Vec<Parameter>{
        let value=serde_json::json!(self.id);
        vec![self.step.visible_when("snap_property",value.clone()),
            self.targets.visible_when("snap_property",value.clone()),
            self.tolerance.visible_when("snap_property",value)]
    }
    pub fn selected(&self,s:&Value)->Option<ScalarSnap>{
        if s["snap_property"].as_str()!=Some(self.id){return None;}
        Some(ScalarSnap{
            step:s.get(self.step.key).unwrap_or(&self.step.default).as_f64().unwrap_or(0.),
            targets:s.get(self.targets.key).unwrap_or(&self.targets.default).as_array().map(|a|a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default(),
            tolerance:s.get(self.tolerance.key).unwrap_or(&self.tolerance.default).as_f64().unwrap_or(0.),
            period:self.period,
        })
    }
    pub fn angle()->Self{
        Self{id:"angle",label:"Angle",period:Some(360.),
            icon:ChoiceIcon{path:"M 4 19 H 20.5 M 4 19 L 17 4.5",accent:Some("M 11 19 A 7 7 0 0 0 8.7 13.8")},
            step:Parameter::number("angle_step","Angle step (°)",5.,0.,360.,&[])
                .marks(&[(0.,"Off"),(45.,"45°"),(90.,"90°"),(180.,"180°")]).snap_marks(),
            targets:Parameter::number_list("snap_angles","Priority angles (°)",&[0.,45.,90.,135.,180.,225.,270.,315.],0.,360.,128),
            tolerance:Parameter::number("angle_snap_tolerance","Priority snap radius (°)",3.,0.,45.,&[0.,0.5,1.,2.,3.,5.,10.]).advanced(),
        }
    }
    pub fn length()->Self{
        Self{id:"length",label:"Length",period:None,
            icon:ChoiceIcon{path:"M 4 6.5 V 17.5 M 20 6.5 V 17.5",accent:Some("M 4 12 H 20 M 7 9 L 4 12 L 7 15 M 17 9 L 20 12 L 17 15")},
            step:Parameter::number("distance_step","Distance step",1.,0.,1e6,&[0.,0.1,0.5,1.,5.,10.,25.,50.,100.]).describe("In the active measurement unit."),
            targets:Parameter::number_list("snap_distances","Priority distances",&[],0.,1e9,128),
            tolerance:Parameter::number("distance_snap_tolerance","Priority distance tolerance",0.5,0.,1e6,&[0.,0.1,0.5,1.,2.,5.]).advanced(),
        }
    }
}
pub fn property_snap_parameters(properties:Vec<SnapProperty>,default:&'static str)->Vec<Parameter>{
    let mut choices=vec![("Off",serde_json::json!("off"),ChoiceIcon{path:"M 5 17 L 19 7",accent:Some("M 5 5 L 19 19")})];
    choices.extend(properties.iter().map(|p|(p.label,serde_json::json!(p.id),p.icon.clone())));
    let mut result=vec![Parameter::icon_choices("snap_property","Property snapping",serde_json::json!(default),choices)
        .quick("M 4 18 L 12 5 L 20 18 M 7 14 H 17 M 12 5 V 20").describe("Constrain one property at a time. Existing geometric snap targets take precedence.")];
    for property in properties{result.extend(property.parameters());}
    result
}
/// An open scalar-to-point mapping. Plugins may use the supplied
/// mathematical mappings or define a custom reconstruction. No shape IDs
/// or plugin-specific data enter the quantization machinery.
pub trait PointPropertyMapping:Send+Sync{
    fn measure(&self,point:Point)->Option<f64>;
    fn reconstruct(&self,point:Point,value:f64)->Option<Point>;
}
/// Radial length, in units selected by the caller. The original direction
/// remains invariant when the scalar changes.
pub struct RadialMapping{pub origin:Point,pub units_per_value:f64}
impl PointPropertyMapping for RadialMapping{
    fn measure(&self,p:Point)->Option<f64>{
        let len=(p.x-self.origin.x).hypot(p.y-self.origin.y);
        (len>0.&&len.is_finite()&&self.units_per_value.is_finite()&&self.units_per_value>0.).then(||len/self.units_per_value)
    }
    fn reconstruct(&self,p:Point,value:f64)->Option<Point>{
        let raw=self.measure(p)?;
        if value<=0.||!value.is_finite(){return None;}
        let factor=value/raw;
        Some(Point::new(self.origin.x+(p.x-self.origin.x)*factor,self.origin.y+(p.y-self.origin.y)*factor))
    }
}
/// Directed angle relative to an arbitrary reference ray. Reconstruction
/// preserves the original radial length.
pub struct DirectionMapping{pub origin:Point,pub reference_degrees:f64}
impl PointPropertyMapping for DirectionMapping{
    fn measure(&self,p:Point)->Option<f64>{
        let (x,y)=(p.x-self.origin.x,p.y-self.origin.y);
        (x.hypot(y)>0.&&x.is_finite()&&y.is_finite()&&self.reference_degrees.is_finite()).then(||y.atan2(x).to_degrees()-self.reference_degrees)
    }
    fn reconstruct(&self,p:Point,value:f64)->Option<Point>{
        self.measure(p)?;
        let len=(p.x-self.origin.x).hypot(p.y-self.origin.y);
        let(s,c)=(value+self.reference_degrees).to_radians().sin_cos();
        Some(Point::new(self.origin.x+len*c,self.origin.y+len*s))
    }
}
/// Absolute signed-axis extent, leaving the orthogonal component untouched.
/// The sign of the raw displacement is preserved by reconstruction.
pub struct AxisExtentMapping{pub origin:Point,pub axis:Point,pub units_per_value:f64}
impl AxisExtentMapping{
    fn components(&self,p:Point)->Option<(Point,f64)>{
        let axis=kurbo::Vec2::new(self.axis.x,self.axis.y);let length=axis.hypot();
        if !length.is_finite()||length<=0.||!self.units_per_value.is_finite()||self.units_per_value<=0.{return None;}
        let normal=axis/length;
        let n=Point::new(normal.x,normal.y);
        let d=(kurbo::Point::from(p)-kurbo::Point::from(self.origin)).dot(normal);
        d.is_finite().then_some((n,d))
    }
}
impl PointPropertyMapping for AxisExtentMapping{
    fn measure(&self,p:Point)->Option<f64>{Some(self.components(p)?.1.abs()/self.units_per_value)}
    fn reconstruct(&self,p:Point,value:f64)->Option<Point>{
        let(n,d)=self.components(p)?;
        if !value.is_finite()||value<=0.||d==0.{return None;}
        let shift=d.signum()*value*self.units_per_value-d;
        Some(Point::new(p.x+n.x*shift,p.y+n.y*shift))
    }
}
/// Data passed from a construction provider to the common scalar resolver.
/// Custom properties can supply the same descriptor and any implementation
/// of PointPropertyMapping; standard mappings require no custom math.
pub struct CaptureSnap{pub property:SnapProperty,pub mapping:Box<dyn PointPropertyMapping>}
impl CaptureSnap{
    pub fn new(property:SnapProperty,mapping:impl PointPropertyMapping+'static)->Self{Self{property,mapping:Box::new(mapping)}}
    pub fn apply(&self,p:Point,settings:&Value)->Point{
        let Some(snap)=self.property.selected(settings)else{return p;};
        let Some(value)=self.mapping.measure(p).filter(|v|v.is_finite())else{return p;};
        let target=snap.snap(value);
        if (target-value).abs()<1e-10{return p;}
        self.mapping.reconstruct(p,target).filter(|p|p.x.is_finite()&&p.y.is_finite()).unwrap_or(p)
    }
    pub fn radial(origin:Point,format:MeasurementFormat)->Self{
        Self::new(SnapProperty::length(),RadialMapping{origin,units_per_value:format.document_units_per_unit})
    }
    pub fn direction(origin:Point,reference_degrees:f64)->Self{
        Self::new(SnapProperty::angle(),DirectionMapping{origin,reference_degrees})
    }
    pub fn extent(origin:Point,axis:Point,format:MeasurementFormat)->Self{
        Self::new(SnapProperty::length(),AxisExtentMapping{origin,axis,units_per_value:format.document_units_per_unit})
    }
}
/// Common two-point mapping selection. Plugins select the coordinate frame.
pub fn endpoint_mapping(origin:Point,reference_degrees:f64,settings:&Value,format:MeasurementFormat)->Option<CaptureSnap>{
    match settings["snap_property"].as_str()?{
        "angle"=>Some(CaptureSnap::direction(origin,reference_degrees)),
        "length"=>Some(CaptureSnap::radial(origin,format)),_=>None,
    }
}
pub fn snap_endpoint(origin:Point,end:Point,settings:&Value,format:MeasurementFormat)->Point{
    endpoint_mapping(origin,0.,settings,format).map_or(end,|m|m.apply(end,settings))
}
#[test]
fn open_capture_mappings_preserve_unconstrained_components(){
    let s=serde_json::json!({"snap_property":"length","distance_step":5.});
    let origin=Point::new(10.,20.);
    let map=CaptureSnap::new(SnapProperty::length(),AxisExtentMapping{origin,axis:Point::new(0.,1.),units_per_value:1.});
    assert_eq!(map.apply(Point::new(27.,32.),&s),Point::new(27.,30.));
    assert_eq!(map.apply(Point::new(27.,8.),&s),Point::new(27.,10.));
    let radial=CaptureSnap::new(SnapProperty::length(),RadialMapping{origin,units_per_value:1.});
    assert_eq!(radial.apply(Point::new(22.,20.),&s),Point::new(20.,20.));
    let mut s=serde_json::json!({"snap_property":"angle","angle_step":5.});
    s["snap_angles"]=serde_json::json!([]);
    let angle=CaptureSnap::direction(origin,30.);
    let a=37_f64.to_radians();
    let result=angle.apply(Point::new(10.+20.*a.cos(),20.+20.*a.sin()),&s);
    assert!(((result.y-20.).atan2(result.x-10.).to_degrees()-35.).abs()<1e-8);
}
#[cfg(test)]
#[test]
fn property_quantization_is_independent_and_exclusive(){
    let angle=ScalarSnap{step:5.,targets:vec![0.,45.],tolerance:3.,period:Some(360.)};
    assert_eq!(angle.snap(43.),45.);
    assert_eq!(angle.snap(-1.),0.);
    let length=ScalarSnap{step:5.,targets:vec![23.],tolerance:1.,period:None};
    assert_eq!(length.snap(23.7),23.);
    assert_eq!(length.snap(32.),30.);
    let settings=serde_json::json!({"snap_property":"length","angle_step":5.,"distance_step":5.});
    assert!(SnapProperty::angle().selected(&settings).is_none());
    assert!(SnapProperty::length().selected(&settings).is_some());
}

impl Transform {
    /// Composition in application order: first self, then next.
    pub fn then(self,next:Self)->Self {
        (kurbo::Affine::from(next)*kurbo::Affine::from(self)).into()
    }
    pub fn translation(delta:Point)->Self {kurbo::Affine::translate(kurbo::Vec2::new(delta.x,delta.y)).into()}
    pub fn rotation(angle:f64)->Self {
        kurbo::Affine::rotate(angle).into()
    }
    pub fn rotation_about(pivot:Point,angle:f64)->Self {
        Self::translation(Point::new(-pivot.x,-pivot.y)).then(Self::rotation(angle)).then(Self::translation(pivot))
    }
    /// Rigid local frame: origin maps to center; local +X points along axis.
    pub fn axis_frame(center:Point,axis:Point)->Option<Self>{
        let len=axis.x.hypot(axis.y);
        if !len.is_finite()||len<=0.||!center.x.is_finite()||!center.y.is_finite(){return None;}
        let x=axis.x/len;let y=axis.y/len;
        Some(Self([x,y,-y,x,center.x,center.y]))
    }
    /// Signed shortest rotation around a pivot. Undefined at the pivot.
    pub fn angle_between(pivot:Point,start:Point,end:Point)->Option<f64>{
        let a=Point::new(start.x-pivot.x,start.y-pivot.y);
        let b=Point::new(end.x-pivot.x,end.y-pivot.y);
        let al=a.x.hypot(a.y);let bl=b.x.hypot(b.y);
        if !al.is_finite()||!bl.is_finite()||al<=0.||bl<=0.{return None;}
        let a=Point::new(a.x/al,a.y/al);let b=Point::new(b.x/bl,b.y/bl);
        Some((a.x*b.y-a.y*b.x).atan2(a.x*b.x+a.y*b.y))
    }
    /// Project into this rigid frame (not a general affine inverse).
    pub fn inverse(self)->Option<Self>{
        let affine=kurbo::Affine::from(self);
        let det=affine.determinant();
        if det==0.||!det.is_finite(){return None;}
        let inverse=Self::from(affine.inverse());
        inverse.0.iter().all(|v|v.is_finite()).then_some(inverse)
    }
    pub fn rigid_local(self,p:Point)->Point{
        let [a,b,c,d,e,f]=self.0;let x=p.x-e;let y=p.y-f;
        Point::new(a*x+b*y,c*x+d*y)
    }
    pub fn apply(self, p: Point) -> Point {
        (kurbo::Affine::from(self)*kurbo::Point::from(p)).into()
    }
}

impl PathCommand {
    pub fn transformed(&self,t:Transform)->Self{
        match *self{
            Self::Move(p)=>Self::Move(t.apply(p)),Self::Line(p)=>Self::Line(t.apply(p)),
            Self::Cubic(a,b,c)=>Self::Cubic(t.apply(a),t.apply(b),t.apply(c)),Self::Close=>Self::Close,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection { pub point: Point, pub distance: f64, pub parameter:f64 }
impl Projection {
    pub fn new(point: Point, query: Point,parameter:f64) -> Self {
        Self { point, distance: kurbo::Point::from(point).distance(query.into()),parameter }
    }
}

/// A curve parameter has its own mathematical domain, independent of
/// the viewport. Closed curves retain the normalized unit-period contract.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct CurveDomain{pub min:f64,pub max:f64}
impl CurveDomain{
    pub const UNIT:Self=Self{min:0.,max:1.};
    pub const RAY:Self=Self{min:0.,max:f64::INFINITY};
    pub const LINE:Self=Self{min:f64::NEG_INFINITY,max:f64::INFINITY};
    pub fn valid(self)->bool{!self.min.is_nan()&&!self.max.is_nan()&&self.min<self.max}
    pub fn contains(self,t:f64)->bool{self.valid()&&t.is_finite()&&t>=self.min&&t<=self.max}
    pub fn clamp(self,t:f64)->f64{t.max(self.min).min(self.max)}
    fn finite_span(self)->Option<f64>{
        let span=self.max-self.min;
        (self.valid()&&span.is_finite()).then_some(span)
    }
    fn limit_step(self,step:f64)->f64{
        self.finite_span().map_or(step,|span|step.clamp(-span*0.2,span*0.2))
    }
}
/// Curves are bounded by default. Unbounded providers must supply exact
/// projection or another suitable search strategy rather than sampling
/// an arbitrary finite segment.
pub trait Curve: Send + Sync {
    fn point_at(&self, t: f64) -> Point;
    fn closed(&self)->bool{false}
    fn domain(&self)->CurveDomain{CurveDomain::UNIT}
    /// Optional intrinsic subdivision points, expressed in native parameters.
    /// Composite curves expose their joints so adaptive sampling cannot
    /// miss short pieces or sharp corners between coarse probes.
    fn breakpoints(&self)->Vec<f64>{Vec::new()}
    /// Optional supporting level-set in document coordinates. A zero of
    /// this equation is not necessarily on the trimmed curve domain.
    fn implicit_equation(&self,_transform:Transform)->Option<Box<dyn ImplicitEquation>>{None}
    /// Populate cheap derived mathematical capabilities when first requested
    /// for a geometry snapshot. Expensive views can be supplied later by
    /// independent conversion strategies without altering the curve contract.
    fn mathematical_views(&self,_transform:Transform,_out:&mut RepresentationSet){}
    /// Optional exact mathematical decomposition. Child native domains
    /// map affinely into increasing parent intervals. This is independent
    /// of semantic shape features and does not create document objects.
    fn components(&self)->Vec<CurveComponent<'_>>{vec![]}
    /// Persistent coordinate is distinct from the numerical traversal
    /// parameter. Simple curves retain their native scalar coordinate.
    /// Composite providers may preserve a named component and its local
    /// coordinate even when the parent's parameter intervals change.
    fn capture_coordinate(&self,t:f64)->Option<Value>{
        self.domain().contains(t).then(||Value::from(t))
    }
    fn resolve_coordinate(&self,coordinate:&Value)->Option<f64>{
        coordinate.as_f64().filter(|t|self.domain().contains(*t))
    }
    /// Resolve a persistent coordinate as a seed for an oriented crossing.
    /// A positional attachment can survive a collapsed component, but an
    /// intersection additionally needs that component's traversal to exist.
    /// Composite providers may reject unavailable branches without changing
    /// their ordinary positional attachment semantics.
    fn resolve_crossing_coordinate(&self,coordinate:&Value)->Option<f64>{
        self.resolve_coordinate(coordinate)
    }
    /// Optional exact finite viewport representation of an unbounded curve.
    /// Other unbounded curve families may supply their own implementation.
    fn clipped_segment(&self,_transform:Transform,_bounds:[f64;4])->Option<(Point,Point)>{None}
    fn constrain_parameter(&self,t:f64)->f64{
        if self.closed(){t.rem_euclid(1.)}else{self.domain().clamp(t)}
    }
    /// Providers can supply exact or optimized arc lengths. The numerical
    /// fallback is shared by presentation and distance snapping.
    fn arc_length(&self,start:f64,end:f64,t:Transform)->f64{curve_length(self,start,end,t)}
    /// A monotonic traversal property in user-facing units. Providers may
    /// expose further properties and supply their own mapping.
    fn traversal_property(&self,id:&str,start:f64,end:f64,t:Transform,format:MeasurementFormat)->Option<f64>{
        (id=="length").then(||self.arc_length(start,end,t)/format.document_units_per_unit)
    }
    fn traversal_details(&self,start:f64,end:f64,t:Transform,_view:Viewport,out:&mut Presentation){
        let at=|u:f64|t.apply(self.point_at(self.constrain_parameter(u)));
        let mid=(start+end)/2.;let p=at(mid);let a=at(mid-0.001);let b=at(mid+0.001);
        out.measure(Quantity::Length(self.arc_length(start,end,t)),"L ",p,Point::new(b.y-a.y,a.x-b.x),14.);
    }
    /// Derivative with respect to the native parameter, transformed as
    /// a vector, never as a translated point. At finite endpoints use
    /// the actual one-sided interval, and wrap only closed curves.
    fn derivative(&self,t:f64,transform:Transform)->Option<kurbo::Vec2>{
        let domain=self.domain();
        if !domain.valid()||!t.is_finite(){return None;}
        let t=self.constrain_parameter(t);
        let h=domain.finite_span().map_or_else(||1e-5_f64.max(t.abs()*f64::EPSILON*32.),|span|span*1e-5);
        let (lo,hi)=if self.closed(){(t-h,t+h)}else{(domain.clamp(t-h),domain.clamp(t+h))};
        if !lo.is_finite()||!hi.is_finite()||hi<=lo{return None;}
        let local=(self.point_at(self.constrain_parameter(hi))-self.point_at(self.constrain_parameter(lo)))/(hi-lo);
        let [a,b,c,d,_,_]=transform.0;
        let world=kurbo::Vec2::new(a*local.x+c*local.y,b*local.x+d*local.y);
        (world.x.is_finite()&&world.y.is_finite()).then_some(world)
    }
    /// Tangent vector in document coordinates. Providers can override the
    /// numerical fallback with their native derivative, including at cusps.
    fn tangent(&self,t:f64,transform:Transform)->Option<kurbo::Vec2>{
        let d=self.derivative(t,transform)?;let len=d.x.hypot(d.y);
        (len.is_finite()&&len>0.).then(||d/len)
    }
    fn project(&self, query: Point, transform: Transform) -> Option<Projection> {
        sampled_projection(self, query, transform)
    }
}


/// Adapter for native Kurbo parametric curves. The plugin chooses and
/// constructs C; no Phenix shape enumeration or duplicate evaluator is needed.
/// Curves with other domains or specialised maths can implement Curve directly.
#[derive(Clone,Copy,Debug)]
pub struct KurboCurve<C>(pub C);
impl<C> Curve for KurboCurve<C>
where C:ParamCurve+ParamCurveArclen+ParamCurveNearest+Clone+Send+Sync,
      kurbo::Affine:std::ops::Mul<C,Output=C>{
    fn point_at(&self,t:f64)->Point{self.0.eval(t).into()}
    fn arc_length(&self,start:f64,end:f64,t:Transform)->f64{
        let curve=kurbo::Affine::from(t)*self.0.clone();
        curve.subsegment(start.min(end).clamp(0.,1.)..start.max(end).clamp(0.,1.)).arclen(1e-6)
    }
    fn project(&self,q:Point,t:Transform)->Option<Projection>{
        let curve=kurbo::Affine::from(t)*self.0.clone();
        let nearest=curve.nearest(q.into(),1e-6);
        if !CurveDomain::UNIT.contains(nearest.t)||!nearest.distance_sq.is_finite(){return None;}
        let hit=Projection::new(curve.eval(nearest.t).into(),q,nearest.t);
        hit.distance.is_finite().then_some(hit)
    }
}
/// Reusable affine geometry, defined by two control points and a parameter
/// domain. The second point defines t=1, not a mandatory endpoint.
/// Persistent coordinates remain fractions of the defining vector.
#[derive(Clone,Copy,Debug)]
pub struct AffineCurve{pub origin:Point,pub direction_point:Point,pub domain:CurveDomain}
impl Curve for AffineCurve{
    fn domain(&self)->CurveDomain{self.domain}
    fn derivative(&self,_t:f64,transform:Transform)->Option<kurbo::Vec2>{
        let v=self.direction_point-self.origin;let [a,b,c,d,_,_]=transform.0;
        let result=kurbo::Vec2::new(a*v.x+c*v.y,b*v.x+d*v.y);
        (result.x.is_finite()&&result.y.is_finite()).then_some(result)
    }
    fn mathematical_views(&self,t:Transform,out:&mut RepresentationSet){
        let origin=t.apply(self.origin);
        if let Some(direction)=self.derivative(0.,t){
            if let Ok(line)=LineEquation::from_origin_direction(origin,direction){
                out.insert(AffineParametric{origin,direction});out.insert(line);
            }
        }
    }
    fn implicit_equation(&self,t:Transform)->Option<Box<dyn ImplicitEquation>>{
        Some(Box::new(LineEquation::from_origin_direction(t.apply(self.origin),self.derivative(0.,t)?).ok()?))
    }
    fn arc_length(&self,start:f64,end:f64,t:Transform)->f64{
        if !start.is_finite()||!end.is_finite()||!self.domain.valid(){return f64::NAN;}
        let Some(direction)=self.derivative(0.,t)else{return f64::NAN;};
        let span=(self.domain.clamp(end)-self.domain.clamp(start)).abs();
        if span==0.{return 0.;}
        direction.x.hypot(direction.y)*span
    }
    fn clipped_segment(&self,transform:Transform,bounds:[f64;4])->Option<(Point,Point)>{
        let a=transform.apply(self.origin);let direction=self.derivative(0.,transform)?;
        let mut lo=self.domain.min;let mut hi=self.domain.max;
        for (origin,delta,min,max) in [(a.x,direction.x,bounds[0],bounds[2]),(a.y,direction.y,bounds[1],bounds[3])]{
            if delta==0.{if origin<min||origin>max{return None;}continue;}
            let x=(min-origin)/delta;let y=(max-origin)/delta;
            lo=lo.max(x.min(y));hi=hi.min(x.max(y));
            if lo>hi{return None;}
        }
        if !self.domain.contains(lo)||!self.domain.contains(hi){return None;}
        Some((transform.apply(self.point_at(lo)),transform.apply(self.point_at(hi))))
    }
    fn point_at(&self,t:f64)->Point{
        kurbo::Line::new(kurbo::Point::from(self.origin),kurbo::Point::from(self.direction_point)).eval(t).into()
    }
    fn project(&self,q:Point,transform:Transform)->Option<Projection>{
        let a=kurbo::Point::from(transform.apply(self.origin));
        let direction=self.derivative(0.,transform)?;
        let length=direction.x.hypot(direction.y);
        if !self.domain.valid()||!length.is_finite()||length<=0.{return None;}
        let u=self.domain.clamp((kurbo::Point::from(q)-a).dot(direction/length)/length);
        let point=transform.apply(self.point_at(u));
        let result=Projection::new(point,q,u);
        (result.distance.is_finite()&&self.domain.contains(u)).then_some(result)
    }
}

pub fn curve_length<C:Curve+?Sized>(curve:&C,start:f64,end:f64,t:Transform)->f64{
    let at=|u:f64|t.apply(curve.point_at(curve.constrain_parameter(u)));
    let n=((end-start).abs()*256.).ceil().clamp(8.,4096.) as usize;
    let mut p=at(start);let mut len=0.;for i in 1..=n{let q=at(start+(end-start)*i as f64/n as f64);len+=(q.x-p.x).hypot(q.y-p.y);p=q;}len
}

/// Numerical fallback for arbitrary smooth curves. Not an exact CAD solver:
/// high-frequency or discontinuous curves should provide their own projection.
pub fn sampled_projection<C: Curve + ?Sized>(curve:&C,query:Point,transform:Transform)->Option<Projection> {
    let domain=curve.domain();
    let span=domain.finite_span()?;
    let at=|t:f64| Projection::new(transform.apply(curve.point_at(t)),query,t);
    let mut best=at(domain.min);
    let mut index=0;
    if !best.distance.is_finite() { return None; }
    const N:usize=128;
    for i in 1..=N {
        let candidate=at(domain.min+span*i as f64/N as f64);
        if candidate.distance<best.distance { best=candidate; index=i; }
    }
    let mut lo=domain.min+span*index.saturating_sub(1) as f64/N as f64;
    let mut hi=domain.min+span*(index+1).min(N) as f64/N as f64;
    for _ in 0..32 {
        let a=lo+(hi-lo)/3.;
        let b=hi-(hi-lo)/3.;
        let x=at(a); let y=at(b);
        if x.distance<best.distance { best=x; }
        if y.distance<best.distance { best=y; }
        if x.distance<y.distance { hi=b; } else { lo=a; }
    }
    Some(best)
}

/// Serializable, plugin-owned coordinate relative to a stable semantic feature.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct FeatureCoordinate {
    pub feature:String,
    pub coordinate:Value,
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct GeometryAnchor {
    pub object_id:u64,
    pub feature:FeatureCoordinate,
    /// Follows the source without giving the receiver authority to move
    /// or delete a source point. Existing authored bindings default strong.
    #[serde(default,skip_serializing_if="not_weak")]
    pub weak:bool,
}
fn not_weak(value:&bool)->bool{!*value}

/// Optional capability of a semantic object provider. Curves and anchors use
/// A provider's decomposition of a finite boundary into named vertices
/// and straight edges. It is an explicit editing conversion, not the
/// internal representation or authority for the intact shape.
pub struct BoundaryParts{
    pub point_type:&'static str,
    pub segment_type:&'static str,
    pub painted_segment_type:&'static str,
    pub vertices:Vec<(&'static str,Point)>,
    pub edges:Vec<(usize,usize)>,
}

/// object-local coordinates; callers can apply the generic object transform.
pub trait GeometryProvider: Send + Sync {
    /// Conservative local bounds of all semantic anchors and curves. Unknown
    /// bounds remain eligible for every query, including invisible guides.
    fn snap_bounds(&self,_schema:u32,_payload:&Value)->Result<Option<[f64;4]>>{Ok(None)}
    fn anchors(&self, schema:u32,payload:&Value)->Result<Vec<Point>>;
    fn curves(&self, schema:u32,payload:&Value)->Result<Vec<Box<dyn Curve>>>;
    /// Optional local editor decoration preserved when reference curves
    /// are replaced by view-clipped paths. Not used for snapping or tracing.
    fn unbounded_reference_decorations(&self,_schema:u32,_payload:&Value)->Result<Vec<Vec<PathCommand>>>{Ok(vec![])}
    /// Stable semantic names in the order returned by anchors()/curves().
    /// Empty by default: transient snapping does not imply persistent support.
    fn anchor_names(&self)->&[&str]{&[]}
    /// An independent point has one authoritative position and a matching
    /// editable handle. A point with incoming dependencies is not free,
    /// even if its provider declares this capability.
    fn independent_point_handle(&self)->Option<&str>{None}
    /// Provider of independent defining positions for this geometry.
    fn boundary_parts(&self,_schema:u32,_payload:&Value)->Result<Option<BoundaryParts>>{Ok(None)}
    fn create_segment(&self,_start:Point,_end:Point)->Result<Option<(u32,Value,[&'static str;2])>>{Ok(None)}
    fn defining_point_type(&self)->Option<&'static str>{None}
    /// Construct an independent point at a document-space position, with
    /// identity placement. Providers own schema and payload mathematics.
    fn create_independent_point(&self,_position:Point)->Result<Option<(u32,Value)>>{Ok(None)}
    /// Optional outward continuation direction at a named endpoint,
    /// expressed as an object-local vector (not a position).
    fn continuation_direction(&self,_schema:u32,_payload:&Value,_feature:&FeatureCoordinate)->Result<Option<Point>>{Ok(None)}
    fn curve_names(&self)->&[&str]{&[]}
    /// Override capture and evaluation for nonstandard coordinates.
    fn capture_anchor(&self,_schema:u32,_payload:&Value,index:usize)->Result<Option<FeatureCoordinate>>{
        Ok(self.anchor_names().get(index).map(|name|FeatureCoordinate{feature:(*name).into(),coordinate:Value::Null}))
    }
    fn capture_curve(&self,schema:u32,payload:&Value,index:usize,t:f64)->Result<Option<FeatureCoordinate>>{
        let Some(name)=self.curve_names().get(index)else{return Ok(None);};
        let curves=self.curves(schema,payload)?;
        let Some(coordinate)=curves.get(index).and_then(|curve|curve.capture_coordinate(t))else{return Ok(None);};
        Ok(Some(FeatureCoordinate{feature:(*name).into(),coordinate}))
    }
    /// Evaluate in object-local coordinates. Invalid features never silently
    /// relocate to a nearby feature.
    fn evaluate_feature(&self,schema:u32,payload:&Value,feature:&FeatureCoordinate)->Result<Option<Point>>{
        if feature.coordinate.is_null(){
            let Some(i)=self.anchor_names().iter().position(|name|*name==feature.feature.as_str())else{return Ok(None);};
            return Ok(self.anchors(schema,payload)?.get(i).copied());
        }
        let Some(i)=self.curve_names().iter().position(|name|*name==feature.feature.as_str())else{return Ok(None);};
        let curves=self.curves(schema,payload)?;
        let Some(curve)=curves.get(i)else{return Ok(None);};
        Ok(curve.resolve_coordinate(&feature.coordinate).filter(|t|curve.domain().contains(*t)).map(|t|curve.point_at(t)))
    }
}

/// The returned curve borrows the provider lease; its executable implementation
/// cannot outlive the resolved composition.
pub struct CurveGuide<'a> {
    curve: Box<dyn Curve>,
    representations:Option<Arc<RepresentationSet>>,
    transform: Transform,
    pub object_id: u64,
    _lease: &'a ContributionHandle<ObjectContribution>,
}
impl CurveGuide<'_> {
    pub fn project(&self,query:Point)->Option<Projection> { self.curve.project(query,self.transform) }
    pub fn closed(&self)->bool{self.curve.closed()}
    pub fn point_at(&self,t:f64)->Point{self.transform.apply(self.curve.point_at(self.curve.constrain_parameter(t)))}
    pub fn length(&self,start:f64,end:f64)->f64{self.curve.arc_length(start,end,self.transform)}
    /// Find the parameter at a requested arc distance in the current direction.
    /// Bounded curves stop at their domain boundary; closed curves may wrap.
    pub fn traversal_property(&self,id:&str,start:f64,end:f64,format:MeasurementFormat)->Option<f64>{
        self.curve.traversal_property(id,start,end,self.transform,format)
    }
    /// Numerically invert an exposed monotonic traversal property.
    pub fn parameter_at_property(&self,id:&str,start:f64,end:f64,target:f64,format:MeasurementFormat)->f64{
        let sign=(end-start).signum();
        if sign==0.||!target.is_finite(){return end;}
        if target<=0.{return start;}
        let domain=self.curve.domain();
        let mut hi=(end-start).abs();
        let parameter=|span:f64|if self.closed(){start+sign*span}else{domain.clamp(start+sign*span)};
        let value=|span:f64|self.traversal_property(id,start,parameter(span),format).unwrap_or(f64::NAN);
        let current=value(hi);
        if !current.is_finite()||(target-current).abs()<1e-8{return end;}
        if target>current{
            for _ in 0..32{
                let next=hi*2.;
                if parameter(next)==parameter(hi){return parameter(hi);}
                hi=next;
                if value(hi)>=target{break;}
            }
            if value(hi)<target{return end;}
        }
        let mut lo=0.;
        for _ in 0..36{
            let mid=(lo+hi)/2.;
            if value(mid)<target{lo=mid;}else{hi=mid;}
        }
        parameter((lo+hi)/2.)
    }
    pub fn traversal_details(&self,start:f64,end:f64,view:Viewport,out:&mut Presentation){self.curve.traversal_details(start,end,self.transform,view,out)}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum SnapKind{Anchor,Intersection,Curve}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
pub struct SnapHit{pub point:Point,pub distance:f64,pub kind:SnapKind}
/// Named contributed curve and its provider-owned persistent coordinate.
/// The serialized parameter key remains a single value: simple curves
/// use a number, while named composites retain their component path.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct CurveLocation{pub object_id:u64,pub feature:String,#[serde(rename="parameter")]pub coordinate:Value}
impl CurveLocation{
    fn capture(object_id:u64,feature:String,curve:&dyn Curve,t:f64)->Option<Self>{
        if !curve.domain().contains(t)||feature.is_empty(){return None;}
        let coordinate=curve.capture_coordinate(t)?;
        let location=Self{object_id,feature,coordinate};
        let restored=location.seed(curve)?;
        // Validate the provider's inverse mapping before making it the
        // persisted authority. Closed 0/1 coordinates denote one seam.
        let delta=(curve.constrain_parameter(t)-curve.constrain_parameter(restored)).abs();
        let delta=if curve.closed(){delta.min(1.-delta)}else{delta};
        let scale=t.abs().max(restored.abs()).max(curve.domain().finite_span().unwrap_or(0.));
        if delta>32.*f64::EPSILON*scale{return None;}
        Some(location)
    }
    fn seed(&self,curve:&dyn Curve)->Option<f64>{
        if self.coordinate.is_null(){return None;}
        curve.resolve_crossing_coordinate(&self.coordinate).filter(|t|curve.domain().contains(*t))
    }
    fn refresh(&self,curve:&dyn Curve,t:f64)->Option<Self>{
        let previous=self.seed(curve)?;
        // Do not re-capture a stationary shared endpoint through the
        // adjacent component merely because it owns the parent boundary.
        // If the root actually moves, capture its current native location.
        if curve.domain().contains(t)&&curve.constrain_parameter(previous)==curve.constrain_parameter(t){
            return Some(self.clone());
        }
        Self::capture(self.object_id,self.feature.clone(),curve,t)
    }
    fn valid(&self)->bool{!self.feature.is_empty()&&!self.coordinate.is_null()}
}
/// An oriented crossing retains both curve inputs atomically.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct CurveIntersection{pub curves:[CurveLocation;2],pub orientation:i8}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct SnapMatch{pub hit:SnapHit,pub target:Option<GeometryAnchor>,#[serde(default,skip_serializing_if="Option::is_none")]pub intersection:Option<CurveIntersection>}
/// Refine a nearby crossing in the parameters of two contributed curves.
/// Bounded local solver: parallel/coincident and ill-conditioned crossings
/// deliberately do not masquerade as exact snap points.
fn refine_crossing(c:&Contributions,a:&CurveGuide<'_>,b:&CurveGuide<'_>,u:f64,v:f64,error:f64)->Option<(Point,f64,f64,i8)>{
    refine_with_views(c,a.curve.as_ref(),a.transform,a.representations.as_deref(),b.curve.as_ref(),b.transform,b.representations.as_deref(),u,v,error)
}
fn refine_with_views(c:&Contributions,a:&dyn Curve,ta:Transform,ra:Option<&RepresentationSet>,b:&dyn Curve,tb:Transform,rb:Option<&RepresentationSet>,u:f64,v:f64,error:f64)->Option<(Point,f64,f64,i8)>{
    if let (Some(ra),Some(rb))=(ra,rb){
        if let crate::SolverOutcome::Solved(points)=mathematical_views::circle_pair_crossings(ra,rb){
            let (u,v)=mathematical_views::candidate_seeds(a,ta,b,tb,u,v,error,points)?;
            return refine_curve_crossing(a,ta,b,tb,u,v,error);
        }
        if let Some(hit)=mathematical_views::optimized_crossing(&c.intersection_solvers,a,ta,ra,b,tb,rb,u,v,error){
            return Some(hit);
        }
    }
    refine_curve_crossing(a,ta,b,tb,u,v,error)
}
pub(crate) fn refine_curve_crossing(a:&dyn Curve,ta:Transform,b:&dyn Curve,tb:Transform,mut u:f64,mut v:f64,error:f64)->Option<(Point,f64,f64,i8)>{
    if !error.is_finite()||error<=0.||!u.is_finite()||!v.is_finite()||!a.domain().valid()||!b.domain().valid(){return None;}
    u=a.constrain_parameter(u);v=b.constrain_parameter(v);
    let at=|c:&dyn Curve,t:Transform,u:f64|t.apply(c.point_at(c.constrain_parameter(u)));
    for _ in 0..16{
        let p=at(a,ta,u);let q=at(b,tb,v);let d=q-p;
        let x=a.derivative(u,ta)?;let y=b.derivative(v,tb)?;
        let nx=x.x.hypot(x.y);let ny=y.x.hypot(y.y);
        if !nx.is_finite()||!ny.is_finite()||nx<=0.||ny<=0.{return None;}
        // Normalize columns separately to avoid overflow/underflow in
        // their product and in the determinant. Restore parameter units
        // only after solving for distances along the tangent directions.
        let x=x/nx;let y=y/ny;let det=x.y*y.x-x.x*y.y;
        if !det.is_finite()||det.abs()<1e-7{return None;}
        let residual=d.x.hypot(d.y);
        if !residual.is_finite(){return None;}
        if residual<=error{
            let point=Point::new(p.x/2.+q.x/2.,p.y/2.+q.y/2.);
            return Some((point,u,v,if det>0.{1}else{-1}));
        }
        let du=((-d.x*y.y+d.y*y.x)/det)/nx;let dv=((x.x*d.y-x.y*d.x)/det)/ny;
        if !du.is_finite()||!dv.is_finite(){return None;}
        // Scale the coupled Newton step together. Independently clipping
        // its two coordinates changes the search direction and may jump
        // towards a different crossing. Accept only decreasing residuals.
        let limit=|domain:CurveDomain,step:f64|{
            if step==0.{1.}else{(domain.limit_step(step)/step).abs().min(1.)}
        };
        let mut fraction=limit(a.domain(),du).min(limit(b.domain(),dv));
        let mut accepted=None;
        for _ in 0..12{
            let nu=u+du*fraction;let nv=v+dv*fraction;
            if nu.is_finite()&&nv.is_finite(){
                let nu=a.constrain_parameter(nu);let nv=b.constrain_parameter(nv);
                if nu==u&&nv==v{break;}
                let difference=at(b,tb,nv)-at(a,ta,nu);
                let next=difference.x.hypot(difference.y);
                if next.is_finite()&&next<residual{
                    accepted=Some((nu,nv));break;
                }
            }
            fraction*=0.5;
        }
        let (nu,nv)=accepted?;
        u=nu;v=nv;
    }
    None
}
impl SnapHit {
    /// Shared fallback for callers drawing standalone snap feedback.
    pub fn draw(self, view: Viewport, out: &mut Vec<Primitive>) {
        crate::construction_ink::ConstructionInk::new(Color(255,255,255))
            .snap(self, view, None, out);
    }
}
// Opt-in equivalence is stronger than path consumption or reverse editing.
pub(crate) fn equivalent_source<'a>(c:&Contributions,d:&'a Document,o:&Object)->Option<&'a Object>{
    let source=d.object(o.path_source?)?;
    let provider=c.objects.get(&o.type_id)?;
    (provider.0.equivalent_geometry_source_type()==Some(source.type_id.as_str())).then_some(source)
}
impl ToolRead<'_> {
    /// Expand exclusions to source identities and their movable defining
    /// points. External constrained geometry remains eligible for snapping.
    pub(crate) fn geometry_snap_exclusions(&self,ids:&BTreeSet<u64>)->BTreeSet<u64>{
        let mut excluded=ids.clone();
        let mut pending:Vec<_>=ids.iter().copied().collect();
        while let Some(id)=pending.pop(){
            let Some(o)=self.document.object(id)else{continue;};
            if let Some(source)=equivalent_source(self.contributions,self.document,o){
                if excluded.insert(source.id){pending.push(source.id);}
            }
            for point in o.geometry_bindings.values().filter_map(|b|independent_binding_target(self.contributions,self.document,b)){
                excluded.insert(point);
            }
        }
        excluded
    }
    pub(crate) fn unique_snap_candidate(&self,o:&Object,excluded:&BTreeSet<u64>)->bool{
        if o.geometry_unavailable||excluded.contains(&o.id){return false;}
        if let Some(source)=equivalent_source(self.contributions,self.document,o){
            if excluded.contains(&source.id){return false;}
            // Hidden definitions must not suppress a visible appearance.
            if self.document.layers().iter().any(|l|l.id==source.layer&&l.visible)
                && self.contributions.objects.get(&source.type_id).and_then(|p|p.0.geometry()).is_some(){
                return false;
            }
        }
        true
    }
    /// Align a moving semantic handle along its permitted world-space axis.
    /// A nearby anchor may share the axial coordinate without coinciding
    /// with the handle. The caller validates that the edited shape really
    /// reaches the projected position before drawing any feedback.
    pub fn snap_axis_alignment(&self,query:Point,axis:Point,tolerance:f64,exclude:&BTreeSet<u64>)->Result<Option<(Point,Point)>>{
        let len=axis.x.hypot(axis.y);
        if !len.is_finite()||len<=0.||!tolerance.is_finite()||tolerance<=0.||!query.x.is_finite()||!query.y.is_finite(){return Ok(None);}
        let n=Point::new(axis.x/len,axis.y/len);
        let reach=64./self.view.scale;
        let radius=reach+tolerance;
        let bounds=[query.x-radius,query.y-radius,query.x+radius,query.y+radius];
        let mut best:Option<(f64,f64,u64,Point,Point)>=None;
        let excluded=self.geometry_snap_exclusions(exclude);
        for o in self.semantic_candidates(bounds){
            if !self.unique_snap_candidate(o,&excluded){continue;}
            let Some(g)=self.contributions.objects.get(&o.type_id).and_then(|p|p.0.geometry())else{continue;};
            for local in g.anchors(o.schema,&o.payload)?{
                let anchor=o.transform.apply(local);
                let d=Point::new(anchor.x-query.x,anchor.y-query.y);
                let shift=d.x*n.x+d.y*n.y;
                let gap=(d.x*n.y-d.y*n.x).abs();
                if shift.abs()>tolerance||gap>reach||!shift.is_finite()||!gap.is_finite(){continue;}
                let projected=Point::new(query.x+n.x*shift,query.y+n.y*shift);
                let key=(shift.abs(),gap,o.id);
                if best.as_ref().is_none_or(|(a,b,id,_,_)|key<( *a,*b,*id)){
                    best=Some((key.0,key.1,key.2,projected,anchor));
                }
            }
        }
        Ok(best.map(|(_,_,_,projected,anchor)|(projected,anchor)))
    }
    /// Align a translated segment to a semantic anchor without leaving its axis.
    pub fn snap_segment_along(&self,a:Point,b:Point,axis:Point,tolerance:f64)->Result<Option<(Point,SnapHit)>>{
        let len=axis.x.hypot(axis.y);if !len.is_finite()||len<=0.||!tolerance.is_finite()||tolerance<0.{return Ok(None);}
        let n=Point::new(axis.x/len,axis.y/len);let v=Point::new(b.x-a.x,b.y-a.y);
        let det=n.x*v.y-n.y*v.x;let extent=v.x.hypot(v.y);
        if !det.is_finite()||extent==0.||det.abs()<extent*1e-8{return Ok(None);}
        let margin=tolerance/extent;
        let mut best:Option<(Point,SnapHit)>=None;
        let pad=tolerance*2.;
        let bounds=[a.x.min(b.x)-pad,a.y.min(b.y)-pad,a.x.max(b.x)+pad,a.y.max(b.y)+pad];
        let excluded=BTreeSet::new();
        for o in self.semantic_candidates(bounds){
                if !self.unique_snap_candidate(o,&excluded){continue;}
                let Some(geometry)=self.contributions.objects.get(&o.type_id).and_then(|p|p.0.geometry())else{continue;};
                for local in geometry.anchors(o.schema,&o.payload)?{
                    let point=o.transform.apply(local);let d=Point::new(point.x-a.x,point.y-a.y);
                    let shift=(d.x*v.y-d.y*v.x)/det;
                    let t=(n.x*d.y-n.y*d.x)/det;
                    if shift.abs()<=tolerance&&t>=-margin&&t<=1.+margin&&best.as_ref().is_none_or(|(_,hit)|shift.abs()<hit.distance){
                        best=Some((Point::new(n.x*shift,n.y*shift),SnapHit{point,distance:shift.abs(),kind:SnapKind::Anchor}));
                    }
                }
        }
        Ok(best)
    }
    /// Reference geometry is explicitly requested by a tool. Use the
    /// same local geometry and transform as normal objects, without paint.
    pub fn reference_overlay(&self,out:&mut Vec<Primitive>)->Result<()>{
        self.reference_overlay_except(out,&BTreeSet::new())
    }
    // Adjustment previews already contribute proposed reference paths for
    // changed objects. Retain the ordinary overlay for everything else.
    pub(crate) fn reference_overlay_except(&self,out:&mut Vec<Primitive>,excluded:&BTreeSet<u64>)->Result<()>{
        self.reference_overlay_transformed(out,excluded,&BTreeMap::new())
    }
    pub(crate) fn selection_references_visible(&self,scope:Option<crate::SelectionScope>)->Result<bool>{
        if let Some(scope)=scope{return Ok(scope!=crate::SelectionScope::Artwork);}
        if self.profile.is_construction()||matches!(self.settings["scope"].as_str(),Some("construction"|"both")){return Ok(true);}
        for id in self.selection{
            if let Some(o)=self.document.object(*id){
                if let Some(provider)=self.contributions.objects.get(&o.type_id){
                    if provider.0.reference_paths(o.schema,&o.payload)?.is_some(){return Ok(true);}
                }
            }
        }
        Ok(false)
    }
    pub(crate) fn reference_overlay_transformed(&self,out:&mut Vec<Primitive>,excluded:&BTreeSet<u64>,transforms:&BTreeMap<u64,Transform>)->Result<()>{
        let ink = crate::construction_ink::ConstructionInk::from_document(self.document,self.fallback_paper);
        let mut points = Vec::new();
        for layer in self.document.scoped_layers(self.document.layer_scope(self.active_layer)).filter(|l|self.document.layer_access(l.id,false)){
            for o in self.document.objects().iter().filter(|o|o.layer==layer.id&&!o.geometry_unavailable&&!excluded.contains(&o.id)){
                let Some(provider)=self.contributions.objects.get(&o.type_id)else{continue;};
                let transform=transforms.get(&o.id).copied().unwrap_or(o.transform);
                if let Some(paths)=reference_object_paths(provider.0.as_ref(),o,transform,self.view,self.screen_extent,0.42,ink)?{
                    if provider.0.geometry().and_then(|g|g.independent_point_handle()).is_some() {
                        points.extend(paths);
                    } else { out.extend(paths); }
                }
            }
        }
        // A guide must never overpaint a saved point, irrespective of creation order.
        out.extend(points);
        Ok(())
    }

    pub(crate) fn draw_snap_marker(&self, hit: SnapHit, out: &mut Vec<Primitive>) -> Result<()> {
        let p = hit.point;
        let r = 1e-6 / self.view.scale;
        let mut saved = None;
        if hit.kind != SnapKind::Curve {
            for object in self.semantic_candidates([p.x-r,p.y-r,p.x+r,p.y+r]) {
                let Some(provider)=self.contributions.objects.get(&object.type_id)else{continue;};
                if !provider.0.reference_only() || !self.document.layers().iter().any(|layer|layer.visible&&layer.id==object.layer){continue;}
                if let Some(anchor)=point_reference(provider.0.as_ref(),object,object.transform)? {
                    if (anchor.x-p.x).hypot(anchor.y-p.y)<=r {
                        let crossing=object.intersection.is_some();
                        saved=Some(saved.unwrap_or(false)||crossing);
                    }
                }
            }
        }
        crate::construction_ink::ConstructionInk::from_document(self.document,self.fallback_paper).snap(hit,self.view,saved,out);
        Ok(())
    }
    /// Pick an editable reference of the requested type, including anchors
    /// with no curve representation.
    pub fn nearest_reference(&self,type_id:&str,query:Point,tolerance:f64)->Result<Option<u64>>{
        self.nearest_reference_matching(Some(type_id),query,tolerance,false)
    }
    /// Cross-tool selection is restricted to actual reference providers.
    pub fn nearest_editable_reference(&self,query:Point,tolerance:f64)->Result<Option<u64>>{
        self.nearest_reference_matching(None,query,tolerance,false)
    }
    /// Normal selection can select derived references with no payload
    /// editing capability. Construction creation retains its stricter
    /// editable-reference query.
    pub fn nearest_selectable_reference(&self,query:Point,tolerance:f64)->Result<Option<u64>>{
        self.nearest_reference_matching(None,query,tolerance,true)
    }
    fn nearest_reference_matching(&self,type_id:Option<&str>,query:Point,tolerance:f64,select_paths:bool)->Result<Option<u64>>{
        if !query.x.is_finite()||!query.y.is_finite()||!tolerance.is_finite()||tolerance<0.{return Err("invalid reference query".into());}
        let mut best:Option<(f64,u64)>=None;
        let mut best_point:Option<(f64,u64)>=None;
        let mut best_path:Option<(f64,u64)>=None;
        let bounds=[query.x-tolerance,query.y-tolerance,query.x+tolerance,query.y+tolerance];
        for o in self.semantic_candidates(bounds){
            if type_id.is_some_and(|ty|o.type_id!=ty)||self.document.editable_object(o.id).is_none(){continue;}
            let Some(provider)=self.contributions.objects.get(&o.type_id)else{continue;};
            if select_paths{
                if !provider.0.reference_only(){continue;}
                if provider.0.geometry().is_none(){
                    if let Some(paths)=provider.0.reference_paths(o.schema,&o.payload)?{
                        if let Some(d)=crate::interaction::reference_path_distance(&paths,o.transform,query){
                            if d<=tolerance&&best_path.is_none_or(|(old,id)|d<old||(d==old&&o.id>id)){
                                best_path=Some((d,o.id));
                            }
                        }
                    }
                    continue;
                }
            }else if type_id.is_none()&&(provider.0.editing().is_none()||provider.0.reference_paths(o.schema,&o.payload)?.is_none()){continue;}
            let Some(geometry)=provider.0.geometry()else{continue;};
            let curves=geometry.curves(o.schema,&o.payload)?;
            for distance in geometry.anchors(o.schema,&o.payload)?.into_iter().map(|p|{
                let p=o.transform.apply(p);(p.x-query.x).hypot(p.y-query.y)
            }).chain(curves.iter().filter_map(|c|c.project(query,o.transform).map(|p|p.distance))){
                if distance<=tolerance{
                    if geometry.independent_point_handle().is_some()&&best_point.is_none_or(|(d,id)|distance<d||(distance==d&&o.id<id)){best_point=Some((distance,o.id));}
                    if best.is_none_or(|(d,id)|distance<d||(distance==d&&o.id<id)){best=Some((distance,o.id));}
                }
            }
        }
        // A derived boundary overlaps its defining guides. Resolve near
        // ties in favor of the derived object, without stealing a closer
        // guide or a separately editable defining point.
        let best=best_path.filter(|(d,_)|best.is_none_or(|(old,_)|*d<=old+0.5/self.view.scale)).or(best);
        Ok(best_point.or(best).map(|(_,id)|id))
    }
    /// Local arrangement for construction tools. Use the existing semantic
    /// broad phase and deduplicate equivalent artwork/guide providers.
    /// Full finite curves preserve native endpoints; only unbounded
    /// curves have artificial clip endpoints. The caller supplies a world
    /// scope large enough for the desired local arrangement.
    pub fn construction_arrangement(&self,bounds:[f64;4],error:f64,excluded:&BTreeSet<u64>)->Result<Arrangement>{
        if !bounds.iter().all(|v|v.is_finite())||bounds[0]>=bounds[2]||bounds[1]>=bounds[3]||
            !error.is_finite()||error<=0.{return Err("invalid construction scope".into());}
        let mut sources=vec![];
        let mut sampled=vec![];
        // Identical closed provider geometry is one boundary, not a second
        // face. Require exactly the same authored/materialized inputs;
        // sampled proximity alone cannot prove coincident geometry.
        let mut seen_closed=BTreeSet::new();
        let mut candidates=self.semantic_candidates(bounds);
        candidates.sort_unstable_by_key(|object|object.id);
        for object in candidates{
            if !self.unique_snap_candidate(object,excluded){continue;}
            let Some(provider)=self.contributions.objects.get(&object.type_id)else{continue;};
            if !provider.0.reference_only(){continue;}
            let Some(geometry)=provider.0.geometry()else{continue;};
            let curves=geometry.curves(object.schema,&object.payload)?;
            let duplicate_closed=if curves.iter().any(|curve|curve.closed()){
                let key=(object.type_id.as_str(),object.schema,object.transform.0.map(f64::to_bits),
                    serde_json::to_string(&object.payload)?);
                !seen_closed.insert(key)
            }else{false};
            for (index,curve) in curves.into_iter().enumerate(){
                if duplicate_closed&&curve.closed(){continue;}
                let Some(feature)=geometry.curve_names().get(index)else{continue;};
                if let Some(sample)=crate::sample_arrangement_curve(object.id,feature,curve.as_ref(),object.transform,bounds,error)?{
                    let views=self.contributions.mathematical_views(object,index,curve.as_ref());
                    sources.push((curve,object.transform,views));
                    sampled.push(sample);
                }
            }
        }
        let eps=(error*1e-5).max(1e-8);
        crate::build_arrangement(&sampled,eps,|i,u,j,v|{
            let (a,ta,ra)=&sources[i];let (b,tb,rb)=&sources[j];
            if let Some((point,x,y,_))=refine_with_views(self.contributions,a.as_ref(),*ta,Some(ra.as_ref()),b.as_ref(),*tb,Some(rb.as_ref()),u,v,eps*0.25){
                // Preserve the unwrapped branch nearest each chord seed.
                let x=if a.closed(){x+(u-x).round()}else{x};
                let y=if b.closed(){y+(v-y).round()}else{y};
                Ok(Some((x,y,point)))
            }else{
                // A verified tangential contact at a sampled native
                // parameter is a topological meeting, not an oriented
                // crossing. The intersection-binding solver correctly
                // rejects its singular Jacobian. Accept only equality
                // at floating-point roundoff, never chord proximity.
                let x=a.constrain_parameter(u);let y=b.constrain_parameter(v);
                let p=ta.apply(a.point_at(x));let q=tb.apply(b.point_at(y));
                let roundoff=64.*f64::EPSILON*p.x.abs().max(p.y.abs()).max(q.x.abs()).max(q.y.abs()).max(1.);
                let residual=(p-q).hypot();
                let tangent=a.derivative(x,*ta).zip(b.derivative(y,*tb)).is_some_and(|(da,db)|{
                    let na=da.hypot();let nb=db.hypot();
                    na.is_finite()&&nb.is_finite()&&na>0.&&nb>0.&&{let da=da/na;let db=db/nb;(da.x*db.y-da.y*db.x).abs()<1e-7}
                });
                if residual.is_finite()&&residual<=roundoff.min(eps*0.25)&&tangent{
                    Ok(Some((u,v,Point::new(p.x/2.+q.x/2.,p.y/2.+q.y/2.))))
                }else{Ok(None)}
            }
        })
    }
    /// Convert selected face boundaries or selected guide chains into
    /// persistent native span relations. Artificial viewport endpoints
    /// cannot become authoritative construction vertices.
    pub fn arrangement_region_relation(&self,arrangement:&Arrangement,paths:&[(bool,Vec<i64>)],error:f64)->Result<RegionRelation>{
        let mut result=RegionRelation{paths:vec![],error};
        let mut incident=BTreeMap::<usize,Vec<(usize,usize)>>::new();
        for (i,e) in arrangement.edges.iter().enumerate(){
            for j in 0..2{incident.entry(e.vertices[j]).or_default().push((i,j));}
        }
        // Adjacent spans of one feature may have different integer lifts
        // of a closed unit-period coordinate. Join only equal orientations
        // and genuinely contiguous endpoints, never unrelated branches.
        let periodic=|s:&CurveSpan|arrangement.periodic_features.get(&s.object_id).is_some_and(|names|names.contains(&s.feature));
        let joined_end=|a:&CurveSpan,b:&CurveSpan|->Option<f64>{
            if a.object_id!=b.object_id||a.feature!=b.feature||
                (a.end-a.start).signum()!=(b.end-b.start).signum(){return None;}
            let delta=a.end-b.start;
            let shift=if periodic(a){delta.round()}else{0.};
            if (delta-shift).abs()>1e-10{return None;}
            let end=b.end+shift;
            if periodic(a)&&(end-a.start).abs()>1.+1e-8{return None;}
            Some(end)
        };
        for (closed,path) in paths{
            // Arrangement cuts, including the arbitrary parameter seam,
            // are not themselves persistent dependencies.
            let mut runs:Vec<(CurveSpan,[usize;2],i64,i64)>=vec![];
            for &h in path{
                let index=h.unsigned_abs().checked_sub(1).ok_or("invalid directed edge")? as usize;
                let edge=arrangement.edges.get(index).ok_or("unknown arrangement edge")?;
                let mut span=edge.span.clone();
                let vertices=arrangement.directed_vertices(h)?;
                if h<0{std::mem::swap(&mut span.start,&mut span.end);}
                if vertices.iter().any(|&v|arrangement.clipped_vertices.get(v)!=Some(&false)){
                    return Err("segment ends at artificial viewport boundary".into());
                }
                if let Some((prior,ends,_,last))=runs.last_mut(){
                    if ends[1]!=vertices[0]{return Err("disconnected selected boundary".into());}
                    if let Some(end)=joined_end(prior,&span){
                        prior.end=end;ends[1]=vertices[1];*last=h;
                        continue;
                    }
                }
                runs.push((span,vertices,h,h));
            }
            if *closed&&runs.len()>1{
                let (first,start,_,last_edge)=runs.first().unwrap();
                let (last,end,_,_)=runs.last().unwrap();
                if end[1]!=start[0]{return Err("disconnected selected boundary".into());}
                if let Some(finish)=joined_end(last,first){
                    let vertex=start[1];let edge=*last_edge;
                    let (last,end,_,last_edge)=runs.last_mut().unwrap();
                    last.end=finish;end[1]=vertex;*last_edge=edge;
                    runs.remove(0);
                }
            }
            let mut spans=vec![];
            for (position,(span,vertices,_,_)) in runs.iter().enumerate(){
                let mut span=span.clone();
                let guide=named_curve(self.contributions,self.document,span.object_id,&span.feature)?;
                let mut crossings=[None,None];
                // A complete single-feature loop has no crossing endpoints.
                // Canonicalize it independently of which arrangement edge
                // happened to be first, preserving the selected orientation.
                if *closed&&runs.len()==1&&guide.closed()&&vertices[0]==vertices[1]&&
                    ((span.end-span.start).abs()-1.).abs()<=1e-10{
                    (span.start,span.end)=if span.end>span.start{(0.,1.)}else{(1.,0.)};
                    spans.push(RegionSpan{span,crossings});
                    continue;
                }
                for (j,vertex) in vertices.iter().copied().enumerate(){
                    if arrangement.clipped_vertices.get(vertex)!=Some(&false){return Err("segment ends at artificial viewport boundary".into());}
                    let t=if j==0{span.start}else{span.end};
                    let mut candidates=incident.get(&vertex).ok_or("missing arrangement vertex")?.clone();
                    candidates.sort_unstable();
                    // A boundary turn is defined by the two selected
                    // neighboring spans, not an arbitrary third guide
                    // incident at the same vertex. Bind both ends of
                    // that turn to the same pair of source features.
                    let neighbor=if j==0{
                        position.checked_sub(1).or_else(||(*closed).then_some(runs.len()-1))
                    }else if position+1<runs.len(){Some(position+1)}
                    else if *closed{Some(0)}else{None};
                    if let Some(position)=neighbor{
                        let (_,_,first,last)=&runs[position];
                        let directed=if j==0{*last}else{*first};
                        let other=directed.unsigned_abs().checked_sub(1).ok_or("invalid neighboring edge")? as usize;
                        let e=arrangement.edges.get(other).ok_or("unknown neighboring edge")?;
                        let k=if directed>0{1-j}else{j};
                        if e.vertices[k]!=vertex{return Err("disconnected selected boundary".into());}
                        if e.span.object_id!=span.object_id||e.span.feature!=span.feature{
                            candidates=vec![(other,k)];
                        }else if guide.closed()&&(t-guide.curve.domain().min).abs().min((t-guide.curve.domain().max).abs())<=1e-8{
                            // A seam is a fixed intrinsic endpoint, not
                            // a dependency on an incidental cutter.
                            candidates.clear();
                        }
                    }
                    // Open endpoints still need their actual crossing or
                    // intrinsic endpoint; interior contiguous cuts are gone.
                    for (other,k) in candidates{
                        let e=&arrangement.edges[other];
                        if e.span.object_id==span.object_id&&e.span.feature==span.feature{continue;}
                        let other_guide=named_curve(self.contributions,self.document,e.span.object_id,&e.span.feature)?;
                        let u=if k==0{e.span.start}else{e.span.end};
                        if let Some((point,x,y,orientation))=refine_crossing(self.contributions,&guide,&other_guide,t,u,1e-8){
                            if (point-arrangement.vertices[vertex]).hypot()>1e-6{continue;}
                            let Some(a)=CurveLocation::capture(span.object_id,span.feature.clone(),guide.curve.as_ref(),x)else{continue;};
                            let Some(b)=CurveLocation::capture(e.span.object_id,e.span.feature.clone(),other_guide.curve.as_ref(),y)else{continue;};
                            crossings[j]=Some(CurveIntersection{curves:[a,b],orientation});
                            break;
                        }
                    }
                    // Intrinsic endpoints and closed seams can remain fixed
                    // parameters. A split interior needs a crossing branch.
                    let domain=guide.curve.domain();
                    let native=if guide.closed(){guide.curve.constrain_parameter(t)}else{t};
                    let intrinsic=(native-domain.min).abs()<=1e-8||(native-domain.max).abs()<=1e-8;
                    if crossings[j].is_none()&&!intrinsic{return Err("unresolved persistent segment endpoint".into());}
                }
                spans.push(RegionSpan{span,crossings});
            }
            result.paths.push(RegionPath{closed:*closed,spans});
        }
        result.validate()?;
        // Prove connectivity with the same resolver used after edits.
        Ok(resolve_region(self.contributions,self.document,&result,Transform::default())?.0)
    }
    pub fn arrangement_area_relation(&self,arrangement:&Arrangement,faces:&BTreeSet<usize>,error:f64)->Result<RegionRelation>{
        let paths:Vec<_>=arrangement.selected_area_paths(faces)?.into_iter().map(|p|(true,p)).collect();
        self.arrangement_region_relation(arrangement,&paths,error)
    }
    pub fn arrangement_segment_relation(&self,arrangement:&Arrangement,edges:&BTreeSet<usize>,error:f64)->Result<RegionRelation>{
        self.arrangement_region_relation(arrangement,&arrangement.selected_edge_paths(edges)?,error)
    }
    /// Preview a proposed region edit or deletion with the same dependency
    /// reconciliation as commit. The current snapshot is never modified.
    /// Rebuild the reference overlay without stale selected boundaries;
    /// linked painted appearances receive their proposed render groups.
    pub fn preview_region_edit(&self,id:u64,relation:Option<&RegionRelation>)->Result<GesturePreview>{
        let mut next=self.document.clone();
        let mut preview=GesturePreview::new(self.view);
        preview.replace_overlay=true;
        if let Some(relation)=relation{
            next.bind_region_source(id,relation.clone())?;
            reconcile_geometry_bindings(self.contributions,self.document,&mut next)?;
            preview_geometry_delta(self.contributions,self.document,&next,&mut preview,false,self.screen_extent,self.fallback_paper)?;
        }else{
            let ids=BTreeSet::from([id]);
            preview.hidden_objects=next.removal_closure(&ids)?;
            next.remove_many(&ids)?;
        }
        let mut excluded=preview.hidden_objects.clone();
        excluded.extend(preview.reference_overrides.iter().copied());
        excluded.insert(id);
        let mut refs=vec![];
        self.reference_overlay_except(&mut refs,&excluded)?;
        refs.append(&mut preview.paths);
        preview.paths=refs;
        Ok(preview)
    }
    /// Read-only materialization used by plugin preview and commit alike.
    pub fn materialize_region(&self,relation:&RegionRelation)->Result<Vec<Vec<PathCommand>>>{
        Ok(resolve_region(self.contributions,self.document,relation,Transform::default())?.1)
    }
    /// Read an object's finite source geometry in document coordinates.
    pub fn source_paths_world(&self,id:u64)->Result<Option<Vec<Vec<PathCommand>>>>{
        let Some(o)=self.document.object(id).filter(|o|!o.geometry_unavailable)else{return Ok(None);};
        let Some(provider)=self.contributions.objects.get(&o.type_id)else{return Ok(None);};
        Ok(provider.0.source_paths(o.schema,&o.payload)?.map(|paths|paths.into_iter().map(|p|
            p.iter().map(|c|c.transformed(o.transform)).collect()).collect()))
    }
    /// Conservative world-space extent of finite source geometry, without
    /// paint width or view clipping. Useful when editing a persistent
    /// selection whose defining curves are outside the current viewport.
    pub fn source_path_bounds_world(&self,id:u64)->Result<Option<[f64;4]>>{
        let Some(paths)=self.source_paths_world(id)?else{return Ok(None);};
        let primitives:Vec<_>=paths.into_iter().map(|commands|Primitive::Path{commands,fill:None,stroke:None}).collect();
        Ok(crate::interaction::conservative_bounds(&primitives,Transform::default()))
    }
    /// Resolve a source-capable object or follow its existing path-source
    /// chain (e.g. a quick shape whose definition owns the exact paths).
    /// Return the actual source identity to bind, not a copied appearance.
    pub fn finite_path_source(&self,id:u64)->Result<Option<(u64,Vec<Vec<PathCommand>>)>>{
        let mut current=id;let mut visited=BTreeSet::new();
        loop{
            if !visited.insert(current){return Err("cyclic path source".into());}
            let Some(o)=self.document.object(current)else{return Ok(None);};
            if let Some(paths)=self.source_paths_world(current)?{
                if !paths.is_empty(){return Ok(Some((current,paths)));}
            }
            let Some(next)=o.path_source else{return Ok(None);};current=next;
        }
    }
    /// Visible locked layers remain useful as construction references.
    pub fn nearest_curve(&self,query:Point,tolerance:f64)->Result<Option<CurveGuide<'_>>> {
        if !tolerance.is_finite() || tolerance<0. || !query.x.is_finite() || !query.y.is_finite() { return Err("invalid snap query".into()); }
        let mut best:Option<CurveGuide<'_>>=None;
        let mut distance=tolerance;
        let bounds=[query.x-tolerance,query.y-tolerance,query.x+tolerance,query.y+tolerance];
        let excluded=BTreeSet::new();
        for object in self.semantic_candidates(bounds) {
                if !self.unique_snap_candidate(object,&excluded){continue;}
                let Some(provider)=self.contributions.objects.get(object.type_id.as_str()) else { continue; };
                let Some(geometry)=provider.0.geometry() else { continue; };
                for curve in geometry.curves(object.schema,&object.payload)? {
                    if let Some(hit)=curve.project(query,object.transform) {
                        if hit.parameter.is_finite()&&hit.distance<=distance && (best.is_none() || hit.distance<distance) {
                            distance=hit.distance;
                            best=Some(CurveGuide{curve,representations:None,transform:object.transform,object_id:object.id,_lease:provider});
                        }
                    }
                }
        }
        Ok(best)
    }
    /// Pick the curve itself, not an unrelated anchor or nearby crossing.
    /// Coincident hits with different axes require choosing a side.
    pub(crate) fn capture_curve_direction(&self,query:Point,tolerance:f64,straight_only:bool)->Result<Option<(GeometryAnchor,Point,kurbo::Vec2)>>{
        let bounds=[query.x-tolerance,query.y-tolerance,query.x+tolerance,query.y+tolerance];
        let excluded=BTreeSet::new();
        let tie=1e-6*tolerance.max(1.);
        let mut best:Option<(GeometryAnchor,Projection,Option<kurbo::Vec2>)>=None;
        let mut ambiguous=false;
        for o in self.semantic_candidates(bounds){
            if !self.unique_snap_candidate(o,&excluded){continue;}
            let Some(g)=self.contributions.objects.get(&o.type_id).and_then(|p|p.0.geometry())else{continue;};
            for (i,c) in g.curves(o.schema,&o.payload)?.into_iter().enumerate(){
                let Some(hit)=c.project(query,o.transform).filter(|p|p.distance<=tolerance&&c.domain().contains(p.parameter))else{continue;};
                if best.as_ref().is_some_and(|(_,p,_)|hit.distance>p.distance+tie){continue;}
                if straight_only&&self.contributions.mathematical_views(o,i,c.as_ref()).get::<AffineParametric>().is_none(){continue;}
                let Some(feature)=g.capture_curve(o.schema,&o.payload,i,hit.parameter)?else{continue;};
                if feature.coordinate.is_null(){continue;}
                let dir=local_curve_direction(c.as_ref(),hit.parameter,o.transform);
                if let Some((_,p,prior))=&best{
                    if (p.distance-hit.distance).abs()<=tie&&(p.point-hit.point).hypot()<=tie{
                        ambiguous|=prior.zip(dir).is_none_or(|(a,b)|a.dot(b).abs()<1.-1e-8);
                        continue;
                    }
                    if hit.distance>=p.distance{continue;}
                }
                best=Some((GeometryAnchor{weak:true,object_id:o.id,feature},hit,dir));
                ambiguous=false;
            }
        }
        Ok(best.and_then(|(a,p,d)|(!ambiguous).then_some((a,p.point,d?))))
    }

    /// Query tangent directions near a world-space point using the existing
    /// semantic broad phase. The caller decides which objects are eligible.
    pub fn nearby_tangents(&self,query:Point,tolerance:f64,eligible:impl Fn(u64)->bool)->Result<Vec<(f64,kurbo::Vec2)>>{
        if !tolerance.is_finite()||tolerance<0.||!query.x.is_finite()||!query.y.is_finite(){return Err("invalid tangent query".into());}
        let bounds=[query.x-tolerance,query.y-tolerance,query.x+tolerance,query.y+tolerance];
        let mut out=vec![];
        let excluded=BTreeSet::new();
        for object in self.semantic_candidates(bounds){
            if !eligible(object.id)||!self.unique_snap_candidate(object,&excluded)||equivalent_source(self.contributions,self.document,object).is_some_and(|s|!eligible(s.id)){continue;}
            let Some(g)=self.contributions.objects.get(&object.type_id).and_then(|p|p.0.geometry())else{continue;};
            for curve in g.curves(object.schema,&object.payload)?{
                if let Some(hit)=curve.project(query,object.transform).filter(|p|p.distance<=tolerance&&p.parameter.is_finite()){
                    if let Some(dir)=curve.tangent(hit.parameter,object.transform){out.push((hit.distance,dir));}
                }
            }
        }
        Ok(out)
    }
    /// Prefer nearby semantic points and crossings over curve interiors.
    /// Work is bounded to the eight closest eligible curve candidates.
    pub fn snap_hit(&self,query:Point,tolerance:f64)->Result<Option<SnapHit>>{
        Ok(self.snap_query(query,tolerance,false,&BTreeSet::new())?.map(|m|m.hit))
    }
    pub fn snap_match(&self,query:Point,tolerance:f64)->Result<Option<SnapMatch>>{
        self.snap_query(query,tolerance,true,&BTreeSet::new())
    }
    /// Editing a handle must not snap to its own pre-edit geometry.
    pub fn snap_hit_excluding(&self,query:Point,tolerance:f64,exclude:&BTreeSet<u64>)->Result<Option<SnapHit>>{
        Ok(self.snap_query(query,tolerance,false,exclude)?.map(|m|m.hit))
    }
    /// Resolve against current geometry independently of visibility and zoom.
    pub fn resolve_geometry_anchor(&self,target:&GeometryAnchor)->Result<Option<Point>>{
        resolve_anchor(self.contributions,self.document,target)
    }
    /// Resolve a contributed endpoint direction into document space.
    pub fn continuation_direction(&self,target:&GeometryAnchor)->Result<Option<Point>>{
        let Some(o)=self.document.object(target.object_id)else{return Ok(None);};
        let Some(g)=self.contributions.objects.get(o.type_id.as_str()).and_then(|p|p.0.geometry())else{return Ok(None);};
        let Some(d)=g.continuation_direction(o.schema,&o.payload,&target.feature)?else{return Ok(None);};
        let origin=o.transform.apply(Point::new(0.,0.));let p=o.transform.apply(d);
        let vector=Point::new(p.x-origin.x,p.y-origin.y);
        let len=vector.x.hypot(vector.y);
        Ok((len.is_finite()&&len>1e-12).then(||Point::new(vector.x/len,vector.y/len)))
    }
    fn snap_query(&self,query:Point,tolerance:f64,capture:bool,exclude:&BTreeSet<u64>)->Result<Option<SnapMatch>>{
        if !tolerance.is_finite()||tolerance<0.||!query.x.is_finite()||!query.y.is_finite(){return Err("invalid snap query".into());}
        let mut best:Option<(SnapHit,Option<(u64,usize)>)>=None;
        // A materialized point is an identity, not merely a coincident
        // geometric feature. Prefer it at numerical ties when capturing.
        let mut point_winner=false;
        let tie=1e-7*tolerance.max(1.);
        let mut curves:Vec<(CurveGuide<'_>,Projection,usize)>=vec![];
        let radius=tolerance*2.;
        let bounds=[query.x-radius,query.y-radius,query.x+radius,query.y+radius];
        let excluded=self.geometry_snap_exclusions(exclude);
        for object in self.semantic_candidates(bounds){
                if !self.unique_snap_candidate(object,&excluded){continue;}
                let Some(provider)=self.contributions.objects.get(object.type_id.as_str())else{continue;};
                let Some(geometry)=provider.0.geometry()else{continue;};
                for (index,anchor) in geometry.anchors(object.schema,&object.payload)?.into_iter().enumerate(){
                    let point=object.transform.apply(anchor);let distance=(point.x-query.x).hypot(point.y-query.y);
                    let named_point=capture&&geometry.independent_point_handle().is_some();
                    if distance<=tolerance&&best.is_none_or(|(p,_)|{
                        if (distance-p.distance).abs()<=tie&&named_point!=point_winner{named_point}
                        else{distance<p.distance}
                    }){
                        best=Some((SnapHit{point,distance,kind:SnapKind::Anchor},Some((object.id,index))));
                        point_winner=named_point;
                    }
                }
                for (index,curve) in geometry.curves(object.schema,&object.payload)?.into_iter().enumerate(){
                    let Some(hit)=curve.project(query,object.transform)else{continue;};
                    if hit.distance<=tolerance*2.{
                        let representations=Some(self.contributions.mathematical_views(object,index,curve.as_ref()));
                        curves.push((CurveGuide{curve,representations,transform:object.transform,object_id:object.id,_lease:provider},hit,index));
                        curves.sort_by(|a,b|a.1.distance.total_cmp(&b.1.distance));curves.truncate(8);
                    }
                }
        }
        let mut intersection=None;
        for i in 0..curves.len(){for j in i+1..curves.len(){
            let(a,x,ai)=&curves[i];let(b,y,bi)=&curves[j];
            if let Some((point,u,v,orientation))=refine_crossing(self.contributions,a,b,x.parameter,y.parameter,1e-7*tolerance.max(1.)){
                let distance=(point.x-query.x).hypot(point.y-query.y);
                if distance<=tolerance&&best.is_none_or(|(p,_)|distance<p.distance-if point_winner{tie}else{0.}){
                    best=Some((SnapHit{point,distance,kind:SnapKind::Intersection},None));
                    point_winner=false;
                    intersection=None;
                    if capture{
                        let location=|guide:&CurveGuide<'_>,index:usize,parameter:f64|->Option<CurveLocation>{
                            let object=self.document.object(guide.object_id)?;
                            let g=self.contributions.objects.get(&object.type_id)?.0.geometry()?;
                            let feature=g.curve_names().get(index)?.to_string();
                            CurveLocation::capture(guide.object_id,feature,guide.curve.as_ref(),parameter)
                        };
                        if let (Some(a),Some(b))=(location(a,*ai,u),location(b,*bi,v)){
                            intersection=Some(CurveIntersection{curves:[a,b],orientation});
                        }
                    }
                }
            }
        }}
        let make_target=|id,index,t:Option<f64>|->Result<Option<GeometryAnchor>>{
            if !capture{return Ok(None);}
            let Some(o)=self.document.object(id)else{return Ok(None);};
            let Some(g)=self.contributions.objects.get(o.type_id.as_str()).and_then(|p|p.0.geometry())else{return Ok(None);};
            let feature=match t{Some(t)=>g.capture_curve(o.schema,&o.payload,index,t)?,None=>g.capture_anchor(o.schema,&o.payload,index)?};
            Ok(feature.map(|feature|GeometryAnchor{weak:t.is_some(),object_id:id,feature}))
        };
        if let Some((hit,source))=best{
            let target=match source{Some((id,index))=>make_target(id,index,None)?,None=>None};
            return Ok(Some(SnapMatch{hit,target,intersection}));
        }
        let Some((guide,p,index))=curves.first().filter(|(_,p,_)|p.distance<=tolerance)else{return Ok(None);};
        let target=make_target(guide.object_id,*index,Some(p.parameter))?;
        Ok(Some(SnapMatch{hit:SnapHit{point:p.point,distance:p.distance,kind:SnapKind::Curve},target,intersection:None}))
    }
    pub fn snap(&self,query:Point,tolerance:f64)->Result<Point>{
        Ok(self.snap_hit(query,tolerance)?.map_or(query,|hit|hit.point))
    }
}

/// Resolve a plugin-defined anchor against a particular document snapshot.
fn resolve_anchor(c:&Contributions,d:&Document,target:&GeometryAnchor)->Result<Option<Point>>{
    let Some(o)=d.object(target.object_id).filter(|o|!o.geometry_unavailable)else{return Ok(None);};
    let Some(g)=c.objects.get(o.type_id.as_str()).and_then(|p|p.0.geometry())else{return Ok(None);};
    Ok(g.evaluate_feature(o.schema,&o.payload,&target.feature)?
        .map(|p|o.transform.apply(p)).filter(|p|p.x.is_finite()&&p.y.is_finite()))
}

/// Change a named curve coordinate without changing the source identity.
pub(crate) fn project_binding_coordinate(c:&Contributions,d:&Document,binding:&GeometryAnchor,world:Point)->Result<Option<GeometryAnchor>>{
    if binding.feature.coordinate.is_null(){return Ok(None);}
    let Some(o)=d.object(binding.object_id)else{return Err("missing curve source".into());};
    let Some(g)=c.objects.get(&o.type_id).and_then(|p|p.0.geometry())else{return Ok(None);};
    let Some(index)=g.curve_names().iter().position(|name|*name==binding.feature.feature.as_str())else{return Ok(None);};
    let curves=g.curves(o.schema,&o.payload)?;
    let curve=curves.get(index).ok_or("missing bound curve")?;
    let projection=curve.project(world,o.transform).ok_or("point projection failed")?;
    let feature=g.capture_curve(o.schema,&o.payload,index,curve.constrain_parameter(projection.parameter))?.ok_or("curve does not support a movable coordinate")?;
    Ok(Some(GeometryAnchor{weak:binding.weak,object_id:o.id,feature}))
}
/// Resolve a named curve against a proposed document snapshot.
fn named_curve<'a>(c:&'a Contributions,d:&Document,id:u64,feature:&str)->Result<CurveGuide<'a>>{
    let o=d.object(id).ok_or("missing curve parent")?;
    if o.geometry_unavailable{return Err(UnavailableGeometry("curve parent is unavailable").into());}
    let provider=c.objects.get(&o.type_id).ok_or("missing curve provider")?;
    let g=provider.0.geometry().ok_or("parent has no geometry")?;
    let index=g.curve_names().iter().position(|name|*name==feature).ok_or("curve feature no longer exists")?;
    let curve=g.curves(o.schema,&o.payload)?.into_iter().nth(index).ok_or("curve unavailable")?;
    let representations=Some(c.mathematical_views(o,index,curve.as_ref()));
    Ok(CurveGuide{curve,representations,transform:o.transform,object_id:o.id,_lease:provider})
}
/// At a named composite joint continue through a smooth join, but never
/// average across a corner. An ordinary trimmed endpoint is one-sided.
fn local_curve_direction(curve:&dyn Curve,t:f64,transform:Transform)->Option<kurbo::Vec2>{
    let d=curve.tangent(t,transform)?;
    let domain=curve.domain();
    if let Some(span)=domain.finite_span(){
        let h=span*1e-7;
        let at_joint=curve.breakpoints().iter().any(|b|(t-b).abs()<=span*1e-10);
        let at_seam=curve.closed()&&(t-domain.min).abs().min((t-domain.max).abs())<=span*1e-10;
        if at_joint||at_seam{
            let a=curve.tangent(curve.constrain_parameter(t-h),transform)?;
            let b=curve.tangent(curve.constrain_parameter(t+h),transform)?;
            if a.dot(b)<1.-1e-6{return None;}
        }
    }
    Some(d)
}
pub(crate) fn resolve_curve_direction(c:&Contributions,d:&Document,target:&GeometryAnchor)->Result<Option<(Point,kurbo::Vec2)>>{
    if target.feature.coordinate.is_null(){return Ok(None);}
    let Some(o)=d.object(target.object_id).filter(|o|!o.geometry_unavailable)else{return Ok(None);};
    let Some(g)=c.objects.get(&o.type_id).and_then(|p|p.0.geometry())else{return Ok(None);};
    let Some(i)=g.curve_names().iter().position(|name|*name==target.feature.feature)else{return Ok(None);};
    let Some(curve)=g.curves(o.schema,&o.payload)?.into_iter().nth(i)else{return Ok(None);};
    let Some(t)=curve.resolve_crossing_coordinate(&target.feature.coordinate).filter(|t|curve.domain().contains(*t))else{return Ok(None);};
    let p=o.transform.apply(curve.point_at(t));
    if !p.x.is_finite()||!p.y.is_finite(){return Ok(None);}
    Ok(local_curve_direction(curve.as_ref(),t,o.transform).map(|d|(p,d)))
}

pub(crate) fn straight_reference_length(ctx:&ToolRead<'_>,source:&GeometryAnchor)->Result<Option<f64>>{
    let guide=named_curve(ctx.contributions,ctx.document,source.object_id,&source.feature.feature)?;
    let Some(affine)=guide.representations.as_deref().and_then(|set|set.get::<AffineParametric>())else{return Ok(None);};
    Ok(guide.curve.domain().finite_span().map(|span|affine.direction.hypot()*span)
        .filter(|length|length.is_finite()&&*length>0.))
}

/// Borrow two positions on a single affine feature. The second sample
/// establishes an oriented baseline, without naming or depending on any
/// particular line, ray, or shape plugin.
pub(crate) fn affine_baseline(
    ctx:&ToolRead<'_>, source:&GeometryAnchor, vertex:Point, side:Option<Point>,
)->Result<Option<(GeometryAnchor,Point)>> {
    if source.feature.coordinate.is_null(){return Ok(None);}
    let guide=named_curve(ctx.contributions,ctx.document,source.object_id,&source.feature.feature)?;
    if guide.representations.as_ref().and_then(|set|set.get::<crate::AffineParametric>()).is_none(){
        return Ok(None);
    }
    let Some(pivot)=guide.curve.project(vertex,guide.transform)else{return Ok(None);};
    if pivot.distance*ctx.view.scale>1e-4{return Ok(None);}
    let Some(slope)=guide.curve.derivative(pivot.parameter,guide.transform)else{return Ok(None);};
    let speed=slope.hypot();
    if speed<=1e-12||!speed.is_finite(){return Ok(None);}
    let domain=guide.curve.domain();
    let forward=domain.max-pivot.parameter;
    let backward=pivot.parameter-domain.min;
    let direction=if let Some(side)=side {
        let v=side-vertex;
        if v.dot(slope)<0. {-1.}else{1.}
    }else if backward>forward {-1.}else{1.};
    let extent=76./ctx.view.scale/speed;
    let parameter=domain.clamp(pivot.parameter+direction*extent);
    if ((parameter-pivot.parameter)*speed*ctx.view.scale).abs()<2.{return Ok(None);}
    let point=guide.transform.apply(guide.curve.point_at(parameter));
    let Some(target)=project_binding_coordinate(ctx.contributions,ctx.document,source,point)?else{return Ok(None);};
    Ok(Some((target,point)))
}
/// Borrow a finite segment at its actual document size. No arbitrary
/// viewport length and no implicit extension of rays or infinite guides.
pub(crate) fn affine_segment(ctx:&ToolRead<'_>, source:&GeometryAnchor, centered:bool)
    ->Result<Option<[(GeometryAnchor,Point);2]>>{
    if source.feature.coordinate.is_null(){return Ok(None);}
    let guide=named_curve(ctx.contributions,ctx.document,source.object_id,&source.feature.feature)?;
    if guide.representations.as_ref().and_then(|set|set.get::<crate::AffineParametric>()).is_none(){
        return Ok(None);
    }
    let domain=guide.curve.domain();
    if domain.finite_span().is_none(){return Ok(None);}
    let start=if centered{domain.min/2.+domain.max/2.}else{domain.min};
    let a=guide.transform.apply(guide.curve.point_at(start));
    let b=guide.transform.apply(guide.curve.point_at(domain.max));
    let size=(a-b).hypot()*ctx.view.scale;
    if !size.is_finite()||size<2.{return Ok(None);}
    let Some(first)=project_binding_coordinate(ctx.contributions,ctx.document,source,a)?else{return Ok(None);};
    let Some(second)=project_binding_coordinate(ctx.contributions,ctx.document,source,b)?else{return Ok(None);};
    Ok(Some([(first,a),(second,b)]))
}
/// Resolve a slide direction on the same feature used for the drag.
pub(crate) fn binding_tangent(ctx:&ToolRead<'_>,binding:&GeometryAnchor,at:Point)->Result<Option<kurbo::Vec2>> {
    let guide=named_curve(ctx.contributions,ctx.document,binding.object_id,&binding.feature.feature)?;
    Ok(guide.curve.project(at,guide.transform).and_then(|p|guide.curve.tangent(p.parameter,guide.transform)))
}
/// Render the actual named motion locus, not the source object's AABB
/// or all of its unrelated features. Unbounded guides are view-clipped.
pub(crate) fn draw_constraint_locus(ctx:&ToolRead<'_>,id:u64,feature:&str,color:Color,out:&mut Vec<Primitive>)->Result<()>{
    let guide=named_curve(ctx.contributions,ctx.document,id,feature)?;
    let bounds=ctx.view.document_bounds(ctx.screen_extent);
    let Some(sample)=crate::sample_arrangement_curve(id,feature,guide.curve.as_ref(),guide.transform,bounds,0.5/ctx.view.scale)?else{return Ok(());};
    let mut commands=vec![PathCommand::Move(sample.samples[0].1)];
    commands.extend(sample.samples.iter().skip(1).map(|(_,p)|PathCommand::Line(*p)));
    if sample.closed{commands.push(PathCommand::Close);}
    out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color,width:2.5/ctx.view.scale,opacity:0.85})});
    Ok(())
}
fn relation_curve<'a>(c:&'a Contributions,d:&Document,location:&CurveLocation)->Result<(CurveGuide<'a>,f64)>{
    let guide=named_curve(c,d,location.object_id,&location.feature)?;
    let t=location.seed(guide.curve.as_ref()).ok_or("intersection coordinate unavailable")?;
    Ok((guide,t))
}
#[derive(Debug)]
struct UnavailableGeometry(&'static str);
impl std::fmt::Display for UnavailableGeometry{
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str(self.0)}
}
impl std::error::Error for UnavailableGeometry{}
fn resolve_intersection(c:&Contributions,d:&Document,relation:&CurveIntersection)->Result<(Point,CurveIntersection,[f64;2])>{
    let (a,u)=relation_curve(c,d,&relation.curves[0])?;
    let (b,v)=relation_curve(c,d,&relation.curves[1])?;
    let complete=a.representations.as_deref().zip(b.representations.as_deref())
        .map(|(ra,rb)|mathematical_views::circle_pair_crossings(ra,rb));
    let crossing=if let Some(crate::SolverOutcome::Solved(points))=complete{
        // A full circle has just one root of each orientation. Resolve the
        // saved orientation, not whichever root is nearest the old seeds.
        // This is safe only when the supporting solver proves completeness.
        points.into_iter().find_map(|p|{
            let x=a.curve.project(p,a.transform)?;
            let y=b.curve.project(p,b.transform)?;
            if x.distance>1e-7||y.distance>1e-7{return None;}
            let hit=refine_curve_crossing(a.curve.as_ref(),a.transform,b.curve.as_ref(),b.transform,x.parameter,y.parameter,1e-7)?;
            (hit.3==relation.orientation).then_some(hit)
        })
    }else{
        refine_crossing(c,&a,&b,u,v,1e-7)
    };
    let (point,u,v,orientation)=crossing.ok_or(UnavailableGeometry("required intersection no longer exists"))?;
    if orientation!=relation.orientation{return Err(UnavailableGeometry("required intersection branch changed").into());}
    let mut next=relation.clone();
    next.curves[0]=relation.curves[0].refresh(a.curve.as_ref(),u)
        .ok_or("intersection coordinate capture failed")?;
    next.curves[1]=relation.curves[1].refresh(b.curve.as_ref(),v)
        .ok_or("intersection coordinate capture failed")?;
    // Resolved scalar traversal coordinates belong to this evaluation only.
    Ok((point,next,[u,v]))
}
/// A native span endpoint may be fixed in parameter space or bound to
/// a specific oriented crossing with another contributed curve.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct RegionSpan{
    pub span:CurveSpan,
    #[serde(default)] pub crossings:[Option<CurveIntersection>;2],
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct RegionPath{
    pub closed:bool,
    pub spans:Vec<RegionSpan>,
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct RegionRelation{
    pub paths:Vec<RegionPath>,
    /// Document-space tolerance for derived paint paths, not topology.
    pub error:f64,
}
impl RegionRelation{
    pub fn sources(&self)->impl Iterator<Item=u64>+'_{
        self.paths.iter().flat_map(|p|p.spans.iter()).flat_map(|s|{
            std::iter::once(s.span.object_id).chain(s.crossings.iter().flatten().flat_map(|r|r.curves.iter().map(|a|a.object_id)))
        })
    }
    pub fn remap(&mut self,ids:&BTreeMap<u64,u64>)->Result<()>{
        for p in &mut self.paths{for s in &mut p.spans{
            s.span.object_id=*ids.get(&s.span.object_id).ok_or("missing copied span source")?;
            for r in s.crossings.iter_mut().flatten(){for a in &mut r.curves{
                a.object_id=*ids.get(&a.object_id).ok_or("missing copied span crossing source")?;
            }}
        }}
        Ok(())
    }
    /// A closed outline can be consumed as an area; open chains are not
    /// implicitly closed and never become valid fill sources.
    pub fn is_fillable(&self)->bool{!self.paths.is_empty()&&self.paths.iter().all(|p|p.closed&&!p.spans.is_empty())}
    pub fn validate(&self)->Result<()>{
        if !self.error.is_finite()||self.error<=0.||self.paths.is_empty()||self.paths.iter().any(|p|p.spans.is_empty()){
            return Err("invalid region relation".into());
        }
        for p in &self.paths{for s in &p.spans{
            if s.span.feature.is_empty()||!s.span.start.is_finite()||!s.span.end.is_finite()||s.span.start==s.span.end{return Err("invalid native span".into());}
            for r in s.crossings.iter().flatten(){
                let a=&r.curves[0];let b=&r.curves[1];
                if a.object_id!=s.span.object_id||a.feature!=s.span.feature||!matches!(r.orientation,-1|1)||
                    r.curves.iter().any(|x|!x.valid())||
                    (a.object_id==b.object_id&&a.feature==b.feature){
                    return Err("invalid span crossing".into());
                }
            }
        }}
        Ok(())
    }
}
/// Re-evaluate only referenced native spans, keeping crossing branches and
/// orientation. Derived paths use a bounded numerical approximation; the
/// native span and updated crossing seeds remain the persisted definition.
fn resolve_region(c:&Contributions,d:&Document,relation:&RegionRelation,transform:Transform)->Result<(RegionRelation,Vec<Vec<PathCommand>>)>{
    relation.validate()?;
    let inverse=transform.inverse().ok_or("invalid region receiver transform")?;
    let mut next=relation.clone();let mut paths=vec![];
    let mut total_samples=0usize;
    for path in &mut next.paths{
        let mut points:Vec<Point>=vec![];
        for s in &mut path.spans{
            let guide=named_curve(c,d,s.span.object_id,&s.span.feature)?;
            let previous=[s.span.start,s.span.end];let mut parameters=previous;
            for (i,crossing) in s.crossings.iter_mut().enumerate(){
                if let Some(r)=crossing{
                    let (_,updated,[t,_])=resolve_intersection(c,d,r)?;
                    parameters[i]=if guide.closed(){t+(previous[i]-t).round()}else{t};
                    *r=updated;
                }
            }
            if (parameters[1]-parameters[0]).signum()!=(previous[1]-previous[0]).signum()||
                (parameters[1]-parameters[0]).abs()<=1e-12||
                (guide.closed()&&(parameters[1]-parameters[0]).abs()>1.+1e-8)||
                (!guide.closed()&&parameters.iter().any(|t|!guide.curve.domain().contains(*t))){
                return Err(UnavailableGeometry("required span topology changed").into());
            }
            s.span.start=parameters[0];s.span.end=parameters[1];
            let samples=crate::sample_curve_interval(guide.curve.as_ref(),guide.transform,parameters[0],parameters[1],relation.error)?;
            total_samples+=samples.len();if total_samples>32768{return Err("region path exceeds sample budget".into());}
            if let Some(&last)=points.last(){
                if (last-samples[0].1).hypot()>1e-6{return Err(UnavailableGeometry("required region boundary disconnected").into());}
                points.extend(samples.into_iter().skip(1).map(|(_,p)|p));
            }else{points.extend(samples.into_iter().map(|(_,p)|p));}
        }
        if path.closed&&(points[0]-*points.last().unwrap()).hypot()>1e-6{return Err(UnavailableGeometry("required region boundary no longer closes").into());}
        let mut commands=vec![PathCommand::Move(inverse.apply(points[0]))];
        let count=points.len()-usize::from(path.closed);
        commands.extend(points[1..count].iter().map(|&p|PathCommand::Line(inverse.apply(p))));
        if path.closed{commands.push(PathCommand::Close);}
        paths.push(commands);
    }
    Ok((next,paths))
}
/// Allocate a real independent point using the contributed codec.
pub(crate) fn insert_independent_point(c:&Contributions,d:&mut Document,layer:u64,type_id:&str,world:Point)->Result<GeometryAnchor>{
    let point=c.objects.get(type_id).ok_or("missing defining point provider")?;
    let geometry=point.0.geometry().ok_or("missing defining point geometry")?;
    let key=geometry.independent_point_handle().ok_or("point provider is not independent")?;
    let (schema,payload)=geometry.create_independent_point(world)?.ok_or("point provider cannot create a position")?;
    point.0.validate(schema,&payload)?;
    let feature=FeatureCoordinate{feature:key.into(),coordinate:Value::Null};
    let actual=geometry.evaluate_feature(schema,&payload,&feature)?.ok_or("new defining point has no position")?;
    if !actual.x.is_finite()||!actual.y.is_finite()||(actual.x-world.x).hypot(actual.y-world.y)>1e-8{return Err("defining point does not match requested position".into());}
    let object_id=d.insert(layer,type_id,schema,payload)?;
    Ok(GeometryAnchor{weak:false,object_id,feature})
}
impl ToolRead<'_>{
    /// Identify a composite before checking whether it can be decomposed.
    /// A blocked composite must not fall through to whole-object erasing.
    pub fn composite_boundary_guide(&self,id:u64)->Result<Option<u64>>{
        let guide=if self.is_reference_only(id){id}
            else if let Some(guide)=self.paired_outline_guide(id){guide}
            else{return Ok(None);};
        let Some(o)=self.document.object(guide)else{return Ok(None);};
        let Some(g)=self.contributions.objects.get(&o.type_id).and_then(|p|p.0.geometry())else{return Ok(None);};
        Ok(g.boundary_parts(o.schema,&o.payload)?.map(|_|guide))
    }
    pub fn boundary_part_hits(&self,id:u64,points:&[Point],radius:f64)->Result<BTreeSet<usize>>{
        let Some((parts,guide,paint))=self.boundary_parts(id)?else{return Ok(BTreeSet::new());};
        let use_paint=id!=guide;
        let mut hits=BTreeSet::new();
        for index in 0..parts.edges.len(){
            let (o,paths)=self.boundary_part_paths(&parts,guide,paint.filter(|_|use_paint),index)?;
            let transform=if use_paint{o.transform}else{Transform::default()};
            if paths.iter().any(|p|crate::interaction::primitive_hit(p,transform,points,radius)){
                hits.insert(index);
            }
        }
        Ok(hits)
    }
    fn boundary_part_paths(&self,parts:&BoundaryParts,guide:u64,paint:Option<u64>,index:usize)->Result<(Object,Vec<Primitive>)>{
        let source=self.document.object(guide).ok_or("missing boundary guide")?;
        let (a,b)=*parts.edges.get(index).ok_or("invalid boundary edge")?;
        let local=|v:usize|parts.vertices.get(v).map(|p|p.1).ok_or("invalid boundary vertex");
        let p=self.contributions.objects.get(parts.segment_type).ok_or("missing segment provider")?;
        let geom=p.0.geometry().ok_or("segment provider has no geometry")?;
        let (schema,payload,_)=geom.create_segment(local(a)?,local(b)?)?.ok_or("missing segment factory")?;
        if let Some(paint)=paint{
            let mut o=self.document.object(paint).ok_or("missing boundary artwork")?.clone();
            let p=self.contributions.objects.get(parts.painted_segment_type).ok_or("missing painted segment provider")?;
            o.payload=Arc::new(p.0.apply_source_geometry(schema,&payload,parts.segment_type,schema,&payload)?
                .ok_or("painted segment cannot follow edge")?);
            o.schema=schema;
            o.type_id=parts.painted_segment_type.into();
            let mut paths=vec![];
            render_object(p.0.as_ref(),&o,&mut paths)?;
            Ok((o,paths))
        }else{
            let mut o=source.clone();
            o.payload=Arc::new(payload);
            o.schema=schema;
            o.type_id=parts.segment_type.into();
            let paths=reference_object_paths(p.0.as_ref(),&o,o.transform,self.view,self.screen_extent,0.42,
                crate::construction_ink::ConstructionInk::from_document(self.document,self.fallback_paper))?.unwrap_or_default();
            Ok((o,paths))
        }
    }
    pub fn preview_boundary_erase(&self,id:u64,removed:&BTreeSet<usize>,show_guides:bool,preview:&mut GesturePreview)->Result<()>{
        let (parts,guide,paint)=self.boundary_parts(id)?.ok_or("cannot erase parts of this boundary")?;
        let mut paint_paths=vec![];
        for index in (0..parts.edges.len()).filter(|i|!removed.contains(i)){
            if show_guides{preview.paths.extend(self.boundary_part_paths(&parts,guide,None,index)?.1);}
            if paint.is_some(){paint_paths.extend(self.boundary_part_paths(&parts,guide,paint,index)?.1);}
        }
        preview.reference_overrides.insert(guide);
        if let Some(paint)=paint{
            preview.hidden_objects.insert(paint);
            if !paint_paths.is_empty(){
                let transform=self.document.object(paint).ok_or("missing boundary artwork")?.transform;
                preview.replacement_sources.insert(preview.groups.len(),paint);
                preview.groups.push((transform,paint_paths));
            }
        }
        Ok(())
    }
    pub fn breakable_boundary(&self,id:u64)->Result<bool>{Ok(self.boundary_parts(id)?.is_some())}
    fn boundary_parts(&self,id:u64)->Result<Option<(BoundaryParts,u64,Option<u64>)>>{
        let Some(selected)=self.document.editable_object(id).filter(|o|o.attachment.is_none())else{return Ok(None);};
        let guide=if self.is_reference_only(id){id}
            else if let Some(guide)=self.paired_outline_guide(id){guide}
            else{return Ok(None);};
        let Some(o)=self.document.editable_object(guide).filter(|o|o.attachment.is_none())else{return Ok(None);};
        let Some(g)=self.contributions.objects.get(&o.type_id).and_then(|p|p.0.geometry())else{return Ok(None);};
        let Some(parts)=g.boundary_parts(o.schema,&o.payload)?else{return Ok(None);};
        let mut paints=self.paired_outline_paints(guide);
        let paint=paints.next();
        if paints.next().is_some()||paint.is_some_and(|id|self.document.editable_object(id).is_none_or(|o|o.attachment.is_some()))||
            (selected.id!=guide&&paint!=Some(selected.id)){return Ok(None);}
        if self.boundary_corner_users(&parts,guide,paint).is_none(){return Ok(None);}
        Ok(Some((parts,guide,paint)))
    }
    fn boundary_corner_users(&self,parts:&BoundaryParts,guide:u64,paint:Option<u64>)
        ->Option<Vec<(u64,String,usize)>>{
        let targets=|id|id==guide||Some(id)==paint;
        let mut users=vec![];
        for o in self.document.objects().iter().filter(|o|Some(o.id)!=paint){
            if o.relation_sources(|role|!matches!(role,RelationRole::Handle|RelationRole::RequiredHandle)).any(|(_,source)|targets(source)){
                return None;
            }
            for (handle,anchor) in o.geometry_bindings.iter().filter(|(_,a)|targets(a.object_id)){
                if !anchor.feature.coordinate.is_null()||self.document.editable_object(o.id).is_none(){return None;}
                let index=parts.vertices.iter().position(|(key,_)|*key==anchor.feature.feature)?;
                users.push((o.id,handle.clone(),index));
            }
        }
        Some(users)
    }

}
/// Materialize a boundary's editable parts and release the whole-shape
/// constraint in one transaction. Each surviving edge shares its two points.
pub fn break_geometry_boundary(ctx:&mut ToolContext<'_>,id:u64)->Result<()>{
    let selected=materialize_boundary(ctx,id,&BTreeSet::new())?;
    *ctx.selection=selected;
    Ok(())
}
/// Erase selected boundary edges without first materializing the removed
/// ones. A vertex shared by surviving edges retains its identity.
pub fn erase_boundary_edges(ctx:&mut ToolContext<'_>,id:u64,removed:&BTreeSet<usize>)->Result<()>{
    if removed.is_empty(){return Ok(());}
    let was_selected=ctx.selection.contains(&id)||
        ctx.read().composite_boundary_guide(id)?.is_some_and(|guide|ctx.selection.contains(&guide));
    let selected=materialize_boundary(ctx,id,removed)?;
    if was_selected{ctx.selection.extend(selected);}
    Ok(())
}
fn materialize_boundary(ctx:&mut ToolContext<'_>,id:u64,removed:&BTreeSet<usize>)->Result<BTreeSet<u64>>{
    let (parts,guide,paint)=ctx.read().boundary_parts(id)?.ok_or("boundary or its artwork has another dependent object or is not editable")?;
    if removed.iter().any(|&i|i>=parts.edges.len()){return Err("invalid erased edge".into());}
    let original=ctx.document.object(guide).ok_or("missing boundary")?.clone();
    let appearance=paint.and_then(|id|ctx.document.object(id)).cloned();
    let edge_provider=ctx.contributions.objects.get(parts.segment_type).ok_or("missing segment provider")?;
    let edge_geometry=edge_provider.0.geometry().ok_or("segment provider has no geometry")?;
    let corner_users=ctx.read().boundary_corner_users(&parts,guide,paint).ok_or("boundary dependencies changed")?;
    let surviving_vertices:BTreeSet<_>=parts.edges.iter().enumerate().filter(|(i,_)|!removed.contains(i))
        .flat_map(|(_, (a,b))|[*a,*b]).chain(corner_users.iter().map(|(_,_,index)|*index)).collect();
    let mut points=vec![];
    for (index,(key,local)) in parts.vertices.into_iter().enumerate(){
        if !surviving_vertices.contains(&index){points.push(None);continue;}
        let position=original.transform.apply(local);
        let binding=original.geometry_bindings.get(key);
        let target=match binding{
            Some(anchor) if independent_binding_target(ctx.contributions,ctx.document,anchor).is_some()=>anchor.clone(),
            weak=>{
                let point=insert_independent_point(ctx.contributions,ctx.document,original.layer,parts.point_type,position)?;
                ctx.document.set_object_lifetime(point.object_id,crate::ObjectLifetime::OwnedByGeometryUsers)?;
                if let Some(anchor)=weak{
                    // Preserve a positional constraint as a weak follow.
                    // Editing a remaining edge cannot drag this source.
                    let mut link=anchor.clone();link.weak=true;
                    ctx.document.bind_geometry(point.object_id,&point.feature.feature,link)?;
                }
                point
            }
        };
        points.push(Some((local,target)));
    }
    let mut selected=BTreeSet::new();
    for (index,(a,b)) in parts.edges.into_iter().enumerate(){
        if removed.contains(&index){continue;}
        let a=points.get(a).and_then(Option::as_ref).ok_or("invalid boundary edge")?;
        let b=points.get(b).and_then(Option::as_ref).ok_or("invalid boundary edge")?;
        let (schema,payload,[start,end])=edge_geometry.create_segment(a.0,b.0)?.ok_or("missing segment factory")?;
        edge_provider.0.validate(schema,&payload)?;
        let edge=ctx.document.insert(original.layer,parts.segment_type,schema,payload.clone())?;
        ctx.document.set_transform(edge,original.transform)?;
        if let Some(style)=original.outline.clone(){ctx.document.set_outline(edge,style)?;}
        ctx.document.bind_geometry(edge,start,a.1.clone())?;
        ctx.document.bind_geometry(edge,end,b.1.clone())?;
        if let Some(appearance)=&appearance{
            let p=ctx.contributions.objects.get(parts.painted_segment_type).ok_or("missing painted segment provider")?;
            if p.0.equivalent_geometry_source_type()!=Some(parts.segment_type){return Err("painted segment is not equivalent to edge".into());}
            let payload=p.0.apply_source_geometry(schema,&payload,parts.segment_type,schema,&payload)?
                .ok_or("painted segment cannot follow edge")?;
            let painted=ctx.document.insert(appearance.layer,parts.painted_segment_type,schema,payload)?;
            ctx.document.set_transform(painted,original.transform)?;
            if let Some(style)=appearance.outline.clone(){ctx.document.set_outline(painted,style)?;}
            ctx.document.bind_path_source(painted,edge)?;
            selected.insert(if id==guide{edge}else{painted});
        }else{selected.insert(edge);}
    }
    for (receiver,handle,index) in corner_users{
        let mut anchor=points.get(index).and_then(Option::as_ref).ok_or("missing shared vertex")?.1.clone();
        anchor.weak=true;
        ctx.document.bind_geometry(receiver,&handle,anchor)?;
    }
    ctx.document.remove(guide)?;
    Ok(selected)
}

/// Only editable, unbound point identities can be moved through a receiver.
pub(crate) fn independent_binding_target(c:&Contributions,d:&Document,binding:&GeometryAnchor)->Option<u64>{
    if binding.weak{return None;}
    let point=d.editable_object(binding.object_id)?;
    if point.has_geometry_dependencies()||point.attachment.is_some()||!binding.feature.coordinate.is_null(){return None;}
    let key=c.objects.get(&point.type_id)?.0.geometry()?.independent_point_handle()?;
    (key==binding.feature.feature.as_str()).then_some(point.id)
}

/// A captured reference endpoint may already be backed by a point object.
/// Resolve that incidence to the point identity before creating another
/// binding. The capture itself retains the source feature for tangent
/// continuation; only persistent positional bindings are canonicalized.
/// Never collapse an interior curve coordinate or an unrelated anchor.
pub(crate) fn canonical_point_target(c:&Contributions,d:&Document,target:&GeometryAnchor)->Result<GeometryAnchor>{
    if target.weak||!target.feature.coordinate.is_null(){return Ok(target.clone());}
    let Some(source)=d.object(target.object_id)else{return Ok(target.clone());};
    let Some(provider)=c.objects.get(&source.type_id)else{return Ok(target.clone());};
    if provider.0.reference_paths(source.schema,&source.payload)?.is_none(){return Ok(target.clone());}
    let Some(binding)=source.geometry_bindings.get(&target.feature.feature)else{return Ok(target.clone());};
    if !binding.feature.coordinate.is_null(){return Ok(target.clone());}
    let Some(point)=d.object(binding.object_id)else{return Ok(target.clone());};
    let Some(handle)=c.objects.get(&point.type_id).and_then(|p|p.0.geometry()).and_then(|g|g.independent_point_handle())else{return Ok(target.clone());};
    if handle!=binding.feature.feature.as_str(){return Ok(target.clone());}
    // A provider can expose distinct semantic anchors and edit handles.
    // Require their evaluated positions to coincide before sharing identity.
    if let (Some(a),Some(b))=(resolve_anchor(c,d,target)?,resolve_anchor(c,d,binding)?){
        if (a.x-b.x).hypot(a.y-b.y)<=1e-8{return Ok(binding.clone());}
    }
    Ok(target.clone())
}

impl Document {
    /// Establish a derived path/region relation. Validation and materializing
    /// the provider payload happen in the enclosing editor transaction.
    pub fn bind_region_source(&mut self,receiver:u64,relation:RegionRelation)->Result<()>{
        let i=self.editable_position(receiver)?;
        relation.validate()?;
        let old=self.objects.clone();
        self.objects.make_mut()[i].region_source=Some(relation);
        if let Err(e)=validate_geometry_bindings(self){self.objects=old;return Err(e);}
        Ok(())
    }
    pub fn unbind_region_source(&mut self,receiver:u64)->Result<bool>{
        let i=self.editable_position(receiver)?;
        Ok(self.objects.make_mut()[i].region_source.take().is_some())
    }
    /// Link a path consumer to a finite geometry source. The enclosing
    /// editor transaction resolves the representation and validates codecs.
    pub fn bind_path_source(&mut self,receiver:u64,source:u64)->Result<()>{
        let i=self.editable_position(receiver)?;
        if self.object(source).is_none(){return Err("missing path source".into());}
        let old=self.objects.clone();
        self.objects.make_mut()[i].path_source=Some(source);
        if let Err(e)=validate_geometry_bindings(self){self.objects=old;return Err(e);}
        Ok(())
    }
    /// Keep the last materialized paths as independently editable artwork.
    pub fn unbind_path_source(&mut self,receiver:u64)->Result<bool>{
        let i=self.editable_position(receiver)?;
        Ok(self.objects.make_mut()[i].path_source.take().is_some())
    }
    /// Establish or replace a directional binding. Semantic capability and
    /// payload validity are checked during editor transaction reconciliation.
    pub fn bind_geometry(&mut self,receiver:u64,handle:&str,target:GeometryAnchor)->Result<()>{
        let i=self.editable_position(receiver)?;
        if handle.is_empty()||target.feature.feature.is_empty(){return Err("invalid geometry binding".into());}
        if self.object(target.object_id).is_none(){return Err("missing geometry target".into());}
        let old=self.objects.clone();
        self.objects.make_mut()[i].geometry_bindings.insert(handle.into(),target);
        if let Err(e)=validate_geometry_bindings(self){self.objects=old;return Err(e);}
        Ok(())
    }
    /// Bind an atomic relation to an existing point receiver.
    pub fn bind_intersection(&mut self,receiver:u64,relation:CurveIntersection)->Result<()>{
        let i=self.editable_position(receiver)?;
        let old=self.objects.clone();
        self.objects.make_mut()[i].intersection=Some(relation);
        if let Err(e)=validate_geometry_bindings(self){self.objects=old;return Err(e);}
        Ok(())
    }
    /// Explicitly detach both curve inputs, retaining the current point.
    pub fn unbind_intersection(&mut self,receiver:u64)->Result<bool>{
        let i=self.editable_position(receiver)?;
        Ok(self.objects.make_mut()[i].intersection.take().is_some())
    }
    /// Detach while preserving the last materialized geometry.
    pub fn unbind_geometry(&mut self,receiver:u64,handle:&str)->Result<bool>{
        let i=self.editable_position(receiver)?;
        Ok(self.objects.make_mut()[i].geometry_bindings.remove(handle).is_some())
    }
    pub(crate) fn prune_geometry_bindings(&mut self){
        if !self.objects.iter().any(|o|!o.geometry_bindings.is_empty()){return;}
        let ids:BTreeSet<_>=self.objects.iter().map(|o|o.id).collect();
        for o in self.objects.make_mut().iter_mut(){
            o.geometry_bindings.retain(|_,a|ids.contains(&a.object_id));
        }
    }
}

/// Shape-independent object dependency graph. Repeated edges to different
/// handles are deduplicated; no recursive stack or shape-specific dispatch.
/// Logical definitions survive unavailable evaluations. An unavailable
/// dependency is not an error and must never be replaced by stale geometry.
#[derive(Clone,Debug,PartialEq)]
pub enum GeometryEvaluation<T>{Available(T),Unavailable}

/// Shared dependency topology for shape bindings and first-class geometric
/// definitions. Parent edges point from the input to its dependent.
#[derive(Default)]
pub struct GeometryDependencies{
    nodes:BTreeSet<u64>,
    incoming:BTreeMap<u64,BTreeSet<u64>>,
    outgoing:BTreeMap<u64,BTreeSet<u64>>,
}
impl GeometryDependencies{
    /// Include isolated definitions, validate every edge and reject cycles.
    pub fn from_edges(nodes:impl IntoIterator<Item=u64>,edges:impl IntoIterator<Item=(u64,u64)>)->Result<Self>{
        let mut graph=Self{nodes:nodes.into_iter().collect(),..Default::default()};
        for (parent,child) in edges{
            if !graph.nodes.contains(&parent)||!graph.nodes.contains(&child){return Err("unknown geometry dependency".into());}
            graph.connect(parent,child);
        }
        graph.order(&graph.nodes)?;
        Ok(graph)
    }
    fn connect(&mut self,parent:u64,child:u64){
        self.nodes.insert(parent);self.nodes.insert(child);
        self.incoming.entry(child).or_default().insert(parent);
        self.outgoing.entry(parent).or_default().insert(child);
    }
    /// Evaluate only the dirty dependency closure in topological order.
    /// The callback is pure with respect to the retained value map; it
    /// receives available parent values and may return None for an
    /// ordinary geometric degeneracy (e.g. disjoint intersections).
    /// Do not evaluate a dependent with unavailable parents. Commit the
    /// staged results only after every affected evaluation succeeds.
    pub fn evaluate<T>(
        &self,dirty:BTreeSet<u64>,values:&mut BTreeMap<u64,GeometryEvaluation<T>>,
        mut evaluate:impl FnMut(u64,&BTreeMap<u64,&T>)->Result<Option<T>>,
    )->Result<BTreeSet<u64>>{
        if !dirty.is_subset(&self.nodes){return Err("unknown dirty geometry definition".into());}
        let affected=self.affected(dirty);
        let mut staged=BTreeMap::new();
        for id in self.order(&affected)?{
            let mut parents=BTreeMap::new();
            let mut available=true;
            if let Some(inputs)=self.incoming.get(&id){
                for parent in inputs{
                    match staged.get(parent).or_else(||values.get(parent)).ok_or("missing geometry evaluation")?{
                        GeometryEvaluation::Available(value)=>{parents.insert(*parent,value);}
                        GeometryEvaluation::Unavailable=>available=false,
                    }
                }
            }
            let value=if available{
                evaluate(id,&parents)?.map_or(GeometryEvaluation::Unavailable,GeometryEvaluation::Available)
            }else{GeometryEvaluation::Unavailable};
            staged.insert(id,value);
        }
        values.extend(staged);
        Ok(affected)
    }

    fn from_document(d:&Document)->Result<Self>{
        let mut graph=Self::default();
        for o in d.objects().iter().filter(|o|o.has_geometry_dependencies()){
            // Container layout and associative placement need explicit joint
            // semantics; do not let two mechanisms fight over a placement.
            if o.attachment.is_some(){return Err("geometry-bound receiver cannot be a layout child".into());}
            if let Some(relation)=&o.region_source{
                if o.path_source.is_some()||o.intersection.is_some()||!o.geometry_bindings.is_empty(){return Err("region receiver cannot also receive other bindings".into());}
                relation.validate()?;
                for source in relation.sources(){
                    if d.object(source).is_none(){return Err("missing region source".into());}
                    graph.connect(source,o.id);
                }
            }
            if let Some(source)=o.path_source{
                if !o.geometry_bindings.is_empty(){return Err("path receiver cannot also bind individual handles".into());}
                if d.object(source).is_none(){return Err("missing path source".into());}
                graph.connect(source,o.id);
            }
            if let Some(relation)=&o.intersection{
                if o.path_source.is_some()||!o.geometry_bindings.is_empty(){return Err("intersection cannot also receive independent bindings".into());}
                if !matches!(relation.orientation,-1|1){return Err("invalid intersection orientation".into());}
                for a in &relation.curves{
                    if !a.valid()||d.object(a.object_id).is_none(){return Err("invalid intersection curve".into());}
                    graph.connect(a.object_id,o.id);
                }
                if relation.curves[0].object_id==relation.curves[1].object_id&&relation.curves[0].feature==relation.curves[1].feature{
                    return Err("intersection requires distinct curves".into());
                }
            }
            for (handle,a) in &o.geometry_bindings{
                if handle.is_empty()||a.feature.feature.is_empty()||d.object(a.object_id).is_none(){
                    return Err("invalid geometry binding".into());
                }
                graph.connect(a.object_id,o.id);
            }
        }
        Ok(graph)
    }
    fn order(&self,affected:&BTreeSet<u64>)->Result<Vec<u64>>{
        let mut indegree:BTreeMap<_,_>=affected.iter().map(|&id|(id,self.incoming.get(&id).map_or(0,|parents|parents.intersection(affected).count()))).collect();
        let mut ready:BTreeSet<_>=indegree.iter().filter_map(|(&id,&n)|(n==0).then_some(id)).collect();
        let mut order=Vec::with_capacity(affected.len());
        while let Some(id)=ready.pop_first(){
            order.push(id);
            if let Some(children)=self.outgoing.get(&id){
                for child in children{
                    if let Some(n)=indegree.get_mut(child){*n-=1;if *n==0{ready.insert(*child);}}
                }
            }
        }
        if order.len()!=affected.len(){return Err("cyclic geometry bindings".into());}
        Ok(order)
    }
    fn affected(&self,mut dirty:BTreeSet<u64>)->BTreeSet<u64>{
        let mut pending:Vec<_>=dirty.iter().copied().collect();
        while let Some(id)=pending.pop(){
            if let Some(children)=self.outgoing.get(&id){
                for &child in children{if dirty.insert(child){pending.push(child);}}
            }
        }
        dirty
    }
}
pub(crate) fn validate_geometry_bindings(d:&Document)->Result<()>{
    if !d.objects().iter().any(Object::has_geometry_dependencies){return Ok(());}
    let graph=GeometryDependencies::from_document(d)?;
    graph.order(&graph.nodes)?;
    Ok(())
}
/// Apply each affected receiver once, after all affected parents. The
/// enclosing editor snapshot transaction owns rollback, history and rendering.
pub(crate) fn reconcile_geometry_bindings(c:&Contributions,old:&Document,next:&mut Document)->Result<()>{
    // Explicit detachment/deletion of the last dependency promotes the
    // last materialized payload back to ordinary independent geometry.
    if next.objects().iter().any(|o|o.geometry_unavailable&&!o.has_geometry_dependencies()){
        for o in next.objects.make_mut().iter_mut(){
            if !o.has_geometry_dependencies(){o.geometry_unavailable=false;}
        }
    }
    if !next.objects().iter().any(Object::has_geometry_dependencies){return Ok(());}
    let graph=GeometryDependencies::from_document(next)?;
    let dirty=graph.nodes.iter().filter_map(|&id|{
        let after=next.object(id)?;
        let changed=old.object(id).is_none_or(|before|!before.same_render(after)||before.geometry_bindings!=after.geometry_bindings||before.intersection!=after.intersection||before.region_source!=after.region_source||before.path_source!=after.path_source||before.construction!=after.construction);
        changed.then_some(id)
    }).collect();
    for id in graph.order(&graph.affected(dirty))?{
        let Some(o)=next.object(id)else{continue;};
        // Only previously established relations may become unavailable.
        // Clipboard fragments preserve the materialized unavailable bit
        // when allocating remapped identities. Ordinary insert/bind
        // operations initialize it to false, so a newly authored invalid
        // relation still fails atomically. Structural errors never qualify.
        let established=old.object(id).map_or(o.geometry_unavailable,|p|
            p.geometry_bindings==o.geometry_bindings&&p.intersection==o.intersection&&
            p.region_source==o.region_source&&p.path_source==o.path_source);
        let unavailable_parent=o.geometry_sources().any(|source|
            next.object(source).is_some_and(|p|p.geometry_unavailable));
        let result=if unavailable_parent{
            Err(UnavailableGeometry("required geometry source is unavailable").into())
        }else{reconcile_geometry_receiver(c,next,id)};
        match result{
            Ok(())=>set_geometry_unavailable(next,id,false)?,
            Err(e) if established&&e.downcast_ref::<UnavailableGeometry>().is_some()=>set_geometry_unavailable(next,id,true)?,
            Err(e)=>return Err(e),
        }
    }
    Ok(())
}
fn set_geometry_unavailable(d:&mut Document,id:u64,unavailable:bool)->Result<()>{
    let i=d.object_position(id).ok_or("missing geometry receiver")?;
    if d.objects[i].geometry_unavailable!=unavailable{
        d.objects.make_mut()[i].geometry_unavailable=unavailable;
    }
    Ok(())
}
fn reconcile_geometry_receiver(c:&Contributions,next:&mut Document,id:u64)->Result<()>{
        let o=next.object(id).ok_or("missing geometry receiver")?;
        if let Some(relation)=&o.region_source{
            let (resolved,paths)=resolve_region(c,next,relation,o.transform)?;
            let provider=c.objects.get(&o.type_id).ok_or("missing region receiver provider")?;
            let payload=provider.0.apply_source_paths(o.schema,&o.payload,&paths)?.ok_or("provider cannot consume region paths")?;
            provider.0.validate(o.schema,&payload)?;
            let i=next.object_position(id).ok_or("missing region receiver")?;
            let receiver=&mut next.objects.make_mut()[i];
            if payload!=*receiver.payload{receiver.payload=Arc::new(payload);}
            receiver.region_source=Some(resolved);
            return Ok(());
        }
        if let Some(source_id)=o.path_source{
            let source=next.object(source_id).ok_or("missing path source")?;
            let provider=c.objects.get(&o.type_id).ok_or("missing path consumer provider")?;
            if let Some(payload)=provider.0.apply_source_geometry(o.schema,&o.payload,&source.type_id,source.schema,&source.payload)?{
                provider.0.validate(o.schema,&payload)?;
                let transform=source.transform;
                // Equivalent mathematical definitions also own construction
                // method metadata. Independent path consumers keep theirs.
                let method=if provider.0.equivalent_geometry_source_type()==Some(source.type_id.as_str()){
                    &source.construction
                }else{&o.construction};
                if payload!=*o.payload||transform!=o.transform||method!=&o.construction{
                    let method=method.clone();
                    let i=next.object_position(id).ok_or("missing shape receiver")?;
                    let receiver=&mut next.objects.make_mut()[i];
                    if payload!=*receiver.payload{receiver.payload=Arc::new(payload);}
                    receiver.transform=transform;
                    receiver.construction=method;
                }
                return Ok(());
            }
            let source_provider=c.objects.get(&source.type_id).ok_or("missing path source provider")?;
            let paths=source_provider.0.source_paths(source.schema,&source.payload)?.ok_or("object has no finite source paths")?;
            let inverse=o.transform.inverse().ok_or("invalid path receiver transform")?;
            let transform=source.transform.then(inverse);
            let paths:Vec<Vec<PathCommand>>=paths.into_iter().map(|path|path.iter().map(|p|p.transformed(transform)).collect()).collect();
            let provider=c.objects.get(&o.type_id).ok_or("missing path consumer provider")?;
            let payload=provider.0.apply_source_paths(o.schema,&o.payload,&paths)?.ok_or("provider cannot consume paths")?;
            provider.0.validate(o.schema,&payload)?;
            if payload!=*o.payload{
                let i=next.object_position(id).ok_or("missing path receiver")?;
                next.objects.make_mut()[i].payload=Arc::new(payload);
            }
            return Ok(());
        }
        if let Some(relation)=&o.intersection{
            let (world,relation,_)=resolve_intersection(c,next,relation)?;
            let provider=c.objects.get(&o.type_id).ok_or("missing intersection point provider")?;
            let key=provider.0.geometry().and_then(|g|g.independent_point_handle()).ok_or("intersection receiver is not a point")?;
            let local=o.transform.inverse().ok_or("invalid intersection transform")?.apply(world);
            let points=BTreeMap::from([(key.to_owned(),local)]);
            let payload=provider.0.editing().ok_or("intersection receiver is not editable")?.apply_geometry_points(o.schema,&o.payload,&points)?.ok_or("intersection receiver has no point binding")?;
            provider.0.validate(o.schema,&payload)?;
            let i=next.object_position(id).ok_or("missing intersection receiver")?;
            let receiver=&mut next.objects.make_mut()[i];
            if payload!=*receiver.payload{receiver.payload=Arc::new(payload);}
            receiver.intersection=Some(relation);
            return Ok(());
        }
        if o.geometry_bindings.is_empty(){return Ok(());}
        let mut points=BTreeMap::new();
        let inverse=o.transform.inverse().ok_or("invalid geometry receiver transform")?;
        let direction=crate::construction::DirectionBinding::of(o)?;
        for (handle,target) in &o.geometry_bindings{
            if direction.as_ref().is_some_and(|binding|binding.source_key()==handle){continue;}
            let world=resolve_anchor(c,next,target)?.ok_or("unresolved geometry binding")?;
            let local=inverse.apply(world);
            if !local.x.is_finite()||!local.y.is_finite(){return Err("invalid local attachment position".into());}
            points.insert(handle.clone(),local);
        }
        let provider=c.objects.get(&o.type_id).ok_or("missing geometry receiver provider")?;
        let editing=provider.0.editing().ok_or("geometry receiver does not support editing")?;
        if let Some(binding)=direction{
            let (contact,tangent)=resolve_curve_direction(c,next,&o.geometry_bindings[binding.source_key()])?
                .ok_or(UnavailableGeometry("curve direction unavailable"))?;
            let at=if binding.through_point{
                if let Some(origin)=points.get(&binding.from){o.transform.apply(*origin)}else{
                    let origin=editing.handles(o.schema,&o.payload)?.into_iter().find(|h|h.key==binding.from).ok_or("missing through point")?;
                    o.transform.apply(origin.position)
                }
            }else{contact};
            let end=at+binding.axis(tangent)*binding.length;
            let (a,b)=(inverse.apply(at),inverse.apply(end));
            if a==b||![a.x,a.y,b.x,b.y].iter().all(|n|n.is_finite()){
                return Err(UnavailableGeometry("curve direction extent unavailable").into());
            }
            points.insert(binding.from,a);
            points.insert(binding.to,b);
        }
        let (payload,transform)=if crate::construction::has_attached_axis(o){
            let origin=o.construction.as_ref().and_then(|method|method.get("attached_axis"))
                .ok_or("missing attached axis origin")?;
            let origin:crate::AxisCaptureOrigin=serde_json::from_value(origin.clone())?;
            let a=points[crate::construction::BASE_ORIGIN];
            let b=points[crate::construction::BASE_DIRECTION];
            let axis=crate::CapturedAxis::new(a,b,origin)?;
            let payload=editing.apply_attached_axis(o.schema,&o.payload,axis)?
                .ok_or("geometry receiver does not support attached axes")?;
            (payload,axis.frame.then(o.transform))
        }else{
            (editing.apply_geometry_points(o.schema,&o.payload,&points)?
                .ok_or("geometry receiver does not support associative handles")?,o.transform)
        };
        provider.0.validate(o.schema,&payload)?;
        if payload!=*o.payload||transform!=o.transform{
            let i=next.object_position(id).ok_or("missing geometry receiver")?;
            let receiver=&mut next.objects.make_mut()[i];
            if payload!=*receiver.payload{receiver.payload=Arc::new(payload);}
            receiver.transform=transform;
        }
    Ok(())
}

/// Whether a proposed edit touches a receiver or a referenced object.
/// Fast path for ordinary drawing: no speculative document or rendering.
pub(crate) fn geometry_edit_relevant(d:&Document,ids:&BTreeSet<u64>)->bool{
    d.objects().iter().any(|o|o.has_geometry_dependencies()&&
        (ids.contains(&o.id)||o.geometry_sources().any(|id|ids.contains(&id))))
}
/// Preview uses exactly the materialized payloads from the normal resolver.
/// Keep unaffected retained groups and avoid filling committed geometry caches.
pub(crate) fn preview_geometry_delta(c:&Contributions,old:&Document,next:&Document,preview:&mut GesturePreview,replace_all:bool,extent:[f64;2],fallback_paper:Color)->Result<()>{
    for o in next.objects(){
        let Some(before)=old.object(o.id)else{continue;};
        if o.same_render(before)||!next.layers().iter().any(|l|l.id==o.layer&&l.visible){continue;}
        if o.geometry_unavailable{
            preview.object_transforms.remove(&o.id);
            preview.hidden_objects.insert(o.id);
            preview.reference_overrides.insert(o.id);
            continue;
        }
        if replace_all||!o.same_geometry(before){
            let provider=c.objects.get(&o.type_id).ok_or("missing preview provider")?;
            let mut paths=vec![];render_object(provider.0.as_ref(),o,&mut paths)?;
            preview.object_transforms.remove(&o.id);
            preview.hidden_objects.insert(o.id);
            preview.groups.push((o.transform,paths));
            if let Some(paths)=reference_object_paths(provider.0.as_ref(),o,o.transform,preview.view,extent,0.42,crate::construction_ink::ConstructionInk::from_document(next,fallback_paper))?{
                preview.reference_overrides.insert(o.id);preview.paths.extend(paths);
            }
        }else{preview.object_transforms.insert(o.id,o.transform);}
    }
    Ok(())
}
/// A tool proposing transforms need not know about dependent shapes.
pub(crate) fn preview_geometry_transforms(c:&Contributions,old:&Document,preview:&mut GesturePreview,extent:[f64;2],fallback_paper:Color)->Result<()>{
    if preview.object_transforms.is_empty(){return Ok(());}
    let ids=preview.object_transforms.keys().copied().collect();
    if !geometry_edit_relevant(old,&ids){return Ok(());}
    let mut next=old.clone();
    for (&id,&transform) in &preview.object_transforms{
        let i=next.object_position(id).ok_or("unknown preview object")?;
        next.objects.make_mut()[i].transform=transform;
    }
    reconcile_geometry_bindings(c,old,&mut next)?;
    preview_geometry_delta(c,old,&next,preview,false,extent,fallback_paper)
}

#[cfg(test)]
mod curve_domain_tests{
    use super::*;
    #[test]
    fn affine_domains_have_exact_transformed_projection(){
        let origin=Point::new(10.,20.);let direction_point=Point::new(20.,20.);
        for (domain,left,right) in [(CurveDomain::UNIT,0.,1.),(CurveDomain::RAY,0.,100.),(CurveDomain::LINE,-100.,100.)]{
            let curve=AffineCurve{origin,direction_point,domain};
            let transform=Transform([2.,1.,0.,3.,100.,-40.]);
            let a=transform.apply(origin);let b=transform.apply(direction_point);
            for (query_t,expected) in [(-100.,left),(100.,right)]{
                let q=Point::new(a.x+(b.x-a.x)*query_t-5.,a.y+(b.y-a.y)*query_t+10.);
                let hit=curve.project(q,transform).unwrap();
                assert!((hit.parameter-expected).abs()<1e-9);
                let p=transform.apply(curve.point_at(expected));
                assert!((hit.point.x-p.x).hypot(hit.point.y-p.y)<1e-8);
            }
        }
    }
    #[test]
    fn unbounded_curve_never_uses_finite_sampling_as_an_implicit_projection(){
        let c=AffineCurve{origin:Point::new(0.,0.),direction_point:Point::new(1.,0.),domain:CurveDomain::LINE};
        assert!(sampled_projection(&c,Point::new(50000.,3.),Transform::default()).is_none());
        let p=c.project(Point::new(-50000.,3.),Transform::default()).unwrap();
        assert_eq!(p.parameter,-50000.);
        assert_eq!(p.point,Point::new(-50000.,0.));
        assert!((curve_length(&c,-100.,100.,Transform::default())-200.).abs()<1e-9);
    }
}

/// Resolve an independent point by its provider-owned feature.
pub(crate) fn point_reference(provider:&dyn ObjectType,o:&Object,transform:Transform)->Result<Option<Point>> {
    if o.geometry_unavailable { return Ok(None); }
    let Some(geometry)=provider.geometry()else{return Ok(None);};
    let Some(key)=geometry.independent_point_handle()else{return Ok(None);};
    let feature=FeatureCoordinate{feature:key.into(),coordinate:Value::Null};
    Ok(geometry.evaluate_feature(o.schema,&o.payload,&feature)?.map(|p|transform.apply(p)))
}

/// Preview and committed references use the same style, including after a
/// dependency moves or is restored. Only the appearance is overridden here.
pub(crate) fn reference_object_paths(
    provider:&dyn ObjectType, object:&Object, transform:Transform, view:Viewport,
    extent:[f64;2], opacity:f64, ink:crate::construction_ink::ConstructionInk,
)->Result<Option<Vec<Primitive>>> {
    if let Some(p)=point_reference(provider,object,transform)?.filter(|_|provider.reference_only()) {
        let mut out=Vec::new();
        ink.point(p,view,object.intersection.is_some(),&mut out);
        return Ok(Some(out));
    }
    let mut paths=reference_paths_impl(provider,object.schema,&object.payload,transform,view,extent,opacity,true)?;
    if let Some(paths)=&mut paths {
        for path in paths {
            if let Primitive::Path{commands,stroke:Some(stroke),..}=path{
                stroke.color=ink.blue;
                if let Some(style)=&object.outline{style.clip_reference(commands,transform);}
            }
        }
    }
    Ok(paths)
}

/// Reference paint is derived from the current view, never persisted as
/// an oversized segment. Finite control geometry is still used for editing.
pub(crate) fn reference_world_paths(provider:&dyn ObjectType,schema:u32,payload:&Value,transform:Transform,view:Viewport,extent:[f64;2],opacity:f64)->Result<Option<Vec<Primitive>>>{
    reference_paths_impl(provider,schema,payload,transform,view,extent,opacity,false)
}
fn reference_paths_impl(provider:&dyn ObjectType,schema:u32,payload:&Value,transform:Transform,view:Viewport,extent:[f64;2],opacity:f64,indicate_extension:bool)->Result<Option<Vec<Primitive>>>{
    let Some(base)=provider.reference_paths(schema,payload)?else{return Ok(None);};
    let stroke=Stroke{color:Color(70,140,230),width:1./view.scale,opacity};
    if let Some(geometry)=provider.geometry(){
        // A construction point is a location, not a document-sized glyph.
        // Keep it visible at note-taking zoom without giving it snap area.
        if let Some(key)=geometry.independent_point_handle(){
            let feature=FeatureCoordinate{feature:key.into(),coordinate:Value::Null};
            if let Some(local)=geometry.evaluate_feature(schema,payload,&feature)?{
                let p=transform.apply(local);let r=4./view.scale;
                let commands=vec![
                    PathCommand::Move(Point::new(p.x-r,p.y)),PathCommand::Line(Point::new(p.x+r,p.y)),
                    PathCommand::Move(Point::new(p.x,p.y-r)),PathCommand::Line(Point::new(p.x,p.y+r)),
                ];
                return Ok(Some(vec![Primitive::Path{commands,fill:None,stroke:Some(Stroke{width:1.75/view.scale,..stroke})}]));
            }
        }
        let curves=geometry.curves(schema,payload)?;
        if curves.iter().any(|c|!c.domain().min.is_finite()||!c.domain().max.is_finite()){
            let bounds=view.document_bounds(extent);
            let mut out=vec![];
            for c in curves.iter().filter(|c|!c.domain().min.is_finite()||!c.domain().max.is_finite()){
                if let Some((a,b))=c.clipped_segment(transform,bounds){
                    out.push(Primitive::Path{commands:vec![PathCommand::Move(a),PathCommand::Line(b)],fill:None,stroke:Some(stroke.clone())});
                    if indicate_extension{
                        let mut commands=Vec::new();
                        if !c.domain().max.is_finite(){commands.extend(crate::construction_ink::extension_arrow(a,b,view));}
                        if !c.domain().min.is_finite(){commands.extend(crate::construction_ink::extension_arrow(b,a,view));}
                        if !commands.is_empty(){
                            out.push(Primitive::Path{commands,fill:None,stroke:Some(stroke.clone())});
                        }
                    }
                }
            }
            for commands in geometry.unbounded_reference_decorations(schema,payload)?{
                out.push(Primitive::Path{commands:commands.iter().map(|c|c.transformed(transform)).collect(),
                    fill:None,stroke:Some(stroke.clone())});
            }
            return Ok(Some(out));
        }
    }
    Ok(Some(base.into_iter().filter_map(|p|if let Primitive::Path{commands,..}=p{
        Some(Primitive::Path{commands:commands.iter().map(|c|c.transformed(transform)).collect(),fill:None,stroke:Some(stroke.clone())})
    }else{None}).collect()))
}

#[test]
fn kurbo_adapter_preserves_affine_convention_and_exact_line_projection(){
    let t=Transform::translation(Point::new(4.,8.)).then(Transform::rotation(std::f64::consts::FRAC_PI_2));
    let p=t.apply(Point::new(2.,3.));
    assert!((p.x+11.).abs()<1e-9&&(p.y-6.).abs()<1e-9);
    let p=t.inverse().unwrap().apply(p);assert!((p.x-2.).abs()<1e-9&&(p.y-3.).abs()<1e-9);
    let c=KurboCurve(kurbo::Line::new((0.,0.),(10.,0.)));
    let p=c.project(Point::new(4.,3.),Transform::default()).unwrap();
    assert!((p.parameter-0.4).abs()<1e-9&&(p.distance-3.).abs()<1e-9);
    assert!((c.arc_length(0.2,0.8,Transform::default())-6.).abs()<1e-9);
}

#[cfg(test)]
mod associative_dependency_tests{
    use super::*;
    use GeometryEvaluation::{Available,Unavailable};
    #[test]
    fn unavailable_chain_recovers_without_replacing_definitions(){
        // Two independent line parameters feed an intersection, then a
        // dependent point. An unrelated branch must never be reevaluated.
        let graph=GeometryDependencies::from_edges([1,2,3,4,5,6],[(1,3),(2,3),(3,4),(5,6)]).unwrap();
        let mut slope=1.0_f64;
        let mut values=BTreeMap::new();
        let mut calls=Vec::new();
        let mut run=|dirty:BTreeSet<u64>,values:&mut BTreeMap<u64,GeometryEvaluation<f64>>,slope:f64,calls:&mut Vec<u64>|{
            graph.evaluate(dirty,values,|id,p|{
                calls.push(id);
                Ok(match id{
                    1=>Some(slope),2=>Some(8.),
                    3=>(*p[&1]!=0.).then(||*p[&2]/ *p[&1]),
                    4=>Some(*p[&3]+2.),5=>Some(10.),6=>Some(*p[&5]*2.),
                    _=>unreachable!(),
                })
            })
        };
        run([1,2,3,4,5,6].into_iter().collect(),&mut values,slope,&mut calls).unwrap();
        assert_eq!(values[&4],Available(10.));
        slope=0.;calls.clear();
        let changed=run([1].into_iter().collect(),&mut values,slope,&mut calls).unwrap();
        assert_eq!(changed,[1,3,4].into_iter().collect());
        assert_eq!(calls,vec![1,3]); // downstream math not called on invalid input
        assert_eq!(values[&3],Unavailable);
        assert_eq!(values[&4],Unavailable);
        assert_eq!(values[&6],Available(20.));
        slope=2.;calls.clear();
        run([1].into_iter().collect(),&mut values,slope,&mut calls).unwrap();
        assert_eq!(calls,vec![1,3,4]);
        assert_eq!(values[&3],Available(4.));
        assert_eq!(values[&4],Available(6.));
    }
    #[test]
    fn failed_evaluation_is_atomic_and_topology_is_checked(){
        assert!(GeometryDependencies::from_edges([1,2],[(1,2),(2,1)]).is_err());
        assert!(GeometryDependencies::from_edges([1],[(1,2)]).is_err());
        let graph=GeometryDependencies::from_edges([1,2],[(1,2)]).unwrap();
        let mut values=BTreeMap::from([(1,Available(1)),(2,Available(2))]);
        let old=values.clone();
        assert!(graph.evaluate([1].into_iter().collect(),&mut values,|id,_|{
            if id==2{Err("provider evaluation failed".into())}else{Ok(Some(3))}
        }).is_err());
        assert_eq!(values,old);
        assert!(graph.evaluate([99].into_iter().collect(),&mut values,|_,_|Ok(Some(0))).is_err());
        assert_eq!(values,old);
    }
}

#[cfg(test)]
mod persistent_intersection_coordinate_tests{
    use super::*;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn line(a:Point,b:Point)->Box<dyn Curve>{
        Box::new(AffineCurve{origin:a,direction_point:b,domain:CurveDomain::UNIT})
    }
    fn chain(width:f64,name:&str)->Result<crate::CompositeCurve>{
        crate::CompositeCurve::named(vec![
            ("prefix".into(),line(p(-width,0.),p(0.,0.))),
            (name.into(),line(p(0.,0.),p(10.,0.))),
        ],false)
    }
    #[test]
    fn intersection_seed_tracks_named_component_after_parent_reparameterization()->Result<()>{
        let original=chain(10.,"crossing")?;
        let location=CurveLocation::capture(1,"perimeter".into(),&original,0.75).unwrap();
        assert_eq!(location.coordinate["component"],"crossing");
        assert_eq!(location.coordinate["coordinate"],0.5);
        let wire=serde_json::to_value(&location)?;
        assert_eq!(wire["parameter"]["component"],"crossing");
        let restored:CurveLocation=serde_json::from_value(wire)?;
        let cutter=AffineCurve{origin:p(5.,-10.),direction_point:p(5.,10.),domain:CurveDomain::UNIT};
        let moved=chain(100.,"crossing")?;
        let seed=restored.seed(&moved).unwrap();
        assert!((seed-0.75).abs()>0.2);
        assert!((moved.point_at(seed)-p(5.,0.)).hypot()<1e-8);
        let t=Transform::default();
        let (point,u,v,_)=refine_curve_crossing(&moved,t,&cutter,t,seed,0.5,1e-8).unwrap();
        assert!((point-p(5.,0.)).hypot()<1e-8);
        assert!((v-0.5).abs()<1e-8);
        let updated=CurveLocation::capture(1,"perimeter".into(),&moved,u).unwrap();
        assert_eq!(updated.coordinate["component"],"crossing");
        assert!(restored.seed(&chain(100.,"replacement")?).is_none());
        Ok(())
    }
    #[test]
    fn collapsed_intersection_component_is_unavailable_without_losing_attachment()->Result<()>{
        let original=chain(10.,"crossing")?;
        let location=CurveLocation::capture(1,"perimeter".into(),&original,0.25).unwrap();
        assert_eq!(location.coordinate["component"],"prefix");
        let collapsed=chain(0.,"crossing")?;
        assert_eq!(collapsed.resolve_coordinate(&location.coordinate),Some(0.));
        assert!(location.seed(&collapsed).is_none());
        assert!(location.refresh(&collapsed,0.).is_none());
        let restored=chain(20.,"crossing")?;
        let t=location.seed(&restored).unwrap();
        assert!((restored.point_at(t)-p(-10.,0.)).hypot()<1e-8);
        Ok(())
    }
    #[test]
    fn stationary_intersection_at_shared_endpoint_retains_original_component()->Result<()>{
        let curve=chain(10.,"crossing")?;
        let original=CurveLocation{object_id:1,feature:"perimeter".into(),coordinate:serde_json::json!({"component":"prefix","coordinate":1.})};
        assert_eq!(original.seed(&curve),Some(0.5));
        assert_eq!(original.refresh(&curve,0.5),Some(original.clone()));
        let updated=original.refresh(&curve,0.6).unwrap();
        assert_eq!(updated.coordinate["component"],"crossing");
        Ok(())
    }
    #[test]
    fn crossing_capture_rejects_non_inverse_provider_mapping(){
        struct Bad;
        impl Curve for Bad{
            fn point_at(&self,t:f64)->Point{p(t,0.)}
            fn resolve_coordinate(&self,_:&Value)->Option<f64>{Some(0.75)}
        }
        assert!(CurveLocation::capture(1,"bad".into(),&Bad,0.25).is_none());
    }
    #[test]
    fn scalar_curves_keep_the_existing_wire_coordinate()->Result<()>{
        let c=AffineCurve{origin:p(0.,0.),direction_point:p(2.,0.),domain:CurveDomain::UNIT};
        let location:CurveLocation=serde_json::from_value(serde_json::json!({"object_id":1,"feature":"line","parameter":0.25}))?;
        assert_eq!(location.seed(&c),Some(0.25));
        assert_eq!(CurveLocation::capture(1,"line".into(),&c,0.25),Some(location));
        Ok(())
    }
}

#[cfg(test)]
mod crossing_conditioning_tests{
    use super::*;
    fn p(x:f64,y:f64)->Point{Point::new(x,y)}
    fn line(a:Point,b:Point)->AffineCurve{AffineCurve{origin:a,direction_point:b,domain:CurveDomain::UNIT}}
    #[test]
    fn affine_views_and_lengths_do_not_lose_small_vectors_to_translation(){
        let a=line(p(0.,0.),p(0.001,0.));
        let t=Transform([2.,1.,0.,3.,1e15,-1e15]);
        // Both translated endpoints round to the same representable point.
        assert_eq!(t.apply(a.origin),t.apply(a.direction_point));
        let expected=0.002_f64.hypot(0.001);
        assert!((a.arc_length(0.,1.,t)-expected).abs()<1e-14);
        assert!((a.arc_length(0.25,0.75,t)-expected*0.5).abs()<1e-14);
        let mut views=RepresentationSet::default();
        a.mathematical_views(t,&mut views);
        let view=views.get::<AffineParametric>().unwrap();
        assert_eq!(view.direction,kurbo::Vec2::new(0.002,0.001));
        let equation=a.implicit_equation(t).unwrap();
        let normal=equation.gradient(t.apply(a.origin)).unwrap();
        assert!(normal.dot(view.direction).abs()<1e-14);
        assert_eq!(equation.value(t.apply(a.origin)),0.);
        // At this scale point coordinates are still limited by f64;
        // the mathematical vector and length must not become zero.
    }
    #[test]
    fn crossing_refinement_handles_tiny_and_large_derivatives(){
        for scale in [1e-160,1e-6,1.,1e160]{
            let a=line(p(-scale,0.),p(scale,0.));
            let b=line(p(0.,-scale),p(0.,scale));
            let t=Transform::default();
            let (q,u,v,orientation)=refine_curve_crossing(&a,t,&b,t,0.4,0.6,scale*1e-8).unwrap();
            assert!(q.x.hypot(q.y)/scale<1e-7);
            assert!((u-0.5).abs()<1e-7&&(v-0.5).abs()<1e-7);
            assert_eq!(orientation,-1);
        }
    }
    #[test]
    fn crossing_backtracking_avoids_overshoot_in_flat_cubic(){
        struct Flat;
        impl Curve for Flat{
            fn point_at(&self,t:f64)->Point{p(t,(t-0.5).powi(3)-0.001)}
        }
        let horizontal=line(p(0.,0.),p(1.,0.));
        let t=Transform::default();
        for seed in [0.51,0.52,0.55,0.65,0.95]{
            let (q,u,v,_)=refine_curve_crossing(&Flat,t,&horizontal,t,seed,seed,1e-10).unwrap();
            assert!((q-p(0.6,0.)).hypot()<1e-8);
            assert!((u-0.6).abs()<1e-8&&(v-0.6).abs()<1e-8);
        }
    }
    #[test]
    fn crossing_step_respects_open_trim_and_closed_seam()->Result<()>{
        let t=Transform::default();
        let circle=crate::EllipticArc::circular(p(0.,0.),1.,0.,std::f64::consts::TAU)?;
        let horizontal=line(p(0.5,-0.01),p(1.5,-0.01));
        let (q,u,_,_)=refine_curve_crossing(&circle,t,&horizontal,t,0.001,0.5,1e-10).unwrap();
        assert!(u>0.99&&u<1.);
        assert!((q-p((1_f64-0.0001).sqrt(),-0.01)).hypot()<1e-8);
        let short=line(p(0.,0.),p(1.,0.));
        let outside=line(p(1.1,-1.),p(1.1,1.));
        assert!(refine_curve_crossing(&short,t,&outside,t,0.95,0.5,1e-10).is_none());
        Ok(())
    }
    #[test]
    fn generic_derivative_ignores_translation_and_uses_one_sided_endpoint_interval(){
        struct Generic;
        impl Curve for Generic{fn point_at(&self,t:f64)->Point{p(t,2.*t)}}
        let transform=Transform([2.,1.,0.,3.,1e15,-1e15]);
        for t in [0.,0.4,1.]{
            let d=Generic.derivative(t,transform).unwrap();
            assert!((d-kurbo::Vec2::new(2.,7.)).hypot()<1e-9);
        }
    }
    #[test]
    fn translated_crossing_refines_when_world_finite_difference_collapses(){
        let a=line(p(-1.,0.),p(1.,0.));let b=line(p(0.,-1.),p(0.,1.));
        let t=Transform::translation(p(1e12,1e12));
        let (point,u,v,_)=refine_curve_crossing(&a,t,&b,t,0.4,0.6,1e-7).unwrap();
        assert_eq!(point,p(1e12,1e12));
        assert!((u-0.5).abs()<1e-4&&(v-0.5).abs()<1e-4);
        assert!(refine_curve_crossing(&a,t,&a,t,0.5,0.5,1e-7).is_none());
    }
}
