//! Four independently named corners and edges, with variant-specific constraints.
//! Rectangles retain their established boundary and axis-capture provider.
use canvas_core::{
    AffineCurve, BaselineInput, BoundaryParts, CanvasControl, Capture, CaptureFlow,
    Color, Construction, Curve, CurveDomain, GeometryProperty, GeometryProvider, ObjectDraft,
    ObjectType, PathCommand, PayloadEditing, Point, Presentation, PresentationSubject, Primitive,
    PropertyChange, PropertySubject, Result, Stroke,
};
use kurbo::Vec2;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const CORNERS: [&str; 4] = ["a", "b", "c", "d"];
const EDGES: [&str; 4] = ["edge-ab", "edge-bc", "edge-cd", "edge-da"];
const PAIRS: [(usize, usize); 4] = [(0, 1), (1, 2), (2, 3), (3, 0)];
const GUIDE_POINT: &str = "phenix.geometry.guide.point";
const SQUARE: &str = "phenix.geometry.construct.square";
const PARALLELOGRAM: &str = "phenix.geometry.construct.parallelogram";
const FREE: &str = "phenix.geometry.construct.quadrilateral";

#[derive(Clone, Copy)]
enum Variant {
    Square,
    Parallelogram,
    Free,
}

impl Variant {
    fn object_id(self) -> &'static str {
        match self {
            Self::Square => "phenix.geometry.guide.square",
            Self::Parallelogram => "phenix.geometry.guide.parallelogram",
            Self::Free => "phenix.geometry.guide.quadrilateral",
        }
    }

    fn tool_id(self) -> &'static str {
        match self {
            Self::Square => SQUARE,
            Self::Parallelogram => PARALLELOGRAM,
            Self::Free => FREE,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Square => "Square",
            Self::Parallelogram => "Parallelogram",
            Self::Free => "Free 4-sided",
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Quad {
    corners: [Point; 4],
}

fn left(p: Vec2) -> Vec2 {
    Vec2::new(p.y, -p.x)
}

fn cross(a: Point, b: Point, c: Point) -> f64 {
    let (u, v) = (b-a, c-a);
    u.x*v.y-u.y*v.x
}

fn opposite_edges_touch(a: Point, b: Point, c: Point, d: Point, epsilon: f64, length_tolerance: f64) -> bool {
    let orientation = |a,b,c| {
        let v = cross(a,b,c);
        if v.abs() <= epsilon { 0 } else if v > 0. { 1 } else { -1 }
    };
    let within = |a: Point, b: Point, p: Point| {
        p.x >= a.x.min(b.x)-length_tolerance && p.x <= a.x.max(b.x)+length_tolerance &&
        p.y >= a.y.min(b.y)-length_tolerance && p.y <= a.y.max(b.y)+length_tolerance
    };
    let (ac, ad, ca, cb) = (orientation(a,b,c),orientation(a,b,d),orientation(c,d,a),orientation(c,d,b));
    ac*ad < 0 && ca*cb < 0 ||
        ac == 0 && within(a,b,c) || ad == 0 && within(a,b,d) ||
        ca == 0 && within(c,d,a) || cb == 0 && within(c,d,b)
}

impl Quad {
    fn square(a: Point, b: Point) -> Self {
        let side = left(b-a);
        Self { corners: [a, b, b+side, a+side] }
    }

    fn parallelogram(a: Point, b: Point, c: Point) -> Self {
        Self { corners: [a, b, c, a+(c-b)] }
    }

    fn validate(self, variant: Variant) -> Result<Self> {
        let [a,b,c,d] = self.corners;
        if !self.corners.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
            return Err("non-finite quadrilateral corner".into());
        }
        let max_side = PAIRS.iter().map(|&(i,j)| (self.corners[i]-self.corners[j]).hypot()).fold(0.,f64::max);
        if !max_side.is_finite() || max_side == 0. { return Err("quadrilateral needs finite sides".into()); }
        let length_tolerance = max_side*1e-10;
        let area_tolerance = max_side*length_tolerance;
        if PAIRS.iter().any(|&(i,j)| (self.corners[i]-self.corners[j]).hypot() <= length_tolerance)
            || (cross(a,b,c)+cross(a,c,d)).abs() <= area_tolerance {
            return Err("quadrilateral needs four distinct corners and nonzero area".into());
        }
        match variant {
            Variant::Free => {
                if opposite_edges_touch(a,b,c,d,area_tolerance,length_tolerance)
                    || opposite_edges_touch(b,c,d,a,area_tolerance,length_tolerance) {
                    return Err("opposite edges cross or touch".into());
                }
            }
            Variant::Square | Variant::Parallelogram => {
                if ((b-a)-(c-d)).hypot() > length_tolerance || ((c-b)-(d-a)).hypot() > length_tolerance{
                    return Err("opposite sides must be parallel and equal".into());
                }
                if let Variant::Square = variant {
                    let (u,v) = (b-a,c-b);
                    if (u.hypot()-v.hypot()).abs() > length_tolerance || (u.x*v.x+u.y*v.y).abs() > area_tolerance {
                        return Err("square sides must be perpendicular and equal".into());
                    }
                }
            }
        }
        Ok(self)
    }

    fn drag(self, variant: Variant, i: usize, p: Point) -> Result<Self> {
        let mut next = self;
        next.corners[i] = p;
        match variant {
            Variant::Free => {}
            Variant::Square => {
                // Keep the opposite corner fixed. Use the same handedness
                // so the adjacent vertex identities survive rotation.
                let o = self.corners[(i+2)%4];
                let mid = p+(o-p)*0.5;
                let half = (o-p)*0.5;
                let sign = -cross(self.corners[0],self.corners[1],self.corners[2]).signum();
                let normal = left(half)*sign;
                next.corners[(i+1)%4] = mid-normal;
                next.corners[(i+3)%4] = mid+normal;
            }
            Variant::Parallelogram => {
                // Keep two corners fixed. Dragging the far side slides
                // the entire side; a base edit retains the other base end.
                let j = [3,2,3,2][i];
                let k = next.corners;
                next.corners[j] = k[(j+1)%4]+(k[(j+3)%4]-k[(j+2)%4]);
            }
        }
        next.validate(variant)
    }
}

