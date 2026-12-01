//! Composed scenarios exercise real tools in the default application composition.
//! The same fixtures run in Rust tests and the Qt visual gallery.
use canvas_core::{Editor, Point, PointerSample, Result, ScenarioStep, SnapKind, ToolScenario, POINTER_DEVICES, scenario_samples};
use serde_json::{json, Value};

const PEN: &str = "phenix.ink.pen";
const GUIDE_LINE: &str = "phenix.geometry.construct.line";
const GUIDE_CIRCLE: &str = "phenix.geometry.construct.circle";
const LINE: &str = "phenix.geometry.line-tool";
const GUIDE_COUNT: usize = 10;

fn p(x: f64, y: f64) -> Point { Point::new(x, y) }
fn close(a: Point, b: Point) -> bool { (a.x-b.x).hypot(a.y-b.y) < 1e-4 }
fn require(ok: bool, message: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(message.into()) }
}
fn action(tool: &str, input: Value) -> ScenarioStep {
    ScenarioStep::Action { tool: Some(tool.into()), input }
}
fn gesture(device: &str, tool: &str, points: &[Point]) -> ScenarioStep {
    ScenarioStep::Gesture { tool: Some(tool.into()), samples: scenario_samples(device, points) }
}
fn shape(steps: &mut Vec<ScenarioStep>, device: &str, tool: &str, a: Point, b: Point) {
    // Deselect the preceding shape: the next drag is a fresh construction,
    // not a manipulation of the selected object's handles.
    steps.push(action(tool, json!({"construction":{"kind":"cancel"}})));
    steps.push(gesture(device, tool, &[a,b]));
}
fn follow(on: bool) -> ScenarioStep {
    action(PEN, json!({"settings":{"follow_guides":on,"reversible_guides":true}}))
}
fn snap(editor: &Editor, query: Point, expected: Point, kind: SnapKind) -> Result<()> {
    let hit = editor.read(PEN).snap_hit(query, 8.)?.ok_or("missing snap target")?;
    require(hit.kind == kind && close(hit.point, expected), &format!("snap {query:?}: expected {kind:?} at {expected:?}, got {hit:?}"))
}
fn check_reference_fixture(editor:&Editor,lines:usize,circles:usize)->Result<()>{
    let objects=editor.document().objects();
    require(objects.iter().filter(|o|o.type_id=="phenix.geometry.guide.line").count()==lines,"wrong reference line count")?;
    require(objects.iter().filter(|o|o.type_id=="phenix.geometry.guide.circle").count()==circles,"wrong reference circle count")?;
    require(objects.iter().all(|o|matches!(o.type_id.as_str(),"phenix.geometry.guide.line"|"phenix.geometry.guide.circle"|"phenix.geometry.guide.point")),"unexpected fixture object")?;
    for o in objects.iter().filter(|o|o.type_id=="phenix.geometry.guide.line"){
        for key in ["start","end"]{
            let target=o.geometry_bindings.get(key).ok_or("missing defining point binding")?;
            let actual:Point=serde_json::from_value(o.payload[key].clone())?;
            let resolved=editor.read(PEN).resolve_geometry_anchor(target)?.ok_or("unresolved defining position")?;
            require(close(o.transform.apply(actual),resolved),"guide endpoint does not match definition")?;
        }
    }
    Ok(())
}
fn check_guides(editor: &Editor) -> Result<()> {
    check_reference_fixture(editor,GUIDE_COUNT-2,2)?;
    let scene = editor.render()?;
    require(scene.unavailable.is_empty() && scene.groups.iter().all(|(_,paths,_)| paths.is_empty()), "construction guides leaked into document paint")?;
    require(!editor.overlay(PEN)?.is_empty(), "guided pen does not show references")?;
    for (x,y) in [(200.,230.),(280.,150.),(390.,150.),(470.,230.),(100.,230.),(550.,310.)] {
        snap(editor,p(x+1.,y+1.),p(x,y),SnapKind::Intersection)?;
    }
    // Non-cardinal circle-line intersections cannot be satisfied by anchors.
    snap(editor,p(189.,287.),p(188.,286.),SnapKind::Intersection)?;
    snap(editor,p(481.,287.),p(482.,286.),SnapKind::Intersection)?;
    snap(editor,p(221.,350.),p(220.,350.),SnapKind::Anchor)?;
    snap(editor,p(325.,151.),p(325.,150.),SnapKind::Curve)?;
    require(editor.read(PEN).snap_hit(p(600.,400.),8.)?.is_none(), "unexpected distant snap")
}
fn body() -> [(Point,Point);10] {
    [(p(100.,310.),p(100.,230.)),(p(100.,230.),p(200.,230.)),
     (p(200.,230.),p(280.,150.)),(p(280.,150.),p(390.,150.)),
     (p(390.,150.),p(470.,230.)),(p(470.,230.),p(550.,230.)),
     (p(550.,230.),p(550.,310.)),(p(100.,310.),p(180.,310.)),
     (p(260.,310.),p(410.,310.)),(p(490.,310.),p(550.,310.))]
}
fn samples(editor: &Editor, index: usize) -> Result<Vec<PointerSample>> {
    let object = editor.document().objects().iter().filter(|o|!o.type_id.starts_with("phenix.geometry.guide.")).nth(index).ok_or("missing ink")?;
    require(object.type_id == canvas_ink::TYPE, "expected ink object")?;
    Ok(serde_json::from_value(object.payload["samples"].clone())?)
}
fn check_car(editor: &Editor) -> Result<()> {
    let objects:Vec<_> = editor.document().objects().iter().filter(|o|!o.type_id.starts_with("phenix.geometry.guide.")).collect();
    require(objects.len() == 13, "wrong visible car object count")?;
    for (object,(a,b)) in objects[..10].iter().zip(body()) {
        require(object.type_id == "phenix.geometry.line", "expected visible body segment")?;
        let start: Point = serde_json::from_value(object.payload["start"].clone())?;
        let end: Point = serde_json::from_value(object.payload["end"].clone())?;
        require(close(object.transform.apply(start),a) && close(object.transform.apply(end),b), &format!("body failed to snap: {a:?} to {b:?}, got {start:?} to {end:?}"))?;
    }
    for (i,cx) in [220.,450.].into_iter().enumerate() {
        let wheel = samples(editor,10+i)?;
        require(wheel.len()>40, "guided circle was not densely traced")?;
        require(wheel.iter().all(|s| ((s.position.x-cx).hypot(s.position.y-310.)-40.).abs()<1e-4), "wheel deviates from circular reference")?;
        require(close(wheel[0].position,p(cx,350.)) && close(wheel.last().unwrap().position,p(cx,350.)), "wheel does not close")?;
    }
    let trim = samples(editor,12)?;
    require(trim.len()>2 && close(trim[0].position,p(280.,286.)) && close(trim.last().unwrap().position,p(370.,286.)), "retrace did not shorten guided trim")?;
    require(trim.iter().all(|s| (s.position.y-286.).abs()<1e-4 && s.position.x>=280.-1e-4 && s.position.x<=370.+1e-4), "trim escaped retained guide interval")?;
    let scene=editor.render()?;
    require(scene.unavailable.is_empty(), "unavailable car geometry")?;
    for (_,paths,id) in &scene.groups {
        let object=editor.document().object(id.ok_or("missing scene object")?).ok_or("missing document object")?;
        require(paths.is_empty()==object.type_id.starts_with("phenix.geometry.guide."), "guides must be paintless and final geometry visible")?;
    }
    Ok(())
}
fn check_visible(editor: &Editor) -> Result<()> {
    require(!editor.overlay(PEN)?.is_empty(),"missing construction overlay")
}
fn check_clean(editor: &Editor) -> Result<()> {
    require(editor.overlay(PEN)?.is_empty(),"guide overlay remained enabled")
}

