//! Release-mode performance replay of all plugin-owned scenarios. Each
//! repetition gets a fresh editor; per-stage samples exclude setup/assertions.
use canvas_core::{Document,Editor,Result,Point,PointerSample,Transform,run_tool_scenario_observed};
use std::{collections::BTreeMap,io::Write,time::Instant};
type Samples=BTreeMap<(String,String),Vec<f64>>;
fn percentile(sorted:&[f64],q:f64)->f64{
    sorted[((q*sorted.len() as f64).ceil() as usize).saturating_sub(1).min(sorted.len()-1)]
}
fn main()->Result<()>{
    let repeats=std::env::var("CANVAS_BENCH_REPEATS").ok().map(|s|s.parse::<usize>()).transpose()?.unwrap_or(15);
    if !(3..=100).contains(&repeats){return Err("bench repetitions must be 3..=100".into());}
    let composition=canvas_standard::contributions()?;
    let mut out=std::io::BufWriter::new(std::io::stdout().lock());
    writeln!(out,"tool\tmethod\tdevice\tstage\toperation_tool\titerations\tp50_ms\tp95_ms\tmax_ms")?;
    let mut cases=0;
    for tool in composition.tools(){
        for case in tool.scenarios()?{
            let mut data=Samples::new();
            for iteration in 0..=repeats{
                let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
                let start=Instant::now();
                run_tool_scenario_observed(&mut editor,tool.id(),&case,|stage,id,time|{
                    if iteration>0{
                        data.entry((stage.into(),id.into())).or_default().push(time.as_secs_f64()*1000.);
                    }
                }).map_err(|e|format!("{}/{}/{}: {e}",tool.id(),case.method,case.device))?;
                if iteration>0{data.entry(("workflow_total".into(),tool.id().into())).or_default().push(start.elapsed().as_secs_f64()*1000.);}
            }
            for ((stage,id),mut times) in data{
                times.sort_by(f64::total_cmp);
                writeln!(out,"{}\t{}\t{}\t{}\t{}\t{}\t{:.6}\t{:.6}\t{:.6}",tool.id(),case.method,case.device,stage,id,times.len(),percentile(&times,0.5),percentile(&times,0.95),times[times.len()-1])?;
            }
            out.flush()?;
            cases+=1;
        }
    }
    spatial_bench(&mut out,repeats)?;
    eprintln!("benchmarked {cases} scenario fixtures, {repeats} measured repeats + one warmup");
    if cases==0{return Err("no scenarios available".into());}
    Ok(())
}

fn spatial_bench(out:&mut impl Write,repeats:usize)->Result<()>{
    let mut seed=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    let tool="phenix.geometry.rectangle-tool";
    seed.apply_gesture(tool,0,&[PointerSample::new(Point::new(0.,0.),1.),PointerSample::new(Point::new(8.,8.),1.)])?;
    let object=seed.document().objects().first().ok_or("rectangle benchmark fixture missing")?.clone();
    let mut doc=Document::default();
    let mut built=0;
    for count in [1000usize,10000,100000]{
        while built<count{
            doc.insert_placed(0,&object.type_id,object.schema,object.payload.as_ref().clone(),vec![],
                object.transform.then(Transform::translation(Point::new((built%320) as f64*16.,(built/320) as f64*16.))))?;
            built+=1;
        }
        let mut cold=vec![];
        let probe=Point::new(4.,0.);
        for _ in 0..3{
            let editor=Editor::new(doc.clone(),canvas_standard::contributions()?)?;
            let t=Instant::now();
            let hits=editor.read(tool).hits(probe,2.)?;
            cold.push(t.elapsed().as_secs_f64()*1000.);
            assert_eq!(hits,editor.read(tool).exhaustive().hits(probe,2.)?);
        }
        let mut editor=Editor::new(doc.clone(),canvas_standard::contributions()?)?;
        editor.read(tool).hits(probe,2.)?;
        let mut indexed=vec![];let mut exhaustive=vec![];
        for n in 0..repeats.max(31){
            let index=(n*7919)%count;
            let at=Point::new((index%320) as f64*16.+4.,(index/320) as f64*16.);
            let t=Instant::now();let actual=editor.read(tool).hits(at,2.)?;
            indexed.push(t.elapsed().as_secs_f64()*1000.);
            let t=Instant::now();let reference=editor.read(tool).exhaustive().hits(at,2.)?;
            exhaustive.push(t.elapsed().as_secs_f64()*1000.);
            assert_eq!(actual,reference);
            assert!(!actual.is_empty(),"expected hit in benchmark fixture");
        }
        let mut post_edit=vec![];
        for n in 0..repeats{
            let x=6000.+n as f64*20.;
            editor.apply_gesture(tool,0,&[PointerSample::new(Point::new(x,0.),1.),PointerSample::new(Point::new(x+8.,8.),1.)])?;
            let at=Point::new(x+4.,0.);
            let t=Instant::now();let hits=editor.read(tool).hits(at,2.)?;
            post_edit.push(t.elapsed().as_secs_f64()*1000.);
            assert!(!hits.is_empty());
            assert_eq!(hits,editor.read(tool).exhaustive().hits(at,2.)?);
            assert!(editor.undo());
            assert_eq!(editor.read(tool).hits(at,2.)?,editor.read(tool).exhaustive().hits(at,2.)?);
            assert!(editor.read(tool).hits(at,2.)?.is_empty());
        }
        for (stage,mut times) in [("index_build_and_hit",cold),("indexed_hit",indexed),("exhaustive_hit",exhaustive),("indexed_hit_after_edit",post_edit)]{
            times.sort_by(f64::total_cmp);
            writeln!(out,"canvas.spatial\t{count}-objects\tcore\t{stage}\t{tool}\t{}\t{:.6}\t{:.6}\t{:.6}",times.len(),percentile(&times,0.5),percentile(&times,0.95),times[times.len()-1])?;
        }
        out.flush()?;
    }
    Ok(())
}
