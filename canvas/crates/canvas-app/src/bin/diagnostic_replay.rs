//! Local/CI semantic replay; never writes the source notebook or executes
//! native trace data. Run with the revision of the recorded application.
use canvas_core::{DiagnosticBundle,Result,SemanticRecording};
use std::io::Read;
fn run()->Result<()>{
    let args:Vec<_>=std::env::args_os().skip(1).collect();
    if args.len()!=2{return Err("usage: diagnostic_replay <build-revision> <recording.json>".into());}
    let build=args[0].to_str().ok_or("invalid build revision")?;
    let file=std::fs::File::open(&args[1])?;
    let mut bytes=Vec::new();
    file.take(64*1024*1024+1).read_to_end(&mut bytes)?;
    if bytes.len()>64*1024*1024{return Err("diagnostic bundle exceeds byte budget".into());}
    let semantic=match DiagnosticBundle::read(bytes.as_slice()){
        Ok(bundle)=>{
            eprintln!("native events: {}, truncated: {}",bundle.native.events.len(),bundle.native.truncated);
            bundle.semantic
        }
        Err(bundle_error)=>SemanticRecording::read(bytes.as_slice()).map_err(|e|format!("bundle: {bundle_error}; semantic: {e}"))?,
    };
    eprintln!("build: {}, semantic events: {}, partial: {:?}",semantic.build(),semantic.event_count(),semantic.partial_reason());
    let editor=semantic.replay_observed(build,canvas_standard::contributions()?,|step,editor|{
        println!("{}",serde_json::json!({"checkpoint":step,"revision":editor.document_revision(),
            "objects":editor.document().objects().len(),"selection":editor.selection()}));Ok(())
    })?;
    println!("{}",serde_json::json!({"verified":true,"document":editor.document(),"view":editor.view()}));
    Ok(())
}
fn main(){
    if let Err(e)=run(){eprintln!("diagnostic replay: {e}");std::process::exit(1);}
}
