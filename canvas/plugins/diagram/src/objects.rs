use crate::{labels, mermaid::Shape, EDGE, NODE};
use canvas_core::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(crate) const SIDES: [Port; 4] = [Port::Top, Port::Right, Port::Bottom, Port::Left];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Port {
    Top,
    Right,
    Bottom,
    Left,
}

impl Port {
    pub fn name(self) -> &'static str {
        match self { Self::Top => "top", Self::Right => "right", Self::Bottom => "bottom", Self::Left => "left" }
    }
    pub fn vector(self) -> Point {
        match self { Self::Top => Point::new(0., -1.), Self::Right => Point::new(1., 0.),
            Self::Bottom => Point::new(0., 1.), Self::Left => Point::new(-1., 0.) }
    }
    pub fn anchor(self, id: u64, direction: bool) -> GeometryAnchor {
        GeometryAnchor {
            object_id: id,
            feature: FeatureCoordinate { feature: self.name().into(), coordinate: if direction { json!("outward") } else { Value::Null } },
            weak: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Paint {
    pub rgb: [u8; 3],
    pub slot: String,
}
impl Paint {
    pub fn color(&self) -> Color { let [r, g, b] = self.rgb; Color(r,g,b) }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Form { Box, Rounded, Diamond, Class, State, Start, End }
impl From<Shape> for Form {
    fn from(shape: Shape) -> Self {
        match shape { Shape::Box => Self::Box, Shape::Rounded => Self::Rounded, Shape::Diamond => Self::Diamond }
    }
}
impl Form {
    pub fn flow_shape(self)->Option<Shape>{
        Some(match self{Self::Box=>Shape::Box,Self::Rounded=>Shape::Rounded,Self::Diamond=>Shape::Diamond,_=>return None})
    }
    pub fn is_marker(self)->bool{matches!(self,Self::Start|Self::End)}
    pub fn family(self)->Family{
        match self{Self::Class=>Family::Class,Self::State|Self::Start|Self::End=>Family::State,_=>Family::Flow}
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum Family { #[default] Flow, Class, State }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum LinkStyle {
    #[default] Arrow, Solid, Inheritance, Realization, Composition, Aggregation, Dependency,
}
impl LinkStyle {
    pub fn is_arrow(v:&Self)->bool{*v==Self::Arrow}
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Link {
    #[serde(default,skip_serializing_if="LinkStyle::is_arrow")]
    pub style:LinkStyle,
    #[serde(default,skip_serializing_if="String::is_empty")]
    pub from_cardinality:String,
    #[serde(default,skip_serializing_if="String::is_empty")]
    pub to_cardinality:String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Node {
    pub width: f64,
    pub height: f64,
    pub form: Form,
    pub label: String,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub members:Vec<String>,
    #[serde(flatten)]
    pub paint: Paint,
}

pub(crate) fn check_label(label:&str) -> Result<()> {
    if label.chars().count()>256 || label.chars().any(char::is_control) { return Err("Labels must be one line, up to 256 characters".into()); }
    Ok(())
}

pub(crate) fn check_members(members:&[String])->Result<()> {
    if members.len()>64{return Err("A class supports up to 64 members".into());}
    for line in members{check_label(line)?;}
    Ok(())
}

pub(crate) fn node(schema:u32, value:&Value) -> Result<Node> {
    let n:Node = serde_json::from_value(value.clone())?;
    if schema!=1 || ![n.width,n.height].into_iter().all(|v|(12. ..=100_000.).contains(&v)) {
        return Err("Invalid diagram node size or schema".into());
    }
    check_label(&n.label)?;
    check_members(&n.members)?;
    if n.form.family()!=Family::Class&&!n.members.is_empty(){return Err("Only a class can contain UML members".into());}
    if !n.paint.slot.is_empty(){validate_named_color_key(&n.paint.slot)?;}
    Ok(n)
}

impl Node {
    pub fn contains(&self, p:Point) -> bool {
        let x=(p.x-self.width/2.).abs();
        let y=(p.y-self.height/2.).abs();
        let (w,h)=(self.width/2.,self.height/2.);
        if x>w||y>h{return false;}
        match self.form {
            Form::Box|Form::Class => true,
            Form::Start|Form::End => (x/w).hypot(y/h)<=1.,
            Form::Diamond => x/w+y/h<=1.,
            Form::Rounded|Form::State => {
                let r=self.corner();
                (x-w+r).max(0.).hypot((y-h+r).max(0.))<=r
            }
        }
    }
    fn corner(&self)->f64{12_f64.min(self.width/2.).min(self.height/2.)}
    pub fn port(&self, side:Port) -> Point {
        let d=side.vector();
        Point::new((1.+d.x)*self.width/2., (1.+d.y)*self.height/2.)
    }
    fn outline(&self) -> Vec<PathCommand> {
        use PathCommand::*;
        let (w,h)=(self.width,self.height);
        let p=Point::new;
        match self.form {
            Form::Box|Form::Class => vec![Move(p(0.,0.)),Line(p(w,0.)),Line(p(w,h)),Line(p(0.,h)),Close],
            Form::Start|Form::End => ellipse(w/2.,h/2.,w/2.,h/2.),
            Form::Diamond => vec![Move(p(w/2.,0.)),Line(p(w,h/2.)),Line(p(w/2.,h)),Line(p(0.,h/2.)),Close],
            Form::Rounded|Form::State => {
                let r=self.corner();
                let t=r*(1.-0.55228474983);
                vec![Move(p(r,0.)),Line(p(w-r,0.)),Cubic(p(w-t,0.),p(w,t),p(w,r)),
                    Line(p(w,h-r)),Cubic(p(w,h-t),p(w-t,h),p(w-r,h)),Line(p(r,h)),
                    Cubic(p(t,h),p(0.,h-t),p(0.,h-r)),Line(p(0.,r)),Cubic(p(0.,t),p(t,0.),p(r,0.)),Close]
            }
        }
    }
    pub fn natural_content(&self)->[f64;2]{
        let width=(labels::width(&self.label,15.)+28.).max(40.);
        if self.form.family()==Family::Class {
            let width=self.members.iter().map(|line|labels::width(line,13.)+28.).fold(width,f64::max);
            let mixed=self.members.iter().any(|m|m.contains('('))&&self.members.iter().any(|m|!m.contains('('));
            [width,36.+19.*self.members.len() as f64+if mixed{18.}else{0.}]
        }else{[width, if self.label.is_empty(){22.}else{36.}]}
    }

    pub fn render(&self) -> Vec<Primitive> {
        let color=self.paint.color();
        let stroke=|width|Some(Stroke{color,width,opacity:1.});
        let mut paths=vec![Primitive::Path {commands:self.outline(), fill:matches!(self.form,Form::Start).then_some(color), stroke:stroke(2.)}];
        if matches!(self.form,Form::End){
            paths.push(Primitive::Path{commands:ellipse(self.width/2.,self.height/2.,self.width*0.28,self.height*0.28),fill:Some(color),stroke:None});
        }
        if self.form.is_marker(){return paths;}
        let caption_width=if matches!(self.form,Form::Diamond){0.69*self.width}else{self.width-12.}.max(1.);
        let y=if matches!(self.form,Form::Diamond) {self.height/2.} else {19_f64.min(self.height/2.)};
        paths.extend(labels::draw(&self.label,Point::new(self.width/2.,y),15.,caption_width,color));
        if matches!(self.form,Form::Class) {
            let mut cursor=32.;
            let mut prior_compartment=false;
            for is_method in [false,true]{
                let mut lines=self.members.iter().filter(|m|m.contains('(')==is_method).peekable();
                if lines.peek().is_none(){continue;}
                if prior_compartment{cursor+=5.;}
                if cursor>=self.height-4.{break;}
                paths.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(0.,cursor)),PathCommand::Line(Point::new(self.width,cursor))],fill:None,stroke:stroke(1.)});
                cursor+=13.;
                for line in lines{
                    if cursor>self.height-7.{break;}
                    let available=(self.width-20.).max(1.);
                    let width=labels::width(line,13.).min(available);
                    paths.extend(labels::draw(line,Point::new(10.+width/2.,cursor),13.,available,color));
                    cursor+=19.;
                }
                prior_compartment=true;
            }
        }
        paths
    }
}
fn ellipse(cx:f64,cy:f64,x:f64,y:f64)->Vec<PathCommand>{
    use PathCommand::*;
    let p=|u,v|Point::new(cx+x*u,cy+y*v);
    let k=0.55228474983;
    vec![Move(p(1.,0.)),Cubic(p(1.,k),p(k,1.),p(0.,1.)),Cubic(p(-k,1.),p(-1.,k),p(-1.,0.)),
         Cubic(p(-1.,-k),p(-k,-1.),p(0.,-1.)),Cubic(p(k,-1.),p(1.,-k),p(1.,0.)),Close]
}

pub(crate) struct NodeType;
impl ObjectType for NodeType {
    fn id(&self)->&'static str{NODE}
    fn validate(&self,s:u32,p:&Value)->Result<()>{node(s,p).map(|_|())}
    fn render(&self,s:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{out.extend(node(s,p)?.render());Ok(())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn container(&self)->Option<&dyn ContainerLayout>{Some(self)}
    fn controls(&self)->Option<&dyn ObjectControls>{Some(&crate::resize::CONTROLS)}
    fn named_color_binding<'a>(&self,_:u32,p:&'a Value)->Option<NamedColorBinding<'a>>{binding(p)}
    fn edit_named_color_binding(&self,_:u32,p:&Value,key:Option<&str>)->Result<Value>{set_binding(p,key)}
}
impl ContainerLayout for NodeType {
    fn slots(&self,s:u32,p:&Value)->Result<Vec<LayoutSlot>>{
        let n=node(s,p)?;
        Ok(vec![LayoutSlot{key:"ink".into(),rect:[0.,0.,n.width,n.height],padding:0.,horizontal:Alignment::Free,vertical:Alignment::Free}])
    }
    fn freeform_content(&self)->bool{true}
    fn accepts_contact(&self,s:u32,p:&Value,at:Point)->Result<bool>{{let n=node(s,p)?;Ok(!n.form.is_marker()&&n.contains(at))}}
}
impl GeometryProvider for NodeType {
    fn anchors(&self,s:u32,p:&Value)->Result<Vec<Point>>{
        let n=node(s,p)?;
        Ok(SIDES.map(|k|n.port(k)).into())
    }
    fn curves(&self,_:u32,_:&Value)->Result<Vec<Box<dyn Curve>>>{Ok(vec![])}
    fn anchor_names(&self)->&[&str]{&["top","right","bottom","left"]}
    fn evaluate_feature(&self,s:u32,p:&Value,f:&FeatureCoordinate)->Result<Option<Point>> {
        let Some(side)=SIDES.into_iter().find(|k|k.name()==f.feature) else {return Ok(None)};
        let origin=node(s,p)?.port(side);
        if f.coordinate.is_null(){Ok(Some(origin))}
        else if f.coordinate=="outward"{Ok(Some(add(origin,side.vector(),1.)))}
        else {Ok(None)}
    }
}

pub(crate) fn add(a:Point,b:Point,t:f64)->Point{Point::new(a.x+t*b.x,a.y+t*b.y)}
pub(crate) fn difference(a:Point,b:Point)->Point{Point::new(a.x-b.x,a.y-b.y)}
pub(crate) fn norm(a:Point)->Point{
    let l=a.x.hypot(a.y);
    if l<1e-8{Point::new(1.,0.)}else{Point::new(a.x/l,a.y/l)}
}
pub(crate) fn distance(a:Point,b:Point)->f64{(a.x-b.x).hypot(a.y-b.y)}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Edge {
    pub start:Point,
    pub end:Point,
    pub from_direction:Point,
    pub to_direction:Point,
    pub label:String,
    #[serde(flatten)]
    pub link:Link,
    #[serde(flatten)]
    pub paint:Paint,
}

pub(crate) fn edge(s:u32,p:&Value)->Result<Edge>{
    let e:Edge=serde_json::from_value(p.clone())?;
    if s!=1||[e.start,e.end,e.from_direction,e.to_direction].iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){
        return Err("Invalid diagram connector".into());
    }
    check_label(&e.label)?;
    check_label(&e.link.from_cardinality)?;
    check_label(&e.link.to_cardinality)?;
    if !e.paint.slot.is_empty(){validate_named_color_key(&e.paint.slot)?;}
    Ok(e)
}
pub(crate) fn curve_at([a,b,c,d]:[Point;4],t:f64)->Point{
    let u=1.-t;
    add(add(add(add(Point::new(0.,0.),a,u.powi(3)),b,3.*t*u*u),c,3.*t*t*u),d,t.powi(3))
}
impl Edge {
    pub fn curve(&self,width:f64)->[Point;4]{
        let unit=width/1.8;
        let direction=norm(difference(self.to_direction,self.end));
        let arm=(distance(self.start,self.end)*0.43).clamp(22.,110.);
        let retreat=match self.link.style{
            LinkStyle::Solid|LinkStyle::Dependency=>0.,
            LinkStyle::Arrow=>9.5,
            LinkStyle::Inheritance|LinkStyle::Realization=>13.,
            LinkStyle::Composition|LinkStyle::Aggregation=>17.,
        };
        [self.start,add(self.start,norm(difference(self.from_direction,self.start)),arm),
         add(self.end,direction,arm),add(self.end,direction,retreat*unit)]
    }
    pub fn render(&self,width:f64) -> Vec<Primitive> {
        use LinkStyle::*;
        let color=self.paint.color();
        let scale=width/1.8;
        let direction=norm(difference(self.to_direction,self.end));
        let across=Point::new(-direction.y,direction.x);
        let curve @ [start,c1,c2,last]=self.curve(width);
        let path=|commands,fill,stroke|Primitive::Path{commands,fill,stroke};
        let brush=||Some(Stroke{color,width,opacity:1.});
        let cmds=if matches!(self.link.style,Realization|Dependency){
            let mut commands=vec![PathCommand::Move(start)];
            let mut segment_distance=0.;
            let mut marking=true;
            let mut from=start;
            for i in 1..=64{
                let to=curve_at(curve,f64::from(i)/64.);
                let mut len=distance(from,to);
                while len>1e-8{
                    let amount=(6.*scale-segment_distance).min(len);
                    let next=add(from,difference(to,from),amount/len);
                    if marking{commands.push(PathCommand::Line(next));}
                    len-=amount;
                    from=next;
                    segment_distance+=amount;
                    if segment_distance>=6.*scale-1e-8 {
                        segment_distance=0.;
                        marking=!marking;
                        if marking{commands.push(PathCommand::Move(next));}
                    }
                }
            }
            commands
        }else{vec![PathCommand::Move(start),PathCommand::Cubic(c1,c2,last)]};
        let mut out=vec![path(cmds,None,brush())];
        let tip=|along:f64,side:f64|add(add(self.end,direction,along*scale),across,side*scale);
        let outline=|p:Point,q:Point|vec![PathCommand::Move(self.end),PathCommand::Line(p),PathCommand::Line(q),PathCommand::Close];
        match self.link.style{
            Arrow=>out.push(path(outline(tip(9.5,4.),tip(9.5,-4.)),Some(color),None)),
            Inheritance|Realization=>out.push(path(outline(tip(13.,6.),tip(13.,-6.)),None,brush())),
            Composition|Aggregation=>out.push(path(vec![PathCommand::Move(self.end),PathCommand::Line(tip(8.5,5.)),
                PathCommand::Line(tip(17.,0.)),PathCommand::Line(tip(8.5,-5.)),PathCommand::Close],
                (self.link.style==Composition).then_some(color),brush())),
            Dependency=>out.push(path(vec![PathCommand::Move(tip(9.,4.)),PathCommand::Line(self.end),PathCommand::Line(tip(9.,-4.))],None,brush())),
            Solid=>{}
        }
        let mid=curve_at(curve,0.5);
        let tangent=norm(difference(add(difference(c2,self.start),last,1.),c1));
        let mut above=Point::new(tangent.y,-tangent.x);
        if above.y>0. || (above.y==0.&&above.x<0.){above=add(Point::new(0.,0.),above,-1.);}
        let label_width=labels::width(&self.label,13.).min(170.);
        let clearance=7.+above.x.abs()*label_width/2.+above.y.abs()*7.;
        out.extend(labels::draw(&self.label,add(mid,above,clearance),13.,170.,color));
        for (text,end,outward) in [(&self.link.from_cardinality,start,norm(difference(c1,start))),(&self.link.to_cardinality,self.end,direction)]{
            out.extend(labels::draw(text,add(add(end,outward,26.),above,-12.),11.,56.,color));
        }
        out
    }
}

fn binding(p:&Value)->Option<NamedColorBinding<'_>>{
    let key=p["slot"].as_str().filter(|s|!s.is_empty())?;
    let fallback=serde_json::from_value(p["rgb"].clone()).ok()?;
    Some(NamedColorBinding{key,fallback})
}
fn set_binding(p:&Value,key:Option<&str>)->Result<Value>{
    if let Some(key)=key{validate_named_color_key(key)?;}
    let mut p=p.clone();
    p["slot"]=json!(key.unwrap_or(""));
    Ok(p)
}

pub(crate) struct EdgeType;
impl ObjectType for EdgeType {
    fn id(&self)->&'static str{EDGE}
    fn validate(&self,s:u32,p:&Value)->Result<()>{edge(s,p).map(|_|())}
    fn render(&self,s:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{out.extend(edge(s,p)?.render(1.8));Ok(())}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn named_color_binding<'a>(&self,_:u32,p:&'a Value)->Option<NamedColorBinding<'a>>{binding(p)}
    fn edit_named_color_binding(&self,_:u32,p:&Value,key:Option<&str>)->Result<Value>{set_binding(p,key)}
}
impl PayloadEditing for EdgeType {
    fn handles(&self,_:u32,_:&Value)->Result<Vec<CanvasControl>>{Ok(vec![])}
    fn edit(&self,_:u32,_:&Value,_:&str,_:Point)->Result<Value>{Err("Connectors follow their node ports".into())}
    fn apply_geometry_points(&self,s:u32,p:&Value,points:&BTreeMap<String,Point>)->Result<Option<Value>>{
        let mut e=edge(s,p)?;
        for (key,point) in points {
            match key.as_str() {
                "start"=>e.start=*point, "end"=>e.end=*point,
                "from_direction"=>e.from_direction=*point, "to_direction"=>e.to_direction=*point,
                _=>return Err("Unknown connector feature".into()),
            }
        }
        Ok(Some(serde_json::to_value(e)?))
    }
}
