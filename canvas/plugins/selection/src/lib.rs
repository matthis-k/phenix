use canvas_core::{Color, GesturePreview, GestureTool, PathCommand, Point, PointerSample, Primitive, Result, Stroke, Tool, ToolContext, ToolContribution, ToolRead, Viewport, Transform};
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

pub const ADD:&str="phenix.selection.add";
pub const SUBTRACT:&str="phenix.selection.subtract";
pub const LASSO_ADD:&str="phenix.selection.lasso_add";
pub const LASSO_SUBTRACT:&str="phenix.selection.lasso_subtract";
fn target(ctx:&ToolRead<'_>,a:Point)->Result<Option<u64>>{
    // Once selected, the interior of its outline is also a drag handle.
    for &id in ctx.selection {
        if !ctx.document.editable_object(id).is_some(){continue;}
        if let Some([x,y,r,b])=ctx.bounds(id)?{
            let pad=4./ctx.view.scale;
            if a.x>=x-pad&&a.x<=r+pad&&a.y>=y-pad&&a.y<=b+pad{return Ok(Some(id));}
        }
    }
    ctx.hit_test(a,8./ctx.view.scale)
}
fn decode(input:&Value)->Result<(Point,Point)> {
    Ok((serde_json::from_value(input["start"].clone())?,serde_json::from_value(input["end"].clone())?))
}
fn outline(bounds:[f64;4],delta:Point,view:Viewport)->Primitive {
    let [x,y,max_x,max_y]=bounds; let pad=4./view.scale;
    let p=|a,b|Point::new(a+delta.x,b+delta.y);
    Primitive::Path { commands:vec![PathCommand::Move(p(x-pad,y-pad)),PathCommand::Line(p(max_x+pad,y-pad)),PathCommand::Line(p(max_x+pad,max_y+pad)),PathCommand::Line(p(x-pad,max_y+pad)),PathCommand::Close],fill:None,stroke:Some(Stroke {color:Color(70,140,230),width:1.5/view.scale, opacity: 1. }) }
}
impl Tool for Select {
    fn id(&self)-> &'static str { SELECT }
    fn label(&self)-> &'static str { "Select" }
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.selection.tools",label:"Selection"})}
    fn icon(&self)->Option<&'static str>{Some("M 4 2 L 4 20 L 9 15 L 14 22 L 17 20 L 13 13 L 21 13 Z")}
    fn gesture(&self)->Option<&dyn GestureTool> { Some(self) }
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{
        let mut methods=selection_methods(false);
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
    fn edit_selection_after_action(&self)->bool{true}
    fn global_context_menu(&self)->bool{true}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<canvas_core::ParameterPanel>>{
        canvas_core::ParameterPanel::new(selection_parameters(false),ctx.settings)
    }
    fn touch_target(&self,_:&ToolRead<'_>,_:Point)->Result<bool>{Ok(true)}
    fn interaction_status(&self,_:&ToolRead<'_>)->Result<Option<canvas_core::InteractionStatus>>{
        Ok(Some(canvas_core::InteractionStatus{hint:"Tap object · drag empty area to select · hold for actions · two fingers navigate".into(),pending:false,cancel:None,back:None,confirm:None}))
    }
    fn context_menu(&self,ctx:&ToolRead<'_>,at:Point)->Result<Option<canvas_core::ToolMenu>>{
        let hit=target(ctx,at)?;
        let in_group=group_hit(ctx,at)?;
        let ids:std::collections::BTreeSet<u64>=if in_group{ctx.selection.clone()}else{match hit{
            Some(id) if ctx.selection.contains(&id)=>ctx.selection.clone(),
            Some(id)=>std::collections::BTreeSet::from([id]),
            None=>std::collections::BTreeSet::new(),
        }};
        let mut choices=vec![];
        for (label,op) in [("Copy","copy"),("Cut","cut"),("Duplicate","duplicate"),("Delete","delete")]{
            if !ids.is_empty(){choices.push(canvas_core::MenuChoice{label:label.into(),input:json!({"context":op,"ids":ids})});}
        }
        if ctx.clipboard.is_some(){choices.push(canvas_core::MenuChoice{label:"Paste here".into(),input:json!({"context":"paste","at":at})});}
        if choices.is_empty(){return Ok(None);}
        Ok(Some(canvas_core::ToolMenu{title:if ids.is_empty(){"Canvas"}else{"Selection"}.into(),choices}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> {
        if let Some(settings)=input.get("settings"){*ctx.settings=canvas_core::resolve_parameters(&selection_parameters(false),settings)?;return Ok(());}
        if let Some(op)=input["context"].as_str(){return context_action(ctx,op,&input);}
        if let Some(combine)=Combine::from_settings(ctx.settings){
            let hits=membership_hits(&ctx.read(),&input)?;
            *ctx.selection=combine.apply(ctx.selection,&hits);
            return Ok(());
        }
        if let Some(region)=input.get("region"){
            let polygon:Vec<Point>=serde_json::from_value(region.clone())?;
            *ctx.selection=ctx.read().region_hits_mode(&polygon,ctx.settings["contained"].as_bool().unwrap_or(false))?;return Ok(());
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
            if delta.x.hypot(delta.y)*ctx.view.scale>3. { ctx.document.translate(id,delta)?; }
        }
        Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()> {
        if ctx.selection.len()>1{
            if let Some(frame)=canvas_core::group_frame(ctx)?{frame.draw(ctx.view,out);}
        }else{for id in ctx.selection{canvas_core::adjustment_overlay(ctx,*id,out)?;}}
        Ok(())
    }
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
        *ctx.selection=ctx.document.objects().iter().filter(|o|ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible&&!l.locked)).map(|o|o.id).collect();
        return Ok(());
    }
    let ids:BTreeSet<u64>=if input.get("ids").is_some(){serde_json::from_value(input["ids"].clone())?}else{ctx.selection.clone()};
    if ids.is_empty(){return Ok(());}
    if op=="delete"{
        if ids.iter().any(|id|!ctx.document.editable_object(*id).is_some()){return Err("selection not editable".into());}
        ctx.document.remove_many(&ids)?;ctx.selection.clear();return Ok(());
    }
    let fragment=canvas_core::ClipboardFragment::capture(&ctx.read(),&ids)?;
    match op{
        "copy"=>{*ctx.clipboard=Some(fragment);*ctx.selection=ids;}
        "cut"=>{ctx.document.remove_many(&ids)?;*ctx.clipboard=Some(fragment);ctx.selection.clear();}
        "duplicate"=>{let at=fragment.origin();let shift=20./ctx.view.scale;*ctx.selection=fragment.paste(ctx,Point::new(at.x+shift,at.y+shift))?;}
        _=>return Err("unknown context action".into())
    }
    Ok(())
}
fn selection_parameters(lasso:bool)->Vec<canvas_core::Parameter>{
    use canvas_core::{ChoiceIcon,Parameter};
    let icon=|path,accent|ChoiceIcon{path,accent};
    let rectangle="M 3 4 L 18 4 L 18 19 L 3 19 Z";
    vec![
        Parameter::icon_choices("strategy","Selection strategy",json!(if lasso{"lasso"}else{"rectangle"}),vec![
            ("Rectangle",json!("rectangle"),icon("M 3 4 L 21 4 L 21 20 L 3 20 Z",None)),
            ("Lasso",json!("lasso"),icon("M 5 16 C 1 10 5 3 13 3 C 20 3 23 8 21 13 C 19 17 12 17 7 17 M 7 17 C 3 21 9 23 10 17",None))]),
        Parameter::icon_choices("operation","Selection operation",json!("new"),vec![
            ("New",json!("new"),icon(rectangle,None)),
            ("Add",json!("add"),icon(rectangle,Some("M 15 19 L 23 19 M 19 15 L 19 23"))),
            ("Subtract",json!("subtract"),icon(rectangle,Some("M 15 19 L 23 19")))]),
        Parameter::icon_choices("contained","Object inclusion",json!(false),vec![
            ("Touching",json!(false),icon("M 2 3 L 16 3 L 16 17 L 2 17 Z",Some("M 10 10 L 22 10 L 22 22 L 10 22 Z"))),
            ("Contained",json!(true),icon("M 2 2 L 22 2 L 22 22 L 2 22 Z",Some("M 7 7 L 17 7 L 17 17 L 7 17 Z")))])
    ]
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
            if let Some(first)=points.first(){
                let mut commands=vec![PathCommand::Move(*first)];
                commands.extend(points.iter().skip(1).copied().map(PathCommand::Line));commands.push(PathCommand::Close);
                preview.paths.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.5/ctx.view.scale,opacity:1.})});
            }
            return Ok(preview);
        }
        let (a,b)=decode(input)?;
        if let Some((frame,change))=canvas_core::group_adjustment(ctx,a,b,false)?{
            return canvas_core::preview_group_adjustment(ctx,frame,change);
        }
        if ctx.selection.len()==1{
            if let Some(edit)=canvas_core::adjustment_at(ctx,a,b,None)?{return canvas_core::preview_adjustment(ctx,&edit);}
        }
        if let Some(id)=target(ctx,a)? {
            let mut delta=Point::new(b.x-a.x,b.y-a.y);
            if delta.x.hypot(delta.y)*ctx.view.scale<=3. {delta=Point::new(0.,0.);}
            if let Some(object)=ctx.document.object(id){
                let transform=object.transform.then(Transform::translation(delta));
                preview.object_transforms.insert(id,transform);
            }
            if let Some(bounds)=ctx.bounds(id)? { preview.paths.push(outline(bounds,delta,ctx.view)); }
        }
        Ok(preview)
    }
}
pub const LASSO:&str="phenix.selection.lasso";
pub struct Lasso;
impl Tool for Lasso{
    fn id(&self)->&'static str{LASSO}
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{Ok(selection_methods(true))}
    fn scenarios(&self)->Result<Vec<ToolScenario>>{Ok(selection_scenarios(true))}
    fn label(&self)->&'static str{"Lasso"}
    fn group(&self)->Option<canvas_core::ToolGroup>{Select.group()}
    fn icon(&self)->Option<&'static str>{Some("M 5 16 C 1 10 5 3 13 3 C 20 3 23 8 21 13 C 19 17 12 17 7 17 M 7 17 C 3 21 9 23 10 17")}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn object_controls(&self)->bool{true}
    fn touch_target(&self,c:&ToolRead<'_>,p:Point)->Result<bool>{Select.touch_target(c,p)}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,c:&ToolRead<'_>)->Result<Option<canvas_core::ParameterPanel>>{canvas_core::ParameterPanel::new(selection_parameters(true),c.settings)}
    fn context_menu(&self,c:&ToolRead<'_>,p:Point)->Result<Option<canvas_core::ToolMenu>>{Select.context_menu(c,p)}
    fn apply(&self,c:&mut ToolContext<'_>,v:Value)->Result<()>{
        if let Some(settings)=v.get("settings"){*c.settings=canvas_core::resolve_parameters(&selection_parameters(true),settings)?;return Ok(());}
        Select.apply(c,v)
    }
    fn overlay(&self,c:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{Select.overlay(c,out)}
    fn interaction_status(&self,_:&ToolRead<'_>)->Result<Option<canvas_core::InteractionStatus>>{
        Ok(Some(canvas_core::InteractionStatus{hint:"Draw around objects · drag selection to move · hold for actions".into(),pending:false,cancel:None,back:None,confirm:None}))
    }
}
impl GestureTool for Lasso{
    fn input(&self,s:&[PointerSample],c:&ToolRead<'_>)->Result<Option<Value>>{selection_input(s,c,true).map(Some)}
    fn preview(&self,c:&ToolRead<'_>,v:&Value)->Result<GesturePreview>{Select.preview(c,v)}
}
pub const ROTATE:&str="phenix.selection.rotate";
pub struct Rotate;
fn rotation_target(ctx:&ToolRead<'_>,at:Point)->Result<Option<u64>>{
    // A selected object can be rotated by dragging anywhere around its pivot.
    if let Some(id)=ctx.selection.iter().copied().find(|id|ctx.document.editable_object(*id).is_some()){return Ok(Some(id));}
    target(ctx,at)
}
fn rotation(ctx:&ToolRead<'_>,a:Point,b:Point)->Result<Option<(u64,Point,Transform)>>{
    let Some(id)=rotation_target(ctx,a)? else{return Ok(None);};
    let object=ctx.document.object(id).ok_or("unknown object")?;
    let Some(frame)=canvas_core::object_frame(ctx,object)?else{return Ok(None);};
    let pivot=frame.pivot();
    let angle=if (a.x-b.x).hypot(a.y-b.y)*ctx.view.scale<=3.{0.}
        else{Transform::angle_between(pivot,a,b).unwrap_or(0.)};
    let transform=if angle==0.{object.transform}else{object.transform.then(Transform::rotation_about(pivot,angle))};
    Ok(Some((id,pivot,transform)))
}
fn pivot_marker(p:Point,view:Viewport)->Primitive{
    let r=5./view.scale;
    Primitive::Path{commands:vec![PathCommand::Move(Point::new(p.x-r,p.y)),PathCommand::Line(Point::new(p.x+r,p.y)),PathCommand::Move(Point::new(p.x,p.y-r)),PathCommand::Line(Point::new(p.x,p.y+r))],fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1.5/view.scale,opacity:1.})}
}
impl Tool for Rotate {
    fn id(&self)->&'static str{ROTATE}
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{Ok(vec![ScenarioMethod::pointer("rotate-object"),ScenarioMethod::pointer("rotate-group")])}
    fn scenarios(&self)->Result<Vec<ToolScenario>>{
        let mut out=vec![];
        for device in POINTER_DEVICES{
            for method in ["rotate-object","rotate-group"]{
                let group=method=="rotate-group";
                let mut steps=vec![seed_stroke(device,40.)];
                if group{
                    steps.push(seed_stroke(device,100.));
                    steps.push(ScenarioStep::Action{tool:Some(SELECT.into()),input:json!({"context":"all"})});
                }else{steps.push(select_first(device));}
                let y=if group{70.}else{40.};
                steps.push(scenario_gesture(device,&[Point::new(125.,y),Point::new(65.,y+60.)]));
                steps.push(expectation(if group{2}else{1},if group{2}else{1}));
                steps.push(ScenarioStep::Check(|e|{if e.document().objects().iter().any(|o|o.transform.0[1].abs()<0.9){return Err("object did not rotate by about 90 degrees".into());}Ok(())}));
                out.push(ToolScenario{method:method.into(),device:(*device).into(),steps});
            }
        }
        Ok(out)
    }
    fn label(&self)->&'static str{"Rotate"}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.selection.tools",label:"Selection"})}
    fn icon(&self)->Option<&'static str>{Some("M 20 9 C 18 1 6 1 3 9 C 0 18 12 24 18 17 M 20 3 L 20 9 L 14 9 M 9 10 L 15 10 L 15 16 L 9 16 Z")}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        let (a,b)=decode(&input)?;
        if let Some((_,change))=canvas_core::group_adjustment(&ctx.read(),a,b,true)?{
            return canvas_core::apply_group_adjustment(ctx,change);
        }
        if let Some((id,_,transform))=rotation(&ctx.read(),a,b)?{
            ctx.document.set_transform(id,transform)?;
            ctx.selection.clear();ctx.selection.insert(id);
        }
        Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        if ctx.selection.len()>1{
            if let Some(frame)=canvas_core::group_frame(ctx)?{frame.draw(ctx.view,out);out.push(pivot_marker(frame.pivot(),ctx.view));}
        }else if let Some(id)=ctx.selection.iter().next(){
            if let Some(object)=ctx.document.object(*id){
                if let Some(frame)=canvas_core::object_frame(ctx,object)?{
                    frame.draw(ctx.view,out);
                    out.push(pivot_marker(frame.pivot(),ctx.view));
                }
            }
        }
        Ok(())
    }
}
impl GestureTool for Rotate{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{let(a,b)=canvas_core::gesture_points(samples,ctx)?;Ok(Some(json!({"start":a,"end":b})))}
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let (a,b)=decode(input)?;
        if let Some((frame,change))=canvas_core::group_adjustment(ctx,a,b,true)?{
            let pivot=frame.pivot();
            let mut preview=canvas_core::preview_group_adjustment(ctx,frame,change)?;
            preview.paths.push(pivot_marker(pivot,ctx.view));
            return Ok(preview);
        }
        let mut p=GesturePreview::new(ctx.view);p.replace_overlay=true;
        if let Some((id,pivot,transform))=rotation(ctx,a,b)?{
            p.object_transforms.insert(id,transform);
            if let Some(o)=ctx.document.object(id){let mut o=o.clone();o.transform=transform;if let Some(frame)=canvas_core::object_frame(ctx,&o)?{frame.draw(ctx.view,&mut p.paths);}}
            p.paths.push(pivot_marker(pivot,ctx.view));
        }
        Ok(p)
    }
}

