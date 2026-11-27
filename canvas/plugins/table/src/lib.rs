//! Interactive table geometry and commands. The editor owns child attachment,
//! transform reconciliation, preview transactions and generic canvas controls.
use canvas_core::*;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::collections::BTreeMap;
pub const TOOL:&str="phenix.table.create";
pub const TYPE:&str="phenix.table.grid";
const MAX:usize=32;
const MIN:f64=24.;
const PAD:f64=4.;
#[derive(Clone,Debug,Serialize,Deserialize)]
struct Track{id:u64,size:f64}
#[derive(Clone,Copy,Debug,Default,Serialize,Deserialize)]
struct CellAlign{horizontal:Alignment,vertical:Alignment}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct Table{rows:Vec<Track>,columns:Vec<Track>,next:u64,#[serde(default)]alignment:BTreeMap<String,CellAlign>}
fn key(row:u64,col:u64)->String{format!("{row}:{col}")}
fn total(tracks:&[Track])->f64{tracks.iter().map(|t|t.size).sum()}
fn offset(tracks:&[Track],i:usize)->f64{total(&tracks[..i])}
fn validate(t:&Table)->Result<()>{
    if t.rows.is_empty()||t.columns.is_empty()||t.rows.len()>MAX||t.columns.len()>MAX{return Err("invalid table dimensions".into());}
    let mut ids=std::collections::BTreeSet::new();
    for track in t.rows.iter().chain(&t.columns){
        if !track.size.is_finite()||!(MIN..=100000.).contains(&track.size)||track.id>=t.next||!ids.insert(track.id){return Err("invalid table track".into());}
    }
    for k in t.alignment.keys(){
        if !t.rows.iter().any(|r|t.columns.iter().any(|c|key(r.id,c.id)==*k)){return Err("invalid aligned cell".into());}
    }
    Ok(())
}
fn decode(schema:u32,p:&Value)->Result<Table>{
    if schema!=1{return Err("invalid table schema".into());}
    let t=serde_json::from_value(p.clone())?;validate(&t)?;Ok(t)
}
fn slot(t:&Table,r:usize,c:usize)->LayoutSlot{
    let k=key(t.rows[r].id,t.columns[c].id);
    let a=t.alignment.get(&k).copied().unwrap_or_default();
    LayoutSlot{key:k,rect:[offset(&t.columns,c),offset(&t.rows,r),t.columns[c].size,t.rows[r].size],padding:PAD,horizontal:a.horizontal,vertical:a.vertical}
}
fn grid(t:&Table)->Vec<Primitive>{
    let w=total(&t.columns);let h=total(&t.rows);
    let mut commands=vec![];
    for c in 0..=t.columns.len(){let x=offset(&t.columns,c);commands.extend([PathCommand::Move(Point::new(x,0.)),PathCommand::Line(Point::new(x,h))]);}
    for r in 0..=t.rows.len(){let y=offset(&t.rows,r);commands.extend([PathCommand::Move(Point::new(0.,y)),PathCommand::Line(Point::new(w,y))]);}
    vec![Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(65,75,82),width:1.2,opacity:1.})}]
}
fn tracks(n:usize,size:f64,next:&mut u64)->Vec<Track>{
    (0..n).map(|_|{let id=*next;*next+=1;Track{id,size}}).collect()
}
fn new_table(w:f64,h:f64,rows:usize,cols:usize)->Table{
    let mut next=1;let rows=tracks(rows,(h/rows as f64).max(MIN),&mut next);
    let columns=tracks(cols,(w/cols as f64).max(MIN),&mut next);
    Table{rows,columns,next,alignment:BTreeMap::new()}
}
struct TableType;
impl ObjectType for TableType{
    fn id(&self)->&'static str{TYPE}
    fn validate(&self,s:u32,v:&Value)->Result<()>{decode(s,v).map(|_|())}
    fn render(&self,s:u32,v:&Value,out:&mut Vec<Primitive>)->Result<()>{out.extend(grid(&decode(s,v)?));Ok(())}
    fn container(&self)->Option<&dyn ContainerLayout>{Some(self)}
    fn controls(&self)->Option<&dyn ObjectControls>{Some(self)}
}
impl ContainerLayout for TableType{
    fn slots(&self,s:u32,v:&Value)->Result<Vec<LayoutSlot>>{
        let t=decode(s,v)?;let mut out=vec![];
        for r in 0..t.rows.len(){for c in 0..t.columns.len(){out.push(slot(&t,r,c));}}
        Ok(out)
    }
}
fn glyph(lines:&[(f64,f64,f64,f64)])->Vec<PathCommand>{
    lines.iter().flat_map(|&(a,b,c,d)|[PathCommand::Move(Point::new(a,b)),PathCommand::Line(Point::new(c,d))]).collect()
}
fn control(key:String,x:f64,y:f64,gesture:ControlGesture,icon:Vec<PathCommand>)->CanvasControl{CanvasControl{key,position:Point::new(x,y),target:ControlTarget::Point,radius:10.,icon,gesture,selected:false}}
fn focus(ctx:&ToolRead<'_>,o:&Object,t:&Table)->(usize,usize){
    if let Some(focus)=ctx.focus.filter(|f|f.parent==o.id){
        for (r,row) in t.rows.iter().enumerate(){for (c,col) in t.columns.iter().enumerate(){if key(row.id,col.id)==focus.slot{return(r,c);}}}
    }
    (0,0)
}
fn rect_glyph(x:f64,y:f64,w:f64,h:f64)->Vec<PathCommand>{glyph(&[(x,y,x+w,y),(x+w,y,x+w,y+h),(x+w,y+h,x,y+h),(x,y+h,x,y)])}
fn alignment_glyph(a:CellAlign)->Vec<PathCommand>{
    let axis=|a|match a{Alignment::Start=>(-0.80,0.42),Alignment::End=>(0.38,0.42),Alignment::Stretch=>(-0.80,1.60),_=>(-0.21,0.42)};
    let (x,w)=axis(a.horizontal);let(y,h)=axis(a.vertical);
    let mut icon=rect_glyph(-1.,-1.,2.,2.);
    // A visual miniature of the content's allocation, not arrows.
    icon.extend(rect_glyph(x,y,w,h));
    for n in 1..4{let yy=y+h*n as f64/4.;icon.extend(glyph(&[(x,yy,x+w,yy)]));}
    icon
}
fn mode<'a>(ctx:&'a ToolRead<'_>,o:&Object)->&'a str{
    ctx.control_state.get(&o.id).and_then(Value::as_str).unwrap_or("normal")
}
fn directional(v:f64)->Alignment{if v< -0.33{Alignment::Start}else if v>0.33{Alignment::End}else{Alignment::Center}}
fn minimum(ctx:&ToolRead<'_>,o:&Object,t:&Table,row:bool,i:usize)->Result<f64>{
    let mut min=MIN;
    let n=if row{t.columns.len()}else{t.rows.len()};
    for j in 0..n{
        let s=if row{slot(t,i,j)}else{slot(t,j,i)};
        if let Some(b)=slot_content_bounds(ctx,o,&s.key)?{
            let a=if row{s.vertical}else{s.horizontal};
            let span=if row{b[3]-b[1]}else{b[2]-b[0]};
            if a!=Alignment::Stretch{min=min.max(span+2.*PAD+0.01);}
        }
    }
    Ok(min)
}
impl ObjectControls for TableType{
    fn controls(&self,ctx:&ToolRead<'_>,o:&Object)->Result<Vec<CanvasControl>>{
        let t=decode(o.schema,&o.payload)?;let (r,c)=focus(ctx,o,&t);
        let gap=25./ctx.view.scale;let w=total(&t.columns);let h=total(&t.rows);
        let mode=mode(ctx,o);
        let plus=||glyph(&[(-0.8,0.,0.8,0.),(0.,-0.8,0.,0.8)]);
        let minus=||glyph(&[(-0.8,0.,0.8,0.)]);
        let mut out=vec![];
        // Compact mode selector below the grid; structural controls only in
        // their explicit mode. Positions are in table-local coordinates.
        let mode_icons=[
            ("rows",glyph(&[(-0.9,-0.65,0.9,-0.65),(-0.9,0.,0.9,0.),(-0.9,0.65,0.9,0.65)])),
            ("columns",glyph(&[(-0.65,-0.9,-0.65,0.9),(0.,-0.9,0.,0.9),(0.65,-0.9,0.65,0.9)])),
            ("alignment",alignment_glyph(CellAlign{horizontal:Alignment::Center,vertical:Alignment::Center})),
        ];
        for (i,(name,icon)) in mode_icons.into_iter().enumerate(){
            let mut b=control(format!("mode:{name}"),gap*(i as f64+0.5),h+gap,ControlGesture::Tap,icon);
            b.selected=mode==name;out.push(b);
        }
        if mode=="normal"{
            for i in 0..t.columns.len(){
                let x=offset(&t.columns,i+1);
                let mut b=control(format!("width:{i}"),x,0.,ControlGesture::Drag,glyph(&[(-1.,0.,1.,0.),(-1.,0.,-0.4,-0.5),(-1.,0.,-0.4,0.5),(1.,0.,0.4,-0.5),(1.,0.,0.4,0.5)]));
                b.target=ControlTarget::Segment{end:Point::new(x,h)};out.push(b);
            }
            for i in 0..t.rows.len(){
                let y=offset(&t.rows,i+1);
                let mut b=control(format!("height:{i}"),0.,y,ControlGesture::Drag,glyph(&[(0.,-1.,0.,1.),(0.,-1.,-0.5,-0.4),(0.,-1.,0.5,-0.4),(0.,1.,-0.5,0.4),(0.,1.,0.5,0.4)]));
                b.target=ControlTarget::Segment{end:Point::new(w,y)};out.push(b);
            }
        }else if mode=="columns"||mode=="rows"{
            let rows=mode=="rows";let tracks=if rows{&t.rows}else{&t.columns};
            let (add,del)=if rows{("add_row","del_row")}else{("add_col","del_col")};
            let mut button=|k:String,pos:f64,icon:Vec<PathCommand>|{
                let(x,y)=if rows{(-gap,pos)}else{(pos,-gap)};
                out.push(control(k,x,y,ControlGesture::Tap,icon));
            };
            if tracks.len()<MAX{for i in 0..=tracks.len(){button(format!("{add}:{i}"),offset(tracks,i),plus());}}
            if tracks.len()>1{for i in 0..tracks.len(){button(format!("{del}:{i}"),offset(tracks,i)+tracks[i].size/2.,minus());}}
        }else if mode=="alignment"{
            let a=t.alignment.get(&slot(&t,r,c).key).copied().unwrap_or_default();
            let [_,y,_,height]=slot(&t,r,c).rect;
            let cx=w+2.*gap;let cy=y+height/2.;
            let mut joystick=control(format!("position:{r}:{c}"),cx,cy,ControlGesture::Position,alignment_glyph(a));
            joystick.radius=29.;out.push(joystick);
            let mut horizontal=control(format!("stretch_x:{r}:{c}"),cx-gap/2.,cy-2.*gap,ControlGesture::Tap,glyph(&[(-0.8,-0.7,-0.8,0.7),(0.8,-0.7,0.8,0.7),(-0.8,0.,0.8,0.)]));
            horizontal.selected=a.horizontal==Alignment::Stretch;out.push(horizontal);
            let mut vertical=control(format!("stretch_y:{r}:{c}"),cx+gap/2.,cy-2.*gap,ControlGesture::Tap,glyph(&[(-0.7,-0.8,0.7,-0.8),(-0.7,0.8,0.7,0.8),(0.,-0.8,0.,0.8)]));
            vertical.selected=a.vertical==Alignment::Stretch;out.push(vertical);
            let mut free=control(format!("free:{r}:{c}"),cx,cy+2.*gap,ControlGesture::Tap,glyph(&[(-0.7,-0.5,0.7,-0.5),(-0.7,0.5,0.7,0.5)]));
            free.selected=a.horizontal==Alignment::Free&&a.vertical==Alignment::Free;out.push(free);
        }
        Ok(out)
    }
    fn edit(&self,ctx:&mut ToolContext<'_>,o:&Object,k:&str,delta:Point)->Result<()>{
        let mut t=decode(o.schema,&o.payload)?;
        let parts:Vec<_>=k.split(':').collect();
        let index=|i:usize|->Result<usize>{Ok(parts.get(i).ok_or("missing control argument")?.parse()?)};
        match parts[0]{
            "mode"=>{
                let selected=*parts.get(1).ok_or("missing mode")?;
                if !matches!(selected,"rows"|"columns"|"alignment"){return Err("invalid table mode".into());}
                let read=ctx.read();let current=mode(&read,o);
                let next=if current==selected{Value::Null}else{json!(selected)};
                if next.is_null(){ctx.control_state.remove(&o.id);}else{ctx.control_state.insert(o.id,next);}
                return Ok(());
            }
            "width"|"height"=>{
                let i=index(1)?;let row=parts[0]=="height";
                let min=minimum(&ctx.read(),o,&t,row,i)?;
                let track=if row{t.rows.get_mut(i)}else{t.columns.get_mut(i)}.ok_or("unknown track")?;
                track.size=(track.size+if row{delta.y}else{delta.x}).clamp(min,100000.);
            }
            "add_row"|"add_col"=>{
                let i=index(1)?;let tracks=if parts[0]=="add_row"{&mut t.rows}else{&mut t.columns};
                if tracks.len()>=MAX{return Err("track limit".into());}
                if i>tracks.len(){return Err("invalid insertion boundary".into());}
                let size=tracks.get(i).or_else(||tracks.last()).ok_or("unknown track")?.size;let id=t.next;t.next=t.next.checked_add(1).ok_or("track ID exhausted")?;
                tracks.insert(i,Track{id,size});
            }
            "del_row"|"del_col"=>{
                let i=index(1)?;let row=parts[0]=="del_row";let tracks=if row{&mut t.rows}else{&mut t.columns};
                if tracks.len()<=1{return Err("cannot delete last track".into());}
                let id=tracks.get(i).ok_or("unknown track")?.id;tracks.remove(i);
                let removed=|k:&str|{let mut p=k.split(':');let r=p.next().and_then(|v|v.parse::<u64>().ok());let c=p.next().and_then(|v|v.parse::<u64>().ok());if row{r==Some(id)}else{c==Some(id)}};
                let children:Vec<_>=ctx.document.objects().iter().filter(|v|v.attachment.as_ref().is_some_and(|a|a.parent==o.id&&removed(&a.slot))).map(|v|v.id).collect();
                for child in children{ctx.document.remove(child)?;}
                t.alignment.retain(|k,_|!removed(k));
            }
            "position"|"stretch_x"|"stretch_y"|"free"=>{
                let r=index(1)?;let c=index(2)?;
                let k=slot(&t,r,c).key;
                let a=t.alignment.entry(k).or_default();
                match parts[0]{
                    "position"=>{
                        if a.horizontal!=Alignment::Stretch{a.horizontal=directional(delta.x);}
                        if a.vertical!=Alignment::Stretch{a.vertical=directional(delta.y);}
                    }
                    "stretch_x"=>a.horizontal=if a.horizontal==Alignment::Stretch{Alignment::Center}else{Alignment::Stretch},
                    "stretch_y"=>a.vertical=if a.vertical==Alignment::Stretch{Alignment::Center}else{Alignment::Stretch},
                    _=>*a=CellAlign::default(),
                }
            }
            _=>return Err("unknown control".into())
        }
        validate(&t)?;
        if let Some(f)=ctx.focus.as_ref().filter(|f|f.parent==o.id){
            if !t.rows.iter().any(|r|t.columns.iter().any(|c|key(r.id,c.id)==f.slot)){*ctx.focus=None;}
        }
        ctx.document.set_payload(o.id,serde_json::to_value(t)?)
    }
    fn overlay(&self,ctx:&ToolRead<'_>,o:&Object,out:&mut Vec<Primitive>)->Result<()>{
        let t=decode(o.schema,&o.payload)?;let(r,c)=focus(ctx,o,&t);let s=slot(&t,r,c);let [x,y,w,h]=s.rect;
        let inset=2./ctx.view.scale;let (x,y,w,h)=(x+inset,y+inset,(w-2.*inset).max(0.),(h-2.*inset).max(0.));
        let commands=vec![PathCommand::Move(Point::new(x,y)),PathCommand::Line(Point::new(x+w,y)),PathCommand::Line(Point::new(x+w,y+h)),PathCommand::Line(Point::new(x,y+h)),PathCommand::Close];
        out.push(Primitive::Path{commands:commands.iter().map(|p|p.transformed(o.transform)).collect(),fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1./ctx.view.scale,opacity:1.})});Ok(())
    }
}
struct TableTool;
fn params()->Vec<Parameter>{vec![Parameter::number("rows","Rows",2.,1.,8.,&[2.,3.,4.,5.]).quick("M 3 4 L 21 4 M 3 12 L 21 12 M 3 20 L 21 20"),Parameter::number("columns","Columns",2.,1.,8.,&[2.,3.,4.,5.]).quick("M 4 3 L 4 21 M 12 3 L 12 21 M 20 3 L 20 21")]}
fn dimensions(settings:&Value)->Result<(usize,usize)>{let v=resolve_parameters(&params(),settings.get("params").unwrap_or(&Value::Null))?;Ok((v["rows"].as_f64().unwrap_or(2.).round() as usize,v["columns"].as_f64().unwrap_or(2.).round() as usize))}
fn target(ctx:&ToolRead<'_>,p:Point)->Option<(u64,u64,u64)>{
    for o in ctx.document.objects().iter().rev().filter(|o|o.type_id==TYPE&&ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible&&!l.locked)){
        let q=o.transform.inverse()?.apply(p);let t=decode(o.schema,&o.payload).ok()?;
        let r=(0..t.rows.len()).find(|&i|q.y>=offset(&t.rows,i)&&q.y<offset(&t.rows,i+1));
        let c=(0..t.columns.len()).find(|&i|q.x>=offset(&t.columns,i)&&q.x<offset(&t.columns,i+1));
        if let (Some(r),Some(c))=(r,c){return Some((o.id,t.rows[r].id,t.columns[c].id));}
    }
    None
}
fn bounds(a:Point,b:Point)->(Point,f64,f64){(Point::new(a.x.min(b.x),a.y.min(b.y)),(a.x-b.x).abs(),(a.y-b.y).abs())}
impl Tool for TableTool{
    fn id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Table"}
    fn icon(&self)->Option<&'static str>{Some("M 3 4 L 21 4 L 21 20 L 3 20 Z M 3 10 L 21 10 M 3 15 L 21 15 M 12 4 L 12 20")}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn object_controls(&self)->bool{true}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{ParameterPanel::new(params(),ctx.settings.get("params").unwrap_or(&Value::Null))}
    fn menu(&self,_:&ToolRead<'_>)->Result<Option<ToolMenu>>{Ok(Some(ToolMenu{title:"Table dimensions".into(),choices:vec![]}))}
    fn interaction_status(&self,_:&ToolRead<'_>)->Result<Option<InteractionStatus>>{Ok(Some(InteractionStatus{hint:"Drag to create · tap cell · hover divider · choose edit mode below".into(),pending:false,cancel:None,back:None}))}
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(p)=input.get("settings"){
            let p=resolve_parameters(&params(),p)?;
            if ctx.settings.is_null(){*ctx.settings=json!({});}
            ctx.settings["params"]=p;return Ok(());
        }
        let a:Point=serde_json::from_value(input["start"].clone())?;
        let b:Point=serde_json::from_value(input["end"].clone())?;
        if ctx.settings.is_null(){*ctx.settings=json!({});}
        if let Some((id,r,c))=target(&ctx.read(),a){
            ctx.selection.clear();ctx.selection.insert(id);*ctx.focus=Some(Attachment{parent:id,slot:key(r,c)});
            let delta=Point::new(b.x-a.x,b.y-a.y);
            if delta.x.hypot(delta.y)*ctx.view.scale>3.{ctx.document.translate(id,delta)?;}
            return Ok(());
        }
        let (at,w,h)=bounds(a,b);if w*ctx.view.scale<3.||h*ctx.view.scale<3.{ctx.selection.clear();return Ok(());}
        let (r,c)=dimensions(ctx.settings)?;let t=new_table(w,h,r,c);
        let id=ctx.document.insert(ctx.layer,TYPE,1,serde_json::to_value(&t)?)?;
        ctx.document.set_transform(id,Transform::translation(at))?;
        ctx.selection.clear();ctx.selection.insert(id);*ctx.focus=Some(Attachment{parent:id,slot:key(t.rows[0].id,t.columns[0].id)});Ok(())
    }

}
impl GestureTool for TableTool{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value>{let(a,b)=gesture_points(samples,ctx)?;Ok(json!({"start":a,"end":b}))}
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let a:Point=serde_json::from_value(input["start"].clone())?;let b:Point=serde_json::from_value(input["end"].clone())?;
        let mut p=GesturePreview::new(ctx.view);
        if let Some((id,_,_))=target(ctx,a){
            if let Some(o)=ctx.document.objects().iter().find(|o|o.id==id){p.object_transforms.insert(id,o.transform.then(Transform::translation(Point::new(b.x-a.x,b.y-a.y))));}
        }else{
            let (at,w,h)=bounds(a,b);let(r,c)=dimensions(ctx.settings)?;
            if w*ctx.view.scale>=3.&&h*ctx.view.scale>=3.{p.groups.push((Transform::translation(at),grid(&new_table(w,h,r,c))));}
        }
        Ok(p)
    }
}
pub struct TablePlugin;
impl phenix_plugin::PluginInstance for TablePlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(ObjectContribution(Box::new(TableType)))?;
        r.add(ToolContribution(Box::new(TableTool)))?;
        r.add(Workspace::new("phenix.table.workspace","Tables",&[TOOL]))
    }
}
