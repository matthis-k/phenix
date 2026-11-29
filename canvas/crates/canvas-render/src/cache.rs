//! Resource-agnostic cache. No knowledge of tiles, images, tools or GPU APIs.
use std::collections::{BTreeMap,BTreeSet};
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
    entries:BTreeMap<K,Entry<V>>,
    recency:BTreeSet<(u64,K)>,
    budget:usize,used:usize,clock:u64,
}
impl<K:Ord+Clone,V> Cache<K,V>{
    pub fn new(budget:usize)->Self{
        Self{entries:BTreeMap::new(),recency:BTreeSet::new(),budget,used:0,clock:0}
    }
    pub fn bytes(&self)->usize{self.used}
    pub fn keys(&self)->impl Iterator<Item=&K>{self.entries.keys()}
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
        let entry=self.entries.remove(key)?;
        self.used-=entry.bytes;
        self.recency.remove(&(entry.access,key.clone()));
        Some(entry.value)
    }
    pub fn invalidate(&mut self,mut matches:impl FnMut(&K)->bool)->usize{
        let keys:Vec<_>=self.entries.keys().filter(|k|matches(k)).cloned().collect();
        let count=keys.len();
        for key in keys{self.remove(&key);}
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
        if !self.entries.contains_key(key){return None;}
        let access=self.tick();
        let old=self.entries.get(key)?.access;
        self.recency.remove(&(old,key.clone()));
        let entry=self.entries.get_mut(key)?;
        entry.access=access;
        self.recency.insert((access,key.clone()));
        Some(&entry.value)
    }
    pub fn put(&mut self,key:K,value:V,bytes:usize){
        if bytes==0||bytes>self.budget{return;}
        self.remove(&key);
        while self.used>self.budget-bytes{
            let Some((_,victim))=self.recency.first().cloned()else{break;};
            self.remove(&victim);
        }
        let access=self.tick();
        self.recency.insert((access,key.clone()));
        self.entries.insert(key,Entry{value,bytes,access});
        self.used+=bytes;
    }
}

#[cfg(test)]
mod tests{
    use super::*;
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
