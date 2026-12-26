use canvas_core::{Color, GesturePreview, GestureTool, PathCommand, Point, PointerSample, Primitive, Result, Stroke, Tool, ToolContext, ToolContribution, ToolRead, Transform};
use serde_json::{Value,json};
use std::collections::BTreeSet;
pub const SELECT:&str="phenix.selection.select";
pub struct Select;

use canvas_core::{ScenarioMethod,ScenarioStep,ScenarioExpectation,ToolScenario,POINTER_DEVICES,ACTION_DEVICES,scenario_gesture,scenario_samples};
fn seed_stroke(device:&str,y:f64)->ScenarioStep{
    ScenarioStep::Gesture{tool:Some("phenix.ink.pen".into()),samples:scenario_samples(device,&[Point::new(35.,y),Point::new(95.,y)])}
}
fn select_first(device:&str)->ScenarioStep{
    ScenarioStep::Gesture{tool:Some(SELECT.into()),samples:scenario_samples(device,&[Point::new(65.,40.)])}
}
fn expectation(objects:usize,selection:usize)->ScenarioStep{
    ScenarioStep::Expect(ScenarioExpectation{objects:Some(objects),selection:Some(selection),..Default::default()})
}
fn region(y:f64,lasso:bool)->Vec<Point>{
    if lasso{vec![Point::new(15.,y-20.),Point::new(115.,y-20.),Point::new(115.,y+20.),Point::new(15.,y+20.),Point::new(15.,y-20.)]}
    else{vec![Point::new(15.,y-20.),Point::new(115.,y+20.)]}
}
fn selection_methods(lasso:bool)->Vec<ScenarioMethod>{
    let mut methods=vec![ScenarioMethod::pointer("tap"),ScenarioMethod::pointer(if lasso{"lasso"}else{"rectangle"}),ScenarioMethod::pointer("move")];
    if !lasso{
        methods.extend(["select-all","clear","copy","cut","paste","duplicate","delete"].into_iter().map(ScenarioMethod::action));
    }
    methods
}
fn action_step(operation:&str)->ScenarioStep{ScenarioStep::Action{tool:None,input:json!({"context":operation})}}
fn selection_scenarios(lasso:bool)->Vec<ToolScenario>{
    let mut out=vec![];
    for device in POINTER_DEVICES{
        for method in ["tap",if lasso{"lasso"}else{"rectangle"},"move"]{
            let mut steps=vec![seed_stroke(device,40.)];
            if method=="move"{
                steps.push(scenario_gesture(device,&[Point::new(65.,40.)]));
                steps.push(scenario_gesture(device,&[Point::new(65.,40.),Point::new(90.,65.)]));
                steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(1),selection:Some(1),transform:Some(Transform::translation(Point::new(25.,25.))),..Default::default()}));
            }else{
                steps.push(seed_stroke(device,100.));
                let points=if method=="tap"{vec![Point::new(65.,40.)]}else{region(40.,lasso)};
                steps.push(scenario_gesture(device,&points));
                steps.push(expectation(2,1));
            }
            out.push(ToolScenario{method:method.into(),device:(*device).into(),steps});
        }
    }
    if !lasso{
        for device in ACTION_DEVICES{
            for (method,op) in [("select-all","all"),("clear","clear"),("copy","copy"),("cut","cut"),("paste","paste"),("duplicate","duplicate"),("delete","delete")]{
                let mut steps=vec![seed_stroke("mouse",40.),seed_stroke("mouse",100.),select_first("mouse")];
                if op=="paste"{steps.push(action_step("copy"));}
                steps.push(action_step(op));
                let (n,selected,clipboard)=match op{
                    "all"=>(2,2,false),"clear"=>(2,0,false),"copy"=>(2,1,true),
                    "cut"=>(1,0,true),"paste"=>(3,1,true),"duplicate"=>(3,1,false),"delete"=>(1,0,false),_=>unreachable!()
                };
                steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(n),selection:Some(selected),clipboard:Some(clipboard),..Default::default()}));
                out.push(ToolScenario{method:method.into(),device:(*device).into(),steps});
            }
        }
    }
    out
}