fn check_crossings(editor: &Editor) -> Result<()> {
    check_reference_fixture(editor,2,2)?;
    snap(editor,p(231.,161.),p(230.,160.),SnapKind::Intersection)?;
    snap(editor,p(229.,241.),p(230.,240.),SnapKind::Intersection)?;
    // The infinite extensions cross, but these finite guide segments do not.
    let hit=editor.read(PEN).snap_hit(p(487.,101.),8.)?.ok_or("missing segment endpoint")?;
    require(hit.kind != SnapKind::Intersection,"snap invented a crossing beyond the segment")
}
fn check_crossing_ink(editor: &Editor) -> Result<()> {
    let mut visible=editor.document().objects().iter().filter(|o|!o.type_id.starts_with("phenix.geometry.guide."));
    let o=visible.next().ok_or("missing crossing segment")?;
    require(visible.next().is_none(),"expected one visible crossing segment")?;
    require(o.type_id=="phenix.geometry.line","expected visible crossing segment")?;
    let a: Point=serde_json::from_value(o.payload["start"].clone())?;
    let b: Point=serde_json::from_value(o.payload["end"].clone())?;
    require(close(o.transform.apply(a),p(230.,160.)) && close(o.transform.apply(b),p(230.,240.)),"line did not snap to both circle intersections")
}
fn crossing_case(device: &str) -> ToolScenario {
    let mut steps=Vec::new();
    shape(&mut steps,device,GUIDE_CIRCLE,p(200.,200.),p(200.,250.));
    shape(&mut steps,device,GUIDE_CIRCLE,p(260.,200.),p(260.,250.));
    shape(&mut steps,device,GUIDE_LINE,p(400.,100.),p(480.,100.));
    shape(&mut steps,device,GUIDE_LINE,p(490.,80.),p(490.,120.));
    steps.push(action(GUIDE_LINE,json!({"construction":{"kind":"cancel"}})));
    steps.push(follow(true));
    steps.push(ScenarioStep::Check(check_crossings));
    shape(&mut steps,device,LINE,p(231.,161.),p(229.,241.));
    steps.push(action(LINE,json!({"construction":{"kind":"cancel"}})));
    steps.push(ScenarioStep::Check(check_crossing_ink));
    ToolScenario{method:"workflow/circle-intersections".into(),device:device.into(),steps}
}