/// Selection combination is semantic, not a physical keyboard modifier.
/// These ordinary contributed gesture variants share one implementation.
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
struct SelectionVariant { id:&'static str,label:&'static str,combine:Combine,lasso:bool }
fn membership_hits(c:&ToolRead<'_>,v:&Value)->Result<BTreeSet<u64>>{
    if let Some(region)=v.get("region"){
        let polygon:Vec<Point>=serde_json::from_value(region.clone())?;
        return c.region_hits_mode(&polygon,v["contained"].as_bool().or_else(||c.settings["contained"].as_bool()).unwrap_or(false));
    }
    let at:Point=serde_json::from_value(v["at"].clone())?;
    Ok(c.hit_test(at,8./c.view.scale)?.into_iter().collect())
}
impl Tool for SelectionVariant{
    fn id(&self)->&'static str{self.id}
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{Ok(vec![ScenarioMethod::pointer("tap"),ScenarioMethod::pointer(if self.lasso{"lasso"}else{"rectangle"})])}
    fn scenarios(&self)->Result<Vec<ToolScenario>>{
        let mut cases=vec![];
        for device in POINTER_DEVICES{
            for method in ["tap",if self.lasso{"lasso"}else{"rectangle"}]{
                let add=matches!(self.combine,Combine::Add);
                let y=if add{100.}else{40.};
                let points=if method=="tap"{vec![Point::new(65.,y)]}else{region(y,self.lasso)};
                cases.push(ToolScenario{method:method.into(),device:(*device).into(),steps:vec![seed_stroke(device,40.),seed_stroke(device,100.),select_first(device),scenario_gesture(device,&points),expectation(2,if add{2}else{0})]});
            }
        }
        Ok(cases)
    }
    fn label(&self)->&'static str{self.label}
    fn group(&self)->Option<canvas_core::ToolGroup>{Select.group()}
    fn icon(&self)->Option<&'static str>{if self.lasso{Lasso.icon()}else{Select.icon()}}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn apply(&self,c:&mut ToolContext<'_>,v:Value)->Result<()>{
        if let Some(settings)=v.get("settings"){*c.settings=canvas_core::resolve_parameters(&selection_parameters(self.lasso),settings)?;return Ok(());}
        let hits=membership_hits(&c.read(),&v)?;
        *c.selection=self.combine.apply(c.selection,&hits);Ok(())
    }
    fn overlay(&self,c:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{Select.overlay(c,out)}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,c:&ToolRead<'_>)->Result<Option<canvas_core::ParameterPanel>>{canvas_core::ParameterPanel::new(selection_parameters(self.lasso),c.settings)}
}
impl GestureTool for SelectionVariant{
    fn input(&self,s:&[PointerSample],c:&ToolRead<'_>)->Result<Option<Value>>{membership_input(s,c,self.lasso).map(Some)}
    fn preview(&self,c:&ToolRead<'_>,v:&Value)->Result<GesturePreview>{membership_preview(c,v,self.combine)}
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
            if let Some(b)=c.bounds(id)?{p.paths.push(outline(b,Point::new(0.,0.),c.view));}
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

pub struct SelectionPlugin;
impl phenix_plugin::PluginInstance for SelectionPlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure> {
        r.add(ToolContribution(Box::new(Select)))?;
        r.add(ToolContribution(Box::new(AreaCapture)))?;
        r.add(ToolContribution(Box::new(Lasso)))?;
        r.add(ToolContribution(Box::new(Delete)))?;
        r.add(ToolContribution(Box::new(Rotate)))?;
        for (id,label,combine,lasso) in [
            (ADD,"Add selection",Combine::Add,false),(SUBTRACT,"Subtract selection",Combine::Subtract,false),
            (LASSO_ADD,"Add lasso",Combine::Add,true),(LASSO_SUBTRACT,"Subtract lasso",Combine::Subtract,true),
        ]{r.add(ToolContribution(Box::new(SelectionVariant{id,label,combine,lasso})))?;}
        r.add(canvas_core::Workspace::new("phenix.selection.workspace", "Selection", &[SELECT,LASSO,ROTATE,DELETE,AREA_CAPTURE]))
    }
}

pub const DELETE:&str="phenix.selection.delete";
pub struct Delete;
impl Tool for Delete {
    fn id(&self)-> &'static str { DELETE }
    fn scenarios(&self)->Result<Vec<ToolScenario>>{Ok(ACTION_DEVICES.iter().map(|device|ToolScenario{method:"action".into(),device:(*device).into(),steps:vec![seed_stroke("mouse",40.),select_first("mouse"),ScenarioStep::Action{tool:None,input:Value::Null},expectation(0,0)]}).collect())}
    fn label(&self)-> &'static str { "Delete" }
    fn icon(&self)->Option<&'static str>{Some("M 3 6 L 21 6 M 8 6 L 8 3 L 16 3 L 16 6 M 5 6 L 7 21 L 17 21 L 19 6 M 10 9 L 10 17 M 14 9 L 14 17")}
    fn apply(&self,ctx:&mut ToolContext<'_>,_:Value)->Result<()> {
        ctx.document.remove_many(ctx.selection)?;
        ctx.selection.clear(); Ok(())
    }
}

pub const AREA_CAPTURE:&str="phenix.selection.area-capture";
struct AreaCapture;
use canvas_core::{CaptureRegion,CaptureDestination,ImageCapture,Parameter,ParameterPanel,InteractionStatus,ToolMenu,MenuChoice};
fn capture_parameters()->Vec<Parameter>{
    vec![Parameter::icon_choices("rotated","Capture shape",json!(false),vec![
        ("Rectangle",json!(false),canvas_core::ChoiceIcon{path:"M 3 5 L 21 5 L 21 19 L 3 19 Z",accent:None}),
        ("Rotated rectangle",json!(true),canvas_core::ChoiceIcon{path:"M 3 13 L 13 3 L 21 11 L 11 21 Z",accent:None})
    ])]
}
fn capture_region(ctx:&ToolRead<'_>)->Option<CaptureRegion>{
    serde_json::from_value(ctx.settings["region"].clone()).ok()
}
fn capture_baseline(ctx:&ToolRead<'_>)->Option<[Point;2]>{
    serde_json::from_value(ctx.settings["baseline"].clone()).ok()
}
fn capture_outline(region:CaptureRegion,view:Viewport,out:&mut Vec<Primitive>){
    let [a,b,c,d]=region.corners();
    out.push(Primitive::Path{commands:vec![PathCommand::Move(a),PathCommand::Line(b),PathCommand::Line(c),PathCommand::Line(d),PathCommand::Close],
        fill:None,stroke:Some(Stroke{color:Color(30,112,222),width:2./view.scale,opacity:1.})});
}
fn baseline_outline([a,b]:[Point;2],view:Viewport,out:&mut Vec<Primitive>){
    out.push(Primitive::Path{commands:vec![PathCommand::Move(a),PathCommand::Line(b)],fill:None,stroke:Some(Stroke{color:Color(30,112,222),width:2./view.scale,opacity:1.})});
}
fn capture_choices()->Vec<MenuChoice>{
    vec![MenuChoice{label:"Copy image to clipboard".into(),input:json!({"capture":"clipboard"})},
         MenuChoice{label:"Export PNG".into(),input:json!({"capture":"export"})},
         MenuChoice{label:"Clear area".into(),input:json!({"clear":true})}]
}
impl Tool for AreaCapture{
    fn id(&self)->&'static str{AREA_CAPTURE}
    fn label(&self)->&'static str{"Capture area"}
    fn icon(&self)->Option<&'static str>{Some("M 8 3 L 3 3 L 3 8 M 16 3 L 21 3 L 21 8 M 21 16 L 21 21 L 16 21 M 8 21 L 3 21 L 3 16 M 7 7 L 17 7 L 17 17 L 7 17 Z M 7 15 L 11 11 L 14 14 L 17 11")}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{ParameterPanel::new(capture_parameters(),&ctx.settings["parameters"])}
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<ToolMenu>>{Ok(Some(ToolMenu{title:"Capture area".into(),choices:if capture_region(ctx).is_some(){capture_choices()}else{vec![]}}))}
    fn interaction_status(&self,ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        let baseline=capture_baseline(ctx).is_some();let ready=capture_region(ctx).is_some();
        let rotated=ctx.settings["parameters"]["rotated"].as_bool().unwrap_or(false);
        Ok(Some(InteractionStatus{hint:if ready{"Hold inside area for copy/export · drag to replace"}else if baseline{"Tap or drag to set rectangle depth"}else if rotated{"Drag the first edge of the capture area"}else{"Drag a rectangle to capture visible content"}.into(),
            pending:baseline||ready,cancel:(baseline||ready).then(||json!({"clear":true})),back:None,confirm:None}))
    }
    fn context_menu(&self,ctx:&ToolRead<'_>,at:Point)->Result<Option<ToolMenu>>{
        Ok(capture_region(ctx).filter(|r|r.contains(at)).map(|_|ToolMenu{title:"Capture area".into(),choices:capture_choices()}))
    }
    fn image_capture(&self,ctx:&ToolRead<'_>,input:&Value)->Result<Option<ImageCapture>>{
        let Some(destination)=input.get("capture")else{return Ok(None);};
        let destination=serde_json::from_value(destination.clone())?;
        let region=capture_region(ctx).ok_or("select a capture area first")?;
        Ok(Some(ImageCapture{region,destination}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if !ctx.settings.is_object(){*ctx.settings=json!({});}
        if let Some(parameters)=input.get("settings"){
            ctx.settings["parameters"]=canvas_core::resolve_parameters(&capture_parameters(),parameters)?;
            ctx.settings["baseline"]=Value::Null;ctx.settings["region"]=Value::Null;
        }else if input["clear"]==true{
            ctx.settings["region"]=Value::Null;ctx.settings["baseline"]=Value::Null;
        }else if let Some(region)=input.get("region"){
            let region:CaptureRegion=serde_json::from_value(region.clone())?;region.validate()?;
            ctx.settings["region"]=json!(region);ctx.settings["baseline"]=Value::Null;
        }else if let Some(baseline)=input.get("baseline"){
            let [a,b]:[Point;2]=serde_json::from_value(baseline.clone())?;
            if ![a.x,a.y,b.x,b.y].iter().all(|v|v.is_finite())||(b.x-a.x).hypot(b.y-a.y)<=0.{return Err("invalid capture baseline".into());}
            ctx.settings["baseline"]=baseline.clone();ctx.settings["region"]=Value::Null;
        }
        Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        if let Some(region)=capture_region(ctx){capture_outline(region,ctx.view,out);}
        if let Some(baseline)=capture_baseline(ctx){baseline_outline(baseline,ctx.view,out);}
        Ok(())
    }
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{Ok(["rectangle","rotated"].into_iter().map(ScenarioMethod::pointer).collect())}
    fn scenarios(&self)->Result<Vec<ToolScenario>>{
        let mut cases=vec![];
        for device in POINTER_DEVICES{
            for rotated in [false,true]{
                let mut steps=vec![seed_stroke(device,40.),ScenarioStep::Action{tool:None,input:json!({"settings":{"rotated":rotated}})},
                    scenario_gesture(device,&[Point::new(15.,20.),Point::new(115.,60.)])];
                if rotated{steps.push(scenario_gesture(device,&[Point::new(75.,95.)]));}
                steps.push(expectation(1,0));
                cases.push(ToolScenario{method:if rotated{"rotated"}else{"rectangle"}.into(),device:(*device).into(),steps});
            }
        }Ok(cases)
    }
}
impl GestureTool for AreaCapture{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let (a,b)=canvas_core::gesture_points(samples,ctx)?;
        let tolerance=3./ctx.view.scale;
        if ctx.settings["parameters"]["rotated"].as_bool().unwrap_or(false){
            if let Some([o,e])=capture_baseline(ctx){
                let dx=e.x-o.x;let dy=e.y-o.y;let width=dx.hypot(dy);
                let depth=(-(b.x-o.x)*dy+(b.y-o.y)*dx)/width;
                if depth.abs()<tolerance{return Ok(None);}
                // Negative depth is accommodated by moving the origin to
                // the opposite edge, preserving the dragged horizontal axis.
                let origin=if depth<0.{Point::new(o.x-depth*dy/width,o.y+depth*dx/width)}else{o};
                return Ok(Some(json!({"region":CaptureRegion{origin,width,height:depth.abs(),angle:dy.atan2(dx)}})));
            }
            if (b.x-a.x).hypot(b.y-a.y)<tolerance{return Ok(None);}
            return Ok(Some(json!({"baseline":[a,b]})));
        }
        let width=(b.x-a.x).abs();let height=(b.y-a.y).abs();
        if width<tolerance||height<tolerance{return Ok(None);}
        Ok(Some(json!({"region":CaptureRegion{origin:Point::new(a.x.min(b.x),a.y.min(b.y)),width,height,angle:0.}})))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let mut preview=GesturePreview::new(ctx.view);preview.replace_overlay=true;
        if let Some(region)=input.get("region"){capture_outline(serde_json::from_value(region.clone())?,ctx.view,&mut preview.paths);}
        if let Some(baseline)=input.get("baseline"){baseline_outline(serde_json::from_value(baseline.clone())?,ctx.view,&mut preview.paths);}
        Ok(preview)
    }
}
