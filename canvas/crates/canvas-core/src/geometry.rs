//! Optional, open geometry capabilities. No built-in semantic shape types.
use super::*;

impl Transform {
    /// Composition in application order: first self, then next.
    pub fn then(self,next:Self)->Self {
        let [a,b,c,d,e,f]=self.0;let [g,h,i,j,k,l]=next.0;
        Self([g*a+i*b,h*a+j*b,g*c+i*d,h*c+j*d,g*e+i*f+k,h*e+j*f+l])
    }
    pub fn translation(delta:Point)->Self {Self([1.,0.,0.,1.,delta.x,delta.y])}
    pub fn rotation(angle:f64)->Self {
        let (sin,cos)=angle.sin_cos();Self([cos,sin,-sin,cos,0.,0.])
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
        let [a,b,c,d,e,f]=self.0;let det=a*d-b*c;
        if det==0.||!det.is_finite(){return None;}
        let inverse=Self([d/det,-b/det,-c/det,a/det,(c*f-d*e)/det,(b*e-a*f)/det]);
        inverse.0.iter().all(|v|v.is_finite()).then_some(inverse)
    }
    pub fn rigid_local(self,p:Point)->Point{
        let [a,b,c,d,e,f]=self.0;let x=p.x-e;let y=p.y-f;
        Point::new(a*x+b*y,c*x+d*y)
    }
    pub fn apply(self, p: Point) -> Point {
        let [a,b,c,d,e,f]=self.0;
        Point::new(a*p.x+c*p.y+e,b*p.x+d*p.y+f)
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
pub struct Projection { pub point: Point, pub distance: f64 }
impl Projection {
    pub fn new(point: Point, query: Point) -> Self {
        Self { point, distance: (point.x-query.x).hypot(point.y-query.y) }
    }
}

/// Curves have a bounded normalized parameter interval. Providers may override
/// projection with exact algorithms; the common fallback works after transforms.
pub trait Curve: Send + Sync {
    fn point_at(&self, t: f64) -> Point;
    fn project(&self, query: Point, transform: Transform) -> Option<Projection> {
        sampled_projection(self, query, transform)
    }
}

/// Numerical fallback for arbitrary smooth curves. Not an exact CAD solver:
/// high-frequency or discontinuous curves should provide their own projection.
pub fn sampled_projection<C: Curve + ?Sized>(curve:&C,query:Point,transform:Transform)->Option<Projection> {
    let at=|t:f64| Projection::new(transform.apply(curve.point_at(t)),query);
    let mut best=at(0.);
    let mut index=0;
    if !best.distance.is_finite() { return None; }
    const N:usize=128;
    for i in 1..=N {
        let candidate=at(i as f64/N as f64);
        if candidate.distance<best.distance { best=candidate; index=i; }
    }
    let mut lo=index.saturating_sub(1) as f64/N as f64;
    let mut hi=(index+1).min(N) as f64/N as f64;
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

/// Optional capability of a semantic object provider. Curves and anchors use
/// object-local coordinates; callers can apply the generic object transform.
pub trait GeometryProvider: Send + Sync {
    fn anchors(&self, schema:u32,payload:&Value)->Result<Vec<Point>>;
    fn curves(&self, schema:u32,payload:&Value)->Result<Vec<Box<dyn Curve>>>;
}

/// The returned curve borrows the provider lease; its executable implementation
/// cannot outlive the resolved composition.
pub struct CurveGuide<'a> {
    curve: Box<dyn Curve>,
    transform: Transform,
    pub object_id: u64,
    _lease: &'a ContributionHandle<ObjectContribution>,
}
impl CurveGuide<'_> {
    pub fn project(&self,query:Point)->Option<Projection> { self.curve.project(query,self.transform) }
}
impl ToolRead<'_> {
    /// Reference geometry is explicitly requested by a tool. Use the
    /// same local geometry and transform as normal objects, without paint.
    pub fn reference_overlay(&self,out:&mut Vec<Primitive>)->Result<()>{
        for layer in self.document.layers().iter().filter(|l|l.visible){
            for o in self.document.objects().iter().filter(|o|o.layer==layer.id){
                let Some(provider)=self.contributions.objects.get(&o.type_id)else{continue;};
                if let Some(paths)=provider.0.reference_paths(o.schema,&o.payload)?{
                    for p in paths{
                        if let Primitive::Path{commands,..}=p{
                            out.push(Primitive::Path{commands:commands.iter().map(|p|p.transformed(o.transform)).collect(),fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1./self.view.scale,opacity:0.55})});
                        }
                    }
                }
            }
        }
        Ok(())
    }
    /// Visible locked layers remain useful as construction references.
    pub fn nearest_curve(&self,query:Point,tolerance:f64)->Result<Option<CurveGuide<'_>>> {
        if !tolerance.is_finite() || tolerance<0. || !query.x.is_finite() || !query.y.is_finite() { return Err("invalid snap query".into()); }
        let mut best:Option<CurveGuide<'_>>=None;
        let mut distance=tolerance;
        for layer in self.document.layers().iter().rev().filter(|l|l.visible) {
            for object in self.document.objects().iter().rev().filter(|o|o.layer==layer.id) {
                let Some(provider)=self.contributions.objects.get(object.type_id.as_str()) else { continue; };
                let Some(geometry)=provider.0.geometry() else { continue; };
                for curve in geometry.curves(object.schema,&object.payload)? {
                    if let Some(hit)=curve.project(query,object.transform) {
                        if hit.distance<=distance && (best.is_none() || hit.distance<distance) {
                            distance=hit.distance;
                            best=Some(CurveGuide{curve,transform:object.transform,object_id:object.id,_lease:provider});
                        }
                    }
                }
            }
        }
        Ok(best)
    }
    /// Prefer explicit anchors over nearby curve interiors. The caller chooses
    /// a tolerance in document units (e.g. screen pixels / viewport scale).
    pub fn snap(&self,query:Point,tolerance:f64)->Result<Point> {
        if !tolerance.is_finite() || tolerance<0. || !query.x.is_finite() || !query.y.is_finite() { return Err("invalid snap query".into()); }
        let mut best:Option<Projection>=None;
        for layer in self.document.layers().iter().rev().filter(|l|l.visible) {
            for object in self.document.objects().iter().rev().filter(|o|o.layer==layer.id) {
                let Some(provider)=self.contributions.objects.get(object.type_id.as_str()) else { continue; };
                let Some(geometry)=provider.0.geometry() else { continue; };
                for anchor in geometry.anchors(object.schema,&object.payload)? {
                    let hit=Projection::new(object.transform.apply(anchor),query);
                    if hit.distance<=tolerance && best.is_none_or(|p|hit.distance<p.distance) { best=Some(hit); }
                }
            }
        }
        if let Some(hit)=best { return Ok(hit.point); }
        Ok(self.nearest_curve(query,tolerance)?.and_then(|g|g.project(query)).map_or(query,|p|p.point))
    }
}
