//! Narrow native presentation ABI. All computation lives in canvas-render.
use canvas_render::{coverage::{self,Tile,Triangle},damage::{self,Pixels,Rect},sampling};
unsafe fn slice<'a,T>(ptr:*const T,len:usize)->Option<&'a [T]>{
    if len==0{return Some(&[]);}
    if ptr.is_null()||!ptr.is_aligned()||len>(isize::MAX as usize)/std::mem::size_of::<T>(){return None;}
    Some(unsafe{std::slice::from_raw_parts(ptr,len)})
}
/// # Safety
/// rects points to count initialized records, or is null for zero count.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_damage(rects:*const Rect,count:usize,known:bool,width:f64,height:f64,padding:f64)->Pixels{
    let full=Pixels{full:true,..Pixels::default()};
    super::guard(full,||{
        let Some(rects)=(unsafe{slice(rects,count)})else{return Ok(full);};
        Ok(damage::frame_damage(rects,known,width,height,padding))
    })
}
/// # Safety
/// out must hold capacity writable tile records, disjoint from other data.
/// Returns zero for empty, invalid or oversized work (adapter fallback).
#[no_mangle]
pub unsafe extern "C" fn canvas_render_raster_tiles(extent:Rect,offset_x:f64,offset_y:f64,out:*mut canvas_render::tiles::RasterTile,capacity:usize)->usize{
    super::guard(0,||{
        let Some(tiles)=canvas_render::tiles::visible(extent,offset_x,offset_y)else{return Ok(0);};
        if tiles.is_empty()||tiles.len()>capacity||out.is_null()||!out.is_aligned(){return Ok(0);}
        unsafe{std::ptr::copy_nonoverlapping(tiles.as_ptr(),out,tiles.len());}
        Ok(tiles.len())
    })
}

