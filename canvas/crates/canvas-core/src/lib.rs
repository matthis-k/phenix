//! Domain-neutral document, contribution contracts and retained render vocabulary.
//! No knowledge of the standard plugins.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::{collections::{BTreeMap, BTreeSet}, fmt::Write, path::Path};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Native mathematical geometry, including its Serde representation.
pub use kurbo::Point;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform(pub [f64; 6]);
impl Default for Transform { fn default() -> Self { Self([1., 0., 0., 1., 0., 0.]) } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer { pub id: u64, pub name: String, pub visible: bool, pub locked: bool }

fn geometry_is_available(unavailable:&bool)->bool{!*unavailable}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: u64,
    pub layer: u64,
    pub type_id: String,
    pub schema: u32,
    pub transform: Transform,
    pub payload: std::sync::Arc<Value>,
    /// Opaque construction method settings, independent of geometry and placement.
    #[serde(default,skip_serializing_if="Option::is_none")] pub construction:Option<Value>,
    #[serde(default,skip_serializing_if="Option::is_none")] pub outline:Option<OutlineStyle>,
    #[serde(default)] pub resources: Vec<u64>,
    #[serde(default,skip_serializing_if="Option::is_none")] pub attachment:Option<Attachment>,
    /// Associative geometry links are independent of container ownership.
    #[serde(default,skip_serializing_if="BTreeMap::is_empty")] pub geometry_bindings:BTreeMap<String,GeometryAnchor>,
    /// Atomic multi-source point relation.
    #[serde(default,skip_serializing_if="Option::is_none")] pub intersection:Option<CurveIntersection>,
    /// A derived construction path or area; native parameters and crossing
    /// branches are authoritative, materialized paths are a render view.
    #[serde(default,skip_serializing_if="Option::is_none")] pub region_source:Option<RegionRelation>,
    /// A separately styled representation of another object's exact paths.
    #[serde(default,skip_serializing_if="Option::is_none")] pub path_source:Option<u64>,
    /// Materialized availability of a previously valid mathematical
    /// definition. Its payload is retained for recovery, not displayed
    /// or offered as a snap target while unavailable.
    #[serde(default,skip_serializing_if="geometry_is_available")]
    pub geometry_unavailable:bool,
    /// Intrinsic transform in slot-local coordinates; layout is materialized
    /// into transform without losing the original content dimensions.
    #[serde(default,skip_serializing_if="Option::is_none")] pub layout_base:Option<Transform>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    next_id: u64, layers: Arc<Vec<Layer>>, objects: Arc<Vec<Object>>,
    #[serde(default)] measurement:MeasurementSettings,
    #[serde(skip)] assets: Arc<BTreeMap<u64, Asset>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Asset { pub mime: String, pub bytes: std::sync::Arc<[u8]> }
impl Default for Document {
    fn default() -> Self {
        Self { next_id: 1, layers: Arc::new(vec![Layer { id: 0, name: "Layer 1".into(), visible: true, locked: false }]), objects: Default::default(), measurement:MeasurementSettings::default(), assets:Default::default() }
    }
}
impl Document {
    pub fn objects(&self) -> &[Object] { &self.objects }
    fn same_snapshot(&self,other:&Self)->bool{
        self.next_id==other.next_id&&self.measurement==other.measurement
            &&(Arc::ptr_eq(&self.layers,&other.layers)||self.layers==other.layers)
            &&(Arc::ptr_eq(&self.objects,&other.objects)||(self.objects.len()==other.objects.len()&&self.objects.iter().zip(other.objects.iter()).all(|(a,b)|a.same_content(b))))
            &&(Arc::ptr_eq(&self.assets,&other.assets)||(self.assets.len()==other.assets.len()&&self.assets.iter().zip(other.assets.iter()).all(|((id,a),(other,b))|id==other&&a.mime==b.mime&&(Arc::ptr_eq(&a.bytes,&b.bytes)||a.bytes==b.bytes))))
    }
    // Allocation order is normally monotonic. Loaded documents may retain
    // arbitrary paint order, so a failed binary search has an exact fallback.
    fn object_position(&self,id:u64)->Option<usize>{
        self.objects.binary_search_by_key(&id,|o|o.id).ok()
            .filter(|&i|self.objects[i].id==id)
            .or_else(||self.objects.iter().position(|o|o.id==id))
    }
    pub fn object(&self,id:u64)->Option<&Object>{
        self.object_position(id).map(|i|&self.objects[i])
    }
    pub fn editable_object(&self,id:u64)->Option<&Object>{
        self.object(id).filter(|o|!o.geometry_unavailable&&self.layers.iter().any(|l|l.id==o.layer&&l.visible&&!l.locked))
    }
    fn editable_position(&self,id:u64)->Result<usize>{
        let i=self.object_position(id).ok_or("unknown object")?;
        if !self.layers.iter().any(|l|l.id==self.objects[i].layer&&l.visible&&!l.locked){return Err("layer not editable".into());}
        Ok(i)
    }
    pub fn measurement(&self)->MeasurementSettings{self.measurement}
    pub fn set_measurement(&mut self,value:MeasurementSettings)->Result<()>{value.validate()?;self.measurement=value;Ok(())}
    pub fn layers(&self) -> &[Layer] { &self.layers }
    pub fn asset(&self,id:u64)->Option<&Asset> { self.assets.get(&id) }
    /// Document resources are independent of any one placement. Enumerating
    /// them does not decode or copy the bytes.
    pub fn assets(&self)->impl Iterator<Item=(u64,&Asset)>{
        self.assets.iter().map(|(id,asset)|(*id,asset))
    }
    pub fn add_asset(&mut self,mime:&str,bytes:Vec<u8>)->Result<u64> {
        if bytes.is_empty() || bytes.len()>128*1024*1024 || mime.is_empty() { return Err("invalid asset".into()); }
        if let Some((id,_))=self.assets.iter().find(|(_,a)|a.mime==mime && a.bytes.as_ref()==bytes.as_slice()) {return Ok(*id);}
        let total=self.assets.values().map(|a|a.bytes.len()).sum::<usize>();
        if total.saturating_add(bytes.len())>256*1024*1024{return Err("document asset budget exceeded".into());}
        let id=self.allocate()?;
        Arc::make_mut(&mut self.assets).insert(id,Asset{mime:mime.into(),bytes:bytes.into()});
        Ok(id)
    }
    pub fn add_background_layer(&mut self,name:impl Into<String>)->Result<u64> {
        let id=self.allocate()?;
        Arc::make_mut(&mut self.layers).insert(0,Layer{id,name:name.into(),visible:true,locked:false});
        Ok(id)
    }
    pub fn move_layer(&mut self,id:u64,direction:i32)->Result<()>{
        let i=self.layers.iter().position(|l|l.id==id).ok_or("unknown layer")?;
        let next=(i as i64+direction as i64).clamp(0,self.layers.len() as i64-1) as usize;
        Arc::make_mut(&mut self.layers).swap(i,next);Ok(())
    }
    pub fn reorder_layer(&mut self,id:u64,target:u64)->Result<()>{
        let from=self.layers.iter().position(|l|l.id==id).ok_or("unknown layer")?;
        let to=self.layers.iter().position(|l|l.id==target).ok_or("unknown target layer")?;
        if from!=to{let layer=Arc::make_mut(&mut self.layers).remove(from);Arc::make_mut(&mut self.layers).insert(to,layer);}
        Ok(())
    }
    pub fn remove_layer(&mut self,id:u64)->Result<()>{
        if self.layers.len()<=1{return Err("cannot remove last layer".into());}
        let i=self.layers.iter().position(|l|l.id==id).ok_or("unknown layer")?;
        if self.layers[i].locked{return Err("layer locked".into());}
        let removed=self.objects.iter().filter(|o|o.layer==id).map(|o|o.id).collect();
        self.remove_many(&removed)?;
        Arc::make_mut(&mut self.layers).remove(i);Ok(())
    }
    pub fn set_layer_visibility(&mut self, layer: u64, visible: bool) -> Result<()> {
        Arc::make_mut(&mut self.layers).iter_mut().find(|l| l.id == layer).ok_or("unknown layer")?.visible = visible;
        Ok(())
    }
    pub fn set_layer_locked(&mut self,layer:u64,locked:bool)->Result<()> {
        Arc::make_mut(&mut self.layers).iter_mut().find(|l|l.id==layer).ok_or("unknown layer")?.locked=locked; Ok(())
    }
    pub fn rename_layer(&mut self,layer:u64,name:String)->Result<()> {
        if name.trim().is_empty() || name.len()>128 {return Err("invalid layer name".into());}
        Arc::make_mut(&mut self.layers).iter_mut().find(|l|l.id==layer).ok_or("unknown layer")?.name=name; Ok(())
    }
    pub fn add_layer(&mut self, name: impl Into<String>) -> Result<u64> {
        let name=name.into();
        if name.trim().is_empty() || name.len()>128 {return Err("invalid layer name".into());}
        let id = self.allocate()?;
        Arc::make_mut(&mut self.layers).push(Layer { id, name, visible: true, locked: false });
        Ok(id)
    }
    fn allocate(&mut self) -> Result<u64> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or("id exhausted")?;
        Ok(id)
    }
    pub fn insert(&mut self, layer: u64, type_id: &str, schema: u32, payload: Value) -> Result<u64> {
        self.insert_with_resources(layer,type_id,schema,payload,vec![])
    }
    pub fn insert_with_resources(&mut self,layer:u64,type_id:&str,schema:u32,payload:Value,resources:Vec<u64>)->Result<u64> {
        self.insert_placed(layer,type_id,schema,payload,resources,Transform::default())
    }
    /// Insert a complete placement in one validated operation. Useful for
    /// imports and bulk construction without a second object lookup.
    pub fn insert_placed(&mut self,layer:u64,type_id:&str,schema:u32,payload:Value,resources:Vec<u64>,transform:Transform)->Result<u64>{
        if !transform.0.iter().all(|v|v.is_finite()){return Err("invalid transform".into());}
        if resources.iter().any(|id|!self.assets.contains_key(id)) {return Err("missing asset".into());}
        let target = self.layers.iter().find(|l| l.id == layer).ok_or("unknown layer")?;
        if target.locked || !target.visible { return Err("layer not editable".into()); }
        let id = self.allocate()?;
        Arc::make_mut(&mut self.objects).push(Object { id, layer, type_id: type_id.into(), schema, transform, payload:std::sync::Arc::new(payload), outline:None, construction:None, resources,attachment:None,geometry_bindings:BTreeMap::new(),intersection:None,region_source:None,path_source:None,geometry_unavailable:false,layout_base:None });
        Ok(id)
    }
    pub fn remove(&mut self, id: u64) -> Result<()> {
        self.remove_many(&BTreeSet::from([id]))
    }
    /// Determine the exact removal set before mutation. Path consumers and
    /// owned layout children follow their parent; geometry bindings are
    /// detached instead. Removing a consumer never removes its definition.
    pub(crate) fn removal_closure(&self,ids:&BTreeSet<u64>)->Result<BTreeSet<u64>>{
        if ids.is_empty(){return Ok(BTreeSet::new());}
        if self.objects.iter().filter(|o|ids.contains(&o.id)).count()!=ids.len(){return Err("unknown object".into());}
        let mut removed=ids.clone();
        // Collect descendant edges once; traversal cost does not depend on
        // whether parent and child appear in increasing paint order.
        let mut children:std::collections::HashMap<u64,Vec<u64>>=Default::default();
        for o in self.objects.iter(){
            if let Some(a)=&o.attachment{children.entry(a.parent).or_default().push(o.id);}
            if let Some(source)=o.path_source{children.entry(source).or_default().push(o.id);}
        }
        if !children.is_empty(){
            let mut pending:Vec<_>=ids.iter().copied().collect();
            while let Some(id)=pending.pop(){
                if let Some(descendants)=children.get(&id){
                    for &child in descendants{if removed.insert(child){pending.push(child);}}
                }
            }
        }
        if self.objects.iter().any(|o|!removed.contains(&o.id)&&o.intersection.as_ref().is_some_and(|r|r.curves.iter().any(|a|removed.contains(&a.object_id)))){
            return Err("construction has a dependent intersection; detach or remove that point first".into());
        }
        if self.objects.iter().any(|o|!removed.contains(&o.id)&&o.region_source.as_ref().is_some_and(|r|r.sources().any(|id|removed.contains(&id)))){
            return Err("construction has a dependent segment or area; detach or remove it first".into());
        }
        if self.objects.iter().any(|o|removed.contains(&o.id)&&self.layers.iter().any(|l|l.id==o.layer&&l.locked)){return Err("child layer locked".into());}
        Ok(removed)
    }
    /// Atomic bulk removal, including descendants. One scan/retain per batch.
    pub fn remove_many(&mut self,ids:&BTreeSet<u64>)->Result<()>{
        if ids.is_empty(){return Ok(());}
        let removed=self.removal_closure(ids)?;
        Arc::make_mut(&mut self.objects).retain(|o|!removed.contains(&o.id));
        self.prune_geometry_bindings();
        Ok(())
    }
    pub fn set_payload(&mut self,id:u64,payload:Value)->Result<()> {
        let i=self.editable_position(id)?;
        let object=&mut Arc::make_mut(&mut self.objects)[i];
        object.payload=std::sync::Arc::new(payload);Ok(())
    }
    /// Replace one object's payload with ordered fragments at the original
    /// stacking position. The first fragment retains the original identity.
    /// Splitting owned/associated content requires a provider-specific policy.
    pub fn replace_fragments(&mut self,id:u64,payloads:Vec<Value>)->Result<Vec<u64>>{
        let index=self.editable_position(id)?;
        if payloads.is_empty(){self.remove(id)?;return Ok(vec![]);}
        if payloads.len()==1{
            self.set_payload(id,payloads.into_iter().next().unwrap())?;
            return Ok(vec![id]);
        }
        let original=self.objects[index].clone();
        if original.attachment.is_some()||original.path_source.is_some()||original.has_geometry_dependencies()||self.objects.iter().any(|o|o.path_source==Some(id)||o.attachment.as_ref().is_some_and(|a|a.parent==id)||o.intersection.as_ref().is_some_and(|r|r.curves.iter().any(|a|a.object_id==id))||o.region_source.as_ref().is_some_and(|r|r.sources().any(|s|s==id))){
            return Err("splitting attached or associated content requires an explicit policy".into());
        }
        let extra=u64::try_from(payloads.len()-1)?;
        let next=self.next_id.checked_add(extra).ok_or("id exhausted")?;
        let mut ids=vec![id];
        let mut objects=Vec::with_capacity(payloads.len());
        for (i,payload) in payloads.into_iter().enumerate(){
            let mut object=original.clone();
            if i>0{object.id=self.next_id+(i-1) as u64;ids.push(object.id);}
            object.payload=Arc::new(payload);objects.push(object);
        }
        Arc::make_mut(&mut self.objects).splice(index..=index,objects);
        self.next_id=next;
        Ok(ids)
    }
    pub fn set_construction(&mut self,id:u64,method:Value)->Result<()>{
        let i=self.editable_position(id)?;
        let object=&mut Arc::make_mut(&mut self.objects)[i];
        object.construction=Some(method);Ok(())
    }
    pub fn set_outline(&mut self,id:u64,outline:OutlineStyle)->Result<()>{
        outline.validate()?;
        let i=self.editable_position(id)?;
        let object=&mut Arc::make_mut(&mut self.objects)[i];
        object.outline=Some(outline);Ok(())
    }
    pub fn set_transform(&mut self,id:u64,transform:Transform)->Result<()> {
        if !transform.0.iter().all(|v|v.is_finite()){return Err("invalid transform".into());}
        let i=self.editable_position(id)?;
        let object=&mut Arc::make_mut(&mut self.objects)[i];
        object.transform=transform;Ok(())
    }
    pub fn translate(&mut self,id:u64,delta:Point)->Result<()>{
        let t=self.object(id).ok_or("unknown object")?.transform;
        self.set_transform(id,t.then(Transform::translation(delta)))
    }
    pub fn validate(&self) -> Result<()> {
        self.measurement.validate()?;
        let ordered=self.objects.windows(2).all(|p|p[0].id<p[1].id);
        // In allocation order, adjacency proves uniqueness. Only metadata
        // IDs need a set; noncanonical imports retain the full check.
        let mut ids = std::collections::HashSet::with_capacity(self.layers.len()+self.assets.len()+if ordered{0}else{self.objects.len()});
        if self.layers.is_empty() { return Err("missing layers".into()); }
        for l in self.layers.iter() { if !ids.insert(l.id) || l.id >= self.next_id { return Err("invalid layer ID".into()); } }
        let layer_ids:std::collections::HashSet<_>=self.layers.iter().map(|l|l.id).collect();
        for (id,a) in self.assets.iter() {if !ids.insert(*id) || *id>=self.next_id || a.bytes.is_empty() || a.bytes.len()>128*1024*1024 || a.mime.is_empty(){return Err("invalid asset".into());}}
        for o in self.objects.iter() {
            if let Some(style)=&o.outline{style.validate()?;}
            if o.layout_base.is_some_and(|t|o.attachment.is_none()||!t.0.iter().all(|v|v.is_finite())){return Err("invalid intrinsic layout transform".into());}
            let unique=if ordered{!ids.contains(&o.id)}else{ids.insert(o.id)};
            if !layer_ids.contains(&o.layer) || !unique || o.id >= self.next_id || o.type_id.is_empty() || o.resources.iter().any(|id|!self.assets.contains_key(id)) || !o.transform.0.iter().all(|v| v.is_finite()) { return Err("invalid object envelope".into()); }
        }
        // Resolve each ownership chain only once, including chains shared
        // by many descendants. Iterative traversal handles deep imports.
        if self.objects.iter().any(|o|o.attachment.is_some()){
            let by_id:std::collections::HashMap<_,_>=self.objects.iter().map(|o|(o.id,o)).collect();
            let mut complete=std::collections::HashSet::new();
            let mut path=Vec::new();
            let mut visiting=std::collections::HashSet::new();
            for o in self.objects.iter().filter(|o|o.attachment.is_some()){
                if complete.contains(&o.id){continue;}
                path.clear();visiting.clear();
                let mut current=o;
                while !complete.contains(&current.id){
                    if !visiting.insert(current.id){return Err("invalid container ownership".into());}
                    path.push(current.id);
                    let Some(a)=&current.attachment else{break;};
                    if a.slot.is_empty(){return Err("invalid container ownership".into());}
                    current=by_id.get(&a.parent).copied().filter(|p|p.layer==current.layer).ok_or("missing container parent")?;
                }
                complete.extend(path.iter().copied());
            }
        }
        validate_geometry_bindings(self)?;
        Ok(())
    }
}

