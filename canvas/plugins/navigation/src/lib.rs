use canvas_core::{GesturePreview, GestureTool, Point, PointerSample, Result, Tool, ToolContext, ToolContribution, ToolRead, Viewport};
use serde_json::Value;

pub const PAN: &str = "phenix.navigation.pan";
pub const ZOOM: &str = "phenix.navigation.zoom";

pub struct Pan;
pub struct Zoom;
fn endpoints(samples: &[PointerSample]) -> Result<(Point,Point)> {
    Ok((samples.first().ok_or("empty gesture")?.position,samples.last().ok_or("empty gesture")?.position))
}
fn decode(input:&Value)->Result<Viewport> {
    let view:Viewport=serde_json::from_value(input.clone())?;
    view.validate()?; Ok(view)
}
impl Tool for Pan {
    fn id(&self)-> &'static str { PAN }
    fn label(&self)-> &'static str { "Pan" }
    fn icon(&self)->Option<&'static str>{Some("M 12 2 L 12 22 M 8 6 L 12 2 L 16 6 M 8 18 L 12 22 L 16 18 M 2 12 L 22 12 M 6 8 L 2 12 L 6 16 M 18 8 L 22 12 L 18 16")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.navigation.tools",label:"Navigation"})}
    fn gesture(&self)->Option<&dyn GestureTool> { Some(self) }
    fn scenario_methods(&self)->Result<Vec<canvas_core::ScenarioMethod>>{Ok(vec![canvas_core::ScenarioMethod::pointer("drag")])}
    fn scenarios(&self)->Result<Vec<canvas_core::ToolScenario>>{
        use canvas_core::{ScenarioStep,ScenarioExpectation,ToolScenario,POINTER_DEVICES,scenario_gesture};
        Ok(POINTER_DEVICES.iter().map(|device|ToolScenario{method:"drag".into(),device:(*device).into(),steps:vec![
            scenario_gesture(device,&[Point::new(40.,100.),Point::new(90.,40.)]),
            ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),view_changed:Some(true),..Default::default()}),
            ScenarioStep::Check(|e|{
                let p=e.view().to_document(Point::new(90.,40.));
                if (p.x-40.).abs()>1e-8||(p.y-100.).abs()>1e-8{return Err("pan lost its anchor".into());}
                Ok(())
            })
        ]}).collect())
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> { *ctx.view=decode(&input)?; Ok(()) }
}
impl GestureTool for Pan {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>> {
        let (a,b)=endpoints(samples)?;
        Ok(Some(serde_json::to_value(ctx.view.reanchor(a,b,1.)?)?))
    }
    fn preview(&self,_:&ToolRead<'_>,input:&Value)->Result<GesturePreview> { Ok(GesturePreview::new(decode(input)?)) }
}
impl Tool for Zoom {
    fn id(&self)-> &'static str { ZOOM }
    fn label(&self)-> &'static str { "Zoom" }
    fn icon(&self)->Option<&'static str>{Some("M 10 3 C 19 3 19 17 10 17 C 1 17 1 3 10 3 Z M 15 15 L 22 22 M 6 10 L 14 10 M 10 6 L 10 14")}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.navigation.tools",label:"Navigation"})}
    fn gesture(&self)->Option<&dyn GestureTool> { Some(self) }
    fn scenario_methods(&self)->Result<Vec<canvas_core::ScenarioMethod>>{Ok(vec![canvas_core::ScenarioMethod::pointer("drag")])}
    fn scenarios(&self)->Result<Vec<canvas_core::ToolScenario>>{
        use canvas_core::{ScenarioStep,ScenarioExpectation,ToolScenario,POINTER_DEVICES,scenario_gesture};
        Ok(POINTER_DEVICES.iter().map(|device|ToolScenario{method:"drag".into(),device:(*device).into(),steps:vec![
            scenario_gesture(device,&[Point::new(40.,100.),Point::new(90.,40.)]),
            ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),view_changed:Some(true),..Default::default()}),
            ScenarioStep::Check(|e|{
                let p=e.view().to_document(Point::new(40.,100.));
                if (p.x-40.).abs()>1e-8||(p.y-100.).abs()>1e-8{return Err("zoom lost its anchor".into());}
                if e.view().scale<=1.{return Err("upward zoom did not enlarge".into());}
                Ok(())
            })
        ]}).collect())
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()> { *ctx.view=decode(&input)?; Ok(()) }
}
impl GestureTool for Zoom {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>> {
        let (a,b)=endpoints(samples)?;
        let factor=((a.y-b.y)/180.).clamp(-30.,30.).exp();
        Ok(Some(serde_json::to_value(ctx.view.reanchor(a,a,factor)?)?))
    }
    fn preview(&self,_:&ToolRead<'_>,input:&Value)->Result<GesturePreview> { Ok(GesturePreview::new(decode(input)?)) }
}
pub struct NavigationPlugin;
impl phenix_plugin::PluginInstance for NavigationPlugin {
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure> {
        r.add(ToolContribution(Box::new(Pan)))?;
        r.add(ToolContribution(Box::new(Zoom)))?;
        r.add(canvas_core::Workspace::new("phenix.navigation.workspace", "Navigation", &[PAN, ZOOM]))?;
        Ok(())
    }
}
