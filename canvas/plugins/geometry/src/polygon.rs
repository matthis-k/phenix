//! A side count and a constraint, independent of the toolbar's named shortcuts.
use canvas_core::{
    AffineCurve, BoundaryParts, CanvasControl, Capture, CaptureFlow, Color, Construction,
    Curve, CurveDomain, GeometryProvider, ObjectDraft, ObjectType, Parameter, PathCommand,
    PayloadEditing, Point, Primitive, Result, Stroke,
};
use kurbo::Vec2;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use super::polygon_equal;

pub const FREE: &str = "phenix.geometry.construct.polygon";
pub const REGULAR: &str = "phenix.geometry.construct.regular-polygon";
pub const EQUAL: &str = "phenix.geometry.construct.equiangular-polygon";
pub const MIN_SIDES: usize = 3;
pub const MAX_SIDES: usize = 16;
pub const DEFAULT_SIDES: usize = 4;
const CORNERS: [&str; MAX_SIDES] = ["v1","v2","v3","v4","v5","v6","v7","v8","v9","v10","v11","v12","v13","v14","v15","v16"];
const EDGES: [&str; MAX_SIDES] = ["e1","e2","e3","e4","e5","e6","e7","e8","e9","e10","e11","e12","e13","e14","e15","e16"];
const FREE_CAPTURES: [Capture; MAX_SIDES] = [Capture::Point; MAX_SIDES];
const BINDINGS: [(usize,&str); MAX_SIDES] = [
    (0,"v1"),(1,"v2"),(2,"v3"),(3,"v4"),(4,"v5"),(5,"v6"),(6,"v7"),(7,"v8"),
    (8,"v9"),(9,"v10"),(10,"v11"),(11,"v12"),(12,"v13"),(13,"v14"),(14,"v15"),(15,"v16"),
];
const GUIDE_POINT: &str = "phenix.geometry.guide.point";
const ICON: &str = "M 12 3 L 20.5 9 V 17 L 12 21 L 3.5 17 V 9 Z";
const SIDES_ICON: &str = "M 4 7 H 20 M 4 12 H 20 M 4 17 H 20";

#[derive(Clone,Copy,PartialEq,Eq)]
enum Rule { Free, EqualAngles, Regular }
impl Rule {
    fn minimum(self)->usize { if self==Self::EqualAngles{5}else{MIN_SIDES} }
    fn tool(self)->&'static str { match self { Self::Free=>FREE,Self::EqualAngles=>EQUAL,Self::Regular=>REGULAR } }
    fn label(self)->&'static str { match self { Self::Free=>"Free polygon",Self::EqualAngles=>"Equal-angle polygon",Self::Regular=>"Regular polygon" } }
    fn object(self)->&'static str {
        match self {
            Self::Free=>"phenix.geometry.guide.polygon",
            Self::EqualAngles=>"phenix.geometry.guide.equiangular-polygon",
            Self::Regular=>"phenix.geometry.guide.regular-polygon",
        }
    }
}

#[derive(Clone,Serialize,Deserialize)]
struct Polygon { corners:Vec<Point> }

fn pairs(n:usize)->impl Iterator<Item=(usize,usize)> {(0..n).map(move |i|(i,(i+1)%n))}
fn rotate(v:Vec2,angle:f64)->Vec2 {
    let (sin,cos)=angle.sin_cos();
    Vec2::new(cos*v.x-sin*v.y,sin*v.x+cos*v.y)
}

fn regular(a:Point,b:Point,n:usize)->Vec<Point>{
    let edge=b-a;
    let turn=-std::f64::consts::TAU/n as f64;
    let mut p=Vec::with_capacity(n);
    p.extend([a,b]);
    for i in 1..n-1{p.push(p[i]+rotate(edge,i as f64*turn));}
    p
}

fn similarity(p:&mut [Point],i:usize,j:usize,a:Point,b:Point)->Result<()> {
    let old=p[i];
    let u=p[j]-old;
    let v=b-a;
    let length2=u.hypot2();
    if length2<=0.||!length2.is_finite()||v.hypot2()<=0.{return Err("Polygon needs two distinct defining corners".into());}
    let cos=u.dot(v)/length2;
    let sin=u.cross(v)/length2;
    for q in p.iter_mut(){
        let d=*q-old;
        *q=a+Vec2::new(d.x*cos-d.y*sin,d.x*sin+d.y*cos);
    }
    p[i]=a;p[j]=b;
    Ok(())
}

fn edges_touch(a:Point,b:Point,c:Point,d:Point,t:f64,s:f64)->bool{
    let side=|a:Point,b:Point,c:Point|{
        let k=(b-a).cross(c-a);
        if k.abs()<=s{0}else if k>0.{1}else{-1}
    };
    let on=|a:Point,b:Point,p:Point|p.x>=a.x.min(b.x)-t&&p.x<=a.x.max(b.x)+t
        &&p.y>=a.y.min(b.y)-t&&p.y<=a.y.max(b.y)+t;
    let (ac,ad,ca,cb)=(side(a,b,c),side(a,b,d),side(c,d,a),side(c,d,b));
    ac*ad<0&&ca*cb<0||ac==0&&on(a,b,c)||ad==0&&on(a,b,d)||ca==0&&on(c,d,a)||cb==0&&on(c,d,b)
}