/// Deliberately closed graphics vocabulary; it describes output, not object types.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PathCommand { Move(Point), Line(Point), Cubic(Point, Point, Point), Close }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8);
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke { pub color: Color, pub width: f64, pub opacity: f64 }
#[derive(Clone, Debug, PartialEq)]
pub enum Primitive {
    /// Connected strip of cross sections, with continuous vertex coverage.
    /// The two edges share vertices between adjacent sections; no round
    /// caps or independent alpha compositing at interior sample boundaries.
    Ribbon { sections: Vec<RibbonSection>, color:Color },
    Path { commands: Vec<PathCommand>, fill: Option<Color>, stroke: Option<Stroke> },
    Image { asset:u64, rect:[f64;4] },
    /// Transient UI text, never part of object rendering or export.
    OverlayLabel {position:Point,text:String,size:f64,color:Color},
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct RibbonSection {pub left:Point,pub right:Point,pub opacity:f64}
impl RibbonSection{
    pub fn contour(sections:&[Self])->Vec<PathCommand>{
        let Some(first)=sections.first()else{return vec![];};
        let mut path=vec![PathCommand::Move(first.left)];
        path.extend(sections.iter().skip(1).map(|s|PathCommand::Line(s.left)));
        path.extend(sections.iter().rev().map(|s|PathCommand::Line(s.right)));
        path.push(PathCommand::Close);path
    }
}
/// Object codecs and rendering are supplied at composition time. No object enum.
pub trait ObjectType: Send + Sync {
    fn id(&self) -> &'static str;
    fn validate(&self, schema: u32, payload: &Value) -> Result<()>;
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()>;
    /// Optional renderer-neutral swept-contact material. Backends explicitly
    /// negotiate its use; ordinary rendering remains the portable fallback.
    fn contact_segments(&self,_schema:u32,_payload:&Value)->Result<Option<Vec<canvas_render::textured::Contact>>>{Ok(None)}
    /// Conservative local broad-phase extent, independent of paint expansion.
    fn paint_bounds(&self,_schema:u32,_payload:&Value)->Result<Option<[f64;4]>>{Ok(None)}
    fn geometry(&self) -> Option<&dyn GeometryProvider> { None }
    /// Object-specific semantic details for either a draft or committed payload.
    fn present(&self,_subject:PresentationSubject<'_>,_out:&mut Presentation)->Result<()>{Ok(())}
    /// Whether this provider represents construction-only content, not artwork.
    fn reference_only(&self)->bool{false}
    /// Optional editor-only reference geometry. Never part of document
    /// rendering, export, or ordinary paint hit tests.
    fn reference_paths(&self,_schema:u32,_payload:&Value)->Result<Option<Vec<Primitive>>>{Ok(None)}
    /// Exact finite source paths, independent of paint style. Default to
    /// contributed reference geometry; a provider can override when its
    /// defining geometry is not the same as its editor presentation.
    fn source_paths(&self,schema:u32,payload:&Value)->Result<Option<Vec<Vec<PathCommand>>>>{
        Ok(self.reference_paths(schema,payload)?.map(|paths|paths.into_iter().filter_map(|p|match p{
            Primitive::Path{commands,..}=>Some(commands),_=>None
        }).collect()))
    }
    /// Optional path-consuming representation. Paths arrive in receiver
    /// coordinates; only the provider determines how to paint them.
    fn apply_source_paths(&self,_schema:u32,_payload:&Value,_paths:&[Vec<PathCommand>])->Result<Option<Value>>{Ok(None)}
    /// A shape-owned appearance may consume the source's mathematical
    /// definition instead of paths. Return None to use the path contract.
    /// The receiver adopts the source placement for this representation.
    fn apply_source_geometry(&self,_schema:u32,_payload:&Value,_source_type:&str,_source_schema:u32,_source_payload:&Value)->Result<Option<Value>>{Ok(None)}
    /// Opt in only when the source exposes the same semantic anchors, curves
    /// and feature coordinates as this appearance, at the same placement.
    /// This lets spatial queries use one mathematical identity, without
    /// collapsing independently styled or geometrically different consumers.
    fn equivalent_geometry_source_type(&self)->Option<&'static str>{None}
    /// Translate an edit of this appearance's geometry into its source
    /// codec. None means this consumer has no reverse editing semantics.
    fn edit_source_geometry(&self,_schema:u32,_edited:&Value,_source_type:&str,_source_schema:u32,_source_payload:&Value)->Result<Option<Value>>{Ok(None)}
    fn editing(&self) -> Option<&dyn PayloadEditing> { None }
    fn container(&self)->Option<&dyn ContainerLayout>{None}
    fn controls(&self)->Option<&dyn ObjectControls>{None}
    fn erasable(&self)->bool{false}
    /// Request maximum-coverage compositing for compatible translucent paths.
    /// The renderer owns the composition; document objects remain independent.
    fn uniform_coverage(&self,_schema:u32,_payload:&Value)->bool{false}
    /// Remap references inside opaque payloads when moving a fragment to a
    /// different document. Resource-free objects need no special behavior.
    fn remap_assets(&self,_schema:u32,payload:&Value,ids:&BTreeMap<u64,u64>)->Result<Value>{
        if ids.iter().any(|(a,b)|a!=b){return Err("object provider cannot remap assets".into());}
        Ok(payload.clone())
    }
    fn print_region(&self, _schema:u32, _payload:&Value)->Result<Option<[f64;4]>> {Ok(None)}
    /// Optional local region with an independent physical calibration.
    fn measurement_region(&self,_schema:u32,_payload:&Value)->Result<Option<MeasurementRegion>>{Ok(None)}
}
mod changes;
pub use changes::*;
mod spatial;
mod interaction;
pub use interaction::*;
mod scenario;
pub use scenario::*;
mod geometry;
pub use geometry::*;
mod curve_primitives;
pub use curve_primitives::*;
mod implicit;
pub use implicit::*;
mod mathematical_views;
pub use mathematical_views::*;
mod region_selection;
pub use region_selection::*;
mod arrangement;
pub use arrangement::*;
/// Shared native geometry vocabulary for plugins; document DTOs remain stable.
pub use kurbo;
mod construction;
pub use construction::*;
mod selection_frame;
pub use selection_frame::{convex_hull,paint_hull,enclosing_frame};
mod presentation;
pub use presentation::*;
mod parameters;
pub use parameters::*;
mod brush;
pub use brush::*;
mod sequence;
pub use sequence::*;
mod layout;
pub use layout::*;
mod clipboard;
pub use clipboard::*;
fn render_object(provider:&dyn ObjectType,o:&Object,out:&mut Vec<Primitive>)->Result<()>{
    if o.geometry_unavailable{return Ok(());}
    let start=out.len();
    provider.render(o.schema,&o.payload,out)?;
    if out[start..].iter().any(|p|matches!(p,Primitive::OverlayLabel{..})){return Err("overlay labels are not document content".into());}
    if let Some(style)=&o.outline{style.apply(&mut out[start..]);}
    Ok(())
}

/// Canvas-specific typed contributions, using the standalone Phenix registry.
use phenix_plugin::{Contribution, ContributionHandle, PluginSet};

pub struct ObjectContribution(pub Box<dyn ObjectType>);
impl Contribution for ObjectContribution {
    const KIND: &'static str = "canvas.object";
    fn id(&self) -> &str { self.0.id() }
}
pub struct ToolContribution(pub Box<dyn Tool>);
impl Contribution for ToolContribution {
    const KIND: &'static str = "canvas.tool";
    fn id(&self) -> &str { self.0.id() }
}
/// Workspaces are data, not a tool activation or a document type. Built-in
/// and user-authored configurations have the same representation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub label: String,
    pub tools: Vec<String>,
}
impl Contribution for Workspace {
    const KIND: &'static str = "canvas.workspace";
    fn id(&self) -> &str { &self.id }
}
impl Workspace {
    pub fn new(id: &str, label: &str, tools: &[&str]) -> Self {
        Self { id: id.into(), label: label.into(), tools: tools.iter().map(|id| (*id).into()).collect() }
    }
    /// Ordered, deduplicated union; absent tools are ignored at resolution.
    pub fn compose<'a>(workspaces: impl IntoIterator<Item = &'a Workspace>) -> Vec<&'a str> {
        let mut seen = BTreeSet::new();
        workspaces.into_iter().flat_map(|w| w.tools.iter().map(String::as_str)).filter(|id| seen.insert(*id)).collect()
    }
}

