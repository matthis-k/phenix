//! Narrow native presentation ABI. All computation lives in canvas-render.
use canvas_render::{coverage::{self,Tile,Triangle},damage::{self,Pixels,Rect},sampling};
/// # Safety
/// For a nonempty buffer passing the guards, the caller must keep one allocation
/// of initialized elements readable and immutable for the returned lifetime.
unsafe fn slice<'a,T>(ptr:*const T,len:usize)->Option<&'a [T]>{
    if len==0{return Some(&[]);}
    if ptr.is_null()||!ptr.is_aligned()||len>(isize::MAX as usize)/std::mem::size_of::<T>(){return None;}
    Some(unsafe {
        // SAFETY: The guards bound the byte size and check alignment. The caller supplies one
        // stable allocation of len initialized elements.
        std::slice::from_raw_parts(ptr,len)
    })
}
/// # Safety
/// A non-null rects array must contain count initialized records readable for the call.
/// A null array with nonzero count requests the full-damage fallback.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_damage(rects:*const Rect,count:usize,known:bool,width:f64,height:f64,padding:f64)->Pixels{
    let full=Pixels{full:true,..Pixels::default()};
    super::guard(full,||{
        let Some(rects)=(unsafe {
            // SAFETY: The host keeps count damage rectangles readable until frame damage is
            // computed.
            slice(rects,count)
        })else{return Ok(full);};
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
        // SAFETY: The owned tile vector fits capacity and the checked output is separate,
        // writable tile storage.
        unsafe{std::ptr::copy_nonoverlapping(tiles.as_ptr(),out,tiles.len());}
        Ok(tiles.len())
    })
}

use canvas_render::bounds::OrderedBounds;
/// # Safety
/// For nonzero `count`, `bounds` must cover `count` aligned, initialized rectangles in one
/// allocation, readable and unchanged throughout the call. Release a non-null result once with
/// `canvas_ordered_bounds_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_new(bounds:*const Rect,count:usize)->*mut OrderedBounds{
    super::guard(std::ptr::null_mut(),||{
        let Some(bounds)=(unsafe {
            // SAFETY: The host supplies count initialized bounds and the index is built before
            // their borrow ends.
            slice(bounds,count)
        })else{return Ok(std::ptr::null_mut());};
        Ok(Box::into_raw(Box::new(OrderedBounds::build(bounds))))
    })
}
/// # Safety
/// `index` must be null or the original live handle from `canvas_ordered_bounds_new`. End all
/// borrows first and release the handle only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_free(index:*mut OrderedBounds){
    if !index.is_null(){drop(unsafe {
        // SAFETY: The original bounds Box is returned exactly once after the last query or
        // update.
        Box::from_raw(index)
    });}
}
/// # Safety
/// A non-null `index` must be a live ordered bounds handle exclusively borrowed for the update.
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_set(index:*mut OrderedBounds,slot:usize,bounds:Rect){
    if let Some(index)=unsafe {
        // SAFETY: The host grants exclusive access to the live index for this slot update.
        index.as_mut()
    }{index.set(slot,bounds);}
}
/// # Safety
/// A non-null `index` must be a live ordered bounds handle exclusively borrowed for removal.
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_remove(index:*mut OrderedBounds,slot:usize){
    if let Some(index)=unsafe {
        // SAFETY: The live index has no competing readers or writers during removal.
        index.as_mut()
    }{index.remove(slot);}
}
/// # Safety
/// A non-null `index` must remain a live, shared ordered bounds handle throughout the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_should_rebuild(index:*const OrderedBounds)->bool{
    // SAFETY: The caller keeps the bounds handle alive and immutable throughout this check.
    unsafe{index.as_ref()}.is_none_or(OrderedBounds::should_rebuild)
}
pub struct OrderedQuery(Vec<usize>);
#[repr(C)]
pub struct OrderedQueryView{indices:*const usize,count:usize}
/// # Safety
/// Keep the index live and immutable. For nonzero `count`, `required` must cover `count`
/// aligned, initialized slot numbers in one allocation, readable and unchanged throughout the
/// call. Release a non-null result once with `canvas_ordered_query_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_bounds_query(index:*const OrderedBounds,bounds:Rect,required:*const usize,count:usize)->*mut OrderedQuery{
    super::guard(std::ptr::null_mut(),||{
        let Some(index)= (unsafe {
            // SAFETY: The caller keeps the shared index stable while the query collects its own
            // list of slots.
            index.as_ref()
        })else{return Ok(std::ptr::null_mut());};
        let Some(required)=(unsafe {
            // SAFETY: The caller supplies count initialized slot numbers for this synchronous
            // query.
            slice(required,count)
        })else{return Ok(std::ptr::null_mut());};
        let mut slots=vec![];index.query(bounds,required,&mut slots);
        Ok(Box::into_raw(Box::new(OrderedQuery(slots))))
    })
}
/// # Safety
/// A non-null `query` must be a live ordered query. Read at most `count` indices and finish
/// before freeing it.
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_query_view(query:*const OrderedQuery)->OrderedQueryView{
    // SAFETY: The live query owns the index vector and the host ends its view before releasing
    // the query.
    unsafe{query.as_ref()}.map_or(OrderedQueryView{indices:std::ptr::null(),count:0},
        |q|OrderedQueryView{indices:q.0.as_ptr(),count:q.0.len()})
}
/// # Safety
/// `query` must be null or the original live handle from `canvas_ordered_bounds_query`. End all
/// borrows first and release the handle only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_ordered_query_free(query:*mut OrderedQuery){
    if !query.is_null(){drop(unsafe {
        // SAFETY: The owner returns the original query Box once after finishing with the
        // indices.
        Box::from_raw(query)
    });}
}

