//! Static screen and component authoring. Taffy owns layout; the screen tree
//! stays editable and renders through the ordinary Canvas vector pipeline.
mod clipboard;
mod figma_import;
mod layout;
mod model;
mod paint;
mod scheme;
use scheme::Scheme;
use canvas_core::*;
use model::{Align, Justify, Kind, Node, Screen, Sizing, MAX_SIDE, MIN_SIDE};
use serde_json::{json, Value};
pub const TOOL:&str="phenix.wireframe.edit";
pub const TYPE:&str="phenix.wireframe.screen";
pub struct WireframePlugin;
impl phenix_plugin::PluginInstance for WireframePlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(ObjectContribution(Box::new(ScreenType)))?;
        r.add(ToolContribution(Box::new(WireframeTool)))?;
        r.add(Workspace::new("phenix.wireframe.workspace","Wireframe",&[TOOL]))?;
        r.add(canvas_core::ToolCatalog{id:"wireframe",tools:&[TOOL],..Default::default()})
    }
}
fn decode(s:u32,p:&Value)->Result<Screen>{
    if s!=1{return Err("Unknown wireframe schema".into());}
    let f:Screen=serde_json::from_value(p.clone())?;f.validate()?;Ok(f)
}
struct ScreenType;
impl ObjectType for ScreenType {
    fn id(&self)->&'static str{TYPE}
    fn validate(&self,s:u32,p:&Value)->Result<()>{decode(s,p).map(|_|())}
    fn render(&self,s:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{out.extend(paint::draw(&decode(s,p)?)?);Ok(())}
    fn paint_bounds(&self,s:u32,p:&Value)->Result<Option<[f64;4]>>{let f=decode(s,p)?;Ok(Some([0.,0.,f.width,f.height]))}
    fn controls(&self)->Option<&dyn ObjectControls>{Some(self)}
    fn erasable(&self)->bool{true}
}
impl ObjectControls for ScreenType {
    fn controls(&self,_:&ToolRead<'_>,o:&Object)->Result<Vec<CanvasControl>>{
        let f=decode(o.schema,&o.payload)?;
        Ok(vec![CanvasControl::axis_handle("wireframe-width",Point::new(f.width,f.height*0.5),Point::new(1.,0.)),
            CanvasControl::handle("wireframe-size",Point::new(f.width,f.height))])
    }
    fn edit(&self,ctx:&mut ToolContext<'_>,o:&Object,key:&str,d:Point)->Result<()>{
        let mut f=decode(o.schema,&o.payload)?;
        if !matches!(key,"wireframe-size"|"wireframe-width"){return Err("Unknown resize handle".into());}
        f.width=(f.width+d.x).clamp(MIN_SIDE,MAX_SIDE);
        if key=="wireframe-size"{f.height=(f.height+d.y).clamp(MIN_SIDE,MAX_SIDE);}
        ctx.document.set_payload(o.id,serde_json::to_value(f)?)
    }
}
fn selected<'a>(ctx:&ToolRead<'a>)->Option<&'a Object>{
    ctx.selection.iter().next().filter(|_|ctx.selection.len()==1)
        .and_then(|id|ctx.document.editable_object(*id)).filter(|o|o.layer==ctx.active_layer&&o.type_id==TYPE)
}
fn selected_path(ctx:&ToolRead<'_>,o:&Object,f:&Screen)->Vec<usize>{
    ctx.control_state.get(&o.id).and_then(|v|serde_json::from_value::<Vec<usize>>(v.clone()).ok())
        .filter(|p|f.root.at(p).is_some()).unwrap_or_default()
}
fn select(ctx:&mut ToolContext<'_>,id:u64,path:&[usize])->Result<()>{
    ctx.selection.clear(); ctx.selection.insert(id); *ctx.focus=None;
    ctx.control_state.insert(id,serde_json::to_value(path)?); Ok(())
}
fn place(ctx:&mut ToolContext<'_>,f:Screen,at:Point)->Result<()>{
    f.validate()?;
    let id=ctx.document.insert_placed(ctx.layer,TYPE,1,serde_json::to_value(f)?,vec![],Transform::translation(at))?;
    select(ctx,id,&[])
}
fn hit<'a>(ctx:&ToolRead<'a>,p:Point)->Option<(&'a Object,Screen,Point)>{
    for o in ctx.document.objects().iter().rev().filter(|o|o.type_id==TYPE&&o.layer==ctx.active_layer){
        if ctx.document.editable_object(o.id).is_none(){continue;}
        let Some(inv)=o.transform.inverse()else{continue;};let q=inv.apply(p);
        let Ok(f)=decode(o.schema,&o.payload)else{continue;};
        if contains([0.,0.,f.width,f.height],q){return Some((o,f,q));}
    }
    None
}
fn contains([x,y,w,h]:[f64;4],q:Point)->bool{q.x>=x&&q.y>=y&&q.x<=x+w&&q.y<=y+h}
fn path_at(f:&Screen,q:Point)->Result<Vec<usize>>{
    Ok(layout::calculate(f)?.into_iter().rev().find(|e|contains(e.bounds,q)).map(|e|e.path).unwrap_or_default())
}
fn action(label:&str,input:Value,text:Option<TextPrompt>)->RowAction{
    RowAction{label:label.into(),icon:String::new(),input,enabled:true,selected:false,text,confirm:None}
}
fn specification(s:Option<Sizing>)->String{
    match s.unwrap_or_default(){Sizing::Hug=>"Hug contents".into(),Sizing::Fill=>"Fill container".into(),Sizing::Fixed(n)=>format!("Fixed {n} px")}
}
fn size_from_text(s:&str)->Result<Sizing>{
    match s.trim().to_ascii_lowercase().as_str(){
        "hug"|"hug contents"=>Ok(Sizing::Hug),
        "fill"|"fill container"=>Ok(Sizing::Fill),
        n=>{
            let n=n.strip_prefix("fixed ").unwrap_or(n);
            let n=n.strip_suffix(" px").unwrap_or(n);
            Ok(Sizing::Fixed(n.parse().map_err(|_|"Use Hug contents, Fill container, or a fixed size in pixels")?))
        }
    }
}
fn list(s:&str)->Result<Vec<f64>>{
    s.split(',').map(|v|v.trim().parse().map_err(|_|"Use numbers separated by commas".into())).collect()
}
fn box_values(value:&str)->Result<[f64;4]>{
    match list(value)?.as_slice(){
        [n]=>Ok([*n;4]),
        [vertical,horizontal]=>Ok([*vertical,*horizontal,*vertical,*horizontal]),
        [t,r,b,l]=>Ok([*t,*r,*b,*l]),
        _=>Err("Enter one value, vertical/horizontal, or top/right/bottom/left.".into()),
    }
}
fn rgb_text(value:Option<[u8;3]>)->String{
    value.map(|[r,g,b]|format!("#{r:02X}{g:02X}{b:02X}")).unwrap_or_default()
}
fn rgb(value:&str)->Result<Option<[u8;3]>>{
    let value=value.trim();
    if value.is_empty(){return Ok(None);}
    let raw=value.strip_prefix('#').unwrap_or(value);
    if raw.len()!=6 || !raw.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Use a six-digit hex color, or blank for default.".into());}
    Ok(Some([u8::from_str_radix(&raw[0..2],16)?,u8::from_str_radix(&raw[2..4],16)?,u8::from_str_radix(&raw[4..6],16)?]))
}
fn handoff(f:&Screen)->Result<String>{
    let elements=layout::calculate(f)?.into_iter().map(|e|json!({
        "path":e.path, "rect":e.bounds, "resolved_style":paint::resolved_style(f.scheme,e.node,e.bounds,e.path.is_empty(),e.text_color)
    })).collect::<Vec<_>>();
    Ok(serde_json::to_string_pretty(&json!({
        "format":clipboard::HANDOFF_FORMAT,"version":1,"units":"px",
        "screen":f,"contains_interactions":false,
        "resolved_layout":{"origin":"screen top-left","rect_order":["x","y","width","height"],"elements":elements}
    }))?)
}
fn command(ctx:&mut ToolContext<'_>,input:&Value,op:&str)->Result<()>{
    if op == "paste_wireframe" {
        let source = input["source"].as_str().ok_or("Missing clipboard wireframe.")?;
        let at: Point = serde_json::from_value(input["screen"].clone())?;
        return place(ctx, clipboard::import(source)?, ctx.view.to_document(at));
    }
    if matches!(op,"import"|"import_figma"|"demo"|"blank") {
        let f=match op {
            "import"=>decode(1,&input["screen"])?,
            "import_figma"=>decode(1,&figma_import::convert(input["source"].as_str().ok_or("Missing Figma JSON")?)?)?,
            "demo"=>Screen::settings_preset(),
            _=>Screen::blank(360.,540.),
        };
        let at=if let Some(at)=input.get("at"){serde_json::from_value(at.clone())?}
            else{ctx.view.to_document(Point::new((ctx.screen_extent[0]*0.26).max(85.),(ctx.screen_extent[1]*0.15).max(70.)))};
        return place(ctx,f,at);
    }
    let id=input["id"].as_u64().ok_or("Select a wireframe screen")?;
    let o=ctx.document.editable_object(id).filter(|o|o.type_id==TYPE&&o.layer==*ctx.active_layer).ok_or("Missing or locked wireframe screen")?;
    let mut f=decode(o.schema,&o.payload)?;
    let mut path=input.get("path").map(|v|serde_json::from_value::<Vec<usize>>(v.clone())).transpose()?.unwrap_or_default();
    if f.root.at(&path).is_none(){return Err("The selected component is no longer present".into());}
    if input["selection_only"]==true {
        let read=ctx.read();
        if selected(&read).map(|object|object.id)!=Some(id) || selected_path(&read,o,&f)!=path {
            return Err("Selection changed. Reopen this property for the current component.".into());
        }
    }
    let value=||input["value"].as_str().ok_or("Missing wireframe edit value");
    match op {
        "select"=>return select(ctx,id,&path),
        "scheme" if path.is_empty()=>f.scheme=serde_json::from_value(input["value"].clone())?,
        "title"=>f.title=value()?.trim().into(),
        "dimensions"=>{let v=list(value()?)?;let [w,h]=v.as_slice()else{return Err("Enter width, height".into());};f.width=*w;f.height=*h;}
        "add"=>{
            let kind:Kind=serde_json::from_value(input["kind"].clone())?;
            if !f.root.at(&path).unwrap().kind.container(){path.pop();}
            let parent=f.root.at_mut(&path).ok_or("Missing element container")?;
            path.push(parent.children.len());parent.children.push(Node::preset(kind));
        }
        "remove"|"earlier"|"later"=>{
            let i=path.pop().ok_or("Cannot remove or reorder the screen root")?;
            let parent=f.root.at_mut(&path).ok_or("Missing element container")?;
            if op=="remove"{parent.children.remove(i);}else{
                let other=if op=="earlier"{i.saturating_sub(1)}else{(i+1).min(parent.children.len()-1)};
                parent.children.swap(i,other);path.push(other);
            }
        }
        _=>{
            let n=f.root.at_mut(&path).ok_or("Missing component")?;
            match op {
                "label"=>n.label=value()?.trim().into(),
                "width"=>n.width=Some(size_from_text(value()?)?),
                "height"=>n.height=Some(size_from_text(value()?)?),
                "gap"=>n.gap=value()?.trim().parse().map_err(|_|"Enter a gap in pixels")?,
                "padding"=>n.padding=box_values(value()?)?,
                "margin"=>{if path.is_empty(){return Err("Set a margin on a component inside the screen.".into());}n.margin=box_values(value()?)?;}
                "corners"=>n.style.radius=value()?.trim().parse().map_err(|_|"Enter the corner radius in pixels.")?,
                "fill"=>n.style.fill=rgb(value()?)?,
                "border"=>n.style.border=rgb(value()?)?,
                "text_color"=>n.style.text=rgb(value()?)?,
                "align"=>n.align=serde_json::from_value::<Align>(input["value"].clone())?,
                "justify"=>n.justify=serde_json::from_value::<Justify>(input["value"].clone())?,
                "wrap"=>n.wrap=!n.wrap,
                _=>return Err("Unknown wireframe command".into()),
            }
        }
    }
    f.validate()?;
    ctx.document.set_payload(id,serde_json::to_value(f)?)?;
    select(ctx,id,&path)
}

