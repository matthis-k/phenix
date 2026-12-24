//! Optional procedural grain implementation for this ink plugin.
//! No material IDs or renderer policy are required in canvas-core.
use canvas_core::{Color,PathCommand,Point,Primitive,Result,Stroke};
use serde::{Serialize,Deserialize};
use crate::Sample;
use std::sync::Arc;
use canvas_core::{KeyedFold,LocalSequence};

#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub struct Texture{
    #[serde(default,skip_serializing_if="is_false")] pub crisp:bool,
    pub strength:f64,
    pub grain:f64,
    pub coverage:f64,
    pub base:f64,
    pub edge:f64,
    pub variation:f64,
    pub seed:u64,
    #[serde(default)] pub tilt_gain:f64,
    /// Fractional width variation under upright pressure, fading to zero at full tilt.
    #[serde(default)] pub pressure_width:f64,
    #[serde(default)] pub accumulation:f64,
    /// Optional graded material: 0 = soft, 1 = hard. Ungraded media
    /// have no lead-hardness parameter.
    #[serde(default,skip_serializing_if="Option::is_none")] pub hardness:Option<f64>,
}
fn is_false(value:&bool)->bool{!*value}
impl Texture{
    pub fn validate(self)->Result<()>{
        if !(0.1..=20.).contains(&self.grain) || !(0. ..=4.).contains(&self.tilt_gain) || !(0. ..=0.5).contains(&self.pressure_width) ||
           self.hardness.is_some_and(|h|!(0. ..=1.).contains(&h)) ||
           [self.strength,self.coverage,self.base,self.edge,self.variation,self.accumulation].into_iter().any(|v|!(0. ..=1.).contains(&v)){
            return Err("invalid procedural texture".into());
        }
        Ok(())
    }
    /// Smooth pigment is independent of grain intensity. Zero means no base.
    pub fn base_factor(self)->f64{self.base}
    /// Material transfer: contact recruitment, paper-tooth selectivity and
    /// optical mass per site. Inspired by Sousa & Buchanan (2000),
    /// doi:10.1111/1467-8659.00386; coefficients are artistic, not calibrated
    /// to commercial grades. Contact geometry and seed remain independent.
    pub(super) fn contact_axes(self,width:f64,sample:Sample)->(f64,f64){
        let tilt=sample.tilt.map_or(0.,|t|t.inclination);
        let side=tilt.sin().powi(2);
        let pressure_effect=self.pressure_width*(1.-side);
        // Width is the upright, fully loaded contact diameter. At full
        // inclination the footprint is independent of pressure.
        let base=width*(1.-pressure_effect*(1.-sample.pressure.clamp(0.,1.)));
        let major=base*(1.+self.tilt_gain*side);
        let minor=base*(1.+0.25*self.tilt_gain*side);
        (major,minor)
    }
    /// Optical mass of an analytic swept contact. Unlike an individual
    /// grain dab, a complete sweep needs enough integrated mass to approach
    /// pigment opacity with a soft lead under load. Keep the material
    /// response here rather than assigning graphite-specific shader policy.
    pub(super) fn swept_transfer(self,pressure:f64)->(f64,f64,f64){
        let (recruitment,loss,mass)=self.transfer(pressure);
        let Some(h)=self.hardness else{return (recruitment,loss,mass);};
        let load=pressure.clamp(0.,1.).powi(2)*(1.-h).powi(2);
        (recruitment,loss,mass*(1.+5.5*load))
    }
    pub(super) fn transfer(self,pressure:f64)->(f64,f64,f64){
        let p=pressure.clamp(0.,1.);
        if let Some(h)=self.hardness{
            // Soft lead deposits readily at light pressure and fills more
            // paper sites. Hard lead transfers less even at full pressure.
            let response=p.powf(0.35+1.65*h);
            let recruitment=0.10+0.90*response.sqrt();
            let tooth_loss=0.15+0.70*h;
            let mass=(0.45+0.55*response)*(1.-0.40*h);
            (recruitment,tooth_loss,mass)
        }else{
            (0.10+0.90*p.sqrt(),0.65,1.)
        }
    }
}

