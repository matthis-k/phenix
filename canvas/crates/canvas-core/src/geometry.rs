//! Optional, open geometry capabilities. No built-in semantic shape types.
use super::*;

impl Transform {
    pub fn apply(self, p: Point) -> Point {
        let [a,b,c,d,e,f]=self.0;
        Point::new(a*p.x+c*p.y+e,b*p.x+d*p.y+f)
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
