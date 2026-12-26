//! End-to-end normalized input scenarios: actual profile, router, editor and
//! plugin gestures. Native device event conversion is covered separately.
use super::*;
use canvas_core::{Point,PenTilt};
use canvas_input::{Router,Frame,Effect};
const INK:&str="phenix.ink.pen";
const SELECT:&str="phenix.selection.select";
const PAN:&str="phenix.navigation.pan";
const ZOOM:&str="phenix.navigation.zoom";

struct Harness {
    session:Session, router:Router, tool:String, gesture:Option<(String,Vec<PointerSample>)>,
}
impl Harness {
    fn new(name:&str)->Result<Self>{
        let path=std::env::temp_dir().join(format!("canvas-input-{name}-{}.canvas",std::process::id()));
        let _=std::fs::remove_file(&path);
        Ok(Self{session:Session::open(path)?,router:Router::new(canvas_standard::contributions()?.input_profile())?,tool:INK.into(),gesture:None})
    }
    fn resolve(&mut self,device:&str,signals:&[&str])->Result<(String,Value)>{
        let result=self.router.update(&Frame{device:device.into(),signals:signals.iter().map(|s|s.to_string()).collect(),active_tool:self.tool.clone(),busy:self.gesture.is_some()});
        for effect in result.effects{
            match effect{
                Effect::Select{target}=>self.tool=target,
                Effect::Action{target,input}=>match target.as_str(){
                    "app.undo"=>{self.session.editor.undo();},
                    "app.redo"=>{self.session.editor.redo();},
                    "app.cancel"=>{
                        self.session.invocation=None;self.session.live=None;
                        if self.gesture.take().is_none() && input.get("target").is_some(){
                            self.action(input["target"].as_str().unwrap(),input["input"].clone())?;
                        }
                    },
                    "app.save"=>self.session.save()?,
                    "app.paste"=>{
                        let tool=input["target"].as_str().ok_or("missing clipboard provider")?;
                        self.action(tool,input["input"].clone())?;
                    },
                    _=>self.action(&target,input)?,
                }
            }
        }
        Ok((result.tool,result.hold_input))
    }
    fn route(&mut self,device:&str,signals:&[&str])->Result<String>{Ok(self.resolve(device,signals)?.0)}
    fn action(&mut self,target:&str,input:Value)->Result<()>{
        self.session.dirty |= self.session.editor.apply(target,self.session.editor.active_layer(),input)?;
        if let Some(tool)=self.session.editor.take_requested_tool(){self.tool=tool;}
        Ok(())
    }
    fn start(&mut self,device:&str,signals:&[&str],point:PointerSample)->Result<String>{
        assert!(self.gesture.is_none());
        let (target,input)=self.resolve(device,signals)?;
        let patch=input.get("settings").cloned().unwrap_or(Value::Null);
        self.session.editor.validate_gesture_settings(&target,&patch)?;
        self.session.invocation=(!patch.is_null()).then(||(target.clone(),patch));
        self.gesture=Some((target.clone(),vec![point]));
        Ok(target)
    }
    fn move_to(&mut self,device:&str,signals:&[&str],point:PointerSample)->Result<()>{
        self.route(device,signals)?;
        if let Some((_,samples))=&mut self.gesture{samples.push(point);}
        Ok(())
    }
    fn preview(&mut self)->Result<canvas_core::GesturePreview>{
        let (target,samples)=self.gesture.as_ref().ok_or("no gesture")?;
        let patch=self.session.invocation.as_ref().filter(|(id,_)|id==target).map_or(&Value::Null,|(_,v)|v);
        self.session.editor.with_gesture_settings(target,patch,|e|e.preview(target,samples))
    }
    fn end(&mut self,device:&str,signals:&[&str])->Result<()>{
        self.route(device,signals)?;
        if let Some((target,samples))=self.gesture.take(){self.session.commit(&target,&samples)?;}
        Ok(())
    }
    fn stroke(&mut self,device:&str,signals:&[&str],a:PointerSample,b:PointerSample)->Result<()>{
        self.start(device,signals,a)?;self.move_to(device,signals,b)?;self.end(device,&[])
    }
    fn count(&self)->usize{self.session.editor.document().objects().len()}
    fn focus_lost(&mut self){self.gesture=None;self.session.invocation=None;self.session.live=None;self.router.reset();}
}
fn point(x:f64,y:f64)->PointerSample{PointerSample::new(Point::new(x,y),1.)}
fn pen(x:f64,y:f64,pressure:f64)->PointerSample{
    let mut p=PointerSample::new(Point::new(x,y),pressure);
    p.tilt=Some(PenTilt{inclination:0.4,azimuth:Some(0.7)});p
}
#[test] fn mouse_draw_pan_zoom_and_cancel()->Result<()>{
    let mut h=Harness::new("mouse")?;
    h.stroke("mouse",&["mouse.left"],point(20.,30.),point(70.,40.))?;
    assert_eq!(h.count(),1);
    let before=h.session.editor.view();
    assert_eq!(h.start("mouse",&["mouse.middle"],point(30.,30.))?,PAN);
    h.move_to("mouse",&["mouse.middle"],point(80.,50.))?;
    let preview=h.preview()?;
    assert_ne!(preview.view.offset,before.offset);assert_eq!(h.session.editor.view(),before);
    h.end("mouse",&[])?;assert_eq!(h.count(),1);assert_ne!(h.session.editor.view().offset,before.offset);
    assert_eq!(h.start("mouse",&["key.z","mouse.left"],point(40.,80.))?,ZOOM);
    h.move_to("mouse",&["mouse.left"],point(40.,30.))?;
    h.end("mouse",&[])?;assert!(h.session.editor.view().scale>before.scale);
    h.start("mouse",&["mouse.left"],point(30.,30.))?;
    h.move_to("mouse",&["key.escape","mouse.left"],point(80.,80.))?;
    h.end("mouse",&[])?;assert_eq!(h.count(),1);
    Ok(())
}
#[test] fn pen_pressure_tilt_and_temporary_erase()->Result<()>{
    let mut h=Harness::new("pen")?;
    h.start("pen",&["stylus.tip"],pen(20.,30.,0.2))?;
    h.move_to("pen",&["stylus.tip"],pen(45.,30.,0.5))?;
    h.move_to("pen",&["stylus.tip","stylus.primary"],pen(75.,30.,0.9))?;
    let preview=h.preview()?;assert!(!preview.paths.is_empty()||!preview.groups.is_empty());
    h.end("pen",&[])?;assert_eq!(h.count(),1);
    // A barrel press while drawing must not change the latched ink gesture.
    assert_eq!(h.tool,INK);
    let target=h.start("pen",&["stylus.tip","stylus.inverted"],pen(45.,20.,0.8))?;
    assert_ne!(target,INK);assert!(target.starts_with("phenix.ink."));
    h.move_to("pen",&["stylus.tip","stylus.inverted"],pen(45.,40.,0.8))?;
    h.end("pen",&[])?;assert_eq!(h.count(),0);assert_eq!(h.tool,INK);
    Ok(())
}
#[test] fn keyboard_selection_copy_paste_undo_redo()->Result<()>{
    let mut h=Harness::new("keyboard")?;
    h.stroke("mouse",&["mouse.left"],point(20.,30.),point(70.,30.))?;
    h.stroke("mouse",&["mouse.left"],point(20.,90.),point(70.,90.))?;
    h.route("mouse",&["key.v"])?;h.route("mouse",&[])?;assert_eq!(h.tool,SELECT);
    h.stroke("mouse",&["mouse.left"],point(45.,30.),point(45.,30.))?;
    assert_eq!(h.session.editor.selection().len(),1);
    assert_eq!(h.start("mouse",&["mod.shift","mouse.left"],point(45.,90.))?,SELECT);
    h.move_to("mouse",&["mouse.left"],point(45.,90.))?;
    assert!(h.preview()?.replace_overlay);
    h.end("mouse",&[])?;
    assert_eq!(h.session.editor.selection().len(),2);
    h.stroke("pen",&["mod.ctrl","stylus.tip"],pen(45.,30.,0.8),pen(45.,30.,0.8))?;
    assert_eq!(h.session.editor.selection().len(),1);
    h.route("pen",&["mod.ctrl","key.a"])?;h.route("pen",&[])?;
    assert_eq!(h.session.editor.selection().len(),2);
    h.route("pen",&["mod.ctrl","key.c"])?;h.route("pen",&[])?;
    h.route("pen",&["mod.ctrl","key.v"])?;h.route("pen",&[])?;
    assert_eq!(h.count(),4);
    h.route("pen",&["mod.ctrl","key.z"])?;assert_eq!(h.count(),2);
    h.route("pen",&["mod.ctrl","key.y"])?;assert_eq!(h.count(),4);
    // No repeat or duplicate effects while the chord remains held.
    h.route("pen",&["mod.ctrl","key.y"])?;assert_eq!(h.count(),4);
    h.route("pen",&["key.escape"])?;h.route("pen",&[])?;
    assert!(h.session.editor.selection().is_empty());
    Ok(())
}
#[test] fn touch_scope_and_mixed_device_focus_loss()->Result<()>{
    let mut h=Harness::new("mixed")?;
    // A connected keyboard has the same pan override on touch. Pen-only
    // barrel signals must still not activate the eraser on another device.
    assert_eq!(h.start("touch",&["key.space"],point(20.,20.))?,PAN);
    h.move_to("touch",&["key.space"],point(80.,20.))?;
    h.end("touch",&[])?;assert_eq!(h.count(),0);
    assert_eq!(h.start("touch",&["stylus.primary"],point(20.,20.))?,INK);
    h.move_to("touch",&[],point(80.,20.))?;
    h.end("touch",&[])?;assert_eq!(h.count(),1);
    assert_eq!(h.start("pen",&["key.space","stylus.tip"],pen(30.,30.,0.7))?,PAN);
    h.move_to("pen",&["stylus.tip"],pen(50.,50.,0.8))?;
    h.focus_lost();h.end("pen",&[])?;assert_eq!(h.count(),1);
    assert_eq!(h.start("mouse",&["mouse.left"],point(20.,70.))?,INK);
    h.move_to("mouse",&["mouse.left","mod.ctrl","key.z"],point(70.,70.))?;
    h.end("mouse",&["mod.ctrl","key.z"])?;assert_eq!(h.count(),2);
    h.route("mouse",&["mod.ctrl","key.z"])?;assert_eq!(h.count(),2);
    h.route("mouse",&[])?;h.route("mouse",&["mod.ctrl","key.z"])?;assert_eq!(h.count(),1);
    Ok(())
}

