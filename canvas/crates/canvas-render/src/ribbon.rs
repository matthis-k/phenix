//! Retained, renderer-independent ribbon geometry in local coordinates.
//! No device dimensions, pixel buffers, Qt objects or GPU handles.
use crate::damage::Rect;
use std::sync::Arc;
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Section{pub left_x:f64,pub left_y:f64,pub right_x:f64,pub right_y:f64,pub alpha:f64}
impl Section{
    fn bounds(self)->Rect{Rect{left:self.left_x.min(self.right_x),top:self.left_y.min(self.right_y),right:self.left_x.max(self.right_x),bottom:self.left_y.max(self.right_y)}}
}
#[derive(Clone,Copy,Debug)]
pub struct Chunk{pub first:usize,pub last:usize,pub bounds:Rect,pub min_alpha:f64,pub max_alpha:f64,orientation:u8}
#[derive(Clone,Debug)]
pub struct Ribbon{sections:Arc<Vec<Section>>,chunks:Arc<Vec<Chunk>>,uniform_alpha:bool,contour_safe:bool}
impl Default for Ribbon{
    fn default()->Self{Self{sections:Arc::new(Vec::new()),chunks:Arc::new(Vec::new()),uniform_alpha:true,contour_safe:true}}
}
impl Ribbon{
    pub fn sections(&self)->&[Section]{&self.sections}
    pub fn chunks(&self)->&[Chunk]{&self.chunks}
    pub fn uniform_alpha(&self)->bool{self.uniform_alpha}
    /// Winding fill is equivalent to the union of strip triangles only
    /// when all nondegenerate oriented triangles agree in orientation.
    pub fn contour_safe(&self)->bool{self.contour_safe}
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
        if let Some(p)=prior.filter(|p|keep==p.sections.len()&&values.is_empty()){return Some(p.clone());}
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
            for c in prior?.chunks.iter(){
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
            let mut orientation=0u8;
            let sign=|a:(f64,f64),b:(f64,f64),c:(f64,f64)|{
                let area=(b.0-a.0)*(c.1-a.1)-(b.1-a.1)*(c.0-a.0);
                if !area.is_finite(){3}else if area>0.{1}else if area<0.{2}else{0}
            };
            for pair in sections[first..=last].windows(2){
                let a=(pair[0].left_x,pair[0].left_y);let b=(pair[0].right_x,pair[0].right_y);
                let c=(pair[1].left_x,pair[1].left_y);let d=(pair[1].right_x,pair[1].right_y);
                orientation|=sign(a,b,c)|sign(b,d,c);
            }
            chunks.push(Chunk{first,last,bounds,min_alpha,max_alpha,orientation});first=last;
        }
        let alpha=sections[0].alpha;
        let uniform_alpha=chunks.iter().all(|c|c.min_alpha==alpha&&c.max_alpha==alpha);
        let contour_safe=chunks.iter().fold(0u8,|mask,c|mask|c.orientation)!=3;
        Some(Self{sections:Arc::new(sections),chunks:Arc::new(chunks),uniform_alpha,contour_safe})
    }
    /// Old and new mutable tail, including the first segment that joins
    /// the retained prefix. Bounds are local and can serve any backend.
    pub fn changed_bounds(&self,previous:&Self,keep:usize)->Option<Rect>{
        if keep==0||keep>self.sections.len()||keep>previous.sections.len(){return None;}
        if keep==self.sections.len()&&keep==previous.sections.len(){return None;}
        Some(previous.suffix_bounds(keep-1).union(self.suffix_bounds(keep-1)))
    }
    // Chunks overlap at their shared endpoint. Reuse complete chunk bounds,
    // inspecting only the partial boundary chunk. This is the exact same
    // extent as visiting each section, without scanning long replaced tails.
    fn suffix_bounds(&self,start:usize)->Rect{
        let mut bounds=self.sections[start].bounds();
        let first=self.chunks.partition_point(|chunk|chunk.last<start);
        for chunk in &self.chunks[first..]{
            if chunk.first>=start{
                bounds=bounds.union(chunk.bounds);
            }else{
                for section in &self.sections[start..=chunk.last]{
                    bounds=bounds.union(section.bounds());
                }
            }
        }
        bounds
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn fixture(n:usize)->Vec<f64>{(0..n).flat_map(|i|[i as f64,0.,i as f64,5.,(i%7) as f64/7.]).collect()}
    #[test]
    fn folded_uniform_ribbon_requires_union_coverage(){
        let straight=[10.,10.,10.,30.,1.,60.,10.,60.,30.,1.];
        let old=Ribbon::prepare(&straight,None,0).unwrap();
        assert!(old.uniform_alpha()&&old.contour_safe());
        // A short reversal sweeps the same area in the opposite direction.
        let folded=Ribbon::prepare_tail(&[20.,10.,20.,30.,1.],Some(&old),2).unwrap();
        assert!(folded.uniform_alpha()&&!folded.contour_safe());
        let fixed=Ribbon::prepare_tail(&[80.,10.,80.,30.,1.],Some(&folded),2).unwrap();
        assert!(fixed.contour_safe());
        let mut long:Vec<_>=(0..100).flat_map(|i|[i as f64,10.,i as f64,30.,1.]).collect();
        let old=Ribbon::prepare(&long,None,0).unwrap();
        long.extend([20.,10.,20.,30.,1.]);
        let incremental=Ribbon::prepare(&long,Some(&old),100).unwrap();
        assert!(!incremental.contour_safe());
        assert_eq!(incremental.contour_safe(),Ribbon::prepare(&long,None,0).unwrap().contour_safe());
    }
    #[test]
    fn unchanged_ribbon_shares_sections_and_alpha_summaries(){
        let old=Ribbon::prepare(&fixture(129),None,0).unwrap();
        let same=Ribbon::prepare_tail(&[],Some(&old),129).unwrap();
        assert!(Arc::ptr_eq(&old.sections,&same.sections));
        assert!(Arc::ptr_eq(&old.chunks,&same.chunks));
        assert!(same.changed_bounds(&old,129).is_none());
        let short=Ribbon::prepare_tail(&[],Some(&old),64).unwrap();
        assert_eq!(short.sections(),&old.sections()[..64]);
        assert!(!Arc::ptr_eq(&old.sections,&short.sections));
    }
    #[test]
    fn chunk_suffix_damage_matches_exact_section_scan(){
        let values:Vec<_>=(0..257).flat_map(|i|{
            let x=(i as f64*0.73).sin()*100.;
            let y=(i as f64*0.31).cos()*90.;
            [x,y,x+3.,y-7.,0.5]
        }).collect();
        let prior=Ribbon::prepare(&values,None,0).unwrap();
        for keep in 1..=257{
            let mut tail=fixture(17);
            tail[0]=-200.;
            let next=Ribbon::prepare_tail(&tail,Some(&prior),keep).unwrap();
            let expected=prior.sections()[keep-1..].iter()
                .chain(&next.sections()[keep-1..])
                .map(|s|s.bounds()).reduce(Rect::union).unwrap();
            let actual=next.changed_bounds(&prior,keep).unwrap();
            assert_eq!([actual.left,actual.top,actual.right,actual.bottom],
                [expected.left,expected.top,expected.right,expected.bottom],"keep={keep}");
        }
        for keep in 2..257{
            let next=Ribbon::prepare_tail(&[],Some(&prior),keep).unwrap();
            let expected=prior.sections()[keep-1..].iter()
                .map(|s|s.bounds()).reduce(Rect::union).unwrap();
            let actual=next.changed_bounds(&prior,keep).unwrap();
            assert_eq!([actual.left,actual.top,actual.right,actual.bottom],
                [expected.left,expected.top,expected.right,expected.bottom],"truncate={keep}");
        }
    }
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
            for (a,b) in actual.chunks.iter().zip(fresh.chunks.iter()){assert_eq!((a.first,a.last,a.bounds.left,a.bounds.bottom,a.min_alpha,a.max_alpha),(b.first,b.last,b.bounds.left,b.bounds.bottom,b.min_alpha,b.max_alpha));}
            assert!(actual.changed_bounds(&previous,keep).is_some());
            previous=actual;values=next;
        }
    }
}
