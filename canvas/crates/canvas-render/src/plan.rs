//! Late CPU coverage planning. Consumes local geometry and view parameters;
//! emits immutable device-space work descriptions, never pixels or resources.
//! A GPU backend can instead consume Ribbon::sections() directly.
use std::collections::{BTreeMap,BTreeSet};
use crate::{coverage::{Tile,Triangle,Vertex},damage::Rect,ribbon::{Chunk,Ribbon,Section}};
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct Affine{pub xx:f64,pub xy:f64,pub yx:f64,pub yy:f64,pub tx:f64,pub ty:f64}
impl Affine{
    pub const IDENTITY:Self=Self{xx:1.,xy:0.,yx:0.,yy:1.,tx:0.,ty:0.};
    pub(crate) fn point(self,x:f64,y:f64)->(f64,f64){(self.xx*x+self.yx*y+self.tx,self.xy*x+self.yy*y+self.ty)}
    pub(crate) fn inverse(self)->Option<Self>{
        if ![self.xx,self.xy,self.yx,self.yy,self.tx,self.ty].iter().all(|v|v.is_finite()){return None;}
        let det=self.xx*self.yy-self.xy*self.yx;
        if !det.is_finite()||det==0.{return None;}
        let xx=self.yy/det;let xy=-self.xy/det;
        let yx=-self.yx/det;let yy=self.xx/det;
        let tx=-(xx*self.tx+yx*self.ty);let ty=-(xy*self.tx+yy*self.ty);
        [xx,xy,yx,yy,tx,ty].iter().all(|v|v.is_finite()).then_some(Self{xx,xy,yx,yy,tx,ty})
    }
    fn vertex(self,s:Section,right:bool)->Vertex{
        let (x,y)=if right{self.point(s.right_x,s.right_y)}else{self.point(s.left_x,s.left_y)};
        Vertex{x,y,alpha:s.alpha}
    }
    pub(crate) fn bounds(self,b:Rect)->Rect{
        let (x,y)=self.point(b.left,b.top);
        [(b.right,b.top),(b.left,b.bottom),(b.right,b.bottom)].into_iter().fold(Rect{left:x,top:y,right:x,bottom:y},|r,(x,y)|{
            let (x,y)=self.point(x,y);r.union(Rect{left:x,top:y,right:x,bottom:y})
        })
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
#[repr(C)]
pub struct TileKey{pub x:i32,pub y:i32}
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct TileWork{pub key:TileKey,pub tile:Tile,pub index_start:usize,pub index_count:usize}
#[derive(Default)]
pub struct CoveragePlan{pub triangles:Vec<Triangle>,pub indices:Vec<usize>,pub tiles:Vec<TileWork>}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Bounds{l:i32,t:i32,r:i32,b:i32}
impl Bounds{
    fn from_tile(tile:Tile)->Option<Self>{
        (tile.width>0&&tile.height>0).then_some(())?;
        Some(Self{l:tile.x,t:tile.y,r:tile.x.checked_add(tile.width)?,b:tile.y.checked_add(tile.height)?})
    }
    fn intersection(self,o:Self)->Option<Self>{
        let b=Self{l:self.l.max(o.l),t:self.t.max(o.t),r:self.r.min(o.r),b:self.b.min(o.b)};
        (b.l<b.r&&b.t<b.b).then_some(b)
    }
    fn union(self,o:Self)->Self{Self{l:self.l.min(o.l),t:self.t.min(o.t),r:self.r.max(o.r),b:self.b.max(o.b)}}
    fn tile(self)->Tile{Tile{x:self.l,y:self.t,width:self.r-self.l,height:self.b-self.t}}
    fn triangle(t:&Triangle)->Self{Self{l:t.left,t:t.top,r:t.right,b:t.bottom}}
}
const SIDE:i32=128;
fn lattice(key:TileKey)->Bounds{
    let x=key.x*SIDE;let y=key.y*SIDE;
    Bounds{l:x,t:y,r:x.saturating_add(SIDE),b:y.saturating_add(SIDE)}
}
/// dirty rectangles are in device pixels, and cached keys must describe
/// complete, unchanged tiles on this same lattice. All work is deterministic.
pub fn ribbon_plan(ribbon:&Ribbon,transform:Affine,width:i32,height:i32,dirty:&[Tile],cached:&[TileKey],tight:bool,cull:bool)->CoveragePlan{
    plan_sections(ribbon.sections(),if cull{ribbon.chunks()}else{&[]},transform,width,height,dirty,cached,tight)
}
/// Non-affine native transforms can submit mapped vertices, preserving the
/// adapter's precise projection convention without bringing Qt into Rust.
pub fn mapped_plan(sections:&[Section],width:i32,height:i32,dirty:&[Tile],tight:bool)->CoveragePlan{
    plan_sections(sections,&[],Affine::IDENTITY,width,height,dirty,&[],tight)
}
fn plan_sections(sections:&[Section],chunks:&[Chunk],transform:Affine,width:i32,height:i32,dirty:&[Tile],cached:&[TileKey],tight:bool)->CoveragePlan{
    let mut plan=CoveragePlan::default();
    let Some(extent)=Bounds::from_tile(Tile{x:0,y:0,width,height})else{return plan;};
    let clipped:Vec<_>=dirty.iter().filter_map(|&t|Bounds::from_tile(t)?.intersection(extent)).collect();
    if !dirty.is_empty()&&clipped.is_empty(){return plan;}
    let dirty=clipped;
    let work=dirty.iter().copied().reduce(Bounds::union).unwrap_or(extent);
    let cached:BTreeSet<_>=cached.iter().copied().collect();
    let mut bins:BTreeMap<TileKey,Vec<usize>>=BTreeMap::new();
    let mut add=|a:Vertex,b:Vertex,c:Vertex|{
        let area=(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x);
        if !area.is_finite()||area.abs()<1e-9{return;}
        let l=a.x.min(b.x).min(c.x).floor().max(0.);
        let t=a.y.min(b.y).min(c.y).floor().max(0.);
        let r=a.x.max(b.x).max(c.x).ceil().min(width as f64);
        let bottom=a.y.max(b.y).max(c.y).ceil().min(height as f64);
        if !(l<r&&t<bottom){return;}
        let Some(bounds)=(Bounds{l:l as i32,t:t as i32,r:r as i32,b:bottom as i32}).intersection(work)else{return;};
        if !dirty.is_empty()&&!dirty.iter().any(|d|d.intersection(bounds).is_some()){return;}
        let index=plan.triangles.len();
        let mut needed=false;
        for y in bounds.t/SIDE..=(bounds.b-1)/SIDE{
            for x in bounds.l/SIDE..=(bounds.r-1)/SIDE{
                let key=TileKey{x,y};
                if cached.contains(&key)||(!dirty.is_empty()&&!dirty.iter().any(|d|d.intersection(lattice(key)).is_some())){continue;}
                bins.entry(key).or_default().push(index);needed=true;
            }
        }
        if needed{plan.triangles.push(Triangle{vertices:[a,b,c],left:bounds.l,top:bounds.t,right:bounds.r,bottom:bounds.b,area});}
    };
    if sections.len()<2{return plan;}
    let mut emit_range=|first:usize,last:usize|{
        let mut a=transform.vertex(sections[first],false);
        let mut b=transform.vertex(sections[first],true);
        for &section in &sections[first+1..=last]{
            let c=transform.vertex(section,false);let d=transform.vertex(section,true);
            add(a,b,c);add(b,c,d);a=c;b=d;
        }
    };
    if !chunks.is_empty(){
        for chunk in chunks{
            let b=transform.bounds(chunk.bounds);
            if b.valid()&&(b.left-1.>=work.r as f64||b.right+1.<=work.l as f64||b.top-1.>=work.b as f64||b.bottom+1.<=work.t as f64){continue;}
            emit_range(chunk.first,chunk.last);
        }
    }else{emit_range(0,sections.len()-1);}
    for (key,indices) in bins{
        let Some(tile)=lattice(key).intersection(extent)else{continue;};
        let bounds=if tight{
            indices.iter().filter_map(|&i|tile.intersection(Bounds::triangle(&plan.triangles[i]))).reduce(Bounds::union)
        }else{Some(tile)};
        let Some(bounds)=bounds.and_then(|b|b.intersection(work))else{continue;};
        let index_start=plan.indices.len();
        plan.indices.extend_from_slice(&indices);
        plan.tiles.push(TileWork{key,tile:bounds.tile(),index_start,index_count:indices.len()});
    }
    plan
}
/// Combine independent coverage plans for one compatible paint run.
/// Rasterize the resulting triangles together, so maximum coverage is
/// evaluated at each subsample before averaging. Never merge already
/// averaged alpha pixels (complementary edge samples would be lost).
/// Callers decide material compatibility and paint order, and provide plans
/// for the same viewport, dirty region and tile lattice.
pub fn union_coverage_plans(plans:impl IntoIterator<Item=CoveragePlan>)->CoveragePlan{
    let mut result=CoveragePlan::default();
    let mut bins:BTreeMap<TileKey,(Bounds,Vec<usize>)>=BTreeMap::new();
    for plan in plans{
        let offset=result.triangles.len();
        result.triangles.extend(plan.triangles);
        for work in plan.tiles{
            let Some(bounds)=Bounds::from_tile(work.tile)else{continue;};
            let (extent,indices)=bins.entry(work.key).or_insert_with(||(bounds,vec![]));
            *extent=extent.union(bounds);
            indices.extend(plan.indices[work.index_start..work.index_start+work.index_count].iter().map(|i|offset+*i));
        }
    }
    for (key,(bounds,indices)) in bins{
        let index_start=result.indices.len();
        let index_count=indices.len();
        result.indices.extend(indices);
        result.tiles.push(TileWork{key,tile:bounds.tile(),index_start,index_count});
    }
    result
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::coverage::rasterize;
    fn render(plan:&CoveragePlan)->Vec<u8>{
        let mut out=vec![0;400*200];
        for work in &plan.tiles{
            let t=work.tile;let mut pixels=vec![0;(t.width*t.height) as usize];
            assert!(rasterize(t,&plan.triangles,&plan.indices[work.index_start..work.index_start+work.index_count],&mut pixels));
            for y in 0..t.height{let start=((t.y+y)*400+t.x) as usize;let src=(y*t.width) as usize;out[start..start+t.width as usize].copy_from_slice(&pixels[src..src+t.width as usize]);}
        }
        out
    }
    #[test]fn independent_strokes_share_maximum_subsample_coverage(){
        let ribbon=Ribbon::prepare(&[20.,30.,20.,50.,0.5,180.,30.,180.,50.,0.5],None,0).unwrap();
        let plan=|transform|ribbon_plan(&ribbon,transform,400,200,&[],&[],true,true);
        let single=render(&plan(Affine::IDENTITY));
        let repeated=union_coverage_plans([plan(Affine::IDENTITY),plan(Affine::IDENTITY)]);
        assert_eq!(render(&repeated),single);
        let shifted=Affine{tx:40.,ty:0.,..Affine::IDENTITY};
        let together=render(&union_coverage_plans([plan(Affine::IDENTITY),plan(shifted)]));
        assert_eq!(together[40*400+40],128);
        assert_eq!(together[40*400+100],128);
        assert_eq!(together[40*400+200],128);
        assert_eq!(together[40*400+240],0);
    }
    #[test]fn union_preserves_complementary_edge_subsamples(){
        let tile=Tile{x:0,y:0,width:1,height:1};
        let triangle=|vertices:[Vertex;3]|{
            let [a,b,c]=vertices;
            Triangle{vertices,left:0,top:0,right:1,bottom:1,area:(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x)}
        };
        let point=|x,y|Vertex{x,y,alpha:1.};
        let make=|tri|CoveragePlan{triangles:vec![tri],indices:vec![0],tiles:vec![TileWork{key:TileKey{x:0,y:0},tile,index_start:0,index_count:1}]};
        let a=triangle([point(0.,0.),point(1.,0.),point(0.,1.)]);
        let b=triangle([point(1.,1.),point(0.,1.),point(1.,0.)]);
        let merged=union_coverage_plans([make(a),make(b)]);
        let mut alpha=[0];
        assert!(rasterize(tile,&merged.triangles,&merged.indices,&mut alpha));
        assert_eq!(alpha,[255]);
    }
    #[test]fn culling_and_tight_work_preserve_coverage(){
        let values:Vec<_>=(0..400).flat_map(|i|{let x=i as f64-30.;let y=80.+(x*0.07).sin()*30.;[x,y-4.,x,y+4.,(i%11) as f64/11.]}).collect();
        let ribbon=Ribbon::prepare(&values,None,0).unwrap();
        for transform in [Affine::IDENTITY,Affine{xx:-0.8,xy:0.3,yx:0.4,yy:1.1,tx:380.,ty:0.}]{
            let reference=ribbon_plan(&ribbon,transform,400,200,&[],&[],false,false);
            let optimized=ribbon_plan(&ribbon,transform,400,200,&[],&[],true,true);
            assert_eq!(render(&reference),render(&optimized));
            let skipped=ribbon_plan(&ribbon,transform,400,200,&[],&[TileKey{x:0,y:0}],true,true);
            assert!(skipped.tiles.iter().all(|w|w.key!=(TileKey{x:0,y:0})));
        }
    }
}
