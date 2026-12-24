//! Optional preparation budget, independent of tool, resource and backend.
//! Required rendering must not be discarded when this soft budget expires.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Budget{pub time_ns:u64,pub units:usize}
impl Budget{
    pub const INTERACTIVE:Self=Self{time_ns:2_000_000,units:4};
    /// Elapsed time is supplied by the host's monotonic clock. One atomic
    /// backend task can overrun the deadline; never imply preemption.
    pub fn admits(self,elapsed_ns:u64,completed:usize,requested:usize)->bool{
        requested>0&&elapsed_ns<self.time_ns&&completed.checked_add(requested).is_some_and(|n|n<=self.units)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn optional_work_admission_is_bounded(){
        let b=Budget::INTERACTIVE;
        assert!(b.admits(0,0,1));
        assert!(b.admits(1_999_999,3,1));
        assert!(!b.admits(2_000_000,0,1));
        assert!(!b.admits(0,4,1));
        assert!(!b.admits(0,3,2));
        assert!(!b.admits(0,usize::MAX,1));
        assert!(!b.admits(0,0,0));
    }
}

/// Backend-neutral scheduling for derived render resources. A request
/// owns an immutable snapshot lease at the adapter, not a document lock.
/// The adapter executes jobs outside the presentation thread and calls
/// complete before publishing the produced resource.
///
/// A generation denotes the desired resource set, not a document revision:
/// a viewport change may retain the same keys and their in-flight jobs.
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub enum Priority { Prefetch, VisibleRefinement, Interaction }

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Job<K>{pub key:K,pub ticket:u64,pub priority:Priority}

#[derive(Clone,Debug)]
struct Pending{ticket:u64,priority:Priority,dispatched:bool}

pub struct RefinementQueue<K:Ord+Clone>{
    next_ticket:u64,
    desired:BTreeMap<K,Pending>,
    // Retired jobs can still be running; keep them charged against the
    // concurrency limit until their completion/cancellation is reported.
    running:BTreeSet<u64>,
    max_pending:usize,
    max_running:usize,
}

impl<K:Ord+Clone> RefinementQueue<K>{
    pub fn new(max_pending:usize,max_running:usize)->Self{
        Self{next_ticket:0,desired:BTreeMap::new(),running:BTreeSet::new(),max_pending,max_running}
    }
    /// Reconcile the entire desired resource set. Keys must include every
    /// output-affecting input (geometry revision, scale, phase, backend).
    /// Caller omits already-cached resources. Retain the identity of
    /// unchanged requests; retire obsolete work even if still executing.
    /// Highest priority is admitted first, ties by stable key order.
    pub fn reconcile(&mut self,requests:impl IntoIterator<Item=(K,Priority)>){
        let mut wanted=BTreeMap::new();
        for (key,priority) in requests{
            wanted.entry(key).and_modify(|p:&mut Priority|*p=(*p).max(priority)).or_insert(priority);
        }
        let mut ranked:Vec<_>=wanted.into_iter().collect();
        ranked.sort_by(|(ka,pa),(kb,pb)|pb.cmp(pa).then_with(||ka.cmp(kb)));
        ranked.truncate(self.max_pending);
        let admitted:BTreeSet<_>=ranked.iter().map(|(key,_)|key.clone()).collect();
        self.desired.retain(|key,_|admitted.contains(key));
        for (key,priority) in ranked{
            if let Some(pending)=self.desired.get_mut(&key){pending.priority=priority;continue;}
            // Ticket exhaustion is practically unreachable, but cannot
            // alias a previously issued job or stale completion.
            let Some(ticket)=self.next_ticket.checked_add(1)else{continue;};
            self.next_ticket=ticket;
            self.desired.insert(key,Pending{ticket,priority,dispatched:false});
        }
    }
    /// Dispatch one highest-priority job if a worker slot is available.
    pub fn dispatch(&mut self)->Option<Job<K>>{
        if self.running.len()>=self.max_running{return None;}
        let (key,pending)=self.desired.iter_mut().filter(|(_,p)|!p.dispatched)
            .max_by(|(ka,a),(kb,b)|a.priority.cmp(&b.priority).then_with(||kb.cmp(ka)))?;
        pending.dispatched=true;
        self.running.insert(pending.ticket);
        Some(Job{key:key.clone(),ticket:pending.ticket,priority:pending.priority})
    }
    /// Can be checked at cooperative cancellation boundaries. A retired
    /// worker may finish anyway; complete will reject its publication.
    pub fn is_current(&self,job:&Job<K>)->bool{
        self.desired.get(&job.key).is_some_and(|p|p.ticket==job.ticket&&p.dispatched)
            &&self.running.contains(&job.ticket)
    }
    /// Only current successful work may be published. A failed current
    /// job is retired and may be requested again at next reconciliation.
    pub fn complete(&mut self,job:Job<K>,success:bool)->bool{
        let current=self.is_current(&job);
        if !self.running.remove(&job.ticket){return false;}
        if current{self.desired.remove(&job.key);}
        current&&success
    }
    pub fn running(&self)->usize{self.running.len()}
    pub fn pending(&self)->usize{self.desired.len()}
}

#[cfg(test)]
mod refinement_tests{
    use super::*;
    #[test]fn priority_deduplication_and_bounds(){
        let mut q=RefinementQueue::new(3,2);
        q.reconcile([(1,Priority::Prefetch),(2,Priority::VisibleRefinement),(3,Priority::Interaction),
            (4,Priority::Prefetch),(2,Priority::Interaction)]);
        assert_eq!(q.pending(),3);
        let a=q.dispatch().unwrap();let b=q.dispatch().unwrap();
        assert_eq!((a.key,b.key),(2,3));
        assert!(q.dispatch().is_none());
        assert!(q.complete(a,true));
        assert_eq!(q.dispatch().unwrap().key,1);
    }
    #[test]fn viewport_changes_retain_matching_work_and_reject_stale_publication(){
        let mut q=RefinementQueue::new(4,2);
        q.reconcile([("old",Priority::Interaction),("shared",Priority::VisibleRefinement)]);
        let old=q.dispatch().unwrap();let shared=q.dispatch().unwrap();
        q.reconcile([("shared",Priority::Interaction),("new",Priority::Interaction)]);
        assert!(!q.is_current(&old));assert!(q.is_current(&shared));
        assert!(q.dispatch().is_none()); // retired worker still occupies a slot
        assert!(!q.complete(old,true));
        let next=q.dispatch().unwrap();assert_eq!(next.key,"new");
        assert!(q.complete(shared,true));assert!(q.complete(next,true));
        assert_eq!(q.running(),0);assert_eq!(q.pending(),0);
    }
    #[test]fn retired_key_reintroduced_never_accepts_previous_ticket(){
        let mut q=RefinementQueue::new(1,2);
        q.reconcile([(42,Priority::Interaction)]);let old=q.dispatch().unwrap();
        q.reconcile([]);q.reconcile([(42,Priority::Interaction)]);
        let fresh=q.dispatch().unwrap();assert_ne!(old.ticket,fresh.ticket);
        assert!(!q.complete(old,true));assert!(q.is_current(&fresh));
        assert!(!q.complete(fresh,false));
        q.reconcile([(42,Priority::Interaction)]);let retry=q.dispatch().unwrap();
        assert!(q.complete(retry,true));
    }
}
