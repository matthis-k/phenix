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
    /// Freeform containers preserve coordinates and allow bleed at their boundaries.
    fn freeform_content(&self)->bool {false}
    fn accepts_contact(&self,_schema:u32,_payload:&Value,_at:Point)->Result<bool>{Ok(true)}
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
    let mut parents:std::collections::HashMap<u64,Option<BTreeSet<String>>>=Default::default();
    for o in d.objects(){
        if let Some(a)=&o.attachment{
            let keys=match parents.entry(a.parent){
                std::collections::hash_map::Entry::Occupied(e)=>e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e)=>{
                    let parent=d.object(a.parent).ok_or("missing parent")?;
                    // Unknown providers preserve ownership and payloads.
                    let keys=if c.objects.contains_key(&parent.type_id){
                        Some(slots(c,parent)?.into_iter().map(|s|s.key).collect())
                    }else{None};
                    e.insert(keys)
                }
            };
            if keys.as_ref().is_some_and(|keys|!keys.contains(&a.slot)){return Err("unknown layout slot".into());}
        }
    }
    Ok(())
}
fn contains([x,y,w,h]:[f64;4],p:Point)->bool{p.x>=x&&p.x<x+w&&p.y>=y&&p.y<y+h}
fn is_container(c:&Contributions,o:&Object)->bool{
    o.attachment.is_none()&&c.objects.get(&o.type_id).is_some_and(|p|p.0.container().is_some())
}

fn contact_slot<'a>(c:&Contributions,at:Point,parents:impl Iterator<Item=&'a Object>)->Result<Option<Attachment>>{
    for p in parents{
        if let Some(inv)=p.transform.inverse(){
            let local=inv.apply(at);
            let layout=c.objects[&p.type_id].0.container().expect("filtered container");
            if !layout.accepts_contact(p.schema,&p.payload,local)?{continue;}
            if let Some(s)=slots(c,p)?.into_iter().find(|s|contains(s.rect,local)){return Ok(Some(Attachment{parent:p.id,slot:s.key}));}
        }
    }
    Ok(None)
}
pub(crate) fn slot_at(c:&Contributions,d:&Document,at:Point,layer:u64)->Result<Option<Attachment>>{
    contact_slot(c,at,d.objects().iter().rev().filter(|o|o.layer==layer&&is_container(c,o)))
}

