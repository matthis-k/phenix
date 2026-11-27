//! Generic layout ownership and canvas-level interaction controls.
//! Containers define their slots; the core reconciles ordinary child objects.
use super::*;

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct Attachment{pub parent:u64,pub slot:String}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Alignment{#[default] Free,Start,Center,End,Stretch}
#[derive(Clone,Debug,PartialEq)]
pub struct LayoutSlot{
    pub key:String,
    /// Local outer allocation and content padding. Hit routing uses the full
    /// allocation; alignment uses the inset content rectangle.
    pub rect:[f64;4],
    pub padding:f64,
    pub horizontal:Alignment,
    pub vertical:Alignment,
}
pub trait ContainerLayout:Send+Sync{
    fn slots(&self,schema:u32,payload:&Value)->Result<Vec<LayoutSlot>>;
}
fn slots(c:&Contributions,o:&Object)->Result<Vec<LayoutSlot>>{
    let Some(p)=c.objects.get(o.type_id.as_str())else{return Ok(vec![]);};
    let Some(layout)=p.0.container()else{return Ok(vec![]);};
    let slots=layout.slots(o.schema,&o.payload)?;
    let mut keys=BTreeSet::new();
    for s in &slots{
        if s.key.is_empty()||!keys.insert(&s.key)||!s.rect.iter().all(|v|v.is_finite())||!s.padding.is_finite()||s.padding<0.||s.rect[2]<=2.*s.padding||s.rect[3]<=2.*s.padding{return Err("invalid layout slot".into());}
    }
    Ok(slots)
}
pub(crate) fn validate_attachments(c:&Contributions,d:&Document)->Result<()>{
    for o in d.objects(){
        if let Some(a)=&o.attachment{
            let parent=d.objects().iter().find(|p|p.id==a.parent).ok_or("missing parent")?;
            // Unknown providers preserve ownership and payloads.
            if c.objects.contains_key(&parent.type_id)&&!slots(c,parent)?.iter().any(|s|s.key==a.slot){return Err("unknown layout slot".into());}
        }
    }
    Ok(())
}
fn contains([x,y,w,h]:[f64;4],p:Point)->bool{p.x>=x&&p.x<x+w&&p.y>=y&&p.y<y+h}
fn slot_at(c:&Contributions,d:&Document,at:Point,layer:u64)->Result<Option<Attachment>>{
    for p in d.objects().iter().rev().filter(|o|o.layer==layer&&o.attachment.is_none()){
        if let Some(inv)=p.transform.inverse(){
            let local=inv.apply(at);
            if let Some(s)=slots(c,p)?.into_iter().find(|s|contains(s.rect,local)){return Ok(Some(Attachment{parent:p.id,slot:s.key}));}
        }
    }
    Ok(None)
}
fn read<'a>(c:&'a Contributions,d:&'a Document,selection:&'a BTreeSet<u64>,settings:&'a Value)->ToolRead<'a>{
    ToolRead{document:d,contributions:c,view:Viewport::default(),selection,active_layer:0,settings,focus:None}
}
fn merge(a:Option<[f64;4]>,b:[f64;4])->Option<[f64;4]>{Some(match a{None=>b,Some(a)=>[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]})}
/// Bounds of the content as one group in the container's coordinate space.
pub fn slot_content_bounds(ctx:&ToolRead<'_>,parent:&Object,key:&str)->Result<Option<[f64;4]>>{
    let inv=parent.transform.inverse().ok_or("invalid container transform")?;
    let slot=slots(ctx.contributions,parent)?.into_iter().find(|s|s.key==key).ok_or("unknown slot")?;
    let mut bounds=None;
    for o in ctx.document.objects().iter().filter(|o|o.attachment.as_ref().is_some_and(|a|a.parent==parent.id&&a.slot==key)){
        let mut local=o.clone();local.transform=o.layout_base.map(|b|b.then(slot_origin(&slot))).unwrap_or_else(||o.transform.then(inv));
        if let Some(b)=ctx.object_bounds(&local)?{bounds=merge(bounds,b);}
    }
    Ok(bounds)
}
fn axis(align:Alignment,start:f64,size:f64,min:f64,max:f64)->Result<(f64,f64)>{
    let extent=max-min;
    if extent>size+1e-6&&align!=Alignment::Stretch{return Err("content exceeds available slot size".into());}
    let (scale,target)=match align{
        Alignment::Free=>(1.,min.max(start).min((start+size-extent).max(start))),
        Alignment::Start=>(1.,start),
        Alignment::Center=>(1.,start+(size-extent)/2.),
        Alignment::End=>(1.,start+size-extent),
        Alignment::Stretch if extent>1e-9=>(size/extent,start),
        Alignment::Stretch=>(1.,start+size/2.),
    };
    Ok((scale,target-min*scale))
}
fn slot_origin(s:&LayoutSlot)->Transform{
    Transform::translation(Point::new(s.rect[0]+s.padding,s.rect[1]+s.padding))
}
fn intrinsic_world(o:&Object,parent:&Object,slot:&LayoutSlot)->Result<Transform>{
    Ok(match o.layout_base{
        Some(base)=>base.then(slot_origin(slot)).then(parent.transform),
        None=>o.transform,
    })
}
/// World-space transforms are materialized for ordinary hit-testing and
/// rendering. Intrinsic transforms preserve content size even across stretch
/// mode changes. Automatic attachment currently targets top-level containers.
pub(crate) fn reconcile_layout(c:&Contributions,old:&Document,next:&mut Document,origin:Option<Point>,layer:u64)->Result<()>{
    if let Some(at)=origin{
        if let Some(a)=slot_at(c,old,at,layer)?{
            for o in next.objects.iter_mut().filter(|o|!old.objects().iter().any(|p|p.id==o.id)&&o.layer==layer){
                if c.objects.get(&o.type_id).is_some_and(|p|p.0.container().is_some()){continue;}
                o.attachment=Some(a.clone());
            }
        }
    }
    let parent_ids:BTreeSet<_>=next.objects().iter().filter_map(|o|o.attachment.as_ref().map(|a|a.parent)).collect();
    for id in parent_ids{
        let parent=next.objects().iter().find(|o|o.id==id).ok_or("missing parent")?.clone();
        if !c.objects.contains_key(&parent.type_id){continue;}
        let current_slots=slots(c,&parent)?;
        let previous=old.objects().iter().find(|o|o.id==id);
        let previous_slots=match previous{Some(o)=>slots(c,o)?,None=>vec![]};
        let keys:BTreeSet<_>=next.objects().iter().filter_map(|o|o.attachment.as_ref().filter(|a|a.parent==id).map(|a|a.slot.clone())).collect();
        for key in keys{
            let slot=current_slots.iter().find(|s|s.key==key).ok_or("slot removal must remove its contents")?;
            let prior=previous_slots.iter().find(|s|s.key==key);
            let group:Vec<_>=next.objects().iter().filter(|o|o.attachment.as_ref().is_some_and(|a|a.parent==id&&a.slot==key)).map(|o|o.id).collect();
            let layout_changed=previous.is_none_or(|p|p.transform!=parent.transform)||prior!=Some(slot);
            let changed=layout_changed||group.iter().any(|id|old.objects().iter().find(|o|o.id==*id)!=next.objects().iter().find(|o|o.id==*id))
                ||old.objects().iter().any(|o|o.attachment.as_ref().is_some_and(|a|a.parent==parent.id&&a.slot==key)&&!group.contains(&o.id));
            if !changed{continue;}
            let world_to_base=slot_origin(slot).then(parent.transform).inverse().ok_or("invalid container transform")?;
            // Recover the prior display-to-intrinsic transform once for new
            // drawing and edits, rather than baking alignment/stretch into ink.
            let prior_frame=match (previous,prior){
                (Some(p),Some(s))=>Some((p,s,slot_origin(s).then(p.transform).inverse().ok_or("invalid prior frame")?)),
                _=>None,
            };
            let mut display_to_base=world_to_base;
            if let Some((p,s,inv))=prior_frame{
                display_to_base=inv;
                if let Some(o)=old.objects().iter().find(|o|o.attachment.as_ref().is_some_and(|a|a.parent==id&&a.slot==key)&&o.layout_base.is_some()){
                    if let Some(inverse)=o.transform.inverse(){display_to_base=inverse.then(intrinsic_world(o,p,s)?).then(inv);}
                }
            }
            for o in next.objects.iter_mut().filter(|o|group.contains(&o.id)){
                let before=old.objects().iter().find(|p|p.id==o.id);
                if let Some(old_child)=before{
                    if old_child.transform==o.transform{
                        if let Some(base)=old_child.layout_base{o.layout_base=Some(base);continue;}
                    }
                }
                o.layout_base=Some(o.transform.then(display_to_base));
            }
            let selection=BTreeSet::new();let settings=Value::Null;
            let ctx=read(c,next,&selection,&settings);
            let mut bounds=None;
            for o in next.objects().iter().filter(|o|group.contains(&o.id)){
                let mut local=o.clone();local.transform=o.layout_base.ok_or("missing intrinsic transform")?;
                if let Some(b)=ctx.object_bounds(&local)?{bounds=merge(bounds,b);}
            }
            let Some(bounds)=bounds else{continue;};
            let w=slot.rect[2]-2.*slot.padding;let h=slot.rect[3]-2.*slot.padding;
            let (sx,dx)=axis(slot.horizontal,0.,w,bounds[0],bounds[2])?;
            let (sy,dy)=axis(slot.vertical,0.,h,bounds[1],bounds[3])?;
            let adjustment=Transform([sx,0.,0.,sy,dx,dy]).then(slot_origin(slot)).then(parent.transform);
            for o in next.objects.iter_mut().filter(|o|group.contains(&o.id)){
                o.transform=o.layout_base.ok_or("missing intrinsic transform")?.then(adjustment);
            }
        }
    }
    Ok(())
}

/// Open object behavior, closed visual input vocabulary. The control's
/// command key is opaque to core and never interpreted by the host.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ControlGesture{Tap,Drag}
#[derive(Clone,Debug)]
pub struct CanvasControl{
    pub key:String,
    pub position:Point,
    pub icon:Vec<PathCommand>, // normalized [-1,1] coordinates
    pub gesture:ControlGesture,
    pub selected:bool,
}
pub trait ObjectControls:Send+Sync{
    fn controls(&self,ctx:&ToolRead<'_>,object:&Object)->Result<Vec<CanvasControl>>;
    fn edit(&self,ctx:&mut ToolContext<'_>,object:&Object,key:&str,delta:Point)->Result<()>;
    fn overlay(&self,_ctx:&ToolRead<'_>,_object:&Object,_out:&mut Vec<Primitive>)->Result<()>{Ok(())}
}
pub(crate) struct ControlHit{object:Object,control:CanvasControl}
impl ControlHit{
    pub(crate) fn command(&self,a:Point,b:Point,view:Viewport)->Option<Point>{
        let moving=(a.x-b.x).hypot(a.y-b.y)*view.scale>3.;
        match self.control.gesture{
            ControlGesture::Tap if moving=>None,
            ControlGesture::Tap=>Some(Point::new(0.,0.)),
            ControlGesture::Drag if moving=>{
                let inv=self.object.transform.inverse()?;
                let a=inv.apply(a);let b=inv.apply(b);Some(Point::new(b.x-a.x,b.y-a.y))
            }
            ControlGesture::Drag=>None,
        }
    }
}
fn all_controls(ctx:&ToolRead<'_>)->Result<Vec<ControlHit>>{
    let mut controls=vec![];
    for &id in ctx.selection{
        let Some(o)=ctx.document.objects().iter().find(|o|o.id==id&&ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible&&!l.locked))else{continue;};
        let Some(provider)=ctx.contributions.objects.get(&o.type_id).and_then(|p|p.0.controls())else{continue;};
        controls.extend(provider.controls(ctx,o)?.into_iter().map(|control|ControlHit{object:o.clone(),control}));
    }
    Ok(controls)
}
pub(crate) fn control_at(ctx:&ToolRead<'_>,at:Point)->Result<Option<ControlHit>>{
    let distance=|h:&ControlHit|{let p=h.object.transform.apply(h.control.position);(p.x-at.x).hypot(p.y-at.y)*ctx.view.scale};
    Ok(all_controls(ctx)?.into_iter().filter(|h|distance(h)<=11.).min_by(|a,b|distance(a).total_cmp(&distance(b))))
}
pub(crate) fn apply_control(ctx:&mut ToolContext<'_>,hit:&ControlHit,delta:Point)->Result<()>{
    let c=ctx.contributions;
    let provider=c.objects.get(&hit.object.type_id).and_then(|p|p.0.controls()).ok_or("missing control provider")?;
    provider.edit(ctx,&hit.object,&hit.control.key,delta)
}
pub(crate) fn draw_controls(ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
    for &id in ctx.selection{
        if let Some(o)=ctx.document.objects().iter().find(|o|o.id==id&&ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible&&!l.locked)){
            if let Some(provider)=ctx.contributions.objects.get(&o.type_id).and_then(|p|p.0.controls()){provider.overlay(ctx,o,out)?;}
        }
    }
    let radius=10./ctx.view.scale;
    for h in all_controls(ctx)?{
        let p=h.object.transform.apply(h.control.position);
        let rect=vec![PathCommand::Move(Point::new(p.x-radius,p.y-radius)),PathCommand::Line(Point::new(p.x+radius,p.y-radius)),PathCommand::Line(Point::new(p.x+radius,p.y+radius)),PathCommand::Line(Point::new(p.x-radius,p.y+radius)),PathCommand::Close];
        out.push(Primitive::Path{commands:rect,fill:Some(if h.control.selected{Color(185,215,245)}else{Color(250,250,250)}),stroke:Some(Stroke{color:Color(70,140,230),width:1./ctx.view.scale,opacity:1.})});
        let t=Transform([radius*0.65,0.,0.,radius*0.65,p.x,p.y]);
        out.push(Primitive::Path{commands:h.control.icon.iter().map(|p|p.transformed(t)).collect(),fill:None,stroke:Some(Stroke{color:Color(35,90,145),width:1.5/ctx.view.scale,opacity:1.})});
    }
    Ok(())
}
