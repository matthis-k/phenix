//! Measurement frames are ordinary plugin objects; calibration actions use
//! the same transactional tool and row-panel contracts as all other tools.
use canvas_core::*;
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
const FRAME:&str="phenix.geometry.measurement-frame";
pub const FRAME_TOOL:&str="phenix.geometry.measurement-frame-tool";
pub const CALIBRATE:&str="phenix.geometry.calibrate";
#[derive(Serialize,Deserialize)]
struct Frame{rect:[f64;4],units_per_mm:Option<f64>}
fn decode(s:u32,p:&Value)->Result<Frame>{
    if s!=1{return Err("unsupported frame schema".into());}
    let f:Frame=serde_json::from_value(p.clone())?;
    if let Some(scale)=f.units_per_mm{validate_scale(scale)?;}
    if !f.rect.iter().all(|v|v.is_finite())||f.rect[2]<=0.||f.rect[3]<=0.{return Err("invalid frame bounds".into());}Ok(f)
}
struct FrameType;
impl ObjectType for FrameType{
    fn id(&self)->&'static str{FRAME}
    fn validate(&self,s:u32,p:&Value)->Result<()>{decode(s,p).map(|_|())}
    fn render(&self,s:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let [x,y,w,h]=decode(s,p)?.rect;let a=Point::new(x,y);
        out.push(Primitive::Path{commands:vec![PathCommand::Move(a),PathCommand::Line(Point::new(x+w,y)),PathCommand::Line(Point::new(x+w,y+h)),PathCommand::Line(Point::new(x,y+h)),PathCommand::Close],fill:None,stroke:Some(Stroke{color:Color(115,125,140),width:1.,opacity:0.7})});Ok(())
    }
    fn measurement_region(&self,s:u32,p:&Value)->Result<Option<MeasurementRegion>>{let f=decode(s,p)?;Ok(Some(MeasurementRegion{rect:f.rect,units_per_mm:f.units_per_mm}))}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
}
impl PayloadEditing for FrameType{
    fn handles(&self,s:u32,p:&Value)->Result<Vec<CanvasControl>>{let [x,y,w,h]=decode(s,p)?.rect;Ok(vec![CanvasControl::handle("corner",Point::new(x+w,y+h))])}
    fn edit(&self,s:u32,p:&Value,key:&str,at:Point)->Result<Value>{let mut f=decode(s,p)?;if key!="corner"{return Err("unknown frame handle".into());}f.rect[2]=(at.x-f.rect[0]).max(1.);f.rect[3]=(at.y-f.rect[1]).max(1.);Ok(serde_json::to_value(f)?)}
}
impl Construction for FrameType{
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn scenario_position_only(&self)->bool{true}
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{FRAME_TOOL}
    fn label(&self)->&'static str{"Measurement frame"}
    fn icon(&self)->Option<&'static str>{Some("M 6 3.5 H 18 Q 20 3.5 20 5.5 V 18.5 Q 20 20.5 18 20.5 H 6 Q 4 20.5 4 18.5 V 5.5 Q 4 3.5 6 3.5 Z M 4 8 H 9 M 4 12 H 7 M 4 16 H 9")}
    fn capture_flow(&self,_:&Value)->canvas_core::CaptureFlow{
        canvas_core::CaptureFlow::new(&[Capture::Endpoints])
    }
    fn scenario_points(&self,_:&Value)->Option<Vec<Point>>{Some(vec![Point::new(30.,30.),Point::new(120.,90.)])}
    fn capture_hint(&self,_:usize,_:&Value)->Option<&'static str>{Some("Drag the frame bounds; set scale in Calibration")}
    fn build(&self,p:&[Point],_:&Value)->Result<ObjectDraft>{let(a,b)=(p[0],p[1]);Ok(ObjectDraft::local(json!({"rect":[a.x.min(b.x),a.y.min(b.y),(a.x-b.x).abs(),(a.y-b.y).abs()],"units_per_mm":null})))}
}
struct Calibration;
#[derive(Clone,Copy,Serialize,Deserialize)]
struct Reference{start:Point,end:Point,frame:Option<u64>}
impl Reference{fn length(self)->f64{(self.end.x-self.start.x).hypot(self.end.y-self.start.y)}}
fn reference(ctx:&ToolRead<'_>)->Result<Option<Reference>>{Ok(serde_json::from_value(ctx.settings.get("reference").cloned().unwrap_or(Value::Null))?)}
fn action(label:&str,input:Value,selected:bool)->RowAction{RowAction{label:label.into(),icon:"M 4 12 H 20 M 5 8.5 V 15.5 M 12 9.5 V 14.5 M 19 8.5 V 15.5".into(),input,enabled:true,selected,text:None,confirm:None}}
impl Tool for Calibration{
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::SIDEBAR_SURFACE]}
    fn id(&self)->&'static str{CALIBRATE}
    fn label(&self)->&'static str{"Calibration"}
    fn icon(&self)->Option<&'static str>{Some("M 5 6 H 19 Q 21 6 21 8 V 16 Q 21 18 19 18 H 5 Q 3 18 3 16 V 8 Q 3 6 5 6 Z M 7 6 V 11 M 12 6 V 9 M 17 6 V 11")}
    fn has_menu(&self)->bool{true}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{
        Ok(vec![ScenarioMethod::pointer("document-reference"),ScenarioMethod::pointer("frame-reference"),ScenarioMethod::pointer("cancel-reference"),ScenarioMethod::action("set-unit-and-scale")])
    }
    fn scenarios(&self)->Result<Vec<ToolScenario>>{
        let action=|input|ScenarioStep::Action{tool:None,input};
        let mut out=vec![];
        for device in POINTER_DEVICES{
            for method in ["document-reference","frame-reference","cancel-reference"]{
                let mut steps=vec![action(json!({"unit":LengthUnit::Mm}))];
                if method=="frame-reference"{
                    steps.push(ScenarioStep::Gesture{tool:Some(FRAME_TOOL.into()),samples:scenario_samples(device,&[Point::new(20.,20.),Point::new(200.,160.)])});
                }
                steps.push(scenario_gesture(device,&[Point::new(50.,70.),Point::new(150.,70.)]));
                steps.push(ScenarioStep::Expect(ScenarioExpectation{pending:Some(true),..Default::default()}));
                if method=="cancel-reference"{steps.push(action(json!({"clear_reference":true})));}
                else{steps.push(action(json!({"calibrate_reference":true,"known":"50"})));}
                steps.push(ScenarioStep::Expect(ScenarioExpectation{pending:Some(false),objects:Some(if method=="frame-reference"{1}else{0}),..Default::default()}));
                if method=="document-reference"{steps.push(ScenarioStep::Check(|e|{if e.document().measurement().units_per_mm!=2.{return Err("wrong document scale".into());}Ok(())}));}
                if method=="frame-reference"{steps.push(ScenarioStep::Check(|e|{let o=e.document().objects().last().ok_or("no frame")?;if decode(o.schema,&o.payload)?.units_per_mm!=Some(2.){return Err("wrong frame scale".into());}Ok(())}));}
                out.push(ToolScenario{method:method.into(),device:(*device).into(),steps});
            }
        }
        for device in ACTION_DEVICES{
            out.push(ToolScenario{method:"set-unit-and-scale".into(),device:(*device).into(),steps:vec![
                action(json!({"unit":LengthUnit::Cm})),action(json!({"scale":"25"})),
                ScenarioStep::Check(|e|{let m=e.document().measurement();if m.unit!=LengthUnit::Cm||m.units_per_mm!=2.5{return Err("wrong physical scale".into());}Ok(())})
            ]});
        }
        Ok(out)
    }
    fn interaction_status(&self,ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        let pending=reference(ctx)?.is_some();let physical=ctx.document.measurement().unit!=LengthUnit::Canvas;
        Ok(Some(InteractionStatus{hint:if !physical{"Open Calibration settings and choose a unit"}else if pending{"Open Calibration settings · enter known length"}else{"Drag a known distance · then open Calibration settings"}.into(),pending,cancel:pending.then(||json!({"clear_reference":true})),back:None,confirm:None,accept_adjustment:None,secondary:None}))
    }
    fn row_panel(&self,ctx:&ToolRead<'_>)->Result<Option<RowPanel>>{
        let m=ctx.document.measurement();
        let unit=m.unit.millimeters().unwrap_or(1.);
        let scale_action=|id:Option<u64>,scale:f64|{let mut a=action("Set canvas units per displayed unit",json!({"frame":id}),false);a.enabled=m.unit!=LengthUnit::Canvas;a.text=Some(TextPrompt::line("scale",format!("{}",scale*unit)));a};
        let mut rows=vec![];
        if let Some(r)=reference(ctx)?{
            let mut a=action("Enter known length",json!({"calibrate_reference":true}),false);a.enabled=m.unit!=LengthUnit::Canvas;
            a.text=Some(TextPrompt::line("known",""));
            rows.push(ActionRow{key:json!("reference"),label:format!("Known length ({}) · {}",m.unit.suffix(),r.frame.map_or("document".into(),|id|format!("frame {id}"))),selected:true,primary:None,actions:vec![a,action("Clear reference",json!({"clear_reference":true}),false)]});
        }
        rows.push(ActionRow{key:json!("document"),label:if m.unit==LengthUnit::Canvas{"Document · canvas units".into()}else{format!("Document: {:.3} u / {}",m.units_per_mm*unit,m.unit.suffix())},selected:false,primary:None,actions:vec![scale_action(None,m.units_per_mm)]});
        for o in ctx.document.objects().iter().filter(|o|o.type_id==FRAME){
            let f=decode(o.schema,&o.payload)?;let editable=ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible&&!l.locked);
            let mut a=scale_action(Some(o.id),f.units_per_mm.unwrap_or(m.units_per_mm));a.enabled &=editable;
            let mut reset=action("Inherit document scale",json!({"reset_frame":o.id}),false);reset.enabled=editable&&f.units_per_mm.is_some();
            rows.push(ActionRow{key:json!(o.id),label:format!("Frame {}: {}",o.id,if m.unit==LengthUnit::Canvas||f.units_per_mm.is_none(){"inherits document".into()}else{format!("{:.3} u / {}",f.units_per_mm.unwrap_or(m.units_per_mm)*unit,m.unit.suffix())}),selected:ctx.selection.contains(&o.id),primary:Some(json!({"select":o.id})),actions:vec![a,reset]});
        }
        for (u,label) in [(LengthUnit::Canvas,"Canvas units"),(LengthUnit::Mm,"Millimeters (mm)"),(LengthUnit::Cm,"Centimeters (cm)"),(LengthUnit::M,"Meters (m)"),(LengthUnit::In,"Inches (in)")]{rows.push(ActionRow{key:json!(u),label:label.into(),selected:m.unit==u,primary:Some(json!({"unit":u})),actions:vec![]});}
        Ok(Some(RowPanel{title:format!("Calibration ({})",m.unit.suffix()),actions:vec![],rows,reorder:None}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        let mut m=ctx.document.measurement();
        if input["clear_reference"].as_bool()==Some(true){*ctx.settings=Value::Null;return Ok(());}
        if let Some(value)=input.get("reference"){
            let r:Reference=serde_json::from_value(value.clone())?;
            if !r.length().is_finite()||r.length()<=0.{return Err("invalid reference distance".into());}
            *ctx.settings=json!({"reference":r});return Ok(());
        }
        if let Some(id)=input["reset_frame"].as_u64(){let o=ctx.document.objects().iter().find(|o|o.id==id&&o.type_id==FRAME).ok_or("unknown frame")?;let mut f=decode(o.schema,&o.payload)?;f.units_per_mm=None;return ctx.document.set_payload(id,serde_json::to_value(f)?);}
        if let Some(unit)=input.get("unit"){m.unit=serde_json::from_value(unit.clone())?;return ctx.document.set_measurement(m);}
        if let Some(id)=input["select"].as_u64(){if !ctx.document.objects().iter().any(|o|o.id==id&&o.type_id==FRAME){return Err("unknown frame".into());}ctx.selection.clear();ctx.selection.insert(id);return Ok(());}
        let calibrating=input["calibrate_reference"].as_bool()==Some(true);
        let field=if calibrating{"known"}else{"scale"};
        let n=match input.get(field){Some(Value::String(s))=>s.trim().parse::<f64>()?,Some(v)=>v.as_f64().ok_or("invalid scale")?,None=>return Err("missing scale".into())};
        if !n.is_finite()||n<=0.{return Err("positive distance required".into());}
        let mm=m.unit.millimeters().ok_or("choose a physical length unit first")?;
        let (scale,frame)=if calibrating{
            let r=reference(&ctx.read())?.ok_or("no reference distance")?;(r.length()/n/mm,r.frame)
        }else{(n/mm,input["frame"].as_u64())};validate_scale(scale)?;
        if let Some(id)=frame{let o=ctx.document.objects().iter().find(|o|o.id==id&&o.type_id==FRAME).ok_or("unknown frame")?;let mut f=decode(o.schema,&o.payload)?;f.units_per_mm=Some(scale);ctx.document.set_payload(id,serde_json::to_value(f)?)?;}
        else{m.units_per_mm=scale;ctx.document.set_measurement(m)?;}
        if calibrating{*ctx.settings=Value::Null;}Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        let mut p=Presentation::default();let m=ctx.document.measurement();
        for o in ctx.document.objects().iter().filter(|o|o.type_id==FRAME&&ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible)){
            let f=decode(o.schema,&o.payload)?;let [x,y,_,_]=f.rect;let at=o.transform.apply(Point::new(x,y));
            p.label(format!("Frame {} · {:.3} u / {}",o.id,f.units_per_mm.unwrap_or(m.units_per_mm)*m.unit.millimeters().unwrap_or(1.),m.unit.suffix()),at,Point::new(0.,-1.),14.);
        }p.emit(ctx.view,m.format(m.units_per_mm,false),out);
        if let Some(r)=reference(ctx)?{draw_reference(ctx,r,out)?;}Ok(())
    }
}
fn draw_reference(ctx:&ToolRead<'_>,r:Reference,out:&mut Vec<Primitive>)->Result<()>{
    let a=r.start;let b=r.end;
    out.push(Primitive::Path{commands:vec![PathCommand::Move(a),PathCommand::Line(b)],fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:2./ctx.view.scale,opacity:1.})});
    let mut p=Presentation::default();p.distance(a,b,"",Point::new(b.y-a.y,a.x-b.x));p.emit(ctx.view,ctx.measurement_format_at(a,false)?,out);Ok(())
}
impl GestureTool for Calibration{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let(a,b)=gesture_points(samples,ctx)?;
        if (a.x-b.x).hypot(a.y-b.y)*ctx.view.scale<=3.{return Ok(None);}
        let a=ctx.snap(a,8./ctx.view.scale)?;let b=ctx.snap(b,8./ctx.view.scale)?;
        if a==b{return Ok(None);}
        let frame=ctx.measurement_region_at(a)?.map(|(id,_)|id);
        if frame.is_some_and(|id|!ctx.document.objects().iter().any(|o|o.id==id&&o.type_id==FRAME)){return Err("region calibration is owned by its provider".into());}
        Ok(Some(json!({"reference":Reference{start:a,end:b,frame}})))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let r:Reference=serde_json::from_value(input["reference"].clone())?;
        let mut p=GesturePreview::new(ctx.view);p.replace_overlay=true;draw_reference(ctx,r,&mut p.paths)?;Ok(p)
    }
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    r.add(ObjectContribution(Box::new(FrameType)))?;
    r.add(ToolContribution(Box::new(ConstructionTool(FrameType))))?;
    r.add(ToolContribution(Box::new(Calibration)))?;
    r.add(Workspace::new("phenix.geometry.calibration","Calibration",&[FRAME_TOOL,CALIBRATE]))
}