struct Provider(Variant);

impl Provider {
    fn decode(&self, schema: u32, payload: &Value) -> Result<Quad> {
        if schema != 1 { return Err("unsupported quadrilateral schema".into()); }
        serde_json::from_value::<Quad>(payload.clone())?.validate(self.0)
    }
}

fn outline(points: &[Point], closed: bool, width: f64) -> Primitive {
    let mut commands = vec![PathCommand::Move(points[0])];
    commands.extend(points[1..].iter().copied().map(PathCommand::Line));
    if closed { commands.push(PathCommand::Close); }
    Primitive::Path { commands, fill: None, stroke: Some(Stroke { color: Color(70,140,230), width, opacity: 1. }) }
}

impl ObjectType for Provider {
    fn id(&self) -> &'static str { self.0.object_id() }
    fn validate(&self, s: u32, v: &Value) -> Result<()> { self.decode(s, v).map(|_| ()) }
    fn geometry(&self) -> Option<&dyn GeometryProvider> { Some(self) }
    fn editing(&self) -> Option<&dyn PayloadEditing> { Some(self) }
    fn render(&self, s: u32, v: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        out.push(outline(&self.decode(s,v)?.corners, true, 1.));
        Ok(())
    }
    fn present(&self, s: PresentationSubject<'_>, out: &mut Presentation) -> Result<()> {
        let [a,b,c,d] = self.decode(s.schema,s.payload)?.corners.map(|p| s.transform.apply(p));
        out.measurement_origin=Some(a+(c-a)*0.5);
        let sign = cross(a,b,c).signum();
        let side = |a: Point,b: Point| {let v=left(b-a)*sign;Point::new(v.x,v.y)};
        out.distance(a,b,"",side(a,b));
        if !matches!(self.0,Variant::Square) { out.distance(b,c,"",side(b,c)); }
        if matches!(self.0,Variant::Free) {
            out.distance(c,d,"",side(c,d));out.distance(d,a,"",side(d,a));
        }
        Ok(())
    }
}

