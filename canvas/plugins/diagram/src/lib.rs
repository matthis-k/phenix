//! Native node/connector objects, with ordinary brush ink owned by the node.
mod labels;
mod frame;
mod mermaid;
mod objects;
mod notation;
mod typed_mermaid;
mod resize;

use canvas_core::*;
use objects::{add, difference, distance, edge, node, curve_at, Edge, EdgeType, Family, Form, Link, LinkStyle, Node, NodeType, Paint, Port, SIDES};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const TOOL: &str = "phenix.diagram.edit";
pub const NODE: &str = "phenix.diagram.node";
pub const EDGE: &str = "phenix.diagram.connector";

/// Read-only clipboard recognition uses exactly the same parser as Import.
///
/// # Safety
/// A non-null pointer with a supported length must reference that many
/// readable bytes for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn phenix_diagram_accepts_mermaid(bytes: *const u8, len: usize) -> bool {
    if bytes.is_null() || len == 0 || len > 256 * 1024 { return false; }
    // SAFETY: the frontend provides a live QByteArray for the duration of this call.
    let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
    std::str::from_utf8(bytes).ok().is_some_and(|source| {
        !source.contains('\0') && notation::read(source).is_ok_and(|draft| !draft.nodes.is_empty())
    })
}

const CONTROL: f64 = 10.;
const MIN_GESTURE: f64 = 5.;
const DEFAULT_COLOR: [u8; 3] = [91, 103, 148];

fn parameters() -> Vec<Parameter> {
    let choice = |path| ChoiceIcon{path,accent:None};
    vec![
        Parameter::icon_choices("form", "Node shape", json!("rounded"), vec![
            ("Box",json!("box"),choice("M 4 5 L 20 5 L 20 19 L 4 19 Z")),
            ("Round",json!("rounded"),choice("M 8 5 L 16 5 Q 20 5 20 9 L 20 15 Q 20 19 16 19 L 8 19 Q 4 19 4 15 L 4 9 Q 4 5 8 5 Z")),
            ("Choice",json!("diamond"),choice("M 12 3 L 22 12 L 12 21 L 2 12 Z")),
            ("Class",json!("class"),choice("M 4 4 L 20 4 L 20 20 L 4 20 Z M 4 10 L 20 10 M 8 15 L 14 15")),
            ("State",json!("state"),choice("M 8 5 L 16 5 Q 20 5 20 9 L 20 15 Q 20 19 16 19 L 8 19 Q 4 19 4 15 L 4 9 Q 4 5 8 5 Z M 9 12 L 15 12")),
        ]),
        Parameter::color("color","Color",DEFAULT_COLOR).quick("M 20 12 A 8 8 0 1 1 4 12 A 8 8 0 1 1 20 12 Z"),
        Parameter::named_color_slot(),
    ]
}
fn choose_form(ctx:&ToolRead<'_>)->Form{
    match ctx.settings["params"]["form"].as_str(){
        Some("box")=>Form::Box,
        Some("diamond")=>Form::Diamond,
        Some("class")=>Form::Class,
        Some("state")=>Form::State,
        _=>Form::Rounded,
    }
}
fn paint(ctx:&ToolRead<'_>)->Paint{
    let params=&ctx.settings["params"];
    let slot=params["color_slot"].as_str().unwrap_or("").to_owned();
    let rgb=ctx.document.named_palette().slots().get(&slot).map(|p|p.rgb)
        .or_else(||serde_json::from_value(params["color"].clone()).ok()).unwrap_or(DEFAULT_COLOR);
    Paint{rgb,slot}
}