#[test]
fn temporary_selection_preserves_active_tool_and_latches_gesture()->Result<()>{
    for device in ["mouse","pen","touch","trackpad"]{
        let mut h=Harness::new(&format!("temporary-select-{device}"))?;
        h.stroke("mouse",&["mouse.left"],point(20.,30.),point(70.,30.))?;
        h.stroke("mouse",&["mouse.left"],point(20.,90.),point(70.,90.))?;
        assert_eq!(h.start(device,&["key.q"],point(45.,30.))?,SELECT);
        h.move_to(device,&[],point(45.,30.))?;
        h.end(device,&[])?;
        assert_eq!(h.tool,INK);
        assert_eq!(h.session.editor.selection().len(),1);
        assert_eq!(h.start(device,&["key.q","mod.shift"],point(45.,90.))?,SELECT);
        h.end(device,&[])?;
        assert_eq!(h.session.editor.selection().len(),2);
        assert_eq!(h.start(device,&["key.q","mod.ctrl"],point(45.,90.))?,SELECT);
        h.end(device,&[])?;
        assert_eq!(h.session.editor.selection().len(),1);
        assert_eq!(h.count(),2);
        assert_eq!(h.start(device,&[],point(20.,150.))?,INK);
        h.move_to(device,&[],point(70.,150.))?;
        h.end(device,&[])?;
        assert_eq!(h.count(),3);
        assert_eq!(h.tool,INK);
    }
    Ok(())
}
