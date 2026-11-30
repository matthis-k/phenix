//! Shared ordered composition policy for retained render resources.
//! The backend owns execution, not invalidation or prefix selection.
use std::{ops::Range,sync::Arc};

/// Exact content identity. The producer MUST change revision whenever
/// geometry, transform, material, clip, or any other evaluated input changes.
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Member { pub id:u64, pub revision:u64 }

/// The core never assumes that arbitrary plugin operations are append-safe.
/// Ordered append is an opt-in contract: loading the exact prior result
/// and executing a suffix must equal a complete replay in authoritative order.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Capability { ReplayOnly, OrderedAppend }

#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Update { Reuse, Append(Range<usize>), Replay(Range<usize>) }

/// Same target includes the document lattice, composition domain, material
/// evaluator revision, resolution, blend state, and resource format.
/// Pan is intentionally not a target identity.
pub fn retained_prefix(cached:Option<usize>,same_target:bool,common:usize,stable:usize)->Option<usize>{
    cached.filter(|&n|same_target&&n<=common&&n<=stable)
}
pub fn update(previous:Option<&[Member]>,next:&[Member],capability:Capability)->Update{
    let Some(previous)=previous else{return Update::Replay(0..next.len());};
    if previous==next{return Update::Reuse;}
    if capability==Capability::OrderedAppend&&next.starts_with(previous){
        return Update::Append(previous.len()..next.len());
    }
    Update::Replay(0..next.len())
}

