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