impl Polygon {
    fn validate(self,rule:Rule)->Result<Self>{
        let p=&self.corners;
        let n=p.len();
        if !(rule.minimum()..=MAX_SIDES).contains(&n)||p.iter().any(|q|!q.x.is_finite()||!q.y.is_finite()){
            return Err("Invalid polygon side count or corner".into());
        }
        let m=pairs(n).map(|(i,j)|(p[i]-p[j]).hypot()).fold(0.,f64::max);
        let t=m*1e-10;
        let s=t*m;
        if !s.is_finite()||m==0.||pairs(n).any(|(i,j)|(p[i]-p[j]).hypot()<=t){
            return Err("Polygon needs distinct corners and finite sides".into());
        }
        match rule{
            Rule::Free=>{
                let area:f64 = pairs(n).map(|(i,j)|(p[i]-p[0]).cross(p[j]-p[0])).sum();
                if !area.is_finite()||area.abs()<=s||pairs(n).any(|(i,j)|
                    pairs(n).filter(|&(k,l)|k>i&&k!=j&&l!=i).any(|(k,l)|edges_touch(p[i],p[j],p[k],p[l],t,s))){
                    return Err("Polygon sides must enclose an area without crossing".into());
                }
            },
            Rule::EqualAngles if !polygon_equal::valid(p)=>return Err("Sides must retain equal angles".into()),
            Rule::Regular=>{
                let edge=p[1]-p[0];
                let sign=edge.cross(p[2]-p[1]).signum();
                if sign==0.||pairs(n).any(|(i,j)|((p[j]-p[i])-rotate(edge,sign*i as f64*std::f64::consts::TAU/n as f64)).hypot()>m*1e-8){
                    return Err("Regular polygon needs equal sides and equal angles".into());
                }
            },
            _=>{},
        }
        Ok(self)
    }
}
struct Provider(Rule);
impl Provider {
    fn decode(&self,s:u32,v:&Value)->Result<Polygon>{
        if s!=1{return Err("Unsupported polygon schema".into());}
        serde_json::from_value::<Polygon>(v.clone())?.validate(self.0)
    }
    fn sides(&self,v:&Value)->usize{
        // Number controls can serialize an integral choice as 6.0 or 6.
        v["polygon_sides"].as_f64().filter(|n|n.is_finite()&&n.fract()==0.)
            .unwrap_or(DEFAULT_SIDES.max(self.0.minimum()) as f64)
            .clamp(self.0.minimum() as f64,MAX_SIDES as f64) as usize
    }
}
fn outline(p:&[Point],closed:bool,width:f64,opacity:f64)->Primitive{
    let mut commands=vec![PathCommand::Move(p[0])];
    commands.extend(p[1..].iter().copied().map(PathCommand::Line));
    if closed {commands.push(PathCommand::Close);}
    Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width,opacity})}
}
impl ObjectType for Provider {
    fn id(&self)->&'static str{self.0.object()}
    fn validate(&self,s:u32,v:&Value)->Result<()>{self.decode(s,v).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        out.push(outline(&self.decode(s,v)?.corners,true,1.,1.));Ok(())
    }
}
impl GeometryProvider for Provider {
    fn anchor_names(&self)->&[&str]{&CORNERS}
    fn curve_names(&self)->&[&str]{&EDGES}
    fn anchors(&self,s:u32,v:&Value)->Result<Vec<Point>>{Ok(self.decode(s,v)?.corners)}
    fn curves(&self,s:u32,v:&Value)->Result<Vec<Box<dyn Curve>>>{
        let p=self.anchors(s,v)?;
        Ok(pairs(p.len()).map(|(i,j)|Box::new(AffineCurve{
            origin:p[i],direction_point:p[j],domain:CurveDomain::UNIT,
        })as Box<dyn Curve>).collect())
    }
    fn snap_bounds(&self,s:u32,v:&Value)->Result<Option<[f64;4]>>{
        let p=self.anchors(s,v)?;
        let a=p[0];
        Ok(Some(p.iter().fold([a.x,a.y,a.x,a.y],|[x0,y0,x1,y1],p|
            [x0.min(p.x),y0.min(p.y),x1.max(p.x),y1.max(p.y)])))
    }
    fn boundary_parts(&self,s:u32,v:&Value)->Result<Option<BoundaryParts>>{
        let p=self.anchors(s,v)?;
        let edges=pairs(p.len()).collect();
        Ok(Some(BoundaryParts{point_type:GUIDE_POINT,segment_type:"phenix.geometry.guide.line",
            painted_segment_type:"phenix.geometry.line",vertices:CORNERS.into_iter().zip(p).collect(),edges}))
    }
}
fn corner(key:&str,n:usize)->Result<usize>{
    CORNERS[..n].iter().position(|k|*k==key).ok_or_else(||"Unknown polygon corner".into())
}
impl PayloadEditing for Provider {
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        Ok(CORNERS.into_iter().zip(self.anchors(s,v)?).map(|(key,p)|CanvasControl::handle(key,p)).collect())
    }
    fn edit(&self,s:u32,v:&Value,key:&str,at:Point)->Result<Value>{
        let mut p=self.decode(s,v)?;
        let n=p.corners.len();
        let i=corner(key,n)?;
        match self.0{
            Rule::Free=>p.corners[i]=at,
            Rule::Regular=>{
                let j=(i+n/2)%n;
                let fixed=p.corners[j];
                similarity(&mut p.corners,j,i,fixed,at)?;
            },
            Rule::EqualAngles=>{
                p.corners=polygon_equal::edit_vertex(&p.corners,i,at).ok_or("That corner would collapse a side")?;
            },
        }
        Ok(serde_json::to_value(p.validate(self.0)?)?)
    }
    fn apply_geometry_points(&self,s:u32,v:&Value,points:&BTreeMap<String,Point>)->Result<Option<Value>>{
        let mut p=self.decode(s,v)?;
        let n=p.corners.len();
        if self.0==Rule::Free{
            for (key,&at) in points{p.corners[corner(key,n)?]=at;}
        }else{
            if points.keys().any(|key|key!="v1"&&key!="v2"){return Err("Constrained polygon bindings belong to its first side".into());}
            let a=points.get("v1").copied().unwrap_or(p.corners[0]);
            let b=points.get("v2").copied().unwrap_or(p.corners[1]);
            similarity(&mut p.corners,0,1,a,b)?;
        }
        Ok(Some(serde_json::to_value(p.validate(self.0)?)?))
    }
}
impl Construction for Provider {
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{self.0.tool()}
    fn label(&self)->&'static str{self.0.label()}
    fn icon(&self)->Option<&'static str>{Some(ICON)}
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn construction_parameters(&self)->Vec<Parameter>{
        let minimum=self.0.minimum();
        vec![Parameter::number("polygon_sides","Sides",DEFAULT_SIDES.max(minimum) as f64,minimum as f64,MAX_SIDES as f64,&[])
            .integer().quick(SIDES_ICON)]
    }
    fn capture_flow(&self,v:&Value)->CaptureFlow{
        let n=self.sides(v);
        match self.0{
            Rule::Free=>CaptureFlow::new(&FREE_CAPTURES[..n]).bind(&BINDINGS[..n]).defining_points(GUIDE_POINT),
            Rule::Regular=>CaptureFlow::new(&[Capture::Endpoints]).bind(&BINDINGS[..2]),
            Rule::EqualAngles=>CaptureFlow::new(&[Capture::Endpoints,Capture::Point]).bind(&BINDINGS[..2]),
        }.crossing_point(GUIDE_POINT)
    }
    fn capture_hint(&self,step:usize,_:&Value)->Option<&'static str>{
        Some(match (self.0,step){
            (Rule::Free,_)=>"Tap the next corner",
            (Rule::EqualAngles,1)=>"Tap to position the far side · angles stay equal",
            _=>"Drag the first side",
        })
    }
    fn capture_guides(&self,p:&[Point],v:&Value,view:canvas_core::Viewport)->Option<Vec<Primitive>>{
        if p.len()==2&&self.0==Rule::EqualAngles{
            return Some(vec![outline(&regular(p[0],p[1],self.sides(v)),true,1./view.scale,0.38)]);
        }
        (self.0==Rule::Free&&p.len()>1&&p.len()<self.sides(v)).then(||vec![outline(p,false,1.3/view.scale,0.8)])
    }
    fn scenario_points(&self,v:&Value)->Option<Vec<Point>>{
        let n=self.sides(v);
        let a=Point::new(47.,142.);
        let b=Point::new(60.,142.);
        Some(match self.0{
            Rule::Free=>regular(a,b,n),
            Rule::Regular=>vec![a,b],
            Rule::EqualAngles=>{
                let p=regular(a,b,n);
                let i=n/2;
                let from=p[i];
                let edge=p[(i+1)%n]-from;
                vec![a,b,from+edge*0.5+rotate(edge, std::f64::consts::FRAC_PI_2)*0.15]
            },
        })
    }
    fn scenario_position_only(&self)->bool{true}
    fn build(&self,p:&[Point],v:&Value)->Result<ObjectDraft>{
        let n=self.sides(v);
        let corners=match self.0{
            Rule::Free if p.len()==n=>p.to_vec(),
            Rule::Regular if p.len()==2=>regular(p[0],p[1],n),
            Rule::EqualAngles if p.len()==3=>polygon_equal::edit_edge(&regular(p[0],p[1],n),n/2,p[2])
                .ok_or("Move the far side closer to the preview so no side disappears")?,
            _=>return Err("Incomplete polygon".into()),
        };
        Ok(ObjectDraft::local(serde_json::to_value(Polygon{corners}.validate(self.0)?)?))
    }
}

pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    for rule in [Rule::Free,Rule::Regular,Rule::EqualAngles] {
        canvas_core::register_reference(r,||Provider(rule),rule.object(),rule.tool(),rule.label())?;
    }
    Ok(())
}
