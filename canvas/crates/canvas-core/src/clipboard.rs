//! Lossless in-process document fragments; actions and presentation are plugins.
use super::*;

/// Immutable fragment snapshot with all required assets, independent of notebook.
#[derive(Clone,Debug)]
pub struct ClipboardFragment{
    objects:std::sync::Arc<Vec<Object>>,
    assets:std::sync::Arc<BTreeMap<u64,Asset>>,
    origin:Point,
    selected:BTreeSet<u64>,
}
impl ClipboardFragment{
    pub fn origin(&self)->Point{self.origin}
    pub fn capture(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>)->Result<Self>{
        Self::capture_impl(ctx,ids,false)
    }
    /// A cut must preserve all objects which deletion will remove, including
    /// representations of an explicitly selected geometry definition.
    pub fn capture_for_cut(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>)->Result<Self>{
        Self::capture_impl(ctx,ids,true)
    }
    fn capture_impl(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>,cut:bool)->Result<Self>{
        if ids.is_empty(){return Err("empty selection".into());}
        let d=ctx.document;
        let mut selected=if cut{d.removal_closure(ids)?}else{ids.clone()};
        if !cut{
            let mut children=BTreeMap::<u64,Vec<u64>>::new();
            for o in d.objects(){
                if let Some(a)=&o.attachment{children.entry(a.parent).or_default().push(o.id);}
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
        let mut included=selected.clone();
        let mut visited=BTreeSet::new();
        let mut sources=Vec::new();
        for &id in &selected{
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
                if !l.visible||l.locked{return Err("selection is not editable".into());}
                let mut o=o.clone();
                if o.attachment.as_ref().is_some_and(|a|!included.contains(&a.parent)){o.attachment=None;o.layout_base=None;}
                o.geometry_bindings.retain(|_,a|included.contains(&a.object_id));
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
        Ok(Self{objects:objects.into(),assets:assets.into(),origin,selected})
    }
    /// Paste into an editable layer. All object and asset IDs are allocated
    /// before insertion; attachment slots and intrinsic transforms survive.
    /// Called in the editor transaction, so remap errors roll back atomically.
    pub fn paste(&self,ctx:&mut ToolContext<'_>,at:Point)->Result<BTreeSet<u64>>{
        if !at.x.is_finite()||!at.y.is_finite(){return Err("invalid paste position".into());}
        let layer=*ctx.active_layer;
        if !ctx.document.layers().iter().any(|l|l.id==layer&&l.visible&&!l.locked){return Err("layer not editable".into());}
        let mut assets=BTreeMap::new();
        for (&id,a) in self.assets.iter(){
            let mapped=if let Some((&existing,_))=ctx.document.assets.iter().find(|(_,v)|v.mime==a.mime&&v.bytes==a.bytes){existing}
            else{ctx.document.add_asset(&a.mime,a.bytes.to_vec())?};
            assets.insert(id,mapped);
        }
        let mut ids=BTreeMap::new();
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
            if let Some(a)=&mut o.attachment{a.parent=ids[&a.parent];}else if self.selected.contains(&source.id){roots.insert(o.id);}
            for a in o.geometry_bindings.values_mut(){a.object_id=*ids.get(&a.object_id).ok_or("missing copied geometry target")?;}
            if let Some(relation)=&mut o.intersection{
                for a in &mut relation.curves{a.object_id=*ids.get(&a.object_id).ok_or("missing copied intersection parent")?;}
            }
            if let Some(relation)=&mut o.region_source{relation.remap(&ids)?;}
            if let Some(source)=&mut o.path_source{*source=*ids.get(source).ok_or("missing copied path source")?;}
            Arc::make_mut(&mut ctx.document.objects).push(o);
        }
        Ok(roots)
    }
}
