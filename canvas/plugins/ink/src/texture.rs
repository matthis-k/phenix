//! Optional procedural grain implementation for this ink plugin.
//! No material IDs or renderer policy are required in canvas-core.
use canvas_core::{Color,PathCommand,Point,Primitive,Result,Stroke};
use serde::{Serialize,Deserialize};
use crate::Sample;

#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub struct Texture{
    pub strength:f64,
    pub grain:f64,
    pub coverage:f64,
    pub base:f64,
    pub edge:f64,
    pub variation:f64,
    pub seed:u64,
    #[serde(default)] pub tilt_gain:f64,
    #[serde(default)] pub accumulation:f64,
}
impl Texture{
    pub fn validate(self)->Result<()>{
        if !(0.1..=20.).contains(&self.grain) || !(0. ..=4.).contains(&self.tilt_gain) ||
           [self.strength,self.coverage,self.base,self.edge,self.variation,self.accumulation].into_iter().any(|v|!(0. ..=1.).contains(&v)){
            return Err("invalid procedural texture".into());
        }
        Ok(())
    }
    /// Smooth pigment is independent of grain intensity. Zero means no base.
    pub fn base_factor(self)->f64{self.base}
}

const LEVELS:usize=16;
const MAX_STATIONS:usize=65536;
pub const PREVIEW_DABS:usize=16_000;
pub const COMMITTED_DABS:usize=200_000;
const MAX_LANES:usize=24;
const SIZES:usize=3;
/// Internal pigment record independent of the final drawing vocabulary.
#[derive(Clone,Copy,Debug)]
struct PigmentDab{position:Point,size:usize,alpha:f64}
fn accumulate(old:f64,new:f64,strength:f64)->f64{
    // Saturating optical coverage. Repeated passes deposit more pigment,
    // but a pause does not generate additional deposition events.
    old.max(new)+old.min(new)*(1.-old.max(new))*strength
}
fn emit_dab(buckets:&mut [[Vec<PathCommand>;LEVELS];SIZES],dab:PigmentDab){
    let level=(dab.alpha*LEVELS as f64).round() as usize;
    if level==0{return;}
    let commands=&mut buckets[dab.size.clamp(1,SIZES)-1][level.min(LEVELS)-1];
    commands.push(PathCommand::Move(dab.position));
    commands.push(PathCommand::Line(Point::new(dab.position.x+0.001,dab.position.y)));
}
fn unit(mut x:u64)->f64{
    // SplitMix64: reproducible random access, independent of input event batching.
    x=x.wrapping_add(0x9e3779b97f4a7c15);
    x=(x^(x>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x=(x^(x>>27)).wrapping_mul(0x94d049bb133111eb);
    ((x^(x>>31))>>11) as f64 / (1u64<<53) as f64
}
fn lerp(a:Point,b:Point,t:f64)->Point{Point::new(a.x+(b.x-a.x)*t,a.y+(b.y-a.y)*t)}
fn distance(a:Point,b:Point)->f64{(a.x-b.x).hypot(a.y-b.y)}
fn cubic(a:Point,b:Point,c:Point,d:Point,t:f64)->Point{
    let ab=lerp(a,b,t);let bc=lerp(b,c,t);let cd=lerp(c,d,t);
    lerp(lerp(ab,bc,t),lerp(bc,cd,t),t)
}
/// Arc-length sampling of the same centerline used by the underlying ink.
/// Grain density is independent of collinear input event count. Batches of
/// equal-alpha dabs avoid a separate render primitive for every grain.
pub fn render(
    texture:Texture,samples:&[Sample],segments:impl Iterator<Item=PathCommand>,
    color:Color,width:f64,width_at:impl Fn(f64)->f64,alpha_at:impl Fn(f64)->f64,
    budget:usize,out:&mut Vec<Primitive>
)->Result<()>{
    texture.validate()?;
    if texture.strength==0.||texture.coverage==0.{return Ok(());}
    let first=&samples[0];
    let mut polyline=vec![*first];
    for (i,command) in segments.enumerate(){
        let a=&samples[i];let b=&samples[i+1];
        match command{
            PathCommand::Cubic(c,d,e)=>{
                // Fixed bounded subdivision avoids input-dependent unbounded work.
                for j in 1..=8{
                    let t=j as f64/8.;
                    polyline.push(Sample{position:cubic(a.position,c,d,e,t),..a.interpolate(*b,t)});
                }
            }
            _=>polyline.push(*b)
        }
    }
    let total:f64=polyline.windows(2).map(|w|distance(w[0].position,w[1].position)).sum();
    if !total.is_finite(){return Err("invalid texture length".into());}
    let grain=texture.grain.min(width).max(0.05);
    // Fixed physical spacing: lengthening a stroke must not move deposited grain.
    // Wide brushes use coarser individual grains to keep the work bounded.
    let max_side=samples.iter().map(|s|1.+texture.tilt_gain*s.tilt.map_or(0.,|t|t.inclination.sin().powi(2))).fold(1.,f64::max);
    let contact_width=width*max_side;
    // Keep normal strokes at fixed physical spacing. Very large strokes
    // use a coarser deposition grid instead of failing to render after
    // the document has already accepted them. Bound both stations and
    // cross-stroke lanes, including worst-case tilt. Raw samples survive.
    let grain=grain.max(width/MAX_LANES as f64);
    let budget=budget.max(MAX_LANES*8) as f64;
    let stations=(total/(grain*0.75)).floor()+1.;
    let lanes=(contact_width/grain).ceil().clamp(1.,(MAX_LANES*4) as f64);
    // Do not alter the normal grain merely because the conservative
    // fallback estimate would be larger. Only apply it when needed.
    let grain=if stations>MAX_STATIONS as f64||stations*lanes>budget{
        grain.max(total/(0.75*(MAX_STATIONS-1) as f64))
            .max(total/(0.75*(budget/2.-1.)))
            .max(total.sqrt()*contact_width.sqrt()/(0.75*budget/4.).sqrt())
    }else{grain};
    let step=grain*0.75;
    let mut buckets:[[Vec<PathCommand>;LEVELS];SIZES]=std::array::from_fn(|_|std::array::from_fn(|_|vec![]));
    let mut station=0usize;
    // Pigment is a device- and renderer-independent spatial representation.
    // Each site stores optical coverage, not a time-integrated brush opacity.
    let mut pigment=std::collections::BTreeMap::<(i64,i64),PigmentDab>::new();
    let mut emit=|sample:Sample,dx:f64,dy:f64|{
        let p=sample.position;let pressure=sample.pressure;
        let inclination=sample.tilt.map_or(0.,|t|t.inclination.sin());
        let side=1.+texture.tilt_gain*inclination.powi(2);
        // Project an elliptical tip contact onto the cross-stroke direction.
        // When direction is unavailable use an isotropic wider footprint.
        let projection=sample.tilt.and_then(|t|t.azimuth).map_or(1.,|a|{
            let cross=(-dy*a.sin()-dx*a.cos()).abs();
            (1.+(side*side-1.)*cross*cross).sqrt()
        });
        let w=width_at(pressure)*if sample.tilt.and_then(|t|t.azimuth).is_some(){projection}else{side};
        let dab=grain.min(w).max(0.001);
        let radius=((w-dab)/2.).max(0.);
        let lanes=((w/grain).ceil() as usize).clamp(1,MAX_LANES*4);
        let probability=texture.coverage*(0.10+0.90*pressure.sqrt());
        let pressure_alpha=alpha_at(pressure)*texture.strength/side.sqrt();
        for lane in 0..lanes{
            let seed=texture.seed ^ (station as u64).wrapping_mul(0xd6e8feb86659fd93) ^ (lane as u64).wrapping_mul(0xa0761d6478bd642f);
            let transverse=2.*((lane as f64+unit(seed))/lanes as f64)-1.;
            // Pressure recruits more paper contact sites; no time input.
            let offset=transverse*radius;
            let jitter=(unit(seed^0x8ebc6af09c88c6e3)-0.5)*grain*0.35;
            let q=Point::new(p.x-dy*offset+dx*jitter,p.y+dx*offset+dy*jitter);
            // Paper tooth is fixed in document coordinates, independent of
            // stroke direction, speed and event rate.
            let cell_x=(q.x/grain).floor() as i64 as u64;
            let cell_y=(q.y/grain).floor() as i64 as u64;
            let tooth=unit(cell_x.wrapping_mul(0x9e3779b97f4a7c15)^cell_y.wrapping_mul(0xd6e8feb86659fd93));
            let contact=probability*(0.35+0.65*tooth);
            if unit(seed^0xe7037ed1a0b428db)>contact{continue;}
            let edge_factor=1.-texture.edge*transverse.abs();
            let noise=1.-texture.variation*(1.-tooth);
            let alpha=(pressure_alpha*edge_factor*noise).clamp(0.,1.);
            let level=(alpha*LEVELS as f64).round() as usize;
            if level==0&&texture.accumulation==0.{continue;}
            let size=((dab/grain* (0.35+0.65*unit(seed^0x589965cc75374cc3)))*SIZES as f64).ceil() as usize;
            let size=size.clamp(1,SIZES);
            if texture.accumulation>0.{
                let spacing=grain*0.55;
                let site=((q.x/spacing).floor() as i64,(q.y/spacing).floor() as i64);
                let site_seed=(site.0 as u64).wrapping_mul(0x9e3779b97f4a7c15)^(site.1 as u64).wrapping_mul(0xd6e8feb86659fd93);
                let center=Point::new((site.0 as f64+0.2+0.6*unit(site_seed))*spacing,(site.1 as f64+0.2+0.6*unit(site_seed^0x8ebc6af09c88c6e3))*spacing);
                let entry=pigment.entry(site).or_insert(PigmentDab{position:center,size,alpha:0.});
                entry.size=entry.size.max(size);
                entry.alpha=accumulate(entry.alpha,alpha,texture.accumulation);
            }else{emit_dab(&mut buckets,PigmentDab{position:q,size,alpha});}
        }
        station+=1;
    };
    let mut traveled=0.;
    let mut next=0.;
    if total==0.{emit(*first,1.,0.);}
    else{
        for pair in polyline.windows(2){
            let a=pair[0];let b=pair[1];
            let len=distance(a.position,b.position);
            if len<=0.{continue;}
            let dx=(b.position.x-a.position.x)/len;let dy=(b.position.y-a.position.y)/len;
            while next<=traveled+len&&next<=total{
                let t=((next-traveled)/len).clamp(0.,1.);
                emit(a.interpolate(b,t),dx,dy);
                next+=step;
            }
            traveled+=len;
        }
    }
    for dab in pigment.into_values(){emit_dab(&mut buckets,dab);}
    for (size,levels) in buckets.into_iter().enumerate(){
        for (i,commands) in levels.into_iter().enumerate(){
            if !commands.is_empty(){
                out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color,width:grain.min(contact_width)*(size+1) as f64/SIZES as f64,opacity:(i+1) as f64/LEVELS as f64})});
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn optical_coverage_saturates(){
        assert_eq!(accumulate(0.,0.2,1.),0.2);
        assert!((accumulate(0.2,0.2,1.)-0.36).abs()<1e-12);
        assert!(accumulate(0.99,0.5,1.)<=1.);
    }
}
