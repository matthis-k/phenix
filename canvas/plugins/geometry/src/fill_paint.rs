use canvas_core::*;
use kurbo::{BezPath, Shape};
use serde_json::{json, Value};

const FIRST: [u8; 3] = [36,107,93];
const SECOND: [u8; 3] = [157,221,243];

pub(crate) fn parameters() -> Vec<Parameter> {
    const MODE:&str="M 4 5 H 20 V 19 H 4 Z M 8 15 L 15 8 M 12 16 L 17 11";
    const COLOR:&str="M 4 12 A 8 8 0 1 1 20 12 A 8 8 0 1 1 4 12 Z";
    vec![
        Parameter::choice("fill_mode","Fill mode",json!("solid"),vec![
            ("Solid",json!("solid")),("Linear",json!("linear")),("Radial",json!("radial")),
            ("Band",json!("band")),("Color Pins",json!("pins")),
        ]).quick(MODE),
        Parameter::color("color","Primary / pin color",FIRST),
        Parameter::number("opacity","Primary / pin opacity",1.,0.,1.,&[0.,0.25,0.5,0.75,1.]).percent(),
        Parameter::color("color_end","Secondary color",SECOND).quick(COLOR),
        Parameter::number("opacity_end","Secondary opacity",1.,0.,1.,&[0.,0.25,0.5,0.75,1.]).percent(),
    ]
}

fn p(x: f64, y: f64) -> Point { Point::new(x,y) }
pub(crate) fn mode(paint: Option<&PathPaint>) -> &'static str {
    match paint {
        None|Some(PathPaint::Solid{..})=>"solid",
        Some(PathPaint::Linear{..})=>"linear",
        Some(PathPaint::Radial{..})=>"radial",
        Some(PathPaint::Band{..})=>"band",
        Some(PathPaint::Pins{..})=>"pins",
    }
}

fn read_rgba(settings: &Value, color: &str, opacity: &str, fallback: [u8; 3]) -> [u8; 4] {
    let [r,g,b] = serde_json::from_value(settings[color].clone()).unwrap_or(fallback);
    [r,g,b,(settings[opacity].as_f64().unwrap_or(1.)*255.).round() as u8]
}
pub(crate) fn new_paint(settings: &Value) -> Option<PathPaint> {
    let rgba = read_rgba(settings,"color","opacity",FIRST);
    let secondary = read_rgba(settings,"color_end","opacity_end",SECOND);
    let stops = || vec![PaintStop{at:0.,rgba},PaintStop{at:1.,rgba:secondary}];
    match settings["fill_mode"].as_str() {
        Some("linear")=>Some(PathPaint::Linear{a:p(0.1,0.5),b:p(0.9,0.5),stops:stops()}),
        Some("radial")=>Some(PathPaint::Radial{a:p(0.4,0.4),b:p(0.85,0.4),stops:stops()}),
        Some("band")=>Some(PathPaint::Band{a:p(0.15,0.5),b:p(0.85,0.5),width:0.14,
            stops:vec![PaintStop{at:0.,rgba:secondary},PaintStop{at:1.,rgba}]}),
        Some("pins")=>Some(PathPaint::Pins{pins:vec![ColorPin{point:p(0.25,0.5),rgba},
            ColorPin{point:p(0.75,0.5),rgba:secondary}]}),
        _ if rgba[3]!=255=>Some(PathPaint::Solid{rgba}),
        _=>None,
    }
}

