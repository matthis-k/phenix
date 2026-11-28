//! Retained local-space command and point sequences, independent of any
//! native path, polygon, GPU buffer, paint device or viewport.
use crate::damage::Rect;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind{Commands,Points}
impl Kind{
    pub fn stride(self)->usize{match self{Self::Commands=>7,Self::Points=>2}}
}
#[derive(Debug)]
pub struct Geometry{
    kind:Kind,values:Vec<f64>,blocks:Vec<Rect>
}
const BLOCK:usize=256;
impl Geometry{
    pub fn kind(&self)->Kind{self.kind}
    pub fn values(&self)->&[f64]{&self.values}
    pub fn len(&self)->usize{self.values.len()/self.kind.stride()}
    pub fn is_empty(&self)->bool{self.values.is_empty()}
    /// The prefix is guaranteed unchanged by the producer. All tail
    /// validation precedes publication; previous geometry is immutable.
    pub fn prepare(kind:Kind,prior:Option<&Self>,keep:usize,tail:&[f64])->Option<Self>{
        let stride=kind.stride();
        let prior=prior.filter(|p|p.kind==kind);
        if keep>prior.map_or(0,Self::len)||tail.len()%stride!=0||!tail.iter().all(|v|v.is_finite()){return None;}
        if kind==Kind::Commands&&tail.chunks_exact(stride).any(|v|![0.,1.,2.,3.].contains(&v[0])){return None;}
        let prefix=keep.checked_mul(stride)?;
        let mut values=Vec::with_capacity(prefix.checked_add(tail.len())?);
        if prefix>0{values.extend_from_slice(&prior?.values[..prefix]);}
        values.extend_from_slice(tail);
        let mut blocks=Vec::new();
        if kind==Kind::Points&&values.len()/2>=512{
            let reused=prior.map_or(0,|p|(keep/BLOCK).min(p.blocks.len()));
            if reused>0{blocks.extend_from_slice(&prior?.blocks[..reused]);}
            for block in values[reused*BLOCK*2..].chunks(BLOCK*2){
                let bounds=block.chunks_exact(2).map(|p|Rect{left:p[0],top:p[1],right:p[0],bottom:p[1]}).reduce(Rect::union)?;
                blocks.push(bounds);
            }
        }
        Some(Self{kind,values,blocks})
    }
    /// A conservative contiguous span preserves point order and the
    /// original batching/blending semantics. Invalid bounds use all points.
    pub fn visible_points(&self,query:Rect)->(usize,usize){
        if self.kind!=Kind::Points||!query.valid()||self.blocks.is_empty(){return (0,self.len());}
        let mut first=None;let mut last=0;
        for (i,b) in self.blocks.iter().enumerate(){
            if b.right<query.left||b.left>query.right||b.bottom<query.top||b.top>query.bottom{continue;}
            first.get_or_insert(i);last=i;
        }
        first.map_or((0,0),|i|{let start=i*BLOCK;let end=((last+1)*BLOCK).min(self.len());(start,end-start)})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn point_spans_preserve_order_after_suffix_replacement(){
        let data:Vec<_>=(0..1024).flat_map(|i|[i as f64,0.]).collect();
        let old=Geometry::prepare(Kind::Points,None,0,&data).unwrap();
        let tail=[1000.,0.,-100.,0.];
        let new=Geometry::prepare(Kind::Points,Some(&old),768,&tail).unwrap();
        let mut values=data[..1536].to_vec();values.extend(tail);
        let full=Geometry::prepare(Kind::Points,None,0,&values).unwrap();
        assert_eq!(new.values(),full.values());
        for x in [-110.,0.,255.,500.,1000.,1200.]{
            let q=Rect{left:x,top:-1.,right:x+20.,bottom:1.};
            let span=new.visible_points(q);
            assert_eq!(span,full.visible_points(q));
            for (i,p) in new.values().chunks_exact(2).enumerate(){
                if q.left<=p[0]&&p[0]<=q.right{assert!(i>=span.0&&i<span.0+span.1);}
            }
        }
    }
    #[test]fn rejects_invalid_commands_and_cross_kind_prefix(){
        let a=Geometry::prepare(Kind::Commands,None,0,&[0.,1.,2.,0.,0.,0.,0.]).unwrap();
        assert!(Geometry::prepare(Kind::Points,Some(&a),1,&[]).is_none());
        assert!(Geometry::prepare(Kind::Commands,Some(&a),1,&[4.;7]).is_none());
        assert!(Geometry::prepare(Kind::Commands,Some(&a),1,&[f64::NAN;7]).is_none());
        let b=Geometry::prepare(Kind::Commands,Some(&a),1,&[3.,0.,0.,0.,0.,0.,0.]).unwrap();
        assert_eq!(b.len(),2);assert_eq!(&b.values()[..7],a.values());
    }
}
