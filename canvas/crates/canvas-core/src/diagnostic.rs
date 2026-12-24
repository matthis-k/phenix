//! Opt-in semantic recording for a disposable editor. The first format
//! intentionally does not capture native input, prior history, assets, or
//! arbitrary plugin actions (which may access files). Those require their
//! own explicit capture and import policies.
use super::*;
use std::io::{Read, Write as IoWrite};
use std::time::Instant;

const SCHEMA:u32=1;
const MAX_BYTES:usize=32*1024*1024;
const MAX_EVENTS:usize=10_000;
const MAX_SAMPLES:usize=250_000;
const MAX_BUNDLE_BYTES:usize=64*1024*1024;
const MAX_NATIVE_EVENTS:usize=40_000;

#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub enum SemanticCommand{
    Gesture{tool:String,samples:Vec<PointerSample>},
    InvokedGesture{tool:String,samples:Vec<PointerSample>,settings:Value},
    Parameter{tool:String,key:String,value:Value},
    Action{tool:String,input:Value},
    View{view:Viewport},
    Profile{construction:bool},
    ActivateTool{tool:String},
    Precision{factor:f64},
    Extent{width:f64,height:f64},
    Undo,
    Redo,
}
impl SemanticCommand{
    fn validate(&self)->Result<usize>{
        let id=|s:&str|!s.is_empty()&&s.len()<=128&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b));
        match self{
            Self::InvokedGesture{settings,..} if !settings.as_object().is_some_and(|p|
                p.len()<=16&&p.iter().all(|(k,v)|id(k)&&(v.is_number()||v.is_boolean()||v.as_str().is_some_and(|s|id(s)))))=>{
                Err("unsupported diagnostic invocation override".into())
            }
            Self::Gesture{tool,samples}|Self::InvokedGesture{tool,samples,..}=>{
                if !id(tool)||samples.is_empty()||samples.len()>MAX_SAMPLES{return Err("invalid recorded gesture".into());}
                for s in samples{s.validate()?;}
                Ok(samples.len())
            }
            Self::Parameter{tool,key,value}=>{
                // Fixed-size scalar or vector controls, including colors,
                // ranges and enum values; no paths or arbitrary objects.
                let scalar=|v:&Value|v.is_boolean()||v.is_number()||v.as_str().is_some_and(|s|id(s));
                let valid=scalar(value)||value.as_array().is_some_and(|a|a.len()<=8&&a.iter().all(scalar));
                if !id(tool)||!id(key)||!valid{
                    return Err("unsupported diagnostic parameter value".into());
                }
                Ok(0)
            }
            Self::Action{tool,input}=>{
                if !id(tool)||serde_json::to_vec(input)?.len()>16*1024{return Err("invalid or oversized recorded action".into());}
                Ok(0)
            }
            Self::View{view}=>{view.validate()?;Ok(0)}
            Self::Profile{..}=>Ok(0),
            Self::ActivateTool{tool} if id(tool)=>Ok(0),
            Self::ActivateTool{..}=>Err("invalid recorded tool".into()),
            Self::Precision{factor} if (1. ..=2.).contains(factor)=>Ok(0),
            Self::Extent{width,height} if width.is_finite()&&height.is_finite()&&*width>0.&&*height>0.=>Ok(0),
            Self::Precision{..}|Self::Extent{..}=>Err("invalid recorded input configuration".into()),
            Self::Undo|Self::Redo=>Ok(0),
        }
    }
    fn execute(&self,editor:&mut Editor)->Result<bool>{
        match self{
            Self::Gesture{tool,samples}=>editor.apply_gesture(tool,editor.active_layer(),samples),
            Self::InvokedGesture{tool,samples,settings}=>editor.with_gesture_settings(tool,settings,|e|e.apply_gesture(tool,e.active_layer(),samples)),
            Self::Parameter{tool,key,value}=>Ok(editor.update_parameter(tool,key,value.clone())?.changed),
            Self::Action{tool,input}=>{
                if !editor.diagnostic_action_allowed(tool,input){return Err("diagnostic action not authorized".into());}
                editor.apply(tool,editor.active_layer(),input.clone())
            }
            Self::View{view}=>{let changed=editor.view()!=*view;editor.set_view(*view)?;Ok(changed)}
            Self::Profile{construction}=>{
                let profile=if *construction{InteractionProfile::Construction}else{InteractionProfile::Normal};
                let changed=editor.interaction_profile()!=profile;
                editor.set_interaction_profile(profile)?;Ok(changed)
            }
            Self::ActivateTool{tool}=>editor.activate_tool(tool),
            Self::Precision{factor}=>{let changed=editor.input_precision!=*factor;editor.set_input_precision(*factor)?;Ok(changed)}
            Self::Extent{width,height}=>{let changed=editor.screen_extent!=[*width,*height];editor.set_screen_extent(*width,*height)?;Ok(changed)}
            Self::Undo=>Ok(editor.undo()),
            Self::Redo=>Ok(editor.redo()),
        }
    }
}

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(tag="status",rename_all="snake_case",deny_unknown_fields)]
enum Outcome{Success{changed:bool},Error{message:String}}
impl Outcome{
    fn from_result(result:&Result<bool>)->Self{
        match result{Ok(changed)=>Self::Success{changed:*changed},Err(e)=>Self::Error{message:e.to_string()}}
    }
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordedEvent{
    sequence:usize,elapsed_us:u64,duration_us:u64,command:SemanticCommand,
    outcome:Outcome,revision:u64,
}

/// Session state needed by normalized geometry and parameter evaluation.
/// Prior history and clipboard are omitted; crossing the history boundary
/// or performing unsupported actions explicitly marks the trace partial.
/// Transient drafts must be completed before capture starts.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Context{
    view:Viewport,selection:BTreeSet<u64>,active_layer:u64,
    #[serde(default)]
    quick_draw:bool,
    #[serde(default,skip_serializing_if="crate::AuthoringContext::is_artwork")]
    authoring_context:crate::AuthoringContext,
    construction:bool,precision:f64,extent:[f64;2],settings:BTreeMap<String,Value>,
    #[serde(default="default_paper_grid")]
    paper_grid:(u32,f64,f64),
    #[serde(default,skip_serializing_if="Option::is_none")]
    paper_extent:Option<[f64;2]>,
}
fn default_paper_grid()->(u32,f64,f64){paper::PaperGrid::default().configuration()}
impl Context{
    fn from_editor(e:&Editor)->Self{
        Self{view:e.view,selection:e.selection.clone(),active_layer:e.active_layer,
            construction:e.profile.is_construction(),quick_draw:e.quick_draw,authoring_context:e.authoring_context,precision:e.input_precision,extent:e.screen_extent,settings:e.settings.clone(),paper_grid:e.paper_grid.configuration(),paper_extent:e.paper_grid.extent()}
    }
    fn validate(&self,d:&Document)->Result<()>{
        self.view.validate()?;
        let (pattern,x,y)=self.paper_grid;
        if paper::PaperGrid::new(pattern,x,y).is_none_or(|grid|grid.configuration()!=self.paper_grid||self.paper_extent.is_some_and(|extent|grid.within(extent).is_none())){
            return Err("invalid recorded paper grid".into());
        }
        if !(1. ..=2.).contains(&self.precision)||self.extent.iter().any(|v|!v.is_finite()||*v<=0.)
            ||!d.layers().iter().any(|l|l.id==self.active_layer)
            ||self.selection.iter().any(|id|d.editable_object(*id).is_none()){
            return Err("invalid diagnostic context".into());
        }
        Ok(())
    }
    fn restore(&self,e:&mut Editor)->Result<()>{
        self.validate(e.document())?;
        if self.settings.keys().any(|id|e.contributions.tools().all(|t|t.id()!=id)){
            return Err("unknown recorded tool settings".into());
        }
        e.set_view(self.view)?;
        e.set_quick_draw(self.quick_draw);
        let (pattern,x,y)=self.paper_grid;
        let grid=paper::PaperGrid::new(pattern,x,y).ok_or("invalid recorded paper grid")?;
        e.set_paper_grid(self.paper_extent.and_then(|extent|grid.within(extent)).unwrap_or(grid));
        e.set_input_precision(self.precision)?;
        e.set_screen_extent(self.extent[0],self.extent[1])?;
        e.set_interaction_profile(if self.construction{InteractionProfile::Construction}else{InteractionProfile::Normal})?;
        e.authoring_context=self.authoring_context;
        e.settings=self.settings.clone();e.selection=self.selection.clone();e.active_layer=self.active_layer;
        Ok(())
    }
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticRecording{
    schema:u32,build:String,initial:Document,initial_context:Context,events:Vec<RecordedEvent>,
    truncated:bool,partial_reason:Option<String>,final_document:Document,final_context:Context,
}
impl SemanticRecording{
    pub fn event_count(&self)->usize{self.events.len()}
    pub fn build(&self)->&str{&self.build}
    pub fn partial_reason(&self)->Option<&str>{self.partial_reason.as_deref()}
    pub fn truncated(&self)->bool{self.truncated}
    fn validate(&self)->Result<()>{
        if self.schema!=SCHEMA{return Err("unsupported diagnostic schema".into());}
        if self.build.is_empty()||self.build.len()>128{return Err("invalid diagnostic build".into());}
        if self.events.len()>MAX_EVENTS{return Err("diagnostic event budget exceeded".into());}
        for d in [&self.initial,&self.final_document]{
            if d.assets().next().is_some(){return Err("diagnostic v1 cannot capture assets".into());}
            d.validate()?;
        }
        self.initial_context.validate(&self.initial)?;
        self.final_context.validate(&self.final_document)?;
        if self.truncated!=self.partial_reason.is_some(){return Err("invalid diagnostic completeness marker".into());}
        let mut samples=0usize;
        let mut previous=0u64;
        for (i,e) in self.events.iter().enumerate(){
            if e.sequence!=i||e.elapsed_us<previous{return Err("invalid diagnostic event order".into());}
            previous=e.elapsed_us;
            samples=samples.checked_add(e.command.validate()?).ok_or("diagnostic sample overflow")?;
            if samples>MAX_SAMPLES{return Err("diagnostic sample budget exceeded".into());}
        }
        Ok(())
    }
    /// Export only on explicit request. No implicit file or network writes.
    pub fn write(&self,mut output:impl IoWrite)->Result<()>{
        self.validate()?;
        // Bound both allocation and output, even for an oversized snapshot.
        struct Limited{bytes:Vec<u8>}
        impl IoWrite for Limited{
            fn write(&mut self,bytes:&[u8])->std::io::Result<usize>{
                if bytes.len()>MAX_BYTES.saturating_sub(self.bytes.len()){
                    return Err(std::io::Error::other("diagnostic byte budget exceeded"));
                }
                self.bytes.extend_from_slice(bytes);Ok(bytes.len())
            }
            fn flush(&mut self)->std::io::Result<()>{Ok(())}
        }
        let mut buffer=Limited{bytes:Vec::new()};
        serde_json::to_writer(&mut buffer,self)?;
        output.write_all(&buffer.bytes)?;
        Ok(())
    }
    pub fn read(input:impl Read)->Result<Self>{
        let bytes=read_bounded(input,MAX_BYTES)?;
        let trace:Self=serde_json::from_slice(&bytes)?;
        trace.validate()?;Ok(trace)
    }
    /// Initial disposable editor for native adapter replay. The native
    /// frontend owns dispatch and timing, not the semantic executor.
    pub fn native_replay_editor(&self,build:&str,contributions:Contributions)->Result<Editor>{
        self.validate()?;
        if self.build!=build{return Err("diagnostic build mismatch".into());}
        if self.truncated{return Err("partial semantic diagnostic cannot verify native replay".into());}
        let mut editor=Editor::new(self.initial.clone(),contributions)?;
        self.initial_context.restore(&mut editor)?;
        Ok(editor)
    }
    pub fn verify_native_end(&self,editor:&Editor)->Result<()>{
        if self.truncated||editor.document()!=&self.final_document||Context::from_editor(editor)!=self.final_context
            ||editor.document_revision()!=self.events.last().map_or(0,|e|e.revision){
            return Err("native diagnostic final state or revision diverged".into());
        }
        editor.render()?;
        Ok(())
    }
    /// A replay owns a fresh editor and never writes a notebook. Timing is
    /// evidence, not an equality assertion. The exact build is required.
    pub fn replay(&self,build:&str,contributions:Contributions)->Result<Editor>{
        self.replay_observed(build,contributions,|_,_|Ok(()))
    }
    /// Observe the initial state (0), then each successfully verified event.
    /// A debugger can inspect checkpoints without applying commands twice.
    pub fn replay_observed(&self,build:&str,contributions:Contributions,
        mut checkpoint:impl FnMut(usize,&Editor)->Result<()>)->Result<Editor>{
        self.validate()?;
        if self.build!=build{return Err("diagnostic build mismatch".into());}
        if let Some(reason)=&self.partial_reason{return Err(format!("partial diagnostic cannot verify complete replay: {reason}").into());}
        let mut editor=Editor::new(self.initial.clone(),contributions)?;
        // Authorization is checked before executing any imported actions,
        // including those claiming an expected failure.
        for e in &self.events{
            if let SemanticCommand::Action{tool,input}=&e.command{
                if !editor.diagnostic_action_allowed(tool,input){return Err(format!("unauthorized diagnostic action at event {}",e.sequence).into());}
            }
        }
        self.initial_context.restore(&mut editor)?;
        checkpoint(0,&editor)?;
        for e in &self.events{
            let result=e.command.execute(&mut editor);
            let actual=Outcome::from_result(&result);
            if actual!=e.outcome||editor.document_revision()!=e.revision{
                return Err(format!("diagnostic divergence at event {}: expected {:?} revision {}, got {:?} revision {}",e.sequence,e.outcome,e.revision,actual,editor.document_revision()).into());
            }
            checkpoint(e.sequence+1,&editor)?;
        }
        let actual=Context::from_editor(&editor);
        let expected=&self.final_context;
        let mut fields=Vec::new();
        if editor.document()!=&self.final_document{fields.push("document");}
        if actual.view!=expected.view{fields.push("view");}
        if actual.selection!=expected.selection{fields.push("selection");}
        if actual.active_layer!=expected.active_layer{fields.push("active layer");}
        if actual.construction!=expected.construction{fields.push("interaction profile");}
        if actual.precision!=expected.precision{fields.push("input precision");}
        if actual.extent!=expected.extent{fields.push("viewport extent");}
        if actual.settings!=expected.settings{fields.push("tool settings");}
        if actual.paper_grid!=expected.paper_grid{fields.push("paper grid");}
        if actual.paper_extent!=expected.paper_extent{fields.push("paper extent");}
        if fields.is_empty()&&actual!=*expected{fields.push("editor context");}
        if !fields.is_empty(){
            return Err(format!("diagnostic final state diverged: {}",fields.join(", ")).into());
        }
        editor.render()?;
        Ok(editor)
    }
    /// Convert only exact, successful gesture-only recordings from the
    /// default editor context into the existing portable scenario vocabulary.
    /// Rich recordings keep the semantic replay path instead of lossy conversion.
    pub fn to_tool_scenario(&self,method:String,device:String)->Result<ToolScenario>{
        self.validate()?;
        if self.truncated||self.initial!=Document::default()||self.initial_context.view!=Viewport::default()
            ||!self.initial_context.selection.is_empty()||self.initial_context.active_layer!=0
            ||self.initial_context.construction||self.initial_context.precision!=1.
            ||self.initial_context.extent!=[1280.,800.]||!self.initial_context.settings.is_empty()
            ||self.initial_context.paper_grid!=default_paper_grid()||self.initial_context.paper_extent.is_some(){
            return Err("recording needs its initial context; use semantic replay".into());
        }
        let mut steps=Vec::new();
        for event in &self.events{
            let (SemanticCommand::Gesture{tool,samples},Outcome::Success{..})=(&event.command,&event.outcome)else{
                return Err("non-gesture or failed operation needs semantic replay".into());
            };
            steps.push(ScenarioStep::Gesture{tool:Some(tool.clone()),samples:samples.clone()});
        }
        if steps.is_empty(){return Err("empty regression recording".into());}
        steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(self.final_document.objects().len()),
            selection:Some(self.final_context.selection.len()),document:Some(self.final_document.clone()),..Default::default()}));
        Ok(ToolScenario{method,device,steps})
    }
}

