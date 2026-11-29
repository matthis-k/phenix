//! Lossless in-process document fragments; actions and presentation are plugins.
use super::*;

/// Immutable fragment snapshot with all required assets, independent of notebook.
#[derive(Clone,Debug)]
pub struct ClipboardFragment{
    objects:std::sync::Arc<Vec<Object>>,
    assets:std::sync::Arc<BTreeMap<u64,Asset>>,
    origin:Point,
}
impl ClipboardFragment{
    pub fn origin(&self)->Point{self.origin}
    pub fn capture(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>)->Result<Self>{
        if ids.is_empty(){return Err("empty selection".into());}
        let d=ctx.document;
        let mut included=ids.clone();
        loop{
            let before=included.len();
            for o in d.objects(){if o.attachment.as_ref().is_some_and(|a|included.contains(&a.parent)){included.insert(o.id);}}
            if included.len()==before{break;}
        }
        let mut objects=vec![];let mut assets=BTreeMap::new();let mut bounds=[f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY];
        // Preserve paint order, including all descendants.
        for l in d.layers(){
            for o in d.objects().iter().filter(|o|o.layer==l.id&&included.contains(&o.id)){
                if !l.visible||l.locked{return Err("selection is not editable".into());}
                let mut o=o.clone();
                if o.attachment.as_ref().is_some_and(|a|!included.contains(&a.parent)){o.attachment=None;o.layout_base=None;}
                o.geometry_bindings.retain(|_,a|included.contains(&a.object_id));
                let b=ctx.bounds(o.id)?.unwrap_or([o.transform.0[4],o.transform.0[5],o.transform.0[4],o.transform.0[5]]);
                bounds=[bounds[0].min(b[0]),bounds[1].min(b[1]),bounds[2].max(b[2]),bounds[3].max(b[3])];
                for id in &o.resources{assets.insert(*id,d.asset(*id).ok_or("missing asset")?.clone());}
                objects.push(o);
            }
        }
        if objects.len()!=included.len(){return Err("missing selected object".into());}
        let origin=Point::new(bounds[0]/2.+bounds[2]/2.,bounds[1]/2.+bounds[3]/2.);
        Ok(Self{objects:objects.into(),assets:assets.into(),origin})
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
            if let Some(a)=&mut o.attachment{a.parent=ids[&a.parent];}else{roots.insert(o.id);}
            for a in o.geometry_bindings.values_mut(){a.object_id=*ids.get(&a.object_id).ok_or("missing copied geometry target")?;}
            Arc::make_mut(&mut ctx.document.objects).push(o);
        }
        Ok(roots)
    }
}