/// Only authored, top-level container positions are indexed. Keep exact
/// contact/slot checks and reverse paint order; do not assume a provider's
/// rendered bounds enclose all its slots.
#[derive(Default)]
pub(crate) struct ContainerPositions{
    positions:std::sync::OnceLock<BTreeSet<(u64,usize)>>,
}
impl ContainerPositions{
    pub(crate) fn slot_at(&self,c:&Contributions,d:&Document,at:Point,layer:u64)->Result<Option<Attachment>>{
        let positions=self.positions.get_or_init(||d.objects().iter().enumerate()
            .filter(|(_,o)|is_container(c,o)).map(|(i,o)|(o.layer,i)).collect());
        contact_slot(c,at,positions.range((layer,0)..=(layer,usize::MAX)).rev()
            .map(|&(_,i)|&d.objects()[i]))
    }
    pub(crate) fn update(&mut self,c:&Contributions,changes:&DocumentChanges){
        if !changes.positions_preserved||changes.layers_changed{
            self.positions.take();
            return;
        }
        let Some(positions)=self.positions.get_mut() else{return};
        for change in changes.objects.values(){
            if let (Some(o),Some(i))=(&change.before,change.before_pos){
                positions.remove(&(o.layer,i));
            }
        }
        for change in changes.objects.values(){
            if let (Some(o),Some(i))=(&change.after,change.after_pos){
                if is_container(c,o){positions.insert((o.layer,i));}
            }
        }
    }
}
static EMPTY_CONTROL_STATE:BTreeMap<u64,Value>=BTreeMap::new();
fn read<'a>(c:&'a Contributions,d:&'a Document,selection:&'a BTreeSet<u64>,settings:&'a Value)->ToolRead<'a>{
    ToolRead{fallback_paper:Color(255,255,255),paper_grid:Default::default(),profile:InteractionProfile::Normal,authoring_context:crate::AuthoringContext::default(),quick_draw:false,spatial:None,input_precision:1.,screen_extent:[1280.,800.],document:d,contributions:c,view:Viewport::default(),selection,active_layer:0,settings,focus:None,control_state:&EMPTY_CONTROL_STATE,selection_pivot:None,clipboard:None,clipboard_owner:None}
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

impl ToolContext<'_> {
    /// Change a freeform container's boundary/placement while keeping its
    /// existing children exactly where they are. Store their coordinates in
    /// the new frame so later ordinary moves still carry the children.
    pub fn reframe_freeform_container(
        &mut self,
        id: u64,
        payload: Value,
        transform: Transform,
    ) -> Result<()> {
        let index = self.document.editable_position(id)?;
        let mut frame = self.document.objects()[index].clone();
        let provider = self.contributions.objects.get(&frame.type_id)
            .ok_or("missing container provider")?;
        if frame.attachment.is_some()
            || !provider.0.container().is_some_and(|layout| layout.freeform_content())
        {
            return Err("reframing requires a top-level freeform container".into());
        }
        if !transform.0.iter().all(|v| v.is_finite()) || transform.inverse().is_none() {
            return Err("invalid container transform".into());
        }
        provider.0.validate(frame.schema, &payload)?;
        frame.payload = Arc::new(payload);
        frame.transform = transform;
        let new_slots = slots(self.contributions, &frame)?;
        let mut updates = Vec::new();
        for (i, child) in self.document.objects().iter().enumerate() {
            let Some(attachment) = child.attachment.as_ref().filter(|a| a.parent == id) else {
                continue;
            };
            let slot = new_slots.iter().find(|s| s.key == attachment.slot)
                .ok_or("reframing cannot remove an occupied slot")?;
            let world_to_base = slot_origin(slot).then(transform).inverse()
                .ok_or("invalid container slot transform")?;
            let base = child.transform.then(world_to_base);
            if !base.0.iter().all(|v| v.is_finite()) {
                return Err("invalid reframed child transform".into());
            }
            updates.push((i, base));
        }
        let objects = self.document.objects.make_mut();
        objects[index] = frame;
        for (i, base) in updates {
            objects[i].layout_base = Some(base);
        }
        Ok(())
    }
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
            let scope_owners:BTreeSet<_>=next.layers().iter().filter_map(|l|l.frame).collect();
            for o in next.objects.make_mut().iter_mut().filter(|o|o.id>=old.next_id&&o.layer==layer){
                if scope_owners.contains(&o.id)||o.has_geometry_dependencies()||c.objects.get(&o.type_id).is_some_and(|p|p.0.container().is_some()){continue;}
                o.attachment=Some(a.clone());
            }
        }
    }
    let parent_ids:BTreeSet<_>=next.objects().iter().filter_map(|o|o.attachment.as_ref().map(|a|a.parent)).collect();
    if parent_ids.is_empty(){return Ok(());}
    let before:BTreeMap<_,_>=old.objects().iter().map(|o|(o.id,o)).collect();
    let after:BTreeMap<_,_>=next.objects().iter().map(|o|(o.id,o)).collect();
    let mut dirty=BTreeSet::new();
    for o in next.objects(){
        if before.get(&o.id).is_none_or(|p|*p!=o){
            if parent_ids.contains(&o.id){dirty.insert(o.id);}
            if let Some(a)=&o.attachment{dirty.insert(a.parent);}
            if let Some(a)=before.get(&o.id).and_then(|p|p.attachment.as_ref()){dirty.insert(a.parent);}
        }
    }
    for o in old.objects(){
        if !after.contains_key(&o.id){if let Some(a)=&o.attachment{dirty.insert(a.parent);}}
    }
    // Do not decode slots or calculate bounds for unrelated tables when
    // drawing elsewhere. Only affected parents enter layout reconciliation.
    for id in parent_ids.into_iter().filter(|id|dirty.contains(id)){
        let parent=next.object(id).ok_or("missing parent")?.clone();
        if !c.objects.contains_key(&parent.type_id){continue;}
        let current_slots=slots(c,&parent)?;
        let previous=old.object(id);
        let previous_slots=match previous{Some(o)=>slots(c,o)?,None=>vec![]};
        let keys:BTreeSet<_>=next.objects().iter().filter_map(|o|o.attachment.as_ref().filter(|a|a.parent==id).map(|a|a.slot.clone())).collect();
        for key in keys{
            let slot=current_slots.iter().find(|s|s.key==key).ok_or("slot removal must remove its contents")?;
            let prior=previous_slots.iter().find(|s|s.key==key);
            let group:Vec<_>=next.objects().iter().filter(|o|o.attachment.as_ref().is_some_and(|a|a.parent==id&&a.slot==key)).map(|o|o.id).collect();
            let layout_changed=previous.is_none_or(|p|p.transform!=parent.transform)||prior!=Some(slot);
            let changed=layout_changed||group.iter().any(|id|old.object(*id)!=next.object(*id))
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
            let freeform=c.objects[&parent.type_id].0.container().is_some_and(|l|l.freeform_content());
            let to_world=slot_origin(slot).then(parent.transform);
            for o in next.objects.make_mut().iter_mut().filter(|o|group.contains(&o.id)){
                let before=old.object(o.id);
                // Reframing explicitly stores the new base and keeps the
                // original materialized transform, including exact bits.
                if freeform && before.is_some_and(|b|
                    b.transform==o.transform && b.attachment==o.attachment && b.layout_base!=o.layout_base)
                {
                    continue;
                }
                // A copied container carries intrinsic child coordinates.
                if !(previous.is_none()&&before.is_none()&&o.layout_base.is_some()){
                    let unchanged=before.filter(|b|b.transform==o.transform).and_then(|b|b.layout_base);
                    o.layout_base=Some(unchanged.unwrap_or_else(||o.transform.then(display_to_base)));
                }
                if freeform {
                    o.transform=o.layout_base.ok_or("missing intrinsic transform")?.then(to_world);
                }
            }
            if freeform {continue;}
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
            for o in next.objects.make_mut().iter_mut().filter(|o|group.contains(&o.id)){
                o.transform=o.layout_base.ok_or("missing intrinsic transform")?.then(adjustment);
            }
        }
    }
    Ok(())
}