/// Resolved domain index over leased contributions. Plugin registration, ownership,
/// and lifecycle are exclusively handled by phenix-plugin.
#[derive(Default)]
pub struct Contributions {
    // Drop cached plugin-owned mathematical views before provider leases.
    mathematical_cache:std::sync::Mutex<mathematical_views::RepresentationCache>,
    intersection_solvers:Vec<ContributionHandle<IntersectionContribution>>,
    mathematical_conversions:Vec<ContributionHandle<ConversionContribution>>,
    objects: BTreeMap<String, ContributionHandle<ObjectContribution>>,
    tools: BTreeMap<String, ContributionHandle<ToolContribution>>,
    workspaces: BTreeMap<String, ContributionHandle<Workspace>>,
    hit_bounds:std::sync::Mutex<BTreeMap<u64,(Object,Option<[f64;4]>)>>,
    geometry_cache:std::sync::Mutex<GeometryCache>,
    selection_hulls:std::sync::Mutex<selection_frame::HullCache>,
}
// Derived local render geometry is disposable. The object payload remains
// authoritative, and transformed placements can share the same local paths.
const GEOMETRY_CACHE_BUDGET:usize=32*1024*1024;
const GEOMETRY_CACHE_ENTRIES:usize=1024;
struct CachedGeometry{object:Object,paths:std::sync::Arc<Vec<Primitive>>}
struct GeometryCache{storage:canvas_render::cache::Cache<u64,CachedGeometry>}
impl Default for GeometryCache{
    fn default()->Self{Self{storage:canvas_render::cache::Cache::with_limits(GEOMETRY_CACHE_BUDGET,GEOMETRY_CACHE_ENTRIES)}}
}
impl GeometryCache{
    fn get(&mut self,o:&Object)->Option<std::sync::Arc<Vec<Primitive>>>{
        let entry=self.storage.get(&o.id)?;
        entry.object.same_geometry(o).then(||entry.paths.clone())
    }
    fn remove(&mut self,id:u64){self.storage.remove(&id);}
    fn insert(&mut self,o:&Object,paths:std::sync::Arc<Vec<Primitive>>){
        self.remove(o.id);
        let bytes=paths.capacity().saturating_mul(std::mem::size_of::<Primitive>()).saturating_add(
            paths.iter().map(|p|match p{Primitive::Path{commands,..}=>commands.capacity().saturating_mul(std::mem::size_of::<PathCommand>()),Primitive::Ribbon{sections,..}=>sections.capacity().saturating_mul(std::mem::size_of::<RibbonSection>()),_=>0}).fold(0usize,usize::saturating_add));
        self.storage.put(o.id,CachedGeometry{object:o.clone(),paths},bytes.saturating_add(std::mem::size_of::<CachedGeometry>()));
    }
}

