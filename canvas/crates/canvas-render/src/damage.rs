//! Conservative logical-surface damage. Unknown geometry is a full redraw.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Rect {
    pub left: f64, pub top: f64, pub right: f64, pub bottom: f64,
}
impl Rect {
    pub fn valid(self) -> bool {
        [self.left,self.top,self.right,self.bottom].iter().all(|v| v.is_finite())
            && self.left <= self.right && self.top <= self.bottom
    }
    pub fn union(self, other: Self) -> Self {
        Self { left:self.left.min(other.left), top:self.top.min(other.top),
            right:self.right.max(other.right), bottom:self.bottom.max(other.bottom) }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Pixels {
    pub x:i32,pub y:i32,pub width:i32,pub height:i32,pub full:bool,
}
pub fn frame_damage(rects:&[Rect],known:bool,width:f64,height:f64,padding:f64)->Pixels{
    let full=Pixels{full:true,..Pixels::default()};
    if !known || ![width,height,padding].iter().all(|v|v.is_finite())
        || width<0. || height<0. || width>i32::MAX as f64 || height>i32::MAX as f64 || padding<0.
        || rects.iter().any(|r|!r.valid()){return full;}
    let Some(b)=rects.iter().copied().reduce(Rect::union) else{return Pixels::default();};
    let l=(b.left-padding).clamp(0.,width).floor();
    let t=(b.top-padding).clamp(0.,height).floor();
    let r=(b.right+padding).clamp(0.,width).ceil();
    let bottom=(b.bottom+padding).clamp(0.,height).ceil();
    if r<=l||bottom<=t{return Pixels::default();}
    if (r-l)*(bottom-t)>=width*height*0.75{return full;}
    Pixels{x:l as i32,y:t as i32,width:(r-l) as i32,height:(bottom-t) as i32,full:false}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damage_contains_every_clipped_rectangle(){
        let mut seed=42u64;
        let mut next=||{seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);(seed>>32) as f64/u32::MAX as f64};
        for _ in 0..10000{
            let rects=std::array::from_fn::<_,2,_>(|_|{
                let left=next()*1100.-200.;let top=next()*1100.-200.;
                Rect{left,top,right:left+next()*120.,bottom:top+next()*120.}
            });
            let p=frame_damage(&rects,true,640.,480.,4.);
            if p.full{continue;}
            for r in rects{
                let l=(r.left-4.).max(0.);let t=(r.top-4.).max(0.);
                let right=(r.right+4.).min(640.);let bottom=(r.bottom+4.).min(480.);
                if l>=right||t>=bottom{continue;}
                assert!(p.width>0&&p.height>0&&p.x as f64<=l&&p.y as f64<=t&&(p.x+p.width) as f64>=right&&(p.y+p.height) as f64>=bottom);
            }
        }
        assert!(frame_damage(&[],false,640.,480.,4.).full);
        assert_eq!(frame_damage(&[],true,640.,480.,4.),Pixels::default());
        assert!(frame_damage(&[Rect{right:f64::NAN,..Rect::default()}],true,640.,480.,4.).full);
    }
}
