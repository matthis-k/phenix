//! Resource-agnostic cache. No knowledge of tiles, images, tools or GPU APIs.
use std::collections::{BTreeMap,BTreeSet};
use std::sync::Arc;
/// A backend supplies a resource and its actual memory cost. Clone should
/// be a cheap shared handle for expensive resources; destruction is owned
/// by that handle, including GPU-fence-aware release where necessary.
pub trait ResourceBackend<K>{
    type Resource:Clone;
    type Error;
    fn create(&mut self,key:&K)->Result<Self::Resource,Self::Error>;
    fn memory_cost(&self,resource:&Self::Resource)->usize;
}
#[derive(Clone)]
struct Entry<V>{value:V,bytes:usize,access:u64}
/// Resource-agnostic byte-bounded LRU. Eviction drops the native resource
/// owner supplied by the backend, on the thread performing the operation.
#[derive(Clone)]
pub struct Cache<K,V>{
    entries:BTreeMap<Arc<K>,Entry<V>>,
    recency:BTreeSet<(u64,Arc<K>)>,
    budget:usize,max_entries:usize,used:usize,clock:u64,
}
impl<K:Ord+Clone,V> Cache<K,V>{
    pub fn new(budget:usize)->Self{
        Self::with_limits(budget,usize::MAX)
    }
    /// Independent payload byte and metadata count limits. No artificial
    /// minimum size is needed to enforce an entry-count policy.
    pub fn with_limits(budget:usize,max_entries:usize)->Self{
        Self{entries:BTreeMap::new(),recency:BTreeSet::new(),budget,max_entries,used:0,clock:0}
    }
    pub fn bytes(&self)->usize{self.used}
    pub fn len(&self)->usize{self.entries.len()}
    pub fn is_empty(&self)->bool{self.entries.is_empty()}
    pub fn keys(&self)->impl Iterator<Item=&K>{self.entries.keys().map(Arc::as_ref)}
    pub fn contains(&self,key:&K)->bool{self.entries.contains_key(key)}
    pub fn clear(&mut self){self.entries.clear();self.recency.clear();self.used=0;self.clock=0;}
    fn tick(&mut self)->u64{
        if self.clock==u64::MAX{
            let old=std::mem::take(&mut self.recency);
            self.clock=0;
            for (_,key) in old{
                self.clock+=1;
                self.entries.get_mut(&key).unwrap().access=self.clock;
                self.recency.insert((self.clock,key));
            }
        }
        self.clock+=1;self.clock
    }
    pub fn remove(&mut self,key:&K)->Option<V>{
        let (owned,entry)=self.entries.remove_entry(key)?;
        self.used-=entry.bytes;
        self.recency.remove(&(entry.access,owned));
        Some(entry.value)
    }
    pub fn invalidate(&mut self,mut matches:impl FnMut(&K)->bool)->usize{
        let keys:Vec<_>=self.entries.keys().filter(|k|matches(k.as_ref())).cloned().collect();
        let count=keys.len();
        for key in keys{self.remove(key.as_ref());}
        count
    }
    /// Lookup and creation share one path. A resource that exceeds the
    /// budget is returned to the caller but never retained by the cache.
    pub fn get_or_try_create<E>(&mut self,key:K,create:impl FnOnce()->Result<(V,usize),E>)->Result<(V,bool),E>
    where V:Clone{
        if let Some(value)=self.get(&key){return Ok((value.clone(),true));}
        let (value,bytes)=create()?;
        self.put(key,value.clone(),bytes);
        Ok((value,false))
    }
    pub fn acquire<B:ResourceBackend<K,Resource=V>>(&mut self,key:K,backend:&mut B)->Result<(V,bool),B::Error>
    where V:Clone{
        let request=key.clone();
        self.get_or_try_create(key,||{
            let value=backend.create(&request)?;
            let bytes=backend.memory_cost(&value);
            Ok((value,bytes))
        })
    }
    pub fn get(&mut self,key:&K)->Option<&V>{
        // Clone the shared key handle, not its potentially long content
        // signature. Read recency after tick in case the clock wrapped.
        let owned=self.entries.get_key_value(key)?.0.clone();
        let access=self.tick();
        let entry=self.entries.get_mut(key)?;
        self.recency.remove(&(entry.access,owned.clone()));
        entry.access=access;
        self.recency.insert((access,owned));
        Some(&entry.value)
    }
    pub fn put(&mut self,key:K,value:V,bytes:usize){
        // Replacement invalidates the old value even if the new resource
        // cannot be retained. A zero-cost payload still consumes one byte
        // of budget so an unrestricted cache cannot grow without bound.
        self.remove(&key);
        let bytes=bytes.max(1);
        if bytes>self.budget||self.max_entries==0{return;}
        while self.used>self.budget-bytes||self.entries.len()>=self.max_entries{
            let Some((_,victim))=self.recency.first().cloned()else{break;};
            self.remove(victim.as_ref());
        }
        let access=self.tick();
        let key=Arc::new(key);
        self.recency.insert((access,key.clone()));
        self.entries.insert(key,Entry{value,bytes,access});
        self.used+=bytes;
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn byte_and_entry_limits_are_independent(){
        let mut c=Cache::with_limits(100,2);
        c.put(1,"a",1);c.put(2,"b",1);
        assert_eq!(c.bytes(),2);
        assert_eq!(c.get(&1),Some(&"a"));
        c.put(3,"c",1);
        assert_eq!(c.len(),2);
        assert!(!c.contains(&2));
        c.put(1,"large",100);
        assert_eq!(c.bytes(),100);assert_eq!(c.len(),1);
        c.put(1,"oversized",101);
        assert!(c.is_empty());assert_eq!(c.bytes(),0);
        c.put(4,"empty",0);
        assert_eq!(c.bytes(),1);
        let mut disabled=Cache::with_limits(100,0);
        disabled.put(1,"a",1);assert!(disabled.is_empty());
    }
    #[test]fn leases_survive_replacement_and_eviction(){
        let mut c=Cache::with_limits(10,1);
        let a=Arc::new(1);
        c.put(1,a.clone(),1);
        let lease=c.get(&1).unwrap().clone();
        c.put(2,Arc::new(2),1);
        assert_eq!(*lease,1);
        assert!(!c.contains(&1));
        assert_eq!(Arc::strong_count(&a),2);
        drop(lease);assert_eq!(Arc::strong_count(&a),1);
    }
    #[test]fn snapshots_share_resources_but_not_invalidation(){
        let mut original=Cache::new(8);
        let a=std::sync::Arc::new(5);
        original.put(1,a.clone(),4);
        original.put(2,std::sync::Arc::new(6),4);
        let mut next=original.clone();
        assert_eq!(next.keys().copied().collect::<Vec<_>>(),vec![1,2]);
        assert!(std::sync::Arc::ptr_eq(next.get(&1).unwrap(),&a));
        next.invalidate(|k|*k==2);
        next.put(3,std::sync::Arc::new(7),4);
        assert!(original.contains(&2)&&!original.contains(&3));
        assert!(next.contains(&3)&&!next.contains(&2));
        assert_eq!(original.bytes(),8);assert_eq!(next.bytes(),8);
    }
    #[test]fn interchangeable_backends_share_cache_policy(){
        struct Backend{calls:usize,bytes:usize}
        impl ResourceBackend<u32> for Backend{
            type Resource=std::sync::Arc<u32>;type Error=();
            fn create(&mut self,key:&u32)->Result<Self::Resource,()>{self.calls+=1;Ok(std::sync::Arc::new(*key))}
            fn memory_cost(&self,_:&Self::Resource)->usize{self.bytes}
        }
        for bytes in [4,8]{
            let mut backend=Backend{calls:0,bytes};
            let mut cache=Cache::new(8);
            let (a,hit)=cache.acquire(1,&mut backend).unwrap();assert!(!hit);
            let (b,hit)=cache.acquire(1,&mut backend).unwrap();assert!(hit&&std::sync::Arc::ptr_eq(&a,&b));
            assert_eq!(backend.calls,1);
            assert_eq!(cache.invalidate(|k|*k==1),1);
            assert_eq!(*cache.acquire(1,&mut backend).unwrap().0,1);
        }
        let mut cache=Cache::new(1);
        let mut backend=Backend{calls:0,bytes:4};
        assert_eq!(*cache.acquire(9,&mut backend).unwrap().0,9);
        assert_eq!(cache.bytes(),0);
        assert_eq!(cache.get_or_try_create(8,||Err::<(std::sync::Arc<u32>,usize),_>("failed")),Err("failed"));
        assert!(!cache.contains(&8));
    }
}
