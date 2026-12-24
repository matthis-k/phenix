//! Read-side relationship roles. Structural references still belong to their
//! serialized relation types; this projection is not a storage or remap API.
use super::{Object, RegionRelation};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum RelationRole{
    Handle,
    RequiredHandle,
    Intersection,
    Path,
    Region,
    Attachment,
}

impl RelationRole{
    pub(crate) fn cascades_on_removal(self)->bool{
        matches!(self,Self::Path|Self::Attachment|Self::RequiredHandle)
    }

    /// The original source identity survives a split. Incoming handle
    /// bindings may still resolve it; other source roles require a policy.
    pub(crate) fn blocks_source_split(self)->bool{
        !matches!(self,Self::Handle|Self::RequiredHandle)
    }
}

impl Object{
    pub(crate) fn remap_relations(&mut self,ids:&std::collections::BTreeMap<u64,u64>)->super::Result<()>{
        let translate=|value:&mut u64|->super::Result<()>{
            *value=*ids.get(value).ok_or("a defining object is outside the copied frame")?;Ok(())
        };
        if let Some(a)=&mut self.attachment{translate(&mut a.parent)?;}
        for a in self.geometry_bindings.values_mut(){translate(&mut a.object_id)?;}
        if let Some(relation)=&mut self.intersection{
            for a in &mut relation.curves{translate(&mut a.object_id)?;}
        }
        if let Some(relation)=&mut self.region_source{relation.remap(ids)?;}
        if let Some(source)=&mut self.path_source{translate(source)?;}
        Ok(())
    }
    pub fn has_geometry_dependencies(&self)->bool{
        // A declared but malformed empty region must still get validated.
        !self.geometry_bindings.is_empty()||self.intersection.is_some()||self.region_source.is_some()||self.path_source.is_some()
    }

    pub(crate) fn relation_sources(&self,include:impl Fn(RelationRole)->bool)->impl Iterator<Item=(RelationRole,u64)>+'_{
        use RelationRole::*;
        // Select roles before flattening, so ownership-only queries do not
        // walk bindings or region spans they will never consume.
        let role=if self.remove_with_geometry_source{RequiredHandle}else{Handle};
        include(role).then_some(&self.geometry_bindings).into_iter().flat_map(move |b|b.values().map(move |a|(role,a.object_id)))
            .chain(self.intersection.as_ref().filter(|_|include(Intersection)).into_iter().flat_map(|r|r.curves.iter().map(|a|(Intersection,a.object_id))))
            .chain(self.path_source.filter(|_|include(Path)).map(|id|(Path,id)))
            .chain(self.region_source.as_ref().filter(|_|include(Region)).into_iter().flat_map(RegionRelation::sources).map(|id|(Region,id)))
            .chain(self.attachment.as_ref().filter(|_|include(Attachment)).map(|a|(Attachment,a.parent)))
    }

    pub fn geometry_sources(&self)->impl Iterator<Item=u64>+'_{
        self.relation_sources(|role|role!=RelationRole::Attachment).map(|(_,id)|id)
    }
}

/// Read-side lookup for highlighting direct dependents on pointer hover.
#[derive(Default)]
pub(crate) struct GeometryDependents(std::sync::OnceLock<std::collections::BTreeMap<u64,std::collections::BTreeSet<u64>>>);