const LEVELS:usize=16;
// An allocation guard, not a visual quality setting. Never change grain
// size, density or seed as a stroke grows. Large documents ultimately need
// region-based procedural rendering rather than expanding unlimited dabs.
const MAX_CANDIDATES:f64=8_000_000.;
const MAX_LANES:usize=24;
const SIZES:usize=3;
/// Internal pigment record independent of the final drawing vocabulary.
#[derive(Clone,Copy,Debug)]
struct PigmentDab{position:Point,diameter:f64,alpha:f64,accumulation:f64}
#[derive(Clone,Copy)]
pub(crate) struct DepositStyle{pub texture:Texture,pub width:f64,pub contact_width:f64,pub alpha:f64}
type Site=(i64,i64,u64);
#[derive(Clone,Copy,PartialEq)]
struct Station{sample:Sample,dx:f64,dy:f64}
#[derive(Clone,Copy)]
struct Deposit{site:Option<Site>,dab:PigmentDab}
pub(crate) struct TextureHistory{texture:Texture,grain:f64,stations:LocalSequence<Station,Arc<Vec<Deposit>>>,pigment:Option<KeyedFold<Site,PigmentDab>>}

pub(super) fn effective_grain(texture:Texture,width:f64)->f64{
    texture.grain.min(width).max(0.05).max(width/MAX_LANES as f64)
}
fn check_length(texture:Texture,width:f64,length:f64)->Result<()>{
    let grain=effective_grain(texture,width);
    let lanes=(width*(1.+texture.tilt_gain)/grain).ceil().clamp(1.,(MAX_LANES*4) as f64);
    if !length.is_finite() || (length/(grain*0.75)+2.)*lanes>MAX_CANDIDATES{
        return Err("textured stroke exceeds safe explicit pigment allocation; shorten the stroke".into());
    }
    Ok(())
}
pub(crate) fn validate_samples(texture:Texture,width:f64,samples:&[Sample])->Result<()>{
    if texture.strength==0.||texture.coverage==0.{return Ok(());}
    // Conservative allowance for the smoothed centerline before committing.
    let length:f64=samples.windows(2).map(|w|distance(w[0].position,w[1].position)).sum();
    check_length(texture,width,length*2.)
}
fn accumulate(old:f64,new:f64,strength:f64)->f64{
    // Saturating optical coverage. Repeated passes deposit more pigment,
    // but a pause does not generate additional deposition events.
    old.max(new)+old.min(new)*(1.-old.max(new))*strength
}
type Buckets=std::collections::BTreeMap<(u64,usize),Vec<PathCommand>>;
fn emit_dab(buckets:&mut Buckets,dab:PigmentDab){
    let level=(dab.alpha*LEVELS as f64).round() as usize;
    if level==0{return;}
    let commands=buckets.entry((dab.diameter.to_bits(),level.min(LEVELS))).or_default();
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
    color:Color,width:f64,style_at:impl Fn(Sample)->DepositStyle+Sync,varying:bool,
    previous:Option<&TextureHistory>,retain:bool,out:&mut Vec<Primitive>
)->Result<Option<TextureHistory>>{
    texture.validate()?;
    if !varying&&(texture.strength==0.||texture.coverage==0.){return Ok(None);}
    let polyline=contact_polyline(samples,segments);
    let total:f64=polyline.windows(2).map(|w|distance(w[0].position,w[1].position)).sum();
    if !total.is_finite(){return Err("invalid texture length".into());}
    if !varying{check_length(texture,width,total)?;}
    let grain=effective_grain(texture,width);
    render_grain(texture,&polyline,color,grain,&style_at,varying,previous,retain,out)
}
/// Shared centerline approximation for CPU reference and GPU brush paths.
pub(super) fn contact_polyline(samples:&[Sample],segments:impl Iterator<Item=PathCommand>)->Vec<Sample>{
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
    polyline
}
/// Flatten only as far as required by the contact footprint and changes
/// in pressure/tilt. Fixed eight-way subdivision of already dense pointer
/// data increases overdraw and transport without improving the curve.
/// Keep the CPU reference sampler unchanged.
pub(super) fn gpu_contact_polyline(samples:&[Sample],segments:&[PathCommand],width:f64,texture:Texture)->Vec<Sample>{
    use canvas_core::kurbo::{CubicBez,ParamCurve};
    let mut polyline=Vec::with_capacity(samples.len());
    if let Some(first)=samples.first(){polyline.push(*first);}
    let tolerance=(width*0.015).clamp(0.015,0.20);
    for (i,command) in segments.iter().enumerate(){
        let a=samples[i];let b=samples[i+1];
        let pressure_steps=((a.pressure-b.pressure).abs()/0.04).ceil() as usize;
        // Tilt interpolation is cheap compared with shading eight
        // overlapping contact quads. A sharp tilt change gets finer steps.
        let tilt_steps=match (a.tilt,b.tilt){
            (Some(x),Some(y))=>{
                let angle=match (x.azimuth,y.azimuth){
                    (Some(u),Some(v))=>((u-v+std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)-std::f64::consts::PI).abs(),
                    _=>0.,
                };
                ((x.inclination-y.inclination).abs().max(angle)/0.10).ceil() as usize
            },
            _=>1,
        };
        let material_steps=pressure_steps.max(if texture.tilt_gain>0.{tilt_steps}else{1}).clamp(1,32);
        let curve=match command{
            PathCommand::Cubic(c,d,e)=>Some(CubicBez::new(a.position,*c,*d,*e)),
            _=>None,
        };
        // Control polygon excess detects curvature even in a collinear
        // reversal. Kurbo evaluates the curve; no parallel geometry library.
        let curve_steps=curve.as_ref().map_or(1,|c|{
            let chord=c.p0.distance(c.p3);
            let control=c.p0.distance(c.p1)+c.p1.distance(c.p2)+c.p2.distance(c.p3);
            let deviation=(control-chord).max(0.);
            // Midpoint deviation catches curved arcs with small length excess.
            let mid=c.eval(0.5).distance(c.p0.lerp(c.p3,0.5));
            ((deviation.max(mid)/tolerance).sqrt().ceil() as usize).clamp(1,32)
        });
        let steps=curve_steps.max(material_steps);
        for j in 1..=steps{
            let t=j as f64/steps as f64;
            let sample=a.interpolate(b,t);
            polyline.push(Sample{position:curve.as_ref().map_or(sample.position,|c|c.eval(t)),..sample});
        }
    }
    polyline
}
#[cfg(test)]
#[test]
fn dense_straight_contact_does_not_require_eightfold_subdivision(){
    let samples:Vec<_>=(0..=256).map(|i|Sample::new(Point::new(i as f64*0.5,0.),0.6)).collect();
    let segments:Vec<_>=samples.windows(2).map(|pair|{
        let a=pair[0].position;let b=pair[1].position;
        PathCommand::Cubic(a.lerp(b,1./3.),a.lerp(b,2./3.),b)
    }).collect();
    let texture=crate::GRAPHITE.texture.unwrap();
    let flat=gpu_contact_polyline(&samples,&segments,3.5,texture);
    assert_eq!(flat,samples);
    let sharp=[Sample::new(Point::new(0.,0.),0.1),Sample::new(Point::new(100.,0.),0.9)];
    let curve=[PathCommand::Cubic(Point::new(0.,100.),Point::new(100.,100.),sharp[1].position)];
    let curved=gpu_contact_polyline(&sharp,&curve,3.5,texture);
    assert!(curved.len()>2&&curved.iter().any(|s|s.position.y>50.));
    assert_eq!(curved.first().unwrap().position,sharp[0].position);
    assert_eq!(curved.last().unwrap().position,sharp[1].position);
}

