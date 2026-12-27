//! Stroke splitting uses swept capsules in document space. Unlike
//! sample-only deletion, a fast eraser crossing a long sparse segment
//! still creates both boundary samples. No renderer-specific pixels.
use super::{Ink,Sample};
use canvas_core::{Point,Transform};

use canvas_core::swept_capsule_intervals as intervals;
fn world_scale(t:Transform)->f64{
    let [a,b,c,d,_,_]=t.0;
    let x=a*a+b*b;let y=c*c+d*d;let cross=a*c+b*d;
    ((x+y+((x-y).powi(2)+4.*cross*cross).sqrt())/2.).sqrt()
}
fn contact_radius(ink:&Ink,scale:f64,a:Sample,b:Sample)->f64{
    let width=if let Some(texture)=ink.texture{
        let tilt=|s:Sample|s.tilt.map_or(0.,|t|t.inclination.sin().powi(2));
        ink.width*(1.+texture.tilt_gain*tilt(a).max(tilt(b)))
    }else if ink.pressure{
        ink.width*super::pressure_width_factor(ink.pressure_width,ink.effective_pressure(a.pressure.max(b.pressure)))
    }else{ink.width};
    width*scale/2.
}
/// Bounds of the raw splitter geometry, invariant during one eraser
/// gesture. Include the maximum possible segment contact radius.
pub(super) fn fragment_bounds(ink:&Ink,transform:Transform)->[f64;4]{
    let b=ink.samples.iter().map(|s|transform.apply(s.position)).fold(
        [f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],
        |b,p|[b[0].min(p.x),b[1].min(p.y),b[2].max(p.x),b[3].max(p.y)]);
    let pad=ink.width*ink.texture.map_or(1.,|t|1.+t.tilt_gain)*world_scale(transform)/2.;
    [b[0]-pad,b[1]-pad,b[2]+pad,b[3]+pad]
}
fn append(samples:&mut Vec<Sample>,s:Sample){
    if samples.last()!=Some(&s){samples.push(s);}
}
/// None means unchanged; Some(empty) means the complete stroke was erased.
/// Cut the centerline conservatively by the rendered contact radius; this
/// is stroke fragmentation, not arbitrary clipping of a painted outline.
pub(super) fn split(ink:&Ink,transform:Transform,sweep:&[Point],radius:f64)->Option<Vec<Ink>>{
    if sweep.is_empty(){return None;}
    let samples=&ink.samples;
    if samples.is_empty(){return None;}
    let scale=world_scale(transform);
    if samples.iter().all(|s|s.position==samples[0].position){
        let p=transform.apply(samples[0].position);
        let widest=samples.iter().copied().max_by(|a,b|a.pressure.total_cmp(&b.pressure)).unwrap();
        return (!intervals(p,p,sweep,radius+contact_radius(ink,scale,widest,widest)).is_empty()).then_some(vec![]);
    }
    let mut result=vec![];let mut current=vec![];let mut changed=false;
    let finish=|current:&mut Vec<Sample>,result:&mut Vec<Ink>|{
        if !current.is_empty(){
            // Clone only brush metadata, never the entire original stroke
            // for every emitted fragment.
            let piece=Ink{samples:std::mem::take(current),width:ink.width,smoothing:ink.smoothing,color:ink.color,secondary_color:ink.secondary_color,color_slot:ink.color_slot.clone(),opacity:ink.opacity,
                pressure:ink.pressure,pressure_opacity:ink.pressure_opacity,uniform_coverage:ink.uniform_coverage,
                pressure_range:ink.pressure_range,pressure_sensitivity:ink.pressure_sensitivity,pressure_width:ink.pressure_width,flow:ink.flow,texture:ink.texture};
            result.push(piece);
        }
    };
    let mut world_a=transform.apply(samples[0].position);
    for (i,pair) in samples.windows(2).enumerate(){
        let [a,b]=[pair[0],pair[1]];
        let world_b=transform.apply(b.position);
        let cuts=intervals(world_a,world_b,sweep,radius+contact_radius(ink,scale,a,b));
        world_a=world_b;
        if cuts.is_empty(){
            if changed{append(&mut current,a);append(&mut current,b);}
            continue;
        }
        if !changed{
            // A miss allocates no fragment sample buffers. Materialize
            // the unchanged prefix only when the first cut is found.
            if i>0{for &sample in &samples[..=i]{append(&mut current,sample);}}
            changed=true;
        }
        let mut cursor=0.;
        for (lo,hi) in cuts{
            if lo>cursor+1e-10{
                append(&mut current,a.interpolate(b,cursor));
                append(&mut current,a.interpolate(b,lo));
            }
            finish(&mut current,&mut result);
            cursor=hi;
        }
        if cursor<1.-1e-10{
            append(&mut current,a.interpolate(b,cursor));
            append(&mut current,b);
        }
    }
    finish(&mut current,&mut result);
    changed.then_some(result)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn sparse_crossing_cuts_exact_capsule_interval(){
        let a=Point::new(0.,0.);let b=Point::new(100.,0.);
        let cuts=intervals(a,b,&[Point::new(50.,-100.),Point::new(50.,100.)],10.);
        assert_eq!(cuts.len(),1);
        assert!((cuts[0].0-0.4).abs()<1e-9);
        assert!((cuts[0].1-0.6).abs()<1e-9);
    }
    #[test]fn split_preserves_prefix_and_metadata_after_late_cut(){
        let samples:Vec<_>=(0..=1000).map(|i|Sample::new(Point::new(i as f64,0.),0.6)).collect();
        let ink=Ink{samples,width:2.,smoothing:0.75,color:[25,40,55],secondary_color:None,color_slot:Some("Ink".into()),opacity:0.8,pressure:false,pressure_opacity:0.,uniform_coverage:false,pressure_range:[0.,1.],pressure_sensitivity:0.5,pressure_width:0.9,flow:0.7,texture:None};
        let transform=Transform::default();
        assert!(split(&ink,transform,&[Point::new(950.,100.)],3.).is_none());
        let result=split(&ink,transform,&[Point::new(950.,-10.),Point::new(950.,10.)],3.5).unwrap();
        assert_eq!(result.len(),2);
        assert_eq!(&result[0].samples[..946],&ink.samples[..946]);
        assert!((result[0].samples.last().unwrap().position.x-945.5).abs()<1e-9);
        assert!((result[1].samples[0].position.x-954.5).abs()<1e-9);
        assert_eq!(result[0].color,ink.color);
        assert!(result.iter().all(|piece|piece.color_slot==ink.color_slot));
        assert_eq!(result[1].flow,ink.flow);
        assert_eq!(result[1].samples.last(),ink.samples.last());
    }
    #[test]fn partial_erasing_preserves_the_two_pigments(){
        use canvas_core::Brush;
        let samples=[Sample::new(Point::new(0.,0.),0.5),Sample::new(Point::new(100.,0.),0.95)];
        let settings=canvas_core::resolve_parameters(&super::super::SPLIT_NIB.parameters(),&serde_json::Value::Null).unwrap();
        let ink=super::super::SPLIT_NIB.ink(&samples,&settings).unwrap();
        let pieces=split(&ink,Transform::default(),&[Point::new(50.,-40.),Point::new(50.,40.)],5.).unwrap();
        assert_eq!(pieces.len(),2);
        assert!(pieces.iter().all(|p|p.color==ink.color&&p.secondary_color==ink.secondary_color));
    }
    #[test]fn disjoint_passes_and_retrace_merge_without_gaps(){
        let a=Point::new(0.,0.);let b=Point::new(100.,0.);
        let points=[Point::new(25.,0.),Point::new(25.,20.),Point::new(75.,20.),Point::new(75.,0.)];
        let cuts=intervals(a,b,&points,5.);
        assert_eq!(cuts.len(),2);
        assert!((cuts[0].0-0.2).abs()<1e-9);
        assert!((cuts[1].1-0.8).abs()<1e-9);
    }
}