impl Contributions {
    // Capture the exact leased provider set, without sharing mutable derived
    // caches between a detached preview and the live document.
    fn detached(&self)->Self{
        Self{
            intersection_solvers:self.intersection_solvers.clone(),
            mathematical_conversions:self.mathematical_conversions.clone(),
            objects:self.objects.clone(),tools:self.tools.clone(),
            workspaces:self.workspaces.clone(),
            ..Self::default()
        }
    }
    pub fn resolve(set: &PluginSet) -> Result<Self> {
        let mut result = Self::default();
        for snapshot in set.snapshots() {
            for (_, kind, id) in snapshot.keys() {
                match kind {
                    ObjectContribution::KIND => {
                        let handle = snapshot.get::<ObjectContribution>(id).ok_or("invalid object contribution")?;
                        if result.objects.insert(id.into(), handle).is_some() { return Err(format!("ambiguous object type {id}").into()); }
                    }
                    ToolContribution::KIND => {
                        let handle = snapshot.get::<ToolContribution>(id).ok_or("invalid tool contribution")?;
                        if result.tools.insert(id.into(), handle).is_some() { return Err(format!("ambiguous tool {id}").into()); }
                    }
                    ConversionContribution::KIND => {
                        let handle=snapshot.get::<ConversionContribution>(id).ok_or("invalid mathematical conversion")?;
                        if result.mathematical_conversions.iter().any(|s|s.id()==id){return Err(format!("ambiguous mathematical conversion {id}").into());}
                        result.mathematical_conversions.push(handle);
                    }
                    IntersectionContribution::KIND => {
                        let handle=snapshot.get::<IntersectionContribution>(id).ok_or("invalid intersection strategy")?;
                        if result.intersection_solvers.iter().any(|s|s.id()==id){return Err(format!("ambiguous intersection strategy {id}").into());}
                        result.intersection_solvers.push(handle);
                    }
                    Workspace::KIND => {
                        let handle = snapshot.get::<Workspace>(id).ok_or("invalid workspace contribution")?;
                        if result.workspaces.insert(id.into(), handle).is_some() { return Err(format!("ambiguous workspace {id}").into()); }
                    }
                    _ => {}
                }
            }
        }
        result.mathematical_conversions.sort_by(|a,b|b.priority().cmp(&a.priority()).then_with(||a.id().cmp(b.id())));
        result.intersection_solvers.sort_by(|a,b|b.priority().cmp(&a.priority()).then_with(||a.id().cmp(b.id())));
        Ok(result)
    }
    fn mathematical_views(&self,object:&Object,index:usize,curve:&dyn Curve)->Arc<RepresentationSet>{
        if let Ok(mut cache)=self.mathematical_cache.lock(){if let Some(v)=cache.get(object,index){return v;}}
        // Do not execute contributed code while holding the cache lock.
        let views=Arc::new(RepresentationSet::build(curve,object.transform,&self.mathematical_conversions));
        if let Ok(mut cache)=self.mathematical_cache.lock(){cache.put(object,index,views.clone());}
        views
    }
    /// Restrict the resolved application tool surface without removing object
    /// providers required to open existing documents. The composition owner,
    /// not core or the renderer, decides which contributions to enable.
    pub fn restrict_tools(mut self, enabled:impl Fn(&str)->bool)->Self{
        self.tools.retain(|id,_|enabled(id));
        self.workspaces.retain(|_,w|w.tools.iter().any(|id|self.tools.contains_key(id)));
        self
    }
    pub fn tool_ids(&self) -> impl Iterator<Item = &str> { self.tools.keys().map(String::as_str) }
    pub fn object_ids(&self) -> impl Iterator<Item = &str> { self.objects.keys().map(String::as_str) }
    pub fn workspaces(&self) -> impl Iterator<Item = &Workspace> { self.workspaces.values().map(|w| &**w) }
    pub fn workspace_tools<'a>(&self, workspaces: impl IntoIterator<Item = &'a Workspace>) -> Vec<&'a str> {
        Workspace::compose(workspaces).into_iter().filter(|id| self.tools.contains_key(*id)).collect()
    }
    pub fn tools(&self) -> impl Iterator<Item = &dyn Tool> { self.tools.values().map(|t| t.0.as_ref()) }
    pub fn gesture(&self, id: &str) -> Option<&dyn GestureTool> { self.tools.get(id)?.0.gesture() }
    pub fn uniform_coverage(&self,o:&Object)->bool{
        self.objects.get(&o.type_id).is_some_and(|p|p.0.uniform_coverage(o.schema,&o.payload))
    }
    pub fn contact_segments(&self,o:&Object)->Result<Option<Vec<canvas_render::textured::Contact>>>{
        if o.outline.is_some()||o.geometry_unavailable{return Ok(None);}
        match self.objects.get(&o.type_id){Some(p)=>p.0.contact_segments(o.schema,&o.payload),None=>Ok(None)}
    }
    fn object_paths(&self,o:&Object)->Result<Option<std::sync::Arc<Vec<Primitive>>>>{
        if o.geometry_unavailable{return Ok(None);}
        if let Some(paths)=self.geometry_cache.lock().map_err(|_|"geometry cache poisoned")?.get(o){return Ok(Some(paths));}
        let Some(provider)=self.objects.get(&o.type_id)else{return Ok(None);};
        let mut paths=vec![];render_object(provider.0.as_ref(),o,&mut paths)?;
        let paths=std::sync::Arc::new(paths);
        self.geometry_cache.lock().map_err(|_|"geometry cache poisoned")?.insert(o,paths.clone());
        Ok(Some(paths))
    }
    fn selection_hull(&self,o:&Object)->Result<std::sync::Arc<Vec<Point>>>{
        if o.geometry_unavailable{return Ok(Arc::new(vec![]));}
        if let Some(hull)=self.selection_hulls.lock().map_err(|_|"selection hull cache poisoned")?.get(o){return Ok(hull);}
        let mut hull=self.object_paths(o)?.map_or_else(Vec::new,|p|paint_hull(&p));
        if hull.is_empty(){
            if let Some(paths)=self.objects.get(&o.type_id).map(|p|p.0.reference_paths(o.schema,&o.payload)).transpose()?.flatten(){hull=paint_hull(&paths);}
        }
        let hull=std::sync::Arc::new(hull);
        self.selection_hulls.lock().map_err(|_|"selection hull cache poisoned")?.put(o,hull.clone());
        Ok(hull)
    }
    fn remember_hit_bounds(&self,o:&Object,paths:&[Primitive])->Result<()>{
        let bounds=interaction::conservative_bounds(paths,o.transform);
        self.hit_bounds.lock().map_err(|_|"bounds cache poisoned")?.insert(o.id,(o.clone(),bounds));
        Ok(())
    }
    fn hit_bounds(&self,o:&Object)->Result<Option<[f64;4]>>{
        if o.geometry_unavailable{return Ok(None);}
        if let Some((_,bounds))=self.hit_bounds.lock().map_err(|_|"bounds cache poisoned")?.get(&o.id).filter(|(p,_)|p.same_render(o)){
            return Ok(*bounds);
        }
        let local=if o.outline.is_none(){match self.objects.get(&o.type_id){Some(p)=>p.0.paint_bounds(o.schema,&o.payload)?,None=>None}}else{None};
        let bounds=if let Some([l,t,r,b])=local{
            let corners=[Point::new(l,t),Point::new(r,t),Point::new(l,b),Point::new(r,b)].map(|p|o.transform.apply(p));
            Some(corners.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)]))
        }else{
            let Some(paths)=self.object_paths(o)?else{return Ok(None);};
            interaction::conservative_bounds(&paths,o.transform)
        };
        self.hit_bounds.lock().map_err(|_|"bounds cache poisoned")?.insert(o.id,(o.clone(),bounds));
        Ok(bounds)
    }
    fn invalidate_changes(&self,changes:&DocumentChanges){
        if let Ok(mut cache)=self.mathematical_cache.lock(){
            for (id,change) in &changes.objects{
                if match (&change.before,&change.after){(Some(a),Some(b))=>!a.same_geometry(b)||a.transform!=b.transform,_=>true}{cache.remove_object(*id);}
            }
        }
        if let Ok(mut cache)=self.hit_bounds.lock(){
            for (id,change) in &changes.objects{if change.render_changed(){cache.remove(id);}}
        }
        if let Ok(mut cache)=self.geometry_cache.lock(){
            for (id,change) in &changes.objects{
                if match (&change.before,&change.after){(Some(a),Some(b))=>!a.same_geometry(b),_=>true}{cache.remove(*id);}
            }
        }
        if let Ok(mut cache)=self.selection_hulls.lock(){
            for (id,change) in &changes.objects{
                if match (&change.before,&change.after){(Some(a),Some(b))=>!a.same_geometry(b),_=>true}{cache.remove(*id);}
            }
        }
    }
    fn validate_known(&self, doc: &Document) -> Result<()> {self.validate_changes(doc,None)}
    fn validate_changes(&self,doc:&Document,previous:Option<&Document>)->Result<()>{
        if previous.is_some_and(|p|doc.next_id>=p.next_id&&Arc::ptr_eq(&p.objects,&doc.objects)&&Arc::ptr_eq(&p.layers,&doc.layers)&&Arc::ptr_eq(&p.assets,&doc.assets)){
            return doc.measurement.validate();
        }
        doc.validate()?;
        if previous.is_some_and(|p|Arc::ptr_eq(&p.objects,&doc.objects)){return Ok(());}
        // Most edits retain object order, including appending a stroke or
        // editing an existing payload. Compare by position until the first
        // displaced ID; build a lookup only for actual structural edits.
        let prior=previous.map_or(&[][..],Document::objects);
        let prefix=prior.iter().zip(doc.objects()).take_while(|(a,b)|a.id==b.id).count();
        let displaced=if prefix<prior.len()&&prefix<doc.objects().len(){
            prior[prefix..].iter().map(|o|(o.id,o)).collect::<std::collections::HashMap<_,_>>()
        }else{std::collections::HashMap::new()};
        for (index,o) in doc.objects().iter().enumerate(){
            let before=if index<prefix{Some(&prior[index])}else{displaced.get(&o.id).copied()};
            if before.is_some_and(|p|p.type_id==o.type_id&&p.schema==o.schema&&std::sync::Arc::ptr_eq(&p.payload,&o.payload)){continue;}
            if let Some(provider)=self.objects.get(o.type_id.as_str()){provider.0.validate(o.schema,&o.payload)?;}
        }
        validate_attachments(self,doc)?;
        Ok(())
    }
}

