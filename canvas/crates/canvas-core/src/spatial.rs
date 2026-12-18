//! Packed bounds hierarchy plus a bounded mutation overlay.
//! Exact geometry tests remain the authority; this is only a broad phase.
//! No dependency/lockfile changes are needed for the first implementation.
use super::*;
pub(crate) type Bounds=[f64;4];
#[derive(Clone,Copy,Default)]
pub(crate) enum Domain{#[default] Hit,Semantic}
impl Domain{
    fn editable(self,layer:&Layer)->bool{layer.visible&&(matches!(self,Self::Semantic)||!layer.locked)}
    fn bounds(self,c:&Contributions,o:&Object)->Result<Option<Bounds>>{
        if o.geometry_unavailable{return Ok(None);}
        match self{
            Self::Hit=>c.hit_bounds(o),
            Self::Semantic=>{
                let Some(provider)=c.objects.get(&o.type_id)else{return Ok(None);};
                // Unknown or failed bounds must never exclude a provider.
                let unbounded=[f64::NEG_INFINITY,f64::NEG_INFINITY,f64::INFINITY,f64::INFINITY];
                let Some(g)=provider.0.geometry()else{
                    // Derived references can have a finite source path but
                    // no independently editable analytic geometry. They
                    // still participate in construction selection.
                    return if provider.0.reference_only(){
                        Ok(Some(provider.0.reference_paths(o.schema,&o.payload).ok().flatten()
                            .and_then(|paths|crate::interaction::conservative_bounds(&paths,o.transform))
                            .unwrap_or(unbounded)))
                    }else{Ok(None)};
                };
                let Some([l,t,r,b])=g.snap_bounds(o.schema,&o.payload).ok().flatten()else{return Ok(Some(unbounded));};
                if ![l,t,r,b].iter().all(|v|v.is_finite())||l>r||t>b{return Ok(Some(unbounded));}
                let mut bounds=[f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY];
                for p in [Point::new(l,t),Point::new(r,t),Point::new(l,b),Point::new(r,b)]{
                    let p=o.transform.apply(p);
                    if !p.x.is_finite()||!p.y.is_finite(){return Ok(Some(unbounded));}
                    bounds=union(bounds,[p.x,p.y,p.x,p.y]);
                }
                Ok(Some(bounds))
            }
        }
    }
}
/// Defer the hierarchy until broad-phase work can amortize building it.
#[derive(Default)]
pub(crate) struct AdaptiveIndex{
    index:std::sync::OnceLock<SpatialIndex>,
    scanned:std::sync::atomic::AtomicUsize,
}
impl AdaptiveIndex{
    pub(crate) fn get_or_build(&self,doc:&Document,c:&Contributions,domain:Domain)->Result<Option<&SpatialIndex>>{
        if let Some(index)=self.index.get(){return Ok(Some(index));}
        let count=doc.objects().len();
        if count<128||self.scanned.load(std::sync::atomic::Ordering::Relaxed)<count.saturating_mul(2){return Ok(None);}
        let _=self.index.set(SpatialIndex::build(doc,c,domain)?);
        Ok(self.index.get())
    }
    pub(crate) fn observe(&self,scanned:usize){
        let _=self.scanned.fetch_update(std::sync::atomic::Ordering::Relaxed,std::sync::atomic::Ordering::Relaxed,|n|Some(n.saturating_add(scanned)));
    }
    fn update(&mut self,doc:&Document,c:&Contributions,changes:&DocumentChanges){
        if let Some(index)=self.index.get_mut(){
            if !index.update(doc,c,changes).unwrap_or(false){self.index.take();}
        }
        // Retain observed demand across edits; a frequently queried
        // document should not pay several exhaustive scans after mutation.
    }
}
#[derive(Default)]
pub(crate) struct SpatialCaches{
    pub(crate) hit:AdaptiveIndex,
    pub(crate) containers:crate::layout::ContainerPositions,
    pub(crate) semantic:AdaptiveIndex,
    pub(crate) geometry_dependents:crate::relations::GeometryDependents,
    pub(crate) brush_replication:crate::brush_replication::ReplicationCache,
}
impl SpatialCaches{
    pub(crate) fn update(&mut self,doc:&Document,c:&Contributions,changes:&DocumentChanges){
        self.hit.update(doc,c,changes);
        self.containers.update(c,changes);
        self.semantic.update(doc,c,changes);
        self.geometry_dependents.update(changes);
        self.brush_replication.invalidate(changes,c);
    }
}
fn union(a:Bounds,b:Bounds)->Bounds{[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]}
fn intersects(a:Bounds,b:Bounds)->bool{a[0]<=b[2]&&a[2]>=b[0]&&a[1]<=b[3]&&a[3]>=b[1]}
#[derive(Clone,Copy)]
struct Entry{bounds:Bounds,index:usize,rank:usize}
// The renderer and interaction broad phases share the same packed tree.
// Domain-specific ranking, mutation and unbounded policies remain here.
use canvas_render::bounds::BoundsTree;
use canvas_render::damage::Rect;
fn rect(b:Bounds)->Rect{Rect{left:b[0],top:b[1],right:b[2],bottom:b[3]}}
fn build_tree(entries:Vec<Entry>)->BoundsTree<Entry>{
    BoundsTree::build(entries.into_iter().map(|e|(rect(e.bounds),e)))
}
#[derive(Default)]
pub(crate) struct SpatialIndex{domain:Domain,root:BoundsTree<Entry>,unbounded:Vec<Entry>,delta:BTreeMap<usize,Option<Entry>>,base_len:usize}
impl SpatialIndex{
    pub(crate) fn build(doc:&Document,c:&Contributions,domain:Domain)->Result<Self>{
        let layers:BTreeMap<_,_>=doc.layers().iter().enumerate().filter(|(_,l)|domain.editable(l)).map(|(rank,l)|(l.id,rank)).collect();
        let mut entries=vec![];
        let mut unbounded=vec![];
        for (index,o) in doc.objects().iter().enumerate(){
            let Some(&rank)=layers.get(&o.layer)else{continue;};
            if let Some(bounds)=domain.bounds(c,o)?{
                let entry=Entry{bounds,index,rank};
                if bounds.iter().all(|v|v.is_finite()){entries.push(entry);}
                else if matches!(domain,Domain::Semantic){unbounded.push(entry);}
            }
        }
        Ok(Self{domain,root:build_tree(entries),unbounded,delta:BTreeMap::new(),base_len:doc.objects().len()})
    }
    /// Local changes shadow the immutable hierarchy. Structural changes
    /// that shift existing indices and large deltas trigger a lazy rebuild.
    pub(crate) fn update(&mut self,doc:&Document,c:&Contributions,changes:&DocumentChanges)->Result<bool>{
        if changes.layers_changed||!changes.positions_preserved||!changes.resources_changed.is_empty(){return Ok(false);}
        let ranks:BTreeMap<_,_>=doc.layers().iter().enumerate().filter(|(_,l)|self.domain.editable(l)).map(|(rank,l)|(l.id,rank)).collect();
        for change in changes.objects.values(){
            if !change.render_changed()&&change.before.as_ref().map(|o|o.layer)==change.after.as_ref().map(|o|o.layer){continue;}
            if let Some(i)=change.before_pos{self.delta.insert(i,None);}
            if let (Some(i),Some(o))=(change.after_pos,change.after.as_ref()){
                if let Some(&rank)=ranks.get(&o.layer){
                    if let Some(bounds)=self.domain.bounds(c,o)?{
                        if bounds.iter().all(|v|v.is_finite())||matches!(self.domain,Domain::Semantic){self.delta.insert(i,Some(Entry{bounds,index:i,rank}));}
                    }
                }
            }
        }
        // Drop tombstones beyond the original hierarchy; repeated undo of
        // an appended object must not grow the overlay indefinitely.
        self.delta.retain(|i,v|*i<self.base_len||v.is_some());
        Ok(self.delta.len()<=128usize.max(self.base_len/32).min(2048))
    }
    pub(crate) fn query(&self,b:Bounds)->Vec<usize>{
        let mut entries=vec![];
        self.root.query(rect(b),&mut entries);
        entries.extend(self.unbounded.iter().copied());
        entries.retain(|e|!self.delta.contains_key(&e.index));
        entries.extend(self.delta.values().filter_map(|v|*v).filter(|e|intersects(e.bounds,b)));
        entries.sort_unstable_by(|a,b|(b.rank,b.index).cmp(&(a.rank,a.index)));
        entries.into_iter().map(|e|e.index).collect()
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn adaptive_demand_is_saturating(){
        let cache=AdaptiveIndex::default();
        cache.observe(usize::MAX-1);cache.observe(4);
        assert_eq!(cache.scanned.load(std::sync::atomic::Ordering::Relaxed),usize::MAX);
        assert!(cache.index.get().is_none());
    }
    #[test]
    fn semantic_unbounded_entries_preserve_order_and_delta_shadowing(){
        let near=Entry{bounds:[0.,0.,10.,10.],index:0,rank:0};
        let far=Entry{bounds:[100.,100.,110.,110.],index:1,rank:1};
        let unknown=Entry{bounds:[f64::NEG_INFINITY,f64::NEG_INFINITY,f64::INFINITY,f64::INFINITY],index:2,rank:1};
        let mut index=SpatialIndex{domain:Domain::Semantic,root:build_tree(vec![near,far]),unbounded:vec![unknown],base_len:3,..Default::default()};
        assert_eq!(index.query([1.,1.,2.,2.]),vec![2,0]);
        index.delta.insert(2,None);
        assert_eq!(index.query([1.,1.,2.,2.]),vec![0]);
        index.delta.insert(2,Some(unknown));
        assert_eq!(index.query([101.,101.,102.,102.]),vec![2,1]);
        let locked=Layer{id:0,name:"reference".into(),visible:true,locked:true,frame:None};
        assert!(Domain::Semantic.editable(&locked));
        assert!(!Domain::Hit.editable(&locked));
    }
    #[test]
    fn hierarchy_matches_exhaustive_queries_and_stacking_order(){
        let entries:Vec<_>=(0..10000).map(|i|{let x=(i%100) as f64*10.;let y=(i/100) as f64*10.;Entry{bounds:[x,y,x+8.,y+8.],index:i,rank:i%3}}).collect();
        let tree=SpatialIndex{root:build_tree(entries.clone()),..Default::default()};
        for b in [[0.,0.,0.,0.],[51.,29.,72.,65.],[500.,500.,800.,900.],[-30.,-50.,2000.,2000.],[1100.,1100.,1200.,1200.]]{
            let mut expected:Vec<_>=entries.iter().copied().filter(|e|intersects(e.bounds,b)).collect();
            expected.sort_unstable_by(|a,b|(b.rank,b.index).cmp(&(a.rank,a.index)));
            assert_eq!(tree.query(b),expected.iter().map(|e|e.index).collect::<Vec<_>>());
        }
    }
}