use canvas_core::SelectionScope as Scope;
fn selection_scope(ctx:&ToolRead<'_>)->Scope{
    Scope::from_setting(&ctx.settings["scope"],ctx.authoring_context)
}
fn scoped_hit(ctx:&ToolRead<'_>,a:Point)->Result<Option<u64>>{
    let scope=selection_scope(ctx);
    if scope!=Scope::Construction{
        if let Some(id)=ctx.hit_test(a,8./ctx.view.scale)?{return Ok(Some(id));}
    }
    if scope!=Scope::Artwork{
        return ctx.nearest_selectable_reference(a,8./ctx.view.scale);
    }
    Ok(None)
}
fn scoped_region(ctx:&ToolRead<'_>,polygon:&[Point],contained:bool)->Result<BTreeSet<u64>>{
    let scope=selection_scope(ctx);
    let mut ids=BTreeSet::new();
    if scope!=Scope::Construction{ids.extend(ctx.region_hits_mode(polygon,contained)?);}
    if scope!=Scope::Artwork{ids.extend(ctx.reference_region_hits(polygon,contained)?);}
    Ok(ctx.selection_roots(&ids))
}
fn target(ctx:&ToolRead<'_>,a:Point)->Result<Option<u64>>{
    // Artwork retains frame-interior dragging. Reference-only geometry
    // must use its actual curve, defining points and adjustment handles,
    // otherwise empty corners of a diagonal guide become false targets.
    // The core adjustment resolver handles those controls before this
    // fallback; scoped_hit handles ordinary reference contact.
    for &id in ctx.selection {
        if ctx.document.editable_object(id).is_none()||!selection_scope(ctx).accepts(ctx,id)||ctx.is_reference_only(id){continue;}
        if let Some(o)=ctx.document.object(id){
            if let Some(frame)=canvas_core::object_frame(ctx,o)?{
                if frame.contains(a){return Ok(Some(id));}
            }
        }
    }
    scoped_hit(ctx,a)
}
fn decode(input:&Value)->Result<(Point,Point)> {
    Ok((serde_json::from_value(input["start"].clone())?,serde_json::from_value(input["end"].clone())?))
}
fn selection_outline(ctx:&ToolRead<'_>,id:u64,delta:Point,out:&mut Vec<Primitive>)->Result<()>{
    if let Some(o)=ctx.document.object(id){
        let mut o=o.clone();o.transform=o.transform.then(Transform::translation(delta));
        canvas_core::draw_selection_outline(ctx,&o,out)?;
    }
    Ok(())
}