use canvas_render::bounds::OrderedBounds;
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_new(bounds:*const Rect,count:usize)->*mut OrderedBounds{
    super::guard(std::ptr::null_mut(),||{
        let Some(bounds)=(unsafe{slice(bounds,count)})else{return Ok(std::ptr::null_mut());};
        Ok(Box::into_raw(Box::new(OrderedBounds::build(bounds))))
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_free(index:*mut OrderedBounds){
    if !index.is_null(){drop(unsafe{Box::from_raw(index)});}
}
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_set(index:*mut OrderedBounds,slot:usize,bounds:Rect){
    if let Some(index)=unsafe{index.as_mut()}{index.set(slot,bounds);}
}
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_remove(index:*mut OrderedBounds,slot:usize){
    if let Some(index)=unsafe{index.as_mut()}{index.remove(slot);}
}
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_should_rebuild(index:*const OrderedBounds)->bool{
    unsafe{index.as_ref()}.is_none_or(OrderedBounds::should_rebuild)
}
pub struct OrderedQuery(Vec<usize>);
#[repr(C)]
pub struct OrderedQueryView{indices:*const usize,count:usize}
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_query(index:*const OrderedBounds,bounds:Rect,required:*const usize,count:usize)->*mut OrderedQuery{
    super::guard(std::ptr::null_mut(),||{
        let Some(index)= (unsafe{index.as_ref()})else{return Ok(std::ptr::null_mut());};
        let Some(required)=(unsafe{slice(required,count)})else{return Ok(std::ptr::null_mut());};
        let mut slots=vec![];index.query(bounds,required,&mut slots);
        Ok(Box::into_raw(Box::new(OrderedQuery(slots))))
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_query_view(query:*const OrderedQuery)->OrderedQueryView{
    unsafe{query.as_ref()}.map_or(OrderedQueryView{indices:std::ptr::null(),count:0},
        |q|OrderedQueryView{indices:q.0.as_ptr(),count:q.0.len()})
}
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_query_free(query:*mut OrderedQuery){
    if !query.is_null(){drop(unsafe{Box::from_raw(query)});}
}

use canvas_render::tiles::{self,CacheKey,RasterTile,RasterPlan,RasterWork,RasterBatches,RasterBatch};
#[repr(C)]
pub struct RasterPlanView{work:*const RasterWork,count:usize,members:*const usize,member_count:usize}
#[repr(C)]
pub struct RasterBatchView{work:*const RasterBatch,count:usize,members:*const usize,member_count:usize}
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_plan(extent:Rect,x:f64,y:f64,objects:*const Rect,count:usize)->*mut RasterPlan{
    super::guard(std::ptr::null_mut(),||{
        let Some(objects)=(unsafe{slice(objects,count)})else{return Ok(std::ptr::null_mut());};
        Ok(tiles::raster_plan(extent,x,y,objects).map_or(std::ptr::null_mut(),|p|Box::into_raw(Box::new(p))))
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_prefetch_plan(extent:Rect,x:f64,y:f64,dx:f64,dy:f64,objects:*const Rect,count:usize)->*mut RasterPlan{
    super::guard(std::ptr::null_mut(),||{
        let Some(objects)=(unsafe{slice(objects,count)})else{return Ok(std::ptr::null_mut());};
        Ok(tiles::prefetch_plan(extent,x,y,dx,dy,objects).map_or(std::ptr::null_mut(),|p|Box::into_raw(Box::new(p))))
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_plan_view(plan:*const RasterPlan)->RasterPlanView{
    unsafe{plan.as_ref()}.map_or(RasterPlanView{work:std::ptr::null(),count:0,members:std::ptr::null(),member_count:0},|p|RasterPlanView{work:p.work.as_ptr(),count:p.work.len(),members:p.members.as_ptr(),member_count:p.members.len()})
}
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_plan_free(plan:*mut RasterPlan){
    if !plan.is_null(){drop(unsafe{Box::from_raw(plan)});}
}
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_batches(plan:*const RasterPlan,cold:*const u8,count:usize)->*mut RasterBatches{
    super::guard(std::ptr::null_mut(),||{
        let Some((plan,cold))=unsafe{plan.as_ref()}.zip(unsafe{slice(cold,count)})else{return Ok(std::ptr::null_mut());};
        Ok(tiles::cold_batches(plan,cold).map_or(std::ptr::null_mut(),|p|Box::into_raw(Box::new(p))))
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_batches_view(batches:*const RasterBatches)->RasterBatchView{
    unsafe{batches.as_ref()}.map_or(RasterBatchView{work:std::ptr::null(),count:0,members:std::ptr::null(),member_count:0},|p|RasterBatchView{work:p.work.as_ptr(),count:p.work.len(),members:p.members.as_ptr(),member_count:p.members.len()})
}
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_batches_free(batches:*mut RasterBatches){
    if !batches.is_null(){drop(unsafe{Box::from_raw(batches)});}
}
/// Native backend resource. Its destructor remains backend-defined; all
/// lifetime transitions are synchronous on the calling cache-owner thread.
pub struct NativeTile{value:*mut std::ffi::c_void,release:unsafe extern "C" fn(*mut std::ffi::c_void),bytes:usize}
impl Drop for NativeTile{fn drop(&mut self){unsafe{(self.release)(self.value);}}}
type NativeTileResource=std::rc::Rc<NativeTile>;
use canvas_render::composition::{self,Member,Capability,State,Update};
#[derive(Clone)]
enum NativeEntry{Plain(NativeTileResource),Composed(State<NativeTileResource>)}
impl NativeEntry{
    fn resource(&self)->&NativeTileResource{
        match self{Self::Plain(r)=>r,Self::Composed(s)=>s.resource()}
    }
}
type NativeTileCache=tiles::Cache<NativeEntry>;
#[repr(C)]
#[derive(Clone,Copy)]
pub struct NativeTileKey{x:i64,y:i64,scope:*const u8,scope_len:usize}
unsafe fn native_tile_key(key:NativeTileKey)->Option<CacheKey>{
    Some(CacheKey{x:key.x,y:key.y,scope:unsafe{slice(key.scope,key.scope_len)}?.to_vec()})
}
#[no_mangle]
pub extern "C" fn canvas_tile_cache_new(budget:usize,side:i32,max_entries:usize)->*mut NativeTileCache{
    super::guard(std::ptr::null_mut(),||Ok(Box::into_raw(Box::new(tiles::Cache::with_limits(budget,side,max_entries)))))
}
/// A snapshot shares immutable native resources; bookkeeping is independent.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_clone(cache:*const NativeTileCache)->*mut NativeTileCache{
    super::guard(std::ptr::null_mut(),||Ok(unsafe{cache.as_ref()}.map_or(std::ptr::null_mut(),|c|Box::into_raw(Box::new(c.clone())))))
}
#[repr(C)]
pub struct NativeTileCoord{x:i64,y:i64}
/// Enumerate coordinates in a scope, writing only if capacity suffices.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_keys(cache:*const NativeTileCache,scope:*const u8,scope_len:usize,out:*mut NativeTileCoord,capacity:usize)->usize{
    super::guard(0,||{
        let Some(c)=(unsafe{cache.as_ref()})else{return Ok(0);};
        let Some(scope)=(unsafe{slice(scope,scope_len)})else{return Ok(0);};
        let count=c.keys().filter(|k|k.scope==scope).count();
        if count>0&&count<=capacity&&!out.is_null()&&out.is_aligned(){
            for (i,k) in c.keys().filter(|k|k.scope==scope).enumerate(){
                unsafe{out.add(i).write(NativeTileCoord{x:k.x,y:k.y});}
            }
        }
        Ok(count)
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_free(cache:*mut NativeTileCache){
    if !cache.is_null(){drop(unsafe{Box::from_raw(cache)});}
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_clear(cache:*mut NativeTileCache){
    if let Some(c)=unsafe{cache.as_mut()}{c.clear();}
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_bytes(cache:*const NativeTileCache)->usize{
    unsafe{cache.as_ref()}.map_or(0,|c|c.bytes())
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_contains(cache:*const NativeTileCache,key:NativeTileKey)->bool{
    super::guard(false,||Ok(unsafe{cache.as_ref()}.zip(unsafe{native_tile_key(key)}).is_some_and(|(c,k)|c.contains(&k))))
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_get(cache:*mut NativeTileCache,key:NativeTileKey)->*const std::ffi::c_void{
    super::guard(std::ptr::null(),||{
        let Some((c,k))=unsafe{cache.as_mut()}.zip(unsafe{native_tile_key(key)})else{return Ok(std::ptr::null());};
        Ok(c.get(&k).map_or(std::ptr::null(),|v|v.resource().value.cast_const()))
    })
}
/// Takes ownership of value even when the cache declines the insertion.
/// release must be a nonthrowing native destructor.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_put(cache:*mut NativeTileCache,key:NativeTileKey,value:*mut std::ffi::c_void,bytes:usize,release:unsafe extern "C" fn(*mut std::ffi::c_void)){
    if value.is_null(){return;}
    let value=NativeEntry::Plain(std::rc::Rc::new(NativeTile{value,release,bytes}));
    super::guard((),||{
        if let Some((c,k))=unsafe{cache.as_mut()}.zip(unsafe{native_tile_key(key)}){c.put(k,value,bytes);}
        Ok(())
    });
}

#[repr(C)]
pub struct NativeTileCreated{value:*mut std::ffi::c_void,bytes:usize}
type CreateTile=unsafe extern "C" fn(*mut std::ffi::c_void)->NativeTileCreated;
struct NativeBackend{
    context:*mut std::ffi::c_void,create:CreateTile,
    release:unsafe extern "C" fn(*mut std::ffi::c_void),bytes:usize,
}
impl canvas_render::cache::ResourceBackend<CacheKey> for NativeBackend{
    type Resource=NativeEntry;type Error=();
    fn create(&mut self,_:&CacheKey)->std::result::Result<Self::Resource,()>{
        let created=unsafe{(self.create)(self.context)};
        if created.value.is_null(){return Err(());}
        self.bytes=created.bytes;
        Ok(NativeEntry::Plain(std::rc::Rc::new(NativeTile{value:created.value,release:self.release,bytes:created.bytes})))
    }
    fn memory_cost(&self,_:&Self::Resource)->usize{self.bytes}
}
/// Synchronous resource creation on cache miss. The lease keeps even an
/// oversized (uncached) resource alive until the adapter releases it.
/// The callback must not unwind or reenter this cache.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_acquire(cache:*mut NativeTileCache,key:NativeTileKey,context:*mut std::ffi::c_void,create:CreateTile,release:unsafe extern "C" fn(*mut std::ffi::c_void),hit:*mut bool)->*mut NativeTileResource{
    super::guard(std::ptr::null_mut(),||{
        let Some((c,k))=unsafe{cache.as_mut()}.zip(unsafe{native_tile_key(key)})else{return Ok(std::ptr::null_mut());};
        let mut backend=NativeBackend{context,create,release,bytes:0};
        let Ok((resource,was_hit))=c.acquire(k,&mut backend)else{return Ok(std::ptr::null_mut());};
        if let Some(h)=unsafe{hit.as_mut()}{*h=was_hit;}
        Ok(Box::into_raw(Box::new(resource.resource().clone())))
    })
}
type ComposeTile=unsafe extern "C" fn(*mut std::ffi::c_void,*const std::ffi::c_void,usize,usize)->NativeTileCreated;
struct NativeComposition{
    context:*mut std::ffi::c_void,compose:ComposeTile,
    release:unsafe extern "C" fn(*mut std::ffi::c_void),
    capability:Capability,count:usize,
}
impl composition::Backend for NativeComposition{
    type Resource=NativeTileResource;type Error=();
    fn capability(&self)->Capability{self.capability}
    fn compose(&mut self,base:Option<&Self::Resource>,members:&[Member])->Result<Self::Resource,()>{
        let prefix=base.map_or(std::ptr::null(),|v|v.value.cast_const());
        let created=unsafe{(self.compose)(self.context,prefix,self.count-members.len(),members.len())};
        if created.value.is_null(){return Err(());}
        Ok(std::rc::Rc::new(NativeTile{value:created.value,release:self.release,bytes:created.bytes}))
    }
    fn memory_cost(&self,r:&Self::Resource)->usize{r.bytes}
}
/// The key names a stable composition domain and resolution, NOT its
/// changing member sequence. The callback receives a borrowed immutable
/// prefix (or null for replay) and the range of new members to execute.
/// It must not reenter the cache, mutate the prefix or unwind. On failure
/// the previously published tile is retained. Kind: 0 reuse, 1 append, 2 replay.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_compose(
    cache:*mut NativeTileCache,key:NativeTileKey,members:*const Member,count:usize,append:bool,
    context:*mut std::ffi::c_void,compose:ComposeTile,release:unsafe extern "C" fn(*mut std::ffi::c_void),kind:*mut u8
)->*mut NativeTileResource{
    super::guard(std::ptr::null_mut(),||{
        let Some((c,k))=unsafe{cache.as_mut()}.zip(unsafe{native_tile_key(key)})else{return Ok(std::ptr::null_mut());};
        let Some(members)=(unsafe{slice(members,count)})else{return Ok(std::ptr::null_mut());};
        let previous=match c.get(&k){Some(NativeEntry::Composed(s))=>Some(s),_=>None};
        let mut backend=NativeComposition{context,compose,release,count,
            capability:if append{Capability::OrderedAppend}else{Capability::ReplayOnly}};
        let Ok((state,plan,bytes))=composition::prepare(previous,members.into(),&mut backend)else{return Ok(std::ptr::null_mut());};
        let resource=state.resource().clone();
        let code=match plan{Update::Reuse=>0,Update::Append(_)=>1,Update::Replay(_)=>2};
        if code!=0{c.put(k,NativeEntry::Composed(state),bytes);}
        if let Some(out)=unsafe{kind.as_mut()}{*out=code;}
        Ok(Box::into_raw(Box::new(resource)))
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_lease_value(lease:*const NativeTileResource)->*const std::ffi::c_void{
    unsafe{lease.as_ref()}.map_or(std::ptr::null(),|v|v.value.cast_const())
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_lease_free(lease:*mut NativeTileResource){
    if !lease.is_null(){drop(unsafe{Box::from_raw(lease)});}
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_remove(cache:*mut NativeTileCache,key:NativeTileKey){
    super::guard((),||{
        if let Some((c,k))=unsafe{cache.as_mut()}.zip(unsafe{native_tile_key(key)}){c.remove(&k);}
        Ok(())
    });
}
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_invalidate(cache:*mut NativeTileCache,scope:*const u8,scope_len:usize,damage:*const Rect,count:usize)->usize{
    super::guard(0,||{
        let Some(c)=(unsafe{cache.as_mut()})else{return Ok(0);};
        let Some(scope)=(unsafe{slice(scope,scope_len)})else{return Ok(0);};
        let Some(damage)=(unsafe{slice(damage,count)})else{return Ok(0);};
        Ok(c.invalidate(scope,damage))
    })
}
/// Returns required record count, writing only when capacity is sufficient.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_complete_tiles(x:i64,y:i64,w:i32,h:i32,out:*mut RasterTile,capacity:usize)->usize{
    super::guard(0,||{
        let Some(tiles)=tiles::complete(x,y,w,h)else{return Ok(0);};
        if tiles.len()<=capacity&&!tiles.is_empty()&&!out.is_null()&&out.is_aligned(){
            unsafe{std::ptr::copy_nonoverlapping(tiles.as_ptr(),out,tiles.len());}
        }
        Ok(tiles.len())
    })
}
#[no_mangle]
pub extern "C" fn canvas_render_tile_contained(x:i64,y:i64,tx:i64,ty:i64,w:i32,h:i32)->bool{
    tiles::contained(x,y,tx,ty,w,h)
}
#[no_mangle]
pub extern "C" fn canvas_render_optional_work_allowed(elapsed_ns:u64,completed:usize,requested:usize)->bool{
    canvas_render::schedule::Budget::INTERACTIVE.admits(elapsed_ns,completed,requested)
}
#[no_mangle]
pub extern "C" fn canvas_render_interactive_scale(scale:f64,interactive:bool)->f64{
    canvas_render::lod::resolution(scale,interactive).scale
}
#[no_mangle]
pub extern "C" fn canvas_render_image_level(width:i32,height:i32,projected_x:f64,projected_y:f64)->i32{
    sampling::image_level(width,height,projected_x,projected_y)
}
/// # Safety
/// Input arrays must be initialized and readable for their specified lengths;
/// out must be writable for out_len bytes and disjoint from the input arrays.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_coverage(tile:Tile,triangles:*const Triangle,count:usize,indices:*const usize,index_count:usize,out:*mut u8,out_len:usize)->bool{
    super::guard(false,||{
        let Some(triangles)=(unsafe{slice(triangles,count)})else{return Ok(false);};
        let Some(indices)=(unsafe{slice(indices,index_count)})else{return Ok(false);};
        if out.is_null()||out_len==0||out_len>128*128{return Ok(false);}
        let out=unsafe{std::slice::from_raw_parts_mut(out,out_len)};
        Ok(coverage::rasterize(tile,triangles,indices,out))
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn native_tile_resources_released_on_eviction_replacement_and_drop(){
        use std::sync::atomic::{AtomicUsize,Ordering};
        struct Resource(std::sync::Arc<AtomicUsize>);
        impl Drop for Resource{fn drop(&mut self){self.0.fetch_add(1,Ordering::Relaxed);}}
        unsafe extern "C" fn release(p:*mut std::ffi::c_void){drop(unsafe{Box::from_raw(p.cast::<Resource>())});}
        let drops=std::sync::Arc::new(AtomicUsize::new(0));
        let new=||Box::into_raw(Box::new(Resource(drops.clone()))).cast();
        let key=|x|NativeTileKey{x,y:0,scope:std::ptr::null(),scope_len:0};
        unsafe{
            let c=canvas_tile_cache_new(8,128,usize::MAX);
            canvas_tile_cache_put(c,key(0),new(),4,release);
            canvas_tile_cache_put(c,key(1),new(),4,release);
            assert!(!canvas_tile_cache_get(c,key(0)).is_null());
            canvas_tile_cache_put(c,key(2),new(),4,release);
            assert!(!canvas_tile_cache_contains(c,key(1)));
            canvas_tile_cache_put(c,key(0),new(),4,release);
            canvas_tile_cache_put(c,key(3),new(),9,release);
            assert_eq!(drops.load(Ordering::Relaxed),3);
            assert_eq!(canvas_tile_cache_bytes(c),8);
            canvas_tile_cache_free(c);
            assert_eq!(drops.load(Ordering::Relaxed),5);
        }
    }
    #[test]
    fn native_incremental_composition_uses_same_cache_and_preserves_leases(){
        struct Work{members:Vec<Member>,counts:Vec<usize>,fail:bool}
        unsafe extern "C" fn release(p:*mut std::ffi::c_void){drop(unsafe{Box::from_raw(p.cast::<Vec<Member>>())});}
        unsafe extern "C" fn compose(context:*mut std::ffi::c_void,base:*const std::ffi::c_void,first:usize,count:usize)->NativeTileCreated{
            let w=unsafe{&mut *context.cast::<Work>()};
            w.counts.push(count);
            if w.fail{return NativeTileCreated{value:std::ptr::null_mut(),bytes:0};}
            let mut result=unsafe{base.cast::<Vec<Member>>().as_ref()}.cloned().unwrap_or_default();
            result.extend_from_slice(&w.members[first..first+count]);
            let bytes=result.len()*std::mem::size_of::<Member>();
            NativeTileCreated{value:Box::into_raw(Box::new(result)).cast(),bytes}
        }
        let mut w=Work{members:vec![Member{id:1,revision:0}],counts:vec![],fail:false};
        let key=NativeTileKey{x:0,y:0,scope:std::ptr::null(),scope_len:0};
        unsafe{
            let c=canvas_tile_cache_new(4096,256,1);
            let mut run=|w:&mut Work,kind:&mut u8|{
                canvas_tile_cache_compose(c,key,w.members.as_ptr(),w.members.len(),true,
                    (w as *mut Work).cast(),compose,release,kind)
            };
            let mut kind=255;
            let a=run(&mut w,&mut kind);assert!(!a.is_null());assert_eq!(kind,2);
            w.members.push(Member{id:2,revision:0});
            let b=run(&mut w,&mut kind);assert!(!b.is_null());assert_eq!(kind,1);
            let old=&*canvas_tile_lease_value(a).cast::<Vec<Member>>();
            let current=&*canvas_tile_lease_value(b).cast::<Vec<Member>>();
            assert_eq!(old.len(),1);assert_eq!(current,&w.members);
            w.members.push(Member{id:3,revision:0});w.fail=true;
            assert!(run(&mut w,&mut kind).is_null());
            w.members.pop();w.fail=false;
            let hit=run(&mut w,&mut kind);assert!(!hit.is_null());assert_eq!(kind,0);
            assert_eq!(w.counts,vec![1,1,1]);
            assert_eq!(canvas_tile_cache_get(c,key),canvas_tile_lease_value(b));
            canvas_tile_cache_free(c);
            assert_eq!(current.len(),2);assert_eq!(old.len(),1);
            canvas_tile_lease_free(hit);canvas_tile_lease_free(b);canvas_tile_lease_free(a);
        }
    }
    #[test]
    fn native_calls_match_safe_render_api(){
        let rect=Rect{left:1.,top:2.,right:8.,bottom:12.};
        let actual=unsafe{canvas_render_damage(&rect,1,true,640.,480.,4.)};
        assert_eq!(actual,damage::frame_damage(&[rect],true,640.,480.,4.));
        assert!(unsafe{canvas_render_damage(std::ptr::null(),1,true,640.,480.,4.)}.full);
        assert_eq!(canvas_render_image_level(2048,2048,100.,100.),3);
        let tile=Tile{x:0,y:0,width:2,height:2};
        let t=Triangle{vertices:[
            coverage::Vertex{x:0.,y:0.,alpha:0.5},
            coverage::Vertex{x:2.,y:0.,alpha:0.5},
            coverage::Vertex{x:0.,y:2.,alpha:0.5}
        ],left:0,top:0,right:2,bottom:2,area:4.};
        let mut actual=[0u8;4];let mut expected=[0u8;4];
        assert!(coverage::rasterize(tile,&[t],&[0],&mut expected));
        assert!(unsafe{canvas_render_coverage(tile,&t,1,&0usize,1,actual.as_mut_ptr(),actual.len())});
        assert_eq!(actual,expected);
        assert!(!unsafe{canvas_render_coverage(tile,&t,1,&1usize,1,actual.as_mut_ptr(),actual.len())});
    }
}

use canvas_render::{ribbon::{Ribbon,Section},plan::{self,Affine,CoveragePlan,TileKey,TileWork}};

/// # Safety
/// prior is null or a live Ribbon handle. values is a readable suffix.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_prepare(prior:*const Ribbon,keep:usize,values:*const f64,count:usize)->*mut Ribbon{
    super::guard(std::ptr::null_mut(),||{
        let Some(values)=(unsafe{slice(values,count)})else{return Ok(std::ptr::null_mut());};
        Ok(Ribbon::prepare_tail(values,unsafe{prior.as_ref()},keep).map_or(std::ptr::null_mut(),|r|Box::into_raw(Box::new(r))))
    })
}
/// # Safety
/// ribbon is null or an unfreed handle from canvas_ribbon_prepare.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_free(ribbon:*mut Ribbon){
    if !ribbon.is_null(){drop(unsafe{Box::from_raw(ribbon)});}
}
/// # Safety
/// ribbon is null or a live handle. count must be writable.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_sections(ribbon:*const Ribbon,count:*mut usize)->*const Section{
    let sections=unsafe{ribbon.as_ref()}.map_or(&[][..],Ribbon::sections);
    if let Some(count)=unsafe{count.as_mut()}{*count=sections.len();}
    sections.as_ptr()
}
/// # Safety
/// ribbon is null or a live handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_uniform(ribbon:*const Ribbon)->bool{
    unsafe{ribbon.as_ref()}.is_none_or(Ribbon::uniform_alpha)
}
/// # Safety
/// ribbon is null or a live handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_contour_safe(ribbon:*const Ribbon)->bool{
    unsafe{ribbon.as_ref()}.is_none_or(Ribbon::contour_safe)
}
/// # Safety
/// Both handles must be live, and out must be writable.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_changed_bounds(ribbon:*const Ribbon,prior:*const Ribbon,keep:usize,out:*mut Rect)->bool{
    let (Some(r),Some(p),Some(out))=(unsafe{ribbon.as_ref()},unsafe{prior.as_ref()},unsafe{out.as_mut()})else{return false;};
    if let Some(bounds)=r.changed_bounds(p,keep){*out=bounds;true}else{false}
}
/// # Safety
/// The geometry handle and all input arrays must be readable for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_plan(ribbon:*const Ribbon,transform:Affine,width:i32,height:i32,dirty:*const Tile,dirty_count:usize,cached:*const TileKey,cached_count:usize,tight:bool,cull:bool)->*mut CoveragePlan{
    super::guard(std::ptr::null_mut(),||{
        let (Some(r),Some(dirty),Some(cached))=(unsafe{ribbon.as_ref()},unsafe{slice(dirty,dirty_count)},unsafe{slice(cached,cached_count)})else{return Ok(std::ptr::null_mut());};
        Ok(Box::into_raw(Box::new(plan::ribbon_plan(r,transform,width,height,dirty,cached,tight,cull))))
    })
}
/// # Safety
/// The mapped section and dirty arrays must be readable for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_mapped_plan(sections:*const Section,count:usize,width:i32,height:i32,dirty:*const Tile,dirty_count:usize,tight:bool)->*mut CoveragePlan{
    super::guard(std::ptr::null_mut(),||{
        let (Some(sections),Some(dirty))=(unsafe{slice(sections,count)},unsafe{slice(dirty,dirty_count)})else{return Ok(std::ptr::null_mut());};
        Ok(Box::into_raw(Box::new(plan::mapped_plan(sections,width,height,dirty,tight))))
    })
}
#[repr(C)]
pub struct PlanView{
    triangles:*const Triangle,triangle_count:usize,
    indices:*const usize,index_count:usize,
    tiles:*const TileWork,tile_count:usize,
}
/// # Safety
/// plan is null or a live handle. Borrowed views expire on free.
#[no_mangle]
pub unsafe extern "C" fn canvas_coverage_plan_view(plan:*const CoveragePlan)->PlanView{
    if let Some(p)=unsafe{plan.as_ref()}{
        PlanView{triangles:p.triangles.as_ptr(),triangle_count:p.triangles.len(),indices:p.indices.as_ptr(),index_count:p.indices.len(),tiles:p.tiles.as_ptr(),tile_count:p.tiles.len()}
    }else{PlanView{triangles:std::ptr::null(),triangle_count:0,indices:std::ptr::null(),index_count:0,tiles:std::ptr::null(),tile_count:0}}
}
/// # Safety
/// plan is null or an unfreed handle from a plan constructor.
#[no_mangle]
pub unsafe extern "C" fn canvas_coverage_plan_free(plan:*mut CoveragePlan){
    if !plan.is_null(){drop(unsafe{Box::from_raw(plan)});}
}

use canvas_render::geometry::{Geometry,Kind};
/// # Safety
/// prior must be null or a live geometry handle; tail is readable.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_geometry_prepare(kind:u32,prior:*const Geometry,keep:usize,tail:*const f64,count:usize)->*mut Geometry{
    super::guard(std::ptr::null_mut(),||{
        let kind=match kind{0=>Kind::Commands,1=>Kind::Points,_=>return Ok(std::ptr::null_mut())};
        let Some(tail)=(unsafe{slice(tail,count)})else{return Ok(std::ptr::null_mut());};
        Ok(Geometry::prepare(kind,unsafe{prior.as_ref()},keep,tail).map_or(std::ptr::null_mut(),|g|Box::into_raw(Box::new(g))))
    })
}
/// # Safety
/// geometry must be null or a live unfreed handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_geometry_free(geometry:*mut Geometry){
    if !geometry.is_null(){drop(unsafe{Box::from_raw(geometry)});}
}
#[repr(C)]
pub struct GeometryView{values:*const f64,count:usize}
/// # Safety
/// geometry must be null or live; the view expires when it is freed.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_geometry_view(geometry:*const Geometry)->GeometryView{
    if let Some(g)=unsafe{geometry.as_ref()}{GeometryView{values:g.values().as_ptr(),count:g.values().len()}}
    else{GeometryView{values:std::ptr::null(),count:0}}
}
#[repr(C)]
pub struct PointSpan{start:usize,count:usize}
/// # Safety
/// geometry must be null or live.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_visible_points(geometry:*const Geometry,query:Rect)->PointSpan{
    let (start,count)=unsafe{geometry.as_ref()}.map_or((0,0),|g|g.visible_points(query));
    PointSpan{start,count}
}

use canvas_render::textured::Vertex as TexturedVertex;
/// Experimental adapter: input is a serialized plugin ink payload; the
/// returned immutable mesh owns its vertices until released.
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_mesh(payload:*const std::os::raw::c_char)->*mut Vec<TexturedVertex>{
    super::guard(std::ptr::null_mut(),||{
        if payload.is_null(){return Ok(std::ptr::null_mut());}
        let payload:serde_json::Value=serde_json::from_slice(unsafe{std::ffi::CStr::from_ptr(payload)}.to_bytes())?;
        Ok(canvas_ink::textured_contact_mesh(1,&payload)?.map_or(std::ptr::null_mut(),|v|Box::into_raw(Box::new(v))))
    })
}
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_vertices(mesh:*const Vec<TexturedVertex>,count:*mut usize)->*const TexturedVertex{
    let vertices=unsafe{mesh.as_ref()}.map_or(&[][..],|v|v.as_slice());
    if let Some(n)=unsafe{count.as_mut()}{*n=vertices.len();}
    vertices.as_ptr()
}
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_free(mesh:*mut Vec<TexturedVertex>){
    if !mesh.is_null(){drop(unsafe{Box::from_raw(mesh)});}
}

/// Shared immutable compact contacts and their canonical native mesh.
/// CPU and GPU consume the same evaluated material and geometry records.
pub struct NativeContactChunk{
    contacts:Vec<canvas_render::textured::Contact>,
    mesh:canvas_render::textured::IndexedMesh,
}
/// Expand a bounded compact contact chunk into immutable vertex geometry.
/// The Qt adapter never reconstructs plugin behavior.
#[no_mangle]
pub unsafe extern "C" fn canvas_contact_chunk(values:*const f64,count:usize)->*mut NativeContactChunk{
    use canvas_render::textured::{self,Contact};
    super::guard(std::ptr::null_mut(),||{
        if count>Contact::CHUNK*Contact::WIRE_STRIDE||count%Contact::WIRE_STRIDE!=0{return Ok(std::ptr::null_mut());}
        let Some(values)=(unsafe{slice(values,count)})else{return Ok(std::ptr::null_mut());};
        let mut contacts=Vec::with_capacity(count/Contact::WIRE_STRIDE);
        for values in values.chunks_exact(Contact::WIRE_STRIDE){
            let Some(c)=Contact::from_wire(values)else{return Ok(std::ptr::null_mut());};
            contacts.push(c);
        }
        Ok(textured::indexed_chunk(&contacts).map_or(std::ptr::null_mut(),|mesh|Box::into_raw(Box::new(NativeContactChunk{contacts,mesh}))))
    })
}
#[repr(C)]
pub struct ContactChunkView{
    vertices:*const TexturedVertex,vertex_count:usize,
    indices:*const u16,index_count:usize,
}
/// # Safety
/// Mesh is null or a live handle; the borrowed view expires on free.
#[no_mangle]
pub unsafe extern "C" fn canvas_contact_chunk_view(mesh:*const NativeContactChunk)->ContactChunkView{
    if let Some(m)=unsafe{mesh.as_ref()}.map(|chunk|&chunk.mesh){
        ContactChunkView{vertices:m.vertices.as_ptr(),vertex_count:m.vertices.len(),indices:m.indices.as_ptr(),index_count:m.indices.len()}
    }else{ContactChunkView{vertices:std::ptr::null(),vertex_count:0,indices:std::ptr::null(),index_count:0}}
}
/// # Safety
/// Mesh is null or an unfreed handle from canvas_contact_chunk.
#[no_mangle]
pub unsafe extern "C" fn canvas_contact_chunk_free(mesh:*mut NativeContactChunk){
    if !mesh.is_null(){drop(unsafe{Box::from_raw(mesh)});}
}

/// Paint one bounded compact contact chunk into an initialized float RGBA
/// tile. All geometry and output validation precedes pixel mutation.
/// # Safety
/// values holds count initialized doubles; rgba holds pixel_count initialized
/// four-float pixels, exclusively writable, and disjoint from values.
#[no_mangle]
pub unsafe extern "C" fn canvas_contact_paint_tile(values:*const f64,count:usize,
    paper_from_pixel:Affine,width:usize,height:usize,rgba:*mut [f32;4],pixel_count:usize)->bool{
    use canvas_render::textured::{self,Contact};
    super::guard(false,||{
        if count>Contact::CHUNK*Contact::WIRE_STRIDE||count%Contact::WIRE_STRIDE!=0||
           width.checked_mul(height)!=Some(pixel_count)||
           pixel_count>isize::MAX as usize/std::mem::size_of::<[f32;4]>()||
           (pixel_count!=0&&(rgba.is_null()||!rgba.is_aligned())){return Ok(false);}
        let Some(values)=(unsafe{slice(values,count)})else{return Ok(false);};
        // Bounded chunk allocation: no allocation per dab or full stroke.
        let mut contacts=Vec::with_capacity(count/Contact::WIRE_STRIDE);
        for record in values.chunks_exact(Contact::WIRE_STRIDE){
            let Some(contact)=Contact::from_wire(record)else{return Ok(false);};
            contacts.push(contact);
        }
        let pixels=if pixel_count==0{&mut [][..]}else{unsafe{std::slice::from_raw_parts_mut(rgba,pixel_count)}};
        Ok(textured::paint_contact_affine(&contacts,paper_from_pixel,width,height,pixels).is_ok())
    })
}

/// Paint the same retained contact chunk consumed by the GPU.
/// # Safety
/// chunk is live. rgba points to pixel_count initialized, exclusively
/// writable four-float pixels, disjoint from the chunk.
#[no_mangle]
pub unsafe extern "C" fn canvas_contact_chunk_paint_tile(chunk:*const NativeContactChunk,
    paper_from_pixel:Affine,width:usize,height:usize,rgba:*mut [f32;4],pixel_count:usize)->bool{
    super::guard(false,||{
        if width.checked_mul(height)!=Some(pixel_count)||
           pixel_count>isize::MAX as usize/std::mem::size_of::<[f32;4]>()||
           (pixel_count!=0&&(rgba.is_null()||!rgba.is_aligned())){return Ok(false);}
        let Some(chunk)=(unsafe{chunk.as_ref()})else{return Ok(false);};
        let pixels=if pixel_count==0{&mut [][..]}else{unsafe{std::slice::from_raw_parts_mut(rgba,pixel_count)}};
        Ok(canvas_render::textured::paint_contact_affine(&chunk.contacts,paper_from_pixel,width,height,pixels).is_ok())
    })
}

/// C ABI projection of the core stable-prefix accumulation plan.
#[repr(C)]
pub struct ContactAccumulationPlan{
    clear:bool,first:usize,end:usize,live_first:usize,live_end:usize,checkpoint:usize,
}
#[no_mangle]
pub extern "C" fn canvas_contact_accumulation_plan(has_cache:bool,cached:usize,same_target:bool,common:usize,stable:usize,count:usize)->ContactAccumulationPlan{
    let p=canvas_render::textured::accumulation_plan(has_cache.then_some(cached),same_target,common,stable,count);
    ContactAccumulationPlan{clear:p.clear,first:p.accumulate.start,end:p.accumulate.end,live_first:p.live.start,live_end:p.live.end,checkpoint:p.checkpoint}
}
#[no_mangle]
pub extern "C" fn canvas_contact_accumulation_bytes(width:u32,height:u32,bytes_per_pixel:usize,budget:usize)->usize{
    canvas_render::textured::accumulation_target_bytes(width,height,bytes_per_pixel,budget).unwrap_or(0)
}

#[cfg(test)]
mod contact_chunk_tests{
    use super::*;
    use canvas_render::textured::Contact;
    #[test]
    fn native_cpu_tile_matches_core_and_rejects_bad_buffers(){
        let c=Contact{start:[0.,0.],end:[10.,4.],axes:[2.,1.,1.,0.],transfer:[0.5,0.5,1.,0.5],grain:[0.1,0.5,0.,0.],material:[0.,0.,0.,1.]};
        let wire:Vec<_>=c.wire().collect();
        let mut pixels=[[0.;4];64];let mut expected=pixels;
        canvas_render::textured::paint_contact_affine(&[c],Affine::IDENTITY,8,8,&mut expected).unwrap();
        unsafe{
            assert!(canvas_contact_paint_tile(wire.as_ptr(),wire.len(),Affine::IDENTITY,8,8,pixels.as_mut_ptr(),64));
            assert_eq!(pixels,expected);
            let handle=canvas_contact_chunk(wire.as_ptr(),wire.len());
            assert!(!handle.is_null());
            let mut retained=[[0.;4];64];
            assert!(canvas_contact_chunk_paint_tile(handle,Affine::IDENTITY,8,8,retained.as_mut_ptr(),64));
            assert_eq!(retained,expected);
            canvas_contact_chunk_free(handle);
            assert!(!canvas_contact_paint_tile(wire.as_ptr(),wire.len()-1,Affine::IDENTITY,8,8,pixels.as_mut_ptr(),64));
            assert!(!canvas_contact_paint_tile(wire.as_ptr(),wire.len(),Affine::IDENTITY,8,8,pixels.as_mut_ptr(),63));
            assert!(!canvas_contact_paint_tile(wire.as_ptr(),wire.len(),Affine::IDENTITY,8,8,std::ptr::null_mut(),64));
            assert_eq!(pixels,expected);
        }
    }
    #[test]
    fn immutable_chunk_views_survive_other_chunk_lifetimes(){
        let c=Contact{start:[0.,0.],end:[10.,4.],axes:[2.,1.,1.,0.],transfer:[0.5,0.5,1.,0.5],grain:[0.1,0.5,0.,0.],material:[0.,0.,0.,1.]};
        let wire:Vec<_>=c.wire().collect();
        unsafe{
            let a=canvas_contact_chunk(wire.as_ptr(),wire.len());
            let b=canvas_contact_chunk(wire.as_ptr(),wire.len());
            assert!(!a.is_null()&&!b.is_null());
            let va=canvas_contact_chunk_view(a);
            let vb=canvas_contact_chunk_view(b);
            assert_eq!(va.vertex_count,4);
            assert_eq!(va.index_count,6);
            assert_eq!(va.indices,vb.indices);
            assert_ne!(va.vertices,vb.vertices);
            canvas_contact_chunk_free(b);
            assert_eq!(std::slice::from_raw_parts(va.indices,va.index_count),&[0,1,2,2,1,3]);
            assert_eq!(canvas_contact_chunk_view(a).vertices,va.vertices);
            canvas_contact_chunk_free(a);
        }
    }
}