struct WireframeTool;
impl Tool for WireframeTool {
    fn scenarios(&self)->Result<Vec<ToolScenario>> {
        Ok(POINTER_DEVICES.iter().map(|&device|ToolScenario{
            method:"gesture".into(),device:device.into(),steps:vec![
                scenario_gesture(device,&[Point::new(80.,100.),Point::new(360.,480.)]),
                scenario_gesture(device,&[Point::new(140.,160.),Point::new(165.,195.)]),
                ScenarioStep::Check(|e|{
                    let [object]=e.document().objects() else{return Err("expected one wireframe after moving".into());};
                    let screen=decode(object.schema,&object.payload)?;
                    if object.type_id!=TYPE||screen.width!=280.||screen.height!=380.||
                        object.transform!=Transform::translation(Point::new(105.,135.)){
                        return Err("wireframe dimensions or drag position are wrong".into());
                    }
                    Ok(())
                }),
            ],
        }).collect())
    }
    fn id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Wireframe"}
    fn surfaces(&self)->&'static [&'static str]{&[SIDEBAR_SURFACE,WHEEL_SURFACE,"canvas.surface.selection-inspector"]}
    fn icon(&self)->Option<&'static str>{Some("M 3 4 L 21 4 L 21 20 L 3 20 Z M 3 8 L 21 8 M 9 8 L 9 20 M 12 11 L 18 11 M 12 15 L 18 15")}
    fn authoring_context(&self)->Option<AuthoringContext>{Some(AuthoringContext::Artwork)}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn object_controls(&self)->bool{true}
    fn has_menu(&self)->bool{true}
    fn menu(&self,_:&ToolRead<'_>)->Result<Option<ToolMenu>>{
        Ok(Some(ToolMenu{title:"Wireframe".into(),choices:vec![MenuChoice{label:"Blank screen".into(),input:json!({"action":"blank"})},MenuChoice{label:"Settings preset".into(),input:json!({"action":"demo"})}]}))
    }
    fn interaction_status(&self,_:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        Ok(Some(InteractionStatus{hint:"Drag to create a screen · Tap a component to edit it".into(),pending:false,cancel:None,back:None,confirm:None,accept_adjustment:None,secondary:None}))
    }
    fn row_panel(&self,ctx:&ToolRead<'_>)->Result<Option<RowPanel>>{
        let mut actions=vec![action("Blank screen",json!({"action":"blank"}),None),action("Settings preset",json!({"action":"demo"}),None),
            action("Import Figma JSON",json!({"action":"import_figma"}),Some(TextPrompt{key:"source".into(),initial:String::new(),multiline:true,read_only:false}))];
        let mut rows=vec![];
        let mut title="Wireframe".to_string();
        if let Some(o)=selected(ctx){
            let f=decode(o.schema,&o.payload)?;
            title=f.title.clone();
            actions.push(action("Copy design spec",json!({}),Some(TextPrompt{
                key:"spec".into(),initial:handoff(&f)?,multiline:true,read_only:true
            })));
            let path=selected_path(ctx,o,&f);
            let n=f.root.at(&path).ok_or("Missing wireframe selection")?;
            if !path.is_empty() {
                title=if n.caption()==n.kind.title(){n.kind.title().into()}
                    else{format!("{} · {}",n.caption(),n.kind.title())};
            }
            let edit=|name:&str,op:&str,initial:String|{
                let mut input=json!({"action":op,"id":o.id,"path":path,"selection_only":true});
                match op{
                    "width"|"height"=>input["hint"]=json!("Use Hug contents, Fill container, or a fixed size in pixels."),
                    "margin"|"padding"=>input["hint"]=json!("Enter one value or top, right, bottom, left."),
                    "fill"|"border"|"text_color"=>{
                        input["hint"]=json!("Use a hex color; blank uses the default.");
                        input["placeholder"]=json!("Default");
                    }
                    _=>{}
                }
                action(name,input,Some(TextPrompt::line("value",initial)))
            };
            for k in [Kind::Column,Kind::Row,Kind::Card,Kind::Box,Kind::Label,Kind::Button,Kind::Field,Kind::Slider,Kind::Toggle]{
                actions.push(action(&format!("Add {}",k.title().to_ascii_lowercase()),json!({"action":"add","id":o.id,"path":path,"kind":k}),None));
            }
            if path.is_empty(){
                for scheme in Scheme::ALL {
                    let mut choice=action(scheme.label(),json!({"action":"scheme","id":o.id,"path":[],"selection_only":true,"value":scheme}),None);
                    choice.selected=f.scheme==scheme;
                    actions.push(choice);
                }
                actions.push(edit("Screen title","title",f.title.clone()));
                actions.push(edit("Screen size (width, height)","dimensions",format!("{}, {}",f.width,f.height)));
            } else {
                actions.push(edit("Label","label",n.label.clone()));
                actions.push(edit("Width","width",specification(n.width)));
                actions.push(edit("Height","height",specification(n.height)));
            }
            if !path.is_empty(){
                actions.push(edit("Margin","margin",n.margin.iter().map(f64::to_string).collect::<Vec<_>>().join(", ")));
            }
            actions.push(edit("Corners","corners",n.style.radius.to_string()));
            actions.push(edit("Fill color","fill",rgb_text(n.style.fill)));
            actions.push(edit("Border color","border",rgb_text(n.style.border)));
            actions.push(edit("Text color","text_color",rgb_text(n.style.text)));
            if n.kind.container(){
                actions.push(edit("Gap","gap",n.gap.to_string()));
                actions.push(edit("Padding","padding",n.padding.iter().map(f64::to_string).collect::<Vec<_>>().join(", ")));
                actions.push(edit("Align (start, center, end, stretch)","align",serde_json::to_value(n.align)?.as_str().unwrap_or("stretch").into()));
                actions.push(edit("Distribute (start, center, end, space_between)","justify",serde_json::to_value(n.justify)?.as_str().unwrap_or("start").into()));
                actions.push(action(if n.wrap{"Turn wrapping off"} else {"Turn wrapping on"},json!({"action":"wrap","id":o.id,"path":path}),None));
            }
            if !path.is_empty(){
                for (op,label) in [("earlier","Move earlier"),("later","Move later"),("remove","Remove element")]{
                    actions.push(action(label,json!({"action":op,"id":o.id,"path":path}),None));
                }
            }
            for element in layout::calculate(&f)? {
                let label=if element.path.is_empty(){"Screen root".into()} else {format!("{}{}", "  ".repeat(element.path.len()),element.node.caption())};
                rows.push(ActionRow { key:json!(element.path), label, selected:element.path==path,
                    primary:Some(json!({"action":"select","id":o.id,"path":element.path})),actions:vec![] });
            }
        }
        Ok(Some(RowPanel{title,actions,rows,reorder:None}))
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        let Some(o)=selected(ctx)else{return Ok(());};
        let f=decode(o.schema,&o.payload)?;
        let path=selected_path(ctx,o,&f);
        let Some(e)=layout::calculate(&f)?.into_iter().find(|e|e.path==path) else {return Ok(());};
        let [x,y,w,h]=e.bounds; let w=w.min(f.width-x);let h=h.min(f.height-y);
        if w<1. || h<1. {return Ok(());}
        let [a,b,c,d]=[Point::new(x,y),Point::new(x+w,y),Point::new(x+w,y+h),Point::new(x,y+h)].map(|p|o.transform.apply(p));
        out.push(Primitive::Path{commands:vec![PathCommand::Move(a),PathCommand::Line(b),PathCommand::Line(c),PathCommand::Line(d),PathCommand::Close],fill:None,stroke:Some(Stroke{color:ctx.construction_accent(),width:1.6/ctx.view.scale,opacity:1.})});
        Ok(())
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(op)=input["action"].as_str(){return command(ctx,&input,op);}
        let a:Point=serde_json::from_value(input["start"].clone())?;
        let b:Point=serde_json::from_value(input["end"].clone())?;
        let moved=(b.x-a.x).hypot(b.y-a.y)*ctx.view.scale>4.;
        if let Some((o,f,q))=hit(&ctx.read(),a){
            let id=o.id;let path=path_at(&f,q)?;
            if moved{ctx.document.translate(id,Point::new(b.x-a.x,b.y-a.y))?;}
            select(ctx,id,&path)
        }else if moved {
            let (at,f)=from_drag(a,b);place(ctx,f,at)
        }else{ctx.selection.clear();*ctx.focus=None;Ok(())}
    }
}
fn from_drag(a:Point,b:Point)->(Point,Screen){
    (Point::new(a.x.min(b.x),a.y.min(b.y)),Screen::blank((a.x-b.x).abs().clamp(MIN_SIDE,MAX_SIDE),(a.y-b.y).abs().clamp(MIN_SIDE,MAX_SIDE)))
}
impl GestureTool for WireframeTool {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let (start,end)=gesture_points(samples,ctx)?;Ok(Some(json!({"start":start,"end":end})))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let a:Point=serde_json::from_value(input["start"].clone())?;
        let b:Point=serde_json::from_value(input["end"].clone())?;
        let mut preview=GesturePreview::new(ctx.view);
        if (b.x-a.x).hypot(b.y-a.y)*ctx.view.scale<4.{return Ok(preview);}
        if let Some((o,_,_))=hit(ctx,a){ preview.object_transforms.insert(o.id,o.transform.then(Transform::translation(Point::new(b.x-a.x,b.y-a.y)))); }
        else{let (at,f)=from_drag(a,b);preview.groups.push((Transform::translation(at),paint::draw(&f)?));}
        Ok(preview)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(screen:&Screen,path:&[usize])->[f64;4]{layout::calculate(screen).unwrap().into_iter().find(|e|e.path==path).unwrap().bounds}
    #[test]
    fn settings_screen_reflows_at_phone_width(){
        let mut f=Screen::settings_preset();
        let a=rect(&f,&[1,0]);let b=rect(&f,&[1,1]);
        assert_eq!(a[1],b[1]);assert!(b[0]>a[0]);
        f.width=360.;
        let a=rect(&f,&[1,0]);let b=rect(&f,&[1,1]);
        assert_eq!(a[0],b[0]);assert!(b[1]>=a[1]+a[3]+12.);
        assert!(rect(&f,&[1,1,1])[2]>180.);
        assert!(paint::draw(&f).unwrap().len()>14);
    }
    #[test]
    fn hug_fill_and_fixed_keep_distinct_widths(){
        let mut f=Screen::blank(360.,480.);
        f.root.children=vec![Node::preset(Kind::Button),Node::preset(Kind::Field),Node{width:Some(Sizing::Fixed(140.)),..Node::preset(Kind::Field)}];
        assert!(rect(&f,&[0])[2]<100.);
        assert_eq!(rect(&f,&[1])[2],328.);assert_eq!(rect(&f,&[2])[2],140.);
        f.width=280.;assert_eq!(rect(&f,&[1])[2],248.);
    }
    #[test]
    fn document_can_create_edit_reorder_and_undo(){
        let mut catalog=phenix_plugin::PluginCatalog::new();
        let plugin=catalog.register("phenix.wireframe",|()|Ok(WireframePlugin)).unwrap();
        let mut set=catalog.instance();set.load(&plugin,()).unwrap();
        let mut e=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
        let layer=e.active_layer();e.apply(TOOL,layer,json!({"action":"blank","at":[80.,100.]})).unwrap();
        let o=&e.document().objects()[0];let id=o.id;assert_eq!(o.transform,Transform::translation(Point::new(80.,100.)));
        for kind in ["label","slider"]{e.apply(TOOL,layer,json!({"action":"add","id":id,"kind":kind})).unwrap();}
        e.apply(TOOL,layer,json!({"action":"label","id":id,"path":[1],"value":"Brightness"})).unwrap();
        e.apply(TOOL,layer,json!({"action":"earlier","id":id,"path":[1]})).unwrap();
        let f=decode(1,&e.document().objects()[0].payload).unwrap();assert_eq!(f.root.children[0].label,"Brightness");
        assert!(e.undo());
        let f=decode(1,&e.document().objects()[0].payload).unwrap();assert_eq!(f.root.children[1].label,"Brightness");
        assert!(e.apply(TOOL,layer,json!({"action":"width","id":id,"path":[1],"value":"NaN"})).is_err());
    }
}

