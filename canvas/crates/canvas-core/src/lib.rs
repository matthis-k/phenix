//! Domain-neutral document, contribution contracts and retained render vocabulary.
//! No knowledge of the standard plugins.
mod object_list;
use object_list::ObjectList;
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
pub struct Layer {
    pub id: u64, pub name: String, pub visible: bool, pub locked: bool,
    /// Scope owner (an ordinary plugin placement). No owner means page root.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub frame:Option<u64>,
}

fn geometry_is_available(unavailable:&bool)->bool{!*unavailable}
fn valid_display_name(name:&str)->bool{
    !name.trim().is_empty()&&name.chars().count()<=96&&!name.chars().any(char::is_control)
}
/// Whether the placement belongs to its strong geometry users rather than
/// to the page. Put this policy on a generated source, never on a weak link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectLifetime {
    #[default]
    Independent,
    OwnedByGeometryUsers,
}

impl ObjectLifetime {
    fn is_independent(&self) -> bool { *self == Self::Independent }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: u64,
    #[serde(default,skip_serializing_if="Option::is_none")] pub display_name:Option<String>,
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
    /// A receiver that cannot survive removal of any bound source.
    #[serde(default,skip_serializing_if="std::ops::Not::not")] pub remove_with_geometry_source:bool,
    #[serde(default,skip_serializing_if="ObjectLifetime::is_independent")]
    pub lifetime:ObjectLifetime,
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
#[serde(from="relations::StoredDocument")]
pub struct Document {
    object_lifetime_version: u8,
    next_id: u64, layers: Arc<Vec<Layer>>,
    objects: ObjectList,
    #[serde(default)] measurement:MeasurementSettings,
    #[serde(default,skip_serializing_if="NamedPalette::is_empty")] named_palette:NamedPalette,
    #[serde(default,skip_serializing_if="PaintCatalog::is_empty")] paint_catalog:PaintCatalog,
    #[serde(skip)] assets: Arc<BTreeMap<u64, Asset>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Asset { pub mime: String, pub bytes: std::sync::Arc<[u8]> }
impl Default for Document {
    fn default() -> Self {
        Self { object_lifetime_version: 1, next_id: 1, layers: Arc::new(vec![Layer { id: 0, name: "Layer 1".into(), visible: true, locked: false, frame:None }]), objects: Default::default(), measurement:MeasurementSettings::default(), named_palette:NamedPalette::default(), paint_catalog:PaintCatalog::default(), assets:Default::default() }
    }
}
impl Document {
    pub fn objects(&self) -> &[Object] { &self.objects }
    fn same_snapshot(&self,other:&Self)->bool{
        self.next_id==other.next_id&&self.measurement==other.measurement&&self.named_palette.same_slots(&other.named_palette)&&self.paint_catalog==other.paint_catalog
            &&(Arc::ptr_eq(&self.layers,&other.layers)||self.layers==other.layers)
            &&(crate::ObjectList::same(&self.objects,&other.objects)||(self.objects.len()==other.objects.len()&&self.objects.iter().zip(other.objects.iter()).all(|(a,b)|a.same_content(b))))
            &&(Arc::ptr_eq(&self.assets,&other.assets)||(self.assets.len()==other.assets.len()&&self.assets.iter().zip(other.assets.iter()).all(|((id,a),(other,b))|id==other&&a.mime==b.mime&&(Arc::ptr_eq(&a.bytes,&b.bytes)||a.bytes==b.bytes))))
    }
    // Allocation order is normally monotonic. Loaded documents may retain
    // arbitrary paint order, so a failed binary search has an exact fallback.
    fn object_position(&self,id:u64)->Option<usize>{
        self.objects.position(id)
    }
    pub fn object(&self,id:u64)->Option<&Object>{
        self.object_position(id).map(|i|self.objects.at(i))
    }
    pub fn editable_object(&self,id:u64)->Option<&Object>{
        self.object(id).filter(|o|!o.geometry_unavailable&&self.layer_access(o.layer,true))
    }
    fn editable_position(&self,id:u64)->Result<usize>{
        let i=self.object_position(id).ok_or("unknown object")?;
        if !self.layer_access(self.objects.at(i).layer,true){return Err("layer not editable".into());}
        Ok(i)
    }
    pub fn named_palette(&self)->&NamedPalette{&self.named_palette}
    pub fn paint_catalog(&self)->&PaintCatalog{&self.paint_catalog}
    pub fn set_paint_catalog(&mut self,catalog:PaintCatalog)->Result<()>{
        catalog.validate()?;
        if let Some(active)=catalog.active.as_ref(){
            self.named_palette=catalog.presets[active].clone();
        }else if self.paint_catalog.active.is_some(){
            self.named_palette=NamedPalette::default();
        }
        self.paint_catalog=catalog;
        Ok(())
    }
    pub fn set_named_palette(&mut self,palette:NamedPalette)->Result<()>{
        palette.validate()?;
        if let Some(active)=self.paint_catalog.active.as_ref(){
            Arc::make_mut(&mut self.paint_catalog.presets).insert(active.clone(),palette.clone());
        }
        self.named_palette=palette;
        Ok(())
    }
    pub fn measurement(&self)->MeasurementSettings{self.measurement}
    pub fn set_measurement(&mut self,value:MeasurementSettings)->Result<()>{value.validate()?;self.measurement=value;Ok(())}
    pub fn layers(&self) -> &[Layer] { &self.layers }
    pub fn layer(&self,id:u64)->Option<&Layer>{self.layers.iter().find(|l|l.id==id)}
    pub fn layer_scope(&self,id:u64)->Option<u64>{self.layer(id).and_then(|l|l.frame)}
    pub fn scoped_layers(&self,frame:Option<u64>)->impl DoubleEndedIterator<Item=&Layer>{
        self.layers.iter().filter(move|l|l.frame==frame)
    }
    pub fn is_layer_scope(&self,id:u64)->bool{self.layers.iter().any(|l|l.frame==Some(id))}
    /// Every enclosing placement inherits visibility and lock from its layer.
    pub fn layer_access(&self,id:u64,editable:bool)->bool{
        let mut current=id;
        for _ in 0..=32{
            let Some(l)=self.layer(current)else{return false;};
            if !l.visible||(editable&&l.locked){return false;}
            let Some(frame)=l.frame else{return true;};
            let Some(o)=self.object(frame)else{return false;};
            current=o.layer;
        }
        false
    }
    pub fn visible_layers(&self)->impl Iterator<Item=&Layer>{
        let mut order=Vec::with_capacity(self.layers.len());
        if self.layers.iter().all(|l|l.frame.is_none()){
            order.extend(self.layers.iter().filter(|l|l.visible));
            return order.into_iter();
        }
        let mut stacks=BTreeMap::<Option<u64>,Vec<&Layer>>::new();
        for l in self.layers.iter().filter(|l|l.visible){stacks.entry(l.frame).or_default().push(l);}
        // A scope's stack stays together; creating a layer in an older frame
        // does not move it above a sibling frame.
        let mut children=BTreeMap::<u64,Vec<u64>>::new();
        for o in self.objects.iter().filter(|o|stacks.contains_key(&Some(o.id))){
            children.entry(o.layer).or_default().push(o.id);
        }
        fn visit<'a>(scope:Option<u64>,stacks:&BTreeMap<Option<u64>,Vec<&'a Layer>>,
            children:&BTreeMap<u64,Vec<u64>>,out:&mut Vec<&'a Layer>,depth:u32){
            if depth>32{return;}
            if let Some(stack)=stacks.get(&scope){
                for &layer in stack{
                    out.push(layer);
                    if let Some(children_here)=children.get(&layer.id){
                        for &frame in children_here{visit(Some(frame),stacks,children,out,depth+1);}
                    }
                }
            }
        }
        visit(None,&stacks,&children,&mut order,0);
        order.into_iter()
    }
    pub fn frame_descendants(&self,parent:u64)->BTreeSet<u64>{
        if !self.is_layer_scope(parent){return BTreeSet::new();}
        let mut ids=BTreeSet::new();let mut stack=vec![parent];
        while let Some(frame)=stack.pop(){
            for l in self.scoped_layers(Some(frame)){
                for o in self.objects.iter().filter(|o|o.layer==l.id){
                    if ids.insert(o.id)&&self.is_layer_scope(o.id){stack.push(o.id);}
                }
            }
        }
        ids
    }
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
        Arc::make_mut(&mut self.layers).insert(0,Layer{id,name:name.into(),visible:true,locked:false,frame:None});
        Ok(id)
    }
    pub fn move_layer(&mut self,id:u64,direction:i32)->Result<()>{
        let i=self.layers.iter().position(|l|l.id==id).ok_or("unknown layer")?;
        let stack=self.layers.iter().enumerate().filter(|(_,l)|l.frame==self.layers[i].frame).map(|(i,_)|i).collect::<Vec<_>>();
        let current=stack.iter().position(|&n|n==i).unwrap();
        let next=stack[(current as i64+direction as i64).clamp(0,stack.len() as i64-1) as usize];
        Arc::make_mut(&mut self.layers).swap(i,next);Ok(())
    }
    pub fn reorder_layer(&mut self,id:u64,target:u64)->Result<()>{
        let from=self.layers.iter().position(|l|l.id==id).ok_or("unknown layer")?;
        let to=self.layers.iter().position(|l|l.id==target).ok_or("unknown target layer")?;
        if self.layers[from].frame!=self.layers[to].frame{return Err("layers belong to separate frames".into());}
        if from!=to{let layer=Arc::make_mut(&mut self.layers).remove(from);Arc::make_mut(&mut self.layers).insert(to,layer);}
        Ok(())
    }
    pub fn remove_layer(&mut self,id:u64)->Result<()>{
        let i=self.layers.iter().position(|l|l.id==id).ok_or("unknown layer")?;
        if self.scoped_layers(self.layers[i].frame).count()<=1{return Err("cannot remove last layer of a scope".into());}
        if self.layers[i].locked{return Err("layer locked".into());}
        let removed=self.objects.iter().filter(|o|o.layer==id).map(|o|o.id).collect();
        self.remove_many(&removed)?;
        Arc::make_mut(&mut self.layers).retain(|l|l.id!=id);Ok(())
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
        self.add_scoped_layer(None,name)
    }
    pub fn add_scoped_layer(&mut self,frame:Option<u64>,name:impl Into<String>)->Result<u64>{
        if let Some(id)=frame{
            let owner=self.object(id).ok_or("unknown scope owner")?;
            self.validate_scope_chain(owner.layer)?;
        }
        let name=name.into();
        if name.trim().is_empty() || name.len()>128 {return Err("invalid layer name".into());}
        let id = self.allocate()?;
        Arc::make_mut(&mut self.layers).push(Layer { id, name, visible: true, locked: false, frame });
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
    /// Insert independent paint immediately below a same-layer object.
    /// Referencing its paint order does not create an object dependency.
    pub fn insert_below(&mut self,before:u64,layer:u64,type_id:&str,schema:u32,payload:Value)->Result<u64>{
        let index=self.object_position(before).ok_or("missing paint order anchor")?;
        if self.objects[index].layer!=layer{return Err("paint order anchor must be on the destination layer".into());}
        let id=self.insert(layer,type_id,schema,payload)?;
        self.objects.make_mut()[index..].rotate_right(1);
        Ok(id)
    }
    pub fn insert_with_resources(&mut self,layer:u64,type_id:&str,schema:u32,payload:Value,resources:Vec<u64>)->Result<u64> {
        self.insert_placed(layer,type_id,schema,payload,resources,Transform::default())
    }
    /// Insert a complete placement in one validated operation. Useful for
    /// imports and bulk construction without a second object lookup.
    pub fn insert_placed(&mut self,layer:u64,type_id:&str,schema:u32,payload:Value,resources:Vec<u64>,transform:Transform)->Result<u64>{
        self.insert_shared(layer,type_id,schema,Arc::new(payload),resources,transform)
    }
    pub(crate) fn insert_shared(&mut self,layer:u64,type_id:&str,schema:u32,payload:Arc<Value>,resources:Vec<u64>,transform:Transform)->Result<u64>{
        if !transform.0.iter().all(|v|v.is_finite()){return Err("invalid transform".into());}
        if resources.iter().any(|id|!self.assets.contains_key(id)) {return Err("missing asset".into());}
        if !self.layer_access(layer,true) { return Err("layer not editable".into()); }
        let id = self.allocate()?;
        self.objects.push(Object { id, display_name:None, layer, type_id: type_id.into(), schema, transform, payload, outline:None, construction:None, resources,attachment:None,geometry_bindings:BTreeMap::new(),remove_with_geometry_source:false,lifetime:ObjectLifetime::Independent,intersection:None,region_source:None,path_source:None,geometry_unavailable:false,layout_base:None });
        Ok(id)
    }
    pub fn set_remove_with_geometry_source(&mut self,id:u64,enabled:bool)->Result<()> {
        let i=self.editable_position(id)?;
        self.objects.make_mut()[i].remove_with_geometry_source=enabled;
        Ok(())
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
            if let Some(frame)=self.layer_scope(o.layer){children.entry(frame).or_default().push(o.id);}
            for (_,source) in o.relation_sources(RelationRole::cascades_on_removal){
                children.entry(source).or_default().push(o.id);
            }
        }
        if !children.is_empty(){
            let mut pending:Vec<_>=ids.iter().copied().collect();
            while let Some(id)=pending.pop(){
                if let Some(descendants)=children.get(&id){
                    for &child in descendants{if removed.insert(child){pending.push(child);}}
                }
            }
        }
        // A generated endpoint belongs to the lines that use it, not to
        // a particular stroke. Delete it only when its last owner goes.
        // Never follow a removed point's own (weak) source bindings here.
        let candidates:BTreeSet<_>=self.objects.iter().filter(|o|removed.contains(&o.id)&&
                o.lifetime.is_independent())
            .flat_map(|o|o.geometry_bindings.values().filter(|a|!a.weak&&a.feature.coordinate.is_null()).map(|anchor|anchor.object_id))
            .filter(|&id|!removed.contains(&id)&&self.editable_object(id).is_some_and(|o|
                o.lifetime==ObjectLifetime::OwnedByGeometryUsers))
            .collect();
        if !candidates.is_empty(){
            let used:BTreeSet<_>=self.objects.iter().filter(|o|!removed.contains(&o.id))
                .flat_map(|o|o.relation_sources(|_|true).map(|(_,source)|source))
                .filter(|id|candidates.contains(id)).collect();
            removed.extend(candidates.difference(&used).copied());
        }
        let remaining_sources=|kind|self.objects.iter().filter(|o|!removed.contains(&o.id))
            .flat_map(move |o|o.relation_sources(move |role|role==kind));
        // Keep intersection diagnostics ahead of region diagnostics even if
        // a region appears earlier in paint order.
        if remaining_sources(RelationRole::Intersection).any(|(_,id)|removed.contains(&id)){
            return Err("construction has a dependent intersection; detach or remove that point first".into());
        }
        if remaining_sources(RelationRole::Region).any(|(_,id)|removed.contains(&id)){
            return Err("construction has a dependent segment or area; detach or remove it first".into());
        }
        if self.objects.iter().any(|o|removed.contains(&o.id)&&self.layers.iter().any(|l|l.id==o.layer&&l.locked)){return Err("child layer locked".into());}
        Ok(removed)
    }
    /// Atomic bulk removal, including descendants. One scan/retain per batch.
    pub fn remove_many(&mut self,ids:&BTreeSet<u64>)->Result<()>{
        if ids.is_empty(){return Ok(());}
        let removed=self.removal_closure(ids)?;
        self.objects.make_mut().retain(|o|!removed.contains(&o.id));
        if self.layers.iter().any(|l|l.frame.is_some_and(|id|removed.contains(&id))){
            Arc::make_mut(&mut self.layers).retain(|l|l.frame.is_none_or(|id|!removed.contains(&id)));
        }
        self.prune_geometry_bindings();
        Ok(())
    }
    pub fn name_placement(&mut self,id:u64,name:&str)->Result<()>{
        let name=name.trim();
        if !valid_display_name(name){return Err("Use a name of 1–96 characters".into());}
        let i=self.editable_position(id)?;
        self.objects.make_mut()[i].display_name=Some(name.into());
        Ok(())
    }
    pub fn set_payload(&mut self,id:u64,payload:Value)->Result<()> {
        let i=self.editable_position(id)?;
        let object=&mut self.objects.make_mut()[i];
        object.payload=std::sync::Arc::new(payload);Ok(())
    }
    /// Convert an independent leaf without changing its stacking slot,
    /// placement, or identity. Associated content needs an explicit policy.
    pub fn replace_independent_leaf_type(&mut self, id:u64, type_id:&str, schema:u32, payload:Value)->Result<()> {
        let index=self.editable_position(id)?;
        let original=&self.objects[index];
        if original.attachment.is_some()||original.has_geometry_dependencies()
            ||original.lifetime!=ObjectLifetime::Independent
            ||original.outline.is_some()||original.construction.is_some()
            ||!original.resources.is_empty()
            ||self.layers.iter().any(|layer|layer.frame==Some(id))
            ||self.objects.iter().flat_map(|o|o.relation_sources(|_|true))
                .any(|(_,source)|source==id) {
            return Err("associated content cannot be replaced by an independent object".into());
        }
        let object=&mut self.objects.make_mut()[index];
        object.type_id=type_id.into();
        object.schema=schema;
        object.payload=Arc::new(payload);
        Ok(())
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
        if original.attachment.is_some()||original.has_geometry_dependencies()
            ||self.objects.iter().flat_map(|o|o.relation_sources(RelationRole::blocks_source_split))
                .any(|(_,source)|source==id){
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
        self.objects.make_mut().splice(index..=index,objects);
        self.next_id=next;
        Ok(ids)
    }
    /// Mark a generated source for collection when its last owner is removed.
    /// A strong point binding constitutes ownership; surviving references
    /// (including weak ones) protect the source from collection.
    pub fn set_object_lifetime(&mut self, id:u64, lifetime:ObjectLifetime)->Result<()> {
        let i=self.editable_position(id)?;
        self.objects.make_mut()[i].lifetime=lifetime;
        Ok(())
    }
    pub fn set_construction(&mut self,id:u64,method:Value)->Result<()>{
        let i=self.editable_position(id)?;
        let object=&mut self.objects.make_mut()[i];
        object.construction=Some(method);Ok(())
    }
    pub fn set_outline(&mut self,id:u64,outline:OutlineStyle)->Result<()>{
        outline.validate()?;
        let i=self.editable_position(id)?;
        let object=&mut self.objects.make_mut()[i];
        object.outline=Some(outline);Ok(())
    }
    pub fn set_transform(&mut self,id:u64,transform:Transform)->Result<()> {
        if !transform.0.iter().all(|v|v.is_finite()){return Err("invalid transform".into());}
        let i=self.editable_position(id)?;
        let descendants=self.frame_descendants(id);
        if descendants.is_empty(){
            self.objects.make_mut()[i].transform=transform;
            return Ok(());
        }
        let delta=self.objects[i].transform.inverse().ok_or("invalid frame transform")?.then(transform);
        if transform.inverse().is_none(){return Err("invalid frame transform".into());}
        let mut positions=Vec::new();
        for (index,o) in self.objects.iter().enumerate().filter(|(_,o)|descendants.contains(&o.id)){
            // Slot children follow their parent in layout reconciliation.
            // Applying the world delta here too would move them twice.
            if o.attachment.as_ref().is_some_and(|a|descendants.contains(&a.parent)){continue;}
            let next=o.transform.then(delta);
            if !next.0.iter().all(|v|v.is_finite()){return Err("invalid frame content transform".into());}
            positions.push((index,next));
        }
        let objects=self.objects.make_mut();
        objects[i].transform=transform;
        for (index,next) in positions{objects[index].transform=next;}
        Ok(())
    }
    pub fn translate(&mut self,id:u64,delta:Point)->Result<()>{
        let t=self.object(id).ok_or("unknown object")?.transform;
        self.set_transform(id,t.then(Transform::translation(delta)))
    }
    // A verified, relationship-free append cannot change existing
    // ownership, geometry, paint order, or document metadata. Return the
    // suffix only after proving the whole prefix is identical.
    fn independent_append_start(&self,after:&Self)->Option<usize>{
        let start=self.objects.len();
        if start>=after.objects.len()||!Arc::ptr_eq(&self.layers,&after.layers)||
            !Arc::ptr_eq(&self.assets,&after.assets)||self.measurement!=after.measurement||
            !self.named_palette.same_slots(&after.named_palette)||self.paint_catalog!=after.paint_catalog{
            return None;
        }
        let new=after.objects.suffix(start);
        if after.next_id.checked_sub(self.next_id)!=Some(new.len() as u64)||
            new.iter().enumerate().any(|(i,o)|o.id!=self.next_id+i as u64||
                o.attachment.is_some()||o.has_geometry_dependencies()||o.geometry_unavailable){
            return None;
        }
        if after.objects.shares_prefix(&self.objects){return after.objects.base_available().then_some(start);}
        self.objects.iter().zip(after.objects.iter()).all(|(a,b)|!a.geometry_unavailable&&a.same_content(b)).then_some(start)
    }
    fn validate_scoped_edit(&self,after:&Self,scope:Option<u64>)->Result<()>{
        if !self.layers.iter().chain(after.layers.iter()).any(|l|l.frame.is_some()){return Ok(());}
        let stack=self.scoped_layers(scope).map(|l|l.id).collect::<BTreeSet<_>>();
        let mut allowed=BTreeSet::new();
        if !crate::ObjectList::same(&self.objects,&after.objects){
            for id in self.layers.iter().filter_map(|l|l.frame).collect::<BTreeSet<_>>(){
                let Some(o)=self.object(id).filter(|o|stack.contains(&o.layer))else{continue;};
                if after.object(o.id).is_none_or(|a|a.transform!=o.transform){
                    allowed.extend(self.frame_descendants(o.id));
                    allowed.insert(o.id);
                }
            }
        }
        for o in self.objects.iter().filter(|o|!crate::ObjectList::same(&self.objects,&after.objects)&&!stack.contains(&o.layer)&&!allowed.contains(&o.id)){
            if after.object(o.id).is_none_or(|a|{
                if Some(o.id)==scope{
                    let mut probe=a.clone();probe.payload=o.payload.clone();probe.display_name=o.display_name.clone();
                    !probe.same_content(o)
                }else{!a.same_content(o)}
            }){return Err("edit targets a different frame".into());}
        }
        for o in after.objects.iter().filter(|o|self.object(o.id).is_none()){
            if after.layer_scope(o.layer)!=scope{return Err("creation targets a different frame".into());}
        }
        for l in self.layers.iter().filter(|l|l.frame!=scope){
            if after.layer(l.id)!=Some(l)&&!l.frame.is_some_and(|id|allowed.contains(&id)&&after.object(id).is_none()){
                return Err("layer belongs to a different frame".into());
            }
        }
        Ok(())
    }
    fn validate_scope_chain(&self,layer:u64)->Result<()>{
        let mut current=layer;
        for _ in 0..=32{
            let l=self.layer(current).ok_or("missing frame layer")?;
            let Some(owner)=l.frame else{return Ok(());};
            let o=self.object(owner).ok_or("missing frame owner")?;
            if owner>=l.id||o.layer>=owner{return Err("cyclic or invalid frame layer".into());}
            current=o.layer;
        }
        Err("frame nesting limit exceeded".into())
    }
    fn validate_object_envelope(&self,o:&Object,has_layer:bool,unique:bool)->Result<()>{
        if o.display_name.as_ref().is_some_and(|name|!valid_display_name(name)){
            return Err("invalid placement name".into());
        }
        if let Some(style)=&o.outline{style.validate()?;}
        if o.layout_base.is_some_and(|t|o.attachment.is_none()||!t.0.iter().all(|v|v.is_finite())){return Err("invalid intrinsic layout transform".into());}
        if !has_layer||!unique||o.id>=self.next_id||o.type_id.is_empty()||
            o.resources.iter().any(|id|!self.assets.contains_key(id))||!o.transform.0.iter().all(|v|v.is_finite()){
            return Err("invalid object envelope".into());
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        self.measurement.validate()?;
        self.named_palette.validate()?;
        self.paint_catalog.validate()?;
        if self.paint_catalog.active.as_ref().is_some_and(|key|!self.named_palette.same_slots(&self.paint_catalog.presets[key])){
            return Err("active document palette does not match preset".into());
        }
        let ordered=self.objects.windows(2).all(|p|p[0].id<p[1].id);
        // In allocation order, adjacency proves uniqueness. Only metadata
        // IDs need a set; noncanonical imports retain the full check.
        let mut ids = std::collections::HashSet::with_capacity(self.layers.len()+self.assets.len()+if ordered{0}else{self.objects.len()});
        if self.scoped_layers(None).next().is_none() { return Err("missing page layers".into()); }
        for l in self.layers.iter() { if !ids.insert(l.id) || l.id >= self.next_id { return Err("invalid layer ID".into()); } }
        let layer_ids:std::collections::HashSet<_>=self.layers.iter().map(|l|l.id).collect();
        for (id,a) in self.assets.iter() {if !ids.insert(*id) || *id>=self.next_id || a.bytes.is_empty() || a.bytes.len()>128*1024*1024 || a.mime.is_empty(){return Err("invalid asset".into());}}
        for o in self.objects.iter() {
            let unique=if ordered{!ids.contains(&o.id)}else{ids.insert(o.id)};
            self.validate_object_envelope(o,layer_ids.contains(&o.layer),unique)?;
        }
        for l in self.layers.iter().filter(|l|l.frame.is_some()){self.validate_scope_chain(l.id)?;}
        if self.layers.iter().any(|l|l.frame.is_some()){
            for o in self.objects.iter(){
                for (_,source) in o.relation_sources(|_|true){
                    if self.object(source).is_some_and(|s|self.layer_scope(s.layer)!=self.layer_scope(o.layer)){
                        return Err("geometry and ownership links cannot cross frame scopes".into());
                    }
                }
            }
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
    PaintedPath { commands: Vec<PathCommand>, paint: PathPaint },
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
    /// Opt in for providers with a single primary paint color in their
    /// portable primitives and optional native contacts. Literal payloads
    /// return None; the binding/fallback are authored data, not cached RGB.
    fn named_color_binding<'a>(&self,_schema:u32,_payload:&'a Value)->Option<NamedColorBinding<'a>>{None}
    fn edit_named_color_binding(&self,_schema:u32,_payload:&Value,_key:Option<&str>)->Result<Value>{
        Err("provider does not support named colors".into())
    }
    /// Optional renderer-neutral swept-contact material. Backends explicitly
    /// negotiate its use; ordinary rendering remains the portable fallback.
    fn contact_segments(&self,_schema:u32,_payload:&Value)->Result<Option<Vec<canvas_render::textured::Contact>>>{Ok(None)}
    /// Conservative local broad-phase extent, independent of paint expansion.
    fn paint_bounds(&self,_schema:u32,_payload:&Value)->Result<Option<[f64;4]>>{Ok(None)}
    /// An actually closed painted contour, not a snap guide or a
    /// materialized relationship. Open or discontinuous marks return None.
    fn closed_paint_boundary(&self,_schema:u32,_payload:&Value)->Result<Option<Vec<PathCommand>>>{Ok(None)}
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
    /// Portable stroked paths can be clipped without altering source geometry.
    fn erasable_outline(&self)->bool{false}
    fn brush_replication(&self)->Option<&dyn BrushReplication>{None}
    /// Request maximum-coverage compositing for compatible translucent paths.
    /// The renderer owns the composition; document objects remain independent.
    fn uniform_coverage(&self,_schema:u32,_payload:&Value)->bool{false}
    /// False for placements whose payload refers to notebook-local data
    /// that the portable clipboard cannot remap. Local duplication is separate.
    fn portable_clipboard(&self)->bool{true}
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
mod palette;
mod paint;
pub use paint::{ColorPin, PaintStop, PathPaint};
pub use palette::*;
mod changes;
pub mod paper;
pub mod notebook;
pub use changes::*;
mod spatial;
mod brush_replication;
pub use brush_replication::{BrushRecipe,BrushReplication,BrushScope,MAX_BRUSH_PLACEMENTS};
mod interaction;
pub use interaction::*;
mod scenario;
pub use scenario::*;
mod catalog;
pub use catalog::*;
mod request;
pub use request::*;
mod diagnostic;
pub use diagnostic::*;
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
mod construction_ink;
pub use construction::*;
mod selection_frame;
pub use selection_frame::{convex_hull,paint_hull,enclosing_frame};
mod presentation;
pub use presentation::*;
mod outline_erase;
pub use outline_erase::swept_capsule_intervals;
mod parameters;
pub use parameters::*;
mod brush;
pub use brush::*;
mod sequence;
pub use sequence::*;
mod layout;
pub use layout::*;
mod clipboard;
mod relations;
use relations::RelationRole;
pub use clipboard::*;
fn render_object(provider:&dyn ObjectType,o:&Object,out:&mut Vec<Primitive>)->Result<()>{
    if o.geometry_unavailable{return Ok(());}
    let start=out.len();
    provider.render(o.schema,&o.payload,out)?;
    if out[start..].iter().any(|p|matches!(p,Primitive::OverlayLabel{..})){return Err("overlay labels are not document content".into());}
    if out[start..].iter().any(|p|matches!(p,Primitive::PaintedPath{paint,..} if !paint.valid())){
        return Err("invalid path paint primitive".into());
    }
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
    catalogs: Vec<ContributionHandle<ToolCatalog>>,
    requests: BTreeMap<String, ContributionHandle<PluginRequest>>,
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
            paths.iter().map(|p|match p{Primitive::Path{commands,..}|Primitive::PaintedPath{commands,..}=>commands.capacity().saturating_mul(std::mem::size_of::<PathCommand>()),Primitive::Ribbon{sections,..}=>sections.capacity().saturating_mul(std::mem::size_of::<RibbonSection>()),_=>0}).fold(0usize,usize::saturating_add));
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
            workspaces:self.workspaces.clone(),catalogs:self.catalogs.clone(),requests:self.requests.clone(),
            ..Self::default()
        }
    }
    pub fn resolve(set: &PluginSet) -> Result<Self> { Self::resolve_in_order(set, &[]) }
    /// Resolve with the plugin list's order, which the tool catalog follows.
    pub fn resolve_in_order(set: &PluginSet, order: &[&str]) -> Result<Self> {
        let mut result = Self::default();
        let mut snapshots: Vec<_> = set.snapshots().collect();
        snapshots.sort_by_key(|s| order.iter().position(|id| *id == s.name()).unwrap_or(usize::MAX));
        for snapshot in snapshots {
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
                    PluginRequest::KIND => {
                        let handle = snapshot.get::<PluginRequest>(id).ok_or("invalid plugin request")?;
                        if result.requests.insert(id.into(), handle).is_some() { return Err(format!("ambiguous plugin request {id}").into()); }
                    }
                    ToolCatalog::KIND => {
                        result.catalogs.push(snapshot.get::<ToolCatalog>(id).ok_or("invalid tool catalog")?);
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
    pub fn request(&self, id: &str) -> Option<PluginRequest> { self.requests.get(id).map(|r| **r) }
    pub fn catalogs(&self) -> impl Iterator<Item = &ToolCatalog> { self.catalogs.iter().map(|c| &**c) }
    pub fn tool(&self, id: &str) -> Option<&dyn Tool> { Some(self.tools.get(id)?.0.as_ref()) }
    pub fn tools(&self) -> impl Iterator<Item = &dyn Tool> { self.tools.values().map(|t| t.0.as_ref()) }
    pub fn gesture(&self, id: &str) -> Option<&dyn GestureTool> { self.tools.get(id)?.0.gesture() }
    pub fn uniform_coverage(&self,o:&Object)->bool{
        self.objects.get(&o.type_id).is_some_and(|p|p.0.uniform_coverage(o.schema,&o.payload))
    }
    pub fn resolved_named_color(&self,o:&Object,palette:&NamedPalette)->Option<ResolvedNamedColor>{
        if o.outline.is_some(){return None;}
        let provider=self.objects.get(&o.type_id)?;
        Some(palette.resolve(provider.0.named_color_binding(o.schema,&o.payload)?))
    }
    pub fn contact_segments(&self,o:&Object,palette:&NamedPalette)->Result<Option<Vec<canvas_render::textured::Contact>>>{
        if o.outline.is_some()||o.geometry_unavailable{return Ok(None);}
        let Some(p)=self.objects.get(&o.type_id)else{return Ok(None);};
        let Some(mut contacts)=p.0.contact_segments(o.schema,&o.payload)?else{return Ok(None);};
        if let Some(resolved)=self.resolved_named_color(o,palette){resolved.paint_contacts(&mut contacts);}
        Ok(Some(contacts))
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
        if previous.is_some_and(|p|doc.next_id>=p.next_id&&crate::ObjectList::same(&p.objects,&doc.objects)&&Arc::ptr_eq(&p.layers,&doc.layers)&&Arc::ptr_eq(&p.assets,&doc.assets)){
            doc.named_palette.validate()?;
            return doc.measurement.validate();
        }
        doc.validate()?;
        if previous.is_some_and(|p|crate::ObjectList::same(&p.objects,&doc.objects)){return Ok(());}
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
pub struct Editor { fallback_paper:Color, paper_grid:paper::PaperGrid, last_changes:Option<std::sync::Arc<DocumentChanges>>, spatial:spatial::SpatialCaches, document_revision:u64, profile:InteractionProfile, authoring_context:AuthoringContext, quick_draw:bool, input_precision:f64, screen_extent:[f64;2], document: Document, contributions: Contributions, undo: Vec<std::sync::Arc<DocumentChanges>>, redo: Vec<std::sync::Arc<DocumentChanges>>, view: Viewport, selection: BTreeSet<u64>, active_layer:u64, recent_scope_layers:BTreeMap<Option<u64>,u64>, settings:BTreeMap<String,Value>, focus:Option<Attachment>, control_state:BTreeMap<u64,Value>, selection_pivot:Option<SelectionPivot>, requested_tool:Option<String>,clipboard:Option<ClipboardFragment>,clipboard_owner:Arc<()> }
/// The reversible edits of a suspended editor. Restore only against the
/// unchanged page snapshot; edit deltas must never run on another document.
pub struct HistoryCheckpoint {
    document:Document,
    undo:Vec<Arc<DocumentChanges>>,
    redo:Vec<Arc<DocumentChanges>>,
}
impl HistoryCheckpoint {
    pub fn edit_count(&self)->usize{self.undo.len()+self.redo.len()}
    pub fn asset_bytes(&self)->usize{
        self.document.assets().map(|(_,a)|a.bytes.len())
            .chain(self.undo.iter().chain(&self.redo).map(|d|d.history_asset_bytes()))
            .fold(0,usize::saturating_add)
    }
}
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
            fallback_paper:self.fallback_paper,paper_grid:self.paper_grid, last_changes:None,spatial:spatial::SpatialCaches::default(),
            document_revision:self.document_revision,profile:self.profile,authoring_context:self.authoring_context,quick_draw:self.quick_draw,
            input_precision:self.input_precision,screen_extent:self.screen_extent,
            document:self.document.clone(),contributions:self.contributions.detached(),
            undo:vec![],redo:vec![],view:self.view,selection:self.selection.clone(),
            active_layer:self.active_layer,recent_scope_layers:self.recent_scope_layers.clone(),settings:self.settings.clone(),focus:self.focus.clone(),
            control_state:self.control_state.clone(),selection_pivot:self.selection_pivot.clone(),
            requested_tool:None,clipboard:self.clipboard.clone(),clipboard_owner:Arc::new(()),
        }}
    }
    pub fn new(mut document: Document, contributions: Contributions) -> Result<Self> {
        document.objects.finish();
        contributions.validate_known(&document)?;
        let active_layer=document.scoped_layers(None).rev().find(|l|l.visible&&!l.locked).or_else(||document.scoped_layers(None).next()).ok_or("missing page layer")?.id;
        Ok(Self { fallback_paper:Color(255,255,255),paper_grid:paper::PaperGrid::default(), last_changes:None,spatial:spatial::SpatialCaches::default(),document_revision:0, profile:InteractionProfile::default(), authoring_context:AuthoringContext::default(), quick_draw:false, input_precision:1., screen_extent:[1280.,800.], document, contributions, undo: vec![], redo: vec![], view: Viewport::default(), selection: BTreeSet::new(), active_layer,recent_scope_layers:BTreeMap::new(),settings:BTreeMap::new(),focus:None,control_state:BTreeMap::new(),selection_pivot:None,requested_tool:None,clipboard:None,clipboard_owner:Arc::new(()) })
    }
    pub fn document(&self) -> &Document { &self.document }
    pub fn set_paint_catalog(&mut self,catalog:PaintCatalog)->Result<bool>{
        if *self.document.paint_catalog()==catalog{return Ok(false);}
        let mut next=self.document.clone();
        next.set_paint_catalog(catalog)?;
        self.commit_document(next);
        Ok(true)
    }
    pub fn set_named_palette(&mut self,palette:NamedPalette)->Result<bool>{
        if self.document.named_palette.same_slots(&palette){return Ok(false);}
        let mut next=self.document.clone();
        next.set_named_palette(palette)?;
        self.commit_document(next);
        Ok(true)
    }
    /// Explicitly bind a provider-owned paint channel to an exact key.
    /// No key means use the original authored literal color.
    pub fn set_named_color_binding(&mut self,id:u64,key:Option<&str>)->Result<bool>{
        if let Some(key)=key{validate_named_color_key(key)?;}
        let object=self.document.editable_object(id).ok_or("object not editable")?;
        let provider=self.contributions.objects.get(&object.type_id).ok_or("missing object provider")?;
        let payload=provider.0.edit_named_color_binding(object.schema,&object.payload,key)?;
        if *object.payload==payload{return Ok(false);}
        provider.0.validate(object.schema,&payload)?;
        let mut next=self.document.clone();
        next.set_payload(id,payload)?;
        self.commit_document(next);
        Ok(true)
    }
    fn commit_document(&mut self,next:Document){
        let changes=DocumentChanges::between(&self.document,&next,self.document_revision,self.document_revision.wrapping_add(1));
        self.publish_document(next,changes);
    }
    fn publish_document(&mut self,mut next:Document,changes:DocumentChanges){
        let changes=Arc::new(changes);
        // Validation and history capture are complete. Release this owner so an
        // append can reuse the allocation when no external snapshot refers to it.
        self.document.objects=ObjectList::default();
        next.objects.finish();
        self.document=next;
        self.record_changes(changes.clone());
        self.undo.push(changes);
        if self.undo.len()>HISTORY_LIMIT {self.undo.remove(0);}
        self.redo.clear();
    }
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
    pub fn quick_draw(&self)->bool{self.quick_draw}
    pub fn set_quick_draw(&mut self,enabled:bool){self.quick_draw=enabled;}
    pub fn interaction_profile(&self)->InteractionProfile{self.profile}
    /// Explicit tool activation, not a document operation or an undo entry.
    pub fn activate_tool(&mut self,id:&str)->Result<bool>{
        let tool=self.contributions.tools.get(id).ok_or("unknown tool")?.0.as_ref();
        let before=self.authoring_context;
        if let Some(context)=tool.authoring_context(){self.authoring_context=context;}
        let scope=tool.selection_scope(&self.read(id));
        if let Some(scope)=scope{
            let read=self.read(id);
            let selected:BTreeSet<_>=self.selection.iter().copied().filter(|id|scope.accepts(&read,*id)).collect();
            if selected!=self.selection{
                self.selection=selected;
                self.selection_pivot=None;
                self.focus=self.focus.take().filter(|f|self.selection.contains(&f.parent));
                self.control_state.retain(|id,_|self.selection.contains(id));
                return Ok(true);
            }
        }
        Ok(self.authoring_context!=before)
    }
    /// Page changes replace an editor's document but keep the user's scope
    /// and authoring context for the current editing session.
    pub fn inherit_selection_preferences(&mut self,other:&Self){
        self.authoring_context=other.authoring_context;
        for tool in self.contributions.tools(){
            if tool.selection_editor(){
                let scope=other.settings.get(tool.id()).and_then(|s|s.get("scope")).cloned();
                if let Some(current)=self.settings.get_mut(tool.id()).and_then(Value::as_object_mut){
                    if let Some(scope)=scope{current.insert("scope".into(),scope);}else{current.remove("scope");}
                }else if let Some(scope)=scope{
                    self.settings.insert(tool.id().into(),serde_json::json!({"scope":scope}));
                }
            }
        }
    }
    pub fn input_precision(&self)->f64{self.input_precision}
    pub fn screen_extent(&self)->[f64;2]{self.screen_extent}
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
    fn set_layer_focus(&mut self,layer:u64){
        if self.document.layer_scope(self.active_layer)!=self.document.layer_scope(layer){
            self.recent_scope_layers.insert(self.document.layer_scope(self.active_layer),self.active_layer);
            self.selection.clear();self.selection_pivot=None;self.focus=None;self.control_state.clear();
        }
        self.active_layer=layer;
    }
    pub fn focus_frame_layers(&mut self,scope:Option<u64>)->Result<()>{
        if scope.is_some_and(|id|self.document.editable_object(id).is_none()||!self.document.is_layer_scope(id)){
            return Err("frame is not editable".into());
        }
        let d=&self.document;
        let layer=self.recent_scope_layers.get(&scope).copied()
            .filter(|&id|d.layer_scope(id)==scope&&d.layer_access(id,true))
            .or_else(||d.scoped_layers(scope).rev().find(|l|d.layer_access(l.id,true)).map(|l|l.id))
            .or_else(||d.scoped_layers(scope).next().map(|l|l.id)).ok_or("missing frame layers")?;
        self.set_layer_focus(layer);
        Ok(())
    }
    fn scope_tap(&mut self,id:&str,at:Point)->Result<bool>{
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(false);};
        if !tool.0.selection_editor()||tool.0.interaction_status(&self.read(id))?.is_some_and(|s|s.pending){
            return Ok(false);
        }
        let d=&self.document;
        if !d.layers.iter().any(|l|l.frame.is_some()){return Ok(false);}
        let scope=d.layer_scope(self.active_layer);
        let mut target=None;
        'scope_hit: for layer in d.scoped_layers(scope).rev().filter(|l|d.layer_access(l.id,true)){
            for o in d.objects().iter().rev().filter(|o|o.layer==layer.id&&d.is_layer_scope(o.id)){
                let Some(provider)=self.contributions.objects.get(&o.type_id)else{continue;};
                let Some([l,t,r,b])=provider.0.paint_bounds(o.schema,&o.payload)?else{continue;};
                let Some(inv)=o.transform.inverse()else{continue;};
                let p=inv.apply(at);let tol=7./self.view.scale;
                if p.x>=l-tol&&p.x<=r+tol&&p.y>=t-tol&&p.y<=b+tol
                    &&[p.x-l,r-p.x,p.y-t,b-p.y].into_iter().any(|v|v.abs()<=tol){
                    target=Some(o.id);
                    break 'scope_hit;
                }
            }
        }
        if let Some(id)=target{
            self.focus_frame_layers(Some(id))?;
            return Ok(true);
        }
        if let Some(o)=scope.and_then(|scope|d.object(scope)){
            if let Some(provider)=self.contributions.objects.get(&o.type_id){
                if let (Some([l,t,r,b]),Some(inv))=(provider.0.paint_bounds(o.schema,&o.payload)?,o.transform.inverse()){
                    let p=inv.apply(at);
                    if p.x<l||p.x>r||p.y<t||p.y>b{
                        // Tap outside leaves the editing context, never moves
                        // or selects artwork on the same input.
                        self.focus_frame_layers(None)?;
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }
    /// Read-only tool context, also available for host queries and diagnostics.
    pub fn read(&self,id:&str) -> ToolRead<'_> { ToolRead { fallback_paper:self.fallback_paper,paper_grid:self.paper_grid,profile:self.profile,authoring_context:self.authoring_context,quick_draw:self.quick_draw,spatial:Some(&self.spatial),input_precision:self.input_precision,screen_extent:self.screen_extent, document: &self.document, contributions: &self.contributions, view: self.view, selection: &self.selection, active_layer:self.active_layer,settings:self.settings.get(id).unwrap_or(&Value::Null),focus:self.focus.as_ref(),control_state:&self.control_state,selection_pivot:self.selection_pivot.as_ref(),clipboard:self.clipboard.as_ref(),clipboard_owner:Some(&self.clipboard_owner) } }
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
        if !tool.surfaces().contains(&WHEEL_SURFACE) { return Ok(None); }
        match panel {
            Some(panel)=>tool.radial_layout(&self.read(id)).resolve(panel),
            None=>Ok(None),
        }
    }
    pub fn row_panel(&self,id:&str)->Result<Option<RowPanel>>{
        self.contributions.tools.get(id).ok_or("unknown tool")?.0.row_panel(&self.read(id))
    }
    pub fn take_requested_tool(&mut self)->Option<String>{self.requested_tool.take()}
    pub fn clipboard(&self)->Option<&ClipboardFragment>{self.clipboard.as_ref()}
    pub fn set_clipboard(&mut self,value:Option<ClipboardFragment>){self.clipboard=value;}
    /// Frontend paper preference used only to present non-authored overlays.
    /// The document's own paper takes precedence and is never mutated here.
    pub fn set_fallback_paper(&mut self,color:Color)->bool {
        if self.fallback_paper==color{return false;}
        self.fallback_paper=color;true
    }
    pub fn set_paper_grid(&mut self,grid:paper::PaperGrid){self.paper_grid=grid;}
    /// A page switch replaces the editor and clears transient gesture state.
    /// Keep a tool's chosen snap mode in this notebook session; the current
    /// sheet masks unsupported modes, without losing the choice on return.
    pub fn inherit_paper_snap_preferences(&mut self, from: &Self) {
        for (tool, settings) in &from.settings {
            if let Some(mode) = settings["style"]["snap_to_paper"].as_str() {
                self.settings.insert(tool.clone(), serde_json::json!({"style":{"snap_to_paper":mode}}));
            }
        }
    }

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
            let mut sections=vec![ContextSection{tool:id.into(),menu,open_settings:None}];
            self.append_selection_context(id,self.view.to_document(screen),&mut sections)?;
            return Ok(Some(RoutedMenu{sections}));
        }
        let mut sections=vec![];
        if global{
            for tool in self.contributions.tools().filter(|t|t.id()!=id&&t.global_context_menu()){
                if let Some(menu)=self.context_menu(tool.id(),screen)?.filter(|m|!m.choices.is_empty()){
                    sections.push(ContextSection{tool:tool.id().into(),menu,open_settings:None});
                }
            }
        }
        Ok((!sections.is_empty()).then_some(RoutedMenu{sections}))
    }
    pub fn hold_settings(&self,id:&str,screen:Point)->Result<Option<RoutedMenu>>{
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(None);};
        if !screen.x.is_finite()||!screen.y.is_finite(){return Err("invalid hold point".into());}
        let at=self.view.to_document(screen);
        Ok(tool.0.hold_settings(&self.read(id),at)?.map(|command|RoutedMenu{sections:vec![ContextSection{
            tool:id.into(),menu:ToolMenu{title:tool.0.label().into(),choices:vec![]},open_settings:Some(command),
        }]}))
    }
    /// Pen holds may target explicit settings, or invoke the active
    /// selection editor. Never divert an ordinary drawing stroke.
    pub fn pen_context_menu(&self,id:&str,screen:Point)->Result<Option<RoutedMenu>>{
        if let Some(settings)=self.hold_settings(id,screen)?{return Ok(Some(settings));}
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(None);};
        if !tool.0.selection_editor(){return Ok(None);}
        if !screen.x.is_finite()||!screen.y.is_finite(){return Err("invalid context point".into());}
        if construction::selection_handle_hit(&self.read(id),self.view.to_document(screen))?{return Ok(None);}
        self.routed_context_menu(id,screen,false)
    }
    pub fn keyboard_selection_context(&self,id:&str)->Result<Option<(Point,RoutedMenu)>>{
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(None);};
        if !tool.0.selection_editor()||self.selection.is_empty(){return Ok(None);}
        let at=group_frame(&self.read(id))?.map(|frame|self.view.to_screen(frame.pivot())).unwrap_or_else(||
            Point::new(self.screen_extent[0]/2.,self.screen_extent[1]/2.));
        Ok(self.explicit_selection_context(id,at)?.map(|menu|(at,menu)))
    }
    /// Context holds distinguish an actual handle from a tool merely
    /// declaring that it accepts finger input anywhere on the canvas.
    pub fn touch_context_menu(&self,id:&str,screen:Point)->Result<(bool,Option<RoutedMenu>)>{
        if !screen.x.is_finite()||!screen.y.is_finite(){return Err("invalid context point".into());}
        if self.control_hit(id,screen)?{
            // A stationary finger can hold on a selection handle, but a
            // drag still edits it. Other tools keep their control precedence.
            let menu=self.explicit_selection_context(id,screen)?;
            return Ok((menu.is_none(),menu));
        }
        Ok((false,self.routed_context_menu(id,screen,true)?))
    }
    fn explicit_selection_context(&self,id:&str,screen:Point)->Result<Option<RoutedMenu>>{
        if !screen.x.is_finite()||!screen.y.is_finite(){return Err("invalid context point".into());}
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(None);};
        if !tool.0.selection_editor()||self.selection.is_empty(){return Ok(None);}
        let ctx=self.read(id);
        let Some(menu)=tool.0.selection_context_menu(&ctx,self.view.to_document(screen))?.filter(|m|!m.choices.is_empty())else{return Ok(None);};
        let mut sections=vec![ContextSection{tool:id.into(),menu,open_settings:None}];
        self.append_selection_context(id,self.view.to_document(screen),&mut sections)?;
        Ok(Some(RoutedMenu{sections}))
    }
    /// Add declared tools' selection-specific actions without displacing
    /// the editor's local menu or admitting unrelated global context.
    fn append_selection_context(&self,id:&str,at:Point,sections:&mut Vec<ContextSection>)->Result<()> {
        if self.selection.is_empty()||!self.contributions.tools.get(id).is_some_and(|t|t.0.selection_editor()){
            return Ok(());
        }
        for tool in self.contributions.tools().filter(|t|t.id()!=id&&!t.selection_editor()&&t.global_context_menu()){
            if let Some(menu)=tool.selection_context_menu(&self.read(tool.id()),at)?.filter(|m|!m.choices.is_empty()){
                sections.push(ContextSection{tool:tool.id().into(),menu,open_settings:None});
            }
        }
        Ok(())
    }
    pub fn menu(&self,id:&str)->Result<Option<ToolMenu>>{
        self.contributions.tools.get(id).ok_or("unknown tool")?.0.menu(&self.read(id))
    }
    pub fn print_regions(&self)->Result<Vec<[f64;4]>>{
        let mut regions=vec![];
        for layer in self.document.visible_layers(){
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
        let scope=self.document.layer_scope(self.active_layer);
        if self.document.layer(self.active_layer).is_none(){
            if let Some(&root)=self.recent_scope_layers.get(&None).filter(|&&id|self.document.layer_access(id,true)){
                self.active_layer=root;return;
            }
        }
        if !self.document.layer_access(self.active_layer,true){
            if let Some(l)=self.document.scoped_layers(scope).rev().find(|l|self.document.layer_access(l.id,true))
                .or_else(||self.document.scoped_layers(scope).next()){self.active_layer=l.id;}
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
        next.objects.begin();
        let mut view = self.view;
        let mut selection = self.selection.clone();
        let mut active_layer=self.active_layer;
        let mut settings=self.settings.get(id).cloned().unwrap_or(Value::Null);
        let mut focus=self.focus.clone();
        let mut control_state=self.control_state.clone();
        let mut clipboard=self.clipboard.clone();
        edit(tool.0.as_ref(),&mut ToolContext { initial_spatial:Some(&self.spatial),gesture_origin:origin, fallback_paper:self.fallback_paper,paper_grid:self.paper_grid,profile:self.profile,authoring_context:self.authoring_context,quick_draw:self.quick_draw,input_precision:self.input_precision,screen_extent:self.screen_extent, document: &mut next, contributions: &self.contributions, layer, view: &mut view, selection: &mut selection, active_layer:&mut active_layer,settings:&mut settings,focus:&mut focus,control_state:&mut control_state,selection_pivot:self.selection_pivot.as_ref(),clipboard:&mut clipboard,clipboard_owner:Some(&self.clipboard_owner) })?;
        // Pure viewport/selection/settings operations do not change the
        // already-validated document. Avoid attachment scans, envelope
        // validation and provider lookups in these frequent transactions.
        let document_changed=!next.same_snapshot(&self.document);
        let append=if document_changed{
            let independent=self.document.independent_append_start(&next);
            if let Some(start)=independent.filter(|&start|{
                // A gesture starting inside a container can attach this
                // suffix and resize other members, so use general reconciliation.
                !next.objects.suffix(start).iter().any(|o|o.layer==layer)||
                    origin.is_none()
            }){
                Some(start)
            }else if let (Some(start),Some(at))=(independent,origin){
                (self.spatial.containers.slot_at(&self.contributions,&self.document,at,layer)?.is_none()).then_some(start)
            }else{None}
        }else{None};
        if let Some(start)=append{
            let scope=self.document.layer_scope(self.active_layer);
            for o in next.objects.suffix(start){
                if next.layer_scope(o.layer)!=scope{return Err("creation targets a different frame".into());}
                // Prior object, layer and resource IDs are all below old
                // next_id; the sequential suffix proves new IDs unique.
                next.validate_object_envelope(o,next.layer(o.layer).is_some(),true)?;
                if let Some(provider)=self.contributions.objects.get(&o.type_id){provider.0.validate(o.schema,&o.payload)?;}
            }
        }else if document_changed{
            self.document.validate_scoped_edit(&next,self.document.layer_scope(self.active_layer))?;
            reconcile_layout(&self.contributions,&self.document,&mut next,origin,layer)?;
            reconcile_geometry_bindings(&self.contributions,&self.document,&mut next)?;
            self.contributions.validate_changes(&next,Some(&self.document))?;
        }
        view.validate()?;
        let edit_scope=next.layer_scope(active_layer);
        if edit_scope!=self.document.layer_scope(self.active_layer)&&next.layer(active_layer).is_some(){
            if let Some(&remembered)=self.recent_scope_layers.get(&edit_scope)
                .filter(|&&id|next.layer_scope(id)==edit_scope&&next.layer_access(id,true)){
                active_layer=remembered;
            }
        }
        selection.retain(|id|next.editable_object(*id).is_some_and(|o|next.layer_scope(o.layer)==edit_scope));
        let changed = document_changed && !next.same_snapshot(&self.document);
        let previous_scope=self.document.layer_scope(self.active_layer);
        let previous_layer=self.active_layer;
        if let Some(start)=append{
            let changes=DocumentChanges::appended(&next,start,self.document_revision,self.document_revision.wrapping_add(1));
            self.publish_document(next,changes);
        }else if changed {self.commit_document(next);}
        if previous_scope!=edit_scope{self.recent_scope_layers.insert(previous_scope,previous_layer);}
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
        if (b.x-a.x).hypot(b.y-a.y)*self.view.scale<=3.&&self.scope_tap(id,a)?{return Ok(false);}
        let Some(input) = self.contributions.gesture(id).ok_or("unknown gesture tool")?.commit_input(samples,&self.read(id),previous)? else{return Ok(false);};
        self.apply_transaction(id,layer,Some(a),|tool,ctx|tool.apply(ctx,input))
    }
    pub fn contact_preview(&self,id:&str,samples:&[PointerSample],previous:Option<&PreviewHistory>)->Result<Option<GesturePreview>>{
        let (a,_)=gesture_points(samples,&self.read(id))?;
        if self.pivot_drag(id,a,a)?.is_some()||self.control_at(id,a)?.is_some(){return Ok(None);}
        let read=self.read(id);
        let mut result=self.contributions.gesture(id).ok_or("unknown gesture tool")?.contact_preview(&read,samples,previous)?;
        if let Some(preview)=result.as_mut(){
            self.restore_preview_references(id,&read,preview)?;
        }
        Ok(result)
    }
    fn restore_preview_references(&self,id:&str,read:&ToolRead<'_>,preview:&mut GesturePreview)->Result<()>{
        if !preview.replace_overlay{return Ok(());}
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(());};
        if !tool.0.selection_reference_overlay()||!read.selection_references_visible(tool.0.selection_scope(read))?{
            return Ok(());
        }
        // Both preview backends replace the overlay. Keep surviving guides,
        // but do not paint old paths for erased or explicitly redrawn references.
        let mut excluded=preview.hidden_objects.clone();
        excluded.extend(preview.reference_overrides.iter().copied());
        let mut refs=vec![];
        read.reference_overlay_transformed(&mut refs,&excluded,&preview.object_transforms)?;
        refs.append(&mut preview.paths);
        preview.paths=refs;
        Ok(())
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
        let read=self.read(id);
        if let Some(hit)=self.control_at(id,a)?{
            let mut result=GesturePreview::new(self.view);
            if hit.previews() {
              if let Some(command)=hit.command(a,b,self.view){
                let mut next=self.document.clone();let mut view=self.view;let mut selection=self.selection.clone();
                let mut active_layer=self.active_layer;let mut settings=self.settings.get(id).cloned().unwrap_or(Value::Null);let mut focus=self.focus.clone();let mut control_state=self.control_state.clone();let mut clipboard=self.clipboard.clone();
                if apply_control(&mut ToolContext{initial_spatial:None,gesture_origin:None,fallback_paper:self.fallback_paper,paper_grid:self.paper_grid,profile:self.profile,authoring_context:self.authoring_context,quick_draw:self.quick_draw,input_precision:self.input_precision,screen_extent:self.screen_extent,document:&mut next,contributions:&self.contributions,layer:self.active_layer,view:&mut view,selection:&mut selection,active_layer:&mut active_layer,settings:&mut settings,focus:&mut focus,control_state:&mut control_state,selection_pivot:self.selection_pivot.as_ref(),clipboard:&mut clipboard,clipboard_owner:Some(&self.clipboard_owner)},&hit,command).is_ok()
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
                    let read=ToolRead{fallback_paper:self.fallback_paper,paper_grid:self.paper_grid,profile:self.profile,authoring_context:self.authoring_context,quick_draw:self.quick_draw,spatial:None,input_precision:self.input_precision,screen_extent:self.screen_extent,document:&next,contributions:&self.contributions,view,selection:&selection,active_layer,settings:&settings,focus:focus.as_ref(),control_state:&control_state,selection_pivot:self.selection_pivot.as_ref(),clipboard:clipboard.as_ref(),clipboard_owner:Some(&self.clipboard_owner)};
                    // Tool overlays may include geometry-relative affordances
                    // (for example ports on the resized container).
                    result.paths=self.overlay_for(id,&read)?;
                    draw_hover(&read,b,&mut result.paths)?;
                }
              }
            }
            return Ok(result);
        }
        let gesture = self.contributions.gesture(id).ok_or("unknown gesture tool")?;
        let mut result=gesture.preview_samples(&self.read(id),samples,previous)?;
        let scope_moves=result.object_transforms.iter().filter(|(id,_)|self.document.is_layer_scope(**id))
            .map(|(&id,&t)|(id,t)).collect::<Vec<_>>();
        for (frame,transform) in scope_moves{
            if let Some(base)=self.document.object(frame).and_then(|o|o.transform.inverse()){
                for id in self.document.frame_descendants(frame){
                    if let Some(o)=self.document.object(id){
                        result.object_transforms.insert(id,o.transform.then(base).then(transform));
                    }
                }
            }
        }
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
        preview_geometry_transforms(&self.contributions,&self.document,&mut result,self.screen_extent,self.fallback_paper)?;
        self.restore_preview_references(id,&read,&mut result)?;
        result.view.validate()?;
        Ok(result)
    }
    pub fn interaction_prompt(&self,id:&str)->Result<Option<InlineTextPrompt>>{
        match self.contributions.tools.get(id){Some(t)=>t.0.interaction_prompt(&self.read(id)),None=>Ok(None)}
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
            if tool.0.selection_reference_overlay()&&read.selection_references_visible(tool.0.selection_scope(read))?{
                read.reference_overlay(&mut out)?;
            }
            tool.0.overlay(read, &mut out)?;
        }
        if self.controls_enabled(id){draw_controls(read,&mut out)?;}
        if let Some(frame)=read.document.layer_scope(read.active_layer).and_then(|id|read.document.object(id)){
            if let Some(provider)=self.contributions.objects.get(&frame.type_id){
                if let Some([l,t,r,b])=provider.0.paint_bounds(frame.schema,&frame.payload)?{
                    let mut points=[Point::new(l,t),Point::new(r,t),Point::new(r,b),Point::new(l,b)]
                        .into_iter().map(|p|frame.transform.apply(p));
                    let mut path=vec![PathCommand::Move(points.next().unwrap())];
                    path.extend(points.map(PathCommand::Line));path.push(PathCommand::Close);
                    out.push(Primitive::Path{commands:path,fill:None,stroke:Some(Stroke{color:Color(97,153,232),
                        width:2./read.view.scale,opacity:0.91})});
                }
            }
        }
        Ok(out)
    }
    fn pivot_drag(&self,id:&str,a:Point,b:Point)->Result<Option<SelectionPivot>>{
        let Some(tool)=self.contributions.tools.get(id)else{return Ok(None);};
        let read=self.read(id);
        let Some(frame)=tool.0.selection_pivot_frame(&read)?else{return Ok(None);};
        let pivot=selection_pivot_drag(&read,frame,a,b)?;
        // A visible semantic handle takes precedence over a coincident pivot ring.
        if pivot.is_some()&&(construction::selection_handle_hit(&read,a)?||self.control_at(id,a)?.is_some()){
            return Ok(None);
        }
        Ok(pivot)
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
    pub fn can_undo(&self)->bool{!self.undo.is_empty()}
    pub fn can_redo(&self)->bool{!self.redo.is_empty()}
    pub fn take_history(&mut self)->Option<HistoryCheckpoint>{
        if !self.can_undo()&&!self.can_redo(){return None;}
        Some(HistoryCheckpoint{document:self.document.clone(),undo:std::mem::take(&mut self.undo),redo:std::mem::take(&mut self.redo)})
    }
    /// A changed file or reuse of the wrong page ID invalidates the history.
    pub fn restore_history(&mut self, checkpoint:HistoryCheckpoint)->bool{
        if self.can_undo()||self.can_redo(){return false;}
        if !self.document.same_snapshot(&checkpoint.document){
            // The compact JSON parser can round a persisted coordinate by
            // one ULP. Compare the saved projection, not a fuzzy geometry
            // tolerance, before restoring deltas to their exact snapshot.
            let round_trip=serde_json::to_vec(&checkpoint.document).ok()
                .and_then(|bytes|serde_json::from_slice::<Document>(&bytes).ok());
            if !round_trip.is_some_and(|mut saved|{
                saved.assets=checkpoint.document.assets.clone();
                self.document.same_snapshot(&saved)
            }){return false;}
        }
        self.document=checkpoint.document;
        self.undo=checkpoint.undo;
        self.redo=checkpoint.redo;
        true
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
    pub fn placement_bounds(&self,id:u64)->Result<Option<[f64;4]>>{
        let Some(o)=self.document.object(id)else{return Ok(None);};
        self.contributions.hit_bounds(o)
    }
    /// Explicit placement management, independent of the canvas tool's focus.
    pub fn rename_placement(&mut self,id:u64,name:&str)->Result<()>{
        let mut next=self.document.clone();
        next.name_placement(id,name)?;
        if !next.same_snapshot(&self.document){self.commit_document(next);}
        Ok(())
    }
    pub fn delete_placement(&mut self,id:u64)->Result<()>{
        self.document.editable_object(id).ok_or("frame is hidden or locked")?;
        let mut next=self.document.clone();
        next.remove(id)?;
        self.commit_document(next);
        self.selection.retain(|id|self.document.object(*id).is_some());
        self.focus=None;self.control_state.clear();self.selection_pivot=None;
        self.reconcile_layer();
        Ok(())
    }
    pub fn duplicate_placement(&mut self,id:u64,name:&str,delta:Point)->Result<u64>{
        if !valid_display_name(name)||!delta.x.is_finite()||!delta.y.is_finite(){return Err("invalid placement copy".into());}
        let mut next=self.document.clone();
        let root=next.editable_object(id).ok_or("frame is hidden or locked")?;
        if root.attachment.is_some(){return Err("select the enclosing frame first".into());}
        let mut objects=next.frame_descendants(id);
        objects.insert(id);
        // Include layout-owned objects, not arbitrary geometry consumers.
        let mut attached=BTreeMap::<u64,Vec<u64>>::new();
        for o in next.objects.iter(){
            if let Some(a)=&o.attachment{attached.entry(a.parent).or_default().push(o.id);}
        }
        let mut queue=objects.iter().copied().collect::<Vec<_>>();
        while let Some(parent)=queue.pop(){
            if let Some(children)=attached.get(&parent){
                for &child in children{if objects.insert(child){queue.push(child);}}
            }
        }
        let source_layers=next.layers.iter().filter(|l|l.frame.is_some_and(|f|objects.contains(&f))).cloned().collect::<Vec<_>>();
        let mut source_objects=next.objects.iter().filter(|o|objects.contains(&o.id)).cloned().collect::<Vec<_>>();
        if source_objects.len()>50_000{return Err("frame is too large to duplicate in one operation".into());}
        let mut keys=objects;
        keys.extend(source_layers.iter().map(|l|l.id));
        let mut remap=BTreeMap::new();
        // Keep ownership's allocation order, independent of paint or stack order.
        for key in keys{remap.insert(key,next.allocate()?);}
        let new_id=remap[&id];
        for mut layer in source_layers{
            layer.id=remap[&layer.id];
            layer.frame=layer.frame.map(|owner|remap[&owner]);
            Arc::make_mut(&mut next.layers).push(layer);
        }
        for o in &mut source_objects{
            o.remap_relations(&remap)?;
            if o.id==id{o.display_name=Some(name.into());}
            o.id=remap[&o.id];
            o.layer=remap.get(&o.layer).copied().unwrap_or(o.layer);
            o.transform=o.transform.then(Transform::translation(delta));
        }
        next.objects.make_mut().extend(source_objects);
        self.contributions.validate_changes(&next,Some(&self.document))?;
        self.commit_document(next);
        Ok(new_id)
    }
    pub fn render(&self) -> Result<Scene> {render_document(&self.document,&self.contributions)}
    pub fn render_subset(&self,ids:&BTreeSet<u64>)->Result<Scene>{
        if ids.is_empty(){return Ok(Scene::default());}
        // Most frontend deltas touch one placement. Preserve stable
        // document paint order without rescanning all offscreen objects.
        if ids.len()<=16&&self.document.objects.len()>ids.len()*8{
            let d=&self.document;
            let order:BTreeMap<_,_>=d.visible_layers().enumerate().map(|(rank,l)|(l.id,rank)).collect();
            let mut selected=ids.iter().filter_map(|&id|{
                let index=d.object_position(id)?;
                let o=&d.objects[index];
                let rank=*order.get(&o.layer)?;
                (!o.geometry_unavailable).then_some((rank,index,o))
            }).collect::<Vec<_>>();
            selected.sort_unstable_by_key(|&(rank,index,_)|(rank,index));
            let mut scene=Scene::default();
            for (_,_,o) in selected{append_rendered_object(d,&self.contributions,o,&mut scene)?;}
            return Ok(scene);
        }
        render_filtered(&self.document,&self.contributions,Some(ids))
    }
    pub fn visible_objects(&self)->impl Iterator<Item=&Object>{
        self.document.visible_layers().flat_map(|l|self.document.objects().iter().filter(move|o|o.layer==l.id&&!o.geometry_unavailable))
    }
}
impl Object{
    fn same_content(&self,other:&Self)->bool{
        (self.same_render(other)&&self.display_name==other.display_name&&self.layer==other.layer&&self.construction==other.construction&&self.attachment==other.attachment&&self.geometry_bindings==other.geometry_bindings&&self.remove_with_geometry_source==other.remove_with_geometry_source&&self.lifetime==other.lifetime&&self.intersection==other.intersection&&self.region_source==other.region_source&&self.path_source==other.path_source&&self.layout_base==other.layout_base)||self==other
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
        for layer in document.visible_layers() {
            for o in document.objects().iter().filter(|o| o.layer == layer.id) {
                if o.geometry_unavailable||ids.is_some_and(|ids|!ids.contains(&o.id)){continue;}
                append_rendered_object(document,contributions,o,&mut scene)?;
            }
        }
        Ok(scene)
}

fn append_rendered_object(document:&Document,contributions:&Contributions,o:&Object,scene:&mut Scene)->Result<()>{
    if let Some(primitives)=contributions.object_paths(o)? {
        for p in primitives.iter() {
            if let Primitive::Image{asset,rect}=p {
                if !o.resources.contains(asset) || !rect.iter().all(|v|v.is_finite()) || rect[2]<=0. || rect[3]<=0. {return Err("invalid image primitive".into());}
            }
        }
        contributions.remember_hit_bounds(o,&primitives)?;
        let mut paths=primitives.as_ref().clone();
        if let Some(resolved)=contributions.resolved_named_color(o,document.named_palette()){
            resolved.paint_primitives(&mut paths);
        }
        scene.groups.push((o.transform, paths,Some(o.id)));
    } else { scene.unavailable.push(o.id); }
    Ok(())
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
    let mut paint_serial = 0;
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
                Primitive::PaintedPath { commands, paint } => {
                    paint_serial += 1;
                    paint::svg_painted_path(&mut out, paint_serial, commands, paint);
                }
                Primitive::Path { commands, fill, stroke } => {
                    let data = paint::path_data(commands);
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
    let payload = encode_document_payload(document)?;
    write_legacy_file(rusqlite::Connection::open(path)?,document,payload)
}

/// First save only: claim a previously unused path without overwriting a
/// file created there after the editor opened.
pub fn save_new(path:impl AsRef<Path>,document:&Document)->Result<()> {
    document.validate()?;
    let payload=encode_document_payload(document)?;
    let path=path.as_ref();
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let result=(||write_legacy_file(rusqlite::Connection::open_with_flags(
        path,rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?,document,payload))();
    if result.is_err(){let _=std::fs::remove_file(path);}
    result
}

fn write_legacy_file(mut db:rusqlite::Connection,document:&Document,payload:Vec<u8>)->Result<()> {
    let tx = db.transaction()?;
    initialize_legacy_document(&tx,document,payload)?;
    tx.commit()?; Ok(())
}
fn initialize_legacy_document(tx:&rusqlite::Transaction<'_>,document:&Document,payload:Vec<u8>) -> Result<()> {
    tx.execute_batch("CREATE TABLE IF NOT EXISTS document (id INTEGER PRIMARY KEY CHECK(id=1), version INTEGER NOT NULL, payload BLOB NOT NULL); CREATE TABLE IF NOT EXISTS assets (id INTEGER PRIMARY KEY,mime TEXT NOT NULL,data BLOB NOT NULL);")?;
    write_legacy_document(tx, document, payload)
}

const MAX_DOCUMENT_PAYLOAD: usize = 64 * 1024 * 1024;

fn encode_document_payload(document: &Document) -> Result<Vec<u8>> {
    struct BoundedPayload(Vec<u8>);
    impl std::io::Write for BoundedPayload {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > MAX_DOCUMENT_PAYLOAD - self.0.len() {
                return Err(std::io::Error::other("document payload exceeds limit"));
            }
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    let mut buffer = BoundedPayload(Vec::new());
    serde_json::to_writer(&mut buffer, document)?;
    Ok(buffer.0)
}

fn save_legacy_document(tx: &rusqlite::Transaction<'_>, document: &Document) -> Result<()> {
    write_legacy_document(tx, document, encode_document_payload(document)?)
}

fn write_legacy_document(tx: &rusqlite::Transaction<'_>, document: &Document, payload: Vec<u8>) -> Result<()> {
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
    tx.execute("INSERT INTO document (id,version,payload) VALUES (1,2,?1) ON CONFLICT(id) DO UPDATE SET version=excluded.version,payload=excluded.payload", [payload])?;
    Ok(())
}
pub fn load(path: impl AsRef<Path>) -> Result<Document> {
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    load_legacy_document(&db)
}

fn load_legacy_document(db: &rusqlite::Connection) -> Result<Document> {
    let payload_len:i64=db.query_row("SELECT length(payload) FROM document WHERE id=1",[],|r|r.get(0))?;
    if !(1..=MAX_DOCUMENT_PAYLOAD as i64).contains(&payload_len){return Err("document payload exceeds limit".into());}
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
