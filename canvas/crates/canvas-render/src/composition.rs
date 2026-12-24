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

/// A bounded, mergeable summary of complete per-pixel stroke deposits.
/// Only combine deposits within a compatible material/paper/color domain.
/// Preserve ordinary ordered composition across incompatible materials.
/// Do NOT push individual contact segments: their dose is additive within
/// a stroke and their subdivision is not a physical new pass.
#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub struct PigmentDeposit{peak:f64,total:f64}
impl PigmentDeposit{
    pub fn push(&mut self,coverage:f64)->Result<(),&'static str>{
        if !coverage.is_finite()||!(0.0..=1.0).contains(&coverage){return Err("invalid stroke coverage");}
        self.peak=self.peak.max(coverage);
        self.total=(self.total+coverage).min(64.);
        Ok(())
    }
    /// Constant-size summaries allow tile prefixes and spatial reductions.
    /// The sum is bounded far beyond the useful response range.
    pub fn merge(self,other:Self)->Self{
        Self{peak:self.peak.max(other.peak),total:(self.total+other.total).min(64.)}
    }
    pub fn peak(self)->f64{self.peak}
    pub fn excess(self)->f64{(self.total-self.peak).max(0.)}
    /// Peak dominance plus diminishing buildup. At most half the square
    /// of the remaining headroom is available to repeated passes.
    /// The policy is a response curve, not embedded in contact evaluation.
    pub fn coverage(self,response:PigmentResponse)->f64{
        let headroom=1.-self.peak;
        self.peak+response.buildup*headroom*headroom*
            -(-response.rate*self.excess()).exp_m1()
    }
}
/// Prototype material response; expose these coefficients through the
/// material contract before enabling this in the application. Constraining
/// buildup to half the squared headroom preserves monotonic peak response.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct PigmentResponse{buildup:f64,rate:f64}
impl PigmentResponse{
    pub const DEFAULT:Self=Self{buildup:0.5,rate:1.5};
    pub fn new(buildup:f64,rate:f64)->Option<Self>{
        (buildup.is_finite()&&(0.0..=0.5).contains(&buildup)&&rate.is_finite()&&(0.01..=16.).contains(&rate))
            .then_some(Self{buildup,rate})
    }
}
/// Merge one completed stroke's transparent premultiplied pixel buffer
/// into a compatible pigment target. Validate before mutating so a bad
/// backend result cannot partially corrupt a retained prefix.
pub fn merge_pigment_stroke(target:&mut [PigmentDeposit],stroke:&[[f32;4]])->Result<(),&'static str>{
    if target.len()!=stroke.len(){return Err("invalid pigment tile length");}
    if stroke.iter().any(|p|!p[3].is_finite()||!(0.0..=1.0).contains(&p[3])){return Err("invalid stroke coverage");}
    for (state,pixel) in target.iter_mut().zip(stroke){state.push(f64::from(pixel[3]))?;}
    Ok(())
}

#[cfg(test)]
mod pigment_tests{
    use super::*;
    fn deposit(values:&[f64])->PigmentDeposit{
        let mut d=PigmentDeposit::default();for &v in values{d.push(v).unwrap();}d
    }
    fn coverage(values:&[f64])->f64{deposit(values).coverage(PigmentResponse::DEFAULT)}
    #[test]fn first_pass_is_exact_and_strong_pass_dominates(){
        for n in 0..=100{
            let p=n as f64/100.;
            assert_eq!(coverage(&[p]),p);
        }
        let heavy=coverage(&[0.85]);
        assert!(coverage(&[0.85,0.2])-heavy<0.004);
        assert!(coverage(&[0.85,0.85])-heavy<0.012);
        assert!(coverage(&[0.25,0.25])-0.25>0.08);
        assert_eq!(coverage(&[1.,0.2,0.8]),1.);
    }
    #[test]fn repetitions_are_monotonic_and_diminishing(){
        for p in [0.05,0.25,0.5,0.85,0.99]{
            let mut d=deposit(&[p]);let mut last=p;let mut delta=1.;
            for _ in 0..100{
                d.push(p).unwrap();
                let next=d.coverage(PigmentResponse::DEFAULT);
                assert!(next>=last-1e-12&&next<=1.);
                assert!(next-last<=delta+1e-12);
                delta=next-last;last=next;
            }
        }
        for n in 0..=100{
            let mut d=deposit(&[0.2,0.4]);let last=d.coverage(PigmentResponse::DEFAULT);
            d.push(n as f64/100.).unwrap();
            assert!(d.coverage(PigmentResponse::DEFAULT)>=last);
        }
    }
    #[test]fn prefix_and_partition_reuse_matches_full_reduction(){
        let values=[0.1,0.3,0.8,0.6,0.3,0.2];
        let reference=coverage(&values);
        for i in 0..=values.len(){
            let merged=deposit(&values[..i]).merge(deposit(&values[i..]));
            assert!((merged.coverage(PigmentResponse::DEFAULT)-reference).abs()<1e-12);
        }
        assert!((coverage(&[0.8,0.6,0.3,0.1,0.2,0.3])-reference).abs()<1e-12);
    }
    #[test]fn invalid_tile_does_not_mutate_retained_state(){
        let mut target=[deposit(&[0.4]);2];
        let old=target;
        assert!(merge_pigment_stroke(&mut target,&[[0.,0.,0.,0.2],[0.,0.,0.,f32::NAN]]).is_err());
        assert_eq!(target,old);
        assert!(merge_pigment_stroke(&mut target,&[[0.,0.,0.,0.2]]).is_err());
        assert_eq!(target,old);
        merge_pigment_stroke(&mut target,&[[0.,0.,0.,0.2],[0.,0.,0.,0.9]]).unwrap();
        assert_eq!(target[0].peak(),0.4);
        assert!((target[1].peak()-0.9).abs()<1e-7);
    }
}