pub(crate) fn settings_values(settings: &Value, paint: Option<&PathPaint>, fallback: [u8;3], active: usize) -> Value {
    let mut values=settings.as_object().cloned().unwrap_or_default();
    let mut primary=[fallback[0],fallback[1],fallback[2],255];
    let mut secondary=read_rgba(settings,"color_end","opacity_end",SECOND);
    match paint {
        Some(PathPaint::Solid{rgba})=>primary=*rgba,
        Some(PathPaint::Linear{stops,..}|PathPaint::Radial{stops,..})=>{
            primary=stops[0].rgba;secondary=stops.last().unwrap().rgba;
        }
        Some(PathPaint::Band{stops,..})=>{
            primary=stops.last().unwrap().rgba;secondary=stops[0].rgba;
        }
        Some(PathPaint::Pins{pins})=>{
            primary=pins[active.min(pins.len()-1)].rgba;
        }
        None=>{}
    }
    values.insert("fill_mode".into(),json!(mode(paint)));
    for (rgba,c,a) in [(primary,"color","opacity"),(secondary,"color_end","opacity_end")] {
        values.insert(c.into(),json!([rgba[0],rgba[1],rgba[2]]));
        values.insert(a.into(),json!(f64::from(rgba[3])/255.));
    }
    Value::Object(values)
}

pub(crate) fn edit_colors(mut paint: Option<PathPaint>, old_color: [u8;3], active: usize, patch: &Value, resolved: &Value) -> (Option<PathPaint>,[u8;3]) {
    if patch.get("fill_mode").is_some() && resolved["fill_mode"].as_str()!=Some(mode(paint.as_ref())) {
        let c=read_rgba(resolved,"color","opacity",old_color);
        return (new_paint(resolved),[c[0],c[1],c[2]]);
    }
    let primary=read_rgba(resolved,"color","opacity",old_color);
    let secondary=read_rgba(resolved,"color_end","opacity_end",SECOND);
    let edit_primary=patch.get("color").is_some()||patch.get("opacity").is_some();
    let edit_secondary=patch.get("color_end").is_some()||patch.get("opacity_end").is_some();
    let mut color=old_color;
    match &mut paint {
        None|Some(PathPaint::Solid{..}) if edit_primary=>{
            paint=(primary[3]!=255).then_some(PathPaint::Solid{rgba:primary});
            color=[primary[0],primary[1],primary[2]];
        }
        Some(PathPaint::Linear{stops,..}|PathPaint::Radial{stops,..})=>{
            if edit_primary {stops[0].rgba=primary;}
            if edit_secondary {stops.last_mut().unwrap().rgba=secondary;}
        }
        Some(PathPaint::Band{stops,..})=>{
            if edit_primary {stops.last_mut().unwrap().rgba=primary;}
            if edit_secondary {stops[0].rgba=secondary;}
        }
        Some(PathPaint::Pins{pins}) if edit_primary=>{
            let active=active.min(pins.len()-1);pins[active].rgba=primary;
        }
        _=>{}
    }
    (paint,color)
}

#[derive(Clone, Copy)]
pub(crate) struct Bounds { origin: Point, w:f64, h:f64 }
impl Bounds {
    pub(crate) fn of(paths: &[Vec<PathCommand>]) -> Option<Self> {
        let rect=geometry(paths).bounding_box();
        let w=rect.width();let h=rect.height();
        (w.is_finite()&&h.is_finite()&&w>1e-9&&h>1e-9).then_some(Self{origin:rect.origin(),w,h})
    }
    pub(crate) fn normalize(self,q:Point)->Point {p((q.x-self.origin.x)/self.w,(q.y-self.origin.y)/self.h)}
    fn local(self,q:Point)->Point {p(self.origin.x+q.x*self.w,self.origin.y+q.y*self.h)}
    fn unit(self)->f64 {self.w.min(self.h)}
    pub(crate) fn denormalize(self, mut paint:PathPaint)->PathPaint {
        match &mut paint {
            PathPaint::Linear{a,b,..}|PathPaint::Radial{a,b,..}|PathPaint::Band{a,b,..}=>{*a=self.local(*a);*b=self.local(*b);}
            PathPaint::Pins{pins}=>for pin in pins{pin.point=self.local(pin.point);},
            PathPaint::Solid{..}=>{}
        }
        if let PathPaint::Band{width,..}=&mut paint{*width*=self.unit();}
        paint
    }
}
fn geometry(paths:&[Vec<PathCommand>])->BezPath {
    let mut result=BezPath::new();
    for cmd in paths.iter().flatten(){
        match *cmd {
            PathCommand::Move(p)=>result.move_to(p),
            PathCommand::Line(p)=>result.line_to(p),
            PathCommand::Cubic(a,b,c)=>result.curve_to(a,b,c),
            PathCommand::Close=>result.close_path(),
        }
    }
    result
}

