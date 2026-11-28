//! Release-mode performance replay of all plugin-owned scenarios. Each
//! repetition gets a fresh editor; per-stage samples exclude setup/assertions.
use canvas_core::{Document,Editor,Result,run_tool_scenario_observed};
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
    eprintln!("benchmarked {cases} scenario fixtures, {repeats} measured repeats + one warmup");
    if cases==0{return Err("no scenarios available".into());}
    Ok(())
}