impl GeometryDependents {
    pub(crate) fn of(&self, document:&super::Document, source:u64)->impl Iterator<Item=u64>+'_ {
        self.0.get_or_init(||{
            let mut by_source=std::collections::BTreeMap::<_,std::collections::BTreeSet<_>>::new();
            for object in document.objects(){
                for source in object.geometry_sources(){by_source.entry(source).or_default().insert(object.id);}
            }
            by_source
        }).get(&source).into_iter().flatten().copied()
    }

    pub(crate) fn update(&mut self, changes:&super::DocumentChanges) {
        let Some(index)=self.0.get_mut() else { return; };
        for (&dependent,change) in &changes.objects{
            let old=||change.before.iter().flat_map(Object::geometry_sources);
            let new=||change.after.iter().flat_map(Object::geometry_sources);
            if old().eq(new()){continue;}
            for source in old(){
                if let std::collections::btree_map::Entry::Occupied(mut entry)=index.entry(source){
                    entry.get_mut().remove(&dependent);
                    if entry.get().is_empty(){entry.remove();}
                }
            }
            for source in new(){index.entry(source).or_default().insert(dependent);}
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{Attachment,CurveIntersection,CurveLocation,CurveSpan,Document,FeatureCoordinate,GeometryAnchor,RegionPath,RegionSpan};
    use serde_json::Value;
    use std::collections::BTreeSet;

    fn add(d:&mut Document,layer:u64)->u64{
        d.insert(layer,"test.object",1,Value::Null).unwrap()
    }
    fn object(d:&mut Document,id:u64)->&mut Object{
        d.objects.make_mut().iter_mut().find(|o|o.id==id).unwrap()
    }

    #[test]
    fn path_and_layout_cascade_but_handle_binding_detaches(){
        let mut d=Document::default();
        let other_layer=d.add_layer("other").unwrap();
        let source=add(&mut d,0);
        let path=add(&mut d,0);
        let child=add(&mut d,other_layer);
        let handle=add(&mut d,0);
        object(&mut d,path).path_source=Some(source);
        object(&mut d,child).attachment=Some(Attachment{parent:path,slot:"child".into()});
        object(&mut d,handle).geometry_bindings.insert("position".into(),GeometryAnchor{weak:false,
            object_id:source,feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null},
        });
        assert_eq!(d.object(child).unwrap().relation_sources(|_|true).collect::<Vec<_>>(),vec![(RelationRole::Attachment,path)]);
        assert_eq!(d.object(child).unwrap().geometry_sources().count(),0);
        d.set_layer_locked(other_layer,true).unwrap();
        assert_eq!(d.remove(source).unwrap_err().to_string(),"child layer locked");
        assert_eq!(d.objects().len(),4);
        d.set_layer_locked(other_layer,false).unwrap();
        assert_eq!(d.removal_closure(&BTreeSet::from([source])).unwrap(),BTreeSet::from([source,path,child]));
        d.remove(source).unwrap();
        assert!(d.object(handle).unwrap().geometry_bindings.is_empty());
    }

    #[test]
    fn incoming_handle_preserves_first_fragment_identity_but_path_blocks_split(){
        let mut d=Document::default();
        let source=add(&mut d,0);
        let handle=add(&mut d,0);
        object(&mut d,handle).geometry_bindings.insert("position".into(),GeometryAnchor{weak:false,
            object_id:source,feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null},
        });
        let fragments=d.replace_fragments(source,vec![Value::Null,Value::Bool(true)]).unwrap();
        assert_eq!(fragments[0],source);
        assert_eq!(d.object(handle).unwrap().geometry_sources().collect::<Vec<_>>(),vec![source]);
        let path=add(&mut d,0);
        object(&mut d,path).path_source=Some(source);
        assert!(d.replace_fragments(source,vec![Value::Null,Value::Null]).is_err());
    }
    #[test]
    fn intersection_and_region_block_source_removal_atomically(){
        let mut d=Document::default();
        let a=add(&mut d,0);
        let b=add(&mut d,0);
        let region=add(&mut d,0);
        let intersection=add(&mut d,0);
        object(&mut d,region).region_source=Some(RegionRelation{
            error:0.01,paths:vec![RegionPath{closed:false,spans:vec![RegionSpan{
                span:CurveSpan{object_id:a,feature:"curve".into(),start:0.,end:1.},crossings:[None,None],
            }]}],
        });
        object(&mut d,intersection).intersection=Some(CurveIntersection{
            curves:[a,b].map(|object_id|CurveLocation{object_id,feature:"curve".into(),coordinate:Value::from(0.5)}),
            orientation:1,
        });
        // The intersection takes diagnostic precedence even though the
        // region occurs first in paint order.
        assert!(d.remove(a).unwrap_err().to_string().contains("dependent intersection"));
        assert_eq!(d.objects().len(),4);
        d.remove(intersection).unwrap();
        assert!(d.remove(a).unwrap_err().to_string().contains("dependent segment or area"));
        assert_eq!(d.objects().len(),3);
        d.remove_many(&BTreeSet::from([a,region])).unwrap();
        assert_eq!(d.objects().iter().map(|o|o.id).collect::<Vec<_>>(),vec![b]);
    }

}

