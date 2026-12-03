//! Plugin-owned interaction and appearance for derived construction paths.
//! The core owns arrangement mathematics and associative reconciliation.
use canvas_core::*;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::collections::BTreeSet;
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
struct Payload{paths:Vec<Vec<PathCommand>>,color:[u8;3],width:f64}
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
    Ok(p)
}
fn paint(p:&Payload,kind:Kind)->Primitive{
    let [r,g,b]=p.color;
    Primitive::Path{commands:p.paths.iter().flatten().cloned().collect(),fill:kind.filled().then_some(Color(r,g,b)),
        stroke:(!kind.filled()).then_some(Stroke{color:Color(r,g,b),width:p.width,opacity:1.})}
}
struct Provider(Kind);
impl ObjectType for Provider{
    fn id(&self)->&'static str{self.0.object()}
    fn validate(&self,s:u32,v:&Value)->Result<()>{decode(s,v,self.0).map(|_|())}
    fn reference_only(&self)->bool{self.0.reference()}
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
        Ok(Payload{paths,color,width:s["width"].as_f64().unwrap_or(2.)})
    }
    fn selected_region(&self,ctx:&ToolRead<'_>)->Option<u64>{
        if ctx.selection.len()!=1{return None;}
        let id=*ctx.selection.first()?;
        let o=ctx.document.editable_object(id)?;
        (o.type_id==self.0.object()&&o.region_source.is_some()).then_some(id)
    }
    fn selected_source(&self,ctx:&ToolRead<'_>)->Result<Option<u64>>{
        if self.0.reference()||ctx.selection.len()!=1{return Ok(None);}
        let id=*ctx.selection.first().unwrap();
        let Some((source,paths))=ctx.finite_path_source(id)?else{return Ok(None);};
        if self.0.filled()&&!closed_paths(&paths){return Ok(None);}
        Ok(Some(source))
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
        Ok(Some(json!({"relation":relation,"edit":edit})))
    }
}
impl Tool for RegionTool{
    fn id(&self)->&'static str{self.0.tool()}
    fn label(&self)->&'static str{self.0.label()}
    fn icon(&self)->Option<&'static str>{Some(match self.0{
        Kind::Segment=>"M 2 19 L 22 5 M 6 16 L 6 16 M 18 8 L 18 8",
        Kind::Area=>"M 3 3 H 21 V 21 H 3 Z M 12 3 V 21 M 3 12 H 21 M 5 5 H 10 V 10 H 5 Z",
        Kind::Fill=>"M 3 13 L 12 4 L 21 13 L 12 22 Z M 3 13 H 21",
        Kind::Outline=>"M 3 4 H 21 V 20 H 3 Z M 6 7 H 18 V 17 H 6 Z",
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
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{ParameterPanel::new(self.params(),ctx.settings)}
    fn validate_gesture_settings(&self,ctx:&ToolRead<'_>,patch:&Value)->Result<()>{
        update_parameter_overrides(&self.params(),ctx.settings,patch)?;Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        ctx.reference_overlay(out)?;
        if let Some(id)=self.selected_region(ctx){
            if let Some(paths)=ctx.source_paths_world(id)?{
                out.push(Primitive::Path{commands:paths.into_iter().flatten().collect(),fill:None,
                    stroke:Some(Stroke{color:Color(229,168,75),width:3./ctx.view.scale,opacity:1.})});
            }
        }
        Ok(())
    }
    fn interaction_status(&self,ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        let source=self.selected_source(ctx)?;
        let hint=match self.0{Kind::Area=>"Tap or sweep through enclosed areas",Kind::Segment=>"Trace along construction guides",
            Kind::Fill=>"Sweep through areas or fill the selected closed outline",Kind::Outline=>"Trace guides or outline selected geometry"};
        Ok(Some(InteractionStatus{hint:hint.into(),pending:source.is_some(),cancel:None,back:None,
            confirm:source.map(|id|json!({"source":id}))}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(patch)=input.get("settings"){
            *ctx.settings=update_parameter_overrides(&self.params(),ctx.settings,patch)?;return Ok(());
        }
        let source=if input["selected_source"]==true{
            Some(self.selected_source(&ctx.read())?.ok_or("no eligible selected source")?)
        }else{input["source"].as_u64()};
        if let Some(id)=source{
            if self.0.reference(){return Err("reference tool cannot paint a source".into());}
            let (id,paths)=ctx.read().finite_path_source(id)?.ok_or("source has no paths")?;
            if self.0.filled()&&!closed_paths(&paths){return Err("fill requires closed paths".into());}
            let payload=serde_json::to_value(self.style(&ctx.read(),paths)?)?;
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
        let payload=serde_json::to_value(self.style(&ctx.read(),paths)?)?;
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
impl GestureTool for RegionTool{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        self.commit_input(samples,ctx,None)
    }
    fn commit_input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>,previous:Option<&PreviewHistory>)->Result<Option<Value>>{
        let mut state=self.gesture_arrangement(ctx,previous)?;
        self.pick_samples(ctx,samples,&mut state)
    }
    fn preview_samples(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&PreviewHistory>)->Result<GesturePreview>{
        let mut state=self.gesture_arrangement(ctx,previous)?;
        let mut preview=match self.pick_samples(ctx,samples,&mut state)?{
            Some(input)=>self.preview(ctx,&input)?,None=>GesturePreview::new(ctx.view)
        };
        preview.state=Some(PreviewState::new(state));
        Ok(preview)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        if let Some(id)=input["remove"].as_u64(){
            return ctx.preview_region_edit(id,None);
        }
        let relation:RegionRelation=serde_json::from_value(input["relation"].clone())?;
        let paths=ctx.materialize_region(&relation)?;
        let mut preview=if let Some(id)=input["edit"].as_u64(){
            ctx.preview_region_edit(id,Some(&relation))?
        }else{GesturePreview::new(ctx.view)};
        let mut p=self.style(ctx,paths)?;
        if self.0.reference(){p.color=[229,168,75];p.width=3./ctx.view.scale;}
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
        let mut p=Payload{paths:vec![vec![PathCommand::Move(Point::new(0.,0.)),PathCommand::Line(Point::new(10.,0.)),PathCommand::Line(Point::new(10.,10.)),PathCommand::Close]],color:[1,2,3],width:2.};
        assert!(Provider(Kind::Fill).validate(1,&serde_json::to_value(&p).unwrap()).is_ok());
        p.paths[0].pop();
        assert!(Provider(Kind::Fill).validate(1,&serde_json::to_value(&p).unwrap()).is_err());
        assert!(Provider(Kind::Outline).validate(1,&serde_json::to_value(&p).unwrap()).is_ok());
    }
}
