//! Page-like freeform frames use the document's ordinary layer, ink and undo paths.
use canvas_core::{Color,GesturePreview,GestureTool,InteractionStatus,Object,ObjectType,PathCommand,Point,
    PointerSample,Primitive,Result,Stroke,Tool,ToolContext,ToolRead,Transform,gesture_points};
use serde_json::{Value,json};

pub const FRAME_TOOL:&str="phenix.layers.frame";
const OBJECT:&str="phenix.layers.canvas-frame";
pub(crate) const ICON:&str="M 4 3 H 20 V 21 H 4 Z M 4 8 H 20 M 8 12 H 16 M 8 16 H 16";
pub(crate) struct FrameObject;
fn dimensions(payload:&Value)->Result<(f64,f64)>{
    let side=|key:&str| -> Result<f64>{Ok(payload[key].as_f64().filter(|v|(24. ..=100000.).contains(v)).ok_or("invalid frame size")?)};
    Ok((side("width")?,side("height")?))
}
fn valid_name(s:&str)->bool{!s.trim().is_empty()&&s.len()<=96&&!s.chars().any(char::is_control)}
pub(crate) fn name(o:&Object)->Option<&str>{
    if o.type_id==OBJECT{o.display_name.as_deref().or_else(||o.payload["name"].as_str())}else{None}
}
fn border(w:f64,h:f64,color:Color,width:f64)->Primitive{
    Primitive::Path{commands:vec![PathCommand::Move(Point::new(0.,0.)),PathCommand::Line(Point::new(w,0.)),
        PathCommand::Line(Point::new(w,h)),PathCommand::Line(Point::new(0.,h)),PathCommand::Close],
        fill:None,stroke:Some(Stroke{color,width,opacity:1.})}
}
impl ObjectType for FrameObject {
    fn id(&self)->&'static str{OBJECT}
    fn validate(&self,schema:u32,payload:&Value)->Result<()>{
        if schema!=1||!payload["name"].as_str().is_some_and(valid_name){return Err("invalid canvas frame".into());}
        dimensions(payload)?;Ok(())
    }
    fn paint_bounds(&self,_:u32,payload:&Value)->Result<Option<[f64;4]>>{
        let (w,h)=dimensions(payload)?;Ok(Some([0.,0.,w,h]))
    }
    fn render(&self,_:u32,payload:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let (w,h)=dimensions(payload)?;
        out.push(border(w,h,Color(111,128,154),1.25));Ok(())
    }
}
fn create(ctx:&mut ToolContext<'_>,at:Point,w:f64,h:f64,title:Option<&str>)->Result<()>{
    let scope=ctx.document.layer_scope(*ctx.active_layer);
    let at_layer=*ctx.active_layer;
    let count=ctx.document.objects().iter().filter(|o|o.type_id==OBJECT&&ctx.document.layer_scope(o.layer)==scope).count();
    let label=title.map(str::to_owned).unwrap_or_else(||format!("Frame {}",count+1));
    let payload=json!({"name":label,"width":w.clamp(24.,100000.),"height":h.clamp(24.,100000.)});
    FrameObject.validate(1,&payload)?;
    let owner=ctx.document.insert_placed(at_layer,OBJECT,1,payload,vec![],Transform::translation(at))?;
    *ctx.active_layer=ctx.document.add_scoped_layer(Some(owner),"Layer 1")?;
    ctx.selection.clear();*ctx.focus=None;Ok(())
}
pub(crate) fn panel_action(ctx:&mut ToolContext<'_>,op:&str,input:&Value)->Result<()>{
    let scope=ctx.document.layer_scope(*ctx.active_layer);
    match op{
        "add_frame"=>{
            let (w,h)=(320./ctx.view.scale,230./ctx.view.scale);
            let at=ctx.view.to_document(Point::new(ctx.screen_extent[0]*0.55-160.,ctx.screen_extent[1]*0.5-115.));
            create(ctx,at,w,h,input["name"].as_str())
        }
        "page"=>{
            let layer=ctx.document.scoped_layers(None).rev().find(|l|l.visible&&!l.locked)
                .or_else(||ctx.document.scoped_layers(None).next()).ok_or("missing page layers")?.id;
            *ctx.active_layer=layer;ctx.selection.clear();*ctx.focus=None;Ok(())
        }
        "rename_frame"=>{
            let id=scope.filter(|&active|Some(active)==input["id"].as_u64()).ok_or("frame focus changed")?;
            let owner=ctx.document.editable_object(id).filter(|o|o.type_id==OBJECT).ok_or("frame not editable")?;
            let label=input["name"].as_str().map(str::trim).filter(|n|valid_name(n)).ok_or("invalid frame name")?;
            ctx.document.name_placement(owner.id,label)
        }
        _=>Err("unknown frame action".into())
    }
}
pub(crate) struct FrameTool;
impl Tool for FrameTool{
    fn scenarios(&self)->Result<Vec<canvas_core::ToolScenario>> {
        use canvas_core::{POINTER_DEVICES,ScenarioStep,ToolScenario,scenario_gesture};
        Ok(POINTER_DEVICES.iter().map(|&device|ToolScenario{
            method:"gesture".into(),device:device.into(),steps:vec![
                scenario_gesture(device,&[Point::new(80.,100.)]),
                ScenarioStep::Check(|e|if e.document().objects().is_empty(){Ok(())}else{Err("tap created a frame".into())}),
                scenario_gesture(device,&[Point::new(280.,300.),Point::new(80.,100.)]),
                ScenarioStep::Check(|e|{
                    let [frame]=e.document().objects() else{return Err("expected just one drawing board".into());};
                    if frame.type_id!=OBJECT||dimensions(&frame.payload)?!=(200.,200.)||
                        frame.transform!=Transform::translation(Point::new(80.,100.))||
                        e.document().scoped_layers(Some(frame.id)).count()!=1{
                        return Err("drawing board bounds or independent layers are wrong".into());
                    }
                    Ok(())
                }),
            ],
        }).collect())
    }
    fn id(&self)->&'static str{FRAME_TOOL}
    fn label(&self)->&'static str{"Frame"}
    fn icon(&self)->Option<&'static str>{Some(ICON)}
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::SIDEBAR_SURFACE]}
    fn authoring_context(&self)->Option<canvas_core::AuthoringContext>{Some(canvas_core::AuthoringContext::Artwork)}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn interaction_status(&self,_:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        Ok(Some(InteractionStatus{hint:"Drag to make a frame · Use Select to enter or leave it".into(),
            pending:false,cancel:None,back:None,confirm:None,accept_adjustment:None,secondary:None}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        let a:Point=serde_json::from_value(input["start"].clone())?;
        let b:Point=serde_json::from_value(input["end"].clone())?;
        if (b.x-a.x).abs()*ctx.view.scale<8.||(b.y-a.y).abs()*ctx.view.scale<8.{return Ok(());}
        create(ctx,Point::new(a.x.min(b.x),a.y.min(b.y)),(b.x-a.x).abs(),(b.y-a.y).abs(),None)
    }
}
impl GestureTool for FrameTool {
    fn input(&self,s:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let (a,b)=gesture_points(s,ctx)?;
        Ok(Some(json!({"start":a,"end":b})))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let a:Point=serde_json::from_value(input["start"].clone())?;
        let b:Point=serde_json::from_value(input["end"].clone())?;
        let mut preview=GesturePreview::new(ctx.view);
        if (b.x-a.x).abs()*ctx.view.scale>=8.&&(b.y-a.y).abs()*ctx.view.scale>=8.{
            preview.groups.push((Transform::translation(Point::new(a.x.min(b.x),a.y.min(b.y))),
                vec![border((b.x-a.x).abs(),(b.y-a.y).abs(),Color(82,141,220),1.6/ctx.view.scale)]));
        }
        Ok(preview)
    }
}
