//! Shared interactive raster resolution policy. The final view always
//! renders at exact scale; only transient navigation may approximate.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Resolution{pub scale:f64,pub exact:bool}
/// Quarter-octave buckets bound resolution mismatch to about 9%.
/// A plugin supplies no quality flags for ordinary bounded primitives.
/// Backends use exact scale when approximation is unavailable or unsafe.
pub fn resolution(requested:f64,interactive:bool)->Resolution{
    let exact=Resolution{scale:requested,exact:true};
    if !interactive||!requested.is_finite()||requested<=0.{return exact;}
    let level=(requested.log2()*4.).round();
    let scale=2f64.powf(level/4.);
    if !scale.is_finite()||scale<=0.{return exact;}
    Resolution{scale,exact:scale==requested}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn bounded_error_and_exact_settle(){
        for i in -2000..=2000{
            let s=2f64.powf(i as f64/200.);
            let p=resolution(s,true);
            assert!((p.scale/s).log2().abs()<=0.1250000001);
            assert_eq!(resolution(s,false),Resolution{scale:s,exact:true});
        }
        assert_eq!(resolution(1.01,true).scale,resolution(1.06,true).scale);
        assert_eq!(resolution(1.,true),Resolution{scale:1.,exact:true});
        assert!(resolution(f64::NAN,true).scale.is_nan());
    }
}
