use crate::model::{Kind, Node, Screen};
use canvas_core::{Color,PathCommand,Point,Primitive,Result,Stroke};
use crate::scheme::{Roles, Scheme};
const FONT_SIZE:f64=13.;
fn text_width(value:&str)->f64{canvas_text::plain_label(value).advance*FONT_SIZE}
fn text(out:&mut Vec<Primitive>, value:&str,x:f64,y:f64,max:f64,color:Color){
    if max<5. {return;}
    let mut run=canvas_text::plain_label(value);
    if run.advance*FONT_SIZE>max {
        for (index,_) in value.char_indices().rev(){
            run=canvas_text::plain_label(&value[..index]);
            if run.advance*FONT_SIZE<=max{break;}
        }
    }
    let commands=run.at(x,y,FONT_SIZE);
    if !commands.is_empty(){out.push(Primitive::Path{commands,fill:Some(color),stroke:None});}
}
pub(crate) fn intrinsic(node:&Node)->[f64;2]{
    let width=text_width(node.caption()).ceil();
    match node.kind {
        Kind::Column|Kind::Row=>[0.,0.],Kind::Card|Kind::Box if node.children.is_empty()=>[64.,40.],Kind::Card|Kind::Box=>[0.,0.],
        Kind::Label=>[width.max(16.),22.],Kind::Button=>[(width+24.).max(66.),32.],
        Kind::Field=>[(width+24.).max(132.),34.], Kind::Slider=>[width.max(108.),42.], Kind::Toggle=>[(width+50.).max(108.),28.],
    }
}
fn stroke(color:Color,width:f64)->Stroke{Stroke{color,width,opacity:1.}}
fn palette(roles:&Roles,n:&Node,root:bool,text:Option<[u8;3]>)->(Option<Color>,Option<Color>,Color){
    let fill=if root { Some(roles.surface) } else {match n.kind{
        Kind::Card|Kind::Box|Kind::Button=>Some(roles.panel),
        Kind::Field=>Some(roles.surface),_=>None,
    }};
    let border=if root {Some(roles.text)} else {match n.kind{
        Kind::Card|Kind::Box|Kind::Button|Kind::Field=>Some(roles.outline),_=>None,
    }};
    let c=|[r,g,b]:[u8;3]|Color(r,g,b);
    (n.style.fill.map(c).or(fill),n.style.border.map(c).or(border),text.map(c).unwrap_or(roles.text))
}
fn radius(r:f64,w:f64,h:f64)->f64{r.min(w.min(h)*0.5).max(0.)}
fn rgb(c:Color)->String{format!("#{:02X}{:02X}{:02X}",c.0,c.1,c.2)}
pub(crate) fn resolved_style(scheme:Scheme,n:&Node,[_,_,w,h]:[f64;4],root:bool,text_color:Option<[u8;3]>)->serde_json::Value{
    let (fill,border,text)=palette(&scheme.roles(),n,root,text_color);
    serde_json::json!({"radius":radius(n.style.radius,w,h),"fill":fill.map(rgb),"border":border.map(rgb),"text":rgb(text)})
}
pub(crate) fn rectangle(out:&mut Vec<Primitive>,[x,y,w,h]:[f64;4],r:f64,fill:Option<Color>,edge:Option<Stroke>){
    if w<1.||h<1. || (fill.is_none()&&edge.is_none()){return;}
    use PathCommand::*;
    let p=Point::new;
    let r=radius(r,w,h);
    let commands=if r==0.{
        vec![Move(p(x,y)),Line(p(x+w,y)),Line(p(x+w,y+h)),Line(p(x,y+h)),Close]
    }else{
        let k=r*0.5522847498307936;
        vec![Move(p(x+r,y)),Line(p(x+w-r,y)),Cubic(p(x+w-r+k,y),p(x+w,y+r-k),p(x+w,y+r)),
            Line(p(x+w,y+h-r)),Cubic(p(x+w,y+h-r+k),p(x+w-r+k,y+h),p(x+w-r,y+h)),
            Line(p(x+r,y+h)),Cubic(p(x+r-k,y+h),p(x,y+h-r+k),p(x,y+h-r)),
            Line(p(x,y+r)),Cubic(p(x,y+r-k),p(x+r-k,y),p(x+r,y)),Close]
    };
    out.push(Primitive::Path{commands,fill,stroke:edge});
}
fn line(out:&mut Vec<Primitive>,a:[f64;2],b:[f64;2],color:Color){
    out.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(a[0],a[1])),PathCommand::Line(Point::new(b[0],b[1]))],fill:None,stroke:Some(stroke(color,1.))});
}
pub(crate) fn draw(screen:&Screen)->Result<Vec<Primitive>>{
    let mut out=vec![];
    let roles=screen.scheme.roles();
    for e in crate::layout::calculate(screen)?{
        let [left,top,w,h]=e.bounds; let x=left.max(0.);let y=top.max(0.);
        let w=(left+w).min(screen.width)-x;let h=(top+h).min(screen.height)-y;
        if w<4.||h<4.{continue;}
        let n=e.node;let label=n.caption();let root=e.path.is_empty();
        let (fill,border,ink)=palette(&roles,n,root,e.text_color);
        let edge=border.map(|c|stroke(c,if root{1.2}else{1.}));
        rectangle(&mut out,[x,y,w,h],n.style.radius,fill,edge);
        if root{continue;}
        match n.kind{
            Kind::Column|Kind::Row=>{},
            Kind::Card|Kind::Box=>{
                if n.children.is_empty() && !n.label.is_empty() && h>=22. {text(&mut out,label,x+8.,y+17.,w-16.,ink);}
            },
            Kind::Label=>if h>=17.{text(&mut out,label,x,y+15.,w,ink);},
            Kind::Button|Kind::Field=>{
                let pad=if n.kind==Kind::Button {((w-text_width(label))*0.5).max(7.)}else{8.};
                if h>=18.{text(&mut out,label,x+pad,y+h*0.5+4.,w-pad-5.,ink);}
            }
            Kind::Slider=>if h>=28.&&w>=14.{
                text(&mut out,label,x+3.,y+13.,w-6.,ink);
                let at=y+h-10.;let knob=x+5.+(w-10.)*0.5;
                let mark=border.unwrap_or(roles.accent);
                line(&mut out,[x+5.,at],[x+w-5.,at],mark);
                rectangle(&mut out,[knob-4.,at-6.,8.,12.],3.,Some(roles.panel),Some(stroke(mark,1.)));
            },
            Kind::Toggle=>if h>=20.&&w>=42.{
                let at=y+h*0.5;
                text(&mut out,label,x+3.,at+4.,w-43.,ink);
                let mark=border.unwrap_or(roles.accent);
                rectangle(&mut out,[x+w-33.,at-7.,32.,14.],7.,Some(roles.panel),Some(stroke(mark,1.)));
                rectangle(&mut out,[x+w-30.,at-4.,8.,8.],4.,Some(roles.surface),Some(stroke(mark,0.8)));
            },
        }
    }
    Ok(out)
}
