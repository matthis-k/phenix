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
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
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
    fn present(&self,s:canvas_core::PresentationSubject<'_>,out:&mut canvas_core::Presentation)->Result<()>{
        let t=decode(s.schema,s.payload)?;let w=total(&t.columns);let h=total(&t.rows);let a=s.transform.apply(Point::new(0.,0.));let b=s.transform.apply(Point::new(w,0.));let c=s.transform.apply(Point::new(0.,h));out.measurement_origin=Some(s.transform.apply(Point::new(w/2.,h/2.)));
        out.distance(a,b,"",Point::new(b.y-a.y,a.x-b.x));out.distance(a,c,"",Point::new(a.y-c.y,c.x-a.x));Ok(())
    }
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
fn control(key:String,x:f64,y:f64,gesture:ControlGesture,icon:Vec<PathCommand>)->CanvasControl{CanvasControl{key,position:Point::new(x,y),target:ControlTarget::Point,radius:10.,icon,gesture,shape:Default::default(),selected:false}}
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
/// Transient selection uses stable track IDs, independent of coordinates and
/// document undo history. None on an axis means the entire axis.
#[derive(Clone,Copy,Debug,Default,Serialize,Deserialize)]
struct CellRange{
    rows:Option<[u64;2]>,
    columns:Option<[u64;2]>,
}
#[derive(Clone,Debug,Default,Serialize,Deserialize)]
struct TableState{
    #[serde(default)] mode:String,
    #[serde(default)] range:Option<CellRange>,
}
fn state(ctx:&ToolRead<'_>,o:&Object)->TableState{
    ctx.control_state.get(&o.id).and_then(|v|serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}
fn range_indices(tracks:&[Track],ids:Option<[u64;2]>)->Option<(usize,usize)>{
    match ids{
        None=>Some((0,tracks.len()-1)),
        Some([a,b])=>{
            let a=tracks.iter().position(|t|t.id==a)?;
            let b=tracks.iter().position(|t|t.id==b)?;
            Some((a.min(b),a.max(b)))
        }
    }
}
type CellRect=(usize,usize,usize,usize);
fn selected_rect(ctx:&ToolRead<'_>,o:&Object,t:&Table)->CellRect{
    if let Some(range)=state(ctx,o).range{
        if let (Some((r0,r1)),Some((c0,c1)))=(range_indices(&t.rows,range.rows),range_indices(&t.columns,range.columns)){
            return(r0,c0,r1,c1);
        }
    }
    let(r,c)=focus(ctx,o,t);(r,c,r,c)
}
fn save_range(ctx:&mut ToolContext<'_>,o:&Object,t:&Table,range:CellRange)->Result<()>{
    let mut state=state(&ctx.read(),o);
    let(r,_)=range_indices(&t.rows,range.rows).ok_or("invalid row range")?;
    let(c,_)=range_indices(&t.columns,range.columns).ok_or("invalid column range")?;
    state.range=Some(range);
    ctx.selection.clear();ctx.selection.insert(o.id);
    *ctx.focus=Some(Attachment{parent:o.id,slot:key(t.rows[r].id,t.columns[c].id)});
    ctx.control_state.insert(o.id,serde_json::to_value(state)?);Ok(())
}
fn range_from_points(t:&Table,o:&Object,a:Point,b:Point)->Result<CellRange>{
    let inv=o.transform.inverse().ok_or("invalid table transform")?;
    let a=inv.apply(a);let b=inv.apply(b);
    let index=|tracks:&[Track],at:f64|->usize{
        (0..tracks.len()).find(|&i|at<offset(tracks,i+1)).unwrap_or(tracks.len()-1)
    };
    Ok(CellRange{rows:Some([t.rows[index(&t.rows,a.y)].id,t.rows[index(&t.rows,b.y)].id]),
        columns:Some([t.columns[index(&t.columns,a.x)].id,t.columns[index(&t.columns,b.x)].id])})
}
fn range_overlay(ctx:&ToolRead<'_>,o:&Object,t:&Table,rect:CellRect,out:&mut Vec<Primitive>){
    let(r0,c0,r1,c1)=rect;
    let x=offset(&t.columns,c0);let y=offset(&t.rows,r0);
    let w=offset(&t.columns,c1+1)-x;let h=offset(&t.rows,r1+1)-y;
    let inset=2./ctx.view.scale;let (x,y,w,h)=(x+inset,y+inset,(w-2.*inset).max(0.),(h-2.*inset).max(0.));
    let commands=vec![PathCommand::Move(Point::new(x,y)),PathCommand::Line(Point::new(x+w,y)),PathCommand::Line(Point::new(x+w,y+h)),PathCommand::Line(Point::new(x,y+h)),PathCommand::Close];
    out.push(Primitive::Path{commands:commands.iter().map(|p|p.transformed(o.transform)).collect(),fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:2./ctx.view.scale,opacity:1.})});
}
fn selected_keys(t:&Table,(r0,c0,r1,c1):CellRect)->Vec<String>{
    (r0..=r1).flat_map(|r|(c0..=c1).map(move|c|key(t.rows[r].id,t.columns[c].id))).collect()
}
fn uniform(t:&Table,keys:&[String],horizontal:bool)->Option<Alignment>{
    let mut values=keys.iter().map(|k|{let a=t.alignment.get(k).copied().unwrap_or_default();if horizontal{a.horizontal}else{a.vertical}});
    let first=values.next()?;
    values.all(|v|v==first).then_some(first)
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
    fn show_details(&self,ctx:&ToolRead<'_>,o:&Object)->bool{state(ctx,o).mode.is_empty()}
    fn controls(&self,ctx:&ToolRead<'_>,o:&Object)->Result<Vec<CanvasControl>>{
        let t=decode(o.schema,&o.payload)?;let (r,c,r1,c1)=selected_rect(ctx,o,&t);
        let gap=25./ctx.view.scale;let w=total(&t.columns);let h=total(&t.rows);
        let state=state(ctx,o);let mode=state.mode.as_str();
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
        if mode.is_empty(){
            for i in 0..t.columns.len(){
                let x=offset(&t.columns,i+1);
                let mut b=control(format!("width:{i}"),x,0.,ControlGesture::DragAlong{axis:Point::new(1.,0.)},glyph(&[(-1.,0.,1.,0.),(-1.,0.,-0.4,-0.5),(-1.,0.,-0.4,0.5),(1.,0.,0.4,-0.5),(1.,0.,0.4,0.5)]));
                b.target=ControlTarget::Segment{end:Point::new(x,h)};out.push(b);
            }
            for i in 0..t.rows.len(){
                let y=offset(&t.rows,i+1);
                let mut b=control(format!("height:{i}"),0.,y,ControlGesture::DragAlong{axis:Point::new(0.,1.)},glyph(&[(0.,-1.,0.,1.),(0.,-1.,-0.5,-0.4),(0.,-1.,0.5,-0.4),(0.,1.,-0.5,0.4),(0.,1.,0.5,0.4)]));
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
            let keys=selected_keys(&t,(r,c,r1,c1));
            let ax=uniform(&t,&keys,true);let ay=uniform(&t,&keys,false);
            let a=CellAlign{horizontal:ax.unwrap_or_default(),vertical:ay.unwrap_or_default()};
            // Row/column selection headers are distinct from structural
            // add/delete modes. The corner selects the whole table.
            let header=|key:String,x:f64,y:f64,selected:bool,icon:Vec<PathCommand>|{
                let mut b=control(key,x,y,ControlGesture::Tap,icon);b.selected=selected;b
            };
            for i in 0..t.rows.len(){
                out.push(header(format!("select_row:{i}"),-gap,offset(&t.rows,i)+t.rows[i].size/2.,
                    i>=r&&i<=r1&&c==0&&c1==t.columns.len()-1,
                    glyph(&[(-0.8,0.,0.8,0.),(0.3,-0.5,0.8,0.),(0.3,0.5,0.8,0.)])));
            }
            for i in 0..t.columns.len(){
                out.push(header(format!("select_column:{i}"),offset(&t.columns,i)+t.columns[i].size/2.,-gap,
                    i>=c&&i<=c1&&r==0&&r1==t.rows.len()-1,
                    glyph(&[(0.,-0.8,0.,0.8),(-0.5,0.3,0.,0.8),(0.5,0.3,0.,0.8)])));
            }
            out.push(header("select_all".into(),-gap,-gap,r==0&&c==0&&r1==t.rows.len()-1&&c1==t.columns.len()-1,rect_glyph(-0.8,-0.8,1.6,1.6)));
            let cy=(offset(&t.rows,r)+offset(&t.rows,r1+1))/2.;let cx=w+2.*gap;
            let icon=if ax.is_none()||ay.is_none(){glyph(&[(-0.7,0.,0.7,0.),(-0.7,-0.5,0.7,-0.5),(-0.7,0.5,0.7,0.5)])}else{alignment_glyph(a)};
            let mut joystick=control("position".into(),cx,cy,ControlGesture::Position,icon);
            joystick.radius=29.;out.push(joystick);
            let mut horizontal=control("stretch_x".into(),cx-gap/2.,cy-2.*gap,ControlGesture::Tap,glyph(&[(-0.8,-0.7,-0.8,0.7),(0.8,-0.7,0.8,0.7),(-0.8,0.,0.8,0.)]));
            horizontal.selected=a.horizontal==Alignment::Stretch;out.push(horizontal);
            let mut vertical=control("stretch_y".into(),cx+gap/2.,cy-2.*gap,ControlGesture::Tap,glyph(&[(-0.7,-0.8,0.7,-0.8),(-0.7,0.8,0.7,0.8),(0.,-0.8,0.,0.8)]));
            vertical.selected=a.vertical==Alignment::Stretch;out.push(vertical);
            let mut free=control("free".into(),cx,cy+2.*gap,ControlGesture::Tap,glyph(&[(-0.7,-0.5,0.7,-0.5),(-0.7,0.5,0.7,0.5)]));
            free.selected=ax==Some(Alignment::Free)&&ay==Some(Alignment::Free);out.push(free);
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
                let mut state=state(&ctx.read(),o);
                state.mode=if state.mode==selected{String::new()}else{selected.into()};
                if state.mode.is_empty(){state.range=None;}
                ctx.control_state.insert(o.id,serde_json::to_value(state)?);
                return Ok(());
            }
            "select_row"|"select_column"|"select_all"=>{
                let range=match parts[0]{
                    "select_row"=>{let id=t.rows.get(index(1)?).ok_or("unknown row")?.id;CellRange{rows:Some([id,id]),columns:None}},
                    "select_column"=>{let id=t.columns.get(index(1)?).ok_or("unknown column")?.id;CellRange{rows:None,columns:Some([id,id])}},
                    _=>CellRange::default(),
                };
                return save_range(ctx,o,&t,range);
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
                let children=ctx.document.objects().iter().filter(|v|v.attachment.as_ref().is_some_and(|a|a.parent==o.id&&removed(&a.slot))).map(|v|v.id).collect();
                ctx.document.remove_many(&children)?;
                t.alignment.retain(|k,_|!removed(k));
            }
            "position"|"stretch_x"|"stretch_y"|"free"=>{
                let keys=selected_keys(&t,selected_rect(&ctx.read(),o,&t));
                let stretch_x=uniform(&t,&keys,true)==Some(Alignment::Stretch);
                let stretch_y=uniform(&t,&keys,false)==Some(Alignment::Stretch);
                for k in keys{
                    let a=t.alignment.entry(k).or_default();
                    match parts[0]{
                        "position"=>{
                            if !stretch_x{a.horizontal=directional(delta.x);}
                            if !stretch_y{a.vertical=directional(delta.y);}
                        }
                        "stretch_x"=>a.horizontal=if stretch_x{Alignment::Center}else{Alignment::Stretch},
                        "stretch_y"=>a.vertical=if stretch_y{Alignment::Center}else{Alignment::Stretch},
                        _=>*a=CellAlign::default(),
                    }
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
        let t=decode(o.schema,&o.payload)?;
        range_overlay(ctx,o,&t,selected_rect(ctx,o,&t),out);Ok(())
    }
}
struct TableTool;
fn params()->Vec<Parameter>{vec![Parameter::number("rows","Rows",2.,1.,8.,&[2.,3.,4.,5.]).integer().describe("Initial number of rows in a new table."),Parameter::number("columns","Columns",2.,1.,8.,&[2.,3.,4.,5.]).integer().describe("Initial number of columns in a new table.")]}
fn dimensions(settings:&Value)->Result<(usize,usize)>{let v=resolve_parameters(&params(),settings.get("params").unwrap_or(&Value::Null))?;Ok((v["rows"].as_f64().unwrap_or(2.) as usize,v["columns"].as_f64().unwrap_or(2.) as usize))}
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
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::SIDEBAR_SURFACE]}
    fn id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Table"}
    fn icon(&self)->Option<&'static str>{Some("M 5.5 4.5 H 18.5 Q 20 4.5 20 6 V 18 Q 20 19.5 18.5 19.5 H 5.5 Q 4 19.5 4 18 V 6 Q 4 4.5 5.5 4.5 Z M 4 9.5 H 20 M 4 14.5 H 20 M 12 4.5 V 19.5")}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{
        Ok(["create","select-cell","move","alignment-range","row-column-header","resize-control"].into_iter().map(ScenarioMethod::pointer).collect())
    }
    fn scenarios(&self)->Result<Vec<ToolScenario>>{
        let mut out=vec![];
        for device in POINTER_DEVICES{
            for method in ["create","select-cell","move","alignment-range","row-column-header","resize-control"]{
                let mut steps=vec![
                    scenario_gesture(device,&[Point::new(40.,40.),Point::new(240.,200.)]),
                    ScenarioStep::Expect(ScenarioExpectation{objects:Some(1),object_type:Some(TYPE.into()),selection:Some(1),..Default::default()})
                ];
                match method{
                    "create"=>{},
                    "select-cell"=>{
                        steps.push(scenario_gesture(device,&[Point::new(190.,160.)]));
                        steps.push(ScenarioStep::Check(|e|{let o=&e.document().objects()[0];if o.transform!=Transform::translation(Point::new(40.,40.)){return Err("tap moved table".into());}Ok(())}));
                        // The generated row/column IDs are deterministic.
                        steps.push(ScenarioStep::Expect(ScenarioExpectation{focus_slot:Some("2:4".into()),..Default::default()}));
                    },
                    "move"=>{
                        steps.push(scenario_gesture(device,&[Point::new(90.,80.),Point::new(115.,105.)]));
                        steps.push(ScenarioStep::Expect(ScenarioExpectation{transform:Some(Transform::translation(Point::new(65.,65.))),..Default::default()}));
                    },
                    "resize-control"=>{
                        steps.push(scenario_gesture(device,&[Point::new(140.,80.),Point::new(165.,80.)]));
                        steps.push(ScenarioStep::Check(|e|{let o=&e.document().objects()[0];let t=decode(o.schema,&o.payload)?;if t.columns[0].size!=125.{return Err("column resize did not apply".into());}Ok(())}));
                    },
                    "alignment-range"|"row-column-header"=>{
                        steps.push(scenario_gesture(device,&[Point::new(102.5,225.)]));
                        if method=="alignment-range"{
                            steps.push(scenario_gesture(device,&[Point::new(90.,80.),Point::new(190.,160.)]));
                            steps.push(scenario_gesture(device,&[Point::new(277.5,70.)]));
                            steps.push(ScenarioStep::Check(|e|{let o=&e.document().objects()[0];let t=decode(o.schema,&o.payload)?;if t.alignment.len()!=4||t.alignment.values().any(|a|a.horizontal!=Alignment::Stretch){return Err("range alignment not applied to four cells".into());}Ok(())}));
                        }else{
                            steps.push(scenario_gesture(device,&[Point::new(15.,80.)]));
                            steps.push(scenario_gesture(device,&[Point::new(277.5,30.)]));
                            steps.push(ScenarioStep::Check(|e|{let o=&e.document().objects()[0];let t=decode(o.schema,&o.payload)?;if t.alignment.len()!=2||t.alignment.values().any(|a|a.horizontal!=Alignment::Stretch){return Err("header did not select complete row".into());}Ok(())}));
                        }
                    },
                    _=>unreachable!()
                }
                out.push(ToolScenario{method:method.into(),device:(*device).into(),steps});
            }
        }
        Ok(out)
    }
    fn object_controls(&self)->bool{true}
    fn touch_target(&self,ctx:&ToolRead<'_>,at:Point)->Result<bool>{
        Ok(target(ctx,at).and_then(|(id,_,_)|ctx.document.objects().iter().find(|o|o.id==id))
            .is_some_and(|o|ctx.selection.contains(&o.id)&&state(ctx,o).mode=="alignment"))
    }
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{ParameterPanel::new(params(),ctx.settings.get("params").unwrap_or(&Value::Null))}
    fn menu(&self,_:&ToolRead<'_>)->Result<Option<ToolMenu>>{Ok(Some(ToolMenu{title:"Table dimensions".into(),choices:vec![]}))}
    fn interaction_status(&self,_:&ToolRead<'_>)->Result<Option<InteractionStatus>>{Ok(Some(InteractionStatus{hint:"Drag to create · alignment mode: drag cells or tap row/column headers".into(),pending:false,cancel:None,back:None,confirm:None,accept_adjustment:None,secondary:None}))}
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(p)=input.get("settings"){
            let p=canvas_core::update_parameters(&params(),ctx.settings.get("params").unwrap_or(&Value::Null),p)?;
            if ctx.settings.is_null(){*ctx.settings=json!({});}
            ctx.settings["params"]=p;return Ok(());
        }
        let a:Point=serde_json::from_value(input["start"].clone())?;
        let b:Point=serde_json::from_value(input["end"].clone())?;
        if ctx.settings.is_null(){*ctx.settings=json!({});}
        if let Some((id,r,c))=target(&ctx.read(),a){
            let o=ctx.document.objects().iter().find(|o|o.id==id).ok_or("missing table")?.clone();
            if ctx.selection.contains(&id)&&state(&ctx.read(),&o).mode=="alignment"{
                let t=decode(o.schema,&o.payload)?;
                return save_range(ctx,&o,&t,range_from_points(&t,&o,a,b)?);
            }
            ctx.selection.clear();ctx.selection.insert(id);*ctx.focus=Some(Attachment{parent:id,slot:key(r,c)});
            let mut state=state(&ctx.read(),&o);state.range=None;
            ctx.control_state.insert(id,serde_json::to_value(state)?);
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
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{let(a,b)=gesture_points(samples,ctx)?;Ok(Some(json!({"start":a,"end":b})))}
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let a:Point=serde_json::from_value(input["start"].clone())?;let b:Point=serde_json::from_value(input["end"].clone())?;
        let mut p=GesturePreview::new(ctx.view);
        if let Some((id,_,_))=target(ctx,a){
            if let Some(o)=ctx.document.objects().iter().find(|o|o.id==id){
                if ctx.selection.contains(&id)&&state(ctx,o).mode=="alignment"{
                    let t=decode(o.schema,&o.payload)?;let range=range_from_points(&t,o,a,b)?;
                    let(r0,r1)=range_indices(&t.rows,range.rows).ok_or("invalid row range")?;
                    let(c0,c1)=range_indices(&t.columns,range.columns).ok_or("invalid column range")?;
                    p.replace_overlay=true;range_overlay(ctx,o,&t,(r0,c0,r1,c1),&mut p.paths);
                }else{p.object_transforms.insert(id,o.transform.then(Transform::translation(Point::new(b.x-a.x,b.y-a.y))));}
            }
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
        r.add(Workspace::new("phenix.table.workspace","Tables",&[TOOL]))?;
        r.add(canvas_core::ToolCatalog{id:"table",deferred:&[TOOL],..Default::default()})
    }
}
