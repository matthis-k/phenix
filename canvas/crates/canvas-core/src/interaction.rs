//! Screen-space input, document-space geometry and transactional editor state.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewport { pub offset: Point, pub scale: f64 }
impl Default for Viewport {
    fn default() -> Self { Self { offset: Point::new(0.,0.), scale: 1. } }
}
impl Viewport {
    pub fn to_document(self, p: Point) -> Point {
        Point::new((p.x-self.offset.x)/self.scale, (p.y-self.offset.y)/self.scale)
    }
    pub fn validate(self) -> Result<()> {
        if self.offset.x.is_finite() && self.offset.y.is_finite() && (0.01..=100.).contains(&self.scale) { Ok(()) } else { Err("invalid viewport".into()) }
    }
}
/// Device-independent inclination in radians from the surface normal.
/// Azimuth is clockwise from the negative Y axis, in canvas coordinates.
/// Unknown azimuth is not equivalent to a pen pointing up.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub struct PenTilt{
    pub inclination:f64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub azimuth:Option<f64>,
}
impl PenTilt{
    pub fn validate(self)->Result<()>{
        if !(0. ..=std::f64::consts::FRAC_PI_2).contains(&self.inclination)
            ||self.azimuth.is_some_and(|v|!v.is_finite()||v.abs()>std::f64::consts::PI+1e-6){
            return Err("invalid pen tilt".into());
        }
        Ok(())
    }
    /// Interpolate angles by the shortest arc, including the -pi/pi seam.
    pub fn interpolate(self,other:Self,t:f64)->Self{
        let azimuth=match (self.azimuth,other.azimuth){
            (Some(a),Some(b))=>{
                let pi=std::f64::consts::PI;let tau=std::f64::consts::TAU;
                let delta=(b-a+pi).rem_euclid(tau)-pi;
                Some((a+t*delta+pi).rem_euclid(tau)-pi)
            }
            _=>None,
        };
        Self{inclination:self.inclination+(other.inclination-self.inclination)*t,azimuth}
    }
}
/// Neutral pointer sample. Position is in the caller's coordinate frame;
/// viewport conversion maps it to document space. Pressure is normalized
/// [0,1]; devices without pressure use a platform-selected fallback.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointerSample {
    pub position: Point,
    pub pressure: f64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub tilt:Option<PenTilt>,
    /// Elapsed gesture time in milliseconds, when the host provides it.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub time_ms:Option<f64>,
    /// Unprojected document-space speed, in units per second.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub input_speed:Option<f64>,
}
impl PointerSample{
    pub fn new(position:Point,pressure:f64)->Self{Self{position,pressure,tilt:None,time_ms:None,input_speed:None}}
    pub fn validate(self)->Result<()>{
        if !self.position.x.is_finite()||!self.position.y.is_finite()||!(0. ..=1.).contains(&self.pressure){return Err("invalid pointer sample".into());}
        if let Some(tilt)=self.tilt{tilt.validate()?;}
        if [self.time_ms,self.input_speed].into_iter().flatten().any(|v|!v.is_finite()||v<0.){return Err("invalid pointer dynamics".into());}
        Ok(())
    }
    pub fn interpolate(self,other:Self,t:f64)->Self{
        if t<=0.{return self;}if t>=1.{return other;}
        Self{
            position:Point::new(self.position.x+(other.position.x-self.position.x)*t,self.position.y+(other.position.y-self.position.y)*t),
            pressure:self.pressure+(other.pressure-self.pressure)*t,
            tilt:match(self.tilt,other.tilt){(Some(a),Some(b))=>Some(a.interpolate(b,t)),_=>None},
            time_ms:match(self.time_ms,other.time_ms){(Some(a),Some(b))=>Some(a+(b-a)*t),_=>None},
            input_speed:match(self.input_speed,other.input_speed){(Some(a),Some(b))=>Some(a+(b-a)*t),_=>None},
        }
    }
}
pub struct GesturePreview { pub view: Viewport, pub paths: Vec<Primitive>, pub hidden_objects: BTreeSet<u64>, pub object_transforms:BTreeMap<u64,Transform>, pub replace_overlay:bool, pub groups:Vec<(Transform,Vec<Primitive>)>, pub state:Option<PreviewState> }
impl GesturePreview {
    pub fn new(view: Viewport) -> Self { Self { view, paths: vec![], hidden_objects:BTreeSet::new(),object_transforms:BTreeMap::new(),replace_overlay:false,groups:vec![],state:None } }
}