#[derive(Clone,Copy,Debug,Deserialize,Serialize,PartialEq,Eq)]
struct End { id:u64, side:Port }
impl End {
    fn form(self,d:&Document)->Result<Form>{
        let o=d.editable_object(self.id).filter(|o|o.type_id==NODE).ok_or("Select a diagram node in an editable layer")?;
        Ok(node(o.schema,&o.payload)?.form)
    }
    fn on(self,d:&Document)->Result<(Point,Point)>{
        let o=d.editable_object(self.id).filter(|o|o.type_id==NODE).ok_or("Select a diagram node in an editable layer")?;
        let n=node(o.schema,&o.payload)?;
        let at=n.port(self.side);
        Ok((o.transform.apply(at),o.transform.apply(add(at,self.side.vector(),1.))))
    }
}
fn editable_nodes<'a>(ctx:&ToolRead<'a>)->impl Iterator<Item=&'a Object>{
    let d=ctx.document; let layer=ctx.active_layer;
    d.objects().iter().rev().filter(move |o|o.type_id==NODE&&o.layer==layer&&d.editable_object(o.id).is_some())
}
fn nearest_port(ctx:&ToolRead<'_>,at:Point,except:Option<End>)->Result<Option<End>>{
    let mut best=None;
    let mut limit=CONTROL/ctx.view.scale;
    let family=except.map(|from|from.form(ctx.document)).transpose()?.map(Form::family);
    for o in editable_nodes(ctx){
        let n=node(o.schema,&o.payload)?;
        if family.is_some_and(|f|n.form.family()!=f||matches!(n.form,Form::Start)){continue;}
        for side in SIDES{
            let end=End{id:o.id,side};
            if Some(end)==except{continue;}
            let delta=distance(at,o.transform.apply(n.port(side)));
            if delta<limit {best=Some(end);limit=delta;}
        }
    }
    Ok(best)
}
fn hit_node(ctx:&ToolRead<'_>,at:Point)->Result<Option<u64>>{
    for o in editable_nodes(ctx){
        if let Some(inv)=o.transform.inverse(){
            if node(o.schema,&o.payload)?.contains(inv.apply(at)){return Ok(Some(o.id));}
        }
    }
    Ok(None)
}
fn hit_edge(ctx:&ToolRead<'_>,at:Point)->Result<Option<u64>>{
    let limit=6./ctx.view.scale;
    for o in ctx.document.objects().iter().rev().filter(|o|o.type_id==EDGE&&o.layer==ctx.active_layer&&ctx.document.editable_object(o.id).is_some()){
        let e=edge(o.schema,&o.payload)?;
        let curve=e.curve(1.8).map(|p|o.transform.apply(p));
        let mut last=curve[0];
        for step in 1..=24 {
            let next=curve_at(curve,f64::from(step)/24.);
            let dir=difference(next,last);
            let delta=difference(at,last);
            let dot=|a:Point,b:Point|a.x*b.x+a.y*b.y;
            let fraction=(dot(delta,dir)/dot(dir,dir).max(1e-12)).clamp(0.,1.);
            if distance(at,add(last,dir,fraction))<=limit {return Ok(Some(o.id));}
            last=next;
        }
    }
    Ok(None)
}
fn connector(d:&Document,from:End,to:End,label:String,paint:Paint,link:Link)->Result<Edge>{
    let (start,from_direction)=from.on(d)?;
    let (end,to_direction)=to.on(d)?;
    Ok(Edge{start,end,from_direction,to_direction,label,paint,link})
}
fn place_node(d:&mut Document,layer:u64,n:&Node,at:Point)->Result<u64>{
    d.insert_placed(layer,NODE,1,serde_json::to_value(n)?,vec![],Transform::translation(at))
}
fn place_edge(d:&mut Document,layer:u64,from:End,to:End,label:String,paint:Paint,link:Link)->Result<u64>{
    let e=connector(d,from,to,label,paint,link)?;
    let id=d.insert(layer,EDGE,1,serde_json::to_value(e)?)?;
    d.set_remove_with_geometry_source(id,true)?;
    for (key,end,direction) in [("start",from,false),("end",to,false),("from_direction",from,true),("to_direction",to,true)]{
        d.bind_geometry(id,key,end.side.anchor(end.id,direction))?;
    }
    Ok(id)
}

fn from_drag(ctx:&ToolRead<'_>,a:Point,b:Point)->Option<(Point,Node)>{
    let (w,h)=((a.x-b.x).abs(),(a.y-b.y).abs());
    if w*ctx.view.scale<MIN_GESTURE||h*ctx.view.scale<MIN_GESTURE{return None;}
    Some((Point::new(a.x.min(b.x),a.y.min(b.y)),Node{
        width:w.clamp(30.,100_000.),height:h.clamp(22.,100_000.),form:choose_form(ctx),label:String::new(),members:vec![],paint:paint(ctx),
    }))
}
fn translated(a:Point,b:Point,scale:f64)->bool{distance(a,b)*scale>=MIN_GESTURE}
fn select(ctx:&mut ToolContext<'_>,id:Option<u64>){
    ctx.selection.clear();
    ctx.selection.extend(id);
    *ctx.focus=None;
}