fn read_bounded(input:impl Read,limit:usize)->Result<Vec<u8>>{
    let mut bytes=Vec::new();
    input.take(limit as u64+1).read_to_end(&mut bytes)?;
    if bytes.len()>limit{return Err("diagnostic byte budget exceeded".into());}
    Ok(bytes)
}
/// Frontend trace is evidence, never executable input to semantic replay.
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeDiagnosticTrace{
    pub metadata:Value,pub truncated:bool,pub events:Vec<Value>,
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticBundle{
    bundle_schema:u32,pub semantic:SemanticRecording,pub native:NativeDiagnosticTrace,
}
impl DiagnosticBundle{
    pub fn read(input:impl Read)->Result<Self>{
        let bytes=read_bounded(input,MAX_BUNDLE_BYTES)?;
        let bundle:Self=serde_json::from_slice(&bytes)?;
        if bundle.bundle_schema!=1{return Err("unsupported diagnostic bundle schema".into());}
        bundle.semantic.validate()?;
        if !bundle.native.metadata.is_object()||bundle.native.events.len()>MAX_NATIVE_EVENTS{
            return Err("invalid native diagnostic envelope".into());
        }
        let mut previous=0u64;
        for (i,event) in bundle.native.events.iter().enumerate(){
            let elapsed=event["elapsed_us"].as_u64().ok_or("missing native timestamp")?;
            if !event["kind"].as_str().is_some_and(|s|!s.is_empty()&&s.len()<=64)
                ||event["sequence"].as_u64()!=Some(i as u64)||elapsed<previous{
                return Err("invalid native diagnostic event order".into());
            }
            previous=elapsed;
        }
        Ok(bundle)
    }
}
impl Editor{
    pub fn diagnostic_action_allowed(&self,tool:&str,input:&Value)->bool{
        self.contributions.tools.get(tool).is_some_and(|t|t.0.diagnostic_action(input))
    }
}
/// Independent, opt-in capture attached to an existing editor. The live
/// editor remains authoritative; observations never execute a command twice.
pub struct SemanticCapture{
    initial:Document,initial_context:Context,initial_revision:u64,build:String,events:Vec<RecordedEvent>,
    samples:usize,partial_reason:Option<String>,started:Instant,
    initial_undo:usize,initial_redo:usize,
}
fn micros(t:std::time::Duration)->u64{t.as_micros().min(u64::MAX as u128) as u64}
impl SemanticCapture{
    pub fn start(editor:&Editor,build:String)->Result<Self>{
        if editor.document.assets().next().is_some(){return Err("diagnostic v1 cannot capture assets".into());}
        if build.is_empty()||build.len()>128{return Err("invalid diagnostic build".into());}
        if editor.clipboard.is_some()||editor.focus.is_some()||!editor.control_state.is_empty()||editor.selection_pivot.is_some(){
            return Err("diagnostic v1 requires no clipboard or active handles".into());
        }
        for tool in editor.contributions.tools(){
            if editor.interaction_status(tool.id())?.is_some_and(|s|s.pending){
                return Err(format!("finish or cancel the {} draft before recording",tool.label()).into());
            }
        }
        let initial_context=Context::from_editor(editor);
        initial_context.validate(editor.document())?;
        Ok(Self{initial:editor.document.clone(),initial_context,initial_revision:editor.document_revision(),
            build,events:vec![],samples:0,partial_reason:None,started:Instant::now(),initial_undo:editor.undo.len(),initial_redo:editor.redo.len()})
    }
    pub fn mark_partial(&mut self,reason:&str){
        if self.partial_reason.is_none(){self.partial_reason=Some(reason.chars().take(256).collect());}
    }
    pub fn is_complete(&self)->bool{self.partial_reason.is_none()}
    /// Caller supplies the result of the actual editor operation and its
    /// start time. Unsupported input stops complete replay, not editing.
    pub fn observe(&mut self,editor:&Editor,command:SemanticCommand,started:Instant,result:&Result<bool>){
        if !self.is_complete(){return;}
        // History before the start is not copied. Undo/redo after recording
        // began is reproducible until it crosses the initial boundary.
        // On a successful new commit the live editor clears its old redo.
        if matches!(&command,SemanticCommand::Undo)&&matches!(result,Ok(true))&&editor.undo.len()<self.initial_undo{
            self.mark_partial("undo crossed recording start");return;
        }
        if matches!(&command,SemanticCommand::Redo)&&matches!(result,Ok(true))&&editor.redo.len()<self.initial_redo{
            self.mark_partial("redo crossed recording start");return;
        }
        if !matches!(&command,SemanticCommand::Undo|SemanticCommand::Redo)&&editor.redo.is_empty(){self.initial_redo=0;}
        if let SemanticCommand::Action{tool,input}=&command{
            if !editor.diagnostic_action_allowed(tool,input){self.mark_partial("action not authorized for diagnostic replay");return;}
        }
        let Ok(count)=command.validate()else{self.mark_partial("unsupported semantic command");return;};
        if self.events.len()>=MAX_EVENTS||count>MAX_SAMPLES-self.samples{
            self.mark_partial("recording budget exceeded");return;
        }
        let Some(revision)=editor.document_revision().checked_sub(self.initial_revision)else{
            self.mark_partial("editor revision reset");return;
        };
        let elapsed_us=micros(started.saturating_duration_since(self.started));
        self.samples+=count;
        self.events.push(RecordedEvent{sequence:self.events.len(),elapsed_us,duration_us:micros(started.elapsed()),
            command,outcome:Outcome::from_result(result),revision});
    }
    pub fn finish(self,editor:&Editor)->SemanticRecording{
        SemanticRecording{schema:SCHEMA,build:self.build,initial:self.initial,initial_context:self.initial_context,events:self.events,
            truncated:self.partial_reason.is_some(),partial_reason:self.partial_reason,
            final_document:editor.document.clone(),final_context:Context::from_editor(editor)}
    }
}

/// Standalone harness for CI and regression conversion, using the same
/// capture implementation as the host.
pub struct SemanticRecorder{editor:Editor,capture:SemanticCapture}
impl SemanticRecorder{
    pub fn new(initial:Document,contributions:Contributions,build:String)->Result<Self>{
        let editor=Editor::new(initial,contributions)?;
        let capture=SemanticCapture::start(&editor,build)?;
        Ok(Self{editor,capture})
    }
    pub fn editor(&self)->&Editor{&self.editor}
    pub fn execute(&mut self,command:SemanticCommand)->Result<bool>{
        command.validate()?;
        let started=Instant::now();
        let result=command.execute(&mut self.editor);
        self.capture.observe(&self.editor,command,started,&result);
        result
    }
    pub fn finish(self)->SemanticRecording{self.capture.finish(&self.editor)}
}
