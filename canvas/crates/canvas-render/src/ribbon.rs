//! Retained, renderer-independent ribbon geometry in local coordinates.
//! No device dimensions, pixel buffers, Qt objects or GPU handles.
use crate::damage::Rect;
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Section{pub left_x:f64,pub left_y:f64,pub right_x:f64,pub right_y:f64,pub alpha:f64}
impl Section{
    fn bounds(self)->Rect{Rect{left:self.left_x.min(self.right_x),top:self.left_y.min(self.right_y),right:self.left_x.max(self.right_x),bottom:self.left_y.max(self.right_y)}}
}
#[derive(Clone,Copy,Debug)]
pub struct Chunk{pub first:usize,pub last:usize,pub bounds:Rect,pub min_alpha:f64,pub max_alpha:f64}
#[derive(Debug)]
pub struct Ribbon{sections:Vec<Section>,chunks:Vec<Chunk>,uniform_alpha:bool}
impl Default for Ribbon{
    fn default()->Self{Self{sections:Vec::new(),chunks:Vec::new(),uniform_alpha:true}}
}
impl Ribbon{
    pub fn sections(&self)->&[Section]{&self.sections}
    pub fn chunks(&self)->&[Chunk]{&self.chunks}
    pub fn uniform_alpha(&self)->bool{self.uniform_alpha}
    /// Caller guarantees the first keep sections of the new sequence are
    /// unchanged. Full blocks are retained; the boundary block is rebuilt.
    pub fn prepare(values:&[f64],prior:Option<&Self>,keep:usize)->Option<Self>{
        if values.len()%5!=0{return None;}
        let count=values.len()/5;
        if count<2{return Some(Self::default());}
        let keep=prior.filter(|p|keep<=p.sections.len()&&keep<=count).map_or(0,|_|keep);
        Self::prepare_tail(&values[keep*5..],prior,keep)
    }
    /// Supply only the replacement suffix, avoiding a second full-prefix
    /// transfer through the native bridge.
    pub fn prepare_tail(values:&[f64],prior:Option<&Self>,keep:usize)->Option<Self>{
        if values.len()%5!=0||keep>prior.map_or(0,|p|p.sections.len()){return None;}
        let count=keep.checked_add(values.len()/5)?;
        if count<2{return Some(Self::default());}
        let mut sections=Vec::with_capacity(count);
        if keep>0{sections.extend_from_slice(&prior?.sections[..keep]);}
        for s in values.chunks_exact(5){
            if !s.iter().all(|v|v.is_finite()){return None;}
            sections.push(Section{left_x:s[0],left_y:s[1],right_x:s[2],right_y:s[3],alpha:s[4].clamp(0.,1.)});
        }
        let mut chunks=Vec::new();
        let mut first=0;
        const BLOCK:usize=32;
        if keep>0{
            for c in &prior?.chunks{
                if c.last>=keep||c.last-c.first!=BLOCK{break;}
                chunks.push(*c);first=c.last;
            }
        }
        while first+1<sections.len(){
            let last=(first+BLOCK).min(sections.len()-1);
            let mut bounds=sections[first].bounds();
            let mut min_alpha=sections[first].alpha;
            let mut max_alpha=min_alpha;
            for s in &sections[first..=last]{
                bounds=bounds.union(s.bounds());min_alpha=min_alpha.min(s.alpha);max_alpha=max_alpha.max(s.alpha);
            }
            chunks.push(Chunk{first,last,bounds,min_alpha,max_alpha});first=last;
        }
        let alpha=sections[0].alpha;
        let uniform_alpha=chunks.iter().all(|c|c.min_alpha==alpha&&c.max_alpha==alpha);
        Some(Self{sections,chunks,uniform_alpha})
    }
    /// Old and new mutable tail, including the first segment that joins
    /// the retained prefix. Bounds are local and can serve any backend.
    pub fn changed_bounds(&self,previous:&Self,keep:usize)->Option<Rect>{
        if keep==0||keep>self.sections.len()||keep>previous.sections.len(){return None;}
        if keep==self.sections.len()&&keep==previous.sections.len(){return None;}
        previous.sections[keep-1..].iter().chain(&self.sections[keep-1..]).map(|s|s.bounds()).reduce(Rect::union)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn fixture(n:usize)->Vec<f64>{(0..n).flat_map(|i|[i as f64,0.,i as f64,5.,(i%7) as f64/7.]).collect()}
    #[test]
    fn retained_geometry_matches_fresh_across_append_replace_truncate(){
        let mut values=fixture(128);
        let mut previous=Ribbon::prepare(&values,None,0).unwrap();
        for (count,keep) in [(144,128),(144,93),(62,62),(160,62)]{
            let mut next=fixture(count);
            next[..keep*5].copy_from_slice(&values[..keep*5]);
            if keep<count{next[keep*5+1]=91.;}
            let actual=Ribbon::prepare(&next,Some(&previous),keep).unwrap();
            let fresh=Ribbon::prepare(&next,None,0).unwrap();
            assert_eq!(actual.sections(),fresh.sections());
            assert_eq!(actual.chunks.len(),fresh.chunks.len());
            for (a,b) in actual.chunks.iter().zip(&fresh.chunks){assert_eq!((a.first,a.last,a.bounds.left,a.bounds.bottom,a.min_alpha,a.max_alpha),(b.first,b.last,b.bounds.left,b.bounds.bottom,b.min_alpha,b.max_alpha));}
            assert!(actual.changed_bounds(&previous,keep).is_some());
            previous=actual;values=next;
        }
    }
}
