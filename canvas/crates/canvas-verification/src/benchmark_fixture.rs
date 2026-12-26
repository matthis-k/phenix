//! Reproducible, saved documents for the real frontend benchmark.
//! Templates are generated using the ordinary plugin gesture API; the
//! bulk placement step avoids recording 100k undo transactions.
use canvas_core::notebook::Notebook;
use canvas_core::{Document,Editor,Object,Point,PointerSample,Result,Transform};
use std::path::PathBuf;
struct Rng(u64);
impl Rng{
    fn next(&mut self)->u64{
        self.0=self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z=self.0;z=(z^(z>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z=(z^(z>>27)).wrapping_mul(0x94d049bb133111eb);z^(z>>31)
    }
    fn unit(&mut self)->f64{(self.next()>>11) as f64/(1u64<<53) as f64}
}
fn template(tool:&str,n:usize,variant:usize)->Result<Object>{
    let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    let mut samples=Vec::with_capacity(n);
    for i in 0..n{
        let t=i as f64/(n-1) as f64;
        let x=64.*t;
        let y=20.+(t*(variant+1) as f64*std::f64::consts::TAU).sin()*12.;
        samples.push(PointerSample::new(Point::new(x,y),0.3+0.6*t));
    }
    editor.apply_gesture(tool,0,&samples)?;
    if let Some(confirm)=editor.interaction_status(tool)?.and_then(|s|s.confirm){editor.apply(tool,0,confirm)?;}
    editor.document().objects().first().cloned().ok_or_else(||format!("benchmark template missing: {tool}").into())
}
pub fn write_fixture(path:PathBuf,visible:usize,remote:usize,detail:usize,seed:u64,randomized:bool,mixed_remote:bool)->Result<()>{
    if path.exists()||visible>4096||remote>100000||!(2..=512).contains(&detail){
        return Err("invalid benchmark fixture request (requires a new path)".into());
    }
    let mut templates=Vec::new();
    for variant in 0..3{
        for tool in ["phenix.ink.pen","phenix.ink.pencil","phenix.ink.highlighter"]{
            templates.push(template(tool,detail,variant)?);
        }
    }
    let simple=template("phenix.ink.pen",2,0)?;
    // Distant content uses ordinary lightweight pen paths unless the
    // workload explicitly exercises remote mixed compositing barriers.
    let mut document=Document::default();
    let mut rng=Rng(seed);
    for i in 0..visible+remote{
        let local=i<visible;
        let j=if local{i}else{i-visible};
        let object=if local||mixed_remote{
            &templates[if randomized{(rng.next()%templates.len() as u64) as usize}else{j%templates.len()}]
        }else{&simple};
        let (x,y,scale,angle)=if local{
            if randomized{
                (24.+rng.unit()*540.,24.+rng.unit()*390.,0.25+rng.unit()*1.3,(rng.unit()-0.5)*1.5)
            }else{
                (24.+(j%16) as f64*35.,24.+((j/16)%14) as f64*29.,0.6+(j%4) as f64*0.2,0.)
            }
        }else if randomized{
            (4096.+rng.unit()*16384.,4096.+rng.unit()*16384.,0.3+rng.unit()*2.,(rng.unit()-0.5)*3.)
        }else{
            (4096.+(j%320) as f64*96.,4096.+(j/320) as f64*96.,0.7+(j%3) as f64*0.3,0.)
        };
        let (sin,cos)=angle.sin_cos();
        let placed=Transform([scale*cos,scale*sin,-scale*sin,scale*cos,x,y]);
        document.insert_placed(0,&object.type_id,object.schema,object.payload.as_ref().clone(),vec![],object.transform.then(placed))?;
    }
    Notebook::create_with_document(path,Default::default(),&document)?;
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn generator_is_reproducible_and_keeps_local_prefix(){
        let dir=std::env::temp_dir().join(format!("canvas-benchmark-fixture-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a=dir.join("a.canvas");let b=dir.join("b.canvas");
        let _=std::fs::remove_file(&a);let _=std::fs::remove_file(&b);
        write_fixture(a.clone(),24,0,8,42,true,false).unwrap();
        write_fixture(b.clone(),24,100,8,42,true,false).unwrap();
        let da=Notebook::open(&a).unwrap().active_page().unwrap().document;let db=Notebook::open(&b).unwrap().active_page().unwrap().document;
        assert_eq!(da.objects(),&db.objects()[..24]);
        assert_eq!(db.objects().len(),124);
        assert!(write_fixture(a.clone(),24,0,8,42,true,false).is_err());
        let _=std::fs::remove_dir_all(dir);
    }
}