/// Every tool has one contribution and may optionally support pointer gestures.
/// The context provides mechanisms; tools decide how to change the document or view.
#[derive(Clone,Copy,Serialize)]
pub struct ToolGroup{pub id:&'static str,pub label:&'static str}
pub trait Tool: Send + Sync {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    /// Optional 24×24 outline icon, using absolute M/L/Q/C/Z path commands.
    /// Presentation data supplied by the contribution, not an ID-to-icon table.
    fn icon(&self)->Option<&'static str>{None}
    /// Optional presentation-only grouping; IDs are open, namespaced values.
    fn group(&self)->Option<ToolGroup>{None}
    fn apply(&self, ctx: &mut ToolContext<'_>, input: Value) -> Result<()>;
    fn gesture(&self) -> Option<&dyn GestureTool> { None }
    /// Editing tools opt into object-contributed controls; drawing tools do
    /// not accidentally resize a selected object's boundary while inking.
    fn object_controls(&self)->bool{false}
    /// A tool may accept finger gestures in a specific region even when
    /// finger drawing is disabled. Everything else remains navigation.
    fn touch_target(&self,_ctx:&ToolRead<'_>,_at:Point)->Result<bool>{Ok(false)}
    fn selection_editor(&self)->bool{false}
    fn edit_selection_after_action(&self)->bool{false}
    fn row_panel(&self,_:&ToolRead<'_>)->Result<Option<RowPanel>>{Ok(None)}
    fn context_menu(&self,_:&ToolRead<'_>,_at:Point)->Result<Option<ToolMenu>>{Ok(None)}
    /// Opt in to context lookup outside this tool's active gesture.
    fn global_context_menu(&self)->bool{false}
    fn file_input(&self) -> Option<&'static [&'static str]> { None }
    fn menu(&self,_ctx:&ToolRead<'_>)->Result<Option<ToolMenu>> {Ok(None)}
    fn parameter_panel(&self,_:&ToolRead<'_>)->Result<Option<ParameterPanel>>{Ok(None)}
    fn has_menu(&self)->bool {false}
    fn overlay(&self, _ctx: &ToolRead<'_>, _out: &mut Vec<Primitive>) -> Result<()> { Ok(()) }
    fn interaction_status(&self,_ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{Ok(None)}
}
/// Optional transient guidance; actions are opaque tool commands.
#[derive(Serialize)]
pub struct InteractionStatus{pub hint:String,pub pending:bool,pub cancel:Option<Value>,pub back:Option<Value>,pub confirm:Option<Value>}
/// The host supplies history only within a single uninterrupted gesture.
/// Disposable plugin-owned derived data, scoped to a gesture by the host.
pub type PreviewState=std::sync::Arc<dyn std::any::Any+Send+Sync>;
#[derive(Clone,Default)]
pub struct PreviewHistory{pub sample_count:usize,pub hidden_objects:BTreeSet<u64>,pub state:Option<PreviewState>}
impl std::fmt::Debug for PreviewHistory{
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{
        f.debug_struct("PreviewHistory").field("sample_count",&self.sample_count).field("hidden_objects",&self.hidden_objects).field("has_state",&self.state.is_some()).finish()
    }
}
impl PreviewHistory{
    pub fn from_preview(sample_count:usize,preview:&GesturePreview)->Self{
        Self{sample_count,hidden_objects:preview.hidden_objects.clone(),state:preview.state.clone()}
    }
    pub fn state<T:std::any::Any+Send+Sync>(&self)->Option<&T>{
        self.state.as_deref()?.downcast_ref::<T>()
    }
}
pub trait GestureTool: Send + Sync {
    fn preview_samples(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],_previous:Option<&PreviewHistory>)->Result<GesturePreview>{
        match self.input(samples,ctx)?{Some(input)=>self.preview(ctx,&input),None=>Ok(GesturePreview::new(ctx.view))}
    }
    /// None is a completed no-op gesture. Every JSON value, including null,
    /// remains available as an ordinary plugin-owned command or payload.
    fn input(&self, samples: &[PointerSample], ctx: &ToolRead<'_>) -> Result<Option<Value>>;
    fn commit_input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>,_previous:Option<&PreviewHistory>)->Result<Option<Value>>{
        self.input(samples,ctx)
    }
    fn preview(&self, ctx: &ToolRead<'_>, _input: &Value) -> Result<GesturePreview> { Ok(GesturePreview::new(ctx.view)) }
}
/// Declarative command choices. The host renders the menu; the plugin owns
/// labels, input values and resulting behavior.
#[derive(Serialize)]
pub struct ToolMenu {pub title:String,pub choices:Vec<MenuChoice>}
#[derive(Serialize)]
pub struct RoutedMenu{pub sections:Vec<ContextSection>}
#[derive(Serialize)]
pub struct ContextSection{pub tool:String,pub menu:ToolMenu}
#[derive(Serialize)]
pub struct MenuChoice {pub label:String,pub input:Value}
/// Generic row-based action panel; no semantic layer IDs or operations in host.
#[derive(Serialize)]
pub struct RowPanel{pub title:String,pub actions:Vec<RowAction>,pub rows:Vec<ActionRow>,pub reorder:Option<RowReorder>}
/// Opaque command template with source/target row keys. A host never needs
/// to know what a row represents or how its ordering is stored.
#[derive(Serialize)]
pub struct RowReorder{pub input:Value,pub source_key:String,pub target_key:String}
#[derive(Serialize)]
pub struct ActionRow{pub key:Value,pub label:String,pub selected:bool,pub primary:Option<Value>,pub actions:Vec<RowAction>}
#[derive(Serialize)]
pub struct RowAction{
    pub label:String,pub icon:String,pub input:Value,pub enabled:bool,
    pub selected:bool,pub text:Option<TextPrompt>,pub confirm:Option<String>,
}
#[derive(Serialize)]
pub struct TextPrompt{pub key:String,pub initial:String}

pub struct ToolContext<'a> {
    pub document: &'a mut Document,
    pub layer: u64,
    pub view: &'a mut Viewport,
    pub selection: &'a mut BTreeSet<u64>,
    pub active_layer:&'a mut u64,
    pub settings:&'a mut Value,
    pub focus:&'a mut Option<Attachment>,
    pub control_state:&'a mut BTreeMap<u64,Value>,
    pub clipboard:&'a mut Option<ClipboardFragment>,
    pub(crate) contributions: &'a Contributions,
}
impl ToolContext<'_> {
    pub fn read(&self) -> ToolRead<'_> {
        ToolRead { document: self.document, view: *self.view, selection: self.selection, contributions: self.contributions, active_layer:*self.active_layer,settings:self.settings,focus:self.focus.as_ref(),control_state:self.control_state,clipboard:self.clipboard.as_ref(),spatial:None,semantic_spatial:None }
    }
}
pub struct ToolRead<'a> {
    pub document: &'a Document,
    pub view: Viewport,
    pub selection: &'a BTreeSet<u64>,
    pub active_layer:u64,
    pub settings:&'a Value,
    pub focus:Option<&'a Attachment>,
    pub control_state:&'a BTreeMap<u64,Value>,
    pub clipboard:Option<&'a ClipboardFragment>,
    pub(crate) contributions: &'a Contributions,
    pub(crate) spatial:Option<&'a SpatialCache>,
    pub(crate) semantic_spatial:Option<&'a SpatialCache>,
}
// Broad phase for immutable editor snapshots. It contains only derived
// bounds and indices, never payloads or plugin-owned state.
type Bounds=[f64;4];
fn intersects(a:Bounds,b:Bounds)->bool{
    !(a[0]>b[2]||a[2]<b[0]||a[1]>b[3]||a[3]<b[1])
}
fn union_bounds(a:Bounds,b:Bounds)->Bounds{
    [a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]
}
#[derive(Clone,Copy)]
struct SpatialEntry{id:u64,bounds:Bounds}
struct SpatialNode{bounds:Bounds,children:SpatialChildren}
enum SpatialChildren{Leaf(Vec<SpatialEntry>),Branch(Box<SpatialNode>,Box<SpatialNode>)}
impl SpatialNode{
    fn build(entries:&mut [SpatialEntry])->Self{
        let bounds=entries.iter().skip(1).fold(entries[0].bounds,|a,e|union_bounds(a,e.bounds));
        let children=if entries.len()<=8{SpatialChildren::Leaf(entries.to_vec())}else{
            let axis=if bounds[3]-bounds[1]>bounds[2]-bounds[0]{1}else{0};
            let center=|e:&SpatialEntry|e.bounds[axis]*0.5+e.bounds[axis+2]*0.5;
            let mid=entries.len()/2;
            entries.select_nth_unstable_by(mid,|a,b|center(a).total_cmp(&center(b)));
            let (left,right)=entries.split_at_mut(mid);
            SpatialChildren::Branch(Box::new(Self::build(left)),Box::new(Self::build(right)))
        };
        Self{bounds,children}
    }
    fn query(&self,bounds:Bounds,out:&mut Vec<u64>){
        if !intersects(self.bounds,bounds){return;}
        match &self.children{
            SpatialChildren::Leaf(entries)=>out.extend(entries.iter().filter(|e|intersects(e.bounds,bounds)).map(|e|e.id)),
            SpatialChildren::Branch(a,b)=>{a.query(bounds,out);b.query(bounds,out);}
        }
    }
}
// Store stable IDs in the tree. Current paint order and vector positions
// are independent of its partitioning, so removals and reordering are cheap.
type Locations=std::collections::HashMap<u64,(usize,usize)>;
#[derive(Clone,Copy,Default)]
pub(crate) enum SpatialDomain{#[default] Hit,Semantic}
struct SpatialIndex{
    domain:SpatialDomain,
    root:Option<SpatialNode>,
    unbounded:Vec<u64>,
    locations:Locations,
    dirty:BTreeSet<u64>,
    delta:std::sync::OnceLock<Option<(Vec<SpatialEntry>,Vec<u64>)>>,
}
impl SpatialIndex{
    fn locations(d:&Document,domain:SpatialDomain)->Locations{
        let ranks:BTreeMap<_,_>=d.layers().iter().enumerate().filter(|(_,l)|l.visible&&(!l.locked||matches!(domain,SpatialDomain::Semantic))).map(|(i,l)|(l.id,i)).collect();
        d.objects().iter().enumerate().filter_map(|(i,o)|ranks.get(&o.layer).map(|&layer|(o.id,(layer,i)))).collect()
    }
    fn collect(domain:SpatialDomain,o:&Object,c:&Contributions,entries:&mut Vec<SpatialEntry>,unbounded:&mut Vec<u64>)->Result<()>{
        let bounds=match domain{
            SpatialDomain::Hit=>c.hit_bounds(o)?,
            SpatialDomain::Semantic=>{
                let Some(g)=c.objects.get(&o.type_id).and_then(|p|p.0.geometry())else{return Ok(());};
                let Some(b)=g.snap_bounds(o.schema,&o.payload)?else{unbounded.push(o.id);return Ok(());};
                if !b.iter().all(|v|v.is_finite())||b[0]>b[2]||b[1]>b[3]{unbounded.push(o.id);return Ok(());}
                let [x,y,r,b]=b;
                let corners=[Point::new(x,y),Point::new(r,y),Point::new(x,b),Point::new(r,b)].map(|p|o.transform.apply(p));
                if corners.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){unbounded.push(o.id);return Ok(());}
                let first=corners[0];
                Some(corners.iter().skip(1).fold([first.x,first.y,first.x,first.y],|a,p|union_bounds(a,[p.x,p.y,p.x,p.y])))
            }
        };
        let Some(bounds)=bounds else{return Ok(());};
        if !bounds.iter().all(|v|v.is_finite())||bounds[0]>bounds[2]||bounds[1]>bounds[3]{
            return Err("unindexable bounds".into());
        }
        entries.push(SpatialEntry{id:o.id,bounds});
        Ok(())
    }
    #[cfg(test)]
    fn build(d:&Document,c:&Contributions)->Result<Self>{Self::build_domain(d,c,SpatialDomain::Hit)}
    fn build_domain(d:&Document,c:&Contributions,domain:SpatialDomain)->Result<Self>{
        let locations=Self::locations(d,domain);
        let mut entries=Vec::new();
        let mut unbounded=Vec::new();
        for o in d.objects(){
            if locations.contains_key(&o.id){Self::collect(domain,o,c,&mut entries,&mut unbounded)?;}
        }
        Ok(Self{domain,root:if entries.is_empty(){None}else{Some(SpatialNode::build(&mut entries))},unbounded,locations,dirty:BTreeSet::new(),delta:Default::default()})
    }
    /// Advance the base tree to a new committed snapshot without invoking
    /// plugin rendering. Changed bounds are resolved lazily on the next query.
    /// Return false when accumulated edits warrant a fresh balanced tree.
    fn advance(&mut self,old:&Document,next:&Document)->bool{
        let locations=Self::locations(next,self.domain);
        let budget=(locations.len()/8).max(32).min(512);
        let mut changed=false;
        for (&id,&(_,i)) in &locations{
            if !self.locations.get(&id).is_some_and(|&(_,j)|old.objects()[j].same_render(&next.objects()[i])){
                changed=true;
                self.dirty.insert(id);
                if self.dirty.len()>budget{return false;}
            }
        }
        for id in self.locations.keys(){
            if !locations.contains_key(id){
                changed=true;
                self.dirty.insert(*id);
                if self.dirty.len()>budget{return false;}
            }
        }
        self.locations=locations;
        if changed{self.delta=Default::default();}
        true
    }
    fn candidates(&self,d:&Document,c:&Contributions,bounds:Bounds)->Option<Vec<usize>>{
        let delta=self.delta.get_or_init(||{
            let mut entries=Vec::new();
            let mut unbounded=Vec::new();
            for id in &self.dirty{
                if let Some(&(_,i))=self.locations.get(id){
                    Self::collect(self.domain,&d.objects()[i],c,&mut entries,&mut unbounded).ok()?;
                }
            }
            Some((entries,unbounded))
        }).as_ref()?;
        let mut found=Vec::new();
        if let Some(root)=&self.root{root.query(bounds,&mut found);}
        found.extend(self.unbounded.iter().copied());
        found.retain(|id|!self.dirty.contains(id));
        found.extend(delta.0.iter().filter(|e|intersects(e.bounds,bounds)).map(|e|e.id));
        found.extend(delta.1.iter().copied());
        // Resolve current placement and restore exact front-to-back order.
        let mut ranked:Vec<_>=found.into_iter().filter_map(|id|self.locations.get(&id).copied()).collect();
        ranked.sort_unstable_by(|a,b|b.cmp(a));
        Some(ranked.into_iter().map(|(_,i)|i).collect())
    }
}
#[derive(Default)]
pub(crate) struct SpatialCache{
    domain:SpatialDomain,
    scanned:std::sync::atomic::AtomicUsize,
    index:std::sync::OnceLock<Option<SpatialIndex>>,
}
impl SpatialCache{
    pub(crate) fn semantic()->Self{Self{domain:SpatialDomain::Semantic,..Self::default()}}
    fn reset(&mut self){self.scanned=Default::default();self.index=Default::default();}
    fn ready(&self,n:usize)->bool{
        n>=128&&self.scanned.load(std::sync::atomic::Ordering::Relaxed)>=n.saturating_mul(2)
    }
    fn candidates(&self,d:&Document,c:&Contributions,bounds:Bounds)->Option<Vec<usize>>{
        // Amortize construction over actual linear work; cheap frontmost
        // picks and small documents need no index at all.
        if !self.ready(d.objects().len()){return None;}
        // A failed build (e.g. invalid plugin output) leaves the exact fallback
        // available. Do not keep retrying a failed build on the same snapshot.
        self.index.get_or_init(||SpatialIndex::build_domain(d,c,self.domain).ok()).as_ref().and_then(|i|i.candidates(d,c,bounds))
    }
    pub(crate) fn advance(&mut self,old:&Document,next:&Document){
        let n=next.objects().len();
        if n<128{self.reset();return;}
        match self.index.get_mut(){
            Some(Some(index))=>{
                if !index.advance(old,next){
                    self.index=Default::default();
                }
                // A previously warm document rebuilds on demand rather than
                // paying several more linear scans after a large edit.
                *self.scanned.get_mut()=n.saturating_mul(2);
            }
            _=>{self.reset();}
        }
    }
    fn observe(&self,n:usize){
        if self.index.get().is_none(){
            let _=self.scanned.fetch_update(std::sync::atomic::Ordering::Relaxed,std::sync::atomic::Ordering::Relaxed,|v|Some(v.saturating_add(n)));
        }
    }
}
impl ToolRead<'_> {
    pub(crate) fn semantic_candidates(&self,bounds:Bounds)->Box<dyn Iterator<Item=&Object>+'_>{
        if let Some(cache)=self.semantic_spatial{
            if let Some(indices)=cache.candidates(self.document,self.contributions,bounds){
                return Box::new(indices.into_iter().map(move|i|&self.document.objects()[i]));
            }
            cache.observe(self.document.objects().len());
        }
        Box::new(self.document.layers().iter().rev().filter(|l|l.visible).flat_map(move|layer|self.document.objects().iter().rev().filter(move|o|o.layer==layer.id)))
    }
    fn spatial_candidates(&self,bounds:Bounds)->Option<Vec<usize>>{
        self.spatial.and_then(|s|s.candidates(self.document,self.contributions,bounds))
    }
    /// Visible, unlocked objects in front-to-back paint order. The fallback
    /// operates on rendered primitives, never on a concrete semantic object.
    pub fn erasable(&self,id:u64)->bool{
        self.document.objects().iter().find(|o|o.id==id)
            .and_then(|o|self.contributions.objects.get(o.type_id.as_str()))
            .is_some_and(|p|p.0.erasable())
    }
    pub fn hit_test(&self, point: Point, tolerance: f64) -> Result<Option<u64>> {
        Ok(self.query_hits(&[point],tolerance,&BTreeSet::new(),true)?.into_iter().next())
    }
    pub fn hits(&self, point: Point, tolerance: f64) -> Result<Vec<u64>> {
        self.hits_along(&[point],tolerance)
    }
    /// Hit-test a swept pointer polyline against the scene without rendering
    /// or flattening each object again for every pointer sample.
    pub fn hits_along(&self,points:&[Point],tolerance:f64)->Result<Vec<u64>> {
        self.hits_along_excluding(points,tolerance,&BTreeSet::new())
    }
    pub fn hits_along_excluding(&self,points:&[Point],tolerance:f64,exclude:&BTreeSet<u64>)->Result<Vec<u64>>{
        self.query_hits(points,tolerance,exclude,false)
    }
    fn query_hits(&self,points:&[Point],tolerance:f64,exclude:&BTreeSet<u64>,first_only:bool)->Result<Vec<u64>>{
        if points.is_empty() {return Ok(vec![]);}
        if !tolerance.is_finite()||tolerance<0.||points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()) {return Err("invalid hit query".into());}
        let query=points.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)]);
        let query=[query[0]-tolerance,query[1]-tolerance,query[2]+tolerance,query[3]+tolerance];
        let mut hits=vec![];
        let mut scanned=0;
        let mut visit=|object:&Object,indexed:bool|->Result<bool>{
            scanned+=1;
            if exclude.contains(&object.id){return Ok(false);}
            if !indexed{
                let Some(bounds)=self.contributions.hit_bounds(object)?else{return Ok(false);};
                if !intersects(bounds,query){return Ok(false);}
            }
            let Some(paths)=self.paths(object)?else{return Ok(false);};
            if paths.iter().any(|p|primitive_hit(p,object.transform,points,tolerance)){
                hits.push(object.id);
                return Ok(first_only);
            }
            Ok(false)
        };
        // Dense overlapping scenes are the best case for direct point
        // picking but a worst case for gathering and sorting index candidates.
        // Probe a small frontmost prefix before consulting a ready index.
        if first_only&&self.spatial.is_some_and(|s|s.ready(self.document.objects().len())){
            let mut remaining=8;
            'probe:for layer in self.document.layers().iter().rev().filter(|l|l.visible&&!l.locked){
                for object in self.document.objects().iter().rev().filter(|o|o.layer==layer.id){
                    if visit(object,false)?{return Ok(hits);}
                    remaining-=1;
                    if remaining==0{break 'probe;}
                }
            }
        }
        if let Some(candidates)=self.spatial_candidates(query){
            for i in candidates{if visit(&self.document.objects()[i],true)?{break;}}
        }else{
            'layers:for layer in self.document.layers().iter().rev().filter(|l|l.visible&&!l.locked){
                for object in self.document.objects().iter().rev().filter(|o|o.layer==layer.id){
                    if visit(object,false)?{break 'layers;}
                }
            }
            if let Some(cache)=self.spatial{cache.observe(scanned);}
        }
        Ok(hits)
    }
    /// Find editable objects intersecting a closed region. Geometry and
    /// ownership are handled here, not in individual selection tools.
    pub fn region_hits(&self,polygon:&[Point])->Result<BTreeSet<u64>>{self.region_hits_mode(polygon,false)}
    pub fn region_hits_mode(&self,polygon:&[Point],contained:bool)->Result<BTreeSet<u64>>{
        if polygon.len()<3||polygon.len()>20000||polygon.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return Err("invalid selection region".into());}
        let query=polygon.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)]);
        let mut edge=polygon.to_vec();edge.push(polygon[0]);
        let mut ids=BTreeSet::new();
        let mut candidates=self.spatial_candidates(query);
        if let Some(indices)=&mut candidates{indices.sort_unstable();}
        let editable:BTreeSet<_>=self.document.layers().iter().filter(|l|l.visible&&!l.locked).map(|l|l.id).collect();
        let indexed=candidates.is_some();
        let objects=self.document.objects();
        let mut scanned=0;
        let candidates:Box<dyn Iterator<Item=&Object>+'_>=match &candidates{
            Some(indices)=>Box::new(indices.iter().map(|&i|&objects[i])),
            None=>Box::new(objects.iter().filter(|o|editable.contains(&o.layer))),
        };
        for object in candidates{
            scanned+=1;
            if !indexed{
                let Some(b)=self.contributions.hit_bounds(object)?else{continue;};
                if !intersects(b,query){continue;}
            }
            let hit=if contained{
                // Conservative enclosure: include the complete rendered extent,
                // including stroke width. Concave lassos must not cut through it.
                let Some([x,y,r,b])=self.object_bounds(object)?else{continue;};
                let corners=[Point::new(x,y),Point::new(r,y),Point::new(r,b),Point::new(x,b)];
                corners.iter().all(|p|point_in_polygon(*p,&edge)||edge.windows(2).any(|w|distance(*p,w[0],w[1])<1e-8))
                    &&!edge.iter().any(|p|p.x>x&&p.x<r&&p.y>y&&p.y<b)
                    &&!edge.windows(2).any(|w|corners.iter().zip(corners.iter().cycle().skip(1)).any(|(a,b)|{
                        let cross=|p:Point,q:Point,s:Point|(q.x-p.x)*(s.y-p.y)-(q.y-p.y)*(s.x-p.x);
                        cross(*a,*b,w[0])*cross(*a,*b,w[1])<0.&&cross(w[0],w[1],*a)*cross(w[0],w[1],*b)<0.
                    }))
            }else{
                let Some(paths)=self.paths(object)?else{continue;};
                paths.iter().any(|p|region_intersects(p,object.transform,&edge))
            };
            if hit{ids.insert(object.id);}
        }
        if !indexed{if let Some(cache)=self.spatial{cache.observe(scanned);}}
        // A selected container already owns its descendants.
        Ok(self.selection_roots(&ids))
    }
    pub fn selection_roots(&self,ids:&BTreeSet<u64>)->BTreeSet<u64>{
        if ids.len()<=1{return ids.clone();}
        // Only attached objects need an ancestry lookup. Build it once for
        // the batch instead of repeatedly scanning the entire document.
        let parents:BTreeMap<_,_>=self.document.objects().iter()
            .filter_map(|o|o.attachment.as_ref().map(|a|(o.id,a.parent))).collect();
        ids.iter().copied().filter(|id|{
            let mut current=*id;
            while let Some(&parent)=parents.get(&current){
                if ids.contains(&parent){return false;}
                current=parent;
            }
            true
        }).collect()
    }
    pub fn selection_bounds(&self,ids:&BTreeSet<u64>)->Result<Option<[f64;4]>>{
        if ids.len()<=1{return match ids.first(){Some(id)=>self.bounds(*id),None=>Ok(None)};}
        let mut bounds:Option<[f64;4]>=None;
        for object in self.document.objects().iter().filter(|o|ids.contains(&o.id)){
            if let Some(b)=self.object_bounds(object)?{
                bounds=Some(match bounds{None=>b,Some(a)=>[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]});
            }
        }
        Ok(bounds)
    }
    pub fn bounds(&self, id: u64) -> Result<Option<[f64;4]>> {
        let Some(object) = self.document.objects().iter().find(|o| o.id==id) else { return Ok(None); };
        self.object_bounds(object)
    }
    pub fn bounds_with_transform(&self,id:u64,transform:Transform)->Result<Option<[f64;4]>>{
        let Some(object)=self.document.objects().iter().find(|o|o.id==id) else{return Ok(None);};
        let mut proposed=object.clone();proposed.transform=transform;
        self.object_bounds(&proposed)
    }
    pub fn object_bounds(&self,object:&Object)->Result<Option<[f64;4]>>{
        let transform=object.transform;
        let Some(paths) = self.paths(object)? else { return Ok(None); };
        let mut bounds: Option<[f64;4]> = None;
        for primitive in paths.iter() {
            let image_path;
            let (commands,pad)=match primitive {
                Primitive::Path{commands,stroke,..}=>(commands,stroke.as_ref().map_or(0.,|s|s.width*scale(transform)/2.)),
                Primitive::Image{rect,..}=>{image_path=rect_path(*rect);(&image_path,0.)},
                Primitive::Ribbon{sections,..}=>{image_path=RibbonSection::contour(sections);(&image_path,0.)},
                Primitive::OverlayLabel{..}=>continue,
            };
            for path in flatten(commands, transform) {
                for p in path {
                    bounds = Some(match bounds {
                        None => [p.x-pad,p.y-pad,p.x+pad,p.y+pad],
                        Some([x,y,max_x,max_y]) => [x.min(p.x-pad),y.min(p.y-pad),max_x.max(p.x+pad),max_y.max(p.y+pad)],
                    });
                }
            }
        }
        Ok(bounds)
    }
    fn paths(&self,object:&Object)->Result<Option<std::sync::Arc<Vec<Primitive>>>>{
        self.contributions.object_paths(object)
    }
}
fn transform(t: Transform, p: Point) -> Point {
    let [a,b,c,d,e,f] = t.0;
    Point::new(a*p.x+c*p.y+e,b*p.x+d*p.y+f)
}
fn scale(t: Transform) -> f64 {
    let [a,b,c,d,_,_] = t.0;
    // Largest singular value (conservative stroke extent).
    let sum = a*a+b*b+c*c+d*d;
    let det = a*d-b*c;
    ((sum+(sum*sum-4.*det*det).max(0.).sqrt())/2.).sqrt()
}
fn flatten(commands: &[PathCommand], t: Transform) -> Vec<Vec<Point>> {
    let mut result = vec![];
    let mut path = vec![];
    for cmd in commands {
        match *cmd {
            PathCommand::Move(p) => { if !path.is_empty() { result.push(std::mem::take(&mut path)); } path.push(transform(t,p)); }
            PathCommand::Line(p) => path.push(transform(t,p)),
            PathCommand::Cubic(a,b,c) => {
                let a=transform(t,a); let b=transform(t,b); let c=transform(t,c);
                let start=path.last().copied().unwrap_or(c);
                for n in 1..=32 {
                    let u=n as f64/32.; let v=1.-u;
                    path.push(Point::new(v*v*v*start.x+3.*v*v*u*a.x+3.*v*u*u*b.x+u*u*u*c.x,v*v*v*start.y+3.*v*v*u*a.y+3.*v*u*u*b.y+u*u*u*c.y));
                }
            }
            PathCommand::Close => if let Some(first)=path.first().copied() { path.push(first); },
        }
    }
    if !path.is_empty() { result.push(path); }
    result
}
fn distance(p: Point, a: Point, b: Point) -> f64 {
    let dx=b.x-a.x; let dy=b.y-a.y; let length=dx*dx+dy*dy;
    let t=if length>0. { ((p.x-a.x)*dx+(p.y-a.y)*dy)/length } else { 0. }.clamp(0.,1.);
    (p.x-a.x-t*dx).hypot(p.y-a.y-t*dy)
}
fn swept_segment(points:&[Point],a:Point,b:Point,r:f64)->bool {
    let close=|p:Point|distance(p,a,b)<=r;
    if points.len()==1 {return close(points[0]);}
    let cross=|p:Point,q:Point,s:Point|(q.x-p.x)*(s.y-p.y)-(q.y-p.y)*(s.x-p.x);
    points.windows(2).any(|w| {
        let (c,d)=(w[0],w[1]);
        if a.x.min(b.x)>c.x.max(d.x)+r||c.x.min(d.x)>a.x.max(b.x)+r||
           a.y.min(b.y)>c.y.max(d.y)+r||c.y.min(d.y)>a.y.max(b.y)+r {return false;}
        if close(c)||close(d)||distance(a,c,d)<=r||distance(b,c,d)<=r {return true;}
        // Proper intersection; collinear overlap is handled by distance above.
        cross(a,b,c)*cross(a,b,d)<0.&&cross(c,d,a)*cross(c,d,b)<0.
    })
}
/// Bézier control hulls contain the entire curve; include stroke extent.
pub(crate) fn conservative_bounds(paths:&[Primitive],t:Transform)->Option<[f64;4]>{
    let mut bounds:Option<[f64;4]>=None;
    let stroke_scale=scale(t);
    for primitive in paths{
        let mut add=|p:Point,pad:f64|{
            let p=t.apply(p);let b=[p.x-pad,p.y-pad,p.x+pad,p.y+pad];
            bounds=Some(match bounds{None=>b,Some(a)=>[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]});
        };
        match primitive{
            Primitive::Path{commands,stroke,..}=>{
                let pad=stroke.as_ref().map_or(0.,|s|s.width*stroke_scale/2.);
                for cmd in commands{
                    match *cmd{
                        PathCommand::Move(p)|PathCommand::Line(p)=>add(p,pad),
                        PathCommand::Cubic(a,b,c)=>{add(a,pad);add(b,pad);add(c,pad);},
                        PathCommand::Close=>{}
                    }
                }
            }
            Primitive::Ribbon{sections,..}=>{for s in sections{add(s.left,0.);add(s.right,0.);}}
            Primitive::OverlayLabel{..}=>{},
            Primitive::Image{rect:[x,y,w,h],..}=>{
                for p in [Point::new(*x,*y),Point::new(x+w,*y),Point::new(*x,y+h),Point::new(x+w,y+h)]{add(p,0.);}
            }
        }
    }
    bounds
}
fn point_in_polygon(p:Point,polygon:&[Point])->bool{
    polygon.windows(2).fold(false,|inside,e|{
        let (a,b)=(e[0],e[1]);
        if (a.y>p.y)!=(b.y>p.y)&&p.x<(b.x-a.x)*(p.y-a.y)/(b.y-a.y)+a.x{!inside}else{inside}
    })
}
fn region_intersects(primitive:&Primitive,t:Transform,edge:&[Point])->bool{
    if primitive_hit(primitive,t,edge,0.){return true;}
    let image;
    let commands=match primitive{Primitive::Path{commands,..}=>commands,Primitive::Image{rect,..}=>{image=rect_path(*rect);&image},Primitive::Ribbon{sections,..}=>{image=RibbonSection::contour(sections);&image},Primitive::OverlayLabel{..}=>return false};
    flatten(commands,t).iter().any(|path|path.iter().any(|p|point_in_polygon(*p,edge)))
}
fn primitive_hit(primitive: &Primitive, transform: Transform, points:&[Point], tolerance: f64) -> bool {
    let image_path;
    let (commands,filled,stroke)=match primitive {
        Primitive::Path{commands,fill,stroke}=>(commands,fill.is_some(),stroke.as_ref()),
        Primitive::Image{rect,..}=>{image_path=rect_path(*rect);(&image_path,true,None)},
        Primitive::Ribbon{sections,..}=>{image_path=RibbonSection::contour(sections);(&image_path,true,None)},
        Primitive::OverlayLabel{..}=>return false
    };
    // Independent straight segments (including dense pigment dabs) do
    // not need thousands of separately allocated two-point polylines.
    // Test the original segments exactly; no material-specific hit policy.
    if !filled&&commands.len()%2==0{
        if let Some(s)=stroke{
            if commands.chunks_exact(2).all(|c|matches!(c,[PathCommand::Move(_),PathCommand::Line(_)])){
                let threshold=tolerance+s.width*scale(transform)/2.;
                return commands.chunks_exact(2).any(|c|{
                    let [PathCommand::Move(a),PathCommand::Line(b)]=c else{unreachable!()};
                    swept_segment(points,transform.apply(*a),transform.apply(*b),threshold)
                });
            }
        }
    }
    let paths=flatten(commands, transform);
    if let Some(s)=stroke {
        let threshold=tolerance+s.width*scale(transform)/2.;
        if paths.iter().any(|path| path.windows(2).any(|p| swept_segment(points,p[0],p[1],threshold))) { return true; }
    }
    if filled {
        // Non-zero winding across contours, including implicit closing segments.
        if points.len()>1 && paths.iter().any(|path|path.iter().zip(path.iter().cycle().skip(1)).take(path.len()).any(|(a,b)|swept_segment(points,*a,*b,tolerance))) {return true;}
        for &point in points {
        let mut winding=0i32;
        for path in &paths {
            if path.len()<2 { continue; }
            for (a,b) in path.iter().zip(path.iter().cycle().skip(1)).take(path.len()) {
                let cross=(b.x-a.x)*(point.y-a.y)-(b.y-a.y)*(point.x-a.x);
                if a.y<=point.y && b.y>point.y && cross>0. { winding+=1; }
                if a.y>point.y && b.y<=point.y && cross<0. { winding-=1; }
            }
        }
        if winding!=0 { return true; }
        }
    }
    false
}