impl Tool for Select {
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn radial_layout(&self,_:&ToolRead<'_>)->canvas_core::RadialLayout{
        use canvas_core::{RadialControl,RadialLayout};
        RadialLayout::Custom{controls:[("scope",75.),("strategy",75.),("operation",75.),("contained",60.),("alignment_distance",75.)].into_iter().map(|(key,angle)|RadialControl::new(key,angle)).collect(),palette:None}
    }
    fn selection_reference_overlay(&self)->bool{true}
    fn id(&self)-> &'static str { SELECT }
    fn label(&self)-> &'static str { "Normal" }
    fn icon(&self)->Option<&'static str>{Some("M 5 3.5 V 19 L 9 15.5 L 13 21 L 16 19 L 12.5 13.5 H 19.5 Z")}
    fn gesture(&self)->Option<&dyn GestureTool> { Some(self) }
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{
        let mut methods=selection_methods(false);
        methods.extend(["lasso","rotate-object","rotate-group","move-pivot"].into_iter().map(ScenarioMethod::pointer));
        for strategy in ["rectangle","lasso"]{
            for operation in ["new","add","subtract"]{
                for rule in ["touching","contained"]{
                    methods.push(ScenarioMethod::pointer(format!("membership-{strategy}-{operation}-{rule}")));
                }
            }
        }
        Ok(methods)
    }
    fn scenarios(&self)->Result<Vec<ToolScenario>>{
        let mut cases=selection_scenarios(false);
        for device in POINTER_DEVICES{
            cases.push(ToolScenario{method:"lasso".into(),device:(*device).into(),steps:vec![
                seed_stroke(device,40.),seed_stroke(device,100.),
                ScenarioStep::Action{tool:None,input:json!({"settings":{"strategy":"lasso"}})},
                scenario_gesture(device,&region(40.,true)),expectation(2,1)
            ]});
            for group in [false,true]{
                let mut steps=vec![seed_stroke(device,40.)];
                if group{steps.push(seed_stroke(device,100.));steps.push(action_step("all"));}
                else{steps.push(select_first(device));}
                steps.push(ScenarioStep::Action{tool:None,input:json!({"settings":{"rotation_step":0.,"rotation_follow_guides":false}})});
                let y=if group{70.}else{40.};
                let radius=y-14.;
                steps.push(scenario_gesture(device,&[Point::new(65.,14.),Point::new(65.+radius,y)]));
                steps.push(expectation(if group{2}else{1},if group{2}else{1}));
                steps.push(ScenarioStep::Check(|e|{if e.document().objects().iter().any(|o|o.transform.0[1].abs()<0.9){return Err("selection rotation handle did not rotate objects".into());}Ok(())}));
                cases.push(ToolScenario{method:if group{"rotate-group".into()}else{"rotate-object".into()},device:(*device).into(),steps});
            }
            cases.push(ToolScenario{method:"move-pivot".into(),device:(*device).into(),steps:vec![
                seed_stroke(device,40.),select_first(device),
                scenario_gesture(device,&[Point::new(75.,40.),Point::new(105.,60.)]),
                expectation(1,1),
                ScenarioStep::Check(|e|{
                    let read=e.read(SELECT);
                    let frame=canvas_core::group_frame(&read)?.ok_or("missing selection frame")?;
                    let p=canvas_core::selection_rotation_pivot(&read,frame);
                    if (p.x-frame.pivot().x-30.).abs()>1e-6||(p.y-frame.pivot().y-20.).abs()>1e-6{
                        return Err("pivot did not move independently".into());
                    }
                    Ok(())
                })
            ]});
            for (strategy,lasso) in [("rectangle",false),("lasso",true)]{
                for (operation,y,expected) in [("new",100.,1),("add",100.,2),("subtract",40.,0)]{
                    for contained in [false,true]{
                        let mut partial=region(y,lasso);
                        for p in &mut partial{if p.x<65.{p.x=65.;}}
                        let mut steps=vec![
                            seed_stroke(device,40.),seed_stroke(device,100.),select_first(device),
                            ScenarioStep::Action{tool:None,input:json!({"settings":{"strategy":strategy,"operation":operation,"contained":contained}})},
                            expectation(2,1),scenario_gesture(device,&partial),
                            expectation(2,if contained{if operation=="new"{0}else{1}}else{expected})
                        ];
                        if contained{
                            steps.extend([scenario_gesture(device,&region(y,lasso)),expectation(2,expected)]);
                        }
                        let rule=if contained{"contained"}else{"touching"};
                        cases.push(ToolScenario{method:format!("membership-{strategy}-{operation}-{rule}"),device:(*device).into(),steps});
                    }
                }
            }
        }
        Ok(cases)
    }
    fn object_controls(&self)->bool{true}
    fn selection_editor(&self)->bool{true}
    fn selection_scope(&self,ctx:&ToolRead<'_>)->Option<Scope>{Some(selection_scope(ctx))}
    fn validate_gesture_settings(&self,ctx:&ToolRead<'_>,patch:&Value)->Result<()>{
        let fields=patch.as_object().ok_or("invalid temporary selection settings")?;
        if fields.keys().any(|key|!matches!(key.as_str(),"strategy"|"operation"|"contained")){
            return Err("unsupported temporary selection setting".into());
        }
        canvas_core::update_parameter_overrides(&selection_parameters(false,ctx.profile),ctx.settings,patch)?;
        Ok(())
    }
    fn edit_selection_after_action(&self)->bool{true}
    fn global_context_menu(&self)->bool{true}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<canvas_core::ParameterPanel>>{
        canvas_core::ParameterPanel::new(selection_parameters(false,ctx.profile),ctx.settings)
    }
    fn touch_target(&self,_:&ToolRead<'_>,_:Point)->Result<bool>{Ok(true)}
    fn interaction_status(&self,ctx:&ToolRead<'_>)->Result<Option<canvas_core::InteractionStatus>>{
        let secondary=detach_crossing_choice(ctx,ctx.selection);
        let hint=if secondary.is_some(){"Follows both guides"}else{match selection_scope(ctx){
            Scope::Artwork=>"Artwork · tap or drag to select",
            Scope::Construction=>"Construction · tap or drag to select",
            Scope::Both=>"Artwork and construction · tap or drag to select",
        }};
        Ok(Some(canvas_core::InteractionStatus{hint:hint.into(),pending:false,cancel:None,back:None,confirm:None,accept_adjustment:None,secondary}))
    }
    fn context_menu(&self,ctx:&ToolRead<'_>,at:Point)->Result<Option<canvas_core::ToolMenu>>{
        let hit=target(ctx,at)?;
        let in_group=group_hit(ctx,at)?;
        // About one centimeter at nominal 96-dpi logical scaling.
        // Screen-space grace applies exclusively to an existing selection.
        let in_selected=!in_group
            && (ctx.selection.len()==1 || hit.is_none_or(|id|ctx.selection.contains(&id)))
            && ctx.selected_context_hit(at,38.)?;
        let ids:std::collections::BTreeSet<u64>=if in_group||in_selected{ctx.selection.clone()}else{match hit{
            Some(id) if ctx.selection.contains(&id)=>ctx.selection.clone(),
            Some(id)=>std::collections::BTreeSet::from([id]),
            None=>std::collections::BTreeSet::new(),
        }};
        selection_context_choices(ctx,at,&ids)
    }
    fn selection_context_menu(&self,ctx:&ToolRead<'_>,at:Point)->Result<Option<canvas_core::ToolMenu>>{
        if ctx.selection.is_empty(){return Ok(None);}
        selection_context_choices(ctx,at,ctx.selection)
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> {
        if let Some(settings)=input.get("settings"){
            *ctx.settings=canvas_core::update_parameter_overrides(&selection_parameters(false,ctx.profile),ctx.settings,settings)?;
            if settings.get("scope").is_some(){
                let read=ctx.read();
                let scope=selection_scope(&read);
                let selected=ctx.selection.iter().copied().filter(|id|scope.accepts(&read,*id)).collect();
                *ctx.selection=selected;
            }
            return Ok(());
        }
        if let Some(op)=input["context"].as_str(){return context_action(ctx,op,&input);}
        if let Some(combine)=Combine::from_settings(ctx.settings){
            let hits=membership_hits(&ctx.read(),&input)?;
            *ctx.selection=combine.apply(ctx.selection,&hits);
            return Ok(());
        }
        if let Some(region)=input.get("region"){
            let polygon:Vec<Point>=serde_json::from_value(region.clone())?;
            *ctx.selection=scoped_region(&ctx.read(),&polygon,ctx.settings["contained"].as_bool().unwrap_or(false))?;return Ok(());
        }
        let (a,b)=decode(&input)?;
        if let Some((_,change))=canvas_core::group_adjustment(&ctx.read(),a,b,false)?{
            return canvas_core::apply_group_adjustment(ctx,change);
        }
        if ctx.selection.len()==1{
            if let Some(edit)=canvas_core::adjustment_at(&ctx.read(),a,b,None)?{return canvas_core::apply_adjustment(ctx,&edit);}
        }
        let hit=target(&ctx.read(),a)?;
        ctx.selection.clear();
        if let Some(id)=hit {
            ctx.selection.insert(id);
            let delta=Point::new(b.x-a.x,b.y-a.y);
            if delta.x.hypot(delta.y)*ctx.view.scale>3. { let delta=ctx.read().aligned_translation(&std::collections::BTreeSet::from([id]),delta)?;canvas_core::apply_group_adjustment(ctx,Transform::translation(delta))?; }
        }
        Ok(())
    }
    fn pointer_hover(&self,ctx:&ToolRead<'_>,sample:PointerSample,out:&mut Vec<Primitive>)->Result<()> {
        if selection_scope(ctx)!=Scope::Artwork{
            ctx.draw_point_link_hover(sample.position,out)?;
        }
        Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()> {
        if ctx.selection.len()>1{
            if let Some(frame)=canvas_core::group_frame(ctx)?{frame.draw(ctx.view,out);canvas_core::draw_selection_pivot(canvas_core::selection_rotation_pivot(ctx,frame),ctx.view,out);}
        }else{for id in ctx.selection{canvas_core::adjustment_overlay(ctx,*id,out)?;}}
        Ok(())
    }
}
fn detach_crossing_choice(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>)->Option<canvas_core::MenuChoice>{
    let id=*ids.first()?;
    if ids.len()!=1||ctx.document.editable_object(id)?.intersection.is_none(){return None;}
    Some(canvas_core::MenuChoice{label:"Detach".into(),input:json!({"context":"detach-intersection","ids":ids})})
}
fn selection_context_choices(ctx:&ToolRead<'_>,at:Point,ids:&BTreeSet<u64>)->Result<Option<canvas_core::ToolMenu>>{
    let mut choices=vec![];
    if ids.len()==1{
        let id=*ids.first().unwrap();
        choices.push(canvas_core::MenuChoice{label:"Properties".into(),input:json!({"context":"properties","object":id.to_string()})});
        if let Ok((modes,active))=ctx.geometry_editing_representations(id){
            for mode in modes.into_iter().filter(|m|active.as_deref()!=Some(m.id)){
                choices.push(canvas_core::MenuChoice{label:format!("Edit as: {}",mode.label),input:json!({"context":"editing-representation","object":id.to_string(),"mode":mode.id})});
            }
        }
        if ctx.breakable_boundary(id)?{
            choices.push(canvas_core::MenuChoice{label:"Break apart into points and edges".into(),
                input:json!({"context":"break-boundary","object":id.to_string()})});
        }
        if let Ok(handles)=ctx.geometry_binding_handles(id){
            for handle in handles{
                choices.push(canvas_core::MenuChoice{label:format!("Detach {handle}"),input:json!({"context":"detach-handle","object":id.to_string(),"handle":handle})});
            }
        }
    }
    if let Some(action)=detach_crossing_choice(ctx,ids){choices.push(action);}
    for (label,op) in [("Copy","copy"),("Cut","cut"),("Duplicate","duplicate"),("Delete","delete")]{
        if !ids.is_empty(){choices.push(canvas_core::MenuChoice{label:label.into(),input:json!({"context":op,"ids":ids})});}
    }
    if ctx.clipboard.is_some(){choices.push(canvas_core::MenuChoice{label:"Paste here".into(),input:json!({"context":"paste","at":at})});}
    if choices.is_empty(){return Ok(None);}
    Ok(Some(canvas_core::ToolMenu{title:if ids.is_empty(){"Canvas"}else{"Selection"}.into(),choices}))
}
fn context_action(ctx:&mut ToolContext<'_>,op:&str,input:&Value)->Result<()>{
    if op=="paste"{
        let Some(fragment)=ctx.clipboard.clone() else{return Ok(());};
        let at=if input.get("at").is_some(){serde_json::from_value(input["at"].clone())?}else{let o=fragment.origin();let d=20./ctx.view.scale;Point::new(o.x+d,o.y+d)};
        *ctx.selection=fragment.paste(ctx,at)?;
        return Ok(());
    }
    if op=="clear"{ctx.selection.clear();return Ok(());}
    if op=="all"{
        let read=ctx.read();
        let scope=selection_scope(&read);
        let ids=ctx.document.objects().iter().filter(|o|ctx.document.editable_object(o.id).is_some()&&scope.accepts(&read,o.id)).map(|o|o.id).collect();
        *ctx.selection=ids;
        return Ok(());
    }
    let ids:BTreeSet<u64>=if input.get("ids").is_some(){serde_json::from_value(input["ids"].clone())?}
        else if let Some(id)=input["object"].as_str(){BTreeSet::from([id.parse::<u64>()?])}
        else{ctx.selection.clone()};
    if ids.is_empty(){return Ok(());}
    if op=="properties"{
        let id=input["object"].as_str().ok_or("missing property object")?.parse::<u64>()?;
        ctx.document.editable_object(id).ok_or("object not editable")?;
        ctx.selection.clear();ctx.selection.insert(id);return Ok(());
    }
    if op=="editing-representation"{
        if ids.len()!=1{return Err("select one object to change editing representation".into());}
        let mode=input["mode"].as_str().ok_or("missing editing representation")?;
        return canvas_core::set_geometry_editing_representation(ctx,*ids.first().unwrap(),mode);
    }
    if op=="break-boundary"{
        if ids.len()!=1{return Err("select one boundary to break apart".into());}
        return canvas_core::break_geometry_boundary(ctx,*ids.first().unwrap());
    }
    if op=="detach-handle"{
        if ids.len()!=1{return Err("select one object to detach a handle".into());}
        let id=*ids.first().unwrap();
        let handle=input["handle"].as_str().ok_or("missing handle")?;
        canvas_core::detach_geometry_handle(ctx,id,handle)?;
        *ctx.selection=ids;return Ok(());
    }
    if op=="adjust"{
        if ids.len()!=1{return Err("select one object to adjust".into());}
        let edit:canvas_core::Adjustment=serde_json::from_value(input["edit"].clone())?;
        if !ids.contains(&edit.id){return Err("adjustment target mismatch".into());}
        canvas_core::apply_adjustment(ctx,&edit)?;
        return Ok(());
    }
    if op=="set-property"{
        if ids.len()!=1{return Err("select one object to edit properties".into());}
        let id=*ids.first().unwrap();
        let change:canvas_core::PropertyChange=serde_json::from_value(input.get("change").ok_or("missing property change")?.clone())?;
        let edit=ctx.read().geometry_property_adjustment(id,&change)?;
        canvas_core::apply_adjustment(ctx,&edit)?;
        // Retain the user's selection of an appearance, not its hidden source.
        *ctx.selection=ids;return Ok(());
    }
    if op=="detach-intersection"{
        if ids.len()!=1{return Err("select one intersection point".into());}
        let id=*ids.first().unwrap();
        if !ctx.document.unbind_intersection(id)?{return Err("selected point is not an intersection".into());}
        *ctx.selection=ids;return Ok(());
    }
    if op=="delete"{
        if ids.iter().any(|id|!ctx.document.editable_object(*id).is_some()){return Err("selection not editable".into());}
        let companions=ctx.read().coupled_erase_ids(&ids);
        ctx.document.remove_many(&ids.union(&companions).copied().collect())?;
        ctx.selection.clear();return Ok(());
    }
    match op{
        "copy"=>{
            *ctx.clipboard=Some(canvas_core::ClipboardFragment::capture(&ctx.read(),&ids)?);
            *ctx.selection=ids;
        }
        "cut"=>{
            let (fragment,removed)=canvas_core::ClipboardFragment::capture_for_cut(&ctx.read(),&ids)?;
            ctx.document.remove_many(&removed)?;
            *ctx.clipboard=Some(fragment);
            ctx.selection.clear();
        }
        "duplicate"=>{
            let fragment=canvas_core::ClipboardFragment::capture(&ctx.read(),&ids)?;
            let at=fragment.origin();let shift=20./ctx.view.scale;
            *ctx.selection=fragment.paste(ctx,Point::new(at.x+shift,at.y+shift))?;
        }
        _=>return Err("unknown context action".into())
    }
    Ok(())
}
fn selection_parameters(lasso:bool,profile:canvas_core::InteractionProfile)->Vec<canvas_core::Parameter>{
    use canvas_core::{ChoiceIcon,Parameter};
    let icon=|path,accent|ChoiceIcon{path,accent};
    let rectangle="M 5.5 5 H 15.5 Q 17 5 17 6.5 V 16.5 Q 17 18 15.5 18 H 5.5 Q 4 18 4 16.5 V 6.5 Q 4 5 5.5 5 Z";
    let mut parameters=vec![
        Parameter::icon_choices("strategy","Selection strategy",json!(if lasso{"lasso"}else{"rectangle"}),vec![
            ("Rectangle",json!("rectangle"),icon("M 5.5 5 H 18.5 Q 20 5 20 6.5 V 17.5 Q 20 19 18.5 19 H 5.5 Q 4 19 4 17.5 V 6.5 Q 4 5 5.5 5 Z",None)),
            ("Lasso",json!("lasso"),icon("M 7 16 C 3 15 2.5 10 6 6 C 9.5 2 16.5 3.5 19.5 7 C 24 12.5 17 18 9 17 C 6 16.5 5 20.5 7.5 21 C 9.5 21.5 10.5 19 10 17",None))]),
        Parameter::icon_choices("operation","Selection operation",json!("new"),vec![
            ("New",json!("new"),icon(rectangle,None)),
            ("Add",json!("add"),icon(rectangle,Some("M 16 18.5 H 22 M 19 15.5 V 21.5"))),
            ("Subtract",json!("subtract"),icon(rectangle,Some("M 16 18.5 H 22")))]),
        Parameter::icon_choices("contained","Object inclusion",json!(false),vec![
            ("Touching",json!(false),icon("M 5 4 H 13 Q 15 4 15 6 V 14 Q 15 16 13 16 H 5 Q 3 16 3 14 V 6 Q 3 4 5 4 Z",Some("M 12 10 H 19 Q 21 10 21 12 V 19 Q 21 21 19 21 H 12 Q 10 21 10 19 V 12 Q 10 10 12 10 Z"))),
            ("Contained",json!(true),icon("M 5 3 H 19 Q 21 3 21 5 V 19 Q 21 21 19 21 H 5 Q 3 21 3 19 V 5 Q 3 3 5 3 Z",Some("M 8.5 7.5 H 15.5 Q 16.5 7.5 16.5 8.5 V 15.5 Q 16.5 16.5 15.5 16.5 H 8.5 Q 7.5 16.5 7.5 15.5 V 8.5 Q 7.5 7.5 8.5 7.5 Z")))])
    ];
    parameters.push(canvas_core::scope_parameter("Selection scope"));
    parameters.push(canvas_core::selection_frame_parameter());
    parameters.push(canvas_core::alignment_parameter(profile));
    parameters.extend(canvas_core::rotation_parameters_for(profile).into_iter().map(|p|p.advanced()));
    parameters
}
fn group_hit(ctx:&ToolRead<'_>,a:Point)->Result<bool>{
    if ctx.selection.len()<2{return Ok(false);}
    Ok(canvas_core::group_adjustment(ctx,a,a,false)?.is_some())
}
fn selection_input(samples:&[PointerSample],ctx:&ToolRead<'_>,default_lasso:bool)->Result<Value>{
    let lasso=ctx.settings["strategy"].as_str().map(|s|s=="lasso").unwrap_or(default_lasso);
    if Combine::from_settings(ctx.settings).is_some(){return membership_input(samples,ctx,lasso);}
    let(a,b)=canvas_core::gesture_points(samples,ctx)?;
    let moving=samples.iter().any(|s|{let p=ctx.view.to_document(s.position);(p.x-a.x).hypot(p.y-a.y)*ctx.view.scale>3.});
    if moving&&!group_hit(ctx,a)?{
        let adjust=ctx.selection.len()==1&&canvas_core::adjustment_at(ctx,a,a,None)?.is_some();
        // Rectangular selection starts in empty space. Lasso starts
        // anywhere except on an existing selection/adjustment handle.
        if !adjust&&(if lasso{!target(ctx,a)?.is_some_and(|id|ctx.selection.contains(&id))}else{target(ctx,a)?.is_none()}){
            let polygon=if lasso{canvas_core::document_samples(samples,ctx.view)?.into_iter().map(|s|s.position).collect::<Vec<_>>()}
                else{vec![a,Point::new(b.x,a.y),b,Point::new(a.x,b.y)]};
            if polygon.len()>=3{return Ok(json!({"region":polygon}));}
        }
    }
    Ok(json!({"start":a,"end":b}))
}
impl GestureTool for Select {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>> {selection_input(samples,ctx,false).map(Some)}
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview> {
        if let Some(combine)=Combine::from_settings(ctx.settings){return membership_preview(ctx,input,combine);}
        let mut preview=GesturePreview::new(ctx.view);
        preview.replace_overlay=true;
        if let Some(region)=input.get("region"){
            let points:Vec<Point>=serde_json::from_value(region.clone())?;
            for id in scoped_region(ctx,&points,ctx.settings["contained"].as_bool().unwrap_or(false))?{
                selection_outline(ctx,id,Point::new(0.,0.),&mut preview.paths)?;
            }
            if let Some(first)=points.first(){
                let mut commands=vec![PathCommand::Move(*first)];
                commands.extend(points.iter().skip(1).copied().map(PathCommand::Line));commands.push(PathCommand::Close);
                preview.paths.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.5/ctx.view.scale,opacity:1.})});
            }
            return Ok(preview);
        }
        let (a,b)=decode(input)?;
        if let Some((frame,change,feedback))=canvas_core::group_adjustment_with_feedback(ctx,a,b,false)?{
            let mut preview=canvas_core::preview_group_adjustment(ctx,frame,change)?;
            feedback.draw(ctx.view,&mut preview.paths);
            return Ok(preview);
        }
        if ctx.selection.len()==1{
            if let Some((edit,feedback))=canvas_core::adjustment_with_feedback(ctx,a,b,None)?{let mut preview=canvas_core::preview_adjustment(ctx,&edit)?;feedback.draw(ctx.view,&mut preview.paths);return Ok(preview);}
        }
        if let Some(id)=target(ctx,a)? {
            let mut delta=Point::new(b.x-a.x,b.y-a.y);
            if delta.x.hypot(delta.y)*ctx.view.scale<=3. {delta=Point::new(0.,0.);}else{let aligned=ctx.translation_alignment(&std::collections::BTreeSet::from([id]),delta)?;delta=aligned.delta;canvas_core::draw_alignment_guides(&aligned.guides,ctx.view,&mut preview.paths);}
            preview.object_transforms=canvas_core::geometry_transform_plan(ctx,&BTreeSet::from([id]),Transform::translation(delta))?;
            selection_outline(ctx,id,delta,&mut preview.paths)?;
        }
        Ok(preview)
    }
}
/// Selection combination is semantic, not a physical keyboard modifier.
/// The same implementation handles persistent and temporary settings.
#[derive(Clone,Copy)]
enum Combine { Add, Subtract }
impl Combine {
    fn from_settings(settings:&Value)->Option<Self>{
        match settings["operation"].as_str(){Some("add")=>Some(Self::Add),Some("subtract")=>Some(Self::Subtract),_=>None}
    }
    fn apply(self,base:&BTreeSet<u64>,hits:&BTreeSet<u64>)->BTreeSet<u64>{
        match self{
            Self::Add=>base.union(hits).copied().collect(),
            Self::Subtract=>base.difference(hits).copied().collect(),
        }
    }
}
fn membership_hits(c:&ToolRead<'_>,v:&Value)->Result<BTreeSet<u64>>{
    if let Some(region)=v.get("region"){
        let polygon:Vec<Point>=serde_json::from_value(region.clone())?;
        return scoped_region(c,&polygon,v["contained"].as_bool().or_else(||c.settings["contained"].as_bool()).unwrap_or(false));
    }
    let at:Point=serde_json::from_value(v["at"].clone())?;
    Ok(scoped_hit(c,at)?.into_iter().collect())
}
fn membership_input(s:&[PointerSample],c:&ToolRead<'_>,lasso:bool)->Result<Value>{
        let(a,b)=canvas_core::gesture_points(s,c)?;
        let moving=s.iter().any(|s|{let p=c.view.to_document(s.position);(p.x-a.x).hypot(p.y-a.y)*c.view.scale>3.});
        if moving{
            let polygon=if lasso{canvas_core::document_samples(s,c.view)?.into_iter().map(|s|s.position).collect::<Vec<_>>()}
                else{vec![a,Point::new(b.x,a.y),b,Point::new(a.x,b.y)]};
            if polygon.len()>=3{return Ok(json!({"region":polygon,"contained":c.settings["contained"].as_bool().unwrap_or(false)}));}
        }
        Ok(json!({"at":a}))
}
fn membership_preview(c:&ToolRead<'_>,v:&Value,combine:Combine)->Result<GesturePreview>{
        let mut p=GesturePreview::new(c.view);p.replace_overlay=true;
        let hits=membership_hits(c,v)?;
        for id in combine.apply(c.selection,&hits){
            selection_outline(c,id,Point::new(0.,0.),&mut p.paths)?;
        }
        if let Some(region)=v.get("region"){
            let points:Vec<Point>=serde_json::from_value(region.clone())?;
            if let Some(first)=points.first(){
                let mut commands=vec![PathCommand::Move(*first)];
                commands.extend(points.iter().skip(1).copied().map(PathCommand::Line));commands.push(PathCommand::Close);
                p.paths.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.5/c.view.scale,opacity:1.})});
            }
        }
        Ok(p)
}
#[cfg(test)]
mod combination_tests{
    use super::*;
    #[test] fn membership_operations(){
        let base=BTreeSet::from([1,2]);let hits=BTreeSet::from([2,3]);
        assert_eq!(Combine::Add.apply(&base,&hits),BTreeSet::from([1,2,3]));
        assert_eq!(Combine::Subtract.apply(&base,&hits),BTreeSet::from([1]));
        assert_eq!(Combine::Add.apply(&base,&BTreeSet::new()),base);
    }
}