use canvas_render::tiles::{self,CacheKey,RasterTile,RasterPlan,RasterWork,RasterBatches,RasterBatch};
#[repr(C)]
pub struct RasterPlanView{work:*const RasterWork,count:usize,members:*const usize,member_count:usize}
#[repr(C)]
pub struct RasterBatchView{work:*const RasterBatch,count:usize,members:*const usize,member_count:usize}
/// # Safety
/// For nonzero `count`, `objects` must cover `count` aligned, initialized rectangles in one
/// allocation, readable and unchanged throughout the call. Release a non-null result once with
/// `canvas_raster_plan_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_plan(extent:Rect,x:f64,y:f64,objects:*const Rect,count:usize)->*mut RasterPlan{
    super::guard(std::ptr::null_mut(),||{
        let Some(objects)=(unsafe {
            // SAFETY: The host keeps count object rectangles readable until the raster plan has
            // been built.
            slice(objects,count)
        })else{return Ok(std::ptr::null_mut());};
        Ok(tiles::raster_plan(extent,x,y,objects).map_or(std::ptr::null_mut(),|p|Box::into_raw(Box::new(p))))
    })
}
/// # Safety
/// For nonzero `count`, `objects` must cover `count` aligned, initialized rectangles in one
/// allocation, readable and unchanged throughout the call. Release a non-null result once with
/// `canvas_raster_plan_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_prefetch_plan(extent:Rect,x:f64,y:f64,dx:f64,dy:f64,objects:*const Rect,count:usize)->*mut RasterPlan{
    super::guard(std::ptr::null_mut(),||{
        let Some(objects)=(unsafe {
            // SAFETY: The prefetch call borrows count initialized rectangles and retains no
            // pointer to them.
            slice(objects,count)
        })else{return Ok(std::ptr::null_mut());};
        Ok(tiles::prefetch_plan(extent,x,y,dx,dy,objects).map_or(std::ptr::null_mut(),|p|Box::into_raw(Box::new(p))))
    })
}
/// # Safety
/// `plan` must be null or a live raster plan. Read the returned arrays only within their
/// reported lengths and before freeing `plan`.
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_plan_view(plan:*const RasterPlan)->RasterPlanView{
    // SAFETY: The host keeps the plan and its two vectors alive until both borrowed views
    // expire.
    unsafe{plan.as_ref()}.map_or(RasterPlanView{work:std::ptr::null(),count:0,members:std::ptr::null(),member_count:0},|p|RasterPlanView{work:p.work.as_ptr(),count:p.work.len(),members:p.members.as_ptr(),member_count:p.members.len()})
}
/// # Safety
/// Pass null or an original plan from `canvas_raster_plan` or `canvas_raster_prefetch_plan`.
/// End all uses of its views first and release the plan only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_plan_free(plan:*mut RasterPlan){
    if !plan.is_null(){drop(unsafe {
        // SAFETY: Both raster planners return a Box and the caller ends all views before this
        // single release.
        Box::from_raw(plan)
    });}
}
/// # Safety
/// Keep the raster plan live and immutable. For nonzero `count`, `cold` must cover `count`
/// aligned, initialized flag bytes in one allocation, readable and unchanged throughout the
/// call. Release a non-null result once with `canvas_raster_batches_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_batches(plan:*const RasterPlan,cold:*const u8,count:usize)->*mut RasterBatches{
    super::guard(std::ptr::null_mut(),||{
        let Some((plan,cold))=unsafe {
            // SAFETY: The plan remains live and shared during batch formation.
            plan.as_ref()
        }.zip(unsafe {
            // SAFETY: The host supplies count immutable flag bytes for this plan.
            slice(cold,count)
        })else{return Ok(std::ptr::null_mut());};
        Ok(tiles::cold_batches(plan,cold).map_or(std::ptr::null_mut(),|p|Box::into_raw(Box::new(p))))
    })
}
/// # Safety
/// `batches` must be null or a live raster batch handle. Read the returned arrays only within
/// their reported lengths and before freeing `batches`.
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_batches_view(batches:*const RasterBatches)->RasterBatchView{
    // SAFETY: The caller retains the batches while borrowing the work and membership vectors.
    unsafe{batches.as_ref()}.map_or(RasterBatchView{work:std::ptr::null(),count:0,members:std::ptr::null(),member_count:0},|p|RasterBatchView{work:p.work.as_ptr(),count:p.work.len(),members:p.members.as_ptr(),member_count:p.members.len()})
}
/// # Safety
/// `batches` must be null or the original live handle from `canvas_raster_batches`. End all
/// borrows first and release the handle only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_raster_batches_free(batches:*mut RasterBatches){
    if !batches.is_null(){drop(unsafe {
        // SAFETY: The owner returns the original batch Box once after all array views expire.
        Box::from_raw(batches)
    });}
}
/// Native backend resource. Its destructor remains backend-defined; all
/// lifetime transitions are synchronous on the calling cache-owner thread.
pub struct NativeTile{value:*mut std::ffi::c_void,release:unsafe extern "C" fn(*mut std::ffi::c_void),bytes:usize}
impl Drop for NativeTile{fn drop(&mut self){unsafe {
    // SAFETY: Construction transfers the resource and its matching destructor. Only the last
    // owner runs Drop.
    (self.release)(self.value);
}}}
type NativeTileResource=std::rc::Rc<NativeTile>;
use canvas_render::composition::{self,Member,Capability,State,Update};
#[derive(Clone)]
pub(crate) enum NativeEntry{Plain(NativeTileResource),Composed(State<NativeTileResource>)}
impl NativeEntry{
    fn resource(&self)->&NativeTileResource{
        match self{Self::Plain(r)=>r,Self::Composed(s)=>s.resource()}
    }
}
type NativeTileCache=tiles::Cache<NativeEntry>;
#[repr(C)]
#[derive(Clone,Copy)]
pub struct NativeTileKey{x:i64,y:i64,scope:*const u8,scope_len:usize}
/// # Safety
/// A nonempty scope must remain readable and unchanged until the key is copied.
unsafe fn native_tile_key(key:NativeTileKey)->Option<CacheKey>{
    Some(CacheKey{x:key.x,y:key.y,scope:unsafe {
        // SAFETY: The key contract keeps scope_len bytes stable until they have been copied
        // into this key.
        slice(key.scope,key.scope_len)
    }?.to_vec()})
}
#[no_mangle]
pub extern "C" fn canvas_tile_cache_new(budget:usize,side:i32,max_entries:usize)->*mut NativeTileCache{
    super::guard(std::ptr::null_mut(),||Ok(Box::into_raw(Box::new(tiles::Cache::with_limits(budget,side,max_entries)))))
}
/// A snapshot shares immutable native resources; bookkeeping is independent.
///
/// # Safety
/// A non-null `cache` must be live and readable on its owner thread, without concurrent
/// mutation. Keep the clone on the same thread because both caches share reference counts.
/// Release a non-null result once with `canvas_tile_cache_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_clone(cache:*const NativeTileCache)->*mut NativeTileCache{
    super::guard(std::ptr::null_mut(),||Ok(unsafe {
        // SAFETY: The owner lends a live cache on its thread, so cloning its non-atomic
        // resource references is serialized.
        cache.as_ref()
    }.map_or(std::ptr::null_mut(),|c|Box::into_raw(Box::new(c.clone())))))
}
#[repr(C)]
pub struct NativeTileCoord{x:i64,y:i64}
/// Enumerate coordinates in a scope, writing only if capacity suffices.
///
/// # Safety
/// A non-null `cache` must be live and readable on its owner thread, without concurrent
/// mutation. Keep `scope` readable for `scope_len` bytes when nonempty. Pass null for a size
/// query or provide `capacity` aligned, exclusively writable coordinates disjoint from scope
/// and cache storage.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_keys(cache:*const NativeTileCache,scope:*const u8,scope_len:usize,out:*mut NativeTileCoord,capacity:usize)->usize{
    super::guard(0,||{
        let Some(c)=(unsafe {
            // SAFETY: The host holds the cache immutable across both the count and copy passes.
            cache.as_ref()
        })else{return Ok(0);};
        let Some(scope)=(unsafe {
            // SAFETY: The scope filter remains readable for scope_len bytes across both
            // iterations.
            slice(scope,scope_len)
        })else{return Ok(0);};
        let count=c.keys().filter(|k|k.scope==scope).count();
        if count>0&&count<=capacity&&!out.is_null()&&out.is_aligned(){
            for (i,k) in c.keys().filter(|k|k.scope==scope).enumerate(){
                // SAFETY: Both passes use the same filter. Each index is below count and
                // capacity in the separate output array.
                unsafe{out.add(i).write(NativeTileCoord{x:k.x,y:k.y});}
            }
        }
        Ok(count)
    })
}
/// # Safety
/// On the owner thread, pass null or an original live cache from `canvas_tile_cache_new` or
/// `canvas_tile_cache_clone`. End all cache borrows and release the handle once.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_free(cache:*mut NativeTileCache){
    if !cache.is_null(){drop(unsafe {
        // SAFETY: The owner thread reclaims the original cache Box once, after all cache
        // borrows end.
        Box::from_raw(cache)
    });}
}
/// # Safety
/// Use the cache on its owner thread. A non-null `cache` must be live and exclusively
/// accessible. End all borrows of cached values before clearing.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_clear(cache:*mut NativeTileCache){
    if let Some(c)=unsafe {
        // SAFETY: The owner has exclusive cache access and ended borrowed value views before
        // clearing.
        cache.as_mut()
    }{c.clear();}
}
/// # Safety
/// A non-null `cache` must be live and readable on its owner thread, without concurrent
/// mutation.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_bytes(cache:*const NativeTileCache)->usize{
    // SAFETY: The cache owner keeps the handle live while its byte counter is read.
    unsafe{cache.as_ref()}.map_or(0,|c|c.bytes())
}
/// # Safety
/// A non-null `cache` must be live and readable on its owner thread, without concurrent
/// mutation. Keep `key.scope` readable and unchanged for `key.scope_len` bytes when nonempty.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_contains(cache:*const NativeTileCache,key:NativeTileKey)->bool{
    super::guard(false,||Ok(unsafe {
        // SAFETY: The caller borrows the live cache read-only for this lookup.
        cache.as_ref()
    }.zip(unsafe {
        // SAFETY: The host holds the key scope stable until copied for lookup.
        native_tile_key(key)
    }).is_some_and(|(c,k)|c.contains(&k))))
}
/// # Safety
/// Use the cache on its owner thread. A non-null `cache` must be live and exclusively
/// accessible. Keep `key.scope` readable and unchanged for `key.scope_len` bytes when nonempty.
/// The returned value is borrowed. Finish reading it before the next mutation or release of the
/// cache.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_get(cache:*mut NativeTileCache,key:NativeTileKey)->*const std::ffi::c_void{
    super::guard(std::ptr::null(),||{
        let Some((c,k))=unsafe {
            // SAFETY: The owner grants exclusive access to update recency.
            cache.as_mut()
        }.zip(unsafe {
            // SAFETY: The borrowed scope is valid through the key copy.
            native_tile_key(key)
        })else{return Ok(std::ptr::null());};
        Ok(c.get(&k).map_or(std::ptr::null(),|v|v.resource().value.cast_const()))
    })
}
/// Takes ownership of value even when the cache declines the insertion.
/// release must be a nonthrowing native destructor.
///
/// # Safety
/// Use the cache on its owner thread. A non-null `cache` must be live and exclusively
/// accessible. Keep `key.scope` readable and unchanged for `key.scope_len` bytes when nonempty.
/// Transfer sole ownership of any non-null `value`. Its matching `release` must remain callable
/// until the final reference drops and must never reenter this cache.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_put(cache:*mut NativeTileCache,key:NativeTileKey,value:*mut std::ffi::c_void,bytes:usize,release:unsafe extern "C" fn(*mut std::ffi::c_void)){
    if value.is_null(){return;}
    let value=NativeEntry::Plain(std::rc::Rc::new(NativeTile{value,release,bytes}));
    super::guard((),||{
        if let Some((c,k))=unsafe {
            // SAFETY: Insertion has exclusive cache access on the owner thread.
            cache.as_mut()
        }.zip(unsafe {
            // SAFETY: The host keeps the insertion scope readable until copied.
            native_tile_key(key)
        }){c.put(k,value,bytes);}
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
        // SAFETY: The backend is local to acquire. Its non-unwinding factory accepts this
        // context synchronously without reentry.
        let created=unsafe{(self.create)(self.context)};
        if created.value.is_null(){return Err(());}
        self.bytes=created.bytes;
        Ok(NativeEntry::Plain(std::rc::Rc::new(NativeTile{value:created.value,release:self.release,bytes:created.bytes})))
    }
    fn memory_cost(&self,_:&Self::Resource)->usize{self.bytes}
}
/// Synchronous resource creation on cache miss. The lease keeps even an
/// oversized (uncached) resource alive until the adapter releases it.
///
/// # Safety
/// Use the cache on its owner thread. A non-null `cache` must be live and exclusively
/// accessible. Keep `key.scope` readable and unchanged for `key.scope_len` bytes when nonempty.
/// The callback must accept `context` for this synchronous call and transfer ownership of each
/// non-null result. Keep `release` valid until the last cache or lease drops the resource.
/// Neither callback may unwind or reenter the cache. A non-null `hit` must be a separate
/// writable bool slot. Release a non-null result once with `canvas_tile_lease_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_acquire(cache:*mut NativeTileCache,key:NativeTileKey,context:*mut std::ffi::c_void,create:CreateTile,release:unsafe extern "C" fn(*mut std::ffi::c_void),hit:*mut bool)->*mut NativeTileResource{
    super::guard(std::ptr::null_mut(),||{
        let Some((c,k))=unsafe {
            // SAFETY: The owner grants exclusive cache access even during creation.
            cache.as_mut()
        }.zip(unsafe {
            // SAFETY: The acquisition key owns a copy of the caller’s live scope.
            native_tile_key(key)
        })else{return Ok(std::ptr::null_mut());};
        let mut backend=NativeBackend{context,create,release,bytes:0};
        let Ok((resource,was_hit))=c.acquire(k,&mut backend)else{return Ok(std::ptr::null_mut());};
        if !hit.is_null() {
            // SAFETY: The caller grants a separate writable bool slot for the hit flag.
            unsafe { hit.write(was_hit) };
        }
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
        // SAFETY: The live base pins the prefix. The synchronous callback borrows it and
        // processes only this member suffix.
        let created=unsafe{(self.compose)(self.context,prefix,self.count-members.len(),members.len())};
        if created.value.is_null(){return Err(());}
        Ok(std::rc::Rc::new(NativeTile{value:created.value,release:self.release,bytes:created.bytes}))
    }
    fn memory_cost(&self,r:&Self::Resource)->usize{r.bytes}
}
/// The key names a stable composition domain and resolution. The callback
/// receives a borrowed immutable prefix (or null for replay) and a range of
/// new members. Failure retains the published tile. The update code is
/// 0 for reuse, 1 for append and 2 for replay.
///
/// # Safety
/// Use the cache on its owner thread. A non-null `cache` must be live and exclusively
/// accessible. Keep `key.scope` readable and unchanged for `key.scope_len` bytes when nonempty.
/// For nonzero `count`, `members` must cover `count` aligned, initialized member records in one
/// allocation, readable and unchanged throughout the call. The callback must accept `context`
/// for this synchronous call and transfer ownership of each non-null result. Keep `release`
/// valid until the last cache or lease drops the resource. Neither callback may unwind or
/// reenter the cache. Borrow the prefix read-only during composition. A non-null `kind` must point to
/// a separate writable byte. Release a non-null result once with `canvas_tile_lease_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_compose(
    cache:*mut NativeTileCache,key:NativeTileKey,members:*const Member,count:usize,append:bool,
    context:*mut std::ffi::c_void,compose:ComposeTile,release:unsafe extern "C" fn(*mut std::ffi::c_void),kind:*mut u8
)->*mut NativeTileResource{
    super::guard(std::ptr::null_mut(),||{
        let Some((c,k))=unsafe {
            // SAFETY: The owner serializes cache access, including the composition callback.
            cache.as_mut()
        }.zip(unsafe {
            // SAFETY: The scoped key is copied while its bytes are still borrowed.
            native_tile_key(key)
        })else{return Ok(std::ptr::null_mut());};
        let Some(members)=(unsafe {
            // SAFETY: The host holds count initialized member records immutable throughout
            // planning and composition.
            slice(members,count)
        })else{return Ok(std::ptr::null_mut());};
        let previous=match c.get(&k){Some(NativeEntry::Composed(s))=>Some(s),_=>None};
        let mut backend=NativeComposition{context,compose,release,count,
            capability:if append{Capability::OrderedAppend}else{Capability::ReplayOnly}};
        let Ok((state,plan,bytes))=composition::prepare(previous,members.into(),&mut backend)else{return Ok(std::ptr::null_mut());};
        let resource=state.resource().clone();
        let code=match plan{Update::Reuse=>0,Update::Append(_)=>1,Update::Replay(_)=>2};
        if code!=0{c.put(k,NativeEntry::Composed(state),bytes);}
        if !kind.is_null() {
            // SAFETY: The caller grants a separate writable byte for the update code.
            unsafe { kind.write(code) };
        }
        Ok(Box::into_raw(Box::new(resource)))
    })
}
/// # Safety
/// Use a live lease on its owner thread. The returned resource is read-only and borrowed until
/// the lease is freed.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_lease_value(lease:*const NativeTileResource)->*const std::ffi::c_void{
    // SAFETY: The owner keeps the lease and its resource alive until the returned value borrow
    // ends.
    unsafe{lease.as_ref()}.map_or(std::ptr::null(),|v|v.value.cast_const())
}
/// # Safety
/// On the owner thread, pass null or an original lease from `canvas_tile_cache_acquire` or
/// `canvas_tile_cache_compose`. End all value borrows first and release the lease only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_lease_free(lease:*mut NativeTileResource){
    if !lease.is_null(){drop(unsafe {
        // SAFETY: The owner thread returns this boxed lease once after all value borrows end.
        Box::from_raw(lease)
    });}
}
/// # Safety
/// Use the cache on its owner thread. A non-null `cache` must be live and exclusively
/// accessible. Keep `key.scope` readable and unchanged for `key.scope_len` bytes when nonempty.
/// End all borrows of the entry before removing it.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_remove(cache:*mut NativeTileCache,key:NativeTileKey){
    super::guard((),||{
        if let Some((c,k))=unsafe {
            // SAFETY: Removal has exclusive cache access after entry borrows end.
            cache.as_mut()
        }.zip(unsafe {
            // SAFETY: The scope bytes are stable through the lookup key copy.
            native_tile_key(key)
        }){c.remove(&k);}
        Ok(())
    });
}
/// # Safety
/// Use the cache on its owner thread. A non-null `cache` must be live and exclusively
/// accessible. Both inputs must be disjoint from mutable cache storage. Keep `scope` readable
/// for `scope_len` bytes when nonempty. For nonzero `count`, `damage` must cover `count`
/// aligned, initialized rectangles in one allocation, readable and unchanged throughout the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_tile_cache_invalidate(cache:*mut NativeTileCache,scope:*const u8,scope_len:usize,damage:*const Rect,count:usize)->usize{
    super::guard(0,||{
        let Some(c)=(unsafe {
            // SAFETY: Invalidation runs with exclusive cache access on the owner thread.
            cache.as_mut()
        })else{return Ok(0);};
        let Some(scope)=(unsafe {
            // SAFETY: The caller lends scope_len stable bytes disjoint from the cache being
            // invalidated.
            slice(scope,scope_len)
        })else{return Ok(0);};
        let Some(damage)=(unsafe {
            // SAFETY: The caller lends count initialized damage rectangles disjoint from the
            // mutable cache.
            slice(damage,count)
        })else{return Ok(0);};
        Ok(c.invalidate(scope,damage))
    })
}
/// Returns required record count, writing only when capacity is sufficient.
///
/// # Safety
/// Pass null for a size query or provide `capacity` aligned raster tile slots in a single
/// exclusively writable allocation.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_complete_tiles(x:i64,y:i64,w:i32,h:i32,out:*mut RasterTile,capacity:usize)->usize{
    super::guard(0,||{
        let Some(tiles)=tiles::complete(x,y,w,h)else{return Ok(0);};
        if tiles.len()<=capacity&&!tiles.is_empty()&&!out.is_null()&&out.is_aligned(){
            // SAFETY: The capacity check covers every owned tile and the caller grants separate
            // writable output slots.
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
/// out must hold out_len initialized bytes, exclusively writable and disjoint from the inputs.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_coverage(tile:Tile,triangles:*const Triangle,count:usize,indices:*const usize,index_count:usize,out:*mut u8,out_len:usize)->bool{
    super::guard(false,||{
        let Some(triangles)=(unsafe {
            // SAFETY: The host keeps count initialized triangles readable and separate from the
            // output tile.
            slice(triangles,count)
        })else{return Ok(false);};
        let Some(indices)=(unsafe {
            // SAFETY: The caller lends index_count initialized indices. Rasterization checks
            // each index before use.
            slice(indices,index_count)
        })else{return Ok(false);};
        if out.is_null()||out_len==0||out_len>128*128{return Ok(false);}
        // SAFETY: The bounded, non-null tile has out_len initialized bytes exclusively borrowed
        // apart from both inputs.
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
        unsafe extern "C" fn release(p:*mut std::ffi::c_void){drop(unsafe {
            // SAFETY: Only the fixture factory supplies these boxed Resources and the final
            // owner releases each once.
            Box::from_raw(p.cast::<Resource>())
        });}
        let drops=std::sync::Arc::new(AtomicUsize::new(0));
        let new=||Box::into_raw(Box::new(Resource(drops.clone()))).cast();
        let key=|x|NativeTileKey{x,y:0,scope:std::ptr::null(),scope_len:0};
        // SAFETY: Each insertion transfers a fresh Box with a matching destructor. Empty scopes
        // need no storage and the cache is freed once.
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
        unsafe extern "C" fn release(p:*mut std::ffi::c_void){drop(unsafe {
            // SAFETY: The composition callback returns boxed member vectors and the final owner
            // releases each exactly once.
            Box::from_raw(p.cast::<Vec<Member>>())
        });}
        unsafe extern "C" fn compose(context:*mut std::ffi::c_void,base:*const std::ffi::c_void,first:usize,count:usize)->NativeTileCreated{
            // SAFETY: The synchronous test caller lends one exclusive Work context. Its member
            // buffer stays read-only.
            let w=unsafe{&mut *context.cast::<Work>()};
            w.counts.push(count);
            if w.fail{return NativeTileCreated{value:std::ptr::null_mut(),bytes:0};}
            // SAFETY: A non-null prefix is a boxed member vector retained by the cache while we
            // copy it.
            let mut result=unsafe{base.cast::<Vec<Member>>().as_ref()}.cloned().unwrap_or_default();
            result.extend_from_slice(&w.members[first..first+count]);
            let bytes=result.len()*std::mem::size_of::<Member>();
            NativeTileCreated{value:Box::into_raw(Box::new(result)).cast(),bytes}
        }
        let mut w=Work{members:vec![Member{id:1,revision:0}],counts:vec![],fail:false};
        let key=NativeTileKey{x:0,y:0,scope:std::ptr::null(),scope_len:0};
        // SAFETY: The local Work outlives each callback. Members stay fixed during it, kind is
        // separate and each lease pins its borrowed vector until release.
        unsafe{
            let c=canvas_tile_cache_new(4096,256,1);
            let run=|w:&mut Work,kind:*mut u8|{
                canvas_tile_cache_compose(c,key,w.members.as_ptr(),w.members.len(),true,
                    (w as *mut Work).cast(),compose,release,kind)
            };
            let mut first_kind = std::mem::MaybeUninit::uninit();
            let a = run(&mut w, first_kind.as_mut_ptr());
            assert!(!a.is_null());
            // A non-null lease guarantees that composition wrote the update code.
            let mut kind = first_kind.assume_init();
            assert_eq!(kind, 2);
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
    fn raster_batches_own_their_views_independently_of_the_plan() {
        let extent = Rect { left: 0., top: 0., right: 12., bottom: 12. };
        // SAFETY: Each input supplies its exact length. Views are read only inside
        // their owner's lifetime and both handles are released exactly once.
        unsafe {
            let plan = canvas_raster_plan(extent, 0., 0., &extent, 1);
            assert!(!plan.is_null());
            let view = canvas_raster_plan_view(plan);
            assert_eq!((view.count, view.member_count), (1, 1));
            assert_eq!((*view.work).member_count, 1);
            assert_eq!(*view.members, 0);

            // An empty mask cannot describe the one tile and leaves the plan usable.
            assert!(canvas_raster_batches(plan, std::ptr::null(), 0).is_null());
            let batches = canvas_raster_batches(plan, &1u8, 1);
            assert!(!batches.is_null());
            canvas_raster_plan_free(plan);

            let batch = canvas_raster_batches_view(batches);
            assert_eq!((batch.count, batch.member_count), (1, 1));
            assert_eq!((*batch.work).member_count, 1);
            assert_eq!(*batch.members, 0);
            canvas_raster_batches_free(batches);
        }
    }

    #[test]
    fn native_outputs_initialize_caller_storage() {
        use std::mem::MaybeUninit;

        let old = Ribbon::prepare(&[10., 10., 10., 30., 1., 60., 10., 60., 30., 1.], None, 0).unwrap();
        let new = Ribbon::prepare_tail(&[80., 10., 80., 30., 1.], Some(&old), 2).unwrap();
        let mut sections = MaybeUninit::uninit();
        let mut vertices = MaybeUninit::uninit();
        let mut bounds = MaybeUninit::uninit();
        // SAFETY: The ribbons are live and each output owns a separate aligned slot.
        // Count calls always initialize their slots. Read bounds only on success.
        unsafe {
            canvas_ribbon_sections(&new, sections.as_mut_ptr());
            assert_eq!(sections.assume_init(), 3);
            canvas_textured_vertices(std::ptr::null(), vertices.as_mut_ptr());
            assert_eq!(vertices.assume_init(), 0);
            assert!(canvas_ribbon_changed_bounds(&new, &old, 2, bounds.as_mut_ptr()));
            let mut rect = bounds.assume_init();
            assert_eq!(rect.right, 80.);
            assert!(!canvas_ribbon_changed_bounds(&new, &old, 0, &mut rect));
            assert_eq!(rect.right, 80.);
            assert!(!canvas_ribbon_changed_bounds(&new, &old, 2, std::ptr::null_mut()));
        }
    }

    #[test]
    fn native_cache_initializes_hit_on_miss_and_reuse() {
        use std::{ffi::c_void, mem::MaybeUninit, ptr};

        unsafe extern "C" fn create(_: *mut c_void) -> NativeTileCreated {
            NativeTileCreated { value: Box::into_raw(Box::new(1u8)).cast(), bytes: 1 }
        }
        unsafe extern "C" fn release(value: *mut c_void) {
            // SAFETY: The last owner returns the boxed byte from create exactly once.
            unsafe { drop(Box::from_raw(value.cast::<u8>())) };
        }

        let cache = canvas_tile_cache_new(8, 128, 1);
        assert!(!cache.is_null());
        let key = NativeTileKey { x: 0, y: 0, scope: ptr::null(), scope_len: 0 };
        // SAFETY: This thread owns the cache and leases. The factory ignores its context,
        // matches release and uses no scope bytes. Successful calls initialize hit.
        unsafe {
            for expected in [false, true] {
                let mut hit = MaybeUninit::uninit();
                let lease = canvas_tile_cache_acquire(
                    cache, key, ptr::null_mut(), create, release, hit.as_mut_ptr(),
                );
                assert!(!lease.is_null());
                assert_eq!(hit.assume_init(), expected);
                canvas_tile_lease_free(lease);
            }
            canvas_tile_cache_free(cache);
        }
    }

    #[test]
    fn native_calls_match_safe_render_api(){
        let rect=Rect{left:1.,top:2.,right:8.,bottom:12.};
        // SAFETY: The stack rectangle is initialized and borrowed for exactly one record.
        let actual=unsafe{canvas_render_damage(&rect,1,true,640.,480.,4.)};
        assert_eq!(actual,damage::frame_damage(&[rect],true,640.,480.,4.));
        assert!(unsafe {
            // SAFETY: The adapter rejects a nonempty null rectangle buffer before attempting a
            // read.
            canvas_render_damage(std::ptr::null(),1,true,640.,480.,4.)
        }.full);
        assert_eq!(canvas_render_image_level(2048,2048,100.,100.),3);
        let tile=Tile{x:0,y:0,width:2,height:2};
        let t=Triangle{vertices:[
            coverage::Vertex{x:0.,y:0.,alpha:0.5},
            coverage::Vertex{x:2.,y:0.,alpha:0.5},
            coverage::Vertex{x:0.,y:2.,alpha:0.5}
        ],left:0,top:0,right:2,bottom:2,area:4.};
        let mut actual=[0u8;4];let mut expected=[0u8;4];
        assert!(coverage::rasterize(tile,&[t],&[0],&mut expected));
        assert!(unsafe {
            // SAFETY: Both single-element inputs live through the call and the separate tile
            // array supplies its exact length.
            canvas_render_coverage(tile,&t,1,&0usize,1,actual.as_mut_ptr(),actual.len())
        });
        assert_eq!(actual,expected);
        assert!(!unsafe {
            // SAFETY: The invalid index is data in a valid one-element array. The triangle and
            // writable tile are separate.
            canvas_render_coverage(tile,&t,1,&1usize,1,actual.as_mut_ptr(),actual.len())
        });
    }
}

use canvas_render::{ribbon::{Ribbon,Section},plan::{self,Affine,CoveragePlan,TileKey,TileWork}};

/// # Safety
/// prior is null or a live Ribbon handle. values is a readable suffix.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_prepare(prior:*const Ribbon,keep:usize,values:*const f64,count:usize)->*mut Ribbon{
    super::guard(std::ptr::null_mut(),||{
        let Some(values)=(unsafe {
            // SAFETY: The host holds count initialized suffix values until preparation copies
            // them.
            slice(values,count)
        })else{return Ok(std::ptr::null_mut());};
        Ok(Ribbon::prepare_tail(values,unsafe {
            // SAFETY: A non-null prior ribbon is retained and read-only during tail
            // preparation.
            prior.as_ref()
        },keep).map_or(std::ptr::null_mut(),|r|Box::into_raw(Box::new(r))))
    })
}
/// # Safety
/// ribbon is null or an unfreed handle from canvas_ribbon_prepare.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_free(ribbon:*mut Ribbon){
    if !ribbon.is_null(){drop(unsafe {
        // SAFETY: The original prepared ribbon Box is returned once after its section views
        // expire.
        Box::from_raw(ribbon)
    });}
}
/// # Safety
/// A non-null ribbon must remain live until the returned sections are no longer used.
/// A non-null count must be aligned, writable and disjoint from the ribbon.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_sections(ribbon:*const Ribbon,count:*mut usize)->*const Section{
    // SAFETY: The retained ribbon owns its sections until the caller finishes reading the view.
    let sections=unsafe{ribbon.as_ref()}.map_or(&[][..],Ribbon::sections);
    if !count.is_null() {
        // SAFETY: The aligned count slot is writable and separate from the ribbon.
        unsafe { count.write(sections.len()) };
    }
    sections.as_ptr()
}
/// # Safety
/// ribbon is null or a live handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_uniform(ribbon:*const Ribbon)->bool{
    // SAFETY: The live ribbon is borrowed only to read its alpha classification.
    unsafe{ribbon.as_ref()}.is_none_or(Ribbon::uniform_alpha)
}
/// # Safety
/// ribbon is null or a live handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_contour_safe(ribbon:*const Ribbon)->bool{
    // SAFETY: The owner retains the immutable ribbon during this contour check.
    unsafe{ribbon.as_ref()}.is_none_or(Ribbon::contour_safe)
}
/// # Safety
/// Both handles must be live. A non-null output must be an aligned writable rectangle
/// separate from both ribbons. A false result leaves the output untouched.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_changed_bounds(ribbon:*const Ribbon,prior:*const Ribbon,keep:usize,out:*mut Rect)->bool{
    if out.is_null() {
        return false;
    }
    // SAFETY: The caller retains both ribbons read-only throughout the comparison.
    let ribbons = unsafe { (ribbon.as_ref(), prior.as_ref()) };
    let (Some(r), Some(p)) = ribbons else {
        return false;
    };
    let Some(bounds) = r.changed_bounds(p, keep) else {
        return false;
    };
    // SAFETY: The caller provides a separate aligned slot. It may be uninitialized.
    unsafe { out.write(bounds) };
    true
}
/// # Safety
/// The geometry handle and all input arrays must be readable for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_plan(ribbon:*const Ribbon,transform:Affine,width:i32,height:i32,dirty:*const Tile,dirty_count:usize,cached:*const TileKey,cached_count:usize,tight:bool,cull:bool)->*mut CoveragePlan{
    super::guard(std::ptr::null_mut(),||{
        let (Some(r),Some(dirty),Some(cached))=(unsafe {
            // SAFETY: The host holds the ribbon live while planning.
            ribbon.as_ref()
        },unsafe {
            // SAFETY: The dirty list has dirty_count stable tile records.
            slice(dirty,dirty_count)
        },unsafe {
            // SAFETY: The cache list has cached_count stable tile keys.
            slice(cached,cached_count)
        })else{return Ok(std::ptr::null_mut());};
        Ok(Box::into_raw(Box::new(plan::ribbon_plan(r,transform,width,height,dirty,cached,tight,cull))))
    })
}
/// # Safety
/// The mapped section and dirty arrays must be readable for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_ribbon_mapped_plan(sections:*const Section,count:usize,width:i32,height:i32,dirty:*const Tile,dirty_count:usize,tight:bool)->*mut CoveragePlan{
    super::guard(std::ptr::null_mut(),||{
        let (Some(sections),Some(dirty))=(unsafe {
            // SAFETY: The host supplies count initialized mapped sections.
            slice(sections,count)
        },unsafe {
            // SAFETY: The dirty list is readable for dirty_count tiles during planning.
            slice(dirty,dirty_count)
        })else{return Ok(std::ptr::null_mut());};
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
    if let Some(p)=unsafe {
        // SAFETY: The retained coverage plan owns all three read-only arrays until the host
        // ends their views.
        plan.as_ref()
    }{
        PlanView{triangles:p.triangles.as_ptr(),triangle_count:p.triangles.len(),indices:p.indices.as_ptr(),index_count:p.indices.len(),tiles:p.tiles.as_ptr(),tile_count:p.tiles.len()}
    }else{PlanView{triangles:std::ptr::null(),triangle_count:0,indices:std::ptr::null(),index_count:0,tiles:std::ptr::null(),tile_count:0}}
}
/// # Safety
/// plan is null or an unfreed handle from a plan constructor.
#[no_mangle]
pub unsafe extern "C" fn canvas_coverage_plan_free(plan:*mut CoveragePlan){
    if !plan.is_null(){drop(unsafe {
        // SAFETY: The owner returns the original coverage plan Box once after its three views
        // expire.
        Box::from_raw(plan)
    });}
}

use canvas_render::geometry::{Geometry,Kind};
/// # Safety
/// prior must be null or a live geometry handle; tail is readable.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_geometry_prepare(kind:u32,prior:*const Geometry,keep:usize,tail:*const f64,count:usize)->*mut Geometry{
    super::guard(std::ptr::null_mut(),||{
        let kind=match kind{0=>Kind::Commands,1=>Kind::Points,_=>return Ok(std::ptr::null_mut())};
        let Some(tail)=(unsafe {
            // SAFETY: The host supplies count initialized tail values through the synchronous
            // preparation.
            slice(tail,count)
        })else{return Ok(std::ptr::null_mut());};
        Ok(Geometry::prepare(kind,unsafe {
            // SAFETY: A non-null prior geometry remains live and shared while the prefix is
            // reused.
            prior.as_ref()
        },keep,tail).map_or(std::ptr::null_mut(),|g|Box::into_raw(Box::new(g))))
    })
}
/// # Safety
/// geometry must be null or a live unfreed handle.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_geometry_free(geometry:*mut Geometry){
    if !geometry.is_null(){drop(unsafe {
        // SAFETY: The owner returns the original geometry Box once after all value views
        // expire.
        Box::from_raw(geometry)
    });}
}
#[repr(C)]
pub struct GeometryView{values:*const f64,count:usize}
/// # Safety
/// geometry must be null or live; the view expires when it is freed.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_geometry_view(geometry:*const Geometry)->GeometryView{
    if let Some(g)=unsafe {
        // SAFETY: The caller keeps the geometry alive and immutable until the borrowed values
        // are no longer used.
        geometry.as_ref()
    }{GeometryView{values:g.values().as_ptr(),count:g.values().len()}}
    else{GeometryView{values:std::ptr::null(),count:0}}
}
#[repr(C)]
pub struct PointSpan{start:usize,count:usize}
/// # Safety
/// geometry must be null or live.
#[no_mangle]
pub unsafe extern "C" fn canvas_render_visible_points(geometry:*const Geometry,query:Rect)->PointSpan{
    let (start,count)=unsafe {
        // SAFETY: The retained geometry is only read to compute a span of indices.
        geometry.as_ref()
    }.map_or((0,0),|g|g.visible_points(query));
    PointSpan{start,count}
}