#[test]
fn handoff_keeps_corner_colors_margin_and_resolved_placement(){
    let mut screen=Screen::settings_preset();
    let card=screen.root.at_mut(&[1,0]).unwrap();
    card.margin=[4.,2.,0.,6.];
    card.style.radius=15.;
    card.style.fill=rgb("#99AACC").unwrap();
    screen.validate().unwrap();
    let spec:Value=serde_json::from_str(&handoff(&screen).unwrap()).unwrap();
    let authored=&spec["screen"]["root"]["children"][1]["children"][0];
    assert_eq!(authored["margin"],json!([4.,2.,0.,6.]));
    assert_eq!(authored["style"]["fill"],json!([153,170,204]));
    let rows=spec["resolved_layout"]["elements"].as_array().unwrap();
    let row=rows.iter().find(|r|r["path"]==json!([1,0])).unwrap();
    assert_eq!(row["resolved_style"]["radius"],15.);
    assert_eq!(row["rect"][0],22.);
    assert!(paint::draw(&screen).unwrap().iter().any(|p|matches!(p,Primitive::Path{commands,fill:Some(Color(153,170,204)),..}
        if commands.iter().any(|c|matches!(c,PathCommand::Cubic(..))))));
    assert!(rgb("12345A7").is_err());
    assert_eq!(box_values("3, 5").unwrap(),[3.,5.,3.,5.]);
}

#[test]
fn inline_fields_cannot_edit_the_previous_component() {
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let plugin=catalog.register("phenix.wireframe",|()|Ok(WireframePlugin)).unwrap();
    let mut set=catalog.instance();set.load(&plugin,()).unwrap();
    let mut e=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    e.apply(TOOL,0,json!({"action":"blank"})).unwrap();
    let id=e.document().objects()[0].id;
    for kind in ["button","slider"]{e.apply(TOOL,0,json!({"id":id,"action":"add","kind":kind})).unwrap();}
    let edit=|index|json!({"id":id,"action":"corners","path":[index],"value":"18","selection_only":true});
    assert!(e.apply(TOOL,0,edit(0)).is_err());
    e.apply(TOOL,0,edit(1)).unwrap();
    let screen=decode(1,&e.document().objects()[0].payload).unwrap();
    assert_eq!(screen.root.children[0].style.radius,0.);
    assert_eq!(screen.root.children[1].style.radius,18.);
    assert!(e.undo());
    assert_eq!(decode(1,&e.document().objects()[0].payload).unwrap().root.children[1].style.radius,0.);
}