/// Bound retained reversible edits; the current document stays authoritative.
const HISTORY_LIMIT:usize=64;
pub struct Editor { last_changes:Option<std::sync::Arc<DocumentChanges>>, spatial:spatial::SpatialCaches, document_revision:u64, profile:InteractionProfile, input_precision:f64, screen_extent:[f64;2], document: Document, contributions: Contributions, undo: Vec<std::sync::Arc<DocumentChanges>>, redo: Vec<std::sync::Arc<DocumentChanges>>, view: Viewport, selection: BTreeSet<u64>, active_layer:u64, settings:BTreeMap<String,Value>, focus:Option<Attachment>, control_state:BTreeMap<u64,Value>, selection_pivot:Option<SelectionPivot>, requested_tool:Option<String>,clipboard:Option<ClipboardFragment> }
/// Immutable read context for asynchronous parameter illustration work.
/// Document clones retain persistent data, provider leases pin the exact
/// plugin revision, and all derived caches are private to the snapshot.
pub struct ParameterPreviewSnapshot{editor:Editor}
/// Outcome for hosts which can avoid rebuilding an unaffected scene.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ParameterUpdate{pub changed:bool,pub refresh_scene:bool,pub document_changed:bool}
impl ParameterPreviewSnapshot{
    pub fn parameter_sweeps(&self,requests:&[SweepRequest])->Vec<Result<Option<ParameterSweep>>>{
        self.editor.parameter_sweeps(requests)
    }
    pub fn asset_bytes(&self,id:u64)->Option<&[u8]>{
        self.editor.document.asset(id).map(|a|a.bytes.as_ref())
    }
}
impl Editor {
    pub fn parameter_preview_snapshot(&self)->ParameterPreviewSnapshot{
        ParameterPreviewSnapshot{editor:Self{
            last_changes:None,spatial:spatial::SpatialCaches::default(),
            document_revision:self.document_revision,profile:self.profile,
            input_precision:self.input_precision,screen_extent:self.screen_extent,
            document:self.document.clone(),contributions:self.contributions.detached(),
            undo:vec![],redo:vec![],view:self.view,selection:self.selection.clone(),
            active_layer:self.active_layer,settings:self.settings.clone(),focus:self.focus.clone(),
            control_state:self.control_state.clone(),selection_pivot:self.selection_pivot.clone(),
            requested_tool:None,clipboard:self.clipboard.clone(),
        }}
    }
    pub fn new(document: Document, contributions: Contributions) -> Result<Self> {
        contributions.validate_known(&document)?;
        let active_layer=document.layers().iter().rev().find(|l|l.visible&&!l.locked).unwrap_or(&document.layers()[0]).id;
        Ok(Self { last_changes:None,spatial:spatial::SpatialCaches::default(),document_revision:0, profile:InteractionProfile::default(), input_precision:1., screen_extent:[1280.,800.], document, contributions, undo: vec![], redo: vec![], view: Viewport::default(), selection: BTreeSet::new(), active_layer,settings:BTreeMap::new(),focus:None,control_state:BTreeMap::new(),selection_pivot:None,requested_tool:None,clipboard:None })
    }
    pub fn document(&self) -> &Document { &self.document }
    /// Runtime-only revision; changes on every successful document mutation,
    /// including undo/redo, but not on view, selection or tool settings.
    pub fn document_revision(&self)->u64{self.document_revision}
    pub fn last_changes(&self)->Option<&DocumentChanges>{self.last_changes.as_deref()}
    fn record_changes(&mut self,changes:std::sync::Arc<DocumentChanges>){
        self.document_revision=changes.to_revision;
        self.contributions.invalidate_changes(&changes);
        self.spatial.update(&self.document,&self.contributions,&changes);
        self.last_changes=Some(changes);
    }
    pub fn contributions(&self) -> &Contributions { &self.contributions }
    pub fn view(&self) -> Viewport { self.view }
    pub fn interaction_profile(&self)->InteractionProfile{self.profile}
    /// Do not change capture policy in the middle of a multi-stage draft.
    /// No document revision, undo entry or tool setting is changed.
    pub fn set_interaction_profile(&mut self,profile:InteractionProfile)->Result<()>{
        if self.profile==profile{return Ok(());}
        for id in self.settings.keys(){
            if let Some(tool)=self.contributions.tools.get(id){
                if tool.0.interaction_status(&self.read(id))?.is_some_and(|status|status.pending){
                    return Err("finish or cancel the pending tool gesture before changing profile".into());
                }
            }
        }
        self.profile=profile;Ok(())
    }
    /// Screen-space control hit precision, not a change to geometry or ink.
    pub fn set_input_precision(&mut self,factor:f64)->Result<()>{
        if !factor.is_finite()||!(1. ..=2.).contains(&factor){return Err("invalid input precision factor".into());}
        self.input_precision=factor;Ok(())
    }
    /// Host-provided logical canvas size; presentation-only, not document state.
    pub fn set_screen_extent(&mut self,width:f64,height:f64)->Result<()>{
        if !width.is_finite()||!height.is_finite()||width<=0.||height<=0.{return Err("invalid screen extent".into());}
        self.screen_extent=[width,height];Ok(())
    }
    pub fn selection(&self) -> &BTreeSet<u64> { &self.selection }
    pub fn set_view(&mut self, view: Viewport) -> Result<()> { view.validate()?; self.view=view; Ok(()) }
    pub fn active_layer(&self)->u64 {self.active_layer}
    /// Read-only tool context, also available for host queries and diagnostics.
    pub fn read(&self,id:&str) -> ToolRead<'_> { ToolRead { profile:self.profile,spatial:Some(&self.spatial),input_precision:self.input_precision,screen_extent:self.screen_extent, document: &self.document, contributions: &self.contributions, view: self.view, selection: &self.selection, active_layer:self.active_layer,settings:self.settings.get(id).unwrap_or(&Value::Null),focus:self.focus.as_ref(),control_state:&self.control_state,selection_pivot:self.selection_pivot.as_ref(),clipboard:self.clipboard.as_ref() } }
    pub fn parameter_sweep(&self,id:&str,key:&str,values:&Value,viewport:SweepViewport)->Result<Option<ParameterSweep>>{
        viewport.validate()?;
        // Settings illustrations have their own reference camera, not the
        // document camera. Plugins still receive the requested widget extent.
        let mut context=self.read(id);
        context.view=Viewport::default();
        context.screen_extent=[viewport.width,viewport.height];
        self.contributions.tools.get(id).ok_or("unknown tool")?.0.parameter_sweep(&context,key,values,viewport)
    }
    /// Independent read-only requests share the editor revision. Bound
    /// worker count and preserve ordering; one unsupported property or
    /// failed plugin must not invalidate the other previews.
    pub fn parameter_sweeps(&self,requests:&[SweepRequest])->Vec<Result<Option<ParameterSweep>>>{
        let workers=std::thread::available_parallelism().map_or(1,|n|n.get()).min(4).min(requests.len());
        let run=|request:&SweepRequest|self.parameter_sweep(&request.tool,&request.key,&request.values,request.viewport);
        if workers<=1{return requests.iter().map(run).collect();}
        std::thread::scope(|scope|{
            let jobs:Vec<_>=requests.chunks(requests.len().div_ceil(workers)).map(|chunk|{
                (chunk.len(),scope.spawn(move ||chunk.iter().map(run).collect::<Vec<_>>()))
            }).collect();
            jobs.into_iter().flat_map(|(len,job)|job.join().unwrap_or_else(|_|(0..len).map(|_|Err("preview worker panicked".into())).collect())).collect()
        })
    }
    pub fn parameter_panel(&self,id:&str)->Result<Option<ParameterPanel>>{
        self.contributions.tools.get(id).ok_or("unknown tool")?.0.parameter_panel(&self.read(id))
    }
    pub fn radial_panel(&self,id:&str,panel:Option<&ParameterPanel>)->Result<Option<RadialPanel>>{
        let tool=&self.contributions.tools.get(id).ok_or("unknown tool")?.0;
        let layout=tool.radial_layout(&self.read(id));
        if matches!(&layout,RadialLayout::Disabled){return Ok(None);}
        let mut radial=match panel{Some(panel)=>layout.resolve(panel)?,None=>None};
        // Every registered gesture tool is reachable through the same tree
        // as the dock. Ungrouped tools are singleton groups; command/file
        // actions are not mistaken for selectable gesture tools.
        let mut groups:BTreeMap<String,RadialGroup>=BTreeMap::new();
        for t in self.contributions.tools().filter(|t|t.gesture().is_some()&&t.file_input().is_none()){
            let (key,label)=match t.group(){
                Some(g)=>(format!("group:{}",g.id),g.label),
                None=>(format!("tool:{}",t.id()),t.label()),
            };
            let entry=groups.entry(key.clone()).or_insert_with(||RadialGroup{id:key,label,icon:t.icon(),members:vec![]});
            entry.members.push(RadialVariant{id:t.id(),label:t.label(),icon:t.icon()});
        }
        if tool.gesture().is_some()&&!groups.is_empty(){
            radial.get_or_insert_with(RadialPanel::empty).groups=groups.into_values().collect();
        }
        Ok(radial)
    }
    pub fn row_panel(&self,id:&str)->Result<Option<RowPanel>>{
        self.contributions.tools.get(id).ok_or("unknown tool")?.0.row_panel(&self.read(id))
    }
    pub fn take_requested_tool(&mut self)->Option<String>{self.requested_tool.take()}
    pub fn clipboard(&self)->Option<&ClipboardFragment>{self.clipboard.as_ref()}
    pub fn set_clipboard(&mut self,value:Option<ClipboardFragment>){self.clipboard=value;}
    pub fn context_menu(&self,id:&str,screen:Point)->Result<Option<ToolMenu>>{
        if !screen.x.is_finite()||!screen.y.is_finite(){return Err("invalid context point".into());}
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(None);};
        if self.control_at(id,self.view.to_document(screen))?.is_some(){return Ok(None);}
        tool.0.context_menu(&self.read(id),self.view.to_document(screen))
    }
    /// Resolve a hold to its contributing tool, independently of the
    /// active tool. Local menus have precedence; global providers opt in.
    pub fn routed_context_menu(&self,id:&str,screen:Point,global:bool)->Result<Option<RoutedMenu>>{
        if !screen.x.is_finite()||!screen.y.is_finite(){return Err("invalid context point".into());}
        if self.control_hit(id,screen)?{return Ok(None);}
        if let Some(menu)=self.context_menu(id,screen)?.filter(|m|!m.choices.is_empty()){
            return Ok(Some(RoutedMenu{sections:vec![ContextSection{tool:id.into(),menu}]}));
        }
        let mut sections=vec![];
        if global{
            for tool in self.contributions.tools().filter(|t|t.id()!=id&&t.global_context_menu()){
                if let Some(menu)=self.context_menu(tool.id(),screen)?.filter(|m|!m.choices.is_empty()){
                    sections.push(ContextSection{tool:tool.id().into(),menu});
                }
            }
        }
        Ok((!sections.is_empty()).then_some(RoutedMenu{sections}))
    }
    pub fn menu(&self,id:&str)->Result<Option<ToolMenu>>{
        self.contributions.tools.get(id).ok_or("unknown tool")?.0.menu(&self.read(id))
    }
    pub fn print_regions(&self)->Result<Vec<[f64;4]>>{
        let mut regions=vec![];
        for layer in self.document.layers().iter().filter(|l|l.visible){
            for object in self.document.objects().iter().filter(|o|o.layer==layer.id){
                if let Some(provider)=self.contributions.objects.get(object.type_id.as_str()){
                    if let Some([x,y,w,h])=provider.0.print_region(object.schema,&object.payload)?{
                        let corners=[Point::new(x,y),Point::new(x+w,y),Point::new(x,y+h),Point::new(x+w,y+h)].map(|p|object.transform.apply(p));
                        let minx=corners.iter().map(|p|p.x).fold(f64::INFINITY,f64::min);
                        let miny=corners.iter().map(|p|p.y).fold(f64::INFINITY,f64::min);
                        let maxx=corners.iter().map(|p|p.x).fold(f64::NEG_INFINITY,f64::max);
                        let maxy=corners.iter().map(|p|p.y).fold(f64::NEG_INFINITY,f64::max);
                        let rect=[minx,miny,maxx-minx,maxy-miny];
                        if rect.iter().all(|v|v.is_finite())&&rect[2]>0.&&rect[3]>0.{regions.push(rect);}
                    }
                }
            }
        }
        Ok(regions)
    }
    fn reconcile_layer(&mut self) {
        if !self.document.layers().iter().any(|l|l.id==self.active_layer&&l.visible&&!l.locked) {
            if let Some(l)=self.document.layers().iter().rev().find(|l|l.visible&&!l.locked){self.active_layer=l.id;}
        }
    }
    pub fn update_parameter(&mut self,id:&str,key:&str,value:Value)->Result<ParameterUpdate>{
        let tool=self.contributions.tools.get(id).ok_or("unknown tool")?;
        let read=self.read(id);
        let panel=tool.0.parameter_panel(&read)?.ok_or("tool has no parameter panel")?;
        if !panel.values.as_object().is_some_and(|v|v.contains_key(key)){return Err("unknown tool parameter".into());}
        let mut edits=serde_json::Map::new();edits.insert(key.to_owned(),value);
        let patch=Value::Object(edits);
        if let Some(edit)=tool.0.parameter_settings_edit(&read,&patch)?{
            let changed=&edit.settings!=read.settings;
            if changed{
                if edit.settings.is_null(){self.settings.remove(id);}
                else{self.settings.insert(id.into(),edit.settings);}
            }
            return Ok(ParameterUpdate{changed,refresh_scene:changed&&edit.refresh_scene,document_changed:false});
        }
        let document_changed=self.apply(id,self.active_layer,serde_json::json!({"settings":patch}))?;
        Ok(ParameterUpdate{changed:true,refresh_scene:true,document_changed})
    }
    pub fn apply(&mut self, id: &str, layer: u64, input: Value) -> Result<bool> {
        let edit_selection=self.contributions.tools.get(id).is_some_and(|t|t.0.edit_selection_after_action());
        let before_selection=edit_selection.then(||self.selection.clone());
        let changed=self.apply_transaction(id,layer,None,|tool,ctx|tool.apply(ctx,input))?;
        if edit_selection&&!self.selection.is_empty()&&(changed||before_selection.as_ref().is_some_and(|before|before!=&self.selection)){
            self.requested_tool=self.contributions.tools().find(|t|t.selection_editor()&&t.gesture().is_some()).map(|t|t.id().to_owned());
        }
        Ok(changed)
    }
    fn apply_transaction(&mut self,id:&str,layer:u64,origin:Option<Point>,edit:impl FnOnce(&dyn Tool,&mut ToolContext<'_>)->Result<()>)->Result<bool>{
        let tool = self.contributions.tools.get(id).ok_or("unknown tool")?;
        let mut next = self.document.clone();
        let mut view = self.view;
        let mut selection = self.selection.clone();
        let mut active_layer=self.active_layer;
        let mut settings=self.settings.get(id).cloned().unwrap_or(Value::Null);
        let mut focus=self.focus.clone();
        let mut control_state=self.control_state.clone();
        let mut clipboard=self.clipboard.clone();
        edit(tool.0.as_ref(),&mut ToolContext { profile:self.profile,input_precision:self.input_precision,screen_extent:self.screen_extent, document: &mut next, contributions: &self.contributions, layer, view: &mut view, selection: &mut selection, active_layer:&mut active_layer,settings:&mut settings,focus:&mut focus,control_state:&mut control_state,selection_pivot:self.selection_pivot.as_ref(),clipboard:&mut clipboard })?;
        // Pure viewport/selection/settings operations do not change the
        // already-validated document. Avoid attachment scans, envelope
        // validation and provider lookups in these frequent transactions.
        let document_changed=!next.same_snapshot(&self.document);
        if document_changed{
            reconcile_layout(&self.contributions,&self.document,&mut next,origin,layer)?;
            reconcile_geometry_bindings(&self.contributions,&self.document,&mut next)?;
            self.contributions.validate_changes(&next,Some(&self.document))?;
        }
        view.validate()?;
        selection.retain(|id| next.editable_object(*id).is_some());
        let changed = document_changed && !next.same_snapshot(&self.document);
        if changed {
            let changes=std::sync::Arc::new(DocumentChanges::between(&self.document,&next,self.document_revision,self.document_revision.wrapping_add(1)));
            self.document=next;
            self.record_changes(changes.clone());
            self.undo.push(changes);
            if self.undo.len()>HISTORY_LIMIT {self.undo.remove(0);}
            self.redo.clear();
        }
        self.view = view;
        if self.selection!=selection{self.selection_pivot=None;}
        self.selection = selection;
        self.focus=focus.filter(|f|self.selection.contains(&f.parent)&&self.document.object(f.parent).is_some());
        control_state.retain(|id,_|self.selection.contains(id));
        self.control_state=control_state;
        self.clipboard=clipboard;
        self.active_layer=active_layer;
        if settings.is_null(){self.settings.remove(id);}else{self.settings.insert(id.into(),settings);}
        self.reconcile_layer();
        Ok(changed)
    }
    pub fn validate_gesture_settings(&self,id:&str,patch:&Value)->Result<()>{
        if patch.is_null(){return Ok(());}
        if !patch.is_object(){return Err("invalid temporary gesture settings".into());}
        let tool=self.contributions.tools.get(id).ok_or("unknown tool")?;
        tool.0.validate_gesture_settings(&self.read(id),patch)
    }
    /// Scope invocation parameters across preview or commit, restoring the
    /// original values even on error or unwind. Unrelated tool state changes
    /// survive; a gesture cannot persist edits to the overridden keys.
    pub fn with_gesture_settings<T>(&mut self,id:&str,patch:&Value,run:impl FnOnce(&mut Self)->Result<T>)->Result<T>{
        if patch.is_null(){return run(self);}
        self.validate_gesture_settings(id,patch)?;
        let patch=patch.as_object().ok_or("invalid temporary gesture settings")?;
        if patch.is_empty(){return run(self);}
        let original=self.settings.get(id).cloned();
        if original.as_ref().is_some_and(|v|!v.is_object()){return Err("temporary settings require a flat object".into());}
        let mut effective=original.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
        effective.extend(patch.clone());
        self.settings.insert(id.into(),Value::Object(effective));
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||run(self)));
        let mut after=self.settings.remove(id).and_then(|v|v.as_object().cloned()).unwrap_or_default();
        for key in patch.keys(){
            if let Some(value)=original.as_ref().and_then(|v|v.get(key)){after.insert(key.clone(),value.clone());}
            else{after.remove(key);}
        }
        if !after.is_empty()||original.is_some(){self.settings.insert(id.into(),Value::Object(after));}
        match result{Ok(r)=>r,Err(p)=>std::panic::resume_unwind(p)}
    }
    pub fn apply_gesture(&mut self,id:&str,layer:u64,samples:&[PointerSample])->Result<bool>{self.apply_gesture_incremental(id,layer,samples,None)}
    /// Previous preview state is valid only for the exact prefix of the
    /// current gesture and an unchanged document/viewport.
    pub fn apply_gesture_incremental(&mut self,id:&str,layer:u64,samples:&[PointerSample],previous:Option<&PreviewHistory>)->Result<bool>{
        let (a,b)=gesture_points(samples,&self.read(id))?;
        if let Some(pivot)=self.pivot_drag(id,a,b)?{
            self.selection_pivot=Some(pivot);
            return Ok(false);
        }
        if let Some(hit)=self.control_at(id,a)?{
            let command=hit.command(a,b,self.view);
            if let Some(command)=command{
                return self.apply_transaction(id,layer,None,|_,ctx|apply_control(ctx,&hit,command));
            }
            return Ok(false);
        }
        let Some(input) = self.contributions.gesture(id).ok_or("unknown gesture tool")?.commit_input(samples,&self.read(id),previous)? else{return Ok(false);};
        self.apply_transaction(id,layer,Some(a),|tool,ctx|tool.apply(ctx,input))
    }
    pub fn contact_preview(&self,id:&str,samples:&[PointerSample],previous:Option<&PreviewHistory>)->Result<Option<GesturePreview>>{
        let (a,_)=gesture_points(samples,&self.read(id))?;
        if self.pivot_drag(id,a,a)?.is_some()||self.control_at(id,a)?.is_some(){return Ok(None);}
        self.contributions.gesture(id).ok_or("unknown gesture tool")?.contact_preview(&self.read(id),samples,previous)
    }
    pub fn preview(&self,id:&str,samples:&[PointerSample])->Result<GesturePreview>{self.preview_incremental(id,samples,None)}
    pub fn preview_incremental(&self,id:&str,samples:&[PointerSample],previous:Option<&PreviewHistory>)->Result<GesturePreview>{
        let (a,b)=gesture_points(samples,&self.read(id))?;
        if let Some(pivot)=self.pivot_drag(id,a,b)?{
            let mut read=self.read(id);read.selection_pivot=Some(&pivot);
            let mut p=GesturePreview::new(self.view);p.replace_overlay=true;
            p.paths=self.overlay_for(id,&read)?;
            return Ok(p);
        }
        let selection_references=self.contributions.tools.get(id).is_some_and(|t|t.0.selection_reference_overlay())
            &&self.read(id).selection_references_visible()?;
        if let Some(hit)=self.control_at(id,a)?{
            let mut result=GesturePreview::new(self.view);
            if hit.previews() {
              if let Some(command)=hit.command(a,b,self.view){
                let mut next=self.document.clone();let mut view=self.view;let mut selection=self.selection.clone();
                let mut active_layer=self.active_layer;let mut settings=self.settings.get(id).cloned().unwrap_or(Value::Null);let mut focus=self.focus.clone();let mut control_state=self.control_state.clone();let mut clipboard=self.clipboard.clone();
                if apply_control(&mut ToolContext{profile:self.profile,input_precision:self.input_precision,screen_extent:self.screen_extent,document:&mut next,contributions:&self.contributions,layer:self.active_layer,view:&mut view,selection:&mut selection,active_layer:&mut active_layer,settings:&mut settings,focus:&mut focus,control_state:&mut control_state,selection_pivot:self.selection_pivot.as_ref(),clipboard:&mut clipboard},&hit,command).is_ok()
                    && reconcile_layout(&self.contributions,&self.document,&mut next,None,self.active_layer).is_ok()
                    && reconcile_geometry_bindings(&self.contributions,&self.document,&mut next).is_ok(){
                    // Render only changed groups. Unchanged objects stay in
                    // the host's retained scene throughout the control drag.
                    let changes=DocumentChanges::between(&self.document,&next,0,0);
                    let changed=changes.render_ids();
                    result.hidden_objects.extend(changes.objects.iter().filter(|(_,c)|c.before.is_some()&&c.render_changed()).map(|(id,_)|*id));
                    let scene=render_filtered(&next,&self.contributions,Some(&changed))?;
                    result.groups=scene.groups.into_iter().map(|(t,p,_)|(t,p)).collect();
                    result.replace_overlay=true;
                    let read=ToolRead{profile:self.profile,spatial:None,input_precision:self.input_precision,screen_extent:self.screen_extent,document:&next,contributions:&self.contributions,view,selection:&selection,active_layer,settings:&settings,focus:focus.as_ref(),control_state:&control_state,selection_pivot:self.selection_pivot.as_ref(),clipboard:clipboard.as_ref()};
                    if selection_references{read.reference_overlay(&mut result.paths)?;}
                    draw_controls(&read,&mut result.paths)?;
                    draw_hover(&read,b,&mut result.paths)?;
                }
              }
            }
            return Ok(result);
        }
        let gesture = self.contributions.gesture(id).ok_or("unknown gesture tool")?;
        let mut result=gesture.preview_samples(&self.read(id),samples,previous)?;
        // Moving a container previews the same transform for its descendants.
        if !result.object_transforms.is_empty(){for o in self.document.objects(){
            if let Some(a)=&o.attachment{
                if let Some(t)=result.object_transforms.get(&a.parent).copied(){
                    if let Some(parent)=self.document.object(a.parent){
                        if let Some(inv)=parent.transform.inverse(){result.object_transforms.insert(o.id,o.transform.then(inv).then(t));}
                    }
                }
            }
        }
        }
        preview_geometry_transforms(&self.contributions,&self.document,&mut result,self.screen_extent)?;
        if selection_references&&result.replace_overlay{
            // Rebuild the reference layer from the proposed transforms.
            // Explicit payload/dependency replacements own their new paths.
            let mut excluded=result.hidden_objects.clone();
            excluded.extend(result.reference_overrides.iter().copied());
            let mut refs=vec![];
            self.read(id).reference_overlay_transformed(&mut refs,&excluded,&result.object_transforms)?;
            refs.append(&mut result.paths);result.paths=refs;
        }
        result.view.validate()?;
        Ok(result)
    }
    pub fn interaction_status(&self,id:&str)->Result<Option<InteractionStatus>>{
        match self.contributions.tools.get(id){Some(t)=>t.0.interaction_status(&self.read(id)),None=>Ok(None)}
    }
    pub fn overlay(&self, id: &str) -> Result<Vec<Primitive>> {
        self.overlay_for(id,&self.read(id))
    }
    fn overlay_for(&self,id:&str,read:&ToolRead<'_>)->Result<Vec<Primitive>>{
        let mut out = vec![];
        if let Some(tool) = self.contributions.tools.get(id) {
            if tool.0.selection_reference_overlay()&&read.selection_references_visible()?{
                read.reference_overlay(&mut out)?;
            }
            tool.0.overlay(read, &mut out)?;
        }
        if self.controls_enabled(id){draw_controls(read,&mut out)?;}
        Ok(out)
    }
    fn pivot_drag(&self,id:&str,a:Point,b:Point)->Result<Option<SelectionPivot>>{
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(None);};
        let read=self.read(id);
        let Some(frame)=tool.0.selection_pivot_frame(&read)?else{return Ok(None);};
        selection_pivot_drag(&read,frame,a,b)
    }
    fn controls_enabled(&self,id:&str)->bool{
        self.contributions.tools.get(id).is_some_and(|t|t.0.object_controls())
    }
    fn control_at(&self,id:&str,at:Point)->Result<Option<ControlHit>>{
        if !self.controls_enabled(id){return Ok(None);}
        control_at(&self.read(id),at)
    }
    /// Pointer coordinates are screen-space, just like gesture samples.
    pub fn control_hit(&self,id:&str,screen:Point)->Result<bool>{
        let at=self.view.to_document(screen);
        Ok(self.pivot_drag(id,at,at)?.is_some()||self.control_at(id,at)?.is_some())
    }
    /// A host may route finger contact to an explicit editing affordance or
    /// tool-defined interaction region instead of the navigation gesture.
    pub fn touch_target(&self,id:&str,screen:Point)->Result<bool>{
        if self.control_hit(id,screen)?{return Ok(true);}
        match self.contributions.tools.get(id){
            Some(t)=>t.0.touch_target(&self.read(id),self.view.to_document(screen)),
            None=>Ok(false),
        }
    }
    /// Hover is presentation-only. No document snapshot, undo or tool state.
    pub fn hover_overlay(&self,id:&str,screen:Point)->Result<Vec<Primitive>>{
        self.hover_sample(id,PointerSample::new(screen,0.))
    }
    pub fn hover_sample(&self,id:&str,sample:PointerSample)->Result<Vec<Primitive>>{
        sample.validate()?;
        let sample=self.view.document_sample(sample);
        let mut out=vec![];
        if self.controls_enabled(id){draw_hover(&self.read(id),sample.position,&mut out)?;}
        if let Some(tool)=self.contributions.tools.get(id){tool.0.pointer_hover(&self.read(id),sample,&mut out)?;}
        Ok(out)
    }
    pub fn undo(&mut self)->bool{
        let Some(change)=self.undo.pop()else{return false;};
        let reverse=std::sync::Arc::new(change.rebased(self.document_revision,true));
        reverse.apply(&mut self.document);
        self.record_changes(reverse);self.redo.push(change);
        self.selection.clear();self.selection_pivot=None;self.focus=None;self.control_state.clear();self.reconcile_layer();true
    }
    pub fn redo(&mut self)->bool{
        let Some(change)=self.redo.pop()else{return false;};
        let forward=std::sync::Arc::new(change.rebased(self.document_revision,false));
        forward.apply(&mut self.document);
        self.record_changes(forward);self.undo.push(change);
        self.selection.clear();self.selection_pivot=None;self.focus=None;self.control_state.clear();self.reconcile_layer();true
    }
    pub fn render(&self) -> Result<Scene> {render_document(&self.document,&self.contributions)}
    pub fn render_subset(&self,ids:&BTreeSet<u64>)->Result<Scene>{
        if ids.is_empty(){return Ok(Scene::default());}
        render_filtered(&self.document,&self.contributions,Some(ids))
    }
    pub fn visible_objects(&self)->impl Iterator<Item=&Object>{
        self.document.layers().iter().filter(|l|l.visible).flat_map(|l|self.document.objects().iter().filter(move|o|o.layer==l.id&&!o.geometry_unavailable))
    }
}
impl Object{
    fn same_content(&self,other:&Self)->bool{
        (self.same_render(other)&&self.layer==other.layer&&self.construction==other.construction&&self.attachment==other.attachment&&self.geometry_bindings==other.geometry_bindings&&self.intersection==other.intersection&&self.region_source==other.region_source&&self.path_source==other.path_source&&self.layout_base==other.layout_base)||self==other
    }
    /// Immutable payload identity makes unchanged object comparisons cheap,
    /// even when the payload contains thousands of pointer samples.
    pub fn same_render(&self,other:&Self)->bool{
        self.transform==other.transform&&self.same_geometry(other)
    }
    fn same_geometry(&self,other:&Self)->bool{
        self.id==other.id&&self.type_id==other.type_id&&self.schema==other.schema&&self.geometry_unavailable==other.geometry_unavailable&&self.outline==other.outline&&self.resources==other.resources&&std::sync::Arc::ptr_eq(&self.payload,&other.payload)
    }
}
fn render_document(document:&Document,contributions:&Contributions)->Result<Scene>{render_filtered(document,contributions,None)}
fn render_filtered(document:&Document,contributions:&Contributions,ids:Option<&BTreeSet<u64>>)->Result<Scene>{
        let mut scene = Scene::default();
        for layer in document.layers().iter().filter(|l| l.visible) {
            for o in document.objects().iter().filter(|o| o.layer == layer.id) {
                if o.geometry_unavailable||ids.is_some_and(|ids|!ids.contains(&o.id)){continue;}
                if let Some(primitives)=contributions.object_paths(o)? {
                    for p in primitives.iter() {
                        if let Primitive::Image{asset,rect}=p {
                            if !o.resources.contains(asset) || !rect.iter().all(|v|v.is_finite()) || rect[2]<=0. || rect[3]<=0. {return Err("invalid image primitive".into());}
                        }
                    }
                    contributions.remember_hit_bounds(o,&primitives)?;
                    scene.groups.push((o.transform, primitives.as_ref().clone(),Some(o.id)));
                } else { scene.unavailable.push(o.id); }
            }
        }
        Ok(scene)
}