/// Open object behavior, closed visual input vocabulary. The control's
/// command key is opaque to core and never interpreted by the host.
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum ControlGesture{Tap,Drag,DragAlong{axis:Point},Position}
/// A point is always visible. A segment exposes a handle only near the
/// pointer; the full segment remains an eligible contact target.
#[derive(Clone,Copy,Debug)]
pub enum ControlTarget{Point,Segment{end:Point}}
/// The visual form does not change hit testing or the command.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum ControlShape { #[default] Square, Round }
#[derive(Clone,Debug)]
pub struct CanvasControl{
    pub key:String,
    pub position:Point,
    pub target:ControlTarget,
    pub radius:f64, // screen-space dp
    pub icon:Vec<PathCommand>, // normalized [-1,1] coordinates
    pub gesture:ControlGesture,
    pub shape:ControlShape,
    pub selected:bool,
}
impl CanvasControl{
    pub fn handle(key:impl Into<String>,position:Point)->Self{
        Self{key:key.into(),position,target:ControlTarget::Point,radius:6.,icon:vec![],gesture:ControlGesture::Drag,shape:ControlShape::Square,selected:false}
    }
    /// Tangent handles are round, unlike endpoints or corners.
    pub fn tangent_handle(key:impl Into<String>,position:Point)->Self{
        Self{shape:ControlShape::Round,..Self::handle(key,position)}
    }
    /// A semantic handle constrained to a local axis. Plugins declare the
    /// axis; the shared interaction resolver handles pointer projection and snapping.
    pub fn axis_handle(key:impl Into<String>,position:Point,axis:Point)->Self{
        let mut handle=Self::handle(key,position);
        handle.gesture=ControlGesture::DragAlong{axis};
        handle
    }
    /// Resolve input in object-local coordinates, except screen-relative position controls.
    pub fn command(&self,transform:Transform,anchor:Point,a:Point,b:Point,view:Viewport)->Option<Point>{
        let moving=(a.x-b.x).hypot(a.y-b.y)*view.scale>3.;
        match self.gesture{
            ControlGesture::Tap=>if moving{None}else{Some(Point::new(0.,0.))},
            ControlGesture::Drag|ControlGesture::DragAlong{..}=>{
                if !moving{return None;}
                let inv=transform.inverse()?;let a=inv.apply(a);let b=inv.apply(b);
                let d=Point::new(b.x-a.x,b.y-a.y);
                match self.gesture{
                    ControlGesture::DragAlong{axis}=>{
                        let len=axis.x.hypot(axis.y);if !len.is_finite()||len==0.{return None;}
                        let n=Point::new(axis.x/len,axis.y/len);let u=d.x*n.x+d.y*n.y;
                        Some(Point::new(n.x*u,n.y*u))
                    }
                    _=>Some(d)
                }
            }
            ControlGesture::Position=>{
                let r=self.radius/view.scale;if !r.is_finite()||r<=0.{return None;}
                Some(Point::new(((b.x-anchor.x)/r).clamp(-1.,1.),((b.y-anchor.y)/r).clamp(-1.,1.)))
            }
        }
    }
    /// Resolve a point or segment to the nearest world-space contact.
    pub fn contact(&self,t:Transform,at:Point,view:Viewport)->Option<(f64,Point)>{self.contact_with_precision(t,at,view,1.)}
    pub fn contact_with_precision(&self,t:Transform,at:Point,view:Viewport,factor:f64)->Option<(f64,Point)>{
        if !self.radius.is_finite()||self.radius<=0.{return None;}
        let a=t.apply(self.position);
        let segment=matches!(self.target,ControlTarget::Segment{..});
        let anchor=match self.target{ControlTarget::Point=>a,ControlTarget::Segment{end}=>nearest_on_segment(at,a,t.apply(end))};
        let dx=(anchor.x-at.x).abs()*view.scale;let dy=(anchor.y-at.y).abs()*view.scale;
        let distance=if segment{dx.hypot(dy)}else{dx.max(dy)};
        let tolerance=if segment{7.*factor}else{self.radius+factor};
        (distance<=tolerance).then_some((distance/tolerance+if segment{2.}else{0.},anchor))
    }
}
pub fn draft_control_at<'a>(controls:&'a [CanvasControl],at:Point,view:Viewport)->Option<(&'a CanvasControl,Point)>{draft_control_at_with_precision(controls,at,view,1.)}
pub fn draft_control_at_with_precision<'a>(controls:&'a [CanvasControl],at:Point,view:Viewport,factor:f64)->Option<(&'a CanvasControl,Point)>{
    controls.iter().filter_map(|c|c.contact_with_precision(Transform::default(),at,view,factor).map(|(s,a)|(s,c,a)))
        .min_by(|a,b|a.0.total_cmp(&b.0)).map(|(_,c,a)|(c,a))
}
pub fn draw_draft_controls(controls:&[CanvasControl],view:Viewport,out:&mut Vec<Primitive>){
    for c in controls{
        let anchor=if let ControlTarget::Segment{end}=c.target{
            let len=(end.x-c.position.x).hypot(end.y-c.position.y);let count=(len*view.scale/6.).ceil().clamp(1.,1024.) as usize;
            let at=|i:usize|{let t=i as f64/count as f64;Point::new(c.position.x+(end.x-c.position.x)*t,c.position.y+(end.y-c.position.y)*t)};
            let mut commands=vec![];for i in (0..count).step_by(2){commands.push(PathCommand::Move(at(i)));commands.push(PathCommand::Line(at((i+1).min(count))));}
            out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:1./view.scale,opacity:0.8})});
            Point::new(c.position.x/2.+end.x/2.,c.position.y/2.+end.y/2.)
        }else{c.position};
        draw_control_at(c,anchor,view,out);
    }
}
pub trait ObjectControls:Send+Sync{
    fn controls(&self,ctx:&ToolRead<'_>,object:&Object)->Result<Vec<CanvasControl>>;
    /// Tap returns zero, Drag returns object-local displacement, Position
    /// returns normalized endpoint coordinates relative to the control.
    fn edit(&self,ctx:&mut ToolContext<'_>,object:&Object,key:&str,delta:Point)->Result<()>;
    fn overlay(&self,_ctx:&ToolRead<'_>,_object:&Object,_out:&mut Vec<Primitive>)->Result<()>{Ok(())}
    fn show_details(&self,_ctx:&ToolRead<'_>,_object:&Object)->bool{false}
}
pub(crate) struct ControlHit{object:Object,control:CanvasControl,anchor:Point}
impl ControlHit{
    pub(crate) fn previews(&self)->bool{self.control.gesture!=ControlGesture::Tap}
    pub(crate) fn command(&self,a:Point,b:Point,view:Viewport)->Option<Point>{
        self.control.command(self.object.transform,self.anchor,a,b,view)
    }
}
fn all_controls(ctx:&ToolRead<'_>)->Result<Vec<ControlHit>>{
    let mut controls=vec![];
    for &id in ctx.selection{
        let Some(o)=ctx.document.editable_object(id)else{continue;};
        let Some(provider)=ctx.contributions.objects.get(&o.type_id).and_then(|p|p.0.controls())else{continue;};
        controls.extend(provider.controls(ctx,o)?.into_iter().filter(|c|c.radius.is_finite()&&c.radius>0.).map(|mut control|{control.radius*=ctx.input_precision;ControlHit{object:o.clone(),anchor:o.transform.apply(control.position),control}}));
    }
    Ok(controls)
}
fn nearest_on_segment(p:Point,a:Point,b:Point)->Point{
    let dx=b.x-a.x;let dy=b.y-a.y;let len=dx*dx+dy*dy;
    let t=if len>0.{((p.x-a.x)*dx+(p.y-a.y)*dy)/len}else{0.}.clamp(0.,1.);
    Point::new(a.x+t*dx,a.y+t*dy)
}
pub(crate) fn control_at(ctx:&ToolRead<'_>,at:Point)->Result<Option<ControlHit>>{
    let mut best:Option<(f64,ControlHit)>=None;
    for mut h in all_controls(ctx)?{
        let Some((score,anchor))=h.control.contact_with_precision(h.object.transform,at,ctx.view,ctx.input_precision)else{continue;};h.anchor=anchor;
        if best.as_ref().is_none_or(|(d,_)|score<*d){best=Some((score,h));}
    }
    Ok(best.map(|(_,h)|h))
}
pub(crate) fn apply_control(ctx:&mut ToolContext<'_>,hit:&ControlHit,delta:Point)->Result<()>{
    let c=ctx.contributions;
    let provider=c.objects.get(&hit.object.type_id).and_then(|p|p.0.controls()).ok_or("missing control provider")?;
    provider.edit(ctx,&hit.object,&hit.control.key,delta)
}
fn draw_control(h:&ControlHit,view:Viewport,out:&mut Vec<Primitive>){draw_control_at(&h.control,h.anchor,view,out)}
pub(crate) fn draw_control_at(control:&CanvasControl,p:Point,view:Viewport,out:&mut Vec<Primitive>){
    let radius=control.radius/view.scale;
    let rect=vec![PathCommand::Move(Point::new(p.x-radius,p.y-radius)),PathCommand::Line(Point::new(p.x+radius,p.y-radius)),PathCommand::Line(Point::new(p.x+radius,p.y+radius)),PathCommand::Line(Point::new(p.x-radius,p.y+radius)),PathCommand::Close];
    let commands=match control.shape{ControlShape::Square=>rect,ControlShape::Round=>crate::construction_ink::ring(p,radius)};
    out.push(Primitive::Path{commands,fill:Some(if control.selected{Color(185,215,245)}else{Color(250,250,250)}),stroke:Some(Stroke{color:Color(70,140,230),width:1./view.scale,opacity:1.})});
    if control.icon.is_empty(){return;}
    let t=Transform([radius*0.82,0.,0.,radius*0.82,p.x,p.y]);
    out.push(Primitive::Path{commands:control.icon.iter().map(|p|p.transformed(t)).collect(),fill:None,stroke:Some(Stroke{color:Color(35,90,145),width:1.5/view.scale,opacity:1.})});
}
pub(crate) fn draw_hover(ctx:&ToolRead<'_>,at:Point,out:&mut Vec<Primitive>)->Result<()>{
    if let Some(mut h)=control_at(ctx,at)?{
        if let ControlTarget::Segment{end}=h.control.target{
            out.push(Primitive::Path{commands:vec![PathCommand::Move(h.object.transform.apply(h.control.position)),PathCommand::Line(h.object.transform.apply(end))],fill:None,stroke:Some(Stroke{color:Color(70,140,230),width:2./ctx.view.scale,opacity:1.})});
            h.control.selected=true;draw_control(&h,ctx.view,out);
        }
    }
    Ok(())
}
pub(crate) fn draw_controls(ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
    for &id in ctx.selection{
        if let Some(o)=ctx.document.editable_object(id){
            if let Some(object)=ctx.contributions.objects.get(&o.type_id){if let Some(provider)=object.0.controls(){
                provider.overlay(ctx,o,out)?;
                if provider.show_details(ctx,o){present_details(object.0.as_ref(),PresentationSubject{schema:o.schema,payload:&o.payload,transform:o.transform},ctx,false,out)?;}
            }}
        }
    }
    for h in all_controls(ctx)?{
        if matches!(h.control.target,ControlTarget::Point){draw_control(&h,ctx.view,out);}
    }
    Ok(())
}

#[cfg(test)]
mod input_precision_tests{
    use super::*;
    #[test]
    fn coarse_contact_expands_screen_tolerance_at_every_zoom(){
        let mut c=CanvasControl::handle("test",Point::new(20.,20.));
        for scale in [0.5,1.,4.]{
            let view=Viewport{scale,..Default::default()};
            let at=Point::new(20.+9./scale,20.);
            assert!(c.contact(Transform::default(),at,view).is_none());
            c.radius=9.;
            assert!(c.contact_with_precision(Transform::default(),at,view,1.5).is_some());
            c.radius=6.;
        }
        c.target=ControlTarget::Segment{end:Point::new(100.,20.)};
        let at=Point::new(60.,29.);
        assert!(c.contact(Transform::default(),at,Viewport::default()).is_none());
        assert!(c.contact_with_precision(Transform::default(),at,Viewport::default(),1.5).is_some());
    }
}

#[cfg(test)]
mod container_position_tests{
    use super::*;
    use phenix_plugin::{Failure,PluginCatalog,PluginInstance,Registrar};

    const ID:&str="test.slot.container";
    struct Container;
    impl ContainerLayout for Container{
        fn slots(&self,_:u32,_:&Value)->Result<Vec<LayoutSlot>>{
            Ok(vec![LayoutSlot{key:"ink".into(),rect:[10.,10.,20.,20.],padding:0.,
                horizontal:Alignment::Free,vertical:Alignment::Free}])
        }
    }
    impl ObjectType for Container{
        fn id(&self)->&'static str{ID}
        fn validate(&self,_:u32,_:&Value)->Result<()>{Ok(())}
        fn render(&self,_:u32,_:&Value,_:&mut Vec<Primitive>)->Result<()>{Ok(())}
        fn container(&self)->Option<&dyn ContainerLayout>{Some(self)}
    }
    struct Provider;
    impl PluginInstance for Provider{
        fn contribute(&self,r:&mut Registrar)->std::result::Result<(),Failure>{
            r.add(ObjectContribution(Box::new(Container)))
        }
    }

    #[test]
    fn exact_slot_priority_survives_append_move_reorder_and_undo()->Result<()>{
        let mut catalog=PluginCatalog::new();
        let plugin=catalog.register("test.slot",|()|Ok(Provider))?;
        let mut set=catalog.instance();
        set.load(&plugin,())?;
        let c=Contributions::resolve(&set)?;
        let mut cache=ContainerPositions::default();
        let mut d=Document::default();
        let other=d.add_layer("other")?;
        let lower=d.insert(0,ID,1,Value::Null)?;
        let upper=d.insert(0,ID,1,Value::Null)?;
        let separate=d.insert(other,ID,1,Value::Null)?;
        let at=Point::new(15.,15.);
        let check=|cache:&ContainerPositions,d:&Document,layer,expected|->Result<()>{
            let result=cache.slot_at(&c,d,at,layer)?;
            assert_eq!(result,slot_at(&c,d,at,layer)?);
            assert_eq!(result.map(|a|a.parent),expected);
            Ok(())
        };
        let update=|cache:&mut ContainerPositions,a:&Document,b:&Document|{
            cache.update(&c,&DocumentChanges::between(a,b,0,1));
        };
        check(&cache,&d,0,Some(upper))?;
        check(&cache,&d,other,Some(separate))?;
        let mut next=d.clone();
        let new=next.insert(0,ID,1,Value::Null)?;
        update(&mut cache,&d,&next);
        check(&cache,&next,0,Some(new))?;
        let previous=next.clone();
        next.translate(new,Point::new(100.,0.))?;
        update(&mut cache,&previous,&next);
        check(&cache,&next,0,Some(upper))?;
        let before_reorder=next.clone();
        next.objects.make_mut().swap(0,1);
        update(&mut cache,&before_reorder,&next);
        check(&cache,&next,0,Some(lower))?;
        update(&mut cache,&next,&d);
        check(&cache,&d,0,Some(upper))?;
        Ok(())
    }
}
