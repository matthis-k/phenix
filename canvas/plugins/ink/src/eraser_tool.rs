//! An ink-family tool: partial erasure shares ink schema, fragments and
//! contact rendering. Whole-stroke erasure also honors any object's
//! existing erasable capability.
use super::{analytic_contact_material,contacts_for_ink,decode,erase,render_ink,Ink,INK_TYPE,TOOL,TYPE};
use canvas_core::{Color,ObjectType,Parameter,PathCommand,Point,PointerSample,Primitive,Result,Stroke,Tool,ToolRead};
use serde_json::Value;

pub const ERASE:&str="phenix.ink.eraser";
use std::collections::{BTreeMap,BTreeSet};
fn eraser_parameters()->Vec<Parameter>{
    use canvas_core::ChoiceIcon;
    vec![
        Parameter::icon_choices("mode","Erase mode",serde_json::json!("stroke"),vec![
            ("Whole stroke",serde_json::json!("stroke"),ChoiceIcon{path:"M 3 15 C 5 5 9 5 11 12 S 17 19 21 8",accent:Some("M 3 15 C 5 5 9 5 11 12 S 17 19 21 8")}),
            ("Partial stroke",serde_json::json!("partial"),ChoiceIcon{path:"M 3 15 C 4.2 9 6.2 6.6 8 7.4 M 15.5 15.9 C 18 15.5 19.8 12 21 8",accent:Some("M 10.3 10 L 11 12 M 11.9 14.2 L 12.8 15.4")}),
        ]).compact_choices(&["Whole","Part"])
            .describe("Erase a whole freehand stroke, or only the part you touch."),
        Parameter::icon_choices("target","Erase target",serde_json::json!("whole"),vec![
            ("Whole shape",serde_json::json!("whole"),ChoiceIcon{path:"M 5 5 H 19 V 19 H 5 Z",accent:Some("M 5 5 H 19 V 19 H 5 Z")}),
            ("Individual parts",serde_json::json!("parts"),ChoiceIcon{path:"M 5 8 V 19 H 19 V 8",accent:Some("M 7.5 4.5 H 16.5")}),
        ]).quick("M 5 5 H 19 V 19 H 5 Z M 8 8 L 16 16").compact_choices(&["Shape","Edge"])
            .describe("Erase the full shape or only the edges you touch. Individual parts releases the shape constraint as needed."),
        canvas_core::scope_parameter("Erase scope"),
        Parameter::number("radius","Size",10.,1.,100.,&[2.,5.,10.,20.,40.]).logarithmic().slider_style("width").quick("M 20 12 A 8 8 0 1 1 4 12 A 8 8 0 1 1 20 12 Z M 12 12 H 18").describe("Eraser radius in screen pixels, independent of zoom."),
        Parameter::toggle("selection_only","Selected objects only",false).compact_caption("Selected only","").quick("M 4 8 V 5 Q 4 4 5 4 H 8 M 16 4 H 19 Q 20 4 20 5 V 8 M 20 16 V 19 Q 20 20 19 20 H 16 M 8 20 H 5 Q 4 20 4 19 V 16").describe("Do not erase objects outside the current selection. An empty selection erases nothing."),
    ]
}
use canvas_core::SelectionScope as Scope;
fn scope(ctx:&ToolRead<'_>,settings:&Value)->Scope{Scope::from_setting(&settings["scope"],ctx.authoring_context)}
fn selected(ctx:&ToolRead<'_>,id:u64,settings:&Value)->bool{
    !settings["selection_only"].as_bool().unwrap_or(false)||ctx.selection.contains(&id)
}
fn may_erase_guide(ctx:&ToolRead<'_>,id:u64,settings:&Value)->bool{
    scope(ctx,settings)!=Scope::Artwork&&ctx.is_reference_only(id)&&ctx.document.editable_object(id).is_some()&&selected(ctx,id,settings)
}
fn erase_settings(ctx:&ToolRead<'_>)->Result<Value>{canvas_core::resolve_parameters(&eraser_parameters(),ctx.settings)}
fn may_erase(ctx:&ToolRead<'_>,id:u64,settings:&Value)->bool{
    ctx.document.editable_object(id).is_some()&&ctx.erasable(id)&&
        ((scope(ctx,settings)!=Scope::Construction&&selected(ctx,id,settings))||
            (settings["mode"]=="partial"&&ctx.paired_outline_guide(id).is_some_and(|guide|may_erase_guide(ctx,guide,settings))))
}
// Immutable individual fragments allow repeated eraser sweeps to share
// unaffected pieces, including their potentially large sample arrays.
struct EraseFragment{
    ink:Ink,
    // Conservative bounds of the raw centerline and its maximum contact
    // radius, matching the splitter (not a substitute for paint hit tests).
    bounds:[f64;4],
    rendered:std::sync::OnceLock<Vec<Primitive>>,
    contacts:std::sync::OnceLock<Vec<canvas_render::textured::Contact>>,
}
impl EraseFragment{
    fn new(ink:Ink,transform:canvas_core::Transform)->Self{
        let bounds=erase::fragment_bounds(&ink,transform);
        Self{ink,bounds,rendered:Default::default(),contacts:Default::default()}
    }
    fn overlaps(&self,sweep:[f64;4],radius:f64)->bool{
        // Nonfinite bounds must never cull a candidate.
        if !self.bounds.iter().chain(sweep.iter()).all(|v|v.is_finite()){return true;}
        self.bounds[0]<=sweep[2]+radius&&self.bounds[2]>=sweep[0]-radius&&
        self.bounds[1]<=sweep[3]+radius&&self.bounds[3]>=sweep[1]-radius
    }
    fn paths(&self)->Result<&[Primitive]>{
        if self.rendered.get().is_none(){
            let mut paths=vec![];render_ink(self.ink.clone(),&mut paths)?;
            let _=self.rendered.set(paths);
        }
        Ok(self.rendered.get().unwrap())
    }
    fn contact_geometry(&self)->Result<&[canvas_render::textured::Contact]>{
        if self.contacts.get().is_none(){
            let contacts=contacts_for_ink(&self.ink)?.ok_or("unsupported fragment material")?;
            let _=self.contacts.set(contacts);
        }
        Ok(self.contacts.get().unwrap())
    }
}
type Fragments=BTreeMap<u64,std::sync::Arc<Vec<std::sync::Arc<EraseFragment>>>>;
type OutlineEdits=BTreeMap<u64,std::sync::Arc<(canvas_core::OutlineStyle,Vec<Primitive>)>>;
#[derive(Clone,serde::Deserialize,serde::Serialize)]
struct PartErase{target:u64,removed:BTreeSet<usize>}
#[derive(Clone,Default)]
struct EraseState{fragments:Fragments,outlines:OutlineEdits,whole_targets:BTreeSet<u64>,parts:BTreeMap<u64,PartErase>,rendered:BTreeMap<u64,std::sync::Arc<Vec<Primitive>>>,contacts:BTreeMap<u64,std::sync::Arc<Vec<canvas_render::textured::Contact>>>}
pub(super) struct Eraser;
impl Tool for Eraser {
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn radial_layout(&self,_:&ToolRead<'_>)->canvas_core::RadialLayout{
        use canvas_core::{RadialControl,RadialLayout};
        RadialLayout::Custom{controls:[("radius",72.),("mode",72.),("target",72.),("selection_only",72.),("scope",72.)].into_iter().map(|(key,angle)|RadialControl::new(key,angle)).collect(),palette:None}
    }
    fn id(&self)-> &'static str { ERASE }
    fn scenario_methods(&self)->Result<Vec<canvas_core::ScenarioMethod>>{
        Ok(["tap","sweep","miss","retrace-multiple","partial-crossing","partial-long-sweep","partial-retrace-complete","partial-retrace-gaps","selected-only"].into_iter().map(canvas_core::ScenarioMethod::pointer).collect())
    }
    fn scenarios(&self)->Result<Vec<canvas_core::ToolScenario>>{
        use canvas_core::{ScenarioStep,ScenarioExpectation,ToolScenario,POINTER_DEVICES,scenario_gesture,scenario_samples};
        let mut out=vec![];
        for device in POINTER_DEVICES{
            let mut steps=Vec::new();
            for i in 0..12{
                let y=30.+i as f64*30.;
                steps.push(ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,y),Point::new(130.,y)])});
            }
            steps.push(ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"mode":"partial","radius":10.}})});
            let sweep:Vec<_>=(0..=120).map(|i|Point::new(80.,10.+i as f64*3.)).collect();
            steps.push(scenario_gesture(device,&sweep));
            steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(24),object_type:Some(TYPE.into()),..Default::default()}));
            out.push(ToolScenario{method:"partial-long-sweep".into(),device:(*device).into(),steps});
            out.push(ToolScenario{method:"partial-retrace-complete".into(),device:(*device).into(),steps:vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(60.,40.),Point::new(70.,40.)])},
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(60.,100.),Point::new(70.,100.)])},
                ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"mode":"partial","radius":20.}})},
                scenario_gesture(device,&[Point::new(65.,20.),Point::new(65.,60.),Point::new(65.,20.),Point::new(65.,120.),Point::new(65.,20.)]),
                ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),..Default::default()})
            ]});
            // A long retrace crosses already erased gaps and cuts a second
            // location; untouched fragments must not be regenerated.
            let mut gap_steps=vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(20.,100.),Point::new(220.,100.)])},
                ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"mode":"partial","radius":8.}})},
            ];
            let mut retrace=vec![Point::new(70.,60.)];
            for i in 0..24{retrace.push(Point::new(70.,if i%2==0{140.}else{60.}));}
            retrace.extend([Point::new(170.,60.),Point::new(170.,140.)]);
            gap_steps.push(scenario_gesture(device,&retrace));
            gap_steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(3),object_type:Some(TYPE.into()),..Default::default()}));
            out.push(ToolScenario{method:"partial-retrace-gaps".into(),device:(*device).into(),steps:gap_steps});
            out.push(ToolScenario{method:"partial-crossing".into(),device:(*device).into(),steps:vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,40.),Point::new(130.,40.)])},
                ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"mode":"partial"}})},
                scenario_gesture(device,&[Point::new(80.,10.),Point::new(80.,70.)]),
                ScenarioStep::Expect(ScenarioExpectation{objects:Some(2),object_type:Some(TYPE.into()),..Default::default()})
            ]});
            out.push(ToolScenario{method:"selected-only".into(),device:(*device).into(),steps:vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,40.),Point::new(100.,40.)])},
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,100.),Point::new(100.,100.)])},
                ScenarioStep::Gesture{tool:Some("phenix.selection.select".into()),samples:scenario_samples(device,&[Point::new(65.,40.)])},
                ScenarioStep::Action{tool:None,input:serde_json::json!({"settings":{"selection_only":true}})},
                scenario_gesture(device,&[Point::new(65.,15.),Point::new(65.,125.)]),
                ScenarioStep::Expect(ScenarioExpectation{objects:Some(1),object_type:Some(TYPE.into()),..Default::default()})
            ]});
            out.push(ToolScenario{method:"retrace-multiple".into(),device:(*device).into(),steps:vec![
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,40.),Point::new(100.,40.)])},
                ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,100.),Point::new(100.,100.)])},
                scenario_gesture(device,&[Point::new(65.,15.),Point::new(65.,125.),Point::new(65.,15.)]),
                ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),..Default::default()})
            ]});
            for method in ["tap","sweep","miss"]{
                let points=match method{"tap"=>vec![Point::new(65.,40.)],"sweep"=>vec![Point::new(65.,15.),Point::new(65.,65.)],_=>vec![Point::new(65.,100.),Point::new(95.,110.)]};
                out.push(ToolScenario{method:method.into(),device:(*device).into(),steps:vec![
                    ScenarioStep::Gesture{tool:Some(TOOL.into()),samples:scenario_samples(device,&[Point::new(30.,40.),Point::new(100.,40.)])},
                    scenario_gesture(device,&points),
                    ScenarioStep::Expect(ScenarioExpectation{objects:Some(if method=="miss"{1}else{0}),..Default::default()})
                ]});
            }
        }
        Ok(out)
    }
    fn label(&self)-> &'static str { "Erase" }
    fn icon(&self)->Option<&'static str>{Some("M 4.5 13.2 L 13.5 4.2 Q 14.8 2.9 16.1 4.2 L 20 8.1 Q 21.3 9.4 20 10.7 L 11.8 19 H 8.3 L 4.5 15.8 Q 3.2 14.5 4.5 13.2 Z M 8.5 9.2 L 16.5 14.3 M 8.3 19 H 20.5")}
    fn gesture(&self)->Option<&dyn canvas_core::GestureTool> { Some(self) }
    fn selection_reference_overlay(&self)->bool{true}
    fn selection_scope(&self,ctx:&ToolRead<'_>)->Option<Scope>{Some(scope(ctx,ctx.settings))}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<canvas_core::ParameterPanel>>{
        canvas_core::ParameterPanel::new(eraser_parameters(),ctx.settings)
    }
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<canvas_core::ToolMenu>>{
        Ok(Some(canvas_core::ToolMenu{title:"Eraser settings".into(),choices:canvas_core::parameter_choices(&eraser_parameters(),ctx.settings)?}))
    }
    fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:Value)->Result<()>{
        if let Some(settings)=input.get("settings"){*ctx.settings=canvas_core::update_parameters(&eraser_parameters(),ctx.settings,settings)?;return Ok(());}
        let settings=erase_settings(&ctx.read())?;
        let ids:BTreeSet<u64>=serde_json::from_value(input["ids"].clone())?;
        if ids.iter().any(|id|!may_erase(&ctx.read(),*id,&settings)&&!(settings["mode"]!="partial"&&may_erase_guide(&ctx.read(),*id,&settings))){return Err("object not erasable".into());}
        let parts:BTreeMap<u64,PartErase>=input.get("parts").map(|v|serde_json::from_value(v.clone())).transpose()?.unwrap_or_default();
        if settings["target"]!="parts"&&!parts.is_empty(){return Err("individual part erasing is off".into());}
        if settings["target"]=="parts"{
            for id in &ids{
                if ctx.read().composite_boundary_guide(*id)?.is_some(){return Err("composite needs individual edge targets".into());}
            }
        }
        let whole_geometry:BTreeSet<u64>=input.get("whole_geometry").map(|v|serde_json::from_value(v.clone())).transpose()?.unwrap_or_default();
        if !whole_geometry.is_empty()&&(settings["mode"]!="partial"||settings["target"]!="parts"){
            return Err("invalid whole-geometry erase in partial mode".into());
        }
        for &id in &whole_geometry{
            let read=ctx.read();
            if ids.contains(&id)||read.composite_boundary_guide(id)?.is_some()||
                !(read.erasable_outline(id)&&may_erase(&read,id,&settings)||may_erase_guide(&read,id,&settings)){
                return Err("invalid atomic erase target".into());
            }
        }
        for (&guide,part) in &parts{
            let read=ctx.read();
            if read.composite_boundary_guide(part.target)?!=Some(guide)||
                (!may_erase(&read,part.target,&settings)&&!may_erase_guide(&read,part.target,&settings)){
                return Err("invalid individual part target".into());
            }
        }
        for part in parts.into_values(){
            canvas_core::erase_boundary_edges(ctx,part.target,&part.removed)?;
        }
        if settings["mode"]=="partial"{
            let fragments:BTreeMap<u64,Vec<Value>>=serde_json::from_value(input["fragments"].clone())?;
            let outlines:BTreeMap<u64,canvas_core::OutlineStyle>=input.get("outlines").map(|v|serde_json::from_value(v.clone())).transpose()?.unwrap_or_default();
            if !fragments.keys().all(|id|!outlines.contains_key(id))||
                fragments.keys().chain(outlines.keys()).copied().collect::<BTreeSet<_>>()!=ids{return Err("invalid partial erase".into());}
            for (id,pieces) in fragments{
                if ctx.document.object(id).is_none_or(|o|o.type_id!=TYPE){return Err("unsupported partial erase object".into());}
                for payload in &pieces{INK_TYPE.validate(1,payload)?;}
                let selected=ctx.selection.contains(&id);
                let new_ids=ctx.document.replace_fragments(id,pieces)?;
                if selected{ctx.selection.extend(new_ids);}
            }
            let mut completed=whole_geometry;
            for (id,style) in outlines{
                if ctx.read().erased_outline_paths(id,&style)?.is_empty(){completed.insert(id);}
                else{
                    if let Some(guide)=ctx.read().exclusive_outline_guide(id){ctx.document.set_outline(guide,style.clone())?;}
                    ctx.document.set_outline(id,style)?;
                }
            }
            completed.retain(|id|ctx.document.object(*id).is_some());
            let ids=ctx.read().coupled_erase_ids(&completed);
            ctx.document.remove_many(&ids)
        }else{
            let ids=ids.into_iter().filter(|id|ctx.document.object(*id).is_some()).collect();
            let ids=ctx.read().coupled_erase_ids(&ids);
            ctx.document.remove_many(&ids)
        }
    }
}
fn eraser_hits(ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&canvas_core::PreviewHistory>)->Result<(Option<Point>,BTreeSet<u64>,EraseState)>{
    let settings=erase_settings(ctx)?;
    let partial=settings["mode"]=="partial";
    let radius=settings["radius"].as_f64().ok_or("invalid eraser size")?/ctx.view.scale;
    let previous=previous.filter(|p|p.sample_count>0&&p.sample_count<=samples.len());
    let start=previous.map_or(0,|p|p.sample_count-1);
    let points:Vec<_>=samples[start..].iter().map(|s|ctx.view.to_document(s.position)).collect();
    let mut state=previous.and_then(|p|p.state.as_ref()).and_then(|p|p.get::<EraseState>()).cloned().unwrap_or_default();
    let mut hidden=if partial{state.fragments.keys().chain(state.outlines.keys()).copied().collect()}else{state.whole_targets.clone()};
    if previous.is_none_or(|p|p.sample_count<samples.len()){
        let sweep=points.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|b,p|
            [b[0].min(p.x),b[1].min(p.y),b[2].max(p.x),b[3].max(p.y)]);
        let mut hits:BTreeSet<_>=if scope(ctx,&settings)==Scope::Construction{BTreeSet::new()}else{ctx.hits_along_where(&points,radius,|object|{
            // A whole-stroke hit is terminal. In partial mode only a
            // completely removed source is terminal; surviving fragments
            // may still be cut by a subsequent sweep.
            if partial{
                if state.whole_targets.contains(&object.id){return false;}
                if ctx.erasable_outline(object.id){
                    if state.outlines.get(&object.id).is_some_and(|edit|edit.1.is_empty()){return false;}
                }else if object.type_id!=TYPE||object.attachment.is_some()||!object.geometry_bindings.is_empty()||
                    state.fragments.get(&object.id).is_some_and(|pieces|!pieces.iter().any(|piece|piece.overlaps(sweep,radius))){return false;}
            }else if hidden.contains(&object.id){return false;}
            may_erase(ctx,object.id,&settings)
        })?.into_iter().collect()};
        if scope(ctx,&settings)!=Scope::Artwork{
            for id in ctx.reference_hits_along_where(&points,radius,|o|
                !hidden.contains(&o.id)&&!state.whole_targets.contains(&o.id)&&may_erase_guide(ctx,o.id,&settings)&&
                    (!partial||settings["target"]=="parts"||ctx.paired_outline_paints(o.id).any(|p|ctx.erasable_outline(p))))?{
                if !partial||settings["target"]=="parts"{hits.insert(id);}
                else{hits.extend(ctx.paired_outline_paints(id).filter(|p|may_erase(ctx,*p,&settings)));}
            }
        }
        for id in hits{
            if settings["target"]=="parts"{
                if let Some(guide)=ctx.composite_boundary_guide(id)?{
                    let edges=ctx.boundary_part_hits(id,&points,radius)?;
                    if !edges.is_empty(){
                        state.parts.entry(guide).or_insert_with(||PartErase{target:id,removed:BTreeSet::new()}).removed.extend(edges);
                    }
                    continue;
                }
                if partial&&(ctx.erasable_outline(id)||ctx.is_reference_only(id)){
                    state.whole_targets.insert(id);
                    continue;
                }
            }
            if !partial{hidden.insert(id);continue;}
            if ctx.erasable_outline(id){
                let previous=state.outlines.get(&id).map(|p|(&p.0,p.1.as_slice()));
                if let Some(edit)=ctx.erase_stroke_outline(id,previous,&points,radius)?{
                    hidden.insert(id);state.outlines.insert(id,std::sync::Arc::new(edit));
                }
                continue;
            }
            let Some(o)=ctx.document.object(id).filter(|o|o.type_id==TYPE)else{continue;};
            if o.attachment.is_some()||!o.geometry_bindings.is_empty(){continue;}
            let old=match state.fragments.get(&id){
                Some(pieces) if pieces.is_empty()=>continue,
                Some(pieces)=>pieces.clone(),
                None=>std::sync::Arc::new(vec![std::sync::Arc::new(EraseFragment::new(decode(o.schema,&o.payload)?,o.transform))]),
            };
            let mut pieces=vec![];let mut changed=false;
            for piece in old.iter(){
                if piece.overlaps(sweep,radius){
                    if let Some(next)=erase::split(&piece.ink,o.transform,&points,radius){
                        pieces.extend(next.into_iter().map(|ink|std::sync::Arc::new(EraseFragment::new(ink,o.transform))));
                        changed=true;continue;
                    }
                }
                pieces.push(piece.clone());
            }
            if changed{hidden.insert(id);state.fragments.insert(id,std::sync::Arc::new(pieces));state.rendered.remove(&id);state.contacts.remove(&id);}
        }
    }
    let endpoints=ctx.erase_endpoint_markers(hidden.iter().chain(state.whole_targets.iter()).chain(state.parts.keys()).copied());
    hidden.retain(|id|!endpoints.contains(id));
    state.whole_targets.retain(|id|!endpoints.contains(id));
    if !partial{state.whole_targets=hidden.clone();}
    Ok((points.last().copied(),hidden,state))
}
fn fragment_values(state:&EraseState)->Result<BTreeMap<u64,Vec<Value>>>{
    state.fragments.iter().map(|(id,pieces)|Ok((*id,pieces.iter().map(|p|serde_json::to_value(&p.ink)).collect::<std::result::Result<Vec<_>,_>>()?))).collect()
}
impl canvas_core::GestureTool for Eraser {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{self.commit_input(samples,ctx,None)}
    fn commit_input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>,previous:Option<&canvas_core::PreviewHistory>)->Result<Option<Value>>{
        let (last,ids,state)=eraser_hits(ctx,samples,previous)?;
        if ids.is_empty()&&state.parts.is_empty()&&state.whole_targets.is_empty(){return Ok(None);}
        let mut input=serde_json::json!({"ids":ids,"last":last});
        if !state.parts.is_empty(){input["parts"]=serde_json::to_value(&state.parts)?;}
        if erase_settings(ctx)?["mode"]=="partial"{
            if !state.whole_targets.is_empty(){input["whole_geometry"]=serde_json::to_value(&state.whole_targets)?;}
            input["fragments"]=serde_json::to_value(fragment_values(&state)?)?;
            let outlines:BTreeMap<_,_>=state.outlines.iter().map(|(id,edit)|(*id,&edit.0)).collect();
            input["outlines"]=serde_json::to_value(outlines)?;
        }
        Ok(Some(input))
    }
    fn contact_preview(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&canvas_core::PreviewHistory>)->Result<Option<canvas_core::GesturePreview>>{
        let (last,hidden,state)=eraser_hits(ctx,samples,previous)?;
        Ok(Some(eraser_preview(ctx,last,hidden,state,true)?))
    }
    fn preview_samples(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&canvas_core::PreviewHistory>)->Result<canvas_core::GesturePreview>{
        let (last,hidden,state)=eraser_hits(ctx,samples,previous)?;
        eraser_preview(ctx,last,hidden,state,false)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<canvas_core::GesturePreview>{
        let mut state=EraseState::default();
        if let Some(value)=input.get("fragments"){
            let pieces:BTreeMap<u64,Vec<Value>>=serde_json::from_value(value.clone())?;
            for (id,values) in pieces{
                let transform=ctx.document.object(id).ok_or("missing fragment source")?.transform;
                state.fragments.insert(id,std::sync::Arc::new(values.iter().map(|v|decode(1,v).map(|ink|std::sync::Arc::new(EraseFragment::new(ink,transform)))).collect::<Result<Vec<_>>>()?));
            }
        }
        if let Some(value)=input.get("outlines"){
            let edits:BTreeMap<u64,canvas_core::OutlineStyle>=serde_json::from_value(value.clone())?;
            for (id,style) in edits{
                let paths=ctx.erased_outline_paths(id,&style)?;
                state.outlines.insert(id,std::sync::Arc::new((style,paths)));
            }
        }
        if let Some(value)=input.get("parts"){state.parts=serde_json::from_value(value.clone())?;}
        if let Some(value)=input.get("whole_geometry"){state.whole_targets=serde_json::from_value(value.clone())?;}
        let ids:BTreeSet<u64>=serde_json::from_value(input["ids"].clone())?;
        if erase_settings(ctx)?["mode"]!="partial"{state.whole_targets=ids.clone();}
        eraser_preview(ctx,serde_json::from_value(input["last"].clone())?,ids,state,false)
    }
}
fn eraser_preview(ctx:&ToolRead<'_>,last:Option<Point>,hidden:BTreeSet<u64>,mut state:EraseState,accelerated:bool)->Result<canvas_core::GesturePreview>{
    let settings=erase_settings(ctx)?;
    let show_guides=scope(ctx,&settings)!=Scope::Artwork;
    let mut p=canvas_core::GesturePreview::new(ctx.view);
    p.replace_overlay=show_guides;
    let whole=if settings["mode"]=="partial"{
        let complete: BTreeSet<_>=state.outlines.iter().filter(|(_,edit)|edit.1.is_empty()).map(|(id,_)|*id)
            .chain(state.whole_targets.iter().copied()).collect();
        ctx.coupled_erase_ids(&complete)
    }else{ctx.coupled_erase_ids(&hidden)};
    p.hidden_objects=if settings["mode"]=="partial"{hidden.union(&whole).copied().collect()}else{whole.clone()};
    p.reference_overrides.extend(whole.into_iter().filter(|id|ctx.is_reference_only(*id)));
    for (id,pieces) in &state.fragments{
        let Some(o)=ctx.document.object(*id)else{continue;};
        // All fragments share the original material. Use the same
        // negotiated representation as the committed object and keep its
        // layer/stack position. Empty fragment lists need no geometry.
        if pieces.is_empty(){continue;}
        let named=if o.outline.is_none(){
            INK_TYPE.named_color_binding(o.schema,&o.payload).map(|binding|ctx.document.named_palette().resolve(binding))
        }else{None};
        if accelerated&&o.outline.is_none()&&pieces.iter().all(|piece|piece.ink.texture.is_some_and(analytic_contact_material)){
            if !state.contacts.contains_key(id){
                let mut contacts=vec![];
                for piece in pieces.iter(){
                    contacts.extend_from_slice(piece.contact_geometry()?);
                }
                state.contacts.insert(*id,std::sync::Arc::new(contacts));
            }
            let mut contacts=state.contacts[id].as_ref().clone();
            if let Some(named)=named{named.paint_contacts(&mut contacts);}
            p.contact_groups.push(canvas_core::ContactPreviewGroup{source:Some(*id),transform:o.transform,contacts});
            continue;
        }
        if !state.rendered.contains_key(id){
            let mut paths=vec![];
            for piece in pieces.iter(){paths.extend_from_slice(piece.paths()?);}
            state.rendered.insert(*id,std::sync::Arc::new(paths));
        }
        // The preview transport still owns its group vector; reuse the
        // expensive brush tessellation for every unchanged erased object.
        p.replacement_sources.insert(p.groups.len(),*id);
        let mut paths=state.rendered[id].as_ref().clone();
        if let Some(named)=named{named.paint_primitives(&mut paths);}
        p.groups.push((o.transform,paths));
    }
    for (id,edit) in &state.outlines{
        if edit.1.is_empty(){continue;}
        if show_guides{
            if let Some(guide)=ctx.exclusive_outline_guide(*id){
                p.reference_overrides.insert(guide);
                p.paths.extend(ctx.erased_guide_paths(guide,&edit.0)?);
            }
        }
        let Some(o)=ctx.document.object(*id)else{continue;};
        p.replacement_sources.insert(p.groups.len(),*id);
        p.groups.push((o.transform,edit.1.clone()));
    }
    for part in state.parts.values(){
        ctx.preview_boundary_erase(part.target,&part.removed,show_guides,&mut p)?;
    }
    p.state=Some(canvas_core::PreviewState::new(state));
    if let Some(last)=last {
        let radius=erase_settings(ctx)?["radius"].as_f64().ok_or("invalid eraser size")?/ctx.view.scale;
        let commands=(0..=24).map(|n| {
            let theta=n as f64/24.*std::f64::consts::TAU;
            let q=Point::new(last.x+radius*theta.cos(),last.y+radius*theta.sin());
            if n==0 {PathCommand::Move(q)} else {PathCommand::Line(q)}
        }).collect();
        p.paths.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(120,120,120),width:1./ctx.view.scale,opacity:1.})});
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sample;
    #[test]
    fn retained_eraser_fragment_has_conservative_bounds_and_reuses_geometry()->Result<()>{
        use canvas_core::Transform;
        let ink=Ink{samples:(0..=1000).map(|i|Sample::new(Point::new(i as f64,0.),0.6)).collect(),
            width:2.,smoothing:0.,color:[25,40,55],secondary_color:None,color_slot:None,opacity:0.8,pressure:false,pressure_opacity:0.,
            uniform_coverage:false,pressure_range:[0.,1.],pressure_sensitivity:0.5,pressure_width:0.9,flow:0.7,texture:None};
        let transform=Transform::rotation(0.3).then(Transform::translation(Point::new(25.,70.)));
        let piece=EraseFragment::new(ink,transform);
        let point=transform.apply(Point::new(750.,0.));
        let miss=transform.apply(Point::new(750.,1000.));
        assert!(piece.overlaps([point.x,point.y,point.x,point.y],5.));
        assert!(!piece.overlaps([miss.x,miss.y,miss.x,miss.y],5.));
        let shared=std::sync::Arc::new(piece);
        let alias=shared.clone();
        let paths=shared.paths()?;
        assert!(!paths.is_empty());
        assert!(std::ptr::eq(paths,alias.paths()?));
        let cut=erase::split(&shared.ink,transform,&[point],5.).ok_or("missing cut")?;
        assert_eq!(cut.len(),2);
        let pieces:Vec<_>=cut.into_iter().map(|ink|EraseFragment::new(ink,transform)).collect();
        let start=transform.apply(Point::new(50.,0.));
        let query=[start.x,start.y,start.x,start.y];
        assert!(pieces[0].overlaps(query,5.));
        assert!(!pieces[1].overlaps(query,5.));
        Ok(())
    }
}
