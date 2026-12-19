//! One source-owned editable graph; export is native Canvas vector paint.
use crate::{import, notation, objects::{add, Edge, Paint}, paint};
use canvas_core::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub(crate) const TYPE:&str="phenix.diagram.mermaid-frame";
const HEADER:f64=38.;
const MIN_W:f64=180.;
const MIN_H:f64=120.;
const MAX:f64=100_000.;
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame { rect:[f64;4],source:String,rgb:[u8;3] }
impl Frame {
    fn decode(schema:u32,payload:&Value)->Result<Self> {
        if schema!=1{return Err("Unsupported Mermaid frame schema".into());}
        let f=Self::deserialize(payload)?;
        let [x,y,w,h]=f.rect;
        if ![x,y,x+w,y+h].iter().all(|v|v.is_finite())||!(MIN_W..=MAX).contains(&w)||!(MIN_H..=MAX).contains(&h){return Err("Invalid frame bounds".into());}
        Ok(f)
    }
    fn graph(&self)->Result<notation::Placement> {
        if self.source.len()>256*1024 || self.source.contains('\0'){return Err("Invalid Mermaid source".into());}
        let graph=notation::layout(notation::read(&self.source)?,Paint{rgb:self.rgb,slot:String::new()})?;
        if graph.nodes.is_empty(){return Err("The Mermaid diagram has no nodes".into());}
        Ok(graph)
    }
}
pub(crate) fn apply(ctx:&mut ToolContext<'_>,input:&Value)->Result<()> {
    let source=||input["source"].as_str().ok_or("Missing Mermaid source");
    if input["action"]=="frame_create"{
        let at:Point=serde_json::from_value(input["screen"].clone())?;
        let w=(ctx.screen_extent[0]*0.55).clamp(280.,530.);
        let h=(ctx.screen_extent[1]*0.48).clamp(200.,340.);
        let origin=ctx.view.to_document(Point::new(at.x.clamp(0.,(ctx.screen_extent[0]-w-12.).max(0.)),
            at.y.clamp(0.,(ctx.screen_extent[1]-h-12.).max(0.))));
        let f=Frame{rect:[0.,0.,(w/ctx.view.scale).clamp(MIN_W,MAX),(h/ctx.view.scale).clamp(MIN_H,MAX)],
            source:source()?.into(),rgb:paint(&ctx.read()).rgb};
        f.graph()?;
        let id=ctx.document.insert_placed(ctx.layer,TYPE,1,serde_json::to_value(f)?,vec![],Transform::translation(origin))?;
        ctx.selection.clear();ctx.selection.insert(id);
        return Ok(());
    }
    let id=input["id"].as_str().and_then(|id|id.parse().ok()).ok_or("Missing Mermaid frame ID")?;
    let obj=ctx.document.editable_object(id).filter(|o|o.type_id==TYPE).ok_or("Select an editable Mermaid frame")?;
    let mut f=Frame::decode(obj.schema,&obj.payload)?;
    match input["action"].as_str(){
        Some("frame_update")=>{
            if f.source==source()?{return Ok(());}
            f.source=source()?.into();
            f.graph()?;
            ctx.document.set_payload(id,serde_json::to_value(f)?)?;
        }
        Some("frame_label")=>{
            let index=input["node"].as_u64().ok_or("Missing diagram node")? as usize;
            let label=input["label"].as_str().ok_or("Missing diagram label")?;
            crate::objects::check_label(label)?;
            let mut draft=notation::read(&f.source)?;
            let n=draft.nodes.get_mut(index).ok_or("Diagram node no longer exists")?;
            if n.form.is_marker(){return Err("Start and end markers have no label".into());}
            if n.label==label{return Ok(());}
            let family=n.form.family();
            n.label=label.into();
            f.source=notation::write(family,draft);
            f.graph()?;
            ctx.document.set_payload(id,serde_json::to_value(f)?)?;
        }
        Some("frame_detach")=>{
            let [x,y,w,_]=f.rect;
            let at=obj.transform.apply(Point::new(x+w+32.,y));
            import(ctx.document,obj.layer,f.graph()?,at)?;
        }
        _=>return Err("Unknown Mermaid frame action".into()),
    }
    Ok(())
}
pub(crate) struct FrameType;
fn transform_path(path:&mut Primitive,tr:impl Fn(Point)->Point,scale:f64) {
    use PathCommand::*;
    if let Primitive::Path{commands,stroke,..}=path {
        for c in commands{*c=match *c{Move(p)=>Move(tr(p)),Line(p)=>Line(tr(p)),Cubic(a,b,c)=>Cubic(tr(a),tr(b),tr(c)),Close=>Close};}
        if let Some(s)=stroke{s.width*=scale;}
    }
}
fn rectangle([x,y,w,h]:[f64;4],fill:Color,edge:Option<Color>)->Primitive {
    use PathCommand::*;
    Primitive::Path{commands:vec![Move(Point::new(x,y)),Line(Point::new(x+w,y)),Line(Point::new(x+w,y+h)),Line(Point::new(x,y+h)),Close],
        fill:Some(fill),stroke:edge.map(|color|Stroke{color,width:1.,opacity:1.})}
}
/// Layout used by paint, hit testing, and source/diagram edits.
fn drawing(f:&Frame)->Result<(Vec<Primitive>,Vec<serde_json::Value>)>{
    let [x,y,w,h]=f.rect;let graph=f.graph()?;
        let mut paths=Vec::new();
        for link in &graph.edges{
            let a=&graph.nodes[link.start];let b=&graph.nodes[link.end];
            let start=add(a.position,a.node.port(link.from),1.);
            let end=add(b.position,b.node.port(link.to),1.);
            paths.extend(Edge{start,end,from_direction:add(start,link.from.vector(),1.),to_direction:add(end,link.to.vector(),1.),
                label:link.label.clone(),paint:a.node.paint.clone(),link:link.link.clone()}.render(1.8));
        }
        for n in &graph.nodes{
            for mut path in n.node.render(){transform_path(&mut path,|p|add(p,n.position,1.),1.);paths.push(path);}
        }
        let [l,t,r,b]=render_bounds(&paths).ok_or("Unable to measure Mermaid graph")?;
        let dw=(r-l).max(1.);let dh=(b-t).max(1.);
        let scale=((w-24.)/dw).min((h-HEADER-24.)/dh).min(1.6);
        let dx=x+(w-dw*scale)/2.;let dy=y+HEADER+(h-HEADER-dh*scale)/2.;
    let tr=|p:Point|Point::new(dx+(p.x-l)*scale,dy+(p.y-t)*scale);
    let targets=graph.nodes.into_iter().enumerate().filter(|(_,n)|!n.node.form.is_marker()).map(|(index,n)|{
        let at=tr(n.position);
        serde_json::json!({"index":index,"label":n.node.label,
            "rect":[at.x-x,at.y-y,n.node.width*scale,n.node.height*scale]})
    }).collect();
    for path in &mut paths {transform_path(path,tr,scale);}
    Ok((paths,targets))
}