pub(crate) fn place_defaults(paint:&mut Option<PathPaint>,paths:&[Vec<PathCommand>]){
    let Some(PathPaint::Pins{pins})=paint else{return;};
    let Some(bounds)=Bounds::of(paths) else{return;};
    let path=geometry(paths);
    let primary=pins[0].rgba;
    let secondary=pins.last().unwrap().rgba;
    let vertices:Vec<_>=paths.iter().flatten().filter_map(|cmd|match *cmd{
        PathCommand::Move(q)|PathCommand::Line(q)|PathCommand::Cubic(_,_,q)=>Some(q),
        PathCommand::Close=>None,
    }).collect();
    let mut chosen:Vec<Point>=Vec::new();
    for (desired,rgba) in [(p(0.25,0.5),primary),(p(0.75,0.5),secondary)]{
        let target=bounds.local(desired);
        let point=if path.contains(target){target}else{
            (1..16).flat_map(|x|(1..16).map(move|y|bounds.local(p(f64::from(x)/16.,f64::from(y)/16.))))
                .filter(|q|path.contains(*q)&&chosen.iter().all(|other|other.distance(*q)>bounds.unit()*0.10))
                .min_by(|a,b|a.distance(target).total_cmp(&b.distance(target)))
                .or_else(||vertices.iter().copied().min_by(|a,b|a.distance(target).total_cmp(&b.distance(target))))
                .unwrap_or(target)
        };
        chosen.push(point);
        pins[chosen.len()-1]=ColorPin{point:bounds.normalize(point),rgba};
    }
}

pub(crate) fn snap_pin(paths:&[Vec<PathCommand>],t:Transform,world:Point,tol:f64)->Option<Point>{
    paths.iter().flatten().filter_map(|cmd|match *cmd{
        PathCommand::Move(q)|PathCommand::Line(q)|PathCommand::Cubic(_,_,q)=>Some(q),
        PathCommand::Close=>None,
    }).filter(|q|t.apply(*q).distance(world)<=tol)
        .min_by(|a,b|t.apply(*a).distance(world).total_cmp(&t.apply(*b).distance(world)))
}

pub(crate) fn valid(paint:&PathPaint)->bool {
    let bounded=|q:&Point| q.x.abs()<=32.&&q.y.abs()<=32.;
    paint.valid() && match paint {
        PathPaint::Linear{a,b,..}|PathPaint::Radial{a,b,..}=>bounded(a)&&bounded(b),
        PathPaint::Band{a,b,width,..}=>bounded(a)&&bounded(b)&&*width<=32.,
        PathPaint::Pins{pins}=>pins.iter().all(|pin|bounded(&pin.point)),
        PathPaint::Solid{..}=>true
    }
}

