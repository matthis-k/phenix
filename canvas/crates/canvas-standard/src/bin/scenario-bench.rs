//! Release-mode performance replay of all plugin-owned scenarios. Each
//! repetition gets a fresh editor; per-stage samples exclude setup/assertions.
use canvas_core::{Document,Editor,Result,Point,PointerSample,Transform,run_tool_scenario_observed,scenario_replay_groups};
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
    let mut aliases=0;
    for tool in composition.tools(){
        let fixtures=tool.scenarios()?;
        for group in scenario_replay_groups(&fixtures){
            let case=&fixtures[group[0]];
            aliases+=group.len()-1;
            let mut data=Samples::new();
            for iteration in 0..=repeats{
                let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
                let start=Instant::now();
                run_tool_scenario_observed(&mut editor,tool.id(),case,|stage,id,time|{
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
    live_geometry_bench(&mut out,repeats)?;
    document_draft_bench(&mut out,repeats)?;
    parameter_preview_bench(&mut out,repeats)?;
    eprintln!("benchmarked {cases} unique scenario fixtures, {aliases} identical aliases not remeasured, {repeats} measured repeats + one warmup");
    if cases==0{return Err("no scenarios available".into());}
    Ok(())
}

fn spatial_bench(out:&mut impl Write,repeats:usize)->Result<()>{
    let mut seed=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    let tool="phenix.geometry.rectangle-tool";
    seed.apply_gesture(tool,0,&[PointerSample::new(Point::new(0.,0.),1.),PointerSample::new(Point::new(8.,8.),1.)])?;
    if let Some(confirm)=seed.interaction_status(tool)?.and_then(|status|status.confirm){seed.apply(tool,0,confirm)?;}
    // Seed independent painted rectangles, not their unpainted definitions.
    // Keep the original spatial fixture size and every hit/snap assertion.
    let scene=seed.render()?;
    let mut painted=scene.groups.iter().filter(|(_,paths,_)|!paths.is_empty());
    let id=painted.next().and_then(|(_,_,id)|*id).ok_or("painted rectangle benchmark fixture missing")?;
    assert!(painted.next().is_none(),"expected exactly one painted rectangle");
    let object=seed.document().object(id).ok_or("rectangle benchmark object missing")?.clone();
    assert!(object.path_source.is_some(),"expected linked rectangle fixture");
    let mut doc=Document::default();
    let mut built=0;
    for count in [1000usize,10000,100000]{
        while built<count{
            doc.insert_placed(0,&object.type_id,object.schema,object.payload.as_ref().clone(),vec![],
                object.transform.then(Transform::translation(Point::new((built%320) as f64*16.,(built/320) as f64*16.))))?;
            built+=1;
        }
        let mut cold=vec![];let mut build=vec![];
        let probe=Point::new(4.,0.);
        for _ in 0..3{
            let editor=Editor::new(doc.clone(),canvas_standard::contributions()?)?;
            let t=Instant::now();
            let hits=editor.read(tool).hits(probe,2.)?;
            cold.push(t.elapsed().as_secs_f64()*1000.);
            assert_eq!(hits,editor.read(tool).exhaustive().hits(probe,2.)?);
            // The first two broad scans establish demand. Time construction
            // separately instead of conflating it with a cold query.
            editor.read(tool).hits(probe,2.)?;
            let t=Instant::now();let indexed=editor.read(tool).hits(probe,2.)?;
            build.push(t.elapsed().as_secs_f64()*1000.);
            assert_eq!(indexed,hits);
        }
        let mut editor=Editor::new(doc.clone(),canvas_standard::contributions()?)?;
        for _ in 0..3{editor.read(tool).hits(probe,2.)?;}
        let mut indexed=vec![];let mut exhaustive=vec![];
        let mut snap_indexed=vec![];let mut snap_exhaustive=vec![];
        let mut first=vec![];
        for _ in 0..3{editor.read(tool).snap_hit(probe,2.)?;}
        for n in 0..repeats.max(31){
            let index=(n*7919)%count;
            let at=Point::new((index%320) as f64*16.+4.,(index/320) as f64*16.);
            let t=Instant::now();let actual=editor.read(tool).hits(at,2.)?;
            indexed.push(t.elapsed().as_secs_f64()*1000.);
            let t=Instant::now();let reference=editor.read(tool).exhaustive().hits(at,2.)?;
            exhaustive.push(t.elapsed().as_secs_f64()*1000.);
            assert_eq!(actual,reference);
            assert!(!actual.is_empty(),"expected hit in benchmark fixture");
            let t=Instant::now();let picked=editor.read(tool).hit_test(at,2.)?;
            first.push(t.elapsed().as_secs_f64()*1000.);
            assert_eq!(picked,actual.first().copied());
            let t=Instant::now();let snap=editor.read(tool).snap_hit(at,2.)?;
            snap_indexed.push(t.elapsed().as_secs_f64()*1000.);
            let t=Instant::now();let reference=editor.read(tool).exhaustive().snap_hit(at,2.)?;
            snap_exhaustive.push(t.elapsed().as_secs_f64()*1000.);
            let comparable=|hit:Option<canvas_core::SnapHit>|hit.map(|h|(h.point,h.kind,h.distance));
            assert_eq!(comparable(snap),comparable(reference));
        }
        let mut post_edit=vec![];
        for n in 0..repeats{
            let x=6000.+n as f64*20.;
            editor.apply_gesture(tool,0,&[PointerSample::new(Point::new(x,0.),1.),PointerSample::new(Point::new(x+8.,8.),1.)])?;
            if let Some(confirm)=editor.interaction_status(tool)?.and_then(|status|status.confirm){editor.apply(tool,0,confirm)?;}
            let at=Point::new(x+4.,0.);
            let t=Instant::now();let hits=editor.read(tool).hits(at,2.)?;
            post_edit.push(t.elapsed().as_secs_f64()*1000.);
            assert!(!hits.is_empty());
            assert_eq!(hits,editor.read(tool).exhaustive().hits(at,2.)?);
            assert!(editor.undo());
            assert_eq!(editor.read(tool).hits(at,2.)?,editor.read(tool).exhaustive().hits(at,2.)?);
            assert!(editor.read(tool).hits(at,2.)?.is_empty());
        }
        for (stage,mut times) in [("cold_hit",cold),("index_build_and_hit",build),("indexed_hit",indexed),("exhaustive_hit",exhaustive),("indexed_hit_after_edit",post_edit),("frontmost_hit",first),("indexed_snap",snap_indexed),("exhaustive_snap",snap_exhaustive)]{
            times.sort_by(f64::total_cmp);
            writeln!(out,"canvas.spatial\t{count}-objects\tcore\t{stage}\t{tool}\t{}\t{:.6}\t{:.6}\t{:.6}",times.len(),percentile(&times,0.5),percentile(&times,0.95),times[times.len()-1])?;
        }
        out.flush()?;
    }
    Ok(())
}

fn live_geometry_bench(out:&mut impl Write,repeats:usize)->Result<()>{
    let composition=canvas_standard::contributions()?;
    let editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    // Discover freehand tools by capability, never by tool IDs.
    let points:Vec<_>=(0..4096).map(|i|Point::new(i as f64*0.25,40.+(i as f64*0.05).sin()*12.)).collect();
    let samples=canvas_core::scenario_samples("pen",&points);
    for tool in composition.tools().filter(|t|t.requires_finger_ink()&&t.gesture().is_some()){
        let id=tool.id();
        for count in [128usize,1024,4096]{
            let prefix=editor.preview(id,&samples[..count-16])?;
            let history=prefix.history(count-16);
            let mut full=vec![];let mut incremental=vec![];
            for n in 0..=repeats{
                let t=Instant::now();let reference=editor.preview(id,&samples[..count])?;
                let full_ms=t.elapsed().as_secs_f64()*1000.;
                let t=Instant::now();let actual=editor.preview_incremental(id,&samples[..count],Some(&history))?;
                let incremental_ms=t.elapsed().as_secs_f64()*1000.;
                assert_eq!(actual.paths,reference.paths,"{id} {count} paths");
                assert_eq!(actual.groups,reference.groups,"{id} {count} groups");
                assert_eq!(actual.hidden_objects,reference.hidden_objects);
                assert_eq!(actual.object_transforms,reference.object_transforms);
                assert_eq!(actual.view,reference.view);
                assert_eq!(actual.replace_overlay,reference.replace_overlay);
                if n>0{full.push(full_ms);incremental.push(incremental_ms);}
            }
            for (stage,mut times) in [("full_preview",full),("incremental_preview",incremental)]{
                times.sort_by(f64::total_cmp);
                writeln!(out,"{id}\t{count}-samples-last-16\tpen\t{stage}\t{id}\t{}\t{:.6}\t{:.6}\t{:.6}",times.len(),percentile(&times,0.5),percentile(&times,0.95),times[times.len()-1])?;
            }
        }
    }
    out.flush()?;
    Ok(())
}

fn document_draft_bench(out:&mut impl Write,repeats:usize)->Result<()>{
    use std::hint::black_box;
    let mut doc=Document::default();
    for i in 0..100000usize{
        doc.insert(0,"benchmark.object",1,Default::default())?;
        let count=i+1;
        if ![1000,10000,100000].contains(&count){continue;}
        let iterations=repeats.max(15);
        let mut shared=Vec::new();let mut eager=Vec::new();let mut metadata=Vec::new();
        for n in 0..=iterations{
            let t=Instant::now();black_box(doc.clone());let share_ms=t.elapsed().as_secs_f64()*1000.;
            let t=Instant::now();black_box(doc.objects().to_vec());let eager_ms=t.elapsed().as_secs_f64()*1000.;
            let t=Instant::now();let mut draft=doc.clone();draft.rename_layer(0,"Changed".into())?;
            black_box(draft);let metadata_ms=t.elapsed().as_secs_f64()*1000.;
            if n>0{shared.push(share_ms);eager.push(eager_ms);metadata.push(metadata_ms);}
        }
        for (stage,mut times) in [("shared_draft",shared),("eager_object_copy_reference",eager),("metadata_only_draft",metadata)]{
            times.sort_by(f64::total_cmp);
            writeln!(out,"canvas.document\t{count}-objects\tcore\t{stage}\tcanvas.document\t{}\t{:.6}\t{:.6}\t{:.6}",times.len(),percentile(&times,0.5),percentile(&times,0.95),times[times.len()-1])?;
        }
    }
    out.flush()?;
    Ok(())
}

fn parameter_preview_bench(out:&mut impl Write,repeats:usize)->Result<()>{
    use canvas_core::{ParameterKind,SweepRequest,SweepViewport};
    let e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    for tool in ["phenix.ink.pen","phenix.ink.pencil"]{
        let panel=e.parameter_panel(tool)?.ok_or("missing brush panel")?;
        let mut keys=Vec::new();
        for p in &panel.parameters{
            if matches!(&p.kind,ParameterKind::Number{min,max,..} if max>min)&&e.parameter_sweep(tool,p.key,&panel.values,SweepViewport{width:160.,height:36.})?.is_some(){keys.push(p.key);}
        }
        if keys.is_empty(){return Err(format!("no supported numeric preview tracks for {tool}").into());}
        for count in [1usize,10,20]{
            let requests:Vec<_>=(0..count).map(|i|SweepRequest{tool:tool.into(),key:keys[i%keys.len()].into(),values:panel.values.clone(),viewport:SweepViewport{width:160.+i as f64,height:36.}}).collect();
            let mut sequential=vec![];let mut parallel=vec![];
            for n in 0..=repeats{
                let start=Instant::now();
                let a=requests.iter().map(|r|e.parameter_sweep(&r.tool,&r.key,&r.values,r.viewport)).collect::<Result<Vec<_>>>()?;
                let serial_ms=start.elapsed().as_secs_f64()*1000.;
                let start=Instant::now();
                let b=e.parameter_sweeps(&requests).into_iter().collect::<Result<Vec<_>>>()?;
                let parallel_ms=start.elapsed().as_secs_f64()*1000.;
                assert!(a.iter().all(Option::is_some));assert_eq!(a,b);
                if n>0{sequential.push(serial_ms);parallel.push(parallel_ms);}
            }
            for (stage,mut times) in [("preview_serial",sequential),("preview_parallel",parallel)]{
                times.sort_by(f64::total_cmp);
                writeln!(out,"{tool}\t{count}-parameter-tracks\tcore\t{stage}\t{tool}\t{}\t{:.6}\t{:.6}\t{:.6}",times.len(),percentile(&times,0.5),percentile(&times,0.95),times[times.len()-1])?;
            }
        }
    }
    out.flush()?;Ok(())
}
