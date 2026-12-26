//! Device-neutral input routing; independent of Qt, Android, tools and documents.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Mode { Hold, Select, Toggle, Action }

/// Namespaced device and signal IDs are open strings. A chord is a set, not
/// an event sequence; empty devices match every device. Exact modifiers are
/// useful for keyboard shortcuts without excluding unrelated pointer signals.
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct Binding {
    pub chord: Vec<String>,
    #[serde(default)] pub devices: Vec<String>,
    #[serde(default)] pub tools: Vec<String>,
    pub mode: Mode,
    pub target: String,
    #[serde(default)] pub input: Value,
    #[serde(default)] pub priority: i32,
    #[serde(default)] pub exact_modifiers: bool,
    #[serde(default)] pub allow_during_gesture: bool,
}
impl Binding {
    pub fn new(chord:&[&str],devices:&[&str],mode:Mode,target:&str,priority:i32)->Self {
        Self { chord:chord.iter().map(|s|s.to_string()).collect(),
            devices:devices.iter().map(|s|s.to_string()).collect(),tools:vec![],mode,
            target:target.into(),input:Value::Null,priority,exact_modifiers:false,allow_during_gesture:false }
    }
    /// A binding for every device that other modifiers do not trigger.
    pub fn shortcut(chord:&[&str],mode:Mode,target:&str,priority:i32)->Self {
        Self{exact_modifiers:true,..Self::new(chord,&[],mode,target,priority)}
    }
    pub fn with_input(self,input:Value)->Self{Self{input,..self}}
}
/// Commands of the application itself. Plugins add the bindings of their tools.
pub fn application_bindings()->Vec<Binding>{
    let mut bindings=vec![
        Binding::shortcut(&["key.enter"],Mode::Action,"app.confirm",30),
        Binding{allow_during_gesture:true,..Binding::shortcut(&["key.escape"],Mode::Action,"app.cancel",30)},
    ];
    for (tap,target) in [("touch.tap2","app.undo"),("touch.tap3","app.redo")]{
        bindings.push(Binding{devices:vec!["touch".into()],..Binding::shortcut(&[tap],Mode::Action,target,30)});
    }
    for modifier in COMMAND_MODIFIERS{
        for (chord,target) in [
            (&[modifier,"key.z"][..],"app.undo"),
            (&[modifier,"mod.shift","key.z"],"app.redo"),
            (&[modifier,"key.y"],"app.redo"),
            (&[modifier,"key.s"],"app.save"),
        ]{bindings.push(Binding::shortcut(chord,Mode::Action,target,40));}
    }
    bindings
}
/// The modifiers that start a command on some platform.
pub const COMMAND_MODIFIERS:[&str;2]=["mod.ctrl","mod.meta"];

#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Frame {
    pub device: String,
    pub signals: BTreeSet<String>,
    pub active_tool: String,
    pub busy: bool,
}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(tag="kind",rename_all="snake_case")]
pub enum Effect { Select { target:String }, Action { target:String,input:Value } }
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct Resolution {
    pub tool:String,
    pub hold:Vec<String>,
    /// Optional invocation payload from the winning hold binding. The
    /// host latches it at gesture start; it is not a persistent setting
    /// mutation and release must not change an in-flight invocation.
    #[serde(default)]
    pub hold_input:Value,
    pub effects:Vec<Effect>,
    pub consumed:bool,
    pub consumed_signals:Vec<String>,
}
/// Stable contact identity and logical-screen position, including releases.
#[derive(Debug,Clone,Copy,Deserialize)]
pub struct TapContact { pub id:i64,pub x:f64,pub y:f64,pub released:bool }