const NORMAL:&str="phenix.selection.select";
const GUIDE_OVAL:&str="phenix.geometry.construct.oval";
fn plate_incidence(editor:&Editor,expected:Point)->Result<()>{
    let lines:Vec<_>=editor.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").collect();
    require(lines.len()==3,"expected three plate construction segments")?;
    let shared=lines[0].geometry_bindings.get("end").ok_or("missing plate endpoint")?;
    require(lines[2].geometry_bindings.get("start")==Some(shared),"brace did not share endpoint identity")?;
    let point=editor.read(NORMAL).resolve_geometry_anchor(shared)?.ok_or("unresolved shared plate point")?;
     require(close(point,expected),"shared plate point did not move as expected")?;
    for (line,key) in [(lines[0],"end"),(lines[2],"start")]{
        let at:Point=serde_json::from_value(line.payload[key].clone())?;
        require(close(line.transform.apply(at),expected),"plate incidence failed to propagate")?;
    }
    // The first guide starts at (120,220), the vertical guide is x=320.
    let y=220.+(expected.y-220.)*200./(expected.x-120.);
    if let Some(point)=editor.document().objects().iter().find(|o|o.intersection.is_some()){
        let at:Point=serde_json::from_value((*point.payload).clone())?;
        require(close(point.transform.apply(at),p(320.,y)),"persistent crossing did not propagate")?;
        require(point.intersection.as_ref().unwrap().curves.iter().all(|c|c.object_id==lines[0].id||c.object_id==lines[1].id),"crossing has incorrect parents")?;
        if let Some(circle)=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.circle"){
            require(circle.geometry_bindings.get("center").is_some_and(|a|a.object_id==point.id),"circle must depend on the persistent intersection")?;
            let center:Point=serde_json::from_value(circle.payload["center"].clone())?;
            require(close(circle.transform.apply(center),p(320.,y)),"dependent circle did not follow crossing")?;
            require((circle.payload["radius"].as_f64().unwrap_or_default()-24.).abs()<1e-4,"dependent circle radius changed")?;
        }
        Ok(())
    }else{
        snap(editor,p(321.,y+1.),p(320.,y),SnapKind::Intersection)
    }
}
fn check_plate_before(editor:&Editor)->Result<()>{plate_incidence(editor,p(520.,220.))}
fn check_plate_after(editor:&Editor)->Result<()>{plate_incidence(editor,p(520.,260.))}
fn check_plate_dimensioned(editor:&Editor)->Result<()>{
    plate_incidence(editor,p(540.,220.))?;
    let id=*editor.selection().first().ok_or("missing selected dimensioned line")?;
    let fields=editor.read(NORMAL).geometry_properties(id)?;
    let length=fields.iter().find(|f|f.key=="length").ok_or("missing length property")?;
    let angle=fields.iter().find(|f|f.key=="angle").ok_or("missing angle property")?;
    require((length.value-420.).abs()<1e-4&&angle.value.abs()<1e-4,"numeric properties did not update")
}
fn check_plate_selected(editor:&Editor)->Result<()>{
    let id=editor.selection().first().ok_or("normal tool did not select plate point")?;
    let o=editor.document().object(*id).ok_or("missing selected point")?;
    require(editor.selection().len()==1&&o.type_id=="phenix.geometry.guide.point","normal tool selected a curve instead of its defining point")
}
fn check_plate_art(editor:&Editor)->Result<()>{
    let scene=editor.render()?;
    require(scene.unavailable.is_empty(),"plate contains unavailable geometry")?;
    require(scene.groups.iter().filter(|(_,paths,_)|!paths.is_empty()).count()==4,"plate requires outline, two holes and slot stroke")?;
    let stroke=samples(editor,3)?;
    require(stroke.len()>100,"slot trace undersampled")?;
    let error=|q:Point|((q.x-q.x.clamp(230.,410.)).hypot(q.y-210.)-50.).abs();
    let oval=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.oval").ok_or("missing slot guide")?;
    let max_error=stroke.iter().map(|s|error(s.position)).fold(0.,f64::max);
    require(max_error<1e-4,&format!("slot centerline escaped stadium: max error {max_error}, guide {:?}, transform {:?}",oval.payload,oval.transform))?;
    require(stroke.windows(2).all(|w|error(p((w[0].position.x+w[1].position.x)/2.,(w[0].position.y+w[1].position.y)/2.))<=0.05+1e-8),"slot trace contains a chord shortcut")?;
    require(close(stroke[0].position,stroke.last().unwrap().position),"slot did not close")?;
    Ok(())
}
/// One representative end-to-end plate replay with persistent crossing
/// and shared-point movement through Normal.
fn plate_case()->ToolScenario{
    let device="pen";
    let mut steps=vec![action(GUIDE_LINE,json!({"settings":{"lock_snaps":true,"snap_property":"off"}}))];
    for (a,b) in [(p(120.,220.),p(520.,220.)),(p(320.,110.),p(320.,330.)),(p(520.,220.),p(490.,300.))]{
        shape(&mut steps,device,GUIDE_LINE,a,b);
    }
    steps.push(action(GUIDE_LINE,json!({"construction":{"kind":"cancel"}})));
    steps.push(ScenarioStep::Check(check_plate_before));
    steps.push(gesture(device,canvas_geometry::POINT_TOOL,&[p(321.,221.)]));
    steps.push(ScenarioStep::Check(|editor|{
        require(editor.document().objects().last().is_some_and(|o|o.intersection.is_some()),"point capture failed to retain intersection relation")
    }));
    steps.push(ScenarioStep::Check(check_plate_before));
    // Capture the existing intersection marker as a true circle center.
    steps.push(action(GUIDE_CIRCLE,json!({"settings":{"circle_method":"radius","lock_snaps":true,"snap_property":"off"}})));
    steps.push(gesture(device,GUIDE_CIRCLE,&[p(320.,220.),p(344.,220.)]));
    steps.push(ScenarioStep::Check(|editor|{
        require(editor.document().objects().last().is_some_and(|o|o.type_id=="phenix.geometry.guide.circle"&&o.geometry_bindings.contains_key("center")),"dependent circle was not constructed")?;
        check_plate_before(editor)
    }));
    steps.push(action(NORMAL,json!({"settings":{"scope":"construction","alignment_distance":0.}})));
    steps.push(action(NORMAL,json!({"context":"clear"})));
    steps.push(gesture(device,NORMAL,&[p(520.,220.),p(520.,220.)]));
    steps.push(ScenarioStep::Check(check_plate_selected));
    steps.push(gesture(device,NORMAL,&[p(520.,220.),p(520.,260.)]));
    steps.push(ScenarioStep::Check(check_plate_after));
    // Select the sloped guide away from its endpoints and intersection.
    // Edit its angle and then length using the very same Normal actions
    // consumed by the contextual property inspector.
    steps.push(action(NORMAL,json!({"context":"clear"})));
    steps.push(gesture(device,NORMAL,&[p(220.,230.)]));
    steps.push(ScenarioStep::Check(|editor|{
        let id=*editor.selection().first().ok_or("missing selected centerline")?;
        let line=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.line").ok_or("missing centerline")?;
        require(id==line.id,"numeric edit selected the wrong guide")
    }));
    steps.push(action(NORMAL,json!({"context":"set-property","change":{"key":"angle","value":0.,"reference":"start"}})));
    steps.push(action(NORMAL,json!({"context":"set-property","change":{"key":"length","value":420.,"reference":"start"}})));
    steps.push(ScenarioStep::Check(check_plate_dimensioned));
    shape(&mut steps,device,"phenix.geometry.rectangle-tool",p(80.,80.),p(560.,360.));
    for center in [p(130.,130.),p(510.,310.)]{
        shape(&mut steps,device,canvas_geometry::TOOL,center,p(center.x+18.,center.y));
    }
    // The slot dimensions are independent of the nearby adjustable brace.
    // Disable capture snapping for this dimensioned oval only.
    steps.push(action(GUIDE_OVAL,json!({"settings":{"boundaries":false,"snap_property":"off","geometry_snap_distance":0.}})));
    shape(&mut steps,device,GUIDE_OVAL,p(180.,160.),p(460.,260.));
    steps.push(action(GUIDE_OVAL,json!({"construction":{"kind":"cancel"}})));
    steps.push(action(PEN,json!({"settings":{"follow_guides":true,"reversible_guides":true,"snap_property":"off"}})));
    steps.push(gesture(device,PEN,&[p(230.,160.),p(410.,160.),p(410.,260.),p(230.,260.),p(230.,160.)]));
    steps.push(ScenarioStep::Check(check_plate_art));
    steps.push(follow(false));
    steps.push(ScenarioStep::Check(check_clean));
    ToolScenario{method:"workflow/slotted-plate".into(),device:device.into(),steps}
}

