//! Packed bounds hierarchy plus a bounded mutation overlay.
//! Exact geometry tests remain the authority; this is only a broad phase.
//! No dependency/lockfile changes are needed for the first implementation.
use super::*;
type Bounds=[f64;4];
fn union(a:Bounds,b:Bounds)->Bounds{[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]}
fn intersects(a:Bounds,b:Bounds)->bool{a[0]<=b[2]&&a[2]>=b[0]&&a[1]<=b[3]&&a[3]>=b[1]}
#[derive(Clone,Copy)]
struct Entry{bounds:Bounds,index:usize,rank:usize}
enum Node{Leaf{bounds:Bounds,entries:Vec<Entry>},Branch{bounds:Bounds,left:Box<Node>,right:Box<Node>}}
impl Node{
    fn build(mut entries:Vec<Entry>)->Option<Self>{
        let bounds=entries.iter().map(|e|e.bounds).reduce(union)?;
        if entries.len()<=8{return Some(Self::Leaf{bounds,entries});}
        let axis=usize::from(bounds[3]-bounds[1]>bounds[2]-bounds[0]);
        let mid=entries.len()/2;
        entries.select_nth_unstable_by(mid,|a,b|(a.bounds[axis]*0.5+a.bounds[axis+2]*0.5).total_cmp(&(b.bounds[axis]*0.5+b.bounds[axis+2]*0.5)));
        let right=entries.split_off(mid);
        Some(Self::Branch{bounds,left:Box::new(Self::build(entries)?),right:Box::new(Self::build(right)?)})
    }
    fn query(&self,b:Bounds,out:&mut Vec<Entry>){
        match self{
            Self::Leaf{bounds,entries}=>if intersects(*bounds,b){out.extend(entries.iter().copied().filter(|e|intersects(e.bounds,b)));},
            Self::Branch{bounds,left,right}=>if intersects(*bounds,b){left.query(b,out);right.query(b,out);}
        }
    }
}
#[derive(Default)]
pub(crate) struct SpatialIndex{root:Option<Node>,delta:BTreeMap<usize,Option<Entry>>,base_len:usize}
impl SpatialIndex{
    pub(crate) fn build(doc:&Document,c:&Contributions)->Result<Self>{
        let layers:BTreeMap<_,_>=doc.layers().iter().enumerate().filter(|(_,l)|l.visible&&!l.locked).map(|(rank,l)|(l.id,rank)).collect();
        let mut entries=vec![];
        for (index,o) in doc.objects().iter().enumerate(){
            let Some(&rank)=layers.get(&o.layer)else{continue;};
            if let Some(bounds)=c.hit_bounds(o)?{
                if bounds.iter().all(|v|v.is_finite()){
                    entries.push(Entry{bounds,index,rank});
                }
            }
        }
        Ok(Self{root:Node::build(entries),delta:BTreeMap::new(),base_len:doc.objects().len()})
    }
    /// Local changes shadow the immutable hierarchy. Structural changes
    /// that shift existing indices and large deltas trigger a lazy rebuild.
    pub(crate) fn update(&mut self,doc:&Document,c:&Contributions,changes:&DocumentChanges)->Result<bool>{
        if changes.layers_changed||!changes.positions_preserved||!changes.resources_changed.is_empty(){return Ok(false);}
        let ranks:BTreeMap<_,_>=doc.layers().iter().enumerate().filter(|(_,l)|l.visible&&!l.locked).map(|(rank,l)|(l.id,rank)).collect();
        for change in changes.objects.values(){
            if !change.render_changed()&&change.before.as_ref().map(|o|o.layer)==change.after.as_ref().map(|o|o.layer){continue;}
            if let Some(i)=change.before_pos{self.delta.insert(i,None);}
            if let (Some(i),Some(o))=(change.after_pos,change.after.as_ref()){
                if let Some(&rank)=ranks.get(&o.layer){
                    if let Some(bounds)=c.hit_bounds(o)?{
                        if bounds.iter().all(|v|v.is_finite()){self.delta.insert(i,Some(Entry{bounds,index:i,rank}));}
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
        if let Some(root)=&self.root{root.query(b,&mut entries);}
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
    fn hierarchy_matches_exhaustive_queries_and_stacking_order(){
        let entries:Vec<_>=(0..10000).map(|i|{let x=(i%100) as f64*10.;let y=(i/100) as f64*10.;Entry{bounds:[x,y,x+8.,y+8.],index:i,rank:i%3}}).collect();
        let tree=SpatialIndex{root:Node::build(entries.clone()),..Default::default()};
        for b in [[0.,0.,0.,0.],[51.,29.,72.,65.],[500.,500.,800.,900.],[-30.,-50.,2000.,2000.],[1100.,1100.,1200.,1200.]]{
            let mut expected:Vec<_>=entries.iter().copied().filter(|e|intersects(e.bounds,b)).collect();
            expected.sort_unstable_by(|a,b|(b.rank,b.index).cmp(&(a.rank,a.index)));
            assert_eq!(tree.query(b),expected.iter().map(|e|e.index).collect::<Vec<_>>());
        }
    }
}