impl GeometryProvider for Provider {
    fn anchor_names(&self) -> &[&str] { &CORNERS }
    fn curve_names(&self) -> &[&str] { &EDGES }
    fn anchors(&self, s: u32, v: &Value) -> Result<Vec<Point>> { Ok(self.decode(s,v)?.corners.to_vec()) }
    fn curves(&self, s: u32, v: &Value) -> Result<Vec<Box<dyn Curve>>> {
        let p = self.decode(s,v)?.corners;
        Ok(PAIRS.iter().map(|&(i,j)| Box::new(AffineCurve {
            origin:p[i],direction_point:p[j],domain:CurveDomain::UNIT,
        }) as Box<dyn Curve>).collect())
    }

    fn snap_bounds(&self, s: u32, v: &Value) -> Result<Option<[f64;4]>> {
        let [a,b,c,d]=self.decode(s,v)?.corners;
        Ok(Some([b,c,d].iter().fold([a.x,a.y,a.x,a.y], |[x0,y0,x1,y1],p|
            [x0.min(p.x),y0.min(p.y),x1.max(p.x),y1.max(p.y)])))
    }

    fn boundary_parts(&self,s:u32,v:&Value)->Result<Option<BoundaryParts>>{
        Ok(Some(BoundaryParts{
            point_type:GUIDE_POINT,segment_type:"phenix.geometry.guide.line",painted_segment_type:"phenix.geometry.line",
            vertices:CORNERS.into_iter().zip(self.decode(s,v)?.corners).collect(),edges:PAIRS.to_vec(),
        }))
    }
}

fn corner_index(key: &str) -> Result<usize> {
    CORNERS.iter().position(|k| *k==key).ok_or_else(|| "unknown quadrilateral corner".into())
}

const X: [(&str,&str);4] = [("a-x","A · X"),("b-x","B · X"),("c-x","C · X"),("d-x","D · X")];
const Y: [(&str,&str);4] = [("a-y","A · Y"),("b-y","B · Y"),("c-y","C · Y"),("d-y","D · Y")];

impl PayloadEditing for Provider {
    fn handles(&self, s: u32, v: &Value) -> Result<Vec<CanvasControl>> {
        Ok(CORNERS.iter().zip(self.decode(s,v)?.corners).map(|(&key,p)| CanvasControl::handle(key,p)).collect())
    }

    fn edit(&self, s: u32, v: &Value, key: &str, p: Point) -> Result<Value> {
        Ok(serde_json::to_value(self.decode(s,v)?.drag(self.0,corner_index(key)?,p)?)?)
    }

    fn apply_geometry_points(&self, s:u32, v:&Value, points:&BTreeMap<String,Point>)->Result<Option<Value>>{
        let old=self.decode(s,v)?;
        let mut next=old;
        for (key,&p) in points { next.corners[corner_index(key)?]=p; }
        let [a,b,c,_]=next.corners;
        next=match self.0{
            Variant::Square => {
                if points.keys().any(|key| !matches!(key.as_str(),"a"|"b")){
                    return Err("square bindings belong to its first side".into());
                }
                Quad::square(a,b)
            }
            Variant::Parallelogram => {
                if points.contains_key("d"){return Err("parallelogram's fourth corner is derived".into());}
                let c=if !points.contains_key("c") && [a,b]!=[old.corners[0],old.corners[1]] {
                    let base=b-a;
                    let old_base=old.corners[1]-old.corners[0];
                    let turn=base.y.atan2(base.x)-old_base.y.atan2(old_base.x);
                    let (sn,cs)=turn.sin_cos();
                    let u=old.corners[2]-old.corners[1];
                    b+Vec2::new(cs*u.x-sn*u.y,sn*u.x+cs*u.y)
                } else {c};
                Quad::parallelogram(a,b,c)
            }
            Variant::Free => next,
        };
        Ok(Some(serde_json::to_value(next.validate(self.0)?)?))
    }

    fn properties(&self, s: &PropertySubject<'_>) -> Result<Vec<GeometryProperty>> {
        let o=s.object;
        let p=self.decode(o.schema,&o.payload)?.corners;
        let scale=s.format.document_units_per_unit;
        Ok(p.iter().enumerate().flat_map(|(i,&local)| {
            let at=o.transform.apply(local);
            let editable=s.can_move(CORNERS[i]);
            [(X[i], at.x),(Y[i], at.y)].map(|((key,label),value)|
                GeometryProperty::number(key,label,value/scale,s.format.unit,editable))
        }).collect())
    }

