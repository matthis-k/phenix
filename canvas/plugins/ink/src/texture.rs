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
}
impl Texture{
    pub fn validate(self)->Result<()>{
        if !(0.1..=20.).contains(&self.grain) ||
           [self.strength,self.coverage,self.base,self.edge,self.variation].into_iter().any(|v|!(0. ..=1.).contains(&v)){
            return Err("invalid procedural texture".into());
        }
        Ok(())
    }
    /// Smooth pigment is independent of grain intensity. Zero means no base.
    pub fn base_factor(self)->f64{self.base}
}

const LEVELS:usize=16;
const MAX_STATIONS:usize=65536;
const MAX_LANES:usize=24;
const SIZES:usize=3;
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
    out:&mut Vec<Primitive>
)->Result<()>{
    texture.validate()?;
    if texture.strength==0.||texture.coverage==0.{return Ok(());}
    let first=&samples[0];
    let mut polyline=vec![(first.position,first.pressure)];
    for (i,command) in segments.enumerate(){
        let a=&samples[i];let b=&samples[i+1];
        match command{
            PathCommand::Cubic(c,d,e)=>{
                // Fixed bounded subdivision avoids input-dependent unbounded work.
                for j in 1..=8{
                    let t=j as f64/8.;
                    polyline.push((cubic(a.position,c,d,e,t),a.pressure+(b.pressure-a.pressure)*t));
                }
            }
            _=>polyline.push((b.position,b.pressure))
        }
    }
    let total:f64=polyline.windows(2).map(|w|distance(w[0].0,w[1].0)).sum();
    if !total.is_finite(){return Err("invalid texture length".into());}
    let grain=texture.grain.min(width).max(0.05);
    // Fixed physical spacing: lengthening a stroke must not move deposited grain.
    // Wide brushes use coarser individual grains to keep the work bounded.
    let grain=grain.max(width/MAX_LANES as f64);
    let step=grain*0.75;
    if total/step>MAX_STATIONS as f64{return Err("texture stroke exceeds deposition budget".into());}
    let mut buckets:[[Vec<PathCommand>;LEVELS];SIZES]=std::array::from_fn(|_|std::array::from_fn(|_|vec![]));
    let mut station=0usize;
    let mut emit=|p:Point,pressure:f64,dx:f64,dy:f64|{
        let w=width_at(pressure);
        let dab=grain.min(w).max(0.001);
        let radius=((w-dab)/2.).max(0.);
        let lanes=((w/grain).ceil() as usize).clamp(1,MAX_LANES);
        for lane in 0..lanes{
            let seed=texture.seed ^ (station as u64).wrapping_mul(0xd6e8feb86659fd93) ^ (lane as u64).wrapping_mul(0xa0761d6478bd642f);
            let transverse=2.*((lane as f64+unit(seed))/lanes as f64)-1.;
            // Pressure recruits more paper contact sites; no time input.
            let probability=texture.coverage*(0.10+0.90*pressure.sqrt());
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
            let pigment=1.-texture.edge*transverse.abs();
            let noise=1.-texture.variation*(1.-tooth);
            let alpha=(alpha_at(pressure)*texture.strength*pigment*noise).clamp(0.,1.);
            let level=(alpha*LEVELS as f64).round() as usize;
            if level==0{continue;}
            let size=((dab/grain* (0.35+0.65*unit(seed^0x589965cc75374cc3)))*SIZES as f64).ceil() as usize;
            let commands=&mut buckets[size.clamp(1,SIZES)-1][level.min(LEVELS)-1];
            commands.push(PathCommand::Move(q));
            commands.push(PathCommand::Line(Point::new(q.x+dx*0.001,q.y+dy*0.001)));
        }
        station+=1;
    };
    let mut traveled=0.;
    let mut next=0.;
    if total==0.{emit(first.position,first.pressure,1.,0.);}
    else{
        for pair in polyline.windows(2){
            let (a,pa)=pair[0];let (b,pb)=pair[1];
            let len=distance(a,b);
            if len<=0.{continue;}
            let dx=(b.x-a.x)/len;let dy=(b.y-a.y)/len;
            while next<=traveled+len&&next<=total{
                let t=((next-traveled)/len).clamp(0.,1.);
                emit(lerp(a,b,t),pa+(pb-pa)*t,dx,dy);
                next+=step;
            }
            traveled+=len;
        }
    }
    for (size,levels) in buckets.into_iter().enumerate(){
        for (i,commands) in levels.into_iter().enumerate(){
            if !commands.is_empty(){
                out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color,width:grain*(size+1) as f64/SIZES as f64,opacity:(i+1) as f64/LEVELS as f64})});
            }
        }
    }
    Ok(())
}