fn action(label:&str,input:Value,enabled:bool,text:Option<TextPrompt>)->RowAction{
    RowAction{label:label.into(),icon:String::new(),input,enabled,selected:false,text,confirm:None}
}
fn prompt(key:&str,initial:String,read_only:bool)->TextPrompt{
    TextPrompt{key:key.into(),initial,multiline:true,read_only}
}
fn diagram_label(o:&Object)->Option<String>{
    matches!(o.type_id.as_str(),NODE|EDGE).then(||o.payload["label"].as_str().unwrap_or("").to_owned())
}
fn current_diagram_item<'a>(ctx:&'a ToolRead<'_>)->Option<&'a Object>{
    if ctx.selection.len()!=1{return None;}
    ctx.selection.iter().next().and_then(|id|ctx.document.editable_object(*id)).filter(|o|o.layer==ctx.active_layer&&matches!(o.type_id.as_str(),NODE|EDGE))
}

struct DiagramTool;
impl Tool for DiagramTool {
    fn scenarios(&self)->Result<Vec<ToolScenario>> {
        Ok(POINTER_DEVICES.iter().map(|&device|ToolScenario{
            method:"gesture".into(),device:device.into(),steps:vec![
                scenario_gesture(device,&[Point::new(100.,100.),Point::new(240.,200.)]),
                scenario_gesture(device,&[Point::new(340.,100.),Point::new(480.,200.)]),
                scenario_gesture(device,&[Point::new(240.,150.),Point::new(340.,150.)]),
                ScenarioStep::Check(|e|{
                    let [a,b,link]=e.document().objects() else{return Err("expected two nodes and one connector".into());};
                    if a.type_id!=NODE||b.type_id!=NODE||link.type_id!=EDGE||
                        !link.geometry_bindings.values().any(|binding|binding.object_id==a.id)||
                        !link.geometry_bindings.values().any(|binding|binding.object_id==b.id){
                        return Err("connector is not bound to both dragged ports".into());
                    }
                    Ok(())
                }),
            ],
        }).collect())
    }
    fn id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Diagram"}
    fn surfaces(&self)->&'static [&'static str]{&[SIDEBAR_SURFACE,WHEEL_SURFACE]}
    fn group(&self)->Option<ToolGroup>{Some(ToolGroup{id:"phenix.diagram.tools",label:"Diagram"})}
    fn icon(&self)->Option<&'static str>{Some("M 3 4 L 10 4 L 10 10 L 3 10 Z M 14 14 L 21 14 L 21 20 L 14 20 Z M 6.5 10 L 6.5 17 L 14 17 M 11 14.5 L 14 17 L 11 19.5")}
    fn palette_foreground(&self)->Option<&'static str>{Some("color")}
    fn authoring_context(&self)->Option<AuthoringContext>{Some(AuthoringContext::Artwork)}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn object_controls(&self)->bool{true}
    fn has_menu(&self)->bool{true}
    fn menu(&self,_:&ToolRead<'_>)->Result<Option<ToolMenu>>{Ok(Some(ToolMenu{title:"Diagram".into(),choices:vec![]}))}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{
        ParameterPanel::new(parameters(),&ctx.settings["params"])
    }
    fn row_panel(&self,ctx:&ToolRead<'_>)->Result<Option<RowPanel>>{
        let exported=notation::export(ctx.document,ctx.active_layer)?;
        let mut actions=vec![action("Import Mermaid",json!({"action":"import"}),true,Some(prompt("source",String::new(),false)))];
        match exported.len(){
            0=>actions.push(action("Export Mermaid",json!({}),false,None)),
            1=>actions.push(action("Export Mermaid",json!({}),true,Some(prompt("",exported[0].1.clone(),true)))),
            _=>for (family,source) in exported{
                let title=match family{Family::Flow=>"Export flowcharts",Family::Class=>"Export class diagrams",Family::State=>"Export state diagrams"};
                actions.push(action(title,json!({}),true,Some(prompt("",source,true))));
            },
        }
        if let Some(o)=current_diagram_item(ctx){
            let mut allow_label=true;
            if o.type_id==NODE{
                let n=node(o.schema,&o.payload)?;
                allow_label=!n.form.is_marker();
                if allow_label{actions.push(action("Fit to content",json!({"action":"fit_content","id":o.id}),true,None));}
                if n.form.family()==Family::Class{
                    actions.push(action("Edit class members",json!({"action":"members","id":o.id}),true,Some(prompt("members",n.members.join("\n"),false))));
                }
            }
            if allow_label{actions.insert(0,action(if o.type_id==NODE{"Edit node label"}else{"Edit arrow label"},
                json!({"action":"label","id":o.id}),true,Some(TextPrompt::line("label",diagram_label(o).unwrap_or_default()))));}
            actions.push(action(if o.type_id==NODE{"Remove node"}else{"Remove connector"},json!({"action":"remove","id":o.id}),true,None));
        }
        Ok(Some(RowPanel{title:"Diagram".into(),actions,rows:vec![],reorder:None}))
    }
    fn interaction_status(&self,_:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        Ok(Some(InteractionStatus{hint:"Drag to add or move a node · Drag between ports to connect · Use any brush for ink".into(),
            pending:false,cancel:None,back:None,confirm:None,accept_adjustment:None,secondary:None}))
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        for o in editable_nodes(ctx){
            let n=node(o.schema,&o.payload)?;
            let color=ctx.construction_accent();
            let selected=ctx.selection.contains(&o.id);
            for side in SIDES{
                out.push(port_mark(o.transform.apply(n.port(side)),ctx.view.scale,color,selected));
            }
        }
        if let Some(o)=current_diagram_item(ctx).filter(|o|o.type_id==EDGE){
            let e=edge(o.schema,&o.payload)?;
            let [a,b,c,d]=e.curve(1.8).map(|p|o.transform.apply(p));
            let color=ctx.construction_accent();
            out.push(Primitive::Path{
                commands:vec![PathCommand::Move(a),PathCommand::Cubic(b,c,d)],
                fill:None,stroke:Some(Stroke{color,width:2.5/ctx.view.scale,opacity:0.72}),
            });
            for endpoint in [e.start,e.end]{out.push(port_mark(o.transform.apply(endpoint),ctx.view.scale,color,true));}
        }
        Ok(())
    }
    fn pointer_hover(&self,ctx:&ToolRead<'_>,sample:PointerSample,out:&mut Vec<Primitive>)->Result<()>{
        if let Some(end)=nearest_port(ctx,ctx.view.to_document(sample.position),None)?{
            out.push(port_mark(end.on(ctx.document)?.0,ctx.view.scale,ctx.construction_accent(),true));
        }
        Ok(())
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(patch)=input.get("settings"){
            let params=update_parameters(&parameters(),&ctx.settings["params"],patch)?;
            if ctx.settings.is_null(){*ctx.settings=json!({});}
            ctx.settings["params"]=params;
            return Ok(());
        }
        match input["action"].as_str(){
            Some("frame_create" | "frame_update" | "frame_detach" | "frame_label")=>frame::apply(ctx,&input)?,
            Some("import")=>{
                let source=input["source"].as_str().ok_or("Paste Mermaid source first")?;
                let graph=notation::layout(notation::read(source)?,paint(&ctx.read()))?;
                if graph.nodes.is_empty(){return Err("The Mermaid diagram has no nodes".into());}
                // Leave room for the tool inspector at typical tablet and desktop widths.
                let visible_start=if ctx.screen_extent[0]>=1000.{375.}else{150.};
                let screen=match input.get("screen"){
                    Some(value)=>serde_json::from_value::<Point>(value.clone())?,
                    None=>Point::new(visible_start,115.),
                };
                let start=ctx.view.to_document(screen);
                let start=locate_import(&ctx.read(),&graph,start)?;
                import(ctx.document,ctx.layer,graph,start)?;
                select(ctx,None);
            }
            Some("fit_content")=>resize::fit(ctx,input["id"].as_u64().ok_or("Select a diagram node first")?)?,
            Some("remove")=>{
                let id=input["id"].as_u64().ok_or("Select a diagram object first")?;
                ctx.document.editable_object(id).filter(|o|matches!(o.type_id.as_str(),NODE|EDGE)).ok_or("Missing diagram object")?;
                ctx.document.remove(id)?;
                select(ctx,None);
            }
            Some("members")=>{
                let id=input["id"].as_u64().ok_or("Select a class first")?;
                let o=ctx.document.editable_object(id).filter(|o|o.type_id==NODE).ok_or("Missing diagram node")?;
                let mut n=node(o.schema,&o.payload)?;
                if n.form.family()!=Family::Class{return Err("Select a UML class first".into());}
                let lines=input["members"].as_str().ok_or("Missing class members")?;
                if lines.len()>65_536{return Err("Class members are too long".into());}
                let members=lines.lines().map(str::trim).filter(|line|!line.is_empty()).map(str::to_owned).collect::<Vec<_>>();
                objects::check_members(&members)?;
                n.members=members;
                let [w,h]=n.natural_content();
                n.width=n.width.max(w);
                n.height=n.height.max(h);
                ctx.document.set_payload(id,serde_json::to_value(n)?)?;
            }
            Some("label")=>{
                let id=input["id"].as_u64().ok_or("Select a diagram object first")?;
                let o=ctx.document.editable_object(id).filter(|o|matches!(o.type_id.as_str(),NODE|EDGE)).ok_or("Missing diagram object")?;
                let label=input["label"].as_str().ok_or("Missing diagram label")?;
                objects::check_label(label)?;
                if o.type_id==NODE {
                    resize::set_label(ctx,id,label.to_owned())?;
                }else{
                    let mut payload=(*o.payload).clone();
                    payload["label"]=json!(label);
                    ctx.document.set_payload(id,payload)?;
                }
            }
            None=>{
                let a:Point=serde_json::from_value(input["start"].clone())?;
                let b:Point=serde_json::from_value(input["end"].clone())?;
                let read=ctx.read();
                if let Some(from)=nearest_port(&read,a,None)?{
                    if translated(a,b,read.view.scale){
                        let form=from.form(read.document)?;
                        if matches!(form,Form::End){return Ok(());}
                        if let Some(to)=nearest_port(&read,b,Some(from))?{
                            let style=paint(&read);
                            let id=place_edge(ctx.document,ctx.layer,from,to,String::new(),style,default_link(form))?;
                            select(ctx,Some(id));
                        }
                    }else{select(ctx,Some(from.id));}
                }else if let Some(id)=hit_node(&read,a)?{
                    if translated(a,b,read.view.scale){ctx.document.translate(id,difference(b,a))?;}
                    select(ctx,Some(id));
                }else if let Some((at,n))=from_drag(&read,a,b){
                    let id=place_node(ctx.document,ctx.layer,&n,at)?;
                    select(ctx,Some(id));
                }else{let hit=hit_edge(&read,a)?;select(ctx,hit);}
            }
            Some(_)=>return Err("Unknown diagram action".into()),
        }
        Ok(())
    }
}
impl GestureTool for DiagramTool {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let (start,end)=gesture_points(samples,ctx)?;
        Ok(Some(json!({"start":start,"end":end})))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let a=serde_json::from_value(input["start"].clone())?;
        let b=serde_json::from_value(input["end"].clone())?;
        let mut preview=GesturePreview::new(ctx.view);
        if !translated(a,b,ctx.view.scale){return Ok(preview);}
        if let Some(from)=nearest_port(ctx,a,None)?{
            let form=from.form(ctx.document)?;
            if matches!(form,Form::End){return Ok(preview);}
            let link=default_link(form);
            let color=ctx.construction_accent();
            let paint=Paint{rgb:[color.0,color.1,color.2],slot:String::new()};
            let (start,from_direction)=from.on(ctx.document)?;
            let e=if let Some(to)=nearest_port(ctx,b,Some(from))?{
                let e=connector(ctx.document,from,to,String::new(),paint,link)?;
                preview.paths.push(port_mark(e.end,ctx.view.scale,color,true));
                e
            }else{
                Edge{start,from_direction,end:b,to_direction:add(b,objects::norm(difference(start,b)),1.),label:String::new(),paint,link}
            };
            preview.paths.extend(e.render(1.8/ctx.view.scale));
        }else if let Some(id)=hit_node(ctx,a)?{
            let o=ctx.document.object(id).ok_or("Missing diagram node")?;
            preview.object_transforms.insert(id,o.transform.then(Transform::translation(difference(b,a))));
        }else if let Some((at,n))=from_drag(ctx,a,b){
            preview.groups.push((Transform::translation(at),n.render()));
        }
        Ok(preview)
    }
}
fn port_mark(at:Point,scale:f64,color:Color,selected:bool)->Primitive{
    let r=if selected{4.0}else{2.6}/scale;
    let point=|x,y|Point::new(at.x+x*r,at.y+y*r);
    let mut commands=vec![PathCommand::Move(point(1.,0.))];
    for i in 1..=16{
        let t=f64::from(i)*std::f64::consts::TAU/16.;
        commands.push(PathCommand::Line(point(t.cos(),t.sin())));
    }
    commands.push(PathCommand::Close);
    Primitive::Path{commands,fill:selected.then_some(color),stroke:Some(Stroke{color,width:1.2/scale,opacity:1.})}
}

