//! A viewport frame stores a camera, not a duplicated drawing or a bookmark ID.
use canvas_core::*;
use serde_json::{json,Value};

pub(crate) const OBJECT:&str="phenix.layers.viewport-frame";
pub(crate) struct ViewportObject;

fn target_valid(t:&Value)->bool{
    let id=t["page_id"].as_str().and_then(|s|s.parse::<i64>().ok()).is_some_and(|v|v>0);
    let xy=|key:&str,min:f64,max:f64|t[key].as_array().is_some_and(|a|
        a.len()==2&&a.iter().all(|v|v.as_f64().is_some_and(|v|(min..=max).contains(&v))));
    id&&xy("center",-1e9,1e9)&&xy("size",1e-4,2e8)&&
        t["rotation"].as_f64().is_some_and(|a|a.abs()<=std::f64::consts::PI)
}
fn size(p:&Value)->Result<(f64,f64)>{
    let dim=|k:&str|p[k].as_f64().filter(|v|(24. ..=100000.).contains(v)).ok_or("invalid viewport frame size");
    Ok((dim("width")?,dim("height")?))
}
impl ObjectType for ViewportObject{
    fn id(&self)->&'static str{OBJECT}
    fn validate(&self,s:u32,p:&Value)->Result<()>{
        if s!=1||!target_valid(&p["target"]){return Err("invalid viewport frame target".into());}
        size(p)?;Ok(())
    }
    fn paint_bounds(&self,_:u32,p:&Value)->Result<Option<[f64;4]>>{
        let(w,h)=size(p)?;Ok(Some([0.,0.,w,h]))
    }
    fn render(&self,_:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let(w,h)=size(p)?;
        out.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(0.,0.)),PathCommand::Line(Point::new(w,0.)),
            PathCommand::Line(Point::new(w,h)),PathCommand::Line(Point::new(0.,h)),PathCommand::Close],fill:None,
            stroke:Some(Stroke{color:Color(111,128,154),width:1.25,opacity:1.})});
        Ok(())
    }
    fn controls(&self)->Option<&dyn ObjectControls>{Some(self)}
    fn portable_clipboard(&self)->bool{false}
}
impl ObjectControls for ViewportObject{
    fn controls(&self,ctx:&ToolRead<'_>,o:&Object)->Result<Vec<CanvasControl>>{
        if ctx.selection.len()!=1||ctx.active_layer!=o.layer{return Ok(vec![]);}
        let(w,h)=size(&o.payload)?;
        Ok(["nw","ne","sw","se"].into_iter().zip([(0.,0.),(w,0.),(0.,h),(w,h)])
            .map(|(key,(x,y))|CanvasControl::handle(key,Point::new(x,y))).collect())
    }
    fn edit(&self,ctx:&mut ToolContext<'_>,o:&Object,key:&str,d:Point)->Result<()>{
        let (left,top)=match key{"nw"=>(true,true),"ne"=>(false,true),"sw"=>(true,false),"se"=>(false,false),_=>return Err("unknown viewport handle".into())};
        let(w,h)=size(&o.payload)?;
        let nw=(w+if left{-d.x}else{d.x}).clamp(24.,100000.);
        let nh=(h+if top{-d.y}else{d.y}).clamp(24.,100000.);
        let mut payload=(*o.payload).clone();payload["width"]=json!(nw);payload["height"]=json!(nh);
        ctx.document.set_payload(o.id,payload)?;
        ctx.document.set_transform(o.id,
            Transform::translation(Point::new(if left{w-nw}else{0.},if top{h-nh}else{0.})).then(o.transform))
    }
}
pub(crate) fn retarget(ctx:&mut ToolContext<'_>,input:&Value)->Result<()>{
    let id=input["object"].as_str().ok_or("missing viewport")?.parse::<u64>()?;
    let o=ctx.document.editable_object(id).filter(|o|o.type_id==OBJECT).ok_or("viewport is no longer editable")?;
    let mut payload=(*o.payload).clone();
    payload["target"]=input["target"].clone();
    ViewportObject.validate(o.schema,&payload)?;
    ctx.document.set_payload(id,payload)
}
pub(crate) fn create(ctx:&mut ToolContext<'_>,input:&Value)->Result<()>{
    let point:Point=serde_json::from_value(input["screen"].clone())?;
    if !point.x.is_finite()||!point.y.is_finite(){return Err("invalid viewport placement".into());}
    let target=&input["target"];
    if !target_valid(target){return Err("invalid viewport frame target".into());}
    let sz=target["size"].as_array().unwrap();
    let ratio=(sz[0].as_f64().unwrap()/sz[1].as_f64().unwrap()).clamp(0.65,2.4);
    let w=(input["width"].as_f64().unwrap_or(320.).clamp(120.,480.)/ctx.view.scale).clamp(24.,100000.);
    let h=(w/ratio).clamp(24.,100000.);
    let payload=json!({"target":target,"width":w,"height":h});
    let id=ctx.document.insert_placed(*ctx.active_layer,OBJECT,1,payload,vec![],
        Transform::translation(ctx.view.to_document(point)))?;
    let name=input["name"].as_str().map(str::trim).filter(|n|!n.is_empty()).unwrap_or("Viewport");
    let name:String=name.chars().filter(|c|!c.is_control()).take(72).collect();
    if !name.trim().is_empty(){ctx.document.name_placement(id,&name)?;}
    ctx.selection.clear();*ctx.focus=None;
    Ok(())
}