/// Backend-produced immutable snapshot. The tile cache owns admission,
/// eviction and damage policy. All resource handles may be leased by a
/// displayed frame, so updating an existing target MUST NOT mutate a
/// previously published resource. A backend can copy-on-write, copy GPU
/// contents, or otherwise preserve that snapshot.
#[derive(Clone)]
pub struct State<R>{
    members:Arc<[Member]>,
    resource:R,
}
impl<R> State<R>{
    pub fn resource(&self)->&R{&self.resource}
    pub fn members(&self)->&[Member]{&self.members}
}
pub trait Backend{
    type Resource:Clone;
    type Error;
    fn capability(&self)->Capability;
    /// Create a new complete target. When base is present, load its
    /// unchanged prefix and execute only the supplied suffix.
    /// On failure no old resource or published metadata may change.
    fn compose(&mut self,base:Option<&Self::Resource>,members:&[Member])->Result<Self::Resource,Self::Error>;
    fn memory_cost(&self,resource:&Self::Resource)->usize;
}
/// Prepare a new resource without touching the old cache entry. Metadata
/// is charged to the same budget as the resource, not a second cache.
pub fn prepare<B:Backend>(previous:Option<&State<B::Resource>>,next:Arc<[Member]>,backend:&mut B)
    ->Result<(State<B::Resource>,Update,usize),B::Error>{
    let plan=update(previous.map(State::members),&next,backend.capability());
    let resource=match &plan{
        Update::Reuse=>previous.expect("reuse requires a prior state").resource.clone(),
        Update::Append(range)=>backend.compose(previous.map(State::resource),&next[range.clone()])?,
        Update::Replay(range)=>backend.compose(None,&next[range.clone()])?,
    };
    let bytes=backend.memory_cost(&resource)
        .saturating_add(next.len().saturating_mul(std::mem::size_of::<Member>()))
        .saturating_add(std::mem::size_of::<State<B::Resource>>());
    Ok((State{members:next,resource},plan,bytes))
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::tiles::{Cache,CacheKey};
    #[derive(Default)]
    struct Mock{work:usize,fail:bool,replay_only:bool}
    impl Backend for Mock{
        type Resource=Arc<Vec<Member>>;
        type Error=();
        fn capability(&self)->Capability{if self.replay_only{Capability::ReplayOnly}else{Capability::OrderedAppend}}
        fn compose(&mut self,base:Option<&Self::Resource>,members:&[Member])->Result<Self::Resource,()>{
            self.work+=members.len();
            if self.fail{return Err(());}
            let mut result=base.map(|v|v.as_ref().clone()).unwrap_or_default();
            result.extend_from_slice(members);
            Ok(Arc::new(result))
        }
        fn memory_cost(&self,r:&Self::Resource)->usize{r.len()*std::mem::size_of::<Member>()}
    }
    fn m(id:u64,revision:u64)->Member{Member{id,revision}}
    fn key(x:i64,scope:&[u8])->CacheKey{CacheKey{scope:scope.to_vec(),x,y:0}}
    #[test]fn append_cost_is_independent_of_existing_overlap(){
        for n in [1,100,10_000]{
            let mut c=Cache::new(1_000_000,256);
            let mut b=Mock::default();
            let k=key(0,b"layer/scale/format");
            let mut members:Vec<_>=(0..n).map(|id|m(id,0)).collect();
            let (old,plan)=c.compose(k.clone(),members.clone().into(),&mut b).unwrap();
            assert_eq!(plan,Update::Replay(0..n as usize));
            members.push(m(n,0));b.work=0;
            let (new,plan)=c.compose(k.clone(),members.clone().into(),&mut b).unwrap();
            assert_eq!(plan,Update::Append(n as usize..n as usize+1));
            assert_eq!(b.work,1);
            assert_eq!(new.resource().as_slice(),members.as_slice());
            assert_eq!(old.members().len(),n as usize);
            let (_,plan)=c.compose(k,members.into(),&mut b).unwrap();
            assert_eq!(plan,Update::Reuse);assert_eq!(b.work,1);
        }
    }
    #[test]fn edits_reorder_remove_and_undo_replay_only_changed_tile(){
        let mut c=Cache::new(1_000_000,256);
        let mut b=Mock::default();
        let k=key(0,b"layer");let other=key(1,b"layer");
        let original=vec![m(1,0),m(2,0),m(3,0)];
        let (untouched,_)=c.compose(other.clone(),vec![m(99,0)].into(),&mut b).unwrap();
        c.compose(k.clone(),original.clone().into(),&mut b).unwrap();
        for changed in [vec![m(1,1),m(2,0),m(3,0)],vec![m(3,0),m(2,0)],vec![m(2,0),m(3,0)],original]{
            b.work=0;
            let (s,p)=c.compose(k.clone(),changed.clone().into(),&mut b).unwrap();
            assert_eq!(p,Update::Replay(0..changed.len()));
            assert_eq!(b.work,changed.len());
            assert_eq!(s.resource().as_slice(),changed.as_slice());
            let (same,p)=c.compose(other.clone(),vec![m(99,0)].into(),&mut b).unwrap();
            assert_eq!(p,Update::Reuse);
            assert!(Arc::ptr_eq(same.resource(),untouched.resource()));
        }
    }
    #[test]fn failed_updates_preserve_previous_snapshot_and_budget(){
        let mut c=Cache::new(4096,256);
        let mut b=Mock::default();
        let k=key(0,b"scale1");
        c.compose(k.clone(),vec![m(1,0)].into(),&mut b).unwrap();
        let bytes=c.bytes();b.fail=true;
        assert!(c.compose(k.clone(),vec![m(1,0),m(2,0)].into(),&mut b).is_err());
        assert_eq!(c.bytes(),bytes);
        b.fail=false;
        let (s,p)=c.compose(k,vec![m(1,0)].into(),&mut b).unwrap();
        assert_eq!(p,Update::Reuse);assert_eq!(s.members(),&[m(1,0)]);
        // An incompatible resolution has its own existing tile-cache key.
        let (_,p)=c.compose(key(0,b"scale2"),vec![m(1,0)].into(),&mut b).unwrap();
        assert_eq!(p,Update::Replay(0..1));
    }
    #[test]fn unsupported_capability_replays_and_budget_is_shared(){
        let mut c=Cache::with_limits(4096,256,1);
        let mut b=Mock{replay_only:true,..Default::default()};
        let k=key(0,b"layer");
        c.compose(k.clone(),vec![m(1,0)].into(),&mut b).unwrap();
        let (_,p)=c.compose(k.clone(),vec![m(1,0),m(2,0)].into(),&mut b).unwrap();
        assert_eq!(p,Update::Replay(0..2));
        c.compose(key(1,b"layer"),vec![m(3,0)].into(),&mut b).unwrap();
        assert!(!c.contains(&k));
        assert!(c.bytes()<=4096);
    }
}
