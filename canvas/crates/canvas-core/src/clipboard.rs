//! Lossless in-process document fragments; actions and presentation are plugins.
use super::*;

/// Immutable fragment snapshot with all required assets, independent of notebook.
#[derive(Clone,Debug)]
pub struct ClipboardFragment{
    objects:std::sync::Arc<Vec<Object>>,
    assets:std::sync::Arc<BTreeMap<u64,Asset>>,
    origin:Point,
    selected:BTreeSet<u64>,
    local_cut:Option<Arc<LocalCut>>,
}
#[derive(Clone,Debug)]
struct LocalCut {
    // IDs have meaning only in the exact editor that produced this fragment.
    editor:Arc<()>,
    external:BTreeSet<u64>,
    removed:BTreeSet<u64>,
    fragment:ClipboardFragment,
}
impl ClipboardFragment{
    pub fn origin(&self)->Point{self.origin}
    pub fn capture(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>)->Result<Self>{
        Self::capture_impl(ctx,ids,None,false)
    }
    /// Snapshot exactly the same deletion set as ordinary selection Delete,
    /// including private companion geometry. Return the plan with the snapshot
    /// so the caller cannot move only the visible side of the selection.
    pub fn capture_for_cut(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>)->Result<(Self,BTreeSet<u64>)>{
        if ids.iter().any(|&id|ctx.document.editable_object(id).is_none()){
            return Err("selection is not editable".into());
        }
        let companions=ctx.coupled_erase_ids(ids);
        let removed=ctx.document.removal_closure(&ids.union(&companions).copied().collect())?;
        let mut fragment=Self::capture_impl(ctx,ids,Some(&removed),false)?;
        let external_required=ctx.document.objects().iter().filter(|o|removed.contains(&o.id))
            .flat_map(|o|o.relation_sources(|role|role==RelationRole::RequiredHandle))
            .any(|(_,source)|!removed.contains(&source));
        if let Some(editor)=ctx.clipboard_owner.filter(|_|external_required){
            let mut local=Self::capture_impl(ctx,ids,Some(&removed),true)?;
            let included:BTreeSet<_>=local.objects.iter().map(|o|o.id).collect();
            let external:BTreeSet<_>=local.objects.iter()
                .flat_map(|o|o.relation_sources(|role|role==RelationRole::RequiredHandle))
                .map(|(_,source)|source).filter(|id|!included.contains(id)).collect();
            if !external.is_empty(){
                local.origin=fragment.origin;
                local.selected=fragment.selected.clone();
                fragment.local_cut=Some(Arc::new(LocalCut{editor:editor.clone(),external,removed:removed.clone(),fragment:local}));
            }
        }
        Ok((fragment,removed))
    }
    fn capture_impl(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>,removed:Option<&BTreeSet<u64>>,retain_external:bool)->Result<Self>{
        if ids.is_empty(){return Err("empty selection".into());}
        // Ordinary clipboard fragments flatten their layers on paste. Do
        // not silently turn an artboard into an empty outline or flatten it.
        if ids.iter().any(|&id|ctx.document.is_layer_scope(id)){return Err("copy individual frame contents first".into());}
        let d=ctx.document;
        let cut=removed.is_some();
        let mut portable_cut=removed.cloned();
        if let (Some(portable),Some(removed),false)=(&mut portable_cut,removed,retain_external) {
            // Required links are all-or-nothing. The removal closure must still
            // delete an incident edge, but the clipboard cannot carry a
            // connector with an external endpoint into an arbitrary document.
            let mut failed=Vec::new();
            let mut downstream=BTreeMap::<u64,Vec<u64>>::new();
            for object in d.objects().iter().filter(|o|removed.contains(&o.id)) {
                for (role,source) in object.relation_sources(RelationRole::cascades_on_removal) {
                    if removed.contains(&source) {
                        downstream.entry(source).or_default().push(object.id);
                    } else if role==RelationRole::RequiredHandle {
                        failed.push(object.id);
                    }
                }
            }
            while let Some(id)=failed.pop(){
                if !portable.remove(&id){continue;}
                if ids.contains(&id){
                    return Err("select all required sources to cut this item".into());
                }
                failed.extend(downstream.remove(&id).unwrap_or_default());
            }
        }
        let mut selected=if let Some(removed)=&portable_cut{
            // A companion is included for a lossless move, not as a second
            // selection root when the user selected its painted appearance.
            removed.iter().copied().filter(|id|ids.contains(id)||!ctx.is_reference_only(*id)).collect()
        }else{ids.clone()};
        if !cut{
            let mut children=BTreeMap::<u64,Vec<u64>>::new();
            for o in d.objects(){
                // Copy includes layout children, not painted path
                // consumers. Cut separately uses removal closure.
                for (_,source) in o.relation_sources(|role|role==RelationRole::Attachment){
                    children.entry(source).or_default().push(o.id);
                }
            }
            let mut pending:Vec<_>=ids.iter().copied().collect();
            while let Some(id)=pending.pop(){
                if let Some(descendants)=children.get(&id){
                    for &child in descendants{if selected.insert(child){pending.push(child);}}
                }
            }
        }
        // Dependency traversal is independent of the selected/owned set:
        // a source explicitly selected earlier still needs its prerequisites.
        // Never follow reverse edges from implicit dependencies.
        let mut included=portable_cut.unwrap_or_else(||selected.clone());
        let mut visited=BTreeSet::new();
        let mut sources=Vec::new();
        for &id in &included{
            let object=d.object(id).ok_or("missing selected object")?;
            sources.extend(object.path_source);
            // Explicit construction-only selections need their mathematical
            // prerequisites even if no painted appearance was selected.
            if ctx.is_reference_only(id)||object.intersection.is_some()||object.region_source.is_some(){sources.push(id);}
        }
        while let Some(id)=sources.pop(){
            if !visited.insert(id){continue;}
            let source=d.object(id).ok_or("missing copied path source")?;
            included.insert(id);
            sources.extend(source.geometry_sources());
        }
        let mut objects=vec![];let mut assets=BTreeMap::new();let mut bounds=[f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY];
        // Group once, then preserve layer order and within-layer paint order.
        let mut by_layer=BTreeMap::<u64,Vec<&Object>>::new();
        for o in d.objects().iter().filter(|o|included.contains(&o.id)){
            by_layer.entry(o.layer).or_default().push(o);
        }
        for l in d.layers(){
            for o in by_layer.remove(&l.id).unwrap_or_default(){
                // Copy may read an implicit prerequisite from a protected
                // layer. Explicit/owned selections and all Cut checks retain
                // the existing editability rules.
                if (cut||selected.contains(&o.id))&&(!l.visible||l.locked){
                    return Err("selection is not editable".into());
                }
                if ctx.contributions.objects.get(&o.type_id).is_some_and(|p|!p.0.portable_clipboard()){
                    return Err("this item refers to a notebook source; use Duplicate instead".into());
                }
                let mut o=o.clone();
                if o.attachment.as_ref().is_some_and(|a|!included.contains(&a.parent)){o.attachment=None;o.layout_base=None;}
                let keep_required=retain_external&&o.remove_with_geometry_source;
                o.geometry_bindings.retain(|_,a|keep_required||included.contains(&a.object_id));
                if selected.contains(&o.id){
                    let mut extent=ctx.bounds(o.id)?;
                    if extent.is_none()&&ctx.is_reference_only(o.id){
                        if let Some(provider)=ctx.contributions.objects.get(&o.type_id){
                            if let Some(paths)=crate::geometry::reference_world_paths(provider.0.as_ref(),o.schema,&o.payload,o.transform,ctx.view,ctx.screen_extent,1.)?{
                                extent=crate::interaction::conservative_bounds(&paths,Transform::default());
                            }
                        }
                    }
                    let b=extent.unwrap_or([o.transform.0[4],o.transform.0[5],o.transform.0[4],o.transform.0[5]]);
                    bounds=[bounds[0].min(b[0]),bounds[1].min(b[1]),bounds[2].max(b[2]),bounds[3].max(b[3])];
                }
                for id in &o.resources{assets.insert(*id,d.asset(*id).ok_or("missing asset")?.clone());}
                objects.push(o);
            }
        }
        if objects.len()!=included.len(){return Err("missing selected object".into());}
        let origin=Point::new(bounds[0]/2.+bounds[2]/2.,bounds[1]/2.+bounds[3]/2.);
        Ok(Self{objects:objects.into(),assets:assets.into(),origin,selected,local_cut:None})
    }
    /// Paste into an editable layer. All object and asset IDs are allocated
    /// before insertion; attachment slots and intrinsic transforms survive.
    /// Called in the editor transaction, so remap errors roll back atomically.
    pub fn paste(&self,ctx:&mut ToolContext<'_>,at:Point)->Result<BTreeSet<u64>>{
        let scope=ctx.document.layer_scope(*ctx.active_layer);
        if let Some(local)=self.local_cut.as_ref().filter(|local|{
            ctx.clipboard_owner.is_some_and(|owner|Arc::ptr_eq(&local.editor,owner))&&
            local.removed.iter().all(|id|ctx.document.object(*id).is_none())
        }){
            let available:BTreeSet<_>=local.external.iter().copied().filter(|id|ctx.document.object(*id)
                .is_some_and(|o|!o.geometry_unavailable&&ctx.document.layer_scope(o.layer)==scope)).collect();
            let mut fragment=local.fragment.clone();
            if available.len()!=local.external.len(){
                let missing=local.external.difference(&available).copied().collect();
                fragment.prune_missing_sources(missing);
            }
            let created=fragment.paste_impl(ctx,at,available.into_iter())?;
            // Only the first in-place paste is a move. Repeated pastes are
            // copies, never additional links into the source graph.
            if let Some(stored)=ctx.clipboard.as_mut().filter(|stored|
                stored.local_cut.as_ref().is_some_and(|value|Arc::ptr_eq(local,value))){
                stored.local_cut=None;
            }
            return Ok(created);
        }
        self.paste_impl(ctx,at,std::iter::empty())
    }
    fn prune_missing_sources(&mut self,mut missing:BTreeSet<u64>){
        let mut dependents=BTreeMap::<u64,Vec<u64>>::new();
        for object in self.objects.iter(){
            for (_,source) in object.relation_sources(|role|role!=RelationRole::Handle){
                dependents.entry(source).or_default().push(object.id);
            }
        }
        let mut stack:Vec<_>=missing.iter().copied().collect();
        while let Some(id)=stack.pop(){
            for child in dependents.remove(&id).unwrap_or_default(){if missing.insert(child){stack.push(child);}}
        }
        let objects=Arc::make_mut(&mut self.objects);
        objects.retain(|o|!missing.contains(&o.id));
        for object in objects.iter_mut(){object.geometry_bindings.retain(|_,a|!missing.contains(&a.object_id));}
        let resources:BTreeSet<_>=objects.iter().flat_map(|o|o.resources.iter().copied()).collect();
        Arc::make_mut(&mut self.assets).retain(|id,_|resources.contains(id));
    }
    fn paste_impl(&self,ctx:&mut ToolContext<'_>,at:Point,external:impl Iterator<Item=u64>)->Result<BTreeSet<u64>>{
        if !at.x.is_finite()||!at.y.is_finite(){return Err("invalid paste position".into());}
        let layer=*ctx.active_layer;
        if !ctx.document.layers().iter().any(|l|l.id==layer&&l.visible&&!l.locked){return Err("layer not editable".into());}
        if self.objects.iter().any(|o|ctx.contributions.objects.get(&o.type_id).is_some_and(|p|!p.0.portable_clipboard())){
            return Err("clipboard contains a notebook-local item".into());
        }
        let mut assets=BTreeMap::new();
        for (&id,a) in self.assets.iter(){
            let mapped=if let Some((&existing,_))=ctx.document.assets.iter().find(|(_,v)|v.mime==a.mime&&v.bytes==a.bytes){existing}
            else{ctx.document.add_asset(&a.mime,a.bytes.to_vec())?};
            assets.insert(id,mapped);
        }
        let mut ids:BTreeMap<_,_>=external.map(|id|(id,id)).collect();
        for o in self.objects.iter(){ids.insert(o.id,ctx.document.allocate()?);}
        let translation=Transform::translation(Point::new(at.x-self.origin.x,at.y-self.origin.y));
        let mut roots=BTreeSet::new();
        for source in self.objects.iter(){
            let mut o=source.clone();o.id=ids[&source.id];o.layer=layer;
            let map:BTreeMap<_,_>=source.resources.iter().map(|id|(*id,assets[id])).collect();
            if map.iter().any(|(a,b)|a!=b){
                let p=ctx.contributions.objects.get(&o.type_id).ok_or("missing asset remapping provider")?;
                o.payload=std::sync::Arc::new(p.0.remap_assets(o.schema,&o.payload,&map)?);
            }
            o.resources=source.resources.iter().map(|id|assets[id]).collect();
            o.transform=o.transform.then(translation);
            if o.attachment.is_none()&&self.selected.contains(&source.id){roots.insert(o.id);}
            o.remap_relations(&ids)?;
            ctx.document.objects.make_mut().push(o);
        }
        Ok(roots)
    }
}