use canvas_render::textured::Vertex as TexturedVertex;
/// Experimental adapter: input is a serialized plugin ink payload; the
/// returned immutable mesh owns its vertices until released.
///
/// # Safety
/// `payload` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call. Release a non-null result once with `canvas_textured_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_mesh(payload:*const std::os::raw::c_char)->*mut Vec<TexturedVertex>{
    super::guard(std::ptr::null_mut(),||{
        if payload.is_null(){return Ok(std::ptr::null_mut());}
        let payload:serde_json::Value=serde_json::from_slice(unsafe {
            // SAFETY: The non-null payload is NUL-terminated and held stable by the host while
            // the JSON is parsed.
            std::ffi::CStr::from_ptr(payload)
        }.to_bytes())?;
        Ok(canvas_ink::textured_contact_mesh(1,&payload)?.map_or(std::ptr::null_mut(),|v|Box::into_raw(Box::new(v))))
    })
}
/// # Safety
/// A non-null `mesh` must be a live textured mesh. A non-null `count` must be an aligned,
/// separate writable usize slot. Read only the reported vertices and finish before freeing the
/// mesh.
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_vertices(mesh:*const Vec<TexturedVertex>,count:*mut usize)->*const TexturedVertex{
    // SAFETY: The host retains the mesh and its vertex vector until the borrowed view expires.
    let vertices=unsafe{mesh.as_ref()}.map_or(&[][..],|v|v.as_slice());
    if !count.is_null() {
        // SAFETY: The aligned count slot is writable and disjoint from the mesh.
        unsafe { count.write(vertices.len()) };
    }
    vertices.as_ptr()
}
/// # Safety
/// `mesh` must be null or the original live handle from `canvas_textured_mesh`. End all borrows
/// first and release the handle only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_textured_free(mesh:*mut Vec<TexturedVertex>){
    if !mesh.is_null(){drop(unsafe {
        // SAFETY: The owner returns the original mesh Box once after finishing with the
        // vertices.
        Box::from_raw(mesh)
    });}
}