// The historical stock writer marked generated guide points in construction data.
// Independent providers own their settings, including those in unversioned files.
#[derive(serde::Deserialize)]
pub(super) struct StoredDocument {
    #[serde(default)] object_lifetime_version: u8,
    next_id: u64,
    layers: std::sync::Arc<Vec<super::Layer>>,
    objects: Vec<Object>,
    #[serde(default)] measurement: super::MeasurementSettings,
    #[serde(default)] named_palette: super::NamedPalette,
    #[serde(default)] paint_catalog: super::PaintCatalog,
}
impl From<StoredDocument> for super::Document {
    fn from(mut record: StoredDocument) -> Self {
        if record.object_lifetime_version==0 {
            for item in record.objects.iter_mut().filter(|o|o.type_id=="phenix.geometry.guide.point") {
                let Some(settings)=item.construction.as_mut().and_then(serde_json::Value::as_object_mut) else {continue};
                if settings.get("generated_defining_point")==Some(&serde_json::Value::Bool(true)) {
                    settings.remove("generated_defining_point");
                    if settings.is_empty(){item.construction=None;}
                    item.lifetime=super::ObjectLifetime::OwnedByGeometryUsers;
                }
            }
        }
        Self {object_lifetime_version:record.object_lifetime_version.max(1),next_id:record.next_id,
            layers:record.layers,objects:record.objects.into(),measurement:record.measurement,
            named_palette:record.named_palette,paint_catalog:record.paint_catalog,assets:Default::default()}
    }
}

#[test]
fn providers_can_define_lifetime_without_geometry_specific_payload() {
    use crate::{Document, FeatureCoordinate, GeometryAnchor, ObjectLifetime};
    let mut document=Document::default();
    let source=document.insert(0,"external.marker",1,serde_json::Value::Null).unwrap();
    let first=document.insert(0,"external.route",1,serde_json::Value::Null).unwrap();
    let second=document.insert(0,"external.route",1,serde_json::Value::Null).unwrap();
    document.set_object_lifetime(source,ObjectLifetime::OwnedByGeometryUsers).unwrap();
    let anchor=GeometryAnchor{object_id:source,weak:false,feature:FeatureCoordinate{
        feature:"placement".into(),coordinate:serde_json::Value::Null,
    }};
    document.bind_geometry(first,"source",anchor.clone()).unwrap();
    document.bind_geometry(second,"source",anchor).unwrap();
    let mut legacy=serde_json::to_value(&document).unwrap();
    legacy.as_object_mut().unwrap().remove("object_lifetime_version");
    let item=legacy["objects"][0].as_object_mut().unwrap();
    item.insert("type_id".into(),serde_json::json!("phenix.geometry.guide.point"));
    assert!(item.remove("lifetime").is_some());
    item.insert("construction".into(),serde_json::json!({"generated_defining_point":true}));
    let restored:Document=serde_json::from_value(legacy).unwrap();
    assert_eq!(restored.object(source).unwrap().lifetime,ObjectLifetime::OwnedByGeometryUsers);
    assert!(restored.object(source).unwrap().construction.is_none());
    document.remove(first).unwrap();
    assert!(document.object(source).is_some());
    document.remove(second).unwrap();
    assert!(document.object(source).is_none());
}

#[test]
fn external_construction_metadata_survives_round_trip() {
    use crate::{Document, FeatureCoordinate, GeometryAnchor, ObjectLifetime};
    let mut doc=Document::default();
    let marker=doc.insert(0,"external.marker",1,serde_json::Value::Null).unwrap();
    let route=doc.insert(0,"external.route",1,serde_json::Value::Null).unwrap();
    let settings=serde_json::json!({"generated_defining_point":true,"provider_setting":"keep"});
    doc.set_construction(marker,settings.clone()).unwrap();
    doc.set_object_lifetime(marker,ObjectLifetime::Independent).unwrap();
    doc.bind_geometry(route,"start",GeometryAnchor{object_id:marker,weak:false,feature:FeatureCoordinate{
        feature:"placement".into(),coordinate:serde_json::Value::Null}}).unwrap();
    let mut stored=serde_json::to_value(&doc).unwrap();
    {
        let mut loaded: Document=serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(loaded,doc);
        loaded.remove(route).unwrap();
        assert_eq!(loaded.object(marker).unwrap().construction.as_ref(),Some(&settings));
        stored.as_object_mut().unwrap().remove("object_lifetime_version");
        assert_eq!(serde_json::from_value::<Document>(stored).unwrap().object(marker).unwrap().lifetime,ObjectLifetime::Independent);
    }
}