mod catalog;
pub struct SelectionPlugin;
impl phenix_plugin::PluginInstance for SelectionPlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure> {
        r.add(ToolContribution(Box::new(Select)))?;
        r.add(ToolContribution(Box::new(Delete)))?;
        r.add(canvas_core::Workspace::new("phenix.selection.workspace", "Selection", &[SELECT,DELETE]))?;
        r.add(catalog::catalog())
    }
}

pub const DELETE:&str="phenix.selection.delete";
pub struct Delete;
impl Tool for Delete {
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::SIDEBAR_SURFACE]}
    fn id(&self)-> &'static str { DELETE }
    fn scenarios(&self)->Result<Vec<ToolScenario>>{Ok(ACTION_DEVICES.iter().map(|device|ToolScenario{method:"action".into(),device:(*device).into(),steps:vec![seed_stroke("mouse",40.),select_first("mouse"),ScenarioStep::Action{tool:None,input:Value::Null},expectation(0,0)]}).collect())}
    fn label(&self)-> &'static str { "Delete" }
    fn icon(&self)->Option<&'static str>{Some("M 4 6 H 20 M 9 6 V 4 H 15 V 6 M 6 6 L 7 18 Q 7 20 9 20 H 15 Q 17 20 17 18 L 18 6 M 10 9.5 V 16.5 M 14 9.5 V 16.5")}
    fn apply(&self,ctx:&mut ToolContext<'_>,_:Value)->Result<()> {
        let companions=ctx.read().coupled_erase_ids(ctx.selection);
        let ids=ctx.selection.union(&companions).copied().collect();
        ctx.document.remove_many(&ids)?;
        ctx.selection.clear(); Ok(())
    }
}