fn rect_path([x,y,w,h]:[f64;4])->Vec<PathCommand>{
    vec![PathCommand::Move(Point::new(x,y)),PathCommand::Line(Point::new(x+w,y)),PathCommand::Line(Point::new(x+w,y+h)),PathCommand::Line(Point::new(x,y+h)),PathCommand::Close]
}


#[cfg(test)]
mod query_tests {
    use super::*;
    struct LineObject;
    impl ObjectType for LineObject {
        fn id(&self)->&'static str{"test.query.line"}
        fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
        fn validate(&self,_:u32,_:&Value)->Result<()>{Ok(())}
        fn render(&self,_:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
            let x=p.as_f64().unwrap();
            out.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(x,0.)),PathCommand::Line(Point::new(x,100.))],fill:None,stroke:Some(Stroke{color:Color(0,0,0),width:2.,opacity:1.})});
            Ok(())
        }
    }
    struct VerticalCurve(f64);
    impl Curve for VerticalCurve{
        fn point_at(&self,t:f64)->Point{Point::new(self.0,t*100.)}
    }
    impl GeometryProvider for LineObject{
        fn snap_bounds(&self,_:u32,p:&Value)->Result<Option<[f64;4]>>{
            let x=p.as_f64().unwrap();Ok(Some([x,0.,x,100.]))
        }
        fn anchors(&self,_:u32,p:&Value)->Result<Vec<Point>>{
            Ok(vec![Point::new(p.as_f64().unwrap(),0.)])
        }
        fn curves(&self,_:u32,p:&Value)->Result<Vec<Box<dyn Curve>>>{
            Ok(vec![Box::new(VerticalCurve(p.as_f64().unwrap()))])
        }
    }
    struct UnboundedGuide;
    impl ObjectType for UnboundedGuide{
        fn id(&self)->&'static str{"test.query.guide"}
        fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
        fn validate(&self,_:u32,_:&Value)->Result<()>{Ok(())}
        fn render(&self,_:u32,_:&Value,_:&mut Vec<Primitive>)->Result<()>{Ok(())}
    }
    impl GeometryProvider for UnboundedGuide{
        fn anchors(&self,_:u32,p:&Value)->Result<Vec<Point>>{
            Ok(vec![Point::new(p.as_f64().unwrap(),50.)])
        }
        fn curves(&self,_:u32,_:&Value)->Result<Vec<Box<dyn Curve>>>{Ok(vec![])}
    }
    struct EditTool;
    impl Tool for EditTool{
        fn id(&self)->&'static str{"test.query.edit"}
        fn label(&self)->&'static str{"Edit query fixture"}
        fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
            match input["op"].as_str(){
                Some("insert")=>{ctx.document.insert(ctx.layer,"test.query.line",1,input["x"].clone())?;Ok(())},
                Some("remove")=>ctx.document.remove(input["id"].as_u64().unwrap()),
                Some("visibility")=>ctx.document.set_layer_visibility(input["layer"].as_u64().unwrap(),input["visible"].as_bool().unwrap()),
                Some("reorder")=>ctx.document.reorder_layer(input["layer"].as_u64().unwrap(),input["target"].as_u64().unwrap()),
                Some("many")=>{
                    let count=input["count"].as_u64().unwrap() as usize;
                    let ids:Vec<_>=ctx.document.objects().iter().take(count).map(|o|o.id).collect();
                    for id in ids{ctx.document.translate(id,Point::new(0.,200.))?;}
                    Ok(())
                }
                _=>ctx.document.translate(input["id"].as_u64().unwrap(),Point::new(input["dx"].as_f64().unwrap(),0.))
            }
        }
    }
    struct QueryPlugin;
    impl phenix_plugin::PluginInstance for QueryPlugin {
        fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
            r.add(ObjectContribution(Box::new(LineObject)))?;
            r.add(ObjectContribution(Box::new(UnboundedGuide)))?;
            r.add(ToolContribution(Box::new(EditTool)))
        }
    }
    fn fixture(mut d:Document,n:usize)->Editor{
        for _ in 0..n{d.insert(0,"test.query.line",1,serde_json::json!(20.)).unwrap();}
        let mut catalog=phenix_plugin::PluginCatalog::new();
        let plugin=catalog.register("test.query",|()|Ok(QueryPlugin)).unwrap();
        let mut set=catalog.instance();set.load(&plugin,()).unwrap();
        Editor::new(d,Contributions::resolve(&set).unwrap()).unwrap()
    }
    #[test]
    fn point_pick_stops_at_frontmost_editable_hit(){
        let mut d=Document::default();
        let back=d.insert(0,"test.query.line",1,serde_json::json!(20.)).unwrap();
        let top=d.add_layer("top").unwrap();
        let front=d.insert(top,"test.query.line",1,serde_json::json!(20.)).unwrap();
        let locked=d.add_layer("locked").unwrap();
        d.insert(locked,"test.query.line",1,serde_json::json!(20.)).unwrap();
        d.set_layer_locked(locked,true).unwrap();
        let hidden=d.add_layer("hidden").unwrap();
        d.insert(hidden,"test.query.line",1,serde_json::json!(20.)).unwrap();
        d.set_layer_visibility(hidden,false).unwrap();
        let e=fixture(d,0);
        let read=e.read("");
        let at=Point::new(20.,50.);
        assert_eq!(read.hit_test(at,0.).unwrap(),Some(front));
        assert_eq!(e.contributions.hit_bounds.lock().unwrap().len(),1);
        assert_eq!(read.hits(at,0.).unwrap(),vec![front,back]);
        assert_eq!(read.hits_along_excluding(&[at],0.,&BTreeSet::from([front])).unwrap(),vec![back]);
        assert_eq!(read.hit_test(Point::new(40.,50.),0.).unwrap(),None);
        assert!(read.hit_test(at,-1.).is_err());
        let ids=BTreeSet::from([front,back]);
        assert_eq!(read.selection_roots(&ids),ids);
        assert_eq!(read.selection_bounds(&ids).unwrap(),read.bounds(front).unwrap());
    }
    #[test]
    #[ignore = "release-mode speed reference"]
    fn query_speed_reference(){
        use std::{hint::black_box,time::Instant};
        let e=fixture(Document::default(),1000);
        let read=e.read("");
        let at=Point::new(20.,50.);
        let ids:BTreeSet<_>=e.document().objects().iter().map(|o|o.id).collect();
        for _ in 0..3{assert_eq!(read.hits(at,0.).unwrap().len(),1000);}
        assert!(e.spatial.index.get().and_then(Option::as_ref).is_some());
        for name in ["frontmost","all_hits","selection_bounds","selection_roots"]{
            let iterations=if name=="frontmost"{10000}else{100};
            let start=Instant::now();
            for _ in 0..iterations{
                match name{
                    "frontmost"=>{black_box(read.hit_test(at,0.).unwrap());},
                    "all_hits"=>{black_box(read.hits(at,0.).unwrap());},
                    "selection_bounds"=>{black_box(read.selection_bounds(&ids).unwrap());},
                    _=>{black_box(read.selection_roots(&ids));},
                }
            }
            println!("canvas_bench scenario={name} objects=1000 iterations={iterations} ns_per_op={}",start.elapsed().as_nanos()/iterations as u128);
        }
    }
    fn sparse_fixture(n:usize)->Editor{
        let mut d=Document::default();
        for i in 0..n{d.insert(0,"test.query.line",1,serde_json::json!(i as f64*20.)).unwrap();}
        let top=d.add_layer("top").unwrap();
        d.insert(top,"test.query.line",1,serde_json::json!(20.)).unwrap();
        let hidden=d.add_layer("hidden").unwrap();
        d.insert(hidden,"test.query.line",1,serde_json::json!(20.)).unwrap();
        d.set_layer_visibility(hidden,false).unwrap();
        let locked=d.add_layer("locked").unwrap();
        d.insert(locked,"test.query.line",1,serde_json::json!(20.)).unwrap();
        d.set_layer_locked(locked,true).unwrap();
        fixture(d,0)
    }
    fn warm_index(e:&Editor){
        let read=e.read("");
        for _ in 0..4{read.hits(Point::new(-100.,50.),0.).unwrap();}
        assert!(e.spatial.index.get().and_then(Option::as_ref).is_some());
    }
    #[test]
    fn indexed_queries_match_linear_across_history_changes(){
        let mut e=sparse_fixture(512);
        warm_index(&e);
        let at=Point::new(20.,50.);
        let moved=e.document().objects()[1].id;
        let expected=e.document().objects()[512].id;
        {
            let read=e.read("");
            let mut linear=e.read("");linear.spatial=None;
            let exclude=BTreeSet::from([expected]);
            for x in [-100.,0.,19.,20.,20.5,40.,1000.,10220.,50000.]{
                let p=Point::new(x,50.);
                assert_eq!(read.hit_test(p,0.).unwrap(),linear.hit_test(p,0.).unwrap());
                assert_eq!(read.hits(p,2.).unwrap(),linear.hits(p,2.).unwrap());
            }
            let points=[Point::new(-10.,50.),Point::new(60.,50.)];
            assert_eq!(read.hits_along_excluding(&points,1.,&exclude).unwrap(),linear.hits_along_excluding(&points,1.,&exclude).unwrap());
            let polygon=[Point::new(5.,-5.),Point::new(65.,-5.),Point::new(65.,105.),Point::new(5.,105.)];
            for contained in [false,true]{
                assert_eq!(read.region_hits_mode(&polygon,contained).unwrap(),linear.region_hits_mode(&polygon,contained).unwrap());
            }
            assert_eq!(read.hits(at,0.).unwrap(),vec![expected,moved]);
        }
        e.apply("test.query.edit",0,serde_json::json!({"id":moved,"dx":10.})).unwrap();
        assert_eq!(e.spatial.index.get().unwrap().as_ref().unwrap().dirty,BTreeSet::from([moved]));
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![expected]);
        assert_eq!(e.read("").hits(Point::new(30.,50.),0.).unwrap(),vec![moved]);
        assert!(e.undo());assert!(e.spatial.index.get().is_some());
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![expected,moved]);
        assert!(e.redo());assert!(e.spatial.index.get().is_some());
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![expected]);
    }
    #[test]
    fn retained_index_handles_insert_remove_visibility_and_paint_order(){
        let mut e=sparse_fixture(512);warm_index(&e);
        let at=Point::new(20.,50.);
        let back=e.document().objects()[1].id;
        let front=e.document().objects()[512].id;
        let top=e.document().objects()[512].layer;
        let tool="test.query.edit";
        e.apply(tool,0,serde_json::json!({"op":"remove","id":back})).unwrap();
        assert!(e.spatial.index.get().is_some());
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![front]);
        // Removing an earlier object shifts all later vector positions.
        assert_eq!(e.read("").hits(Point::new(40.,50.),0.).unwrap(),vec![e.document().objects()[1].id]);
        e.apply(tool,0,serde_json::json!({"op":"insert","x":20.})).unwrap();
        let new=e.document().objects().last().unwrap().id;
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![front,new]);
        e.apply(tool,0,serde_json::json!({"op":"reorder","layer":top,"target":0})).unwrap();
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![new,front]);
        e.apply(tool,0,serde_json::json!({"op":"visibility","layer":top,"visible":false})).unwrap();
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![new]);
        assert!(e.undo());
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![new,front]);
        assert!(e.redo());
        assert_eq!(e.read("").hits(at,0.).unwrap(),vec![new]);
        let read=e.read("");
        let mut linear=e.read("");linear.spatial=None;
        for x in [0.,20.,40.,400.,10000.]{
            let p=Point::new(x,50.);
            assert_eq!(read.hits(p,1.).unwrap(),linear.hits(p,1.).unwrap());
        }
    }
    #[test]
    fn large_delta_rebuilds_lazily(){
        let mut e=sparse_fixture(512);warm_index(&e);
        let at=Point::new(20.,50.);
        e.apply("test.query.edit",0,serde_json::json!({"op":"many","count":100})).unwrap();
        assert!(e.spatial.index.get().is_none());
        assert_eq!(e.read("").hits(at,0.).unwrap().len(),1);
        assert!(e.spatial.index.get().unwrap().as_ref().unwrap().dirty.is_empty());
        let mut linear=e.read("");linear.spatial=None;
        assert_eq!(e.read("").hits(Point::new(40.,250.),0.).unwrap(),linear.hits(Point::new(40.,250.),0.).unwrap());
    }
    #[test]
    #[ignore = "release-mode speed reference"]
    fn spatial_edit_speed_reference(){
        use std::{hint::black_box,time::Instant};
        let e=sparse_fixture(10000);
        let old=e.document();
        let mut next=old.clone();
        let id=old.objects()[10].id;
        next.translate(id,Point::new(5.,0.)).unwrap();
        let bounds=[204.,49.,206.,51.];
        let c=e.contributions();
        let iterations=20;
        for (name,incremental) in [("spatial_delta_edit_query",true),("spatial_rebuild_edit_query",false)]{
            let mut index=SpatialIndex::build(old,c).unwrap();
            let mut elapsed=std::time::Duration::ZERO;
            for i in 0..iterations{
                let (before,after)=if i%2==0{(old,&next)}else{(&next,old)};
                let start=Instant::now();
                if incremental{assert!(index.advance(before,after));}else{index=SpatialIndex::build(after,c).unwrap();}
                let result=index.candidates(after,c,bounds).unwrap();
                elapsed+=start.elapsed();
                assert_eq!(result.contains(&10),i%2==0);
                black_box(result);
            }
            println!("canvas_bench scenario={name} objects=10003 iterations={iterations} ns_per_op={}",elapsed.as_nanos()/iterations as u128);
        }
    }
    #[test]
    #[ignore = "release-mode speed reference"]
    fn sparse_query_speed_reference(){
        use std::{hint::black_box,time::Instant};
        let e=sparse_fixture(10000);
        let start=Instant::now();warm_index(&e);
        println!("canvas_bench scenario=spatial_index_cold objects=10003 iterations=1 ns_per_op={}",start.elapsed().as_nanos());
        let read=e.read("");
        let mut linear=e.read("");linear.spatial=None;
        let at=Point::new(200.,50.);
        assert_eq!(read.hits(at,2.).unwrap(),linear.hits(at,2.).unwrap());
        for (name,query) in [("spatial_index_warm",&read),("spatial_linear_reference",&linear)]{
            let iterations=100;
            let start=Instant::now();
            for _ in 0..iterations{black_box(query.hits(at,2.).unwrap());}
            println!("canvas_bench scenario={name} objects=10003 iterations={iterations} ns_per_op={}",start.elapsed().as_nanos()/iterations as u128);
        }
    }

    #[test]
    fn semantic_index_preserves_locked_and_unbounded_guides(){
        let mut d=Document::default();
        for i in 0..512{d.insert(0,"test.query.line",1,serde_json::json!(i as f64*20.)).unwrap();}
        let locked=d.add_layer("locked").unwrap();
        let line=d.insert(locked,"test.query.line",1,serde_json::json!(13.)).unwrap();
        let guide=d.insert(locked,"test.query.guide",1,serde_json::json!(17.)).unwrap();
        d.set_layer_locked(locked,true).unwrap();
        let hidden=d.add_layer("hidden").unwrap();
        d.insert(hidden,"test.query.guide",1,serde_json::json!(15.)).unwrap();
        d.set_layer_visibility(hidden,false).unwrap();
        let mut e=fixture(d,0);
        {
            let read=e.read("");
            for _ in 0..3{read.snap_hit(Point::new(15.,50.),3.).unwrap();}
            assert!(e.semantic_spatial.index.get().and_then(Option::as_ref).is_some());
            let ids:Vec<_>=read.semantic_candidates([12.,49.,18.,51.]).map(|o|o.id).collect();
            assert_eq!(ids,vec![guide,line]);
            assert_eq!(read.nearest_curve(Point::new(13.,50.),1.).unwrap().unwrap().object_id,line);
            assert_eq!(read.snap(Point::new(17.,50.),1.).unwrap(),Point::new(17.,50.));
            let mut linear=e.read("");linear.semantic_spatial=None;
            for p in [Point::new(13.,50.),Point::new(17.,50.),Point::new(200.,50.),Point::new(-50.,50.)]{
                let compare=|r:&ToolRead<'_>|r.snap_hit(p,3.).unwrap().map(|h|(h.point,h.kind,h.distance));
                assert_eq!(compare(&read),compare(&linear));
            }
            let a=Point::new(10.,0.);let b=Point::new(16.,0.);let axis=Point::new(0.,1.);
            let compare=|r:&ToolRead<'_>|r.snap_segment_along(a,b,axis,3.).unwrap().map(|(p,h)|(p,h.point,h.kind));
            assert_eq!(compare(&read),compare(&linear));
        }
        e.apply("test.query.edit",0,serde_json::json!({"op":"visibility","layer":locked,"visible":false})).unwrap();
        assert!(e.semantic_spatial.index.get().is_some());
        assert!(e.read("").snap_hit(Point::new(17.,50.),1.).unwrap().is_none());
        assert!(e.undo());
        assert_eq!(e.read("").snap(Point::new(17.,50.),1.).unwrap(),Point::new(17.,50.));
    }
    #[test]
    #[ignore = "release-mode speed reference"]
    fn semantic_snap_speed_reference(){
        use std::{hint::black_box,time::Instant};
        let e=sparse_fixture(10000);
        let read=e.read("");
        let p=Point::new(200.,50.);
        for _ in 0..3{read.snap_hit(p,3.).unwrap();}
        assert!(e.semantic_spatial.index.get().and_then(Option::as_ref).is_some());
        let mut linear=e.read("");linear.semantic_spatial=None;
        assert_eq!(read.snap(p,3.).unwrap(),linear.snap(p,3.).unwrap());
        for (name,r) in [("semantic_snap_indexed",&read),("semantic_snap_linear",&linear)]{
            let iterations=20;
            let start=Instant::now();
            for _ in 0..iterations{black_box(r.snap_hit(p,3.).unwrap());}
            println!("canvas_bench scenario={name} objects=10003 iterations={iterations} ns_per_op={}",start.elapsed().as_nanos()/iterations as u128);
        }
    }

}
