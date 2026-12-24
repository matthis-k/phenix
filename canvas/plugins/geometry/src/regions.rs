//! Plugin-owned interaction and appearance for derived construction paths.
//! The core owns arrangement mathematics and associative reconciliation.
use canvas_core::*;
use super::fill_paint;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::collections::BTreeSet;
use kurbo::{BezPath,Shape};
pub const SEGMENT_TOOL:&str="phenix.geometry.construct.segment";
pub const AREA_TOOL:&str="phenix.geometry.construct.area";
pub const FILL_TOOL:&str="phenix.geometry.fill";
pub const OUTLINE_TOOL:&str="phenix.geometry.outline";
const SEGMENT:&str="phenix.geometry.guide.segment";
const AREA:&str="phenix.geometry.guide.area";
const FILL:&str="phenix.geometry.fill";
const OUTLINE:&str="phenix.geometry.outline";
#[derive(Clone,Copy,PartialEq,Eq)]
enum Kind{Segment,Area,Fill,Outline}
impl Kind{
    fn reference(self)->bool{matches!(self,Self::Segment|Self::Area)}
    fn filled(self)->bool{self==Self::Fill}
    fn object(self)->&'static str{match self{Self::Segment=>SEGMENT,Self::Area=>AREA,Self::Fill=>FILL,Self::Outline=>OUTLINE}}
    fn tool(self)->&'static str{match self{Self::Segment=>SEGMENT_TOOL,Self::Area=>AREA_TOOL,Self::Fill=>FILL_TOOL,Self::Outline=>OUTLINE_TOOL}}
    fn label(self)->&'static str{match self{Self::Segment=>"Curve segments",Self::Area=>"Area segments",Self::Fill=>"Fill",Self::Outline=>"Outline"}}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct Payload{
    paths:Vec<Vec<PathCommand>>,color:[u8;3],width:f64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    paint:Option<PathPaint>,
}
fn closed_paths(paths:&[Vec<PathCommand>])->bool{
    !paths.is_empty()&&paths.iter().all(|p|{
        matches!(p.first(),Some(PathCommand::Move(_)))&&matches!(p.last(),Some(PathCommand::Close))&&
        p.len()>=4&&!p[1..p.len()-1].iter().any(|c|matches!(c,PathCommand::Move(_)|PathCommand::Close))
    })
}
fn decode(s:u32,v:&Value,kind:Kind)->Result<Payload>{
    if s!=1{return Err("unsupported region schema".into());}
    let p:Payload=serde_json::from_value(v.clone())?;
    if p.paths.is_empty()||!p.width.is_finite()||p.width<=0.||p.paths.iter().any(|path|{
        !matches!(path.first(),Some(PathCommand::Move(_)))||path.len()<2||path.iter().any(|c|{
            let finite=|p:&Point|p.x.is_finite()&&p.y.is_finite();
            match c{PathCommand::Move(p)|PathCommand::Line(p)=>!finite(p),PathCommand::Cubic(a,b,c)=>!finite(a)||!finite(b)||!finite(c),PathCommand::Close=>false}
        })
    }){return Err("invalid region paths".into());}
    if matches!(kind,Kind::Area|Kind::Fill)&&!closed_paths(&p.paths){return Err("area requires closed paths".into());}
    if let Some(paint)=&p.paint{
        if !kind.filled()||!fill_paint::valid(paint){return Err("invalid fill paint".into());}
    }
    Ok(p)
}
fn paint(p:&Payload,kind:Kind)->Primitive{
    let [r,g,b]=p.color;
    if let Some(paint)=p.paint.clone(){
        let local=match fill_paint::Bounds::of(&p.paths){
            Some(bounds)=>bounds.denormalize(paint),
            None=>PathPaint::Solid{rgba:paint.fallback()},
        };
        return Primitive::PaintedPath{commands:p.paths.iter().flatten().cloned().collect(),paint:local};
    }
    Primitive::Path{commands:p.paths.iter().flatten().cloned().collect(),fill:kind.filled().then_some(Color(r,g,b)),
        stroke:(!kind.filled()).then_some(Stroke{color:Color(r,g,b),width:p.width,opacity:1.})}
}
struct Provider(Kind);
impl ObjectType for Provider{
    fn id(&self)->&'static str{self.0.object()}
    fn validate(&self,s:u32,v:&Value)->Result<()>{decode(s,v,self.0).map(|_|())}
    fn reference_only(&self)->bool{self.0.reference()}
    fn erasable(&self)->bool{self.0.filled()}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{
        if !self.0.reference(){out.push(paint(&decode(s,v,self.0)?,self.0));}Ok(())
    }
    fn reference_paths(&self,s:u32,v:&Value)->Result<Option<Vec<Primitive>>>{
        if self.0.reference(){Ok(Some(vec![paint(&decode(s,v,self.0)?,self.0)]))}else{Ok(None)}
    }
    fn source_paths(&self,s:u32,v:&Value)->Result<Option<Vec<Vec<PathCommand>>>>{Ok(Some(decode(s,v,self.0)?.paths))}
    fn apply_source_paths(&self,s:u32,v:&Value,paths:&[Vec<PathCommand>])->Result<Option<Value>>{
        let mut p=decode(s,v,self.0)?;p.paths=paths.to_vec();
        let value=serde_json::to_value(p)?;self.validate(s,&value)?;Ok(Some(value))
    }
}
struct RegionTool(Kind);
impl RegionTool{
    fn params(&self)->Vec<Parameter>{
        if self.0.filled(){return fill_paint::parameters();}
        if self.0.reference(){
            vec![Parameter::choice("operation","Selection",json!("replace"),vec![("Replace",json!("replace")),("Add",json!("add")),("Subtract",json!("subtract")),("Toggle",json!("toggle"))])]
        }else{
            let mut p=vec![Parameter::color("color","Color",[36,107,93])];
            if self.0==Kind::Outline{p.push(Parameter::number("width","Width",2.,0.25,40.,&[1.,2.,4.,8.]));}p
        }
    }
    fn style(&self,ctx:&ToolRead<'_>,paths:Vec<Vec<PathCommand>>)->Result<Payload>{
        let s=resolve_parameters(&self.params(),ctx.settings)?;
        let color=if self.0.reference(){[70,140,230]}else{serde_json::from_value(s["color"].clone())?};
        let mut paint=self.0.filled().then(||fill_paint::new_paint(&s)).flatten();
        fill_paint::place_defaults(&mut paint,&paths);
        Ok(Payload{paths,color,width:s["width"].as_f64().unwrap_or(2.),paint})
    }
    fn selected_fill<'a>(&self,ctx:&ToolRead<'a>)->Result<Option<(&'a Object,Payload)>>{
        if !self.0.filled()||ctx.selection.len()!=1{return Ok(None);}
        let Some(o)=ctx.selection.first().and_then(|id|ctx.document.editable_object(*id)) else{return Ok(None);};
        if o.type_id!=FILL||o.geometry_unavailable{return Ok(None);}
        Ok(Some((o,decode(o.schema,&o.payload,self.0)?)))
    }
    fn active_pin(ctx:&ToolRead<'_>,id:u64)->usize{
        ctx.control_state.get(&id).and_then(|v|v["fill_pin"].as_u64()).unwrap_or(0) as usize
    }
    fn explicit_paint(&self,input:&Value,p:&mut Payload)->Result<()> {
        if self.0.filled(){
            if let Some(value)=input.get("paint"){
                p.paint=serde_json::from_value(value.clone())?;
                if let Some(paint)=&p.paint{
                    if !fill_paint::valid(paint){return Err("invalid fill paint".into());}
                }
            }
        }
        Ok(())
    }
    fn selected_region(&self,ctx:&ToolRead<'_>)->Option<u64>{
        if self.0.filled()||ctx.selection.len()!=1{return None;}
        let id=*ctx.selection.first()?;
        let o=ctx.document.editable_object(id)?;
        (o.type_id==self.0.object()&&o.region_source.is_some()).then_some(id)
    }
    fn selected_source(&self,ctx:&ToolRead<'_>)->Result<Option<u64>>{
        if self.0.reference()||ctx.selection.len()!=1{return Ok(None);}
        let id=*ctx.selection.first().unwrap();
        // The selected paint is the completed result, not a reason to
        // offer another Confirm and create a coincident paint chain.
        if ctx.document.object(id).is_some_and(|o|o.type_id==self.0.object()){return Ok(None);}
        let Some((source,paths))=ctx.finite_path_source(id)?else{return Ok(None);};
        if self.0.filled()&&!closed_paths(&paths){return Ok(None);}
        Ok(Some(source))
    }
    /// Fill can depend directly on a picked arrangement or consume the
    /// already-extracted Area. Keep that relationship intact; both refer
    /// to the same face set for duplicate detection.
    fn covered_region<'a>(ctx:&ToolRead<'a>,fill:&'a Object)->Option<&'a RegionRelation>{
        fill.region_source.as_ref().or_else(||fill.path_source.and_then(|id|
            ctx.document.object(id).filter(|o|o.type_id==AREA&&!o.geometry_unavailable)?.region_source.as_ref()))
    }
    fn operation(ctx:&ToolRead<'_>)->RegionSelectionMode{
        match ctx.settings["operation"].as_str(){Some("add")=>RegionSelectionMode::Add,Some("subtract")=>RegionSelectionMode::Subtract,
            Some("toggle")=>RegionSelectionMode::Toggle,_=>RegionSelectionMode::Replace}
    }
    fn arrangement(&self,ctx:&ToolRead<'_>)->Result<Arrangement>{
        let error=0.15/ctx.view.scale;
        let mut bounds=ctx.view.document_bounds(ctx.screen_extent);
        let edit=self.selected_region(ctx);
        let mut excluded=BTreeSet::new();
        if let Some(id)=edit{
            excluded.insert(id);
            if Self::operation(ctx)!=RegionSelectionMode::Replace{
                // Membership recovery needs the previous boundary as
                // well as the new gesture scope, even after camera pans.
                let old=ctx.source_path_bounds_world(id)?.ok_or("selected region has no finite bounds")?;
                bounds=[bounds[0].min(old[0]),bounds[1].min(old[1]),bounds[2].max(old[2]),bounds[3].max(old[3])];
            }
        }
        let pad=64./ctx.view.scale;
        bounds=[bounds[0]-pad,bounds[1]-pad,bounds[2]+pad,bounds[3]+pad];
        ctx.construction_arrangement(bounds,error,&excluded)
    }
    fn pick(&self,ctx:&ToolRead<'_>,hits:BTreeSet<usize>,arrangement:&Arrangement)->Result<Option<Value>>{
        let error=0.15/ctx.view.scale;
        let edit=self.selected_region(ctx);
        let operation=Self::operation(ctx);
        let prior=edit.and_then(|id|ctx.document.object(id)).and_then(|o|o.region_source.as_ref());
        let segments=self.0==Kind::Segment||self.0==Kind::Outline;
        if hits.is_empty(){return Ok(None);}
        let mut selected=if operation==RegionSelectionMode::Replace{BTreeSet::new()}else if let Some(prior)=prior{
            if segments{arrangement.relation_edges(prior)}else{arrangement.relation_faces(prior)?}
        }else{BTreeSet::new()};
        apply_region_selection(&mut selected,&hits,operation);
        if selected.is_empty(){
            return Ok(edit.map(|id|json!({"remove":id})));
        }
        let relation=if segments{ctx.arrangement_segment_relation(arrangement,&selected,error)?}
            else{ctx.arrangement_area_relation(arrangement,&selected,error)?};
        if self.0.filled()&&!relation.is_fillable(){return Err("fill requires a closed region".into());}
        let mut relation=relation;
        if self.0.filled(){
            let mut last_hit=None;
            let source_ids:BTreeSet<_>=relation.sources().collect();
            for object in ctx.document.objects().iter().rev().filter(|o|o.layer==ctx.active_layer&&o.type_id==FILL&&!o.geometry_unavailable){
                let Some(prior)=Self::covered_region(ctx,object).filter(|r|r.sources().any(|id|source_ids.contains(&id)))else{continue;};
                if prior.paths==relation.paths{return Ok(Some(json!({"select_fill":object.id})));}
                // A previously filled sweep may cover only some of the
                // newly visited faces. Preserve those and create only the
                // remaining face(s); no duplicate translucent paint.
                if let Ok(covered)=arrangement.relation_faces(prior){
                    if !selected.is_disjoint(&covered){
                        selected=selected.difference(&covered).copied().collect();
                        last_hit.get_or_insert(object.id);
                        if selected.is_empty(){return Ok(Some(json!({"select_fill":last_hit})));}
                    }
                }
            }
            if last_hit.is_some(){relation=ctx.arrangement_area_relation(arrangement,&selected,error)?;}
        }
        Ok(Some(json!({"relation":relation,"edit":edit})))
    }
}
impl Tool for RegionTool{
    fn authoring_context(&self)->Option<canvas_core::AuthoringContext>{
        Some(if self.0.reference(){canvas_core::AuthoringContext::Construction}else{canvas_core::AuthoringContext::Artwork})
    }
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn id(&self)->&'static str{self.0.tool()}
    fn label(&self)->&'static str{self.0.label()}
    fn icon(&self)->Option<&'static str>{Some(match self.0{
        Kind::Segment=>"M 7.5 16.5 L 16.5 7.5 M 7.4 18 A 1.4 1.4 0 1 1 4.6 18 A 1.4 1.4 0 1 1 7.4 18 Z M 19.4 6 A 1.4 1.4 0 1 1 16.6 6 A 1.4 1.4 0 1 1 19.4 6 Z",
        Kind::Area=>"M 5.5 4 H 18.5 Q 20 4 20 5.5 V 18.5 Q 20 20 18.5 20 H 5.5 Q 4 20 4 18.5 V 5.5 Q 4 4 5.5 4 Z M 12 4 V 20 M 4 12 H 20 M 7 8 L 8.5 9.5 L 10 7",
        Kind::Fill=>"M 4.5 12.5 L 11.5 5.5 L 18.5 12.5 L 12.8 18.2 Q 11.5 19.5 10.2 18.2 Z M 4.5 12.5 H 18.5 M 10 4 L 15 9 M 21 15 Q 17.5 19.5 21 19.5 Q 24.5 19.5 21 15",
        Kind::Outline=>"M 6 4.5 H 18 Q 20 4.5 20 6.5 V 17.5 Q 20 19.5 18 19.5 H 6 Q 4 19.5 4 17.5 V 6.5 Q 4 4.5 6 4.5 Z M 8 8 H 16 V 16 H 8 Z",
    })}
    fn group(&self)->Option<ToolGroup>{Some(if self.0.reference(){ToolGroup{id:"canvas.construction.references",label:"Construction guides"}}else{ToolGroup{id:"phenix.geometry.shapes",label:"Shapes"}})}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{
        let mut methods=vec![ScenarioMethod::pointer("gesture")];
        if matches!(self.0,Kind::Area|Kind::Fill){methods.push(ScenarioMethod::pointer("tangent-circle"));}
        Ok(methods)
    }
    fn scenarios(&self)->Result<Vec<ToolScenario>>{
        let mut cases:Vec<_>=POINTER_DEVICES.iter().map(|device|region_scenario(self.0,device)).collect();
        if matches!(self.0,Kind::Area|Kind::Fill){
            cases.extend(POINTER_DEVICES.iter().map(|device|tangent_circle_scenario(self.0,device)));
        }
        Ok(cases)
    }
    fn touch_target(&self,_:&ToolRead<'_>,_:Point)->Result<bool>{Ok(true)}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{
        let settings=if let Some((o,p))=self.selected_fill(ctx)?{
            fill_paint::settings_values(ctx.settings,p.paint.as_ref(),p.color,Self::active_pin(ctx,o.id))
        }else{ctx.settings.clone()};
        let mut panel=ParameterPanel::new(self.params(),&settings)?;
        if self.0.filled(){
            if let Some(panel)=&mut panel{
                match panel.values["fill_mode"].as_str(){
                    Some("solid"|"pins")=>panel.parameters.retain(|p|p.key!="color_end"&&p.key!="opacity_end"),
                    _=>{}
                }
                if panel.values["fill_mode"]=="pins"{
                    for p in &mut panel.parameters{
                        if p.key=="color"{p.label="Selected pin color";}
                        if p.key=="opacity"{p.label="Selected pin opacity";}
                    }
                }
            }
        }
        Ok(panel)
    }
    fn validate_gesture_settings(&self,ctx:&ToolRead<'_>,patch:&Value)->Result<()>{
        update_parameter_overrides(&self.params(),ctx.settings,patch)?;Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        ctx.reference_overlay(out)?;
        if let Some((o,p))=self.selected_fill(ctx)?{
            if let (Some(paint),Some(bounds))=(&p.paint,fill_paint::Bounds::of(&p.paths)){
                fill_paint::overlay(paint,bounds,o.transform,ctx.view,Self::active_pin(ctx,o.id),out);
            }
        }
        if let Some(id)=self.selected_region(ctx){
            if let Some(paths)=ctx.source_paths_world(id)?{
                out.push(Primitive::Path{commands:paths.into_iter().flatten().collect(),fill:None,
                    stroke:Some(Stroke{color:ctx.construction_accent(),width:3./ctx.view.scale,opacity:1.})});
            }
        }
        Ok(())
    }
    fn interaction_status(&self,ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        let source=self.selected_source(ctx)?;
        let selected=self.selected_fill(ctx)?;
        let edit=selected.as_ref().and_then(|(o,p)|p.paint.as_ref().filter(|paint|!matches!(paint,PathPaint::Solid{..})).map(|_|o.id));
        let pins=selected.as_ref().and_then(|(o,p)|{
            let Some(PathPaint::Pins{pins})=p.paint.as_ref()else{return None;};
            Some((o.id,Self::active_pin(ctx,o.id).min(pins.len()-1),pins.len()))
        });
        let hint=match self.0{
            Kind::Area=>"Tap or sweep through enclosed areas".into(),Kind::Segment=>"Trace along construction guides".into(),
            Kind::Outline=>"Trace guides or outline selected geometry".into(),
            Kind::Fill if source.is_some() =>"Confirm to fill the selected outline, or tap an enclosed area".into(),
            Kind::Fill if pins.is_some() =>format!("Pin {} selected · Tap to add, drag to move",pins.unwrap().1+1),
            Kind::Fill if edit.is_some() =>"Drag the gradient handles, or tap another area to fill it".into(),
            Kind::Fill=>"Tap inside a closed ink stroke, or tap or sweep through enclosed guides".into(),
        };
        Ok(Some(InteractionStatus{hint,pending:source.is_some(),cancel:None,back:None,
            confirm:source.map(|id|json!({"source":id})),
            accept_adjustment:edit.map(|id|json!({"finish_fill":true,"id":id})),
            secondary:pins.filter(|(_,_,count)|*count>1).map(|(id,pin,_)|
                MenuChoice{label:"Remove pin".into(),input:json!({"edit_paint":id,"remove_pin":pin})}),
        }))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(patch)=input.get("settings"){
            let params=self.params();
            if let Some((o,mut p))=self.selected_fill(&ctx.read())?{
                let id=o.id;
                let active=Self::active_pin(&ctx.read(),id);
                let current=fill_paint::settings_values(ctx.settings,p.paint.as_ref(),p.color,active);
                let values=update_parameter_overrides(&params,&current,patch)?;
                let changed=patch.get("fill_mode").is_some()&&values["fill_mode"].as_str()!=Some(fill_paint::mode(p.paint.as_ref()));
                (p.paint,p.color)=fill_paint::edit_colors(p.paint,p.color,active,patch,&values);
                if changed{fill_paint::place_defaults(&mut p.paint,&p.paths);}
                ctx.document.set_payload(id,serde_json::to_value(p)?)?;
            }
            *ctx.settings=update_parameter_overrides(&params,ctx.settings,patch)?;return Ok(());
        }
        if self.0.filled(){
            if let Some(id)=input["select_fill"].as_u64(){
                let Some(o)=ctx.document.editable_object(id)else{return Err("fill no longer available".into());};
                if o.type_id!=FILL||o.geometry_unavailable{return Err("fill no longer available".into());}
                *ctx.selection=BTreeSet::from([id]);return Ok(());
            }
            if input["finish_fill"]==true{
                if let Some(id)=self.selected_fill(&ctx.read())?.map(|(o,_)|o.id){ctx.control_state.remove(&id);}
                ctx.selection.clear();return Ok(());
            }
            if let Some(id)=input["edit_paint"].as_u64(){
                let Some((o,mut p))=self.selected_fill(&ctx.read())?else{return Err("fill not selected".into());};
                if o.id!=id{return Err("fill edit target changed".into());}
                if let Some(pin)=input["remove_pin"].as_u64(){
                    let Some(PathPaint::Pins{pins})=&mut p.paint else{return Ok(());};
                    if pins.len()>1 && (pin as usize)<pins.len(){
                        pins.remove(pin as usize);
                        ctx.control_state.insert(id,json!({"fill_pin":(pin as usize).min(pins.len()-1)}));
                        ctx.document.set_payload(id,serde_json::to_value(p)?)?;
                    }
                } else {
                    if input.get("paint").is_some(){
                        self.explicit_paint(&input,&mut p)?;
                        ctx.document.set_payload(id,serde_json::to_value(p)?)?;
                    }
                    if let Some(pin)=input["fill_pin"].as_u64(){ctx.control_state.insert(id,json!({"fill_pin":pin}));}
                }
                return Ok(());
            }
        }
        if let Some(id)=input["ink_boundary"].as_u64(){
            if !self.0.filled(){return Err("only Fill can paint an ink contour".into());}
            let at:Point=serde_json::from_value(input["ink_at"].clone())?;
            let Some((picked,paths))=self.ink_boundary(&ctx.read(),at)?else{return Ok(());};
            if id!=picked{return Err("ink fill boundary changed".into());}
            if let Some(existing)=self.existing_ink_fill(&ctx.read(),&paths)?{
                *ctx.selection=BTreeSet::from([existing]);return Ok(());
            }
            let p=self.style(&ctx.read(),paths)?;
            let id=ctx.document.insert_below(id,ctx.layer,FILL,1,serde_json::to_value(p)?)?;
            *ctx.selection=BTreeSet::from([id]);return Ok(());
        }
        let source=if input["selected_source"]==true{
            Some(self.selected_source(&ctx.read())?.ok_or("no eligible selected source")?)
        }else{input["source"].as_u64()};
        if let Some(id)=source{
            if self.0.reference(){return Err("reference tool cannot paint a source".into());}
            let (id,paths)=ctx.read().finite_path_source(id)?.ok_or("source has no paths")?;
            if ctx.document.object(id).is_some_and(|o|o.type_id==self.0.object()){return Ok(());}
            if self.0.filled()&&!closed_paths(&paths){return Err("fill requires closed paths".into());}
            let read=ctx.read();
            let area=ctx.document.object(id).filter(|o|self.0.filled()&&o.type_id==AREA)
                .and_then(|o|o.region_source.as_ref());
            if let Some(existing)=ctx.document.objects().iter().rev().find(|o|
                o.layer==ctx.layer&&o.type_id==self.0.object()&&!o.geometry_unavailable&&
                (o.path_source==Some(id)||area.is_some_and(|a|Self::covered_region(&read,o).is_some_and(|r|r.paths==a.paths)))){
                *ctx.selection=BTreeSet::from([existing.id]);return Ok(());
            }
            let mut p=self.style(&ctx.read(),paths)?;self.explicit_paint(&input,&mut p)?;
            let payload=serde_json::to_value(p)?;
            let created=ctx.document.insert(ctx.layer,self.0.object(),1,payload)?;
            ctx.document.bind_path_source(created,id)?;
            *ctx.selection=BTreeSet::from([created]);return Ok(());
        }
        if let Some(id)=input["remove"].as_u64(){
            if self.selected_region(&ctx.read())!=Some(id){return Err("region edit target changed".into());}
            ctx.document.remove(id)?;ctx.selection.clear();return Ok(());
        }
        let relation:RegionRelation=serde_json::from_value(input["relation"].clone())?;
        let paths=ctx.read().materialize_region(&relation)?;
        if self.0.filled(){
            if let Some(existing)=ctx.document.objects().iter().rev().find(|o|o.layer==ctx.layer&&o.type_id==FILL&&
                !o.geometry_unavailable&&Self::covered_region(&ctx.read(),o).is_some_and(|prior|prior.paths==relation.paths)){
                *ctx.selection=BTreeSet::from([existing.id]);return Ok(());
            }
        }
        let mut p=self.style(&ctx.read(),paths)?;self.explicit_paint(&input,&mut p)?;
        let payload=serde_json::to_value(p)?;
        let id=if let Some(id)=input["edit"].as_u64(){
            if self.selected_region(&ctx.read())!=Some(id){return Err("region edit target changed".into());}
            // Materialized paths in the receiver's actual local coordinates
            // are refreshed by transaction reconciliation.
            ctx.document.set_payload(id,payload)?;id
        }else{ctx.document.insert(ctx.layer,self.0.object(),1,payload)?};
        ctx.document.bind_region_source(id,relation)?;
        *ctx.selection=BTreeSet::from([id]);Ok(())
    }
}
#[derive(Clone)]
struct RegionGesture{
    arrangement:std::sync::Arc<Arrangement>,
    // Area sweeps accumulate a set of visited interiors. Unlike the
    // connected curve trace, earlier hits cannot change with new samples.
    area_hits:BTreeSet<usize>,
    sample_count:usize,
}
impl RegionTool{
    fn gesture_arrangement(&self,ctx:&ToolRead<'_>,previous:Option<&PreviewHistory>)->Result<RegionGesture>{
        // Core only supplies history for an unchanged document/viewport
        // and the exact prefix of this gesture. Never cache across gestures.
        if let Some(state)=previous.and_then(|h|h.state.as_ref()).and_then(|s|s.get::<RegionGesture>()){
            return Ok(state.clone());
        }
        Ok(RegionGesture{arrangement:std::sync::Arc::new(self.arrangement(ctx)?),area_hits:BTreeSet::new(),sample_count:0})
    }
    fn pick_samples(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],state:&mut RegionGesture)->Result<Option<Value>>{
        if samples.is_empty(){return Ok(None);}
        let hits=if matches!(self.0,Kind::Segment|Kind::Outline){
            // Viterbi tracing can revise the earlier route; do not cache
            // its provisional hits as if they were final area membership.
            let stroke:Vec<_>=samples.iter().map(|s|ctx.view.to_document(s.position)).collect();
            trace_curve_segments(&state.arrangement.edges,&stroke,ctx.control_tolerance(8.))?.into_iter().collect()
        }else{
            if state.sample_count>samples.len(){state.sample_count=0;state.area_hits.clear();}
            if state.sample_count<samples.len(){
                // Include the last old point to retain the bridge from the
                // cached prefix to the first newly delivered observation.
                let from=state.sample_count.saturating_sub(1);
                let suffix:Vec<_>=samples[from..].iter().map(|s|ctx.view.to_document(s.position)).collect();
                state.area_hits.extend(trace_area_faces(&state.arrangement.faces,&suffix)?);
                state.sample_count=samples.len();
            }
            state.area_hits.clone()
        };
        self.pick(ctx,hits,&state.arrangement)
    }
}
impl RegionTool{
    fn paint_input(&self,ctx:&ToolRead<'_>,samples:&[PointerSample])->Result<Option<Value>>{
        let Some((o,p))=self.selected_fill(ctx)?else{return Ok(None);};
        let Some(paint)=p.paint.as_ref()else{return Ok(None);};
        let Some(bounds)=fill_paint::Bounds::of(&p.paths)else{return Ok(None);};
        let Some(inv)=o.transform.inverse()else{return Ok(None);};
        let (Some(first),Some(last))=(samples.first(),samples.last())else{return Ok(None);};
        let start=ctx.view.to_document(first.position);
        let end=ctx.view.to_document(last.position);
        let hit=fill_paint::at(paint,bounds,o.transform,start,ctx.control_tolerance(11.));
        let within=|q|->Result<bool>{Ok(!ctx.hits_along_where(&[q],ctx.control_tolerance(3.),|candidate|candidate.id==o.id)?.is_empty())};
        let short=samples.iter().all(|s|(first.position.x-s.position.x).hypot(first.position.y-s.position.y)<=4.);
        if let Some(key)=hit {
            let mut input=json!({"edit_paint":o.id});
            if matches!(paint,PathPaint::Pins{..}){input["fill_pin"]=json!(key);}
            // Avoid snapping the handle to the pointer merely because its
            // hit disk was touched. Preserve the actual grab offset.
            if !short{
                let a=inv.apply(start);let b=inv.apply(end);
                if let Some(at)=fill_paint::handle_point(paint,bounds,key){
                    let pos=Point::new(at.x+b.x-a.x,at.y+b.y-a.y);
                    let world=o.transform.apply(pos);
                    let next=if matches!(paint,PathPaint::Pins{..}){
                        if let Some(vertex)=fill_paint::snap_pin(&p.paths,o.transform,world,ctx.control_tolerance(7.)){Some(vertex)}
                        else if within(world)?{Some(pos)}else{None}
                    }else{Some(pos)};
                    if let Some(after)=next.and_then(|pos|fill_paint::drag(paint,bounds,key,pos)){
                        input["paint"]=serde_json::to_value(after)?;
                    }
                }
            }
            return Ok(Some(input));
        }
        if let PathPaint::Pins{pins}=paint{
            if short&&pins.len()<PathPaint::MAX_PINS{
                let at=if let Some(vertex)=fill_paint::snap_pin(&p.paths,o.transform,end,ctx.control_tolerance(7.)){Some(vertex)}
                    else if within(end)?{Some(inv.apply(end))}else{None};
                if let Some(at)=at{
                    let mut pins=pins.clone();
                    let rgba=pins[Self::active_pin(ctx,o.id).min(pins.len()-1)].rgba;
                    pins.push(ColorPin{point:bounds.normalize(at),rgba});
                    return Ok(Some(json!({"edit_paint":o.id,"fill_pin":pins.len()-1,"paint":PathPaint::Pins{pins}})));
                }
            }
        }
        Ok(None)
    }
    fn ink_boundary(&self,ctx:&ToolRead<'_>,at:Point)->Result<Option<(u64,Vec<Vec<PathCommand>>)>>{
        let mut best:Option<(f64,u64,Vec<PathCommand>)>=None;
        for (id,commands) in ctx.closed_paint_boundaries(at)?{
            let mut path=BezPath::new();
            for c in &commands{
                match *c{PathCommand::Move(p)=>path.move_to(p),PathCommand::Line(p)=>path.line_to(p),
                    PathCommand::Cubic(a,b,c)=>path.curve_to(a,b,c),PathCommand::Close=>path.close_path()}
            }
            let area=path.area().abs();
            // Bounding boxes alone confuse overlapping loops. Use the same
            // winding rule as the painted path and prefer the innermost
            // candidate, retaining front-to-back order for equal contours.
            if !area.is_finite()||area<=1e-8||path.winding(at)==0{continue;}
            if best.as_ref().is_none_or(|(size,_,_)|area<*size){best=Some((area,id,commands));}
        }
        Ok(best.map(|(_,id,commands)|(id,vec![commands])))
    }
    fn existing_ink_fill(&self,ctx:&ToolRead<'_>,paths:&[Vec<PathCommand>])->Result<Option<u64>>{
        for o in ctx.document.objects().iter().rev().filter(|o|o.layer==ctx.active_layer&&o.type_id==FILL
            &&o.path_source.is_none()&&o.region_source.is_none()&&o.transform==Transform::default()&&!o.geometry_unavailable){
            if decode(o.schema,&o.payload,Kind::Fill)?.paths==paths{return Ok(Some(o.id));}
        }
        Ok(None)
    }
    fn ink_input(&self,ctx:&ToolRead<'_>,samples:&[PointerSample])->Result<Option<Value>>{
        if !self.0.filled(){return Ok(None);}
        let Some(first)=samples.first()else{return Ok(None);};
        if samples.iter().any(|s|(s.position-first.position).hypot()>4.){return Ok(None);}
        let at=ctx.view.to_document(first.position);
        if let Some((id,paths))=self.ink_boundary(ctx,at)?{
            if let Some(fill)=self.existing_ink_fill(ctx,&paths)?{return Ok(Some(json!({"select_fill":fill})));}
            return Ok(Some(json!({"ink_boundary":id,"ink_at":at})));
        }
        Ok(None)
    }
    fn non_region_input(&self,ctx:&ToolRead<'_>,samples:&[PointerSample])->Result<Option<Value>>{
        if !self.0.filled(){return Ok(None);}
        let (Some(first),Some(last))=(samples.first(),samples.last())else{return Ok(None);};
        if samples.iter().any(|s|(first.position.x-s.position.x).hypot(first.position.y-s.position.y)>4.){return Ok(None);}
        let p=ctx.view.to_document(last.position);
        if let Some(id)=ctx.hits_along_where(&[p],0.,|o|o.type_id==FILL)?.first(){
            return Ok(Some(json!({"select_fill":id})));
        }
        Ok(self.selected_fill(ctx)?.map(|_|json!({"finish_fill":true})))
    }
}
impl GestureTool for RegionTool{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        self.commit_input(samples,ctx,None)
    }
    fn commit_input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>,previous:Option<&PreviewHistory>)->Result<Option<Value>>{
        if let Some(input)=self.paint_input(ctx,samples)?{return Ok(Some(input));}
        if let Some(input)=self.ink_input(ctx,samples)?{return Ok(Some(input));}
        let mut state=self.gesture_arrangement(ctx,previous)?;
        if let Some(input)=self.pick_samples(ctx,samples,&mut state)?{return Ok(Some(input));}
        self.non_region_input(ctx,samples)
    }
    fn preview_samples(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&PreviewHistory>)->Result<GesturePreview>{
        if let Some(input)=self.paint_input(ctx,samples)?{return self.preview(ctx,&input);}
        if let Some(input)=self.ink_input(ctx,samples)?{return self.preview(ctx,&input);}
        let mut state=self.gesture_arrangement(ctx,previous)?;
        let mut preview=match self.pick_samples(ctx,samples,&mut state)?{
            Some(input)=>self.preview(ctx,&input)?,None=>GesturePreview::new(ctx.view)
        };
        preview.state=Some(PreviewState::new(state));
        Ok(preview)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        if self.0.filled(){
            if input["select_fill"].is_u64()||input["finish_fill"]==true{return Ok(GesturePreview::new(ctx.view));}
            if let Some(id)=input["ink_boundary"].as_u64(){
                let at:Point=serde_json::from_value(input["ink_at"].clone())?;
                let mut preview=GesturePreview::new(ctx.view);
                if let Some((_,paths))=self.ink_boundary(ctx,at)?.filter(|(picked,_)|*picked==id){
                    // Preview a boundary cue rather than overpainting the
                    // ink outline (the finished pigment sits underneath).
                    preview.paths.push(Primitive::Path{commands:paths.into_iter().flatten().collect(),fill:None,
                        stroke:Some(Stroke{color:ctx.construction_accent(),width:1.5/ctx.view.scale,opacity:0.72})});
                }
                return Ok(preview);
            }
            if let Some(id)=input["edit_paint"].as_u64(){
                let mut preview=GesturePreview::new(ctx.view);
                let Some((o,mut p))=self.selected_fill(ctx)?else{return Ok(preview);};
                if o.id!=id||input.get("paint").is_none(){return Ok(preview);}
                self.explicit_paint(input,&mut p)?;
                preview.hidden_objects.insert(id);
                preview.groups.push((o.transform,vec![paint(&p,self.0)]));
                preview.replacement_sources.insert(0,id);
                preview.replace_overlay=true;
                ctx.reference_overlay(&mut preview.paths)?;
                if let (Some(paint),Some(bounds))=(&p.paint,fill_paint::Bounds::of(&p.paths)){
                    let active=input["fill_pin"].as_u64().map(|n|n as usize).unwrap_or_else(||Self::active_pin(ctx,id));
                    fill_paint::overlay(paint,bounds,o.transform,ctx.view,active,&mut preview.paths);
                }
                return Ok(preview);
            }
        }
        if let Some(id)=input["remove"].as_u64(){
            return ctx.preview_region_edit(id,None);
        }
        let relation:RegionRelation=serde_json::from_value(input["relation"].clone())?;
        let paths=ctx.materialize_region(&relation)?;
        let mut preview=if let Some(id)=input["edit"].as_u64(){
            ctx.preview_region_edit(id,Some(&relation))?
        }else{GesturePreview::new(ctx.view)};
        let mut p=self.style(ctx,paths)?;
        if self.0.reference(){
            let Color(r,g,b)=ctx.construction_accent();
            p.color=[r,g,b];p.width=3./ctx.view.scale;
        }
        preview.paths.push(paint(&p,self.0));Ok(preview)
    }
}
// The tools ignore pressure, tilt and timing. All four pointer profiles
// deliberately share a coordinate-only replay; native adapter tests are
// independent. Composed application workflows cover subsequent edits.
fn region_scenario(kind:Kind,device:&str)->ToolScenario{
    const GUIDE:&str="phenix.geometry.construct.line";
    let p=Point::new;
    let action=|id:&str,input:Value|ScenarioStep::Action{tool:Some(id.into()),input};
    let gesture=|id:&str,points:&[Point]|ScenarioStep::Gesture{tool:Some(id.into()),samples:scenario_samples("mouse",points)};
    let mut steps=vec![action(GUIDE,json!({"settings":{"lock_snaps":true,"snap_property":"off"}}))];
    for (a,b) in [(p(100.,100.),p(300.,100.)),(p(300.,100.),p(300.,260.)),
        (p(300.,260.),p(100.,260.)),(p(100.,260.),p(100.,100.)),
        (p(200.,70.),p(200.,290.)),(p(70.,180.),p(330.,180.))]{
        steps.push(action(GUIDE,json!({"construction":{"kind":"cancel"}})));
        steps.push(gesture(GUIDE,&[a,b]));
    }
    match kind{
        Kind::Area|Kind::Fill=>steps.push(scenario_position_gesture(&[p(140.,140.),p(260.,140.)])),
        Kind::Segment|Kind::Outline=>steps.push(scenario_position_gesture(&[
            p(102.,102.),p(198.,102.),p(298.,102.),p(298.,178.),p(298.,258.),
            p(202.,258.),p(102.,258.),p(102.,182.),p(102.,102.)
        ])),
    }
    steps.push(ScenarioStep::Expect(ScenarioExpectation{object_type:Some(kind.object().into()),selection:Some(1),..Default::default()}));
    steps.push(ScenarioStep::Check(match kind{
        Kind::Area=>check_area_fixture,
        Kind::Segment=>check_segment_fixture,
        Kind::Fill=>check_fill_fixture,
        Kind::Outline=>check_outline_fixture,
    }));
    ToolScenario{method:"gesture".into(),device:device.into(),steps}
}
fn tangent_circle_scenario(kind:Kind,device:&str)->ToolScenario{
    let action=|id:&str,input:Value|ScenarioStep::Action{tool:Some(id.into()),input};
    ToolScenario{method:"tangent-circle".into(),device:device.into(),steps:vec![
        action("phenix.geometry.construct.circle",json!({"center":{"x":150.,"y":120.},"radius":50.})),
        action("phenix.geometry.construct.line",json!({"start":{"x":50.,"y":70.},"end":{"x":250.,"y":70.}})),
        scenario_position_gesture(&[Point::new(150.,120.)]),
        ScenarioStep::Expect(ScenarioExpectation{objects:Some(3),object_type:Some(kind.object().into()),selection:Some(1),..Default::default()}),
        ScenarioStep::Check(if kind==Kind::Area{check_tangent_area_fixture}else{check_tangent_fill_fixture}),
    ]}
}
fn check_tangent_area_fixture(e:&Editor)->Result<()>{check_region_fixture(e,1,Kind::Area)}
fn check_tangent_fill_fixture(e:&Editor)->Result<()>{check_region_fixture(e,1,Kind::Fill)}
fn check_region_fixture(e:&Editor,spans:usize,kind:Kind)->Result<()>{
    let id=*e.selection().first().ok_or("missing selected region")?;
    let object=e.document().object(id).ok_or("missing region object")?;
    let relation=object.region_source.as_ref().ok_or("missing associative source")?;
    if relation.paths.len()!=1||!relation.is_fillable()||relation.paths[0].spans.len()!=spans{
        return Err("unexpected derived boundary".into());
    }
    let scene=e.render()?;
    let paints:Vec<_>=scene.groups.iter().flat_map(|(_,paths,_)|paths).collect();
    if kind.reference(){
        if !paints.is_empty(){return Err("construction geometry painted".into());}
    }else{
        if paints.len()!=1{return Err("unexpected region paint count".into());}
        match paints[0]{
            Primitive::Path{fill,stroke,..} if kind.filled()&&fill.is_some()&&stroke.is_none()=>{},
            Primitive::Path{fill,stroke,..} if !kind.filled()&&fill.is_none()&&stroke.is_some()=>{},
            _=>return Err("wrong region appearance".into()),
        }
    }
    Ok(())
}
fn check_area_fixture(e:&Editor)->Result<()>{check_region_fixture(e,4,Kind::Area)}
fn check_segment_fixture(e:&Editor)->Result<()>{check_region_fixture(e,4,Kind::Segment)}
fn check_fill_fixture(e:&Editor)->Result<()>{check_region_fixture(e,4,Kind::Fill)}
fn check_outline_fixture(e:&Editor)->Result<()>{check_region_fixture(e,4,Kind::Outline)}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    for kind in [Kind::Segment,Kind::Area,Kind::Fill,Kind::Outline]{
        r.add(ObjectContribution(Box::new(Provider(kind))))?;
        r.add(ToolContribution(Box::new(RegionTool(kind))))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn closed_outline_can_fill_and_open_path_cannot(){
        let mut p=Payload{paths:vec![vec![PathCommand::Move(Point::new(0.,0.)),PathCommand::Line(Point::new(10.,0.)),PathCommand::Line(Point::new(10.,10.)),PathCommand::Close]],color:[1,2,3],width:2.,paint:None};
        assert!(Provider(Kind::Fill).validate(1,&serde_json::to_value(&p).unwrap()).is_ok());
        p.paths[0].pop();
        assert!(Provider(Kind::Fill).validate(1,&serde_json::to_value(&p).unwrap()).is_err());
        assert!(Provider(Kind::Outline).validate(1,&serde_json::to_value(&p).unwrap()).is_ok());
    }
}