/// Conservative local bounds for finite raster geometry. A scene group
/// containing text or unknown extents is intentionally not culled.
pub fn render_bounds(paths:&[Primitive])->Option<[f64;4]>{
    if paths.iter().any(|p|matches!(p,Primitive::OverlayLabel{..})){return None;}
    interaction::conservative_bounds(paths,Transform::default()).filter(|b|b.iter().all(|x|x.is_finite()))
}
#[derive(Default)]
pub struct Scene { pub groups: Vec<(Transform, Vec<Primitive>, Option<u64>)>, pub unavailable: Vec<u64> }
/// SVG is an experimental rendering adapter, not the authoritative document format.
pub fn svg(scene: &Scene, width: u32, height: u32) -> String {
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n");
    fn color(c: Color) -> String { format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2) }
    for (transform, primitives, _) in &scene.groups {
        let [a,b,c,d,e,f] = transform.0;
        let _ = writeln!(out, "<g transform=\"matrix({a} {b} {c} {d} {e} {f})\">");
        for primitive in primitives {
            match primitive {
                Primitive::OverlayLabel{..}=>{},
                // The standalone SVG experiment has no asset resolver; export a
                // visible placeholder rather than implying raster round-trip.
                Primitive::Image { rect:[x,y,w,h], .. } => {
                    let _=writeln!(out,"<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"#ddd\"/>");
                }
                Primitive::Ribbon{sections,color:c}=>{
                    // SVG uses one filled outline for constant coverage and
                    // per-section coverage approximations otherwise (vector fallback).
                    if let Some(first)=sections.first(){
                        if sections.iter().all(|s|s.opacity==first.opacity){
                            let points=sections.iter().map(|s|s.left).chain(sections.iter().rev().map(|s|s.right)).map(|p|format!("{},{}",p.x,p.y)).collect::<Vec<_>>().join(" ");
                            let _=writeln!(out,"<polygon points=\"{points}\" fill=\"{}\" fill-opacity=\"{}\"/>",color(*c),first.opacity);
                        }else{
                            for pair in sections.windows(2){
                                let a=pair[0];let b=pair[1];
                                // SVG export is a piecewise coverage approximation.
                                let _=writeln!(out,"<polygon points=\"{},{} {},{} {},{} {},{}\" fill=\"{}\" fill-opacity=\"{}\"/>",a.left.x,a.left.y,b.left.x,b.left.y,b.right.x,b.right.y,a.right.x,a.right.y,color(*c),(a.opacity+b.opacity)/2.);
                            }
                        }
                    }
                }
                Primitive::Path { commands, fill, stroke } => {
                    let mut data = String::new();
                    for command in commands {
                        match *command {
                            PathCommand::Move(p) => { let _ = write!(data, "M {} {} ",p.x,p.y); }
                            PathCommand::Line(p) => { let _ = write!(data, "L {} {} ",p.x,p.y); }
                            PathCommand::Cubic(p,q,r) => { let _ = write!(data, "C {} {} {} {} {} {} ",p.x,p.y,q.x,q.y,r.x,r.y); }
                            PathCommand::Close => data.push_str("Z "),
                        }
                    }
                    let fill = fill.map(color).unwrap_or_else(|| "none".into());
                    let (stroke_color, stroke_width, opacity) = stroke.as_ref().map(|s| (color(s.color),s.width,s.opacity)).unwrap_or(("none".into(),0.,1.));
                    let _ = writeln!(out, "<path d=\"{data}\" fill=\"{fill}\" stroke=\"{stroke_color}\" stroke-width=\"{stroke_width}\" stroke-opacity=\"{opacity}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>");
                }
            }
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n"); out
}

/// Prototype container. Snapshot blob is intentionally not a final normalized schema.
/// No plugin-specific serialization layout leaks into the container.
pub fn save(path: impl AsRef<Path>, document: &Document) -> Result<()> {
    document.validate()?;
    let mut db = rusqlite::Connection::open(path)?;
    let tx = db.transaction()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS document (id INTEGER PRIMARY KEY CHECK(id=1), version INTEGER NOT NULL, payload BLOB NOT NULL); CREATE TABLE IF NOT EXISTS assets (id INTEGER PRIMARY KEY,mime TEXT NOT NULL,data BLOB NOT NULL);")?;
    let previous: Option<i64> = { use rusqlite::OptionalExtension; tx.query_row("SELECT version FROM document WHERE id=1", [], |r| r.get(0)).optional()? };
    if previous.is_some_and(|v| v != 1 && v != 2) { return Err("unsupported container version".into()); }
    // Asset IDs are local to a document. Avoid rewriting unchanged bytes,
    // but replace collisions when saving a different document to this path.
    let old_ids:Vec<u64> = {
        let mut stmt=tx.prepare("SELECT id FROM assets")?;
        let rows=stmt.query_map([],|r|r.get(0))?;
        rows.collect::<std::result::Result<Vec<_>,_>>()?
    };
    for id in old_ids {
        if !document.assets.contains_key(&id) {tx.execute("DELETE FROM assets WHERE id=?1",[id])?;}
    }
    for (id,asset) in document.assets.iter() {
        tx.execute("INSERT INTO assets(id,mime,data) VALUES (?1,?2,?3) ON CONFLICT(id) DO UPDATE SET mime=excluded.mime,data=excluded.data WHERE assets.mime<>excluded.mime OR assets.data<>excluded.data",rusqlite::params![id,asset.mime,asset.bytes.as_ref()])?;
    }
    tx.execute("INSERT INTO document (id,version,payload) VALUES (1,2,?1) ON CONFLICT(id) DO UPDATE SET version=excluded.version,payload=excluded.payload", [serde_json::to_vec(document)?])?;
    tx.commit()?; Ok(())
}
pub fn load(path: impl AsRef<Path>) -> Result<Document> {
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let payload_len:i64=db.query_row("SELECT length(payload) FROM document WHERE id=1",[],|r|r.get(0))?;
    if !(1..=64*1024*1024).contains(&payload_len){return Err("document payload exceeds limit".into());}
    let (version, payload): (i64, Vec<u8>) = db.query_row("SELECT version,payload FROM document WHERE id=1", [], |r| Ok((r.get(0)?,r.get(1)?)))?;
    if version != 1 && version != 2 { return Err("unsupported container version".into()); }
    let mut doc: Document = serde_json::from_slice(&payload)?;
    if version==2 {
        let (total,max):(i64,i64)=db.query_row("SELECT COALESCE(SUM(length(data)),0),COALESCE(MAX(length(data)),0) FROM assets",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
        if total>256*1024*1024 || max>128*1024*1024 {return Err("document asset budget exceeded".into());}
        let mut stmt=db.prepare("SELECT id,mime,data FROM assets")?;
        let rows=stmt.query_map([],|r|Ok((r.get::<_,u64>(0)?,r.get::<_,String>(1)?,r.get::<_,Vec<u8>>(2)?)))?;
        for row in rows {let (id,mime,bytes)=row?;Arc::make_mut(&mut doc.assets).insert(id,Asset{mime,bytes:bytes.into()});}
    }
    doc.validate()?; Ok(doc)
}
