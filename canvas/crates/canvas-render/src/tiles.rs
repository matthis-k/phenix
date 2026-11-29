//! Document-anchored raster tiles on a physical-pixel lattice at one
//! raster scale. Shared cache policy owns budget, recency and invalidation;
//! native adapters supply image/texture resources and their actual byte cost.
use crate::damage::Rect;
pub const SIDE:i32=256;
pub const GUTTER:i32=4;
pub const MAX_TILES:usize=256;
pub const RETAINED_SIDE:i32=128;
pub const RETAINED_GUARD:i32=2;
pub const RETAINED_MAX_TILES:usize=16384;
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct RasterTile{
    pub key_x:i64,pub key_y:i64,
    pub screen_x:f64,pub screen_y:f64,
}
/// Include every complete lattice tile intersecting the visible extent.
/// Fractional viewport translations affect presentation, not tile identity.
pub fn visible(extent:Rect,offset_x:f64,offset_y:f64)->Option<Vec<RasterTile>>{
    if !extent.valid()||!offset_x.is_finite()||!offset_y.is_finite(){return None;}
    if extent.left==extent.right||extent.top==extent.bottom{return Some(vec![]);}
    let side=f64::from(SIDE);
    let x0=((extent.left-offset_x)/side).floor();
    let y0=((extent.top-offset_y)/side).floor();
    let x1=((extent.right-offset_x)/side).ceil();
    let y1=((extent.bottom-offset_y)/side).ceil();
    // Bound both arithmetic and native texture work for pathological views.
    if [x0,y0,x1,y1].iter().any(|v|!v.is_finite()||v.abs()>1e9){return None;}
    let (x0,y0,x1,y1)=(x0 as i64,y0 as i64,x1 as i64,y1 as i64);
    let count=(x1-x0).checked_mul(y1-y0)?;
    if count<0||count>MAX_TILES as i64{return None;}
    let mut out=Vec::with_capacity(count as usize);
    for y in y0..y1{for x in x0..x1{
        out.push(RasterTile{key_x:x,key_y:y,screen_x:x as f64*side+offset_x,screen_y:y as f64*side+offset_y});
    }}
    Some(out)
}
/// CPU viewport reuse must only capture complete, unclipped tiles.
pub fn complete(offset_x:i64,offset_y:i64,width:i32,height:i32)->Option<Vec<RasterTile>>{
    if offset_x.unsigned_abs()>1_000_000_000||offset_y.unsigned_abs()>1_000_000_000||width<0||height<0{return None;}
    let side=i64::from(RETAINED_SIDE);
    let guard=i64::from(RETAINED_GUARD);
    let ceil=|v:i64| -(-v).div_euclid(side);
    let x0=ceil(guard-offset_x);let y0=ceil(guard-offset_y);
    let x1=(i64::from(width)-guard-offset_x).div_euclid(side);
    let y1=(i64::from(height)-guard-offset_y).div_euclid(side);
    let count=(x1-x0).max(0).checked_mul((y1-y0).max(0))?;
    if count>RETAINED_MAX_TILES as i64{return None;}
    if count==0{return Some(vec![]);}
    let mut out=Vec::with_capacity(count as usize);
    for y in y0..y1{for x in x0..x1{
        out.push(RasterTile{key_x:x,key_y:y,screen_x:(x*side+offset_x) as f64,screen_y:(y*side+offset_y) as f64});
    }}
    Some(out)
}
pub fn contained(x:i64,y:i64,offset_x:i64,offset_y:i64,width:i32,height:i32)->bool{
    let side=i64::from(RETAINED_SIDE);let guard=i64::from(RETAINED_GUARD);
    let Some(x)=x.checked_mul(side).and_then(|n|n.checked_add(offset_x))else{return false;};
    let Some(y)=y.checked_mul(side).and_then(|n|n.checked_add(offset_y))else{return false;};
    x>=guard&&y>=guard&&x<=i64::from(width)-guard-side&&y<=i64::from(height)-guard-side
}
use std::collections::{BTreeMap,BTreeSet};
/// A scope identifies composition, raster scale and content generation.
/// Coordinates are shared across CPU and GPU caches; never depend on pan.
#[derive(Clone,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub struct CacheKey{pub scope:Vec<u8>,pub x:i64,pub y:i64}
struct Entry<V>{value:V,bytes:usize,access:u64}
/// Resource-agnostic byte-bounded LRU. Eviction drops the native resource
/// owner supplied by the backend, on the thread performing the operation.
pub struct Cache<V>{
    entries:BTreeMap<CacheKey,Entry<V>>,
    recency:BTreeSet<(u64,CacheKey)>,
    budget:usize,used:usize,clock:u64,side:i32,
}
impl<V> Cache<V>{
    pub fn new(budget:usize,side:i32)->Self{
        Self{entries:BTreeMap::new(),recency:BTreeSet::new(),budget,used:0,clock:0,side:side.max(1)}
    }
    pub fn bytes(&self)->usize{self.used}
    pub fn contains(&self,key:&CacheKey)->bool{self.entries.contains_key(key)}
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
    fn remove(&mut self,key:&CacheKey){
        if let Some(entry)=self.entries.remove(key){
            self.used-=entry.bytes;
            self.recency.remove(&(entry.access,key.clone()));
        }
    }
    pub fn get(&mut self,key:&CacheKey)->Option<&V>{
        if !self.entries.contains_key(key){return None;}
        let access=self.tick();
        let old=self.entries.get(key)?.access;
        self.recency.remove(&(old,key.clone()));
        let entry=self.entries.get_mut(key)?;
        entry.access=access;
        self.recency.insert((access,key.clone()));
        Some(&entry.value)
    }
    pub fn put(&mut self,key:CacheKey,value:V,bytes:usize){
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
    /// Damage is half-open on the named scope's lattice. Unknown damage
    /// conservatively invalidates that entire scope, not other scales.
    pub fn invalidate(&mut self,scope:&[u8],damage:&[Rect])->usize{
        let unknown=damage.iter().any(|r|!r.valid());
        let side=f64::from(self.side);
        let victims:Vec<_>=self.entries.keys().filter(|k|{
            if k.scope!=scope{return false;}
            let x=k.x as f64*side;let y=k.y as f64*side;
            unknown||damage.iter().any(|r|r.left<x+side&&r.right>x&&r.top<y+side&&r.bottom>y)
        }).cloned().collect();
        let count=victims.len();
        for k in victims{self.remove(&k);}
        count
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn pan_keeps_world_tile_identity_including_fractional_offsets(){
        let r=Rect{left:0.,top:0.,right:512.,bottom:256.};
        let a=visible(r,0.,0.).unwrap();
        assert_eq!(a.len(),2);
        let b=visible(r,-32.5,0.25).unwrap();
        let same=b.iter().find(|t|t.key_x==1&&t.key_y==0).unwrap();
        assert_eq!(same.screen_x,223.5);
        assert_eq!(same.screen_y,0.25);
        let c=visible(r,256.,0.).unwrap();
        assert_eq!(c[0].key_x,-1);
        assert_eq!(c[1].key_x,0);
        assert_eq!(c[1].screen_x,256.);
    }
    #[test]fn complete_lattice_matches_containment(){
        for tx in (-300..=300).step_by(17){for ty in (-300..=300).step_by(23){
            let tiles=complete(tx,ty,640,480).unwrap();
            let keys:BTreeSet<_>=tiles.iter().map(|t|(t.key_x,t.key_y)).collect();
            assert_eq!(keys.len(),tiles.len());
            for y in -8..=8{for x in -8..=8{
                assert_eq!(keys.contains(&(x,y)),contained(x,y,tx,ty,640,480));
            }}
            for t in tiles{
                assert_eq!(t.screen_x,(t.key_x*128+tx) as f64);
                assert_eq!(t.screen_y,(t.key_y*128+ty) as f64);
            }
        }}
        assert!(complete(0,0,100,100).unwrap().is_empty());
    }
    fn k(x:i64)->CacheKey{CacheKey{scope:vec![],x,y:0}}
    #[test]fn shared_lru_budget_and_damage(){
        let mut c=Cache::new(12,128);
        for x in 0..3{c.put(k(x),10+x,4);}
        assert_eq!(c.get(&k(0)),Some(&10));
        c.put(k(3),13,4);
        assert!(!c.contains(&k(1)));
        c.put(k(0),20,8);
        assert_eq!(c.bytes(),12);assert_eq!(c.get(&k(0)),Some(&20));
        c.put(k(4),40,13);assert!(!c.contains(&k(4)));
        c.clear();assert_eq!(c.bytes(),0);
        let mut c=Cache::new(100,128);
        for x in -2..=2{c.put(k(x),x,4);}
        let other=CacheKey{scope:b"zoom".to_vec(),x:0,y:0};
        c.put(other.clone(),99,4);
        let r=|left,top,right,bottom|Rect{left,top,right,bottom};
        assert_eq!(c.invalidate(&[],&[r(-128.,10.,0.,30.),r(128.,10.,256.,30.)]),2);
        assert_eq!(c.invalidate(&[],&[r(0.,128.,128.,150.)]),0);
        assert_eq!(c.invalidate(&[],&[r(127.5,0.,128.5,20.)]),1);
        assert_eq!(c.invalidate(&[],&[r(0.,0.,-1.,1.)]),2);
        assert!(c.contains(&other));assert_eq!(c.bytes(),4);
    }
    #[test]fn invalid_or_excessive_work_falls_back(){
        let r=Rect{left:0.,top:0.,right:100000.,bottom:100000.};
        assert!(visible(r,0.,0.).is_none());
        assert!(visible(Rect::default(),f64::NAN,0.).is_none());
        assert!(visible(Rect::default(),0.,0.).unwrap().is_empty());
    }
}