fn default_link(form:Form)->Link {
    Link{style:if form.family()==Family::Class{LinkStyle::Solid}else{LinkStyle::Arrow},..Link::default()}
}

fn locate_import(ctx:&ToolRead<'_>,graph:&notation::Placement,preferred:Point)->Result<Point>{
    let bounds=editable_nodes(ctx).filter_map(|o|ctx.object_bounds(o).transpose()).collect::<Result<Vec<_>>>()?;
    let graph_width=graph.nodes.iter().map(|n|n.position.x+n.node.width).fold(0.,f64::max);
    let graph_height=graph.nodes.iter().map(|n|n.position.y+n.node.height).fold(0.,f64::max);
    let padding=32.;
    let clear=|p:Point|!bounds.iter().any(|b|p.x+graph_width+padding>b[0]&&p.x-padding<b[2]&&p.y+graph_height+padding>b[1]&&p.y-padding<b[3]);
    if clear(preferred){return Ok(preferred);}
    // Keep repeated imports on the same board without covering earlier diagrams.
    let below=bounds.iter().filter(|b|preferred.x+graph_width+padding>b[0]&&preferred.x-padding<b[2])
        .map(|b|b[3]+padding).fold(preferred.y,f64::max);
    Ok(Point::new(preferred.x,below))
}