/// A short stationary multi-contact chord. Recognize on final release only.
/// A canceled, moved, long or interrupted sequence cannot rearm until begin.
#[derive(Default)]
struct TouchTap { sequence:Option<TapSequence> }
struct TapSequence {
    started:u64,
    origins:BTreeMap<i64,(f64,f64)>,
    released:BTreeSet<i64>,
}
impl TouchTap {
    fn update(&mut self,phase:i32,time:u64,contacts:&[TapContact])->i32{
        if phase==0{
            self.sequence=Some(TapSequence{started:time,origins:BTreeMap::new(),released:BTreeSet::new()});
        }
        let Some(mut seq)=self.sequence.take()else{return 0;};
        if !matches!(phase,0..=2)||time<seq.started||time-seq.started>300||contacts.is_empty(){return 0;}
        let mut frame=BTreeSet::new();
        // Validate old contacts and every newly arriving point before
        // applying releases, so list ordering within a frame is irrelevant.
        for c in contacts{
            if !c.x.is_finite()||!c.y.is_finite()||!frame.insert(c.id)||seq.released.contains(&c.id){return 0;}
            if let Some(&(x,y))=seq.origins.get(&c.id){
                if (c.x-x).hypot(c.y-y)>8.{return 0;}
            }else{
                if c.released||!seq.released.is_empty(){return 0;}
                seq.origins.insert(c.id,(c.x,c.y));
            }
        }
        if seq.origins.len()>3||seq.origins.keys().any(|id|!seq.released.contains(id)&&!frame.contains(id)){return 0;}
        for c in contacts{if c.released{seq.released.insert(c.id);}}
        if phase==2{
            let count=seq.origins.len();
            return if seq.released.len()==count&&(2..=3).contains(&count){count as i32}else{0};
        }
        self.sequence=Some(seq);
        1 // candidate: frontend may defer navigation until movement/timeout
    }
}
pub struct Router {
    bindings:Vec<Binding>,
    pressed:BTreeSet<usize>,
    signals:BTreeSet<String>,
    toggle_return:BTreeMap<usize,String>,
    touch_tap:TouchTap,
}
impl Router {
    pub fn new(mut bindings:Vec<Binding>)->Result<Self,&'static str> {
        for b in &mut bindings {
            if b.chord.is_empty() || b.target.trim().is_empty() ||
                b.chord.iter().chain(&b.devices).chain(&b.tools).any(|s|s.trim().is_empty()) {
                return Err("empty input chord, device or target");
            }
            if b.allow_during_gesture && b.mode!=Mode::Action { return Err("only actions may interrupt a gesture"); }
            b.chord.sort(); b.chord.dedup(); b.devices.sort(); b.devices.dedup(); b.tools.sort(); b.tools.dedup();
        }
        // Priority, chord specificity, then device specificity. Equal rules
        // keep their profile order; exact duplicates are rejected.
        for (i,a) in bindings.iter().enumerate() {
            if bindings[..i].iter().any(|b|a.chord==b.chord && a.devices==b.devices && a.tools==b.tools &&
                a.priority==b.priority && a.exact_modifiers==b.exact_modifiers) {
                return Err("ambiguous duplicate input chord");
            }
        }
        bindings.sort_by(|a,b|b.priority.cmp(&a.priority)
            .then_with(||b.chord.len().cmp(&a.chord.len()))
            .then_with(||a.tools.is_empty().cmp(&b.tools.is_empty()))
            .then_with(||a.devices.is_empty().cmp(&b.devices.is_empty())));
        Ok(Self{bindings,pressed:BTreeSet::new(),signals:BTreeSet::new(),toggle_return:BTreeMap::new(),touch_tap:TouchTap::default()})
    }
    pub fn reset(&mut self) { self.pressed.clear(); self.signals.clear(); self.touch_tap=TouchTap::default(); }
    /// Phases 0 begin, 1 update, 2 end, 3 cancel. Returns 1 while
    /// eligible, 2/3 for completed taps, 0 otherwise.
    pub fn touch_tap(&mut self,phase:i32,time:u64,contacts:&[TapContact])->i32{
        self.touch_tap.update(phase,time,contacts)
    }
    pub fn update(&mut self,frame:&Frame)->Resolution {
        let matched:BTreeSet<usize>=self.bindings.iter().enumerate().filter_map(|(i,b)| {
            let device=b.devices.is_empty()||b.devices.contains(&frame.device);
            let tool=b.tools.is_empty()||b.tools.contains(&frame.active_tool);
            let chord=b.chord.iter().all(|s|frame.signals.contains(s));
            let modifiers=!b.exact_modifiers||frame.signals.iter().filter(|s|s.starts_with("mod.")).all(|s|b.chord.contains(s));
            (device&&tool&&chord&&modifiers).then_some(i)
        }).collect();
        let consumed_signals:BTreeSet<_>=matched.iter().flat_map(|i|self.bindings[*i].chord.iter().cloned()).collect();
        let mut out=Resolution{tool:frame.active_tool.clone(),hold:vec![],hold_input:Value::Null,effects:vec![],
            consumed:!matched.is_empty(),consumed_signals:consumed_signals.into_iter().collect()};
        // Holds and command edges are separate channels: holding a pen barrel
        // or mouse button must not suppress an independent cancel shortcut.
        // A release or change of pointer device never creates a command edge.
        let edge=matched.iter().copied().find(|i|{
            let b=&self.bindings[*i];
            b.mode!=Mode::Hold && !self.pressed.contains(i)
                && b.chord.iter().any(|s|!self.signals.contains(s))
                && !matched.iter().any(|higher| {
                    let h=&self.bindings[*higher];
                    *higher<*i && h.mode==Mode::Hold && h.chord.iter().any(|s|b.chord.contains(s))
                })
        });
        if let Some(i)=edge {
            let b=&self.bindings[i];
            if !frame.busy||b.allow_during_gesture {
                match b.mode {
                    Mode::Hold=>{},
                    Mode::Select=>{
                        out.effects.push(Effect::Select{target:b.target.clone()});
                        if !b.input.is_null(){out.effects.push(Effect::Action{target:b.target.clone(),input:b.input.clone()});}
                    },
                    Mode::Toggle=>{
                        if out.tool==b.target {
                            if let Some(target)=self.toggle_return.remove(&i) { out.effects.push(Effect::Select{target}); }
                        } else {
                            self.toggle_return.insert(i,out.tool.clone());
                            out.effects.push(Effect::Select{target:b.target.clone()});
                        }
                    }
                    Mode::Action=>out.effects.push(Effect::Action{target:b.target.clone(),input:b.input.clone()}),
                }
            }
            if let Some(Effect::Select{target})=out.effects.first() { out.tool=target.clone(); }
        }
        if let Some(i)=matched.iter().find(|i|{
            let h=&self.bindings[**i];
            h.mode==Mode::Hold && !matched.iter().any(|higher|{
                let b=&self.bindings[*higher];
                *higher<**i && b.mode!=Mode::Hold && b.chord.iter().any(|s|h.chord.contains(s))
            })
        }) {
            let b=&self.bindings[*i]; out.tool=b.target.clone(); out.hold=b.chord.clone(); out.hold_input=b.input.clone();
        }
        self.pressed=matched;
        self.signals=frame.signals.clone();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn binding(chord:&[&str],devices:&[&str],mode:Mode,target:&str,priority:i32)->Binding {
        Binding::new(chord,devices,mode,target,priority)
    }
    fn frame(device:&str,signals:&[&str],tool:&str,busy:bool)->Frame {
        Frame{device:device.into(),signals:signals.iter().map(|s|s.to_string()).collect(),active_tool:tool.into(),busy}
    }
    #[test] fn holds_apply_to_mouse_and_pen_not_touch_and_specific_wins() {
        let mut r=Router::new(vec![
            binding(&["key.space"],&["mouse","pen"],Mode::Hold,"pan",0),
            binding(&["key.space","mod.shift"],&["mouse","pen"],Mode::Hold,"zoom",0),
            binding(&["stylus.inverted"],&["pen"],Mode::Hold,"eraser",100),
        ]).unwrap();
        assert_eq!(r.update(&frame("mouse",&["key.space"],"ink",false)).tool,"pan");
        assert_eq!(r.update(&frame("pen",&["key.space","mod.shift"],"ink",false)).tool,"zoom");
        assert_eq!(r.update(&frame("pen",&["key.space","stylus.inverted"],"ink",false)).tool,"eraser");
        assert_eq!(r.update(&frame("touch",&["key.space"],"ink",false)).tool,"ink");
    }
    #[test] fn command_edges_are_consumed_during_gesture() {
        let mut r=Router::new(vec![binding(&["key.e"],&[],Mode::Select,"eraser",0)]).unwrap();
        assert!(r.update(&frame("mouse",&["key.e"],"ink",true)).effects.is_empty());
        assert!(r.update(&frame("mouse",&["key.e"],"ink",false)).effects.is_empty());
        r.update(&frame("mouse",&[],"ink",false));
        assert_eq!(r.update(&frame("mouse",&["key.e"],"ink",false)).effects,vec![Effect::Select{target:"eraser".into()}]);
        assert!(r.update(&frame("pen",&["key.e"],"eraser",false)).effects.is_empty());
    }
    #[test] fn exact_modifiers_and_priority_prevent_conflicting_shortcuts() {
        let mut plain=binding(&["key.z"],&[],Mode::Hold,"zoom",0); plain.exact_modifiers=true;
        let mut undo=binding(&["mod.ctrl","key.z"],&[],Mode::Action,"undo",10); undo.exact_modifiers=true;
        let mut redo=binding(&["mod.ctrl","mod.shift","key.z"],&[],Mode::Action,"redo",10); redo.exact_modifiers=true;
        let mut r=Router::new(vec![plain,undo,redo]).unwrap();
        let out=r.update(&frame("mouse",&["mod.ctrl","mod.shift","key.z"],"ink",false));
        assert_eq!(out.tool,"ink");
        assert_eq!(out.effects,vec![Effect::Action{target:"redo".into(),input:Value::Null}]);
        assert!(r.update(&frame("mouse",&["mod.ctrl","mod.shift","key.z"],"ink",false)).effects.is_empty());
    }
    #[test] fn toggle_restores_and_reset_clears_edges() {
        let mut r=Router::new(vec![binding(&["stylus.primary"],&["pen"],Mode::Toggle,"eraser",0)]).unwrap();
        assert_eq!(r.update(&frame("pen",&["stylus.primary"],"ink",false)).tool,"eraser");
        r.reset();
        assert_eq!(r.update(&frame("pen",&["stylus.primary"],"eraser",false)).tool,"ink");
    }
    #[test] fn independent_cancel_is_not_blocked_by_pen_hold() {
        let mut cancel=binding(&["key.escape"],&[],Mode::Action,"cancel",10);cancel.allow_during_gesture=true;
        let mut r=Router::new(vec![binding(&["stylus.primary"],&["pen"],Mode::Hold,"eraser",100),cancel]).unwrap();
        r.update(&frame("pen",&["stylus.primary"],"ink",true));
        let out=r.update(&frame("pen",&["stylus.primary","key.escape"],"ink",true));
        assert_eq!(out.effects,vec![Effect::Action{target:"cancel".into(),input:Value::Null}]);
        assert_eq!(out.hold,vec!["stylus.primary"]);
    }
    #[test] fn modifier_release_and_device_switch_do_not_fire_commands() {
        let mut a=binding(&["key.e"],&["mouse"],Mode::Select,"eraser",0);a.exact_modifiers=true;
        let mut r=Router::new(vec![a]).unwrap();
        assert!(r.update(&frame("mouse",&["mod.ctrl","key.e"],"ink",false)).effects.is_empty());
        assert!(r.update(&frame("mouse",&["key.e"],"ink",false)).effects.is_empty());
        r.update(&frame("pen",&[],"ink",false));
        assert!(r.update(&frame("pen",&["key.e"],"ink",false)).effects.is_empty());
        assert!(r.update(&frame("mouse",&["key.e"],"ink",false)).effects.is_empty());
    }
    #[test] fn modifier_is_contextual_and_does_not_hijack_drawing() {
        let mut add=binding(&["mod.shift"],&["mouse","pen"],Mode::Hold,"add",10);
        add.tools=vec!["select".into()]; add.exact_modifiers=true;
        let mut r=Router::new(vec![add]).unwrap();
        assert_eq!(r.update(&frame("mouse",&["mod.shift"],"ink",false)).tool,"ink");
        assert_eq!(r.update(&frame("mouse",&["mod.shift"],"select",false)).tool,"add");
        assert_eq!(r.update(&frame("pen",&["mod.shift"],"select",false)).tool,"add");
        assert_eq!(r.update(&frame("touch",&["mod.shift"],"select",false)).tool,"select");
        assert_eq!(r.update(&frame("mouse",&["mod.shift","mod.ctrl"],"select",false)).tool,"select");
    }
    #[test] fn contextual_holds_carry_invocation_data_without_changing_tool_identity() {
        let mut add=binding(&["mod.shift"],&["mouse","pen"],Mode::Hold,"select",10);
        add.tools=vec!["select".into()]; add.exact_modifiers=true;
        add.input=serde_json::json!({"settings":{"operation":"add"}});
        let mut subtract=binding(&["mod.ctrl"],&["mouse","pen"],Mode::Hold,"select",10);
        subtract.tools=vec!["select".into()]; subtract.exact_modifiers=true;
        subtract.input=serde_json::json!({"settings":{"operation":"subtract"}});
        let mut undo=binding(&["mod.ctrl","key.z"],&[],Mode::Action,"undo",40);
        undo.exact_modifiers=true;
        let mut r=Router::new(vec![add,subtract,undo]).unwrap();
        for device in ["mouse","pen"]{
            r.reset();
            let held=r.update(&frame(device,&["mod.shift"],"select",false));
            assert_eq!(held.tool,"select");
            assert_eq!(held.hold_input["settings"]["operation"],"add");
            assert!(held.effects.is_empty());
            let next=r.update(&frame(device,&["mod.ctrl"],"select",false));
            assert_eq!(next.hold_input["settings"]["operation"],"subtract");
            assert!(r.update(&frame(device,&[],"select",false)).hold_input.is_null());
            assert!(r.update(&frame(device,&["mod.shift"],"ink",false)).hold_input.is_null());
            let cmd=r.update(&frame(device,&["mod.ctrl","key.z"],"select",false));
            assert!(cmd.hold_input.is_null());
            assert!(matches!(cmd.effects.as_slice(),[Effect::Action{target,..}] if target=="undo"));
        }
    }
    #[test] fn select_binding_may_apply_settings_on_the_same_command_edge(){
        let mut l=binding(&["key.l"],&[],Mode::Select,"select",10);
        l.input=serde_json::json!({"settings":{"strategy":"lasso"}});
        let mut r=Router::new(vec![l]).unwrap();
        let out=r.update(&frame("mouse",&["key.l"],"ink",false));
        assert_eq!(out.tool,"select");
        assert!(matches!(out.effects.as_slice(),[Effect::Select{target},Effect::Action{target:action,input}] if target=="select"&&action=="select"&&input["settings"]["strategy"]=="lasso"));
        assert!(r.update(&frame("mouse",&["key.l"],"select",false)).effects.is_empty());
    }
    #[test] fn invalid_duplicates_rejected() {
        let a=binding(&["a","b"],&[],Mode::Hold,"x",0);
        let b=binding(&["b","a"],&[],Mode::Hold,"y",0);
        assert!(Router::new(vec![a,b]).is_err());
    }
}

