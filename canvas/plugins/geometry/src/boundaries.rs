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
            icon:vec![PathCommand::Move(at(-0.8,0.)),PathCommand::Line(at(0.8,0.)),PathCommand::Move(at(-0.4,-0.4)),PathCommand::Line(at(-0.8,0.)),PathCommand::Line(at(-0.4,0.4)),PathCommand::Move(at(0.4,-0.4)),PathCommand::Line(at(0.8,0.)),PathCommand::Line(at(0.4,0.4))],gesture:ControlGesture::DragAlong{axis:Point::new(x,y)},shape:Default::default(),selected:false}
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
    // Keep the original defining corner slots when adjusting a reversed
    // diagonal; the draft can carry independent snap anchors for each.
    let (x0,x1)=if p[0].x<=p[1].x{(l,r)}else{(r,l)};
    let (y0,y1)=if p[0].y<=p[1].y{(t,b)}else{(b,t)};
    Ok(vec![Point::new(x0,y0),Point::new(x1,y1)])
}

/// Project a diagonal onto the closest square diagonal, retaining its
/// first corner. Derived bounds are ordered but the capture is not changed.
pub fn square(p:&[Point])->Option<[Point;2]>{
    if p.len()!=2{return None;}
    let d=p[1]-p[0];let side=d.x.abs()/2.+d.y.abs()/2.;
    if !side.is_finite()||side<=0.{return None;}
    let sign=|x:f64|if x<0.{-1.}else{1.};
    let q=Point::new(p[0].x+sign(d.x)*side,p[0].y+sign(d.y)*side);
    if !q.x.is_finite()||!q.y.is_finite(){return None;}
    Some([Point::new(p[0].x.min(q.x),p[0].y.min(q.y)),Point::new(p[0].x.max(q.x),p[0].y.max(q.y))])
}
/// Preserve square aspect: keep the opposite side fixed, resize the
/// perpendicular dimension about its center, or keep the opposite corner
/// fixed when a corner is dragged. No independent mutable circle bounds.
pub fn edit_square(p:&[Point],key:&str,d:Point)->Result<Vec<Point>>{
    let [a,z]=square(p).ok_or("invalid square bounds")?;
    let cx=a.x/2.+z.x/2.;let cy=a.y/2.+z.y/2.;
    let side=z.x-a.x;let min=side*1e-6;
    let (left,top,size)=match key{
        "left"=>{let s=(side-d.x).max(min);(z.x-s,cy-s/2.,s)},
        "right"=>{let s=(side+d.x).max(min);(a.x,cy-s/2.,s)},
        "top"=>{let s=(side-d.y).max(min);(cx-s/2.,z.y-s,s)},
        "bottom"=>{let s=(side+d.y).max(min);(cx-s/2.,a.y,s)},
        "top_left"=>{let s=(side-d.x/2.-d.y/2.).max(min);(z.x-s,z.y-s,s)},
        "top_right"=>{let s=(side+d.x/2.-d.y/2.).max(min);(a.x,z.y-s,s)},
        "bottom_left"=>{let s=(side-d.x/2.+d.y/2.).max(min);(z.x-s,a.y,s)},
        "bottom_right"=>{let s=(side+d.x/2.+d.y/2.).max(min);(a.x,a.y,s)},
        _=>return Err("unknown square boundary".into())
    };
    let next=vec![Point::new(left,top),Point::new(left+size,top+size)];
    square(&next).ok_or("invalid edited square")?;
    Ok(next)
}
pub fn square_controls(p:&[Point],v:Viewport)->Vec<CanvasControl>{
    let Some(p)=square(p)else{return vec![];};
    let mut result=controls(&p,v);
    for control in &mut result{
        let axis=match control.key.as_str(){
            "top_left"|"bottom_right"=>Point::new(1.,1.),
            "top_right"|"bottom_left"=>Point::new(1.,-1.),
            _=>continue
        };
        control.gesture=ControlGesture::DragAlong{axis};
    }
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn editing_one_boundary_keeps_the_untouched_capture_slot()->Result<()>{
        let p=[Point::new(700.,620.),Point::new(370.,240.)];
        assert_eq!(edit(&p,"bottom",Point::new(0.,35.))?,
            vec![Point::new(700.,655.),p[1]]);
        for [a,b] in [[Point::new(370.,620.),Point::new(700.,240.)],
                      [Point::new(700.,240.),Point::new(370.,620.)]]{
            let next=edit(&[a,b],"top",Point::new(0.,-30.))?;
            assert_eq!(next[0].x,a.x);
            assert_eq!(next[1].x,b.x);
            assert_eq!(next[0].y,if a.y<b.y{a.y-30.}else{a.y});
            assert_eq!(next[1].y,if b.y<a.y{b.y-30.}else{b.y});
        }
        Ok(())
    }
}