fn footprint_width(style:DepositStyle,input:Station)->f64{
    let (major,minor)=style.texture.contact_axes(style.contact_width,input.sample);
    input.sample.tilt.and_then(|t|t.azimuth).map_or(major,|a|{
        // PenTilt azimuth is clockwise from negative Y.
        let cross=(-input.dy*a.sin()-input.dx*a.cos()).clamp(-1.,1.);
        (minor*minor+(major*major-minor*minor)*cross*cross).sqrt()
    })
}
fn deposits_for(style:DepositStyle,grain:f64,station:usize,input:Station,chord_width:Option<f64>,deposits:&mut Vec<Deposit>){
    let texture=style.texture;
    let Station{sample,dx,dy}=input;
    let p=sample.position;let pressure=sample.pressure;
    let inclination=sample.tilt.map_or(0.,|t|t.inclination.sin());
    let side=1.+texture.tilt_gain*inclination.powi(2);
    let w=chord_width.unwrap_or_else(||footprint_width(style,input));
        let dab=grain.min(w).max(0.001);
        let radius=((w-dab)/2.).max(0.);
        let lanes=((w/grain).ceil() as usize).clamp(1,MAX_LANES*4);
        let (recruitment,tooth_loss,mass)=texture.transfer(pressure);
        let probability=texture.coverage*recruitment;
        let pressure_alpha=style.alpha*texture.strength*mass/side.sqrt();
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
            let contact=probability*((1.-tooth_loss)+tooth_loss*tooth);
            if unit(seed^0xe7037ed1a0b428db)>contact{continue;}
            let edge_factor=1.-texture.edge*transverse.abs();
            let noise=1.-texture.variation*(1.-tooth);
            let alpha=(pressure_alpha*edge_factor*noise).clamp(0.,1.);
            let level=(alpha*LEVELS as f64).round() as usize;
            if level==0&&texture.accumulation==0.{continue;}
            let size=((dab/grain* (0.35+0.65*unit(seed^0x589965cc75374cc3)))*SIZES as f64).ceil() as usize;
            let diameter=grain*(size.clamp(1,SIZES)) as f64/SIZES as f64;
            if texture.accumulation>0.{
                let spacing=grain*0.55;
                let site=((q.x/spacing).floor() as i64,(q.y/spacing).floor() as i64,grain.to_bits());
                let site_seed=(site.0 as u64).wrapping_mul(0x9e3779b97f4a7c15)^(site.1 as u64).wrapping_mul(0xd6e8feb86659fd93);
                let center=Point::new((site.0 as f64+0.2+0.6*unit(site_seed))*spacing,(site.1 as f64+0.2+0.6*unit(site_seed^0x8ebc6af09c88c6e3))*spacing);
                deposits.push(Deposit{site:Some(site),dab:PigmentDab{position:center,diameter,alpha,accumulation:texture.accumulation}});
            }else{deposits.push(Deposit{site:None,dab:PigmentDab{position:q,diameter,alpha,accumulation:texture.accumulation}});}
        }

}
fn render_grain(
    texture:Texture,polyline:&[Sample],color:Color,grain:f64,
    style_at:&(impl Fn(Sample)->DepositStyle+Sync),varying:bool,
    previous:Option<&TextureHistory>,retain:bool,out:&mut Vec<Primitive>
)->Result<Option<TextureHistory>>{
    let first=&polyline[0];
    let total:f64=polyline.windows(2).map(|w|distance(w[0].position,w[1].position)).sum();
    let step=grain*0.75;
    let mut candidates=0.;
    let mut stations=vec![];
    let mut traveled=0.;
    let mut next=0.;
    if total==0.{
        // A stationary contact can include pressure and tilt updates. Use
        // the strongest contact once rather than dropping later pressure
        // or depositing material merely because the pen stayed still.
        let sample=polyline.iter().copied().fold(*first,|best,s|if s.pressure>=best.pressure{s}else{best});
        stations.push(Station{sample,dx:1.,dy:0.});
    }
    else{
        for pair in polyline.windows(2){
            let a=pair[0];let b=pair[1];
            let len=distance(a.position,b.position);
            if len<=0.{continue;}
            let dx=(b.position.x-a.position.x)/len;let dy=(b.position.y-a.position.y)/len;
            while next<=traveled+len&&next<=total{
                let t=((next-traveled)/len).clamp(0.,1.);
                let sample=a.interpolate(b,t);
                stations.push(Station{sample,dx,dy});
                if varying{
                    let local=style_at(sample);
                    let g=effective_grain(local.texture,local.width);
                    candidates+=(local.width*(1.+local.texture.tilt_gain)/g).ceil().clamp(1.,(MAX_LANES*4) as f64);
                    if candidates>MAX_CANDIDATES{return Err("preview exceeds safe pigment allocation".into());}
                    next+=g*0.75;
                }else{next+=step;}
            }
            traveled+=len;
        }
    }

    let mut buckets=Buckets::new();
    let mut pigment=std::collections::BTreeMap::<Site,PigmentDab>::new();
    // Same ordered fold for both the incremental and full paths.
    let combine=|old:Option<&PigmentDab>,dab:PigmentDab|{
        let mut value=old.copied().unwrap_or(PigmentDab{alpha:0.,..dab});
        value.diameter=value.diameter.max(dab.diameter);
        value.alpha=accumulate(value.alpha,dab.alpha,dab.accumulation);
        value
    };
    // A tap is a two-dimensional tip contact, not a single transverse
    // row. Do not retain its special station layout as a moving-stroke prefix.
    let history=if retain&&total!=0.{
        let previous=previous.filter(|p|p.texture==texture&&p.grain==grain);
        let cache=LocalSequence::update_independent(previous.map(|p|&p.stations),&stations,stations.len(),0,|i|{
            let mut deposits=vec![];
            deposits_for(style_at(stations[i].sample),grain,i,stations[i],None,&mut deposits);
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
        Some(TextureHistory{texture,grain,stations:cache,pigment:retained_pigment})
    }else{
        let mut scratch=vec![];
        for (i,&station) in stations.iter().enumerate(){
            scratch.clear();
            let local=style_at(station.sample);
            let g=if varying{effective_grain(local.texture,local.width)}else{grain};
            if total==0.{
                // Integrate bounded parallel chords through the tip. As
                // with a moving stroke, deposition is spatial, not temporal.
                let (major,minor)=local.texture.contact_axes(local.contact_width,station.sample);
                let azimuth=station.sample.tilt.and_then(|t|t.azimuth);
                let along=major;
                let across=if azimuth.is_some(){minor}else{major};
                let rows=(along/(g*0.75)).ceil().clamp(1.,96.) as usize;
                let (dx,neg_dy)=azimuth.unwrap_or(0.).sin_cos();let dy=-neg_dy;
                for row in 0..rows{
                    let u=2.*(row as f64+0.5)/rows as f64-1.;
                    let offset=u*along/2.;
                    let mut sample=station.sample;
                    sample.position=Point::new(sample.position.x+dx*offset,sample.position.y+dy*offset);
                    let chord=across*(1.-u*u).max(0.).sqrt();
                    deposits_for(local,g,row,Station{sample,dx,dy},Some(chord),&mut scratch);
                }
            }else{
                deposits_for(local,g,i,station,None,&mut scratch);
            }
            for &d in &scratch{
                if let Some(site)=d.site{let next=combine(pigment.get(&site),d.dab);pigment.insert(site,next);}
                else{emit_dab(&mut buckets,d.dab);}
            }
        }
        None
    };
    for dab in pigment.into_values(){emit_dab(&mut buckets,dab);}
    for ((diameter,level),commands) in buckets{
        out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color,width:f64::from_bits(diameter),opacity:level as f64/LEVELS as f64})});
    }
    Ok(history)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn graphite_contact_has_two_dimensional_coverage_and_matches_preview()->Result<()>{
        let sample=Sample::new(Point::new(30.,40.),1.);
        let texture=Texture{crisp:false,strength:1.,grain:0.4,coverage:1.,base:0.,edge:0.,variation:0.,seed:0,tilt_gain:0.,pressure_width:0.15,accumulation:1.,hardness:Some(0.)};
        let style=|_:Sample|DepositStyle{texture,width:16.,contact_width:16.,alpha:1.};
        let grain=effective_grain(texture,16.);
        let mut full=vec![];let mut preview=vec![];
        render_grain(texture,&[sample],Color(90,90,90),grain,&style,false,None,false,&mut full)?;
        let history=render_grain(texture,&[sample],Color(90,90,90),grain,&style,false,None,true,&mut preview)?;
        assert!(history.is_none());
        assert_eq!(full,preview);
        let points:Vec<_>=full.iter().flat_map(|p|match p{
            Primitive::Path{commands,..}=>commands.iter().filter_map(|c|match c{PathCommand::Move(p)=>Some(*p),_=>None}).collect::<Vec<_>>(),
            _=>vec![],
        }).collect();
        assert!(points.iter().any(|p|p.x<26.)&&points.iter().any(|p|p.x>34.));
        assert!(points.iter().any(|p|p.y<36.)&&points.iter().any(|p|p.y>44.));
        Ok(())
    }
    #[test]
    fn graphite_contact_geometry_and_transfer_are_independent(){
        use canvas_core::PenTilt;
        let texture=Texture{crisp:false,strength:1.,grain:0.3,coverage:1.,base:0.,edge:0.,variation:0.,seed:0,tilt_gain:2.8,pressure_width:0.15,accumulation:1.,hardness:Some(0.25)};
        let sample=|p,angle|{let mut s=Sample::new(Point::new(0.,0.),p);s.tilt=Some(PenTilt{inclination:angle,azimuth:Some(0.)});s};
        let low=texture.contact_axes(4.,sample(0.,0.));
        let high=texture.contact_axes(4.,sample(1.,0.));
        assert!((low.0-3.4).abs()<1e-12);
        assert_eq!(high,(4.,4.));
        let side=std::f64::consts::FRAC_PI_2;
        let a=texture.contact_axes(4.,sample(0.,side));
        let b=texture.contact_axes(4.,sample(1.,side));
        assert_eq!(a,b);
        assert!(a.0>3.*high.0&&a.1>high.1);
        let mid=texture.contact_axes(4.,sample(0.,side/2.));
        let mid_high=texture.contact_axes(4.,sample(1.,side/2.));
        assert!((mid_high.0-mid.0)/mid_high.0<0.15);
        assert!(texture.transfer(0.9).0>texture.transfer(0.1).0);
        assert!(texture.transfer(0.9).2>texture.transfer(0.1).2);
        let style=DepositStyle{texture,width:4.,contact_width:4.,alpha:1.};
        let s=sample(1.,side);
        assert!((footprint_width(style,Station{sample:s,dx:1.,dy:0.})-a.0).abs()<1e-12);
        assert!((footprint_width(style,Station{sample:s,dx:0.,dy:1.})-a.1).abs()<1e-12);
    }
    #[test]
    fn swept_graphite_mass_responds_to_soft_lead_and_pressure(){
        let soft=Texture{crisp:false,strength:1.,grain:0.32,coverage:0.92,base:0.,edge:0.25,variation:0.55,seed:0,tilt_gain:2.8,pressure_width:0.15,accumulation:1.,hardness:Some(0.)};
        let hard=Texture{hardness:Some(1.),..soft};
        assert!((soft.swept_transfer(1.).2-6.5).abs()<1e-12);
        assert!(soft.swept_transfer(0.2).2<2.);
        assert_eq!(hard.swept_transfer(1.),hard.transfer(1.));
        let ungraded=Texture{hardness:None,..soft};
        assert_eq!(ungraded.swept_transfer(1.),ungraded.transfer(1.));
        for i in 0..10{
            let p=i as f64/10.;
            assert!(soft.swept_transfer(p+0.1).2>soft.swept_transfer(p).2);
        }
        // Averaged paper grain at maximum pressure should be nearly
        // saturated after a complete centerline pass, relative to pigment.
        let (r,l,m)=soft.swept_transfer(1.);
        let pigment=soft.coverage*r*(1.-0.5*l)*(1.-0.5*soft.variation);
        let coverage=1.-(-m*pigment).exp();
        assert!((0.95..0.99).contains(&coverage));
    }
    #[test] fn optical_coverage_saturates(){
        assert_eq!(accumulate(0.,0.2,1.),0.2);
        assert!((accumulate(0.2,0.2,1.)-0.36).abs()<1e-12);
        assert!(accumulate(0.99,0.5,1.)<=1.);
    }
}