struct Handle { key:usize, local:Point, rgba:[u8;4] }
fn band_width_handle(a: Point, b: Point, width:f64) -> Point {
    let length = (b.x-a.x).hypot(b.y-a.y);
    p((a.x+b.x)*0.5-(b.y-a.y)*width/length,(a.y+b.y)*0.5+(b.x-a.x)*width/length)
}
fn handles(local: PathPaint) -> Vec<Handle> {
    match local {
        PathPaint::Linear{a,b,stops}|PathPaint::Radial{a,b,stops}=>vec![
            Handle{key:0,local:a,rgba:stops[0].rgba},
            Handle{key:1,local:b,rgba:stops.last().unwrap().rgba}],
        PathPaint::Band{a,b,width,stops}=>vec![
            Handle{key:0,local:a,rgba:stops[0].rgba},Handle{key:1,local:b,rgba:stops[0].rgba},
            Handle{key:2,local:band_width_handle(a,b,width),rgba:stops.last().unwrap().rgba},
            Handle{key:3,local:band_width_handle(b,a,width),rgba:stops.last().unwrap().rgba}],
        PathPaint::Pins{pins}=>pins.into_iter().enumerate().map(|(key,pin)|Handle{key,local:pin.point,rgba:pin.rgba}).collect(),
        PathPaint::Solid{..}=>vec![],
    }
}
pub(crate) fn at(paint:&PathPaint,bounds:Bounds,transform:Transform,document:Point,tol:f64)->Option<usize>{
    handles(bounds.denormalize(paint.clone())).into_iter().filter_map(|h|{
        let q=transform.apply(h.local);let distance=(document.x-q.x).hypot(document.y-q.y);
        (distance<=tol).then_some((h.key,distance))
    }).min_by(|a,b|a.1.total_cmp(&b.1)).map(|(key,_)|key)
}
pub(crate) fn drag(paint:&PathPaint,bounds:Bounds,key:usize,local:Point)->Option<PathPaint>{
    let mut after=paint.clone();
    let q=bounds.normalize(local);
    match &mut after {
        PathPaint::Radial{a,b,..} if key==0=>{
            *b+=q-*a;*a=q;
        }
        PathPaint::Linear{a,b,..}|PathPaint::Radial{a,b,..}|PathPaint::Band{a,b,..} if key<2=>{
            if key==0{*a=q;}else{*b=q;}
        }
        PathPaint::Band{a,b,width,..} if key==2||key==3=>{
            let a=bounds.local(*a);let b=bounds.local(*b);
            let dx=b.x-a.x;let dy=b.y-a.y;
            *width=(((local.y-a.y)*dx-(local.x-a.x)*dy).abs()/dx.hypot(dy)/bounds.unit()).clamp(0.003,32.);
        }
        PathPaint::Pins{pins}=>pins.get_mut(key)?.point=q,
        _=>return None,
    }
    valid(&after).then_some(after)
}

fn ring(q:Point,r:f64)->Vec<PathCommand>{
    let k=r*0.5522847498307936;let x=q.x;let y=q.y;
    vec![PathCommand::Move(p(x+r,y)),PathCommand::Cubic(p(x+r,y+k),p(x+k,y+r),p(x,y+r)),
        PathCommand::Cubic(p(x-k,y+r),p(x-r,y+k),p(x-r,y)),
        PathCommand::Cubic(p(x-r,y-k),p(x-k,y-r),p(x,y-r)),
        PathCommand::Cubic(p(x+k,y-r),p(x+r,y-k),p(x+r,y)),PathCommand::Close]
}
pub(crate) fn overlay(paint:&PathPaint,bounds:Bounds,t:Transform,view:Viewport,active:usize,out:&mut Vec<Primitive>){
    let h=handles(bounds.denormalize(paint.clone()));
    let line=|a:Point,b:Point,out:&mut Vec<Primitive>|{
        for (c,w) in [(Color(19,24,39),3.),(Color(247,249,255),1.)]{
            out.push(Primitive::Path{commands:vec![PathCommand::Move(t.apply(a)),PathCommand::Line(t.apply(b))],
                fill:None,stroke:Some(Stroke{color:c,width:w/view.scale,opacity:1.})});
        }
    };
    if matches!(paint,PathPaint::Linear{..}|PathPaint::Radial{..}|PathPaint::Band{..}){
        line(h[0].local,h[1].local,out);
        if h.len()==4{line(h[2].local,h[3].local,out);}
    }
    for handle in h{
        let selected=matches!(paint,PathPaint::Pins{..})&&handle.key==active;
        let q=t.apply(handle.local);let [r,g,b,_]=handle.rgba;
        out.push(Primitive::Path{commands:ring(q,if selected{7.5/view.scale}else{6./view.scale}),fill:Some(Color(r,g,b)),
            stroke:Some(Stroke{color:if selected{Color(136,194,255)}else{Color(247,249,255)},width:2./view.scale,opacity:1.})});
    }
}
pub(crate) fn handle_point(paint:&PathPaint,bounds:Bounds,key:usize)->Option<Point>{
    handles(bounds.denormalize(paint.clone())).into_iter().find(|h|h.key==key).map(|h|h.local)
}