#[cfg(test)]
mod touch_tap_tests {
    use super::*;
    fn c(id:i64,x:f64,released:bool)->TapContact{TapContact{id,x,y:10.,released}}
    #[test]
    fn tap_requires_final_release_and_handles_staggered_contacts(){
        let mut r=Router::new(vec![]).unwrap();
        assert_eq!(r.touch_tap(0,10,&[c(7,10.,false)]),1);
        assert_eq!(r.touch_tap(1,30,&[c(8,50.,false),c(7,11.,false)]),1);
        assert_eq!(r.touch_tap(1,70,&[c(8,50.,true),c(7,11.,false)]),1);
        assert_eq!(r.touch_tap(2,90,&[c(7,10.,true)]),2);
        assert_eq!(r.touch_tap(2,91,&[c(7,10.,true)]),0);
        assert_eq!(r.touch_tap(0,100,&[c(1,10.,false),c(2,50.,false),c(3,90.,false)]),1);
        assert_eq!(r.touch_tap(2,170,&[c(3,90.,true),c(1,10.,true),c(2,50.,true)]),3);
    }
    #[test]
    fn movement_timeout_replacement_and_cancel_cannot_fire(){
        let mut r=Router::new(vec![]).unwrap();
        let start=[c(1,10.,false),c(2,50.,false)];
        let end=[c(1,10.,true),c(2,50.,true)];
        for (phase,time,frame) in [(1,20,vec![c(1,0.,false),c(2,60.,false)]),(1,301,start.to_vec()),(3,20,vec![]),(1,20,vec![c(1,10.,false),c(3,50.,false)]),(1,20,vec![c(1,10.,false),c(2,50.,false),c(3,90.,false),c(4,130.,false)])]{
            assert_eq!(r.touch_tap(0,0,&start),1);
            assert_eq!(r.touch_tap(phase,time,&frame),0);
            assert_eq!(r.touch_tap(2,350,&end),0);
        }
        assert_eq!(r.touch_tap(0,0,&start),1);
        r.reset();
        assert_eq!(r.touch_tap(2,30,&end),0);
        assert_eq!(r.touch_tap(0,0,&[c(1,10.,false)]),1);
        assert_eq!(r.touch_tap(2,30,&[c(1,10.,true)]),0);
        assert_eq!(r.touch_tap(0,0,&start),1);
        assert_eq!(r.touch_tap(2,30,&[c(1,20.,true),c(2,50.,true)]),0);
    }
}
