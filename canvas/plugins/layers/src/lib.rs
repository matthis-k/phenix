use canvas_core::{Result,Tool,ToolContext,ToolContribution,ToolRead,Workspace,RowPanel,ActionRow,RowAction,TextPrompt,RowReorder};
use serde_json::{Value,json};
pub const TOOL:&str="phenix.layers.manage";
pub struct Layers;
impl Tool for Layers {
    fn id(&self)-> &'static str {TOOL}
    fn label(&self)-> &'static str {"Layers"}
    fn scenario_methods(&self)->Result<Vec<canvas_core::ScenarioMethod>>{
        Ok(["add","rename","visibility","lock","reorder","delete","activate"].into_iter().map(canvas_core::ScenarioMethod::action).collect())
    }
    fn scenarios(&self)->Result<Vec<canvas_core::ToolScenario>>{
        use canvas_core::{ScenarioStep,ToolScenario,ACTION_DEVICES};
        let command=|input|ScenarioStep::Action{tool:None,input};
        let mut out=vec![];
        for device in ACTION_DEVICES{
            for method in ["add","rename","visibility","lock","reorder","delete","activate"]{
                let mut steps=vec![command(json!({"op":"add","name":"Scenario layer"}))];
                let check:fn(&canvas_core::Editor)->Result<()>=match method{
                    "add"=>|e|{if e.document().layers().len()!=2||e.active_layer()!=1{return Err("layer not created and activated".into());}Ok(())},
                    "rename"=>{steps.push(command(json!({"op":"rename","id":1,"name":"Renamed"})));|e|{if e.document().layers()[1].name!="Renamed"{return Err("rename not applied".into());}Ok(())}},
                    "visibility"=>{steps.push(command(json!({"op":"visible","id":1,"value":false})));|e|{if e.document().layers()[1].visible||e.active_layer()==1{return Err("hidden layer stays active".into());}Ok(())}},
                    "lock"=>{steps.push(command(json!({"op":"locked","id":1,"value":true})));|e|{if !e.document().layers()[1].locked||e.active_layer()==1{return Err("locked layer stays active".into());}Ok(())}},
                    "reorder"=>{steps.push(command(json!({"op":"reorder","id":1,"target":0})));|e|{if e.document().layers()[0].id!=1{return Err("layer order unchanged".into());}Ok(())}},
                    "delete"=>{steps.push(command(json!({"op":"delete","id":1})));|e|{if e.document().layers().len()!=1||e.active_layer()!=0{return Err("layer not removed".into());}Ok(())}},
                    "activate"=>{steps.push(command(json!({"op":"active","id":0})));|e|{if e.active_layer()!=0{return Err("active layer unchanged".into());}Ok(())}},
                    _=>unreachable!()
                };
                steps.push(ScenarioStep::Check(check));
                out.push(ToolScenario{method:method.into(),device:(*device).into(),steps});
            }
        }
        Ok(out)
    }
    fn icon(&self)->Option<&'static str>{Some("M 2 8 L 12 2 L 22 8 L 12 14 Z M 2 12 L 12 18 L 22 12 M 2 16 L 12 22 L 22 16")}
    fn has_menu(&self)->bool {true}
    fn row_panel(&self,ctx:&ToolRead<'_>)->Result<Option<RowPanel>>{
        let action=|label:&str,icon:&str,input:Value,enabled:bool,selected:bool|RowAction{label:label.into(),icon:icon.into(),input,enabled,selected,text:None,confirm:None};
        let layers=ctx.document.layers();
        let mut rows=vec![];
        for l in layers.iter().rev(){
            let id=l.id;
            let mut rename=action("Rename","M 4 20 L 6 14 L 17 3 L 21 7 L 10 18 Z",json!({"op":"rename","id":id}),true,false);
            rename.text=Some(TextPrompt{key:"name".into(),initial:l.name.clone()});
            let mut delete=action("Delete layer","M 3 6 L 21 6 M 8 6 L 8 3 L 16 3 L 16 6 M 5 6 L 7 21 L 17 21 L 19 6",json!({"op":"delete","id":id}),layers.len()>1&&!l.locked,false);
            delete.confirm=Some(format!("Delete {} and its contents?",l.name));
            rows.push(ActionRow{key:json!(id),label:l.name.clone(),selected:id==ctx.active_layer,primary:if l.visible&&!l.locked{Some(json!({"op":"active","id":id}))}else{None},
                actions:vec![
                    action(if l.visible{"Hide"}else{"Show"},if l.visible{"M 2 12 Q 12 1 22 12 Q 12 23 2 12 Z M 12 8 C 17 8 17 16 12 16 C 7 16 7 8 12 8 Z"}else{"M 2 12 Q 12 1 22 12 Q 12 23 2 12 Z M 3 3 L 21 21"},json!({"op":"visible","id":id,"value":!l.visible}),true,l.visible),
                    action(if l.locked{"Unlock"}else{"Lock"},if l.locked{"M 5 10 L 19 10 L 19 21 L 5 21 Z M 8 10 L 8 6 Q 12 0 16 6 L 16 10"}else{"M 5 10 L 19 10 L 19 21 L 5 21 Z M 8 10 L 8 6 Q 12 0 16 6"},json!({"op":"locked","id":id,"value":!l.locked}),true,l.locked),
                    rename,
                    delete
                ]});
        }
        Ok(Some(RowPanel{title:"Layers".into(),actions:vec![action("Add layer","M 4 12 L 20 12 M 12 4 L 12 20",json!({"op":"add"}),true,false)],rows,reorder:Some(RowReorder{input:json!({"op":"reorder"}),source_key:"id".into(),target_key:"target".into()})}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        let op=input["op"].as_str().ok_or("missing layer operation")?;
        if op=="add"{
            let name=input["name"].as_str().map(str::to_owned).unwrap_or_else(||format!("Layer {}",ctx.document.layers().len()+1));
            let id=ctx.document.add_layer(name.clone())?;
            ctx.document.rename_layer(id,name)?;
            *ctx.active_layer=id;return Ok(());
        }
        let id=input["id"].as_u64().ok_or("missing layer id")?;
        let layer=ctx.document.layers().iter().find(|l|l.id==id).ok_or("unknown layer")?;
        match op{
            "active"=>{if layer.locked||!layer.visible{return Err("layer not editable".into());}*ctx.active_layer=id;}
            "visible"=>ctx.document.set_layer_visibility(id,input["value"].as_bool().ok_or("missing visibility")?)?,
            "locked"=>ctx.document.set_layer_locked(id,input["value"].as_bool().ok_or("missing lock state")?)?,
            "rename"=>ctx.document.rename_layer(id,input["name"].as_str().ok_or("missing name")?.into())?,
            "move"=>{let direction=input["direction"].as_i64().ok_or("missing direction")?;if direction.abs()!=1{return Err("invalid direction".into());}ctx.document.move_layer(id,direction as i32)?;},
            "reorder"=>ctx.document.reorder_layer(id,input["target"].as_u64().ok_or("missing target layer")?)?,
            "delete"=>ctx.document.remove_layer(id)?,
            _=>return Err("unknown layer operation".into())
        }
        Ok(())
    }
}
pub struct LayersPlugin;
impl phenix_plugin::PluginInstance for LayersPlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(ToolContribution(Box::new(Layers)))?;
        r.add(Workspace::new("phenix.layers.workspace","Layers",&[TOOL]))
    }
}