fn import(doc:&mut Document,layer:u64,graph:notation::Placement,origin:Point)->Result<()> {
    let style=graph.nodes.first().ok_or("The Mermaid diagram has no nodes")?.node.paint.clone();
    let mut ids=Vec::with_capacity(graph.nodes.len());
    for n in graph.nodes{
        ids.push(place_node(doc,layer,&n.node,add(origin,n.position,1.))?);
    }
    for e in graph.edges{
        place_edge(doc,layer,End{id:ids[e.start],side:e.from},End{id:ids[e.end],side:e.to},e.label,style.clone(),e.link)?;
    }
    Ok(())
}

pub struct DiagramPlugin;
impl phenix_plugin::PluginInstance for DiagramPlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(ObjectContribution(Box::new(NodeType)))?;
        r.add(ObjectContribution(Box::new(EdgeType)))?;
        r.add(ObjectContribution(Box::new(frame::FrameType)))?;
        r.add(ToolContribution(Box::new(DiagramTool)))?;
        r.add(Workspace::new("phenix.diagram.workspace","Diagram",&[TOOL]))?;
        r.add(canvas_core::ToolCatalog{id:"diagram",tools:&[TOOL],pinned:&[TOOL],..Default::default()})
    }
}

#[test]
fn clipboard_recognizes_only_supported_nonempty_mermaid() {
    fn accepts(source: &str) -> bool {
        // The string remains valid and readable through the complete call.
        // SAFETY: The source supplies both pointer and byte length and remains live through the
        // parser call.
        unsafe { phenix_diagram_accepts_mermaid(source.as_ptr(), source.len()) }
    }
    assert!(accepts("flowchart LR\nA[München] --> B[Berlin]"));
    assert!(accepts("\x60\x60\x60mermaid\nclassDiagram\nA <|-- B\n\x60\x60\x60"));
    assert!(accepts("stateDiagram-v2\n[*] --> Ready"));
    for rejected in ["a normal note", "flowchart LR", "flowchart LR\nA[x",
                     "sequenceDiagram\nAlice->>Bob: Hello", "flowchart LR\nA\0"] {
        assert!(!accepts(rejected), "{rejected:?}");
    }
}
