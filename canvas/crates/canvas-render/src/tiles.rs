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
/// Ordered paint membership of each visible tile. Bin by object extent,
/// rather than testing every object against every visible tile.
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct RasterWork{pub tile:RasterTile,pub member_start:usize,pub member_count:usize}
#[derive(Default)]
pub struct RasterPlan{pub work:Vec<RasterWork>,pub members:Vec<usize>}
pub fn raster_plan(extent:Rect,offset_x:f64,offset_y:f64,objects:&[Rect])->Option<RasterPlan>{
    let tiles=visible(extent,offset_x,offset_y)?;
    let mut out=RasterPlan::default();
    if tiles.is_empty(){return Some(out);}
    if objects.iter().any(|r|!r.valid()){return None;}
    let x0=tiles[0].key_x;let y0=tiles[0].key_y;
    let last=tiles.last()?;
    let cols=(last.key_x-x0+1) as usize;
    let mut bins=vec![Vec::new();tiles.len()];
    let side=f64::from(SIDE);let gutter=f64::from(GUTTER);
    let axis=|lo:f64,hi:f64,offset:f64,first:i64,last:i64|{
        let a=((lo-offset-gutter)/side).floor().max(first as f64);
        let b=((hi-offset+gutter)/side).ceil().min((last+1) as f64);
        (a as i64)..(b as i64)
    };
    let mut assignments=0usize;
    for (i,r) in objects.iter().enumerate(){
        if r.left==r.right||r.top==r.bottom{continue;}
        let xs=axis(r.left,r.right,offset_x,x0,last.key_x);
        let ys=axis(r.top,r.bottom,offset_y,y0,last.key_y);
        for y in ys{for x in xs.clone(){
            assignments+=1;
            if assignments>2_000_000{return None;}
            bins[(y-y0) as usize*cols+(x-x0) as usize].push(i);
        }}
    }
    for (tile,members) in tiles.into_iter().zip(bins){
        if members.is_empty(){continue;}
        out.work.push(RasterWork{tile,member_start:out.members.len(),member_count:members.len()});
        out.members.extend(members);
    }
    Some(out)
}
/// Predict a one-tile leading band in the direction of the most recent
/// content translation. Exclude every tile already intersecting the
/// viewport, and prioritize the center of the leading edge. The caller
/// still owns admission, resource creation and cache policy.
pub fn prefetch_plan(viewport:Rect,x:f64,y:f64,dx:f64,dy:f64,objects:&[Rect])->Option<RasterPlan>{
    if !dx.is_finite()||!dy.is_finite(){return None;}
    if dx.abs().max(dy.abs())<0.5{return Some(RasterPlan::default());}
    let (sx,sy)=if dx.abs()>=dy.abs(){(-dx.signum()*f64::from(SIDE),0.)}else{(0.,-dy.signum()*f64::from(SIDE))};
    let shifted=Rect{left:viewport.left+sx,top:viewport.top+sy,right:viewport.right+sx,bottom:viewport.bottom+sy};
    let visible=visible(viewport,x,y)?;
    let keys:std::collections::BTreeSet<_>=visible.iter().map(|t|(t.key_x,t.key_y)).collect();
    let mut plan=raster_plan(shifted,x,y,objects)?;
    plan.work.retain(|w|!keys.contains(&(w.tile.key_x,w.tile.key_y)));
    let cx=(viewport.left+viewport.right+sx*2.)*0.5;
    let cy=(viewport.top+viewport.bottom+sy*2.)*0.5;
    let distance=|w:&RasterWork|{
        let px=w.tile.screen_x+f64::from(SIDE)*0.5-cx;
        let py=w.tile.screen_y+f64::from(SIDE)*0.5-cy;
        px*px+py*py
    };
    plan.work.sort_by(|a,b|distance(a).total_cmp(&distance(b)));
    Some(plan)
}
/// Group adjacent cold tiles into bounded horizontal strips. The union of
/// member indices preserves authoritative paint order. Cached tiles break
/// a strip so a warm region never needs to be repainted.
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct RasterBatch{pub first:usize,pub count:usize,pub member_start:usize,pub member_count:usize}
#[derive(Default)]
pub struct RasterBatches{pub work:Vec<RasterBatch>,pub members:Vec<usize>}
pub fn cold_batches(plan:&RasterPlan,cold:&[u8])->Option<RasterBatches>{
    if cold.len()!=plan.work.len(){return None;}
    let mut out=RasterBatches::default();
    let mut i=0;
    while i<plan.work.len(){
        if cold[i]==0{i+=1;continue;}
        let first=i;i+=1;
        while i<plan.work.len()&&i-first<4&&cold[i]!=0{
            let a=plan.work[i-1].tile;let b=plan.work[i].tile;
            if a.key_y!=b.key_y||a.key_x+1!=b.key_x{break;}
            i+=1;
        }
        let mut members=std::collections::BTreeSet::new();
        for tile in &plan.work[first..i]{
            members.extend(plan.members[tile.member_start..tile.member_start+tile.member_count].iter().copied());
        }
        out.work.push(RasterBatch{first,count:i-first,member_start:out.members.len(),member_count:members.len()});
        out.members.extend(members);
    }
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
#[cfg(test)]
use std::collections::BTreeSet;
/// A scope identifies composition, raster scale and content generation.
/// Coordinates are shared across CPU and GPU caches; never depend on pan.
#[derive(Clone,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub struct CacheKey{pub scope:Vec<u8>,pub x:i64,pub y:i64}
/// Spatial policy composed with the generic resource cache.
#[derive(Clone)]
pub struct Cache<V>{storage:crate::cache::Cache<CacheKey,V>,side:i32}
impl<V> Cache<V>{
    pub fn new(budget:usize,side:i32)->Self{Self::with_limits(budget,side,usize::MAX)}
    pub fn with_limits(budget:usize,side:i32,max_entries:usize)->Self{
        Self{storage:crate::cache::Cache::with_limits(budget,max_entries),side:side.max(1)}
    }
    pub fn bytes(&self)->usize{self.storage.bytes()}
    pub fn keys(&self)->impl Iterator<Item=&CacheKey>{self.storage.keys()}
    pub fn contains(&self,key:&CacheKey)->bool{self.storage.contains(key)}
    pub fn clear(&mut self){self.storage.clear();}
    pub fn get(&mut self,key:&CacheKey)->Option<&V>{self.storage.get(key)}
    pub fn put(&mut self,key:CacheKey,value:V,bytes:usize){self.storage.put(key,value,bytes);}
    pub fn remove(&mut self,key:&CacheKey)->Option<V>{self.storage.remove(key)}
    pub fn acquire<B:crate::cache::ResourceBackend<CacheKey,Resource=V>>(&mut self,key:CacheKey,backend:&mut B)->Result<(V,bool),B::Error> where V:Clone{
        self.storage.acquire(key,backend)
    }
    /// Damage is half-open on the named scope's lattice.
    pub fn invalidate(&mut self,scope:&[u8],damage:&[Rect])->usize{
        let unknown=damage.iter().any(|r|!r.valid());
        let side=f64::from(self.side);
        self.storage.invalidate(|k|{
            if k.scope!=scope{return false;}
            let x=k.x as f64*side;let y=k.y as f64*side;
            unknown||damage.iter().any(|r|r.left<x+side&&r.right>x&&r.top<y+side&&r.bottom>y)
        })
    }
}
/// Incremental composition extends the existing tile resource cache.
impl<R:Clone> Cache<crate::composition::State<R>>{
    pub fn compose<B:crate::composition::Backend<Resource=R>>(
        &mut self,key:CacheKey,members:std::sync::Arc<[crate::composition::Member]>,backend:&mut B
    )->Result<(crate::composition::State<R>,crate::composition::Update),B::Error>{
        let (next,plan,bytes)=crate::composition::prepare(self.get(&key),members,backend)?;
        if plan!=crate::composition::Update::Reuse{self.put(key,next.clone(),bytes);}
        Ok((next,plan))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn prefetch_only_leading_offscreen_tiles(){
        let v=Rect{left:0.,top:0.,right:512.,bottom:768.};
        let o=Rect{left:-1024.,top:-1024.,right:2048.,bottom:2048.};
        for (dx,dy,kx,ky) in [(10.,0.,Some(-1),None),(-10.,0.,Some(2),None),(0.,10.,None,Some(-1)),(0.,-10.,None,Some(3))]{
            let p=prefetch_plan(v,0.,0.,dx,dy,&[o]).unwrap();
            assert_eq!(p.work.len(),if kx.is_some(){3}else{2});
            for w in &p.work{
                assert!(kx.is_none_or(|x|w.tile.key_x==x));
                assert!(ky.is_none_or(|y|w.tile.key_y==y));
                assert_eq!(w.member_count,1);
                assert_eq!(p.members[w.member_start],0);
            }
            if kx.is_some(){assert_eq!(p.work[0].tile.key_y,1);}
        }
        assert!(prefetch_plan(v,0.,0.,0.,0.,&[o]).unwrap().work.is_empty());
        assert!(prefetch_plan(v,0.,0.,f64::NAN,0.,&[o]).is_none());
        let p=prefetch_plan(v,-12.5,18.25,20.,0.,&[o]).unwrap();
        let current=visible(v,-12.5,18.25).unwrap();
        assert!(p.work.iter().all(|w|!current.iter().any(|t|t.key_x==w.tile.key_x&&t.key_y==w.tile.key_y)));
    }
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
    #[test]fn ordered_membership_matches_exhaustive_and_batches_respect_hits(){
        let extent=Rect{left:0.,top:0.,right:1280.,bottom:720.};
        let objects:Vec<_>=(0..300).map(|i|{
            let x=(i*83%1500) as f64-100.;let y=(i*47%900) as f64-100.;
            Rect{left:x,top:y,right:x+80.,bottom:y+90.}
        }).collect();
        for (ox,oy) in [(0.,0.),(-31.5,123.25),(256.,-256.)]{
            let p=raster_plan(extent,ox,oy,&objects).unwrap();
            let tiles=visible(extent,ox,oy).unwrap();
            let expected:Vec<_>=tiles.into_iter().filter_map(|t|{
                let members:Vec<_>=objects.iter().enumerate().filter(|(_,r)|
                    r.left<t.screen_x+260.&&r.right>t.screen_x-4.&&r.top<t.screen_y+260.&&r.bottom>t.screen_y-4.
                ).map(|(i,_)|i).collect();
                (!members.is_empty()).then_some((t,members))
            }).collect();
            assert_eq!(p.work.len(),expected.len());
            for (w,(t,ids)) in p.work.iter().zip(expected){
                assert_eq!(w.tile,t);
                assert_eq!(&p.members[w.member_start..w.member_start+w.member_count],ids);
            }
            let cold:Vec<_>=(0..p.work.len()).map(|i|u8::from(i%5!=2)).collect();
            let batches=cold_batches(&p,&cold).unwrap();
            let mut seen=vec![0;p.work.len()];
            for b in batches.work{
                assert!((1..=4).contains(&b.count));
                let tiles=&p.work[b.first..b.first+b.count];
                let expected:std::collections::BTreeSet<_>=tiles.iter().flat_map(|w|
                    p.members[w.member_start..w.member_start+w.member_count].iter().copied()).collect();
                assert_eq!(batches.members[b.member_start..b.member_start+b.member_count],expected.into_iter().collect::<Vec<_>>());
                for i in b.first..b.first+b.count{seen[i]+=1;assert_eq!(cold[i],1);}
                assert!(tiles.windows(2).all(|w|w[0].tile.key_y==w[1].tile.key_y&&w[0].tile.key_x+1==w[1].tile.key_x));
            }
            assert_eq!(seen,cold);
        }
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
