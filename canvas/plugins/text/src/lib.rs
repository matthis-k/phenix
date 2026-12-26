//! Editable text: UTF-8 is authored data, typography is derived paint.
mod fonts;
// Reusable shaping for plugins that need neutral labels, not document editing.
pub use fonts::{plain_label, plain_label_advance, LabelRun};
use canvas_core::*;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};

pub const TOOL:&str="phenix.text.edit";
pub const OBJECT:&str="phenix.text.box";
const MIN_WIDTH:f64=56.;
const MAX_WIDTH:f64=1800.;
const MAX_BYTES:usize=8192;

#[derive(Clone,Debug,Serialize,Deserialize)]
struct TextBox { text:String, width:f64, size:f64, color:[u8;3] }
impl TextBox {
    fn validate(&self)->Result<()> {
        if self.text.trim().is_empty(){return Err("Enter some text, or cancel to leave the canvas unchanged.".into());}
        if self.text.len()>MAX_BYTES||self.text.lines().count()>128{return Err("This text box is too long.".into());}
        if !(MIN_WIDTH..=MAX_WIDTH).contains(&self.width)||!(10. ..=96.).contains(&self.size){
            return Err("Invalid text size or width.".into());
        }
        Ok(())
    }
    fn lines(&self)->Vec<fonts::LabelRun>{fonts::lines(&self.text,self.width/self.size)}
    fn height(&self)->f64{self.lines().len() as f64*self.size*fonts::LEADING}
}
fn decode(s:u32,v:&Value)->Result<TextBox>{
    if s!=1{return Err("unsupported Canvas text format".into());}
    let b=TextBox::deserialize(v)?;b.validate()?;Ok(b)
}
struct TextObject;
impl ObjectType for TextObject{
    fn id(&self)->&'static str{OBJECT}
    fn validate(&self,s:u32,v:&Value)->Result<()>{decode(s,v).map(|_|())}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let b=decode(s,v)?;let [r,g,blue]=b.color;
        let commands=b.lines().into_iter().enumerate()
            .flat_map(|(i,line)|line.at(0.,b.size*(1.+i as f64*fonts::LEADING),b.size)).collect::<Vec<_>>();
        if !commands.is_empty(){out.push(Primitive::Path{commands,fill:Some(Color(r,g,blue)),stroke:None});}
        Ok(())
    }
    fn paint_bounds(&self,s:u32,v:&Value)->Result<Option<[f64;4]>>{
        let b=decode(s,v)?;Ok(Some([0.,0.,b.width,b.height()]))
    }
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn erasable(&self)->bool{true}
}
impl PayloadEditing for TextObject{
    fn properties(&self,s:&PropertySubject<'_>)->Result<Vec<GeometryProperty>>{
        let b=decode(s.object.schema,&s.object.payload)?;
        Ok(vec![GeometryProperty::number("width","Text box width",b.width,"px",true),
            GeometryProperty::number("size","Font size",b.size,"px",true)])
    }
    fn edit_property(&self,s:&PropertySubject<'_>,c:&PropertyChange)->Result<Value>{
        let mut b=decode(s.object.schema,&s.object.payload)?;
        match c.key.as_str(){"width"=>b.width=c.value,"size"=>b.size=c.value,_=>return Err("unknown text property".into())}
        b.validate()?;Ok(serde_json::to_value(b)?)
    }
    fn handles(&self,s:u32,v:&Value)->Result<Vec<CanvasControl>>{
        let b=decode(s,v)?;Ok(vec![CanvasControl::handle("width",Point::new(b.width,b.size*0.68))])
    }
    fn edit(&self,s:u32,v:&Value,key:&str,p:Point)->Result<Value>{
        if key!="width"{return Err("unknown text handle".into());}
        let mut b=decode(s,v)?;b.width=p.x.clamp(MIN_WIDTH,MAX_WIDTH);
        b.validate()?;Ok(serde_json::to_value(b)?)
    }
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(tag="kind",rename_all="snake_case")]
enum Draft { New {at:Point,width:f64,layer:u64}, Edit {id:u64,at:Point} }
fn draft(ctx:&ToolRead<'_>)->Result<Option<Draft>>{
    if ctx.settings["draft"].is_null(){return Ok(None);}
    Ok(Some(Draft::deserialize(&ctx.settings["draft"])?))
}
fn params()->Vec<Parameter>{
    vec![Parameter::color("color","Color",[39,72,108]).quick("M 12 4 A 8 8 0 1 1 11.99 4 Z"),
    Parameter::number("size","Font size",26.,10.,96.,&[12.,18.,24.,26.,36.,48.,72.]).slider_style("font_size").quick("M 4 19 L 10 5 L 16 19 M 6 14 H 14 M 19 11 V 19")]
}
fn from_hit<'a>(ctx:&'a ToolRead<'_>,at:Point)->Option<(&'a Object,TextBox)>{
    for o in ctx.document.objects().iter().rev().filter(|o|o.type_id==OBJECT&&ctx.document.editable_object(o.id).is_some()){
        let b=decode(o.schema,&o.payload).ok()?;
        let p=o.transform.inverse()?.apply(at);
        let pad=4./ctx.view.scale;
        if p.x>=-pad&&p.y>=-pad&&p.x<=b.width+pad&&p.y<=b.height()+pad{return Some((o,b));}
    }
    None
}
fn selected_text<'a>(ctx:&'a ToolRead<'_>)->Option<(&'a Object,TextBox)>{
    if ctx.selection.len()!=1{return None;}
    let o=ctx.document.editable_object(*ctx.selection.first()?)?;
    (o.type_id==OBJECT).then(||decode(o.schema,&o.payload).ok().map(|b|(o,b))).flatten()
}
fn current_text<'a>(ctx:&'a ToolRead<'_>)->Result<Option<(&'a Object,TextBox)>> {
    match draft(ctx)? {
        Some(Draft::New{..})=>Ok(None),
        Some(Draft::Edit{id,..})=>ctx.document.editable_object(id).filter(|o|o.type_id==OBJECT)
            .map(|o|Ok((o,decode(o.schema,&o.payload)?))).transpose(),
        None=>Ok(selected_text(ctx)),
    }
}
fn width_handle(b:&TextBox)->Point{Point::new(b.width,b.size*0.68)}
struct TextTool;
impl Tool for TextTool{
    fn scenarios(&self)->Result<Vec<ToolScenario>> {
        let start=Point::new(80.,100.);
        Ok(POINTER_DEVICES.iter().map(|&device|ToolScenario{
            method:"gesture".into(),device:device.into(),steps:vec![
                scenario_gesture(device,&[start,Point::new(280.,100.)]),
                ScenarioStep::Check(|e|{
                    let p=e.interaction_prompt(TOOL)?.ok_or("text drag did not open the inline editor")?;
                    if p.width!=200.||!p.initial.is_empty()||!e.document().objects().is_empty(){
                        return Err("draft did not respect the dragged width or committed early".into());
                    }
                    Ok(())
                }),
                ScenarioStep::Action{tool:None,input:json!({"action":"submit","draft":Draft::New{at:start,width:200.,layer:0},"text":"Café → π"})},
                ScenarioStep::Check(|e|{
                    let [o]=e.document().objects() else{return Err("inline edit failed to commit one text box".into());};
                    if o.type_id!=OBJECT||decode(o.schema,&o.payload)?.text!="Café → π"{
                        return Err("inline edit failed to preserve the entered text".into());
                    }
                    Ok(())
                }),
            ],
        }).collect())
    }
    fn id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Text"}
    fn icon(&self)->Option<&'static str>{Some("M 4 7 V 4 H 20 V 7 M 12 4 V 20 M 8 20 H 16")}
    fn surfaces(&self)->&'static [&'static str]{&[SIDEBAR_SURFACE,WHEEL_SURFACE]}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn object_controls(&self)->bool{true}
    fn touch_target(&self,_:&ToolRead<'_>,_:Point)->Result<bool>{Ok(true)}
    fn has_menu(&self)->bool{true}
    fn palette_foreground(&self)->Option<&'static str>{Some("color")}
    fn authoring_context(&self)->Option<AuthoringContext>{Some(AuthoringContext::Artwork)}
    fn menu(&self,_:&ToolRead<'_>)->Result<Option<ToolMenu>>{Ok(Some(ToolMenu{title:"Text".into(),choices:vec![]}))}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{
        let mut overrides=ctx.settings["params"].clone();
        if let Some((_,b))=current_text(ctx)? {
            if !overrides.is_object(){overrides=json!({});}
            overrides["size"]=json!(b.size);
        }
        ParameterPanel::new(params(),&overrides)
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        if draft(ctx)?.is_some(){return Ok(());}
        if let Some((o,b))=selected_text(ctx){
            let path=|x,y|o.transform.apply(Point::new(x,y));
            let h=b.height();
            let color=ctx.construction_accent();
            let border=Stroke{color,width:1./ctx.view.scale,opacity:0.72};
            out.push(Primitive::Path{commands:vec![PathCommand::Move(path(0.,0.)),PathCommand::Line(path(b.width,0.)),
                PathCommand::Line(path(b.width,h)),PathCommand::Line(path(0.,h)),PathCommand::Close],fill:None,stroke:Some(border)});
            let p=o.transform.apply(width_handle(&b));let r=4./ctx.view.scale;
            out.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(p.x-r,p.y-r)),PathCommand::Line(Point::new(p.x+r,p.y-r)),
                PathCommand::Line(Point::new(p.x+r,p.y+r)),PathCommand::Line(Point::new(p.x-r,p.y+r)),PathCommand::Close],
                fill:Some(color),stroke:None});
        }
        Ok(())
    }
    fn interaction_status(&self,ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        let d=draft(ctx)?;
        Ok(Some(InteractionStatus{hint:if d.is_some(){"Editing text · Tap outside to finish"}else{"Tap to type or edit · Drag text to move · Drag on blank canvas to set width"}.into(),
            pending:d.is_some(),cancel:d.map(|d|json!({"action":"cancel","draft":d})),
            back:None,confirm:None,accept_adjustment:None,secondary:None}))
    }
    fn interaction_prompt(&self,ctx:&ToolRead<'_>)->Result<Option<InlineTextPrompt>>{
        let Some(d)=draft(ctx)?else{
            // The same layout descriptor can show a read-only size preview
            // for the selected box without touching the model or undo stack.
            return Ok(selected_text(ctx).map(|(o,b)|InlineTextPrompt{
                transform:o.transform,width:b.width,size:b.size,color:b.color,
                font_family:"Fuzzy Bubbles",object:Some(o.id.to_string()),
                initial:b.text,caret:None,input:Value::Null,
            }));
        };
        let (transform,object,b,caret)=match &d{
            Draft::New{at,width,..}=>{
                let style=resolve_parameters(&params(),&ctx.settings["params"])?;
                (Transform::translation(*at),None,TextBox{text:String::new(),width:*width,
                    size:style["size"].as_f64().ok_or("missing font size")?,
                    color:serde_json::from_value(style["color"].clone())?},None)
            }
            Draft::Edit{id, at}=>{
                let Some(o)=ctx.document.editable_object(*id).filter(|o|o.type_id==OBJECT)else{return Ok(None);};
                (o.transform,Some(id.to_string()),decode(o.schema,&o.payload)?,
                    o.transform.inverse().map(|t|t.apply(*at)))
            }
        };
        Ok(Some(InlineTextPrompt{transform,width:b.width,size:b.size,color:b.color,
            font_family:"Fuzzy Bubbles",object,initial:b.text,caret,input:json!({"action":"submit","draft":d})}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(patch)=input.get("settings"){
            if !ctx.settings.is_object(){*ctx.settings=json!({});}
            ctx.settings["params"]=update_parameter_overrides(&params(),&ctx.settings["params"],patch)?;
            if let Some(size)=patch["size"].as_f64(){
                let id=match Draft::deserialize(&ctx.settings["draft"]).ok(){
                    Some(Draft::Edit{id,..})=>Some(id),
                    Some(Draft::New{..})=>None,
                    None if ctx.selection.len()==1=>ctx.selection.first().copied(),
                    None=>None,
                };
                if let Some(o)=id.and_then(|id|ctx.document.editable_object(id)).filter(|o|o.type_id==OBJECT){
                    let mut b=decode(o.schema,&o.payload)?;
                    if b.size!=size {
                        b.size=size;b.validate()?;
                        ctx.document.set_payload(o.id,serde_json::to_value(b)?)?;
                    }
                }
            }
            return Ok(());
        }
        match input["action"].as_str(){
            Some("paste")=>{
                let screen=serde_json::from_value::<Point>(input["screen"].clone())?;
                let at=ctx.view.to_document(screen);
                let text=input["text"].as_str().ok_or("Missing clipboard text")?
                    .replace("\r\n","\n").replace('\r',"\n");
                let style=resolve_parameters(&params(),&ctx.settings["params"])?;
                let b=TextBox{text,width:320.,size:style["size"].as_f64().ok_or("missing font size")?,
                    color:serde_json::from_value(style["color"].clone())?};
                b.validate()?;
                let id=ctx.document.insert_placed(ctx.layer,OBJECT,1,serde_json::to_value(b)?,
                    vec![],Transform::translation(at))?;
                ctx.selection.clear();ctx.selection.insert(id);
                Ok(())
            }
            Some("prompt")=>{
                let d=Draft::deserialize(&input["draft"])?;
                if !ctx.settings.is_object(){*ctx.settings=json!({});}
                ctx.settings["draft"]=serde_json::to_value(d)?;
                Ok(())
            }
            Some("cancel")=>{
                if let (Ok(pending),Ok(command))=(Draft::deserialize(&ctx.settings["draft"]),Draft::deserialize(&input["draft"])){
                    if pending==command{if let Some(s)=ctx.settings.as_object_mut(){s.remove("draft");}}
                }
                Ok(())
            }
            Some("submit")=>{
                // The Qt/JS transport normalizes whole float coordinates to
                // JSON integers; compare the typed draft, not JSON variants.
                let d=Draft::deserialize(&ctx.settings["draft"]).map_err(|_|"That text edit is no longer active.")?;
                if d!=Draft::deserialize(&input["draft"])?{return Err("That text edit is no longer active.".into());}
                let text=input["text"].as_str().ok_or("missing text")?.replace("\r\n","\n").replace('\r',"\n");
                let id=match d{
                    Draft::Edit{id,..}=>{
                        let o=ctx.document.editable_object(id).filter(|o|o.type_id==OBJECT).ok_or("text is no longer editable")?;
                        if text.trim().is_empty() {
                            ctx.document.remove(id)?;
                            if let Some(s)=ctx.settings.as_object_mut(){s.remove("draft");}
                            ctx.selection.remove(&id);
                            return Ok(());
                        }
                        let mut b=decode(o.schema,&o.payload)?;b.text=text;b.validate()?;
                        ctx.document.set_payload(id,serde_json::to_value(b)?)?;id
                    }
                    Draft::New{at,width,layer}=>{
                        if *ctx.active_layer!=layer || !ctx.document.layers().iter().any(|l|l.id==layer&&l.visible&&!l.locked){return Err("Choose an editable layer before adding text.".into());}
                        let style=resolve_parameters(&params(),&ctx.settings["params"])?;
                        let b=TextBox{text,width,size:style["size"].as_f64().ok_or("missing font size")?,color:serde_json::from_value(style["color"].clone())?};
                        b.validate()?;
                        let id=ctx.document.insert(layer,OBJECT,1,serde_json::to_value(b)?)?;
                        ctx.document.set_transform(id,Transform::translation(at))?;id
                    }
                };
                if let Some(s)=ctx.settings.as_object_mut(){s.remove("draft");}
                ctx.selection.clear();ctx.selection.insert(id);Ok(())
            }
            Some("resize")=>{
                let id=input["id"].as_u64().ok_or("missing text box")?;
                let o=ctx.document.editable_object(id).filter(|o|o.type_id==OBJECT).ok_or("text is no longer editable")?;
                let mut b=decode(o.schema,&o.payload)?;
                b.width=input["width"].as_f64().ok_or("missing text width")?;
                b.validate()?;ctx.document.set_payload(id,serde_json::to_value(b)?)?;
                Ok(())
            }
            Some("move")=>{
                let id=input["id"].as_u64().ok_or("missing text box")?;
                let o=ctx.document.editable_object(id).filter(|o|o.type_id==OBJECT).ok_or("text is no longer editable")?;
                let delta=Point::deserialize(&input["delta"])?;
                let transform=o.transform.then(Transform::translation(delta));
                ctx.document.set_transform(id,transform)?;ctx.selection.clear();ctx.selection.insert(id);Ok(())
            }
            _=>Err("unknown text action".into())
        }
    }
}
impl GestureTool for TextTool{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let (Some(a),Some(b))=(samples.first(),samples.last())else{return Ok(None);};
        let a=ctx.view.to_document(a.position);let b=ctx.view.to_document(b.position);
        let drag=(a.x-b.x).hypot(a.y-b.y)*ctx.view.scale>5.;
        if let Some((object,text))=selected_text(ctx){
            let at=object.transform.apply(width_handle(&text));
            if (at.x-a.x).hypot(at.y-a.y)*ctx.view.scale<=9. && drag{
                let Some(inv)=object.transform.inverse()else{return Ok(None);};
                return Ok(Some(json!({"action":"resize","id":object.id,"width":inv.apply(b).x.clamp(MIN_WIDTH,MAX_WIDTH)})));
            }
        }
        if let Some((o,_))=from_hit(ctx,a){
            if drag{return Ok(Some(json!({"action":"move","id":o.id,"delta":Point::new(b.x-a.x,b.y-a.y)})));}
            return Ok(Some(json!({"action":"prompt","draft":Draft::Edit{id:o.id,at:a}})));
        }
        let (x,width)=if drag && (a.x-b.x).abs()*ctx.view.scale>14.{(a.x.min(b.x),(a.x-b.x).abs().clamp(MIN_WIDTH,MAX_WIDTH))}else{(a.x,320.)};
        let at=Point::new(x,if drag{a.y.min(b.y)}else{a.y});
        Ok(Some(json!({"action":"prompt","draft":Draft::New{at,width,layer:ctx.active_layer}})))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let mut p=GesturePreview::new(ctx.view);
        if input["action"]=="move"{
            if let Some(id)=input["id"].as_u64(){
                if let Some(o)=ctx.document.editable_object(id){
                    let delta=Point::deserialize(&input["delta"])?;
                    p.object_transforms.insert(id,o.transform.then(Transform::translation(delta)));
                }
            }
        }
        if input["action"]=="resize"{
            if let Some(o)=input["id"].as_u64().and_then(|id|ctx.document.editable_object(id)){
                let mut b=decode(o.schema,&o.payload)?;
                b.width=input["width"].as_f64().ok_or("missing text width")?;
                b.validate()?;
                let mut paint=vec![];
                TextObject.render(1,&serde_json::to_value(b)?,&mut paint)?;
                p.hidden_objects.insert(o.id);p.groups.push((o.transform,paint));
            }
        }
        if input["action"]=="prompt"{
            if let Draft::New{at,width,..}=Draft::deserialize(&input["draft"])?{
                let size=resolve_parameters(&params(),&ctx.settings["params"])?["size"].as_f64().unwrap_or(26.);
                let h=size*fonts::LEADING;
                p.paths.push(Primitive::Path{commands:vec![PathCommand::Move(at),
                    PathCommand::Line(Point::new(at.x+width,at.y)),
                    PathCommand::Line(Point::new(at.x+width,at.y+h)),
                    PathCommand::Line(Point::new(at.x,at.y+h)),PathCommand::Close],fill:None,
                    stroke:Some(Stroke{color:ctx.construction_accent(),width:1.2/ctx.view.scale,opacity:0.65})});
            }
        }
        Ok(p)
    }
}
pub struct TextPlugin;
impl phenix_plugin::PluginInstance for TextPlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(ObjectContribution(Box::new(TextObject)))?;
        r.add(ToolContribution(Box::new(TextTool)))?;
        r.add(canvas_core::ToolCatalog{id:"text",tools:&[TOOL],pinned:&[TOOL],..Default::default()})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn native_text_is_editable_with_undo_and_rendered_geometry()->Result<()>{
        let mut catalog=phenix_plugin::PluginCatalog::new();
        let plugin=catalog.register("phenix.text",|()|Ok(TextPlugin))?;
        let mut set=catalog.instance();set.load(&plugin,())?;
        let mut e=Editor::new(Document::default(),Contributions::resolve(&set)?)?;
        let layer=e.active_layer();
        let at=Point::new(220.,120.);
        e.apply_gesture(TOOL,layer,&[PointerSample::new(at,0.6)])?;
        assert!(e.document().objects().is_empty());
        let mut a=e.interaction_prompt(TOOL)?.unwrap().input;
        a["draft"]["at"]=json!({"x":220,"y":120});
        a["draft"]["width"]=json!(320);
        a["text"]=json!("Cafe\u{301}\nمرحبا بالحياة");
        e.apply(TOOL,layer,a)?;
        let original=e.document().objects()[0].clone();
        assert!(e.render()?.groups.iter().any(|(_,p,_)|!p.is_empty()));
        assert!(e.interaction_prompt(TOOL)?.unwrap().input.is_null());
        let change=e.update_parameter(TOOL,"size",json!(43.))?;
        assert!(change.document_changed);
        let resized=e.document().object(original.id).unwrap();
        assert_eq!(resized.payload["size"],43.);
        assert_eq!(resized.transform,original.transform);
        assert!(e.undo());
        assert_eq!(*e.document().object(original.id).unwrap().payload,*original.payload);
        e.apply_gesture(TOOL,layer,&[PointerSample::new(at,0.6)])?;
        let act=e.interaction_prompt(TOOL)?.unwrap();
        assert_eq!(act.initial,"Cafe\u{301}\nمرحبا بالحياة");
        let mut changed=act.input;
        changed["text"]=json!("Then edited");
        e.apply(TOOL,layer,changed)?;
        assert_eq!(e.document().objects()[0].id,original.id);
        assert!(e.undo());
        assert_eq!(*e.document().objects()[0].payload,*original.payload);
        assert!(e.redo());
        assert_eq!(e.document().objects()[0].payload["text"],"Then edited");
        Ok(())
    }
    #[test]
    fn fallback_bidi_and_wrapping_produce_paint()->Result<()>{
        let text="Café · مرحبا 42 · Quick canvas note\nStill editable";
        assert!(fonts::lines(text,7.).len()>2);
        assert!(fonts::lines("مرحبا",14.).into_iter().any(|r|!r.at(0.,20.,20.).is_empty()));
        // Handwritten documents and sans labels use the same Han fallback.
        let han=fonts::lines("学校",14.).pop().unwrap().at(0.,20.,20.);
        assert_eq!(han,plain_label("学校").at(0.,20.,20.));
        assert_ne!(han,plain_label("\u{fffd}\u{fffd}").at(0.,20.,20.));
        let b=TextBox{text:text.into(),width:170.,size:22.,color:[50,70,95]};
        let v=serde_json::to_value(&b)?;
        let mut out=vec![];TextObject.render(1,&v,&mut out)?;
        assert!(matches!(out.first(),Some(Primitive::Path{commands,..}) if commands.len()>200));
        Ok(())
    }
}