/// Projection used by the diagram presenter. This does not mutate the source.
/// # Safety
/// Both buffers must be valid for their specified lengths and not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn phenix_diagram_targets(input:*const u8,len:usize,output:*mut u8,cap:usize)->usize{
    if input.is_null() || output.is_null() || len>512*1024 || cap>512*1024{return 0;}
    // SAFETY: The size and null guards have passed. The host lends len stable input bytes until
    // parsing completes.
    let bytes=unsafe{std::slice::from_raw_parts(input,len)};
    let result=(||->Result<Vec<u8>>{
        let v=serde_json::from_slice(bytes)?;
        let frame=Frame::decode(1,&v)?;
        Ok(serde_json::to_vec(&drawing(&frame)?.1)?)
    })();
    let Ok(data)=result else{return 0;};
    if data.len()>cap{return 0;}
    // SAFETY: The encoded vector fits cap and its bytes are copied into a separate caller-owned
    // output buffer.
    unsafe{std::ptr::copy_nonoverlapping(data.as_ptr(),output,data.len());}
    data.len()
}

impl ObjectType for FrameType {
    fn id(&self)->&'static str{TYPE}
    fn validate(&self,s:u32,p:&Value)->Result<()>{Frame::decode(s,p)?.graph().map(|_|())}
    fn render(&self,s:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let f=Frame::decode(s,p)?;let [x,y,w,_]=f.rect;
        let (paths,_)=drawing(&f)?;
        out.push(rectangle(f.rect,Color(247,248,251),Some(Color(147,154,166))));
        out.push(rectangle([x+1.,y+1.,w-2.,HEADER-1.],Color(231,235,244),None));
        out.extend(paths);
        Ok(())
    }
    fn paint_bounds(&self,s:u32,p:&Value)->Result<Option<[f64;4]>>{
        let [x,y,w,h]=Frame::decode(s,p)?.rect;Ok(Some([x,y,x+w,y+h]))
    }
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn controls(&self)->Option<&dyn ObjectControls>{Some(self)}
    fn erasable(&self)->bool{true}
}
impl PayloadEditing for FrameType {
    fn handles(&self,s:u32,p:&Value)->Result<Vec<CanvasControl>>{
        let [x,y,w,h]=Frame::decode(s,p)?.rect;
        Ok([("nw",x,y),("ne",x+w,y),("sw",x,y+h),("se",x+w,y+h)].into_iter().map(|(key,x,y)|CanvasControl::handle(key,Point::new(x,y))).collect())
    }
    fn edit(&self,s:u32,p:&Value,key:&str,at:Point)->Result<Value>{
        let mut f=Frame::decode(s,p)?;let [x,y,w,h]=f.rect;
        let (left,top)=match key{"nw"=>(true,true),"ne"=>(false,true),"sw"=>(true,false),"se"=>(false,false),_=>return Err("Unknown Mermaid frame handle".into())};
        if !at.x.is_finite()||!at.y.is_finite(){return Err("Invalid handle".into());}
        let (ox,oy)=(if left{x+w}else{x},if top{y+h}else{y});
        let nw=(if left{ox-at.x}else{at.x-ox}).clamp(MIN_W,MAX);
        let nh=(if top{oy-at.y}else{at.y-oy}).clamp(MIN_H,MAX);
        f.rect=[if left{ox-nw}else{ox},if top{oy-nh}else{oy},nw,nh];Ok(serde_json::to_value(f)?)
    }
}
impl ObjectControls for FrameType {
    fn controls(&self,_:&ToolRead<'_>,o:&Object)->Result<Vec<CanvasControl>>{
        PayloadEditing::handles(self,o.schema,&o.payload)
    }
    fn edit(&self,ctx:&mut ToolContext<'_>,o:&Object,key:&str,delta:Point)->Result<()>{
        let control=PayloadEditing::handles(self,o.schema,&o.payload)?.into_iter().find(|c|c.key==key).ok_or("Unknown Mermaid handle")?;
        let at=Point::new(control.position.x+delta.x,control.position.y+delta.y);
        ctx.document.set_payload(o.id,PayloadEditing::edit(self,o.schema,&o.payload,key,at)?)
    }
}

