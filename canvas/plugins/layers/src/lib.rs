use canvas_core::{MenuChoice,Result,Tool,ToolContext,ToolContribution,ToolMenu,ToolRead,Workspace};
use serde_json::{Value,json};
pub const TOOL:&str="phenix.layers.manage";
pub struct Layers;
impl Tool for Layers {
    fn id(&self)-> &'static str {TOOL}
    fn label(&self)-> &'static str {"Layers"}
    fn icon(&self)->Option<&'static str>{Some("M 2 8 L 12 2 L 22 8 L 12 14 Z M 2 12 L 12 18 L 22 12 M 2 16 L 12 22 L 22 16")}
    fn has_menu(&self)->bool {true}
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<ToolMenu>>{
        let mut choices=vec![MenuChoice{label:"Add layer".into(),input:json!({"op":"add"})}];
        for l in ctx.document.layers().iter().rev(){
            if l.visible&&!l.locked {
                choices.push(MenuChoice{label:format!("{} {}",if l.id==ctx.active_layer {"✓"}else{"Draw on"},l.name),input:json!({"op":"active","id":l.id})});
            }
            choices.push(MenuChoice{label:format!("{} {}",if l.visible{"Hide"}else{"Show"},l.name),input:json!({"op":"visible","id":l.id,"value":!l.visible})});
            choices.push(MenuChoice{label:format!("{} {}",if l.locked{"Unlock"}else{"Lock"},l.name),input:json!({"op":"locked","id":l.id,"value":!l.locked})});
        }
        Ok(Some(ToolMenu{title:"Layers".into(),choices}))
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
