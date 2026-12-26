use canvas_core::{Result,Tool,ToolContext,ToolContribution,ToolRead,Workspace,RowPanel,ActionRow,RowAction,TextPrompt,RowReorder};
use serde_json::{Value,json};
pub const TOOL:&str="phenix.layers.manage";
mod frames;
mod viewport;
pub use frames::FRAME_TOOL;
pub struct Layers;
impl Tool for Layers {
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::SIDEBAR_SURFACE]}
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
    fn icon(&self)->Option<&'static str>{Some("M 12 3 L 21 8 L 12 13 L 3 8 Z M 3 12 L 12 17 L 21 12 M 3 16 L 12 21 L 21 16")}
    fn has_menu(&self)->bool {true}
    fn row_panel(&self,ctx:&ToolRead<'_>)->Result<Option<RowPanel>>{
        let action=|label:&str,icon:&str,input:Value,enabled:bool,selected:bool|RowAction{label:label.into(),icon:icon.into(),input,enabled,selected,text:None,confirm:None};
        let scope=ctx.document.layer_scope(ctx.active_layer);
        let layers=ctx.document.scoped_layers(scope).collect::<Vec<_>>();
        let mut rows=vec![];
        for l in layers.iter().rev(){
            let id=l.id;
            let mut rename=action("Rename","M 4 20 L 5.2 15 L 16.2 4 Q 17.2 3 18.2 4 L 20 5.8 Q 21 6.8 20 7.8 L 9 18.8 Z M 14.7 5.5 L 18.5 9.3",json!({"op":"rename","id":id}),true,false);
            rename.text=Some(TextPrompt::line("name",l.name.clone()));
            let mut delete=action("Delete layer","M 4 6 H 20 M 9 6 V 4 H 15 V 6 M 6 6 L 7 18 Q 7 20 9 20 H 15 Q 17 20 17 18 L 18 6 M 10 9.5 V 16.5 M 14 9.5 V 16.5",json!({"op":"delete","id":id}),layers.len()>1&&!l.locked,false);
            delete.confirm=Some(format!("Delete {} and its contents?",l.name));
            rows.push(ActionRow{key:json!(id),label:l.name.clone(),selected:id==ctx.active_layer,primary:if l.visible&&!l.locked{Some(json!({"op":"active","id":id}))}else{None},
                actions:vec![
                    action(if l.visible{"Hide"}else{"Show"},if l.visible{"M 3 12 C 5 8 8 6.5 12 6.5 C 16 6.5 19 8 21 12 C 19 16 16 17.5 12 17.5 C 8 17.5 5 16 3 12 Z M 15 12 A 3 3 0 1 1 9 12 A 3 3 0 1 1 15 12 Z"}else{"M 3 12 C 4.4 9.4 6 8.1 8 7.3 M 11 6.5 C 15.5 6.2 19 8.5 21 12 C 20 14 18.5 15.3 17 16 M 14.5 17.1 C 9.2 18.4 5.1 15.9 3 12 M 4 4 L 20 20"},json!({"op":"visible","id":id,"value":!l.visible}),true,l.visible),
                    action(if l.locked{"Unlock"}else{"Lock"},if l.locked{"M 7 10 H 17 Q 19 10 19 12 V 18 Q 19 20 17 20 H 7 Q 5 20 5 18 V 12 Q 5 10 7 10 Z M 8 10 V 7 A 4 4 0 1 1 16 7 V 10 M 12 14.5 V 16"}else{"M 7 10 H 17 Q 19 10 19 12 V 18 Q 19 20 17 20 H 7 Q 5 20 5 18 V 12 Q 5 10 7 10 Z M 8 10 V 7 A 4 4 0 0 1 15.5 5 M 12 14.5 V 16"},json!({"op":"locked","id":id,"value":!l.locked}),true,l.locked),
                    rename,
                    delete
                ]});
        }
        let mut actions=vec![action("Add layer","M 4.5 12 H 19.5 M 12 4.5 V 19.5",json!({"op":"add"}),true,false),
            action("Add frame",frames::ICON,json!({"op":"add_frame"}),true,false)];
        let title=if let Some(id)=scope{
            if let Some(owner)=ctx.document.object(id){
                let name=frames::name(owner).unwrap_or("Frame");
                actions.insert(0,action("Page","M 13 5 L 6 12 L 13 19 M 6 12 H 20",json!({"op":"page"}),true,false));
                let mut rename=action("Rename frame","M 4 20 L 5.2 15 L 16.2 4 L 20 7 L 9 18.8 Z",
                    json!({"op":"rename_frame","id":id}),true,false);
                rename.text=Some(TextPrompt::line("name",name));
                actions.push(rename);
                format!("Layers · {name}")
            }else{"Layers".into()}
        }else{"Layers · Page".into()};
        Ok(Some(RowPanel{title,actions,rows,reorder:Some(RowReorder{input:json!({"op":"reorder"}),source_key:"id".into(),target_key:"target".into()})}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        let op=input["op"].as_str().ok_or("missing layer operation")?;
        if op=="add_viewport"{return viewport::create(ctx,&input);}
        if op=="retarget_viewport"{return viewport::retarget(ctx,&input);}
        let scope=ctx.document.layer_scope(*ctx.active_layer);
        if matches!(op,"add_frame"|"page"|"rename_frame"){return frames::panel_action(ctx,op,&input);}
        if op=="add"{
            let name=input["name"].as_str().map(str::to_owned).unwrap_or_else(||format!("Layer {}",ctx.document.scoped_layers(scope).count()+1));
            let id=ctx.document.add_scoped_layer(scope,name)?;
            *ctx.active_layer=id;return Ok(());
        }
        let id=input["id"].as_u64().ok_or("missing layer id")?;
        let layer=ctx.document.layer(id).filter(|l|l.frame==scope).ok_or("layer belongs to a different frame")?;
        match op{
            "active"=>{if layer.locked||!layer.visible{return Err("layer not editable".into());}*ctx.active_layer=id;}
            "visible"=>ctx.document.set_layer_visibility(id,input["value"].as_bool().ok_or("missing visibility")?)?,
            "locked"=>ctx.document.set_layer_locked(id,input["value"].as_bool().ok_or("missing lock state")?)?,
            "rename"=>ctx.document.rename_layer(id,input["name"].as_str().ok_or("missing name")?.into())?,
            "move"=>{let direction=input["direction"].as_i64().ok_or("missing direction")?;if !matches!(direction,-1|1){return Err("invalid direction".into());}ctx.document.move_layer(id,direction as i32)?;},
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
        r.add(ToolContribution(Box::new(frames::FrameTool)))?;
        r.add(canvas_core::ObjectContribution(Box::new(frames::FrameObject)))?;
        r.add(canvas_core::ObjectContribution(Box::new(viewport::ViewportObject)))?;
        r.add(Workspace::new("phenix.layers.workspace","Layers",&[TOOL,FRAME_TOOL]))?;
        r.add(canvas_core::ToolCatalog{id:"layers",tools:&[TOOL,FRAME_TOOL],pinned:&[TOOL],..Default::default()})
    }
}
