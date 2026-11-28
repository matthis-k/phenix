//! Exact four-sample maximum-opacity coverage. A ribbon is composited
//! once, including folds and overlapping triangles. Separate ribbons
//! still use source-over in the presentation backend.
use std::cell::RefCell;
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct Vertex{pub x:f64,pub y:f64,pub alpha:f64}
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct Triangle{
    pub vertices:[Vertex;3],
    pub left:i32,pub top:i32,pub right:i32,pub bottom:i32,
    pub area:f64,
}
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct Tile{pub x:i32,pub y:i32,pub width:i32,pub height:i32}
thread_local!{static SCRATCH:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};}
fn cross(ax:f64,ay:f64,bx:f64,by:f64)->f64{ax*by-ay*bx}
/// Output is one alpha byte per pixel, row-major. Bounds are half-open.
/// The adapter supplies device-space triangles and original bin order.
pub fn rasterize(tile:Tile,triangles:&[Triangle],indices:&[usize],out:&mut [u8])->bool{
    let Tile{x,y,width,height}=tile;
    if !(1..=128).contains(&width)||!(1..=128).contains(&height)||x.checked_add(width).is_none()||y.checked_add(height).is_none(){return false;}
    let w=width as usize;let h=height as usize;
    if out.len()!=w*h||indices.iter().any(|&i|i>=triangles.len()){return false;}
    SCRATCH.with(|scratch|{
        let mut coverage=scratch.borrow_mut();
        coverage.resize(w*h*4,0);coverage.fill(0);
        for &index in indices{
            let tri=&triangles[index];
            if !tri.area.is_finite()||tri.area.abs()<1e-9{continue;}
            let [a,b,c]=tri.vertices;
            for py in y.max(tri.top)..(y+height).min(tri.bottom){
                for px in x.max(tri.left)..(x+width).min(tri.right){
                    let pixel=((py-y) as usize*w+(px-x) as usize)*4;
                    let mut i=0;
                    for sy in [0.25,0.75]{for sx in [0.25,0.75]{
                        let qx=px as f64+sx-a.x;let qy=py as f64+sy-a.y;
                        let wb=cross(qx,qy,c.x-a.x,c.y-a.y)/tri.area;
                        let wc=cross(b.x-a.x,b.y-a.y,qx,qy)/tri.area;
                        let wa=1.-wb-wc;
                        if wa>=-1e-8&&wb>=-1e-8&&wc>=-1e-8{
                            let alpha=(255.*(wa*a.alpha+wb*b.alpha+wc*c.alpha).clamp(0.,1.)).round() as u8;
                            coverage[pixel+i]=coverage[pixel+i].max(alpha);
                        }
                        i+=1;
                    }}
                }
            }
        }
        for (pixel,samples) in out.iter_mut().zip(coverage.chunks_exact(4)){
            *pixel=((samples.iter().map(|&a|a as u16).sum::<u16>()+2)/4) as u8;
        }
    });
    true
}
#[cfg(test)]
mod tests{
    use super::*;
    fn tri(alpha:f64)->Triangle{
        Triangle{vertices:[Vertex{x:0.,y:0.,alpha},Vertex{x:4.,y:0.,alpha},Vertex{x:0.,y:4.,alpha}],left:0,top:0,right:4,bottom:4,area:16.}
    }
    #[test]fn overlap_is_maximum_not_accumulation(){
        let tile=Tile{x:0,y:0,width:4,height:4};
        let mut single=[0;16];let mut overlap=[0;16];
        assert!(rasterize(tile,&[tri(0.5)],&[0],&mut single));
        assert!(rasterize(tile,&[tri(0.2),tri(0.5),tri(0.5)],&[0,1,2],&mut overlap));
        assert_eq!(single,overlap);assert_eq!(single[0],128);assert_eq!(single[15],0);
        assert!(!rasterize(tile,&[],&[0],&mut overlap));
    }
}
