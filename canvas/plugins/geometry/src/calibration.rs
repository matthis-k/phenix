//! Measurement frames are ordinary plugin objects; calibration actions use
//! the same transactional tool and row-panel contracts as all other tools.
use canvas_core::*;
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
const FRAME:&str="phenix.geometry.measurement-frame";
const FRAME_TOOL:&str="phenix.geometry.measurement-frame-tool";
const CALIBRATE:&str="phenix.geometry.calibrate";
#[derive(Serialize,Deserialize)]
struct Frame{rect:[f64;4],units_per_mm:f64}
fn decode(s:u32,p:&Value)->Result<Frame>{
    if s!=1{return Err("unsupported frame schema".into());}
    let f:Frame=serde_json::from_value(p.clone())?;
    validate_scale(f.units_per_mm)?;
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
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{FRAME_TOOL}
    fn label(&self)->&'static str{"Measurement frame"}
    fn icon(&self)->Option<&'static str>{Some("M 3 3 L 21 3 L 21 21 L 3 21 Z M 3 8 L 7 8 M 3 13 L 7 13 M 3 18 L 7 18")}
    fn captures(&self,_:&Value)->&'static [Capture]{&[Capture::Endpoints]}
    fn capture_hint(&self,_:usize,_:&Value)->Option<&'static str>{Some("Drag the frame bounds; set scale in Calibration")}
    fn build(&self,p:&[Point],_:&Value)->Result<ObjectDraft>{let(a,b)=(p[0],p[1]);Ok(ObjectDraft::local(json!({"rect":[a.x.min(b.x),a.y.min(b.y),(a.x-b.x).abs(),(a.y-b.y).abs()],"units_per_mm":1.})))}
}
struct Calibration;
fn action(label:&str,input:Value,selected:bool)->RowAction{RowAction{label:label.into(),icon:"M 3 12 L 21 12 M 5 8 L 5 16 M 12 8 L 12 16 M 19 8 L 19 16".into(),input,enabled:true,selected,text:None,confirm:None}}
impl Tool for Calibration{
    fn id(&self)->&'static str{CALIBRATE}
    fn label(&self)->&'static str{"Calibration"}
    fn icon(&self)->Option<&'static str>{Some("M 3 6 L 21 6 L 21 18 L 3 18 Z M 7 6 L 7 12 M 12 6 L 12 10 M 17 6 L 17 12")}
    fn has_menu(&self)->bool{true}
    fn row_panel(&self,ctx:&ToolRead<'_>)->Result<Option<RowPanel>>{
        let m=ctx.document.measurement();
        let unit=m.unit.millimeters().unwrap_or(1.);
        let unit_actions=[LengthUnit::Canvas,LengthUnit::Mm,LengthUnit::Cm,LengthUnit::M,LengthUnit::In].into_iter().map(|u|action(u.suffix(),json!({"unit":u}),m.unit==u)).collect();
        let scale_action=|id:Option<u64>,scale:f64|{let mut a=action("Set units per displayed unit",json!({"frame":id}),false);a.enabled=m.unit!=LengthUnit::Canvas;a.text=Some(TextPrompt{key:"scale".into(),initial:format!("{}",scale*unit)});a};
        let mut rows=vec![ActionRow{key:json!("unit"),label:format!("Unit: {}",m.unit.suffix()),selected:false,primary:None,actions:unit_actions},
            ActionRow{key:json!("document"),label:format!("Document: {:.3} u / {}",m.units_per_mm*unit,m.unit.suffix()),selected:false,primary:None,actions:vec![scale_action(None,m.units_per_mm)]}];
        for o in ctx.document.objects().iter().filter(|o|o.type_id==FRAME){
            let f=decode(o.schema,&o.payload)?;
            let mut a=scale_action(Some(o.id),f.units_per_mm);a.enabled &=ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible&&!l.locked);
            rows.push(ActionRow{key:json!(o.id),label:format!("Frame {}: {:.3} u / {}",o.id,f.units_per_mm*unit,m.unit.suffix()),selected:ctx.selection.contains(&o.id),primary:Some(json!({"select":o.id})),actions:vec![a]});
        }
        Ok(Some(RowPanel{title:"Measurement calibration".into(),actions:vec![],rows,reorder:None}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        let mut m=ctx.document.measurement();
        if let Some(unit)=input.get("unit"){m.unit=serde_json::from_value(unit.clone())?;return ctx.document.set_measurement(m);}
        if let Some(id)=input["select"].as_u64(){if !ctx.document.objects().iter().any(|o|o.id==id&&o.type_id==FRAME){return Err("unknown frame".into());}ctx.selection.clear();ctx.selection.insert(id);return Ok(());}
        let n=match input.get("scale"){Some(Value::String(s))=>s.trim().parse::<f64>()?,Some(v)=>v.as_f64().ok_or("invalid scale")?,None=>return Err("missing scale".into())};
        let scale=n/m.unit.millimeters().ok_or("choose a physical length unit first")?;validate_scale(scale)?;
        if let Some(id)=input["frame"].as_u64(){let o=ctx.document.objects().iter().find(|o|o.id==id&&o.type_id==FRAME).ok_or("unknown frame")?;let mut f=decode(o.schema,&o.payload)?;f.units_per_mm=scale;ctx.document.set_payload(id,serde_json::to_value(f)?)}
        else{m.units_per_mm=scale;ctx.document.set_measurement(m)}
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        let mut p=Presentation::default();let m=ctx.document.measurement();
        for o in ctx.document.objects().iter().filter(|o|o.type_id==FRAME&&ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible)){
            let f=decode(o.schema,&o.payload)?;let [x,y,_,_]=f.rect;let at=o.transform.apply(Point::new(x,y));
            p.label(format!("Frame {} · {:.3} u / {}",o.id,f.units_per_mm*m.unit.millimeters().unwrap_or(1.),m.unit.suffix()),at,Point::new(0.,-1.),14.);
        }p.emit(ctx.view,m.format(m.units_per_mm,false),out);Ok(())
    }
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    r.add(ObjectContribution(Box::new(FrameType)))?;
    r.add(ToolContribution(Box::new(ConstructionTool(FrameType))))?;
    r.add(ToolContribution(Box::new(Calibration)))?;
    r.add(Workspace::new("phenix.geometry.calibration","Calibration",&[FRAME_TOOL,CALIBRATE]))
}