pub(super) fn cases() -> Vec<ToolScenario> {
    let mut out=Vec::new();
    for &device in POINTER_DEVICES {
        let mut steps=Vec::new();
        for (a,b) in [
            (p(60.,310.),p(580.,310.)), (p(60.,230.),p(580.,230.)),
            (p(240.,150.),p(430.,150.)), (p(130.,300.),p(300.,130.)),
            (p(370.,130.),p(540.,300.)), (p(100.,190.),p(100.,345.)),
            (p(550.,190.),p(550.,345.)), (p(60.,286.),p(580.,286.)),
        ] { shape(&mut steps,device,GUIDE_LINE,a,b); }
        for cx in [220.,450.] { shape(&mut steps,device,GUIDE_CIRCLE,p(cx,310.),p(cx,350.)); }
        steps.push(action(GUIDE_CIRCLE,json!({"construction":{"kind":"cancel"}})));
        steps.push(follow(true));
        steps.push(ScenarioStep::Check(check_guides));
        for (a,b) in body() {
            // Deliberately miss the exact target; the geometry tool must snap.
            shape(&mut steps,device,LINE,p(a.x+1.,a.y+1.),p(b.x+1.,b.y+1.));
        }
        steps.push(action(LINE,json!({"construction":{"kind":"cancel"}})));
        for cx in [220.,450.] {
            // Pointer samples sit outside the wheel; the brush must project
            // them onto the guide, including the closed-curve seam.
            let mut points=(0..=16).map(|i| {
                let a=std::f64::consts::FRAC_PI_2+i as f64*std::f64::consts::TAU/16.;
                p(cx+42.*a.cos(),310.+42.*a.sin())
            }).collect::<Vec<_>>();
            points[0]=p(cx,352.);points[16]=points[0];
            steps.push(gesture(device,PEN,&points));
        }
        // Trace past the desired endpoint, then reverse without adding ink.
        steps.push(gesture(device,PEN,&[p(280.,288.),p(350.,288.),p(405.,288.),p(370.,288.)]));
        steps.push(ScenarioStep::Check(check_car));
        steps.push(ScenarioStep::Check(check_visible));
        out.push(ToolScenario{method:"workflow/car/with-guides".into(),device:device.into(),steps:steps.clone()});
        steps.push(follow(false));
        steps.push(ScenarioStep::Check(check_clean));
        steps.push(ScenarioStep::Check(check_car));
        out.push(ToolScenario{method:"workflow/car/clean".into(),device:device.into(),steps});
        out.push(crossing_case(device));
    }
    out.push(plate_case());
    out
}

#[cfg(test)]
#[test]
fn construction_car_workflow() -> Result<()> {
    let fixtures=cases();
    for group in canvas_core::scenario_replay_groups(&fixtures) {
        let case=&fixtures[group[0]];
        let mut editor=Editor::new(canvas_core::Document::default(),canvas_standard::contributions()?)?;
        canvas_core::run_tool_scenario(&mut editor,PEN,case)
            .map_err(|e| format!("{}/{}: {e}",case.method,case.device))?;
    }
    Ok(())
}