    fn edit_property(&self, s: &PropertySubject<'_>, change: &PropertyChange) -> Result<Value> {
        let i=X.iter().zip(Y).position(|(x,y)| change.key==x.0 || change.key==y.0).ok_or("unknown corner coordinate")?;
        if !s.can_move(CORNERS[i]){return Err("corner is locked to its source".into());}
        let o=s.object;
        let p=self.decode(o.schema,&o.payload)?.corners;
        let mut at=o.transform.apply(p[i]);
        let v=change.value*s.format.document_units_per_unit;
        if change.key==X[i].0 {at.x=v;}else{at.y=v;}
        let local=o.transform.inverse().ok_or("noninvertible placement")?.apply(at);
        self.edit(o.schema,&o.payload,CORNERS[i],local)
    }
}

impl Construction for Provider {
    fn surfaces(&self) -> &'static [&'static str] { &[canvas_core::WHEEL_SURFACE, canvas_core::SIDEBAR_SURFACE] }
    fn object(&self) -> &dyn ObjectType { self }
    fn tool_id(&self) -> &'static str { self.0.tool_id() }
    fn label(&self) -> &'static str { self.0.label() }
    fn icon(&self) -> Option<&'static str> {
        Some(match self.0{
            Variant::Square=>"M 5 5 H 19 V 19 H 5 Z",
            Variant::Parallelogram=>"M 8 6 H 21 L 16 18 H 3 Z",
            Variant::Free=>"M 3 8 L 17 4 L 21 15 L 7 20 Z",
        })
    }

    fn capture_flow(&self, _: &Value) -> CaptureFlow {
        match self.0 {
            Variant::Square=>CaptureFlow::new(&[Capture::Endpoints]).bind(&[(0,"a"),(1,"b")]),
            Variant::Parallelogram=>CaptureFlow::new(&[Capture::Endpoints,Capture::Point])
                .bind(&[(0,"a"),(1,"b"),(2,"c")])
                .reuse_baseline(BaselineInput::segment("Base reused · Tap corner C")),
            Variant::Free=>CaptureFlow::new(&[Capture::Point,Capture::Point,Capture::Point,Capture::Point])
                .bind(&[(0,"a"),(1,"b"),(2,"c"),(3,"d")]),
        }.crossing_point(GUIDE_POINT)
    }

    fn capture_hint(&self, step: usize, _: &Value) -> Option<&'static str> {
        Some(match self.0 {
            Variant::Square => "Drag the first side",
            Variant::Parallelogram if step==0 => "Drag A to B or tap a base segment",
            Variant::Parallelogram => "Tap corner C to finish",
            Variant::Free => ["Tap first corner","Tap second corner","Tap third corner","Tap fourth corner"][step.min(3)],
        })
    }

    fn capture_guides(&self,p:&[Point],_:&Value,v:canvas_core::Viewport)->Option<Vec<Primitive>>{
        let count = match self.0 { Variant::Square=>2,Variant::Parallelogram=>3,Variant::Free=>4 };
        if p.len() < 2 {return None;}
        if p.len() < count {Some(vec![outline(p,false,1.3/v.scale)])} else {Some(vec![])}
    }

    fn scenario_points(&self, _: &Value) -> Option<Vec<Point>> {
        let [a,b,c,d] = [(42.,135.),(117.,135.),(152.,68.),(48.,58.)].map(|(x,y)| Point::new(x,y));
        Some(match self.0 {
            Variant::Square => vec![a,b],
            Variant::Parallelogram => vec![a,b,c],
            Variant::Free => vec![a,b,c,d],
        })
    }

    fn scenario_position_only(&self)->bool {true}

    fn build(&self,p:&[Point],_:&Value)->Result<ObjectDraft>{
        let q = match (self.0,p){
            (Variant::Square,[a,b])=>Quad::square(*a,*b),
            (Variant::Parallelogram,[a,b,c])=>Quad::parallelogram(*a,*b,*c),
            (Variant::Free,[a,b,c,d])=>Quad{corners:[*a,*b,*c,*d]},
            _=>return Err("incomplete quadrilateral capture".into()),
        };
        Ok(ObjectDraft::local(serde_json::to_value(q.validate(self.0)?)?))
    }
}

pub fn register(r: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
    for v in [Variant::Square,Variant::Parallelogram,Variant::Free] {
        canvas_core::register_reference(r, || Provider(v),v.object_id(),v.tool_id(),v.label())?;
    }
    Ok(())
}
