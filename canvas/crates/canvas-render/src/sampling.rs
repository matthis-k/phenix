//! View-dependent sampling policy, independent of image codecs and GPU API.
pub fn image_level(width:i32,height:i32,projected_x:f64,projected_y:f64)->i32{
    if width<=0||height<=0||!projected_x.is_finite()||!projected_y.is_finite()||projected_x<=0.||projected_y<=0.{return 0;}
    let mut level=0;
    while level<10{
        let w=(width>>(level+1)).max(1);
        let h=(height>>(level+1)).max(1);
        if (w as f64)<2.*projected_x||(h as f64)<2.*projected_y||w<2||h<2{break;}
        level+=1;
    }
    level
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn level_preserves_both_axes(){
        assert_eq!(image_level(2048,2048,100.,100.),3);
        assert_eq!(image_level(2048,2048,100.,1600.),0);
        assert_eq!(image_level(2048,2048,f64::NAN,10.),0);
    }
}
