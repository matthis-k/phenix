//! One axis-aligned construction method reused by rectangular and rounded shapes.
use canvas_core::{CanvasControl,ControlGesture,ControlTarget,Point,PathCommand,Viewport,Result};
pub fn enabled(s:&serde_json::Value)->bool{s["free_orientation"].as_bool()!=Some(true)&&s["boundaries"].as_bool().unwrap_or(true)}
pub fn bounds(p:&[Point])->Option<[f64;4]>{(p.len()==2).then(||extents(p))}
fn extents(p:&[Point])->[f64;4]{[p[0].x.min(p[1].x),p[0].y.min(p[1].y),p[0].x.max(p[1].x),p[0].y.max(p[1].y)]}
pub fn controls(p:&[Point],v:Viewport)->Vec<CanvasControl>{
    if p.len()!=2{return vec![];}let [l,t,r,b]=extents(p);let pad=30./v.scale;
    let control=|key:&str,a:Point,b:Point,vertical:bool|{
        let (x,y)=if vertical{(1.,0.)}else{(0.,1.)};
        let at=|a:f64,c:f64|Point::new(x*a+y*c,y*a+x*c);
        CanvasControl{key:key.into(),position:a,target:ControlTarget::Segment{end:b},radius:9.,
            icon:vec![PathCommand::Move(at(-0.8,0.)),PathCommand::Line(at(0.8,0.)),PathCommand::Move(at(-0.4,-0.4)),PathCommand::Line(at(-0.8,0.)),PathCommand::Line(at(-0.4,0.4)),PathCommand::Move(at(0.4,-0.4)),PathCommand::Line(at(0.8,0.)),PathCommand::Line(at(0.4,0.4))],gesture:ControlGesture::DragAlong{axis:Point::new(x,y)},selected:false}
    };
    let mut controls=vec![control("left",Point::new(l,t-pad),Point::new(l,b+pad),true),control("right",Point::new(r,t-pad),Point::new(r,b+pad),true),
         control("top",Point::new(l-pad,t),Point::new(r+pad,t),false),control("bottom",Point::new(l-pad,b),Point::new(r+pad,b),false)];
    for (key,x,y) in [("top_left",l,t),("top_right",r,t),("bottom_left",l,b),("bottom_right",r,b)]{
        controls.push(CanvasControl::handle(key,Point::new(x,y)));
    }
    controls
}
pub fn edit(p:&[Point],key:&str,d:Point)->Result<Vec<Point>>{
    if p.len()!=2{return Err("incomplete boundary draft".into());}let [mut l,mut t,mut r,mut b]=extents(p);let min=0.01;
    match key{"left"=>l=(l+d.x).min(r-min),"right"=>r=(r+d.x).max(l+min),"top"=>t=(t+d.y).min(b-min),"bottom"=>b=(b+d.y).max(t+min),
        "top_left"=>{l=(l+d.x).min(r-min);t=(t+d.y).min(b-min);},
        "top_right"=>{r=(r+d.x).max(l+min);t=(t+d.y).min(b-min);},
        "bottom_left"=>{l=(l+d.x).min(r-min);b=(b+d.y).max(t+min);},
        "bottom_right"=>{r=(r+d.x).max(l+min);b=(b+d.y).max(t+min);},
        _=>return Err("unknown boundary".into())}
    Ok(vec![Point::new(l,t),Point::new(r,b)])
}
