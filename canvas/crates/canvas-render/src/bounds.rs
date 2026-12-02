//! Shared conservative spatial broad phase for retained scene and editor queries.
//! The caller owns semantic bounds and authoritative paint order. Unknown
//! bounds always remain candidates. A query cannot authorize skipping
//! composition barriers, hidden replacements, or preview transforms.
use crate::damage::Rect;
use std::collections::BTreeMap;

fn intersects(a:Rect,b:Rect)->bool{
    a.left<=b.right&&a.right>=b.left&&a.top<=b.bottom&&a.bottom>=b.top
}
#[derive(Clone,Copy)]
struct Entry<T>{bounds:Rect,value:T}
enum Node<T>{Leaf{bounds:Rect,entries:Vec<Entry<T>>},Branch{bounds:Rect,left:Box<Node<T>>,right:Box<Node<T>>}}
impl<T:Copy> Node<T>{
    fn build(mut entries:Vec<Entry<T>>)->Option<Self>{
        let bounds=entries.iter().map(|e|e.bounds).reduce(Rect::union)?;
        if entries.len()<=8{return Some(Self::Leaf{bounds,entries});}
        let vertical=bounds.bottom-bounds.top>bounds.right-bounds.left;
        let center=|e:&Entry<T>|if vertical{e.bounds.top*0.5+e.bounds.bottom*0.5}
            else{e.bounds.left*0.5+e.bounds.right*0.5};
        let mid=entries.len()/2;
        entries.select_nth_unstable_by(mid,|a,b|center(a).total_cmp(&center(b)));
        let right=entries.split_off(mid);
        Some(Self::Branch{bounds,left:Box::new(Self::build(entries)?),right:Box::new(Self::build(right)?)})
    }
    fn query(&self,b:Rect,valid:bool,out:&mut Vec<T>){
        match self{
            Self::Leaf{bounds,entries}=>if !valid||intersects(*bounds,b){
                out.extend(entries.iter().filter(|e|!valid||intersects(e.bounds,b)).map(|e|e.value));
            },
            Self::Branch{bounds,left,right}=>if !valid||intersects(*bounds,b){
                left.query(b,valid,out);right.query(b,valid,out);
            }
        }
    }
}
/// Packed immutable hierarchy. Query ordering is deliberately unspecified;
/// domain-specific clients restore the authoritative order after selection.
pub struct BoundsTree<T>{root:Option<Node<T>>,unknown:Vec<T>}
impl<T> Default for BoundsTree<T>{fn default()->Self{Self{root:None,unknown:vec![]}}}
impl<T:Copy> BoundsTree<T>{
    pub fn build(entries:impl IntoIterator<Item=(Rect,T)>)->Self{
        let mut bounded=vec![];let mut unknown=vec![];
        for (bounds,value) in entries{
            if bounds.valid(){bounded.push(Entry{bounds,value});}else{unknown.push(value);}
        }
        Self{root:Node::build(bounded),unknown}
    }
    /// Append candidates to the supplied reusable result. Non-finite or
    /// inverted queries conservatively return every entry.
    pub fn query(&self,bounds:Rect,out:&mut Vec<T>){
        if let Some(root)=&self.root{root.query(bounds,bounds.valid(),out);}
        out.extend(self.unknown.iter().copied());
    }
}

/// Scene index keyed by authoritative ordered slot, not object ID. Sparse
/// changes at stable slots shadow the packed tree. Reordering or shifting
/// slots requires rebuilding from the new ordered scene.
#[derive(Default)]
pub struct OrderedBounds{
    tree:BoundsTree<usize>,
    delta:BTreeMap<usize,Option<Rect>>,
    base_len:usize,
}
impl OrderedBounds{
    pub fn build(bounds:&[Rect])->Self{
        Self{tree:BoundsTree::build(bounds.iter().copied().enumerate().map(|(i,b)|(b,i))),
            delta:BTreeMap::new(),base_len:bounds.len()}
    }
    /// Set a changed/added slot; invalid bounds mean always visible.
    pub fn set(&mut self,slot:usize,bounds:Rect){self.delta.insert(slot,Some(bounds));}
    /// Remove a slot without shifting any other slot.
    pub fn remove(&mut self,slot:usize){
        if slot<self.base_len{self.delta.insert(slot,None);}else{self.delta.remove(&slot);}
    }
    pub fn should_rebuild(&self)->bool{self.delta.len()>128usize.max(self.base_len/32).min(2048)}
    /// Return sorted, deduplicated paint slots. Explicitly required slots
    /// (e.g. moving objects or replacement sources) are included even if
    /// their old bounds miss the query. The host must provide live slots.
    pub fn query(&self,bounds:Rect,required:&[usize],out:&mut Vec<usize>){
        out.clear();
        self.tree.query(bounds,out);
        out.retain(|i|!self.delta.contains_key(i));
        out.extend(self.delta.iter().filter_map(|(&i,b)|{
            b.filter(|b|!bounds.valid()||!b.valid()||intersects(*b,bounds)).map(|_|i)
        }));
        out.extend_from_slice(required);
        out.sort_unstable();out.dedup();
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn r(x:f64,y:f64,w:f64,h:f64)->Rect{Rect{left:x,top:y,right:x+w,bottom:y+h}}
    fn unknown()->Rect{r(f64::NAN,0.,0.,0.)}
    #[test]
    fn ordered_queries_match_exhaustive_scene_after_sparse_edits(){
        let mut bounds:Vec<_>=(0..100_128).map(|i|r((i%317) as f64*20.,(i/317) as f64*20.,8.,8.)).collect();
        bounds[17]=unknown();
        let mut index=OrderedBounds::build(&bounds);
        let mut expected:Vec<Option<Rect>>=bounds.into_iter().map(Some).collect();
        let mut out=vec![];
        index.set(100_000,r(0.,0.,10.,10.));expected[100_000]=Some(r(0.,0.,10.,10.));
        index.remove(0);expected[0]=None;
        index.set(2,unknown());expected[2]=Some(unknown());
        index.set(100_128,r(3.,3.,1.,1.));expected.push(Some(r(3.,3.,1.,1.)));
        for query in [r(0.,0.,64.,64.),r(100.,300.,10.,20.),r(-100.,-100.,1.,1.),r(1000.,1000.,500.,500.),unknown()]{
            let required=[100_001,100_128,100_001];
            index.query(query,&required,&mut out);
            let want:Vec<_>=expected.iter().enumerate().filter_map(|(i,b)|b.filter(|b|
                required.contains(&i)||!query.valid()||!b.valid()||intersects(*b,query)).map(|_|i)).collect();
            assert_eq!(out,want);
        }
        assert!(!index.should_rebuild());
    }
    #[test]
    fn append_undo_does_not_accumulate_tombstones(){
        let mut index=OrderedBounds::build(&[r(0.,0.,1.,1.)]);
        for i in 1..10_000{index.set(i,unknown());index.remove(i);}
        assert!(!index.should_rebuild());let mut out=vec![];
        index.query(r(0.,0.,0.,0.),&[],&mut out);assert_eq!(out,vec![0]);
    }
    #[test]
    fn bounded_overlay_requests_rebuild(){
        let mut index=OrderedBounds::build(&[]);
        for i in 0..129{index.set(i,unknown());}
        assert!(index.should_rebuild());
    }
}