/// Shared immutable compact contacts and their canonical native mesh.
/// CPU and GPU consume the same evaluated material and geometry records.
pub struct NativeContactChunk{
    contacts:Vec<canvas_render::textured::Contact>,
    mesh:canvas_render::textured::IndexedMesh,
}
/// Expand a bounded compact contact chunk into immutable vertex geometry.
/// The Qt adapter never reconstructs plugin behavior.
///
/// # Safety
/// For nonzero `count`, `values` must cover `count` aligned, initialized doubles in one
/// allocation, readable and unchanged throughout the call. Release a non-null result once with
/// `canvas_contact_chunk_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_contact_chunk(values:*const f64,count:usize)->*mut NativeContactChunk{
    use canvas_render::textured::{self,Contact};
    super::guard(std::ptr::null_mut(),||{
        if count>Contact::CHUNK*Contact::WIRE_STRIDE||count%Contact::WIRE_STRIDE!=0{return Ok(std::ptr::null_mut());}
        let Some(values)=(unsafe {
            // SAFETY: The bounded wire input has count initialized doubles that remain readable
            // through decoding.
            slice(values,count)
        })else{return Ok(std::ptr::null_mut());};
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
    if let Some(m)=unsafe {
        // SAFETY: The caller retains the chunk throughout use of the borrowed vertex and index
        // arrays.
        mesh.as_ref()
    }.map(|chunk|&chunk.mesh){
        ContactChunkView{vertices:m.vertices.as_ptr(),vertex_count:m.vertices.len(),indices:m.indices.as_ptr(),index_count:m.indices.len()}
    }else{ContactChunkView{vertices:std::ptr::null(),vertex_count:0,indices:std::ptr::null(),index_count:0}}
}
/// # Safety
/// Mesh is null or an unfreed handle from canvas_contact_chunk.
#[no_mangle]
pub unsafe extern "C" fn canvas_contact_chunk_free(mesh:*mut NativeContactChunk){
    if !mesh.is_null(){drop(unsafe {
        // SAFETY: The original contact chunk Box is returned once after both mesh views expire.
        Box::from_raw(mesh)
    });}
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
        let Some(values)=(unsafe {
            // SAFETY: The host lends count initialized wire values until the contacts have been
            // decoded.
            slice(values,count)
        })else{return Ok(false);};
        // Bounded chunk allocation: no allocation per dab or full stroke.
        let mut contacts=Vec::with_capacity(count/Contact::WIRE_STRIDE);
        for record in values.chunks_exact(Contact::WIRE_STRIDE){
            let Some(contact)=Contact::from_wire(record)else{return Ok(false);};
            contacts.push(contact);
        }
        let pixels=if pixel_count==0{&mut [][..]}else{unsafe {
            // SAFETY: Size and alignment were checked. The host lends pixel_count initialized
            // pixels exclusively, separate from the wire input.
            std::slice::from_raw_parts_mut(rgba,pixel_count)
        }};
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
        let Some(chunk)=(unsafe {
            // SAFETY: The caller holds the immutable chunk alive throughout painting.
            chunk.as_ref()
        })else{return Ok(false);};
        let pixels=if pixel_count==0{&mut [][..]}else{unsafe {
            // SAFETY: The checked dimensions cover pixel_count initialized pixels, exclusively
            // writable and separate from the retained chunk.
            std::slice::from_raw_parts_mut(rgba,pixel_count)
        }};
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
        // SAFETY: The wire vector and separate initialized 8 by 8 tiles stay live. The chunk is
        // released once and invalid sizes or null are rejected before writes.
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
        // SAFETY: The wire vector supplies its own length. Each view is read only while its own
        // chunk is live and each handle is freed once.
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
