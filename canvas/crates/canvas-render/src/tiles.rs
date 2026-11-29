//! Document-anchored raster tiles on a physical-pixel lattice at one
//! raster scale. Native adapters own images/textures and eviction.
use crate::damage::Rect;
pub const SIDE:i32=256;
pub const GUTTER:i32=4;
pub const MAX_TILES:usize=256;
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
    #[test]fn invalid_or_excessive_work_falls_back(){
        let r=Rect{left:0.,top:0.,right:100000.,bottom:100000.};
        assert!(visible(r,0.,0.).is_none());
        assert!(visible(Rect::default(),f64::NAN,0.).is_none());
        assert!(visible(Rect::default(),0.,0.).unwrap().is_empty());
    }
}