#[test]
fn frame_retains_source_and_renders_all_supported_families(){
    for source in ["\u{feff}flowchart LR\n%% retained comment\nA-->B\n", "classDiagram\nA <|-- B\n","stateDiagram-v2\n[*] --> Running\n"]{
        let f=Frame{rect:[0.,0.,420.,240.],source:source.into(),rgb:[70,80,120]};
        let p=serde_json::to_value(f).unwrap();
        let resized=PayloadEditing::edit(&FrameType,1,&p,"nw",Point::new(414.,238.)).unwrap();
        let f=Frame::decode(1,&resized).unwrap();
        assert_eq!(f.source,source);assert_eq!(f.rect,[240.,120.,180.,120.]);
        let mut out=Vec::new();FrameType.render(1,&resized,&mut out).unwrap();assert!(out.len()>3);
    }
}

#[test]
fn rejected_edit_and_detach_preserve_the_original_frame() {
    use serde_json::json;
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let plugin=catalog.register("phenix.diagram",|()|Ok(crate::DiagramPlugin)).unwrap();
    let mut set=catalog.instance();set.load(&plugin,()).unwrap();
    let mut editor=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    let source="flowchart LR\n%% keep whitespace\nA --> B\n";
    assert!(editor.apply(crate::TOOL,0,json!({"action":"frame_create","source":source,"screen":{"x":100.,"y":100.}})).unwrap());
    let id=editor.document().objects()[0].id.to_string();
    let snapshot=serde_json::to_value(editor.document()).unwrap();
    assert!(editor.apply(crate::TOOL,0,json!({"action":"frame_update","id":id,"source":"flowchart LR\nA[unterminated"})).is_err());
    assert_eq!(serde_json::to_value(editor.document()).unwrap(),snapshot);
    assert!(editor.apply(crate::TOOL,0,json!({"action":"frame_detach","id":id})).unwrap());
    assert_eq!(editor.document().objects().len(),4);
    assert!(editor.undo());assert_eq!(editor.document().objects().len(),1);
    let reopened=Editor::new(serde_json::from_value(snapshot).unwrap(),Contributions::resolve(&set).unwrap()).unwrap();
    assert_eq!(reopened.document().objects()[0].payload["source"],source);
}

#[test]
fn visual_label_edit_updates_source_and_keeps_links(){
    use serde_json::json;
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let plugin=catalog.register("phenix.diagram",|()|Ok(crate::DiagramPlugin)).unwrap();
    let mut set=catalog.instance();set.load(&plugin,()).unwrap();
    let mut editor=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    for source in ["flowchart LR\nA[Start] --> B[Next]\n","classDiagram\nA <|-- B\n","stateDiagram-v2\nWaiting --> Executing\n"]{
        editor.apply(crate::TOOL,0,json!({"action":"frame_create","source":source,"screen":{"x":100.,"y":100.}})).unwrap();
        let id=editor.document().objects().last().unwrap().id;
        editor.apply(crate::TOOL,0,json!({"action":"frame_label","id":id.to_string(),"node":0,"label":"Review"})).unwrap();
        let payload=&editor.document().object(id).unwrap().payload;
        let draft=notation::read(payload["source"].as_str().unwrap()).unwrap();
        assert_eq!(draft.nodes[0].label,"Review");
        assert_eq!(draft.edges.len(),1);
        assert!(editor.undo());assert_eq!(editor.document().object(id).unwrap().payload["source"],source);
    }
}
