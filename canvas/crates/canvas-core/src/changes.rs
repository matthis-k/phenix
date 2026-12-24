//! Committed changes are derived from ordinary plugin document mutations.
//! The same reversible representation drives history and derived caches.
use super::*;
#[derive(Clone,Debug,Default)]
pub struct DocumentChanges {
    pub from_revision:u64,
    pub to_revision:u64,
    pub objects:BTreeMap<u64,ObjectChange>,
    pub layers_changed:bool,
    pub object_order_changed:bool,
    /// Existing indices are stable: only a suffix can be added/removed.
    pub(crate) positions_preserved:bool,
    pub resources_changed:BTreeSet<u64>,
    pub measurement_changed:bool,
    layers:Option<(Arc<Vec<Layer>>,Arc<Vec<Layer>>)>,
    measurement:Option<(MeasurementSettings,MeasurementSettings)>,
    named_palette:Option<(NamedPalette,NamedPalette)>,
    paint_catalog:Option<(PaintCatalog,PaintCatalog)>,
    resources:BTreeMap<u64,(Option<Asset>,Option<Asset>)>,
    /// Only needed when surviving, unchanged objects actually reorder.
    order:Option<(Vec<u64>,Vec<u64>)>,
    next_id:u64,
}
#[derive(Clone,Debug)]
pub struct ObjectChange {
    pub before:Option<Object>,
    pub after:Option<Object>,
    pub(crate) before_pos:Option<usize>,
    pub(crate) after_pos:Option<usize>,
}
impl ObjectChange {
    pub fn render_changed(&self)->bool{
        match (&self.before,&self.after){
            (Some(a),Some(b))=>!a.same_render(b),
            _=>true,
        }
    }
}
impl DocumentChanges {
    /// The caller has proved a sequential independent suffix and validated
    /// its envelopes/providers, with all prior objects unchanged.
    pub(crate) fn appended(doc:&Document,start:usize,from:u64,to:u64)->Self{
        let objects=doc.objects.suffix(start).iter().enumerate().map(|(i,o)|(
            o.id,ObjectChange{before:None,after:Some(o.clone()),before_pos:None,after_pos:Some(start+i)}
        )).collect();
        Self{from_revision:from,to_revision:to,objects,next_id:doc.next_id,
            object_order_changed:true,positions_preserved:true,..Default::default()}
    }
    pub(crate) fn between(before:&Document,after:&Document,from:u64,to:u64)->Self{
        let mut out=Self{from_revision:from,to_revision:to,layers_changed:before.layers!=after.layers,
            measurement_changed:before.measurement!=after.measurement,next_id:after.next_id,..Default::default()};
        if out.layers_changed{out.layers=Some((before.layers.clone(),after.layers.clone()));}
        if before.paint_catalog!=after.paint_catalog{out.paint_catalog=Some((before.paint_catalog.clone(),after.paint_catalog.clone()));}
        if !before.named_palette.same_slots(&after.named_palette){out.named_palette=Some((before.named_palette.clone(),after.named_palette.clone()));}
        if out.measurement_changed{out.measurement=Some((before.measurement,after.measurement));}
        let prefix=if crate::ObjectList::same(&before.objects,&after.objects){before.objects.len()}else{before.objects.iter().zip(after.objects.iter()).take_while(|(a,b)|a.id==b.id).count()};
        out.object_order_changed=prefix!=before.objects.len()||prefix!=after.objects.len();
        out.positions_preserved=prefix==before.objects.len().min(after.objects.len());
        if !crate::ObjectList::same(&before.objects,&after.objects){
        for (index,(a,b)) in before.objects[..prefix].iter().zip(&after.objects[..prefix]).enumerate(){
            if !a.same_content(b){out.objects.insert(a.id,ObjectChange{before:Some(a.clone()),after:Some(b.clone()),before_pos:Some(index),after_pos:Some(index)});}
        }
        let mut remaining:std::collections::HashMap<_,_>=before.objects.iter().enumerate().skip(prefix).map(|(i,o)|(o.id,(i,o))).collect();
        for (index,b) in after.objects.iter().enumerate().skip(prefix){
            match remaining.remove(&b.id){
                Some((_,a)) if a.same_content(b)=>{},
                Some((i,a))=>{out.objects.insert(b.id,ObjectChange{before:Some(a.clone()),after:Some(b.clone()),before_pos:Some(i),after_pos:Some(index)});},
                None=>{out.objects.insert(b.id,ObjectChange{before:None,after:Some(b.clone()),before_pos:None,after_pos:Some(index)});}
            }
        }
        for (id,(i,a)) in remaining{out.objects.insert(id,ObjectChange{before:Some(a.clone()),after:None,before_pos:Some(i),after_pos:None});}
        if prefix<before.objects.len()&&prefix<after.objects.len(){
            let unchanged_before=before.objects.iter().filter(|o|!out.objects.contains_key(&o.id)).map(|o|o.id);
            let unchanged_after=after.objects.iter().filter(|o|!out.objects.contains_key(&o.id)).map(|o|o.id);
            if !unchanged_before.eq(unchanged_after){
                out.order=Some((before.objects.iter().map(|o|o.id).collect(),after.objects.iter().map(|o|o.id).collect()));
            }
        }
        }
        let same=|a:&Asset,b:&Asset|a.mime==b.mime&&(std::sync::Arc::ptr_eq(&a.bytes,&b.bytes)||a.bytes==b.bytes);
        if !Arc::ptr_eq(&before.assets,&after.assets){
        for (id,a) in before.assets.iter(){
            let b=after.assets.get(id);
            if !b.is_some_and(|b|same(a,b)){out.resources.insert(*id,(Some(a.clone()),b.cloned()));}
        }
        for (id,b) in after.assets.iter(){
            if !before.assets.contains_key(id){out.resources.insert(*id,(None,Some(b.clone())));}
        }
        }
        out.resources_changed.extend(out.resources.keys().copied());
        out
    }
    /// Return the unchanged-prefix boundary when every edited object
    /// is new and occupies the final positions in the document.
    pub fn appended_suffix_start(&self,current_len:usize)->Option<usize>{
        if self.layers_changed||!self.positions_preserved||self.objects.is_empty(){return None;}
        let start=current_len.checked_sub(self.objects.len())?;
        self.objects.values().all(|change|change.before.is_none()&&
            change.after.is_some()&&change.after_pos.is_some_and(|p|p>=start&&p<current_len)).then_some(start)
    }
    pub fn render_ids(&self)->BTreeSet<u64>{self.objects.iter().filter(|(_,c)|c.render_changed()).map(|(id,_)|*id).collect()}
    pub fn removed_ids(&self)->impl Iterator<Item=u64>+'_ {self.objects.iter().filter(|(_,c)|c.after.is_none()).map(|(id,_)|*id)}
    pub(crate) fn history_asset_bytes(&self)->usize{
        self.resources.values().flat_map(|(before,after)|[before.as_ref(),after.as_ref()])
            .flatten().map(|a|a.bytes.len()).fold(0,usize::saturating_add)
    }
    pub(crate) fn rebased(&self,from:u64,reverse:bool)->Self{
        let mut next=self.clone();
        next.from_revision=from;next.to_revision=from.wrapping_add(1);
        if reverse{
            for change in next.objects.values_mut(){
                std::mem::swap(&mut change.before,&mut change.after);
                std::mem::swap(&mut change.before_pos,&mut change.after_pos);
            }
            for (a,b) in next.resources.values_mut(){std::mem::swap(a,b);}
            if let Some((a,b))=&mut next.layers{std::mem::swap(a,b);}
            if let Some((a,b))=&mut next.paint_catalog{std::mem::swap(a,b);}
            if let Some((a,b))=&mut next.named_palette{std::mem::swap(a,b);}
            if let Some((a,b))=&mut next.measurement{std::mem::swap(a,b);}
            if let Some((a,b))=&mut next.order{std::mem::swap(a,b);}
        }
        next
    }
    /// Apply only a derived change to its matching predecessor. The editor
    /// owns the history stack, so arbitrary external patches cannot enter here.
    /// Unchanged objects are moved, not cloned; allocation is linear for
    /// bulk removal/restoration, independent of how many objects were edited.
    pub(crate) fn apply(&self,doc:&mut Document){
        if !self.objects.is_empty()||self.order.is_some(){
            if let Some((_,order))=&self.order{
                let mut objects:std::collections::HashMap<_,_>=std::mem::take(&mut doc.objects).into_vec().into_iter().map(|o|(o.id,o)).collect();
                for (id,change) in &self.objects{
                    objects.remove(id);
                    if let Some(o)=&change.after{objects.insert(*id,o.clone());}
                }
                doc.objects=order.iter().map(|id|objects.remove(id).expect("valid history order")).collect::<Vec<_>>().into();
                debug_assert!(objects.is_empty());
            }else{
                let mut placed:Vec<_>=self.objects.values().filter_map(|c|Some((c.after_pos?,c.after.as_ref()?))).collect();
                placed.sort_unstable_by_key(|(i,_)|*i);
                // Fast path for common append undo/redo and payload/transform
                // replacements that do not shift any surviving object.
                let old_len=doc.objects.len();
                let removed=self.objects.values().filter(|c|c.after.is_none()).count();
                let replacements=self.objects.values().all(|c|match (c.before_pos,c.after_pos){
                    (Some(a),Some(b))=>a==b,
                    (Some(a),None)=>a>=old_len-removed,
                    (None,Some(b))=>b>=old_len,
                    _=>false
                });
                if replacements{
                    let objects=doc.objects.make_mut();
                    objects.truncate(old_len-removed);
                    for (index,o) in placed{
                        if index<objects.len(){objects[index]=o.clone();}
                        else{debug_assert_eq!(index,objects.len());objects.push(o.clone());}
                    }
                }else{
                    let mut unchanged=std::mem::take(&mut doc.objects).into_vec().into_iter().filter(|o|!self.objects.contains_key(&o.id));
                    let mut out=Vec::with_capacity(old_len+self.objects.len());
                    for (index,o) in placed{
                        while out.len()<index{out.push(unchanged.next().expect("valid history position"));}
                        out.push(o.clone());
                    }
                    out.extend(unchanged);doc.objects=out.into();
                }
            }
        }
        if let Some((_,layers))=&self.layers{doc.layers=layers.clone();}
        if let Some((_,catalog))=&self.paint_catalog{doc.paint_catalog=catalog.clone();}
        if let Some((_,palette))=&self.named_palette{doc.named_palette=palette.clone();}
        if let Some((_,measurement))=&self.measurement{doc.measurement=*measurement;}
        for (id,(_,asset)) in &self.resources{
            match asset{Some(a)=>{Arc::make_mut(&mut doc.assets).insert(*id,a.clone());},None=>{Arc::make_mut(&mut doc.assets).remove(id);}}
        }
        // Never recycle identities, even when reversing a creation.
        doc.next_id=doc.next_id.max(self.next_id);
        debug_assert!(doc.validate().is_ok());
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn equivalent(a:&Document,b:&Document){let mut a=a.clone();a.next_id=b.next_id;assert_eq!(&a,b);}
    #[test]
    fn changes_round_trip_order_resources_layers_and_payloads()->Result<()>{
        let mut a=Document::default();
        let first=a.insert(0,"test",1,Value::Null)?;
        let second=a.insert(0,"test",1,Value::Null)?;
        let third=a.insert(0,"test",1,Value::Null)?;
        let mut b=a.clone();
        b.remove(second)?;
        b.set_transform(first,Transform::translation(Point::new(4.,5.)))?;
        let asset=b.add_asset("image/test",vec![1,2,3])?;
        let layer=b.add_layer("new")?;
        let fourth=b.insert_with_resources(layer,"test",1,Value::Null,vec![asset])?;
        b.objects.make_mut().swap(0,1);
        let changes=DocumentChanges::between(&a,&b,0,1);
        assert_eq!(changes.render_ids(),BTreeSet::from([first,second,fourth]));
        assert!(changes.object_order_changed&&changes.layers_changed);
        let mut replay=a.clone();changes.apply(&mut replay);equivalent(&replay,&b);
        let reverse=changes.rebased(1,true);
        reverse.apply(&mut replay);equivalent(&replay,&a);
        assert_eq!(replay.next_id,b.next_id);
        changes.rebased(2,false).apply(&mut replay);equivalent(&replay,&b);
        // Pure reordering of unchanged objects also round trips.
        let mut c=b.clone();c.objects.make_mut().reverse();
        let reorder=DocumentChanges::between(&b,&c,3,4);
        assert!(reorder.objects.is_empty());
        reorder.apply(&mut replay);equivalent(&replay,&c);
        reorder.rebased(4,true).apply(&mut replay);equivalent(&replay,&b);
        assert!(replay.objects.iter().any(|o|o.id==third));
        Ok(())
    }
    #[test]
    fn independent_append_matches_general_diff_and_never_admits_rewrites()->Result<()>{
        let mut base=Document::default();
        for _ in 0..128{base.insert(0,"test",1,Value::Null)?;}
        let mut next=base.clone();
        let addition=next.insert(0,"test",1,serde_json::json!({"new":true}))?;
        let start=base.independent_append_start(&next).unwrap();
        let short=DocumentChanges::appended(&next,start,3,4);
        let full=DocumentChanges::between(&base,&next,3,4);
        assert_eq!(short.render_ids(),BTreeSet::from([addition]));
        assert_eq!(short.render_ids(),full.render_ids());
        assert_eq!(short.appended_suffix_start(next.objects.len()),Some(128));
        let mut forward=base.clone();short.apply(&mut forward);
        equivalent(&forward,&next);
        let undo=short.rebased(4,true);
        assert_eq!(undo.appended_suffix_start(base.objects.len()),None);
        undo.apply(&mut forward);equivalent(&forward,&base);
        let mut below=base.clone();
        below.insert_below(64,0,"test",1,Value::Null)?;
        assert!(base.independent_append_start(&below).is_none());
        assert_eq!(DocumentChanges::between(&base,&below,3,4).appended_suffix_start(below.objects.len()),None);
        next.translate(64,Point::new(1.,2.))?;
        assert!(base.independent_append_start(&next).is_none());
        Ok(())
    }
    #[test]
    fn shared_drafts_keep_metadata_edits_sparse_and_preserve_format()->Result<()>{
        let mut a=Document::default();
        for i in 0..256{a.insert(0,"test",1,serde_json::json!({"i":i}))?;}
        let mut b=a.clone();
        assert!(crate::ObjectList::same(&a.objects,&b.objects));
        assert!(Arc::ptr_eq(&a.layers,&b.layers));
        b.rename_layer(0,"changed".into())?;
        assert!(crate::ObjectList::same(&a.objects,&b.objects));
        let patch=DocumentChanges::between(&a,&b,0,1);
        assert!(patch.objects.is_empty()&&patch.layers_changed);
        patch.rebased(1,true).apply(&mut b);
        equivalent(&a,&b);
        b.translate(128,Point::new(3.,4.))?;
        assert!(!crate::ObjectList::same(&a.objects,&b.objects));
        assert!(Arc::ptr_eq(&a.object(128).unwrap().payload,&b.object(128).unwrap().payload));
        assert_eq!(DocumentChanges::between(&a,&b,0,1).objects.len(),1);
        let serialized=serde_json::to_value(&b)?;
        assert!(serialized["objects"].is_array()&&serialized["layers"].is_array());
        let decoded:Document=serde_json::from_value(serialized)?;
        assert!(decoded.same_snapshot(&b));
        let mut imported=a.clone();imported.objects.make_mut().reverse();
        for id in 1..=256{assert_eq!(imported.object(id).unwrap().id,id);}
        assert!(imported.object(257).is_none());
        imported.validate()?;
        Ok(())
    }
    #[test]
    fn append_and_remove_history_retains_only_changed_objects()->Result<()>{
        let mut a=Document::default();
        for _ in 0..1000{a.insert(0,"test",1,Value::Null)?;}
        let mut b=a.clone();let id=b.insert(0,"test",1,Value::Null)?;
        let patch=DocumentChanges::between(&a,&b,0,1);
        assert_eq!(patch.objects.len(),1);assert!(patch.order.is_none());
        patch.rebased(1,true).apply(&mut b);equivalent(&b,&a);
        patch.rebased(2,false).apply(&mut b);assert_eq!(b.objects.last().unwrap().id,id);
        Ok(())
    }
}
