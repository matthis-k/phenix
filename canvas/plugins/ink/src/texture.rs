//! Optional procedural grain implementation for this ink plugin.
//! No material IDs or renderer policy are required in canvas-core.
use canvas_core::{Color,PathCommand,Point,Primitive,Result,Stroke};
use serde::{Serialize,Deserialize};
use crate::Sample;
use std::sync::Arc;
use canvas_core::{KeyedFold,LocalSequence};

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
pub const COMMITTED_DABS:usize=200_000;
const MAX_LANES:usize=24;
const SIZES:usize=3;
/// Internal pigment record independent of the final drawing vocabulary.
#[derive(Clone,Copy,Debug)]
struct PigmentDab{position:Point,size:usize,alpha:f64}
#[derive(Clone,Copy,PartialEq)]
struct Station{sample:Sample,dx:f64,dy:f64}
#[derive(Clone,Copy)]
struct Deposit{site:Option<(i64,i64)>,dab:PigmentDab}
struct BandHistory{texture:Texture,grain:f64,stations:LocalSequence<Station,Arc<Vec<Deposit>>>,pigment:Option<KeyedFold<(i64,i64),PigmentDab>>}
#[derive(Default)]
pub(crate) struct TextureHistory{bands:Vec<BandHistory>}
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
    color:Color,width:f64,width_at:impl Fn(f64)->f64+Sync,alpha_at:impl Fn(f64)->f64+Sync,
    budget:usize,previous:Option<&TextureHistory>,retain:bool,out:&mut Vec<Primitive>
)->Result<TextureHistory>{
    texture.validate()?;
    let mut history=TextureHistory::default();
    if texture.strength==0.||texture.coverage==0.{return Ok(history);}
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
    // Use the same fixed spatial grain and schedule in preview and commit.
    // For pathological lengths, exhaust a deterministic distance band,
    // then coarsen *only the new tail*, never resample deposited pigment.
    let base=texture.grain.min(width).max(0.05).max(width/MAX_LANES as f64);
    let max_width=width*(1.+texture.tilt_gain);
    let mut remaining=budget.max(MAX_LANES*8);
    let mut grain=base;
    let mut start=0.;
    let mut index=0;
    let mut start_sample=polyline[0];
    let mut consumed=0.;
    let mut band=0u64;
    loop{
        let lanes=(max_width/grain).ceil().clamp(1.,(MAX_LANES*4) as f64) as usize;
        // Spend most of the budget at the normal grain. Later bands
        // exponentially widen the step, requiring fewer candidate dabs.
        let allowance=if band==0{remaining*3/4}else{remaining/2};
        let stations=(allowance/lanes).clamp(2,MAX_STATIONS);
        let distance=(stations-1) as f64*grain*0.75;
        let end=(start+distance).min(total);
        let mut chunk=vec![start_sample];
        while index+1<polyline.len(){
            let a=polyline[index];let b=polyline[index+1];let len=distance_between(a.position,b.position);
            if len<=1e-12{index+=1;continue;}
            if consumed+len<=end{
                chunk.push(b);consumed+=len;index+=1;
            }else{
                let t=((end-consumed)/len).clamp(0.,1.);
                let cut=a.interpolate(b,t);
                if chunk.last().is_none_or(|s|s.position!=cut.position){chunk.push(cut);}
                break;
            }
        }
        let mut local=texture;
        // The first band uses the original seed. Other bands use a fixed
        // seed derived from their index, not from the eventual stroke length.
        if band>0{local.seed^=band.wrapping_mul(0x9e3779b97f4a7c15);}
        let prior=previous.and_then(|p|p.bands.get(history.bands.len()));
        if let Some(cache)=render_band(local,&chunk,color,grain,max_width,&width_at,&alpha_at,prior,retain,out)?{history.bands.push(cache);}
        if end>=total||index+1>=polyline.len(){break;}
        start_sample=*chunk.last().unwrap();start=end;remaining=remaining.saturating_sub(stations*lanes);
        if remaining<MAX_LANES*4{
            // Astronomically long paths have a finite fallback; still
            // preserve all already rendered bands and cover the remaining tail.
            let mut tail=vec![start_sample];tail.extend_from_slice(&polyline[index+1..]);
            let grain=grain.max((total-start)/(0.75*32.));
            let prior=previous.and_then(|p|p.bands.get(history.bands.len()));
            if let Some(cache)=render_band(local,&tail,color,grain,max_width,&width_at,&alpha_at,prior,retain,out)?{history.bands.push(cache);}
            break;
        }
        grain*=4.;band+=1;
    }
    Ok(history)
}
fn distance_between(a:Point,b:Point)->f64{distance(a,b)}
fn deposits_for(texture:Texture,grain:f64,station:usize,input:Station,width_at:&impl Fn(f64)->f64,alpha_at:&impl Fn(f64)->f64,deposits:&mut Vec<Deposit>){
    let Station{sample,dx,dy}=input;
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
                deposits.push(Deposit{site:Some(site),dab:PigmentDab{position:center,size,alpha}});
            }else{deposits.push(Deposit{site:None,dab:PigmentDab{position:q,size,alpha}});}
        }

}
fn render_band(
    texture:Texture,polyline:&[Sample],color:Color,grain:f64,contact_width:f64,
    width_at:&(impl Fn(f64)->f64+Sync),alpha_at:&(impl Fn(f64)->f64+Sync),
    previous:Option<&BandHistory>,retain:bool,out:&mut Vec<Primitive>
)->Result<Option<BandHistory>>{
    let first=&polyline[0];
    let total:f64=polyline.windows(2).map(|w|distance(w[0].position,w[1].position)).sum();
    let step=grain*0.75;
    let mut stations=vec![];
    let mut traveled=0.;
    let mut next=0.;
    if total==0.{stations.push(Station{sample:*first,dx:1.,dy:0.});}
    else{
        for pair in polyline.windows(2){
            let a=pair[0];let b=pair[1];
            let len=distance(a.position,b.position);
            if len<=0.{continue;}
            let dx=(b.position.x-a.position.x)/len;let dy=(b.position.y-a.position.y)/len;
            while next<=traveled+len&&next<=total{
                let t=((next-traveled)/len).clamp(0.,1.);
                stations.push(Station{sample:a.interpolate(b,t),dx,dy});
                next+=step;
            }
            traveled+=len;
        }
    }

    let mut buckets:[[Vec<PathCommand>;LEVELS];SIZES]=std::array::from_fn(|_|std::array::from_fn(|_|vec![]));
    let mut pigment=std::collections::BTreeMap::<(i64,i64),PigmentDab>::new();
    // Same ordered fold for both the incremental and full paths.
    let combine=|old:Option<&PigmentDab>,dab:PigmentDab|{
        let mut value=old.copied().unwrap_or(PigmentDab{alpha:0.,..dab});
        value.size=value.size.max(dab.size);
        value.alpha=accumulate(value.alpha,dab.alpha,texture.accumulation);
        value
    };
    let history=if retain{
        let previous=previous.filter(|p|p.texture==texture&&p.grain==grain);
        let cache=LocalSequence::update_independent(previous.map(|p|&p.stations),&stations,stations.len(),0,|i|{
            let mut deposits=vec![];
            deposits_for(texture,grain,i,stations[i],width_at,alpha_at,&mut deposits);
            Arc::new(deposits)
        });
        let retained_pigment=if texture.accumulation>0.{
            let reduced=KeyedFold::update(previous.and_then(|p|p.pigment.as_ref()),cache.retained(),
                cache.values().iter().map(|batch|batch.iter().filter_map(|d|d.site.map(|site|(site,d.dab)))),combine);
            for (_,dab) in reduced.values(){emit_dab(&mut buckets,*dab);}
            Some(reduced)
        }else{
            for deposits in cache.values(){for d in deposits.iter(){emit_dab(&mut buckets,d.dab);}}
            None
        };
        Some(BandHistory{texture,grain,stations:cache,pigment:retained_pigment})
    }else{
        let mut scratch=vec![];
        for (i,&station) in stations.iter().enumerate(){
            scratch.clear();deposits_for(texture,grain,i,station,width_at,alpha_at,&mut scratch);
            for &d in &scratch{
                if let Some(site)=d.site{let next=combine(pigment.get(&site),d.dab);pigment.insert(site,next);}
                else{emit_dab(&mut buckets,d.dab);}
            }
        }
        None
    };
    for dab in pigment.into_values(){emit_dab(&mut buckets,dab);}
    for (size,levels) in buckets.into_iter().enumerate(){
        for (i,commands) in levels.into_iter().enumerate(){
            if !commands.is_empty(){
                out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color,width:grain.min(contact_width)*(size+1) as f64/SIZES as f64,opacity:(i+1) as f64/LEVELS as f64})});
            }
        }
    }

    Ok(history)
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
