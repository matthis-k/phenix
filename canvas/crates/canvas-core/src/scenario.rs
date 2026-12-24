//! Optional plugin-owned, executable scenario fixtures. This vocabulary
//! describes normalized input; native event conversion is tested separately.
use super::*;

/// Open device IDs allow additional frontend/device profiles. The standard
/// pointer profiles replay the same semantic gesture with distinct dynamics.
pub const POINTER_DEVICES:&[&str]=&["mouse","pen","touch","trackpad"];
pub const ACTION_DEVICES:&[&str]=&["mouse","pen","touch","trackpad","keyboard"];

#[derive(Clone,Debug)]
pub struct ScenarioMethod {
    pub id:String,
    pub devices:Vec<String>,
}
impl ScenarioMethod {
    pub fn new(id:impl Into<String>,devices:&[&str])->Self{
        Self{id:id.into(),devices:devices.iter().map(|d|d.to_string()).collect()}
    }
    pub fn pointer(id:impl Into<String>)->Self{Self::new(id,POINTER_DEVICES)}
    pub fn action(id:impl Into<String>)->Self{Self::new(id,ACTION_DEVICES)}
}

/// Every case is independent and starts with an empty editor. A plugin can
/// seed prerequisite objects using ordinary tool gestures/actions.
#[derive(Clone,Debug)]
pub enum ScenarioStep {
    Gesture {tool:Option<String>,samples:Vec<PointerSample>},
    Action {tool:Option<String>,input:Value},
    /// Materialize plugin-owned file fixtures in a private scratch directory.
    FileAction { input:Value, files:Vec<(&'static str,&'static [u8])> },
    Confirm,
    /// Plugin-specific semantic assertions without expanding the core vocabulary.
    Check(fn(&Editor)->Result<()>),
    Expect(ScenarioExpectation),
}
#[derive(Clone,Debug,Default,PartialEq)]
pub struct ScenarioExpectation {
    /// Optional exact semantic snapshot, including object identities.
    pub document:Option<Document>,
    pub objects:Option<usize>,
    pub object_type:Option<String>,
    pub payload:Option<Value>,
    pub transform:Option<Transform>,
    pub layers:Option<usize>,
    pub clipboard:Option<bool>,
    pub focus_slot:Option<String>,
    pub construction:Option<Value>,
    pub selection:Option<usize>,
    pub view_changed:Option<bool>,
    pub pending:Option<bool>,
}
#[derive(Clone,Debug)]
pub struct ToolScenario {
    pub method:String,
    pub device:String,
    pub steps:Vec<ScenarioStep>,
}
impl ScenarioStep{
    fn same_replay(&self,other:&Self)->bool{
        match (self,other){
            (Self::Gesture{tool:a,samples:x},Self::Gesture{tool:b,samples:y})=>a==b&&x==y,
            (Self::Action{tool:a,input:x},Self::Action{tool:b,input:y})=>a==b&&x==y,
            (Self::FileAction{input:a,files:x},Self::FileAction{input:b,files:y})=>a==b&&x==y,
            (Self::Confirm,Self::Confirm)=>true,
            (Self::Check(a),Self::Check(b))=>std::ptr::fn_addr_eq(*a,*b),
            (Self::Expect(a),Self::Expect(b))=>a==b,
            _=>false,
        }
    }
}
/// Share only exact normalized replays of the same semantic method.
/// Device labels are metadata; pressure, tilt, time, tool IDs, actions
/// and assertions all remain part of replay identity. Native adapter
/// checks are deliberately separate. Keep first occurrence as canonical.
pub fn scenario_replay_groups(cases:&[ToolScenario])->Vec<Vec<usize>>{
    let mut groups:Vec<Vec<usize>>=Vec::new();
    for (i,case) in cases.iter().enumerate(){
        if let Some(group)=groups.iter_mut().find(|g|{
            let other=&cases[g[0]];
            case.method==other.method&&case.steps.len()==other.steps.len()
                &&case.steps.iter().zip(&other.steps).all(|(a,b)|a.same_replay(b))
        }){group.push(i);}else{groups.push(vec![i]);}
    }
    groups
}
/// Reusable normalized device fixture helper; this does not claim hardware
/// coverage. Pen input carries pressure/tilt, mouse/trackpad/touch use unit
/// pressure, all carry deterministic timestamps.
pub fn scenario_samples(device:&str,points:&[Point])->Vec<PointerSample>{
    points.iter().enumerate().map(|(i,p)|{
        let fraction=i as f64/(points.len().saturating_sub(1).max(1) as f64);
        let mut s=PointerSample::new(*p,if device=="pen"{0.25+0.65*fraction}else{1.});
        s.time_ms=Some(i as f64*8.);
        if device=="pen"{s.tilt=Some(PenTilt{inclination:0.35+0.15*fraction,azimuth:Some(0.6)});}
        s
    }).collect()
}
pub fn scenario_gesture(device:&str,points:&[Point])->ScenarioStep{
    ScenarioStep::Gesture{tool:None,samples:scenario_samples(device,points)}
}
/// Coordinate-only semantic gesture; use only for tools that ignore
/// pressure, tilt and timing. Device adapter coverage is separate.
pub fn scenario_position_gesture(points:&[Point])->ScenarioStep{
    scenario_gesture("mouse",points)
}
fn file_action(editor:&mut Editor,tool:&str,input:&Value,files:&[(&str,&[u8])])->Result<()>{
    use std::sync::atomic::{AtomicU64,Ordering};
    static NEXT:AtomicU64=AtomicU64::new(0);
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let root=std::env::temp_dir().join(format!("canvas-fixture-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
    std::fs::create_dir(&root)?;
    let scratch=Scratch(root);
    let mut paths=BTreeMap::new();
    for (name,bytes) in files{
        let path=std::path::Path::new(name);
        if path.components().count()!=1||!matches!(path.components().next(),Some(std::path::Component::Normal(_))){return Err("invalid fixture filename".into());}
        let dest=scratch.0.join(path);
        std::fs::write(&dest,bytes)?;
        paths.insert(format!("fixture:{name}"),dest.to_string_lossy().into_owned());
    }
    fn resolve(v:&mut Value,paths:&BTreeMap<String,String>)->Result<()>{
        match v{
            Value::String(s) if s.starts_with("fixture:")=>*s=paths.get(s).ok_or("unknown file fixture")?.clone(),
            Value::Array(a)=>for x in a{resolve(x,paths)?;},
            Value::Object(o)=>for x in o.values_mut(){resolve(x,paths)?;},
            _=>{}
        }
        Ok(())
    }
    let mut input=input.clone();resolve(&mut input,&paths)?;
    editor.apply(tool,editor.active_layer(),input)?;
    Ok(())
}
pub fn run_tool_scenario(editor:&mut Editor,tool:&str,case:&ToolScenario)->Result<()>{
    run_tool_scenario_observed(editor,tool,case,|_,_,_|{})
}
/// Observe successful operations without timing editor creation, fixture
/// generation or assertions. Both correctness and performance replay use
/// exactly the same executable scenario.
pub fn run_tool_scenario_observed(editor:&mut Editor,tool:&str,case:&ToolScenario,mut observe:impl FnMut(&str,&str,std::time::Duration))->Result<()>{
    use std::time::Instant;
    macro_rules! timed {($stage:expr,$id:expr,$expr:expr)=>{{
        let start=Instant::now();
        let value=$expr?;
        observe($stage,$id,start.elapsed());
        value
    }};}
    let initial_view=editor.view();
    let mut assertions=0;
    for step in &case.steps{
        match step{
            ScenarioStep::Gesture{tool:target,samples}=>{
                let id=target.as_deref().unwrap_or(tool);
                // Check the preview path as well as final gesture execution.
                if samples.len()>1{timed!("preview_partial",id,editor.preview(id,&samples[..samples.len()-1]));}
                timed!("preview",id,editor.preview(id,samples));
                timed!("commit",id,editor.apply_gesture(id,editor.active_layer(),samples));
            }
            ScenarioStep::Action{tool:target,input}=>{
                let id=target.as_deref().unwrap_or(tool);
                timed!("action",id,editor.apply(id,editor.active_layer(),input.clone()));
            }
            ScenarioStep::FileAction{input,files}=>{timed!("file_action",tool,file_action(editor,tool,input,files));},
            ScenarioStep::Confirm=>{
                let input=editor.interaction_status(tool)?.and_then(|s|s.confirm).ok_or("scenario expected a confirmable draft")?;
                timed!("confirm",tool,editor.apply(tool,editor.active_layer(),input));
            }
            ScenarioStep::Check(check)=>{assertions+=1;check(editor)?;}
            ScenarioStep::Expect(e)=>{
                assertions+=1;
                if e.document.as_ref().is_some_and(|d|d!=editor.document()){return Err("unexpected scenario document snapshot".into());}
                let objects=editor.document().objects();
                if e.objects.is_some_and(|n|objects.len()!=n){return Err(format!("expected {:?} objects, got {}",e.objects,objects.len()).into());}
                if let Some(id)=&e.object_type{
                    if !objects.last().is_some_and(|o|&o.type_id==id){return Err(format!("expected final object type {id}").into());}
                }
                if let Some(payload)=&e.payload{
                    if !objects.last().is_some_and(|o|o.payload.as_ref()==payload){return Err("unexpected object payload".into());}
                }
                if let Some(transform)=e.transform{
                    if !objects.last().is_some_and(|o|o.transform==transform){return Err("unexpected object transform".into());}
                }
                if e.layers.is_some_and(|n|editor.document().layers().len()!=n){return Err("unexpected layer count".into());}
                if let Some(slot)=&e.focus_slot{if !editor.focus.as_ref().is_some_and(|f|&f.slot==slot){return Err("unexpected focused slot".into());}}
                if e.clipboard.is_some_and(|has|editor.clipboard().is_some()!=has){return Err("unexpected clipboard state".into());}
                if let Some(method)=&e.construction{
                    if !objects.last().is_some_and(|o|o.construction.as_ref()==Some(method)){return Err("unexpected stored construction method".into());}
                }
                if e.selection.is_some_and(|n|editor.selection().len()!=n){return Err("unexpected selection count".into());}
                if e.view_changed.is_some_and(|changed|(editor.view()!=initial_view)!=changed){return Err("unexpected viewport change".into());}
                if let Some(pending)=e.pending{
                    if editor.interaction_status(tool)?.is_some_and(|s|s.pending)!=pending{return Err("unexpected pending state".into());}
                }
            }
        }
    }
    if assertions==0{return Err("scenario has no assertions".into());}
    // Verify that the resulting document is renderable, including overlays.
    timed!("render",tool,editor.render());timed!("overlay",tool,editor.overlay(tool));
    Ok(())
}

#[cfg(test)]
#[test]
fn normalized_replay_groups_keep_distinct_dynamics_and_methods(){
    let points=[Point::new(0.,0.),Point::new(10.,20.)];
    let mut cases:Vec<_>=POINTER_DEVICES.iter().map(|device|ToolScenario{
        method:"drag".into(),device:(*device).into(),
        steps:vec![scenario_gesture(device,&points),ScenarioStep::Expect(ScenarioExpectation{objects:Some(1),..Default::default()})]
    }).collect();
    assert_eq!(scenario_replay_groups(&cases),vec![vec![0,2,3],vec![1]]);
    let mut different=cases[0].clone();
    different.steps.push(ScenarioStep::Confirm);
    cases.push(different);
    let mut other=cases[0].clone();other.method="alternative".into();cases.push(other);
    assert_eq!(scenario_replay_groups(&cases),vec![vec![0,2,3],vec![1],vec![4],vec![5]]);
}

#[cfg(test)]
#[test]
fn coordinate_only_scenarios_share_all_pointer_devices(){
    let points=[Point::new(0.,0.),Point::new(10.,20.)];
    let cases:Vec<_>=POINTER_DEVICES.iter().map(|device|ToolScenario{
        method:"drag".into(),device:(*device).into(),
        steps:vec![scenario_position_gesture(&points),ScenarioStep::Expect(ScenarioExpectation{objects:Some(1),..Default::default()})]
    }).collect();
    assert_eq!(scenario_replay_groups(&cases),vec![vec![0,1,2,3]]);
}
