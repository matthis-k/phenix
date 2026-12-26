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
    // Keep the radius point away from both intersecting guides: this fixture
    // tests a moving center with an unconstrained radius, not a second lock.
    let radial=24./2_f64.sqrt();
    steps.push(gesture(device,GUIDE_CIRCLE,&[p(320.,220.),p(320.+radial,220.+radial)]));
    steps.push(ScenarioStep::Check(|editor|{
        require(editor.document().objects().last().is_some_and(|o|o.type_id=="phenix.geometry.guide.circle"&&o.geometry_bindings.contains_key("center")),&format!("dependent circle was not constructed: {:?}",editor.document().objects().last()))?;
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


const POINT:&str="phenix.geometry.construct.point";
fn setup_lines(steps:&mut Vec<ScenarioStep>,tool:&str){
    steps.push(action(tool,json!({"settings":{"lock_snaps":true,"snap_property":"off"}})));
}
fn setup_circles(steps:&mut Vec<ScenarioStep>){
    steps.push(action(GUIDE_CIRCLE,json!({"settings":{"circle_method":"radius","lock_snaps":true,"snap_property":"off"}})));
}
fn normal_construction(steps:&mut Vec<ScenarioStep>){
    steps.push(action(NORMAL,json!({"settings":{"scope":"construction","alignment_distance":0.}})));
    steps.push(action(NORMAL,json!({"context":"clear"})));
}
fn world_point(o:&canvas_core::Object)->Result<Point>{Ok(o.transform.apply(serde_json::from_value((*o.payload).clone())?))}
fn endpoint(o:&canvas_core::Object,key:&str)->Result<Point>{Ok(o.transform.apply(serde_json::from_value(o.payload[key].clone())?))}
fn distance(a:Point,b:Point)->f64{(a.x-b.x).hypot(a.y-b.y)}
fn line_length(o:&canvas_core::Object)->Result<f64>{Ok(distance(endpoint(o,"start")?,endpoint(o,"end")?))}
fn painted_lines(editor:&Editor)->Vec<&canvas_core::Object>{
    editor.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.line").collect()
}
fn check_crank(editor:&Editor)->Result<()>{
    let doc=editor.document();
    let circles:Vec<_>=doc.objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.circle").collect();
    require(circles.len()==2,"crank requires exactly two mathematical circles")?;
    let a=doc.objects().iter().find(|o|o.type_id=="phenix.geometry.guide.point"&&o.geometry_bindings.get("point").is_some_and(|b|b.object_id==circles[0].id&&!b.feature.coordinate.is_null())).ok_or("missing point-on-crank")?;
    let b=doc.objects().iter().find(|o|o.intersection.as_ref().is_some_and(|r|r.curves.iter().any(|c|c.object_id==circles[1].id))).ok_or("missing slider intersection")?;
    let ap=world_point(a)?;let bp=world_point(b)?;
    require((distance(ap,p(150.,200.))-45.).abs()<1e-4,"crank radius changed")?;
    require((distance(ap,bp)-120.).abs()<1e-4,"connecting rod length changed")?;
    require((bp.y-200.).abs()<1e-4&&bp.x>ap.x,"slider left rail or changed branch")?;
    let expected=ap.x+(120_f64.powi(2)-(ap.y-200.).powi(2)).sqrt();
    require((bp.x-expected).abs()<1e-4,"slider displacement differs from analytic solution")?;
    require(circles[1].geometry_bindings.get("center").is_some_and(|b|b.object_id==a.id),"rod circle lost crank-point identity")?;
    let center:Point=serde_json::from_value(circles[1].payload["center"].clone())?;
    require(close(circles[1].transform.apply(center),ap),"rod circle did not follow crank")?;
    let lines=painted_lines(editor);
    require(lines.len()==2,"expected two painted links")?;
    require(close(endpoint(lines[0],"start")?,p(150.,200.))&&close(endpoint(lines[0],"end")?,ap),"painted crank did not follow joint")?;
    require(close(endpoint(lines[1],"start")?,ap)&&close(endpoint(lines[1],"end")?,bp),"painted rod did not follow joints")?;
    require(editor.render()?.unavailable.is_empty(),"crank has unavailable geometry")?;
    Ok(())
}
fn check_crank_pose(editor:&Editor,i:i32)->Result<()>{
    check_crank(editor)?;
    let a=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.point"&&o.geometry_bindings.get("point").is_some_and(|b|!b.feature.coordinate.is_null()&&b.feature.feature=="circumference")).ok_or("missing crank point")?;
    require(close(world_point(a)?,crank_position(i)),"crank did not reach requested angle")
}
fn check_crank_start(editor:&Editor)->Result<()>{check_crank_pose(editor,0)}
fn check_crank_quarter(editor:&Editor)->Result<()>{check_crank_pose(editor,6)}
fn check_crank_half(editor:&Editor)->Result<()>{check_crank_pose(editor,12)}
fn check_crank_three_quarters(editor:&Editor)->Result<()>{check_crank_pose(editor,18)}
fn check_crank_right(editor:&Editor)->Result<()>{check_crank_pose(editor,21)}
fn check_crank_left(editor:&Editor)->Result<()>{check_crank_pose(editor,9)}
fn crank_checkpoint(i:i32)->ScenarioStep{
    ScenarioStep::Check(match i.rem_euclid(24){
        0=>check_crank_start,6=>check_crank_quarter,9=>check_crank_left,
        12=>check_crank_half,18=>check_crank_three_quarters,21=>check_crank_right,_=>check_crank
    })
}
fn crank_position(i:i32)->Point{
    let t=(45.+15.*i as f64).to_radians();
    p(150.+45.*t.cos(),200.+45.*t.sin())
}
fn slider_crank_case()->ToolScenario{
    let device="pen";let mut steps=vec![];
    setup_lines(&mut steps,GUIDE_LINE);setup_lines(&mut steps,LINE);setup_circles(&mut steps);
    steps.push(action(POINT,json!({"settings":{"lock_snaps":true}})));
    shape(&mut steps,device,GUIDE_LINE,p(30.,200.),p(600.,200.));
    shape(&mut steps,device,GUIDE_CIRCLE,p(150.,200.),p(150.,245.));
    let a=crank_position(0);
    steps.push(gesture(device,POINT,&[a]));
    shape(&mut steps,device,GUIDE_CIRCLE,a,p(a.x,a.y+120.));
    let b=p(a.x+(120_f64.powi(2)-(a.y-200.).powi(2)).sqrt(),200.);
    steps.push(gesture(device,POINT,&[p(b.x+1.,b.y+1.)]));
    shape(&mut steps,device,LINE,p(150.,200.),a);
    shape(&mut steps,device,LINE,a,b);
    steps.push(ScenarioStep::Check(check_crank));
    normal_construction(&mut steps);
    steps.push(gesture(device,NORMAL,&[a]));
    steps.push(ScenarioStep::Check(|editor|{
        let id=*editor.selection().first().ok_or("missing crank driver selection")?;
        let o=editor.document().object(id).ok_or("missing driver")?;
        require(o.geometry_bindings.get("point").is_some_and(|b|b.feature.feature=="circumference"),"Normal must select the moving point, not the underlying circle")
    }));
    // A complete revolution and a reverse revolution. Every step checks
    // actual committed geometry, not only the final screenshot.
    for i in 0..24{
        steps.push(gesture(device,NORMAL,&[crank_position(i),crank_position(i+1)]));
        steps.push(crank_checkpoint(i+1));
    }
    steps.push(ScenarioStep::Check(check_crank_start));
    for i in (1..=24).rev(){
        steps.push(gesture(device,NORMAL,&[crank_position(i),crank_position(i-1)]));
        steps.push(crank_checkpoint(i-1));
    }
    steps.push(ScenarioStep::Check(check_crank_start));
    // End at a non-cardinal pose for the visual gallery.
    steps.push(gesture(device,NORMAL,&[a,crank_position(3)]));
    steps.push(ScenarioStep::Check(check_crank));
    steps.push(follow(true));
    ToolScenario{method:"workflow/slider-crank".into(),device:device.into(),steps}
}
fn check_equilateral(editor:&Editor)->Result<()>{
    let doc=editor.document();
    let crossing=doc.objects().iter().find(|o|o.intersection.is_some()).ok_or("missing triangle vertex relation")?;
    let apex=p(250.,240.-200.*3_f64.sqrt()/2.);
    require(close(world_point(crossing)?,apex),"triangle vertex differs from analytic intersection")?;
    let lines=painted_lines(editor);
    require(lines.len()==3,"expected three triangle edges")?;
    for l in lines{require((line_length(l)?-200.).abs()<1e-4,"equilateral edge has incorrect length")?;}
    require(editor.render()?.unavailable.is_empty(),"triangle has unavailable geometry")
}
fn equilateral_case()->ToolScenario{
    let device="pen";let mut steps=vec![];
    setup_lines(&mut steps,GUIDE_LINE);setup_lines(&mut steps,LINE);setup_circles(&mut steps);
    let a=p(150.,240.);let b=p(350.,240.);let c=p(250.,240.-200.*3_f64.sqrt()/2.);
    shape(&mut steps,device,GUIDE_LINE,a,b);
    shape(&mut steps,device,GUIDE_CIRCLE,a,b);
    shape(&mut steps,device,GUIDE_CIRCLE,b,a);
    steps.push(gesture(device,POINT,&[p(c.x,c.y+1.)]));
    for (a,b) in [(a,b),(b,c),(c,a)]{shape(&mut steps,device,LINE,a,b);}
    steps.push(ScenarioStep::Check(check_equilateral));
    steps.push(follow(true));
    ToolScenario{method:"workflow/compass-equilateral".into(),device:device.into(),steps}
}
fn check_diamond(editor:&Editor)->Result<()>{
    let doc=editor.document();
    let circle=doc.objects().iter().find(|o|o.type_id=="phenix.geometry.guide.circle").ok_or("missing diamond circle")?;
    let center=circle.geometry_bindings.get("center").ok_or("circle center not bound")?;
    let center=doc.object(center.object_id).ok_or("missing diamond center")?;
    require(center.intersection.is_some()&&close(world_point(center)?,p(300.,220.)),"diamond center must be diagonal intersection")?;
    let points:Vec<_>=doc.objects().iter().filter(|o|o.intersection.as_ref().is_some_and(|r|r.curves.iter().any(|c|c.object_id==circle.id))).collect();
    require(points.len()==4,"diamond requires four persistent circle-diagonal crossings")?;
    for q in points{require((distance(world_point(q)?,p(300.,220.))-100.).abs()<1e-4,"diamond vertex not on circle")?;}
    let lines=painted_lines(editor);
    require(lines.len()==8,"expected square and inner diamond edges")?;
    for (i,l) in lines.into_iter().enumerate(){let want=if i<4{280.}else{100.*2_f64.sqrt()};require((line_length(l)?-want).abs()<1e-4,"incorrect nested-square edge length")?;}
    require(editor.render()?.unavailable.is_empty(),"diamond has unavailable geometry")
}
fn diamond_case()->ToolScenario{
    let device="pen";let mut steps=vec![];
    setup_lines(&mut steps,GUIDE_LINE);setup_lines(&mut steps,LINE);setup_circles(&mut steps);
    let square=[p(160.,80.),p(440.,80.),p(440.,360.),p(160.,360.)];
    for i in 0..4{shape(&mut steps,device,GUIDE_LINE,square[i],square[(i+1)%4]);}
    for (i,j) in [(0,2),(1,3)]{shape(&mut steps,device,GUIDE_LINE,square[i],square[j]);}
    steps.push(gesture(device,POINT,&[p(301.,221.)]));
    shape(&mut steps,device,GUIDE_CIRCLE,p(300.,220.),p(400.,220.));
    let d=100./2_f64.sqrt();
    let inner=[p(300.-d,220.-d),p(300.+d,220.-d),p(300.+d,220.+d),p(300.-d,220.+d)];
    for q in inner{steps.push(gesture(device,POINT,&[p(q.x+0.5,q.y+0.5)]));}
    for polygon in [square,inner]{for i in 0..4{shape(&mut steps,device,LINE,polygon[i],polygon[(i+1)%4]);}}
    steps.push(ScenarioStep::Check(check_diamond));
    steps.push(follow(true));
    ToolScenario{method:"workflow/inscribed-square".into(),device:device.into(),steps}
}


fn expect_counts(objects:usize,selection:Option<usize>)->ScenarioStep{
    ScenarioStep::Expect(canvas_core::ScenarioExpectation{objects:Some(objects),selection,..Default::default()})
}
fn check_normal_moved(editor:&Editor)->Result<()>{
    let line=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.line").ok_or("missing selected guide")?;
    require(close(endpoint(line,"start")?,p(80.,100.))&&close(endpoint(line,"end")?,p(260.,140.)),"Normal endpoint drag failed")?;
    require(editor.selection().len()==1,"Normal lost selected endpoint")
}
fn check_normal_properties(editor:&Editor)->Result<()>{
    let line=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.line").ok_or("missing selected guide")?;
    let menu=editor.context_menu(NORMAL,p(170.,120.))?.ok_or("missing Normal context menu")?;
    let action=menu.choices.iter().find(|c|c.label=="Properties").ok_or("Properties missing from Normal menu")?;
    require(action.input["object"].as_str()==Some(line.id.to_string().as_str()),"Properties targets wrong guide")?;
    let fields=editor.read(NORMAL).geometry_properties(line.id)?;
    require(fields.iter().any(|f|f.key=="length"&&f.read_only_reason.is_none()),"free line length must be editable")
}
fn simple_normal_case(device:&str)->ToolScenario{
    let mut steps=vec![];
    setup_lines(&mut steps,GUIDE_LINE);
    steps.push(gesture(device,GUIDE_LINE,&[p(80.,100.),p(220.,100.)]));
    normal_construction(&mut steps);
    steps.push(gesture(device,NORMAL,&[p(220.,100.)]));
    steps.push(ScenarioStep::Check(check_plate_selected));
    steps.push(gesture(device,NORMAL,&[p(220.,100.),p(260.,140.)]));
    steps.push(ScenarioStep::Check(check_normal_moved));
    steps.push(gesture(device,NORMAL,&[p(400.,320.)]));
    steps.push(expect_counts(3,Some(0)));
    steps.push(ScenarioStep::Check(|editor|{
        // A provisional tap must highlight the sloped guide itself,
        // not an unrelated bounding rectangle around it.
        let preview=editor.preview(NORMAL,&scenario_samples("mouse",&[p(170.,120.)]))?;
        require(preview.paths.iter().any(|primitive|match primitive{
            canvas_core::Primitive::Path{commands,stroke:Some(stroke),..}=>{
                (stroke.width*editor.view().scale-3.).abs()<1e-8&&
                matches!(commands.as_slice(),[canvas_core::PathCommand::Move(_),canvas_core::PathCommand::Line(_)])
            },
            _=>false
        }),"provisional guide selection must highlight the actual curve")
    }));
    steps.push(gesture(device,NORMAL,&[p(170.,120.)]));
    steps.push(ScenarioStep::Check(check_normal_properties));
    steps.push(action(NORMAL,json!({"context":"set-property","change":{"key":"angle","value":0.,"reference":"start"}})));
    steps.push(ScenarioStep::Check(|editor|{
        let line=editor.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.line").ok_or("missing line")?;
        let a=endpoint(line,"start")?;let b=endpoint(line,"end")?;
        require(close(a,p(80.,100.))&&(b.y-100.).abs()<1e-4&&(distance(a,b)-180_f64.hypot(40.)).abs()<1e-4,"numeric angle did not preserve length and start")
    }));
    steps.push(follow(true));
    ToolScenario{method:"interaction/normal".into(),device:device.into(),steps}
}
fn simple_insert_case(device:&str)->ToolScenario{
    let mut steps=vec![follow(false)];
    steps.push(gesture(device,PEN,&[p(80.,80.),p(110.,100.),p(140.,80.)]));
    steps.push(expect_counts(1,None));
    steps.push(gesture(device,PEN,&[p(140.,80.),p(180.,100.),p(210.,80.)]));
    steps.push(expect_counts(2,None));
    steps.push(ScenarioStep::Check(|editor|{
        require(editor.selection().is_empty(),"continuous ink must not auto-select")?;
        require(editor.document().objects().iter().all(|o|o.type_id==canvas_ink::TYPE),"ink insertion produced non-ink objects")
    }));
    let rect="phenix.geometry.rectangle-tool";
    steps.push(gesture(device,rect,&[p(80.,160.),p(240.,260.)]));
    steps.push(expect_counts(4,Some(1)));
    steps.push(ScenarioStep::Check(|editor|{
        let o=editor.document().objects().last().ok_or("missing rectangle")?;
        require(o.type_id=="phenix.geometry.rectangle"&&o.path_source.is_some(),"quick shape must have linked definition")
    }));
    steps.push(action(NORMAL,json!({"settings":{"scope":"artwork","alignment_distance":0.}})));
    steps.push(action(NORMAL,json!({"context":"clear"})));
    steps.push(gesture(device,NORMAL,&[p(160.,160.)]));
    steps.push(expect_counts(4,Some(1)));
    steps.push(ScenarioStep::Check(|editor|{
        let id=*editor.selection().first().ok_or("no selected artwork")?;
        require(editor.document().object(id).is_some_and(|o|o.type_id=="phenix.geometry.rectangle"),"Normal must select painted rectangle")
    }));
    steps.push(follow(false));
    ToolScenario{method:"interaction/insert".into(),device:device.into(),steps}
}
fn simple_construct_case(device:&str)->ToolScenario{
    let mut steps=vec![];
    setup_lines(&mut steps,GUIDE_LINE);
    steps.push(gesture(device,GUIDE_LINE,&[p(80.,100.)]));
    steps.push(ScenarioStep::Check(|editor|{
        require(editor.document().objects().is_empty()&&editor.interaction_status(GUIDE_LINE)?.is_some_and(|s|s.pending),"first endpoint must remain draft-only")
    }));
    steps.push(action(GUIDE_LINE,json!({"construction":{"kind":"cancel"}})));
    steps.push(ScenarioStep::Check(|editor|{
        require(editor.document().objects().is_empty()&&!editor.interaction_status(GUIDE_LINE)?.is_some_and(|s|s.pending),"cancel must discard the entire draft")
    }));
    steps.push(gesture(device,GUIDE_LINE,&[p(80.,100.)]));
    steps.push(gesture(device,GUIDE_LINE,&[p(220.,100.)]));
    steps.push(expect_counts(3,None));
    steps.push(gesture(device,GUIDE_LINE,&[p(220.,100.),p(250.,100.)]));
    steps.push(expect_counts(3,Some(1)));
    steps.push(gesture(device,GUIDE_LINE,&[p(350.,100.),p(350.,240.)]));
    steps.push(expect_counts(3,Some(0)));
    steps.push(gesture(device,GUIDE_LINE,&[p(250.,100.),p(250.,240.)]));
    steps.push(expect_counts(5,None));
    steps.push(ScenarioStep::Check(|editor|{
        let lines:Vec<_>=editor.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").collect();
        require(lines.len()==2&&close(endpoint(lines[0],"end")?,p(250.,100.)),"second creation modified first guide")?;
        require(lines[0].geometry_bindings["end"]==lines[1].geometry_bindings["start"],"second guide must reuse point")?;
        require(editor.render()?.groups.iter().all(|(_,paths,_)|paths.is_empty()),"construction must not paint artwork")
    }));
    steps.push(follow(true));
    ToolScenario{method:"interaction/construct".into(),device:device.into(),steps}
}

const AREA:&str=canvas_geometry::AREA_TOOL;
const SEGMENT:&str=canvas_geometry::SEGMENT_TOOL;
const FILL:&str=canvas_geometry::FILL_TOOL;
const OUTLINE:&str=canvas_geometry::OUTLINE_TOOL;
fn region_fixture(device:&str)->Vec<ScenarioStep>{
    let mut steps=vec![];setup_lines(&mut steps,GUIDE_LINE);
    for (a,b) in [(p(100.,100.),p(300.,100.)),(p(300.,100.),p(300.,260.)),
        (p(300.,260.),p(100.,260.)),(p(100.,260.),p(100.,100.)),
        (p(200.,70.),p(200.,290.)),(p(70.,180.),p(330.,180.))]{
        shape(&mut steps,device,GUIDE_LINE,a,b);
    }
    steps
}
fn selected_relation(editor:&Editor)->Result<&canvas_core::RegionRelation>{
    let id=*editor.selection().first().ok_or("missing selected derived geometry")?;
    editor.document().object(id).and_then(|o|o.region_source.as_ref()).ok_or_else(||"missing native region relation".into())
}
fn area_segments_case(device:&str)->ToolScenario{
    let mut steps=region_fixture(device);
    steps.push(gesture(device,AREA,&[p(140.,140.),p(260.,140.)]));
    steps.push(ScenarioStep::Check(|e|{
        let r=selected_relation(e)?;require(r.is_fillable()&&r.paths.len()==1&&r.paths[0].spans.len()==4,"sweep should combine two top cells without internal boundary")
    }));
    normal_construction(&mut steps);
    steps.push(gesture(device,NORMAL,&[p(150.,100.)]));
    steps.push(ScenarioStep::Check(|e|require(selected_relation(e)?.paths[0].spans.len()==4,"Normal must reselect derived area on its shared boundary")));
    steps.push(action(AREA,json!({"settings":{"operation":"add"}})));
    steps.push(gesture(device,AREA,&[p(260.,220.)]));
    steps.push(ScenarioStep::Check(|e|require(selected_relation(e)?.paths[0].spans.len()==6,"add should extend selected region")));
    steps.push(action(AREA,json!({"settings":{"operation":"subtract"}})));
    steps.push(gesture(device,AREA,&[p(260.,220.)]));
    steps.push(ScenarioStep::Check(|e|require(selected_relation(e)?.paths[0].spans.len()==4,"subtract should restore original area")));
    steps.push(ScenarioStep::Check(|e|require(e.render()?.groups.iter().all(|(_,p,_)|p.is_empty()),"area reference must not paint")));
    steps.push(action(FILL,json!({"settings":{"color":[62,158,132]}})));
    steps.push(ScenarioStep::Check(|e|require(e.interaction_status(FILL)?.is_some_and(|s|s.confirm.is_some()),"selected area must offer fill")));
    ToolScenario{method:"workflow/area-segment-selection".into(),device:device.into(),steps}
}
fn corner_touching_area_case(device:&str)->ToolScenario{
    let mut steps=region_fixture(device);
    // Cross the shared vertex exactly. Neither of the other two cells
    // has an interior traversed by this gesture.
    steps.push(gesture(device,AREA,&[p(140.,132.),p(200.,180.),p(260.,228.)]));
    steps.push(ScenarioStep::Check(|e|{
        let r=selected_relation(e)?;
        require(r.is_fillable()&&r.paths.len()==2&&r.paths.iter().all(|p|p.spans.len()==4),"corner-touching areas must retain two independent closed boundaries")
    }));
    steps.push(action(FILL,json!({"settings":{"color":[62,158,132]}})));
    steps.push(action(FILL,json!({"selected_source":true})));
    steps.push(ScenarioStep::Check(check_region_fill));
    steps.push(action(OUTLINE,json!({"settings":{"color":[28,76,69],"width":3.}})));
    steps.push(action(OUTLINE,json!({"selected_source":true})));
    steps.push(ScenarioStep::Check(|e|{
        let o=e.document().objects().last().ok_or("missing outline")?;
        require(o.type_id=="phenix.geometry.outline"&&o.path_source.is_some(),"outline must retain the multi-area source")
    }));
    ToolScenario{method:"workflow/corner-touching-area-fill-outline".into(),device:device.into(),steps}
}
fn closed_outline_case(device:&str)->ToolScenario{
    let mut steps=region_fixture(device);
    steps.push(gesture(device,SEGMENT,&[p(102.,102.),p(198.,102.),p(298.,102.),p(298.,178.),p(298.,258.),p(202.,258.),p(102.,258.),p(102.,182.),p(102.,102.)]));
    steps.push(ScenarioStep::Check(|e|{
        let r=selected_relation(e)?;
        require(r.is_fillable()&&r.paths.len()==1&&r.paths[0].spans.len()==4,"rough outline must close around all four cells")
    }));
    steps.push(ScenarioStep::Check(|e|require(e.interaction_status(FILL)?.is_some_and(|s|s.confirm.is_some()),"closed outline must offer fill")));
    ToolScenario{method:"workflow/closed-guide-outline".into(),device:device.into(),steps}
}
fn check_region_fill(editor:&Editor)->Result<()>{
    let fill=editor.document().objects().last().ok_or("missing filled region")?;
    require(fill.type_id=="phenix.geometry.fill"&&fill.path_source.is_some(),"fill must retain source identity")?;
    require(editor.render()?.groups.iter().any(|(_,paths,_)|paths.iter().any(|p|matches!(p,canvas_core::Primitive::Path{fill:Some(_),..}))),"fill must render as visible area")
}
fn painted_region_case(device:&str,from_outline:bool)->ToolScenario{
    let mut case=if from_outline{closed_outline_case(device)}else{area_segments_case(device)};
    case.steps.push(action(FILL,json!({"settings":{"color":[62,158,132]}})));
    case.steps.push(action(FILL,json!({"selected_source":true})));
    case.steps.push(ScenarioStep::Check(check_region_fill));
    case.steps.push(action(OUTLINE,json!({"settings":{"color":[28,76,69],"width":3.}})));
    case.steps.push(action(OUTLINE,json!({"selected_source":true})));
    case.steps.push(ScenarioStep::Check(|e|{
        let o=e.document().objects().last().ok_or("missing outline")?;
        require(o.type_id=="phenix.geometry.outline"&&o.path_source.is_some(),"outline must retain area source")
    }));
    case.method=if from_outline{"workflow/closed-outline-to-fill".into()}else{"workflow/area-to-fill-and-outline".into()};
    case
}
#[test]
fn indexed_selection_includes_path_only_references()->Result<()>{
    let mut editor=Editor::new(canvas_core::Document::default(),canvas_standard::contributions()?)?;
    canvas_core::run_tool_scenario(&mut editor,PEN,&area_segments_case("mouse"))?;
    let id=*editor.selection().first().ok_or("missing area")?;
    let mut doc=editor.document().clone();
    // Build enough unrelated paint objects to activate the adaptive index.
    let mut seed=Editor::new(canvas_core::Document::default(),canvas_standard::contributions()?)?;
    seed.apply_gesture(PEN,0,&scenario_samples("mouse",&[p(900.,900.),p(920.,920.)]))?;
    let ink=seed.document().objects().last().ok_or("missing ink fixture")?;
    for _ in 0..128{doc.insert(0,&ink.type_id,ink.schema,(*ink.payload).clone())?;}
    let editor=Editor::new(doc,canvas_standard::contributions()?)?;
    let polygon=[p(90.,90.),p(310.,90.),p(310.,190.),p(90.,190.)];
    for _ in 0..4{
        let read=editor.read(NORMAL);
        require(read.nearest_selectable_reference(p(150.,100.),8.)?==Some(id),"indexed boundary tap lost derived area")?;
        let hits=read.reference_region_hits(&polygon,true)?;
        require(hits.contains(&id)&&hits==editor.read(NORMAL).exhaustive().reference_region_hits(&polygon,true)?,"indexed region selection differs from exhaustive selection")?;
    }
    Ok(())
}
#[test]
fn area_membership_survives_pan_to_disconnected_region()->Result<()>{
    let mut steps=region_fixture("mouse");
    for (a,b) in [(p(800.,100.),p(1000.,100.)),(p(1000.,100.),p(1000.,260.)),
        (p(1000.,260.),p(800.,260.)),(p(800.,260.),p(800.,100.))]{
        shape(&mut steps,"mouse",GUIDE_LINE,a,b);
    }
    let mut editor=Editor::new(canvas_core::Document::default(),canvas_standard::contributions()?)?;
    steps.push(ScenarioStep::Check(|editor|{
        require(editor.document().objects().iter().filter(|o|o.type_id=="phenix.geometry.guide.line").count()==10,"fixture must contain both disconnected regions")
    }));
    let fixture=ToolScenario{method:"cross-viewport-area-fixture".into(),device:"mouse".into(),steps};
    canvas_core::run_tool_scenario(&mut editor,PEN,&fixture)?;
    // Force the indexed path: an exhaustive scan of finite guides can
    // accidentally mask missing offscreen sources in the query bounds.
    let mut doc=editor.document().clone();
    let mut seed=Editor::new(canvas_core::Document::default(),canvas_standard::contributions()?)?;
    seed.apply_gesture(PEN,0,&scenario_samples("mouse",&[p(900.,900.),p(920.,920.)]))?;
    let ink=seed.document().objects().last().ok_or("missing ink fixture")?;
    for _ in 0..128{doc.insert(0,&ink.type_id,ink.schema,(*ink.payload).clone())?;}
    let mut editor=Editor::new(doc,canvas_standard::contributions()?)?;
    editor.set_screen_extent(400.,400.)?;
    for _ in 0..4{
        editor.read(AREA).construction_arrangement([0.,0.,400.,400.],0.15,&std::collections::BTreeSet::new())?;
    }
    editor.apply_gesture(AREA,0,&scenario_samples("mouse",&[p(140.,140.)]))?;
    let id=*editor.selection().first().ok_or("missing initial area")?;
    require(selected_relation(&editor)?.paths.len()==1,"initial area should be one loop")?;
    editor.set_view(canvas_core::Viewport{offset:p(-700.,0.),..Default::default()})?;
    editor.apply(AREA,0,json!({"settings":{"operation":"add"}}))?;
    editor.apply_gesture(AREA,0,&scenario_samples("mouse",&[p(200.,180.)]))?;
    require(editor.selection().first()==Some(&id)&&selected_relation(&editor)?.paths.len()==2,"adding an offscreen-separated face must preserve the initial region")?;
    editor.apply(AREA,0,json!({"settings":{"operation":"subtract"}}))?;
    editor.apply_gesture(AREA,0,&scenario_samples("mouse",&[p(200.,180.)]))?;
    require(editor.selection().first()==Some(&id)&&selected_relation(&editor)?.paths.len()==1,"subtracting the second face must preserve the offscreen region")
}
#[test]
fn region_complete_subtraction_is_undoable()->Result<()>{
    let mut editor=Editor::new(canvas_core::Document::default(),canvas_standard::contributions()?)?;
    let case=area_segments_case("mouse");
    canvas_core::run_tool_scenario(&mut editor,PEN,&case)?;
    let source=*editor.selection().first().ok_or("missing region")?;
    let count=editor.document().objects().len();
    editor.apply(AREA,0,json!({"settings":{"operation":"subtract"}}))?;
    editor.apply_gesture(AREA,0,&scenario_samples("mouse",&[p(140.,140.),p(260.,140.)]))?;
    require(editor.document().object(source).is_none()&&editor.document().objects().len()+1==count,"last subtraction should remove only derived area")?;
    require(editor.undo()&&editor.document().object(source).is_some(),"undo must restore area")
}
#[test]
fn region_source_appearance_workflow()->Result<()>{
    let mut editor=Editor::new(canvas_core::Document::default(),canvas_standard::contributions()?)?;
    let case=closed_outline_case("mouse");
    canvas_core::run_tool_scenario(&mut editor,PEN,&case)?;
    let source=*editor.selection().first().ok_or("missing outline")?;
    let input=editor.interaction_status(FILL)?.and_then(|s|s.confirm).ok_or("missing fill action")?;
    editor.apply(FILL,0,input)?;
    let fill=editor.document().objects().last().ok_or("missing fill")?;
    require(fill.path_source==Some(source),"fill must depend on closed outline")?;
    let fill_id=fill.id;
    require(editor.render()?.groups.iter().any(|(_,paths,_)|paths.iter().any(|p|matches!(p,canvas_core::Primitive::Path{fill:Some(_),..}))),"fill must produce visible area")?;
    // Preview a new boundary for the existing definition. Its painted
    // consumer must be replaced too, while the actual document is intact.
    let before=editor.document().object(fill_id).unwrap().payload.clone();
    let read=editor.read(AREA);
    let arrangement=read.construction_arrangement([0.,0.,500.,400.],0.15,&std::collections::BTreeSet::new())?;
    let faces=canvas_core::trace_area_faces(&arrangement.faces,&[p(140.,140.)])?;
    let relation=read.arrangement_area_relation(&arrangement,&faces,0.15)?;
    let preview=read.preview_region_edit(source,Some(&relation))?;
    require(preview.replace_overlay&&preview.hidden_objects.contains(&fill_id)&&preview.groups.iter().any(|(_,paths)|paths.iter().any(|p|matches!(p,canvas_core::Primitive::Path{fill:Some(_),..}))),"linked fill must update in region edit preview")?;
    require(editor.document().object(fill_id).unwrap().payload==before,"preview mutated committed fill")?;
    let removal=read.preview_region_edit(source,None)?;
    require(removal.replace_overlay&&removal.hidden_objects.contains(&source)&&removal.hidden_objects.contains(&fill_id),"removal preview must hide dependent fill")?;
    let input=editor.interaction_status(OUTLINE)?.and_then(|s|s.confirm).ok_or("missing outline action")?;
    editor.apply(OUTLINE,0,input)?;
    let outline=editor.document().objects().last().ok_or("missing outline artwork")?;
    require(outline.type_id=="phenix.geometry.outline"&&outline.path_source.is_some(),"area to outline must retain source")?;
    require(editor.undo()&&editor.redo(),"outline creation must be undoable")?;
    Ok(())
}
fn oval_intersection_case(device:&str)->ToolScenario{
    const OVAL:&str="phenix.geometry.construct.oval";
    let mut steps=vec![];setup_lines(&mut steps,GUIDE_LINE);
    steps.push(action(OVAL,json!({"settings":{"boundaries":false,"snap_property":"off"}})));
    shape(&mut steps,device,OVAL,p(100.,180.),p(300.,260.));
    // Three sides cross the upper perimeter of the oval. The bottom
    // ends must be divided at the oval, not treated as full guide lines.
    for (a,b) in [(p(150.,130.),p(250.,130.)),(p(150.,130.),p(150.,220.)),(p(250.,130.),p(250.,220.))]{
        shape(&mut steps,device,GUIDE_LINE,a,b);
    }
    steps.push(ScenarioStep::Check(|e|{
        let read=e.read(AREA);
        let a=read.construction_arrangement([0.,0.,500.,400.],0.1,&std::collections::BTreeSet::new())?;
        let oval=e.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.oval").ok_or("missing oval guide")?;
        require(a.edges.iter().filter(|edge|edge.span.object_id==oval.id).count()>=3,"oval perimeter must split at side intersections")?;
        for x in [150.,250.]{
            require(a.vertices.iter().any(|v|close(*v,p(x,180.))),"side must split at the oval perimeter")?;
        }
        let faces=canvas_core::trace_area_faces(&a.faces,&[p(180.,155.)])?;
        require(faces.len()==1,"three sides and oval must enclose a face")?;
        let relation=read.arrangement_area_relation(&a,&faces,0.1)?;
        require(relation.is_fillable()&&relation.paths.iter().flat_map(|p|&p.spans).any(|s|s.span.object_id==oval.id),"area must retain oval source")
    }));
    steps.push(gesture(device,AREA,&[p(180.,155.)]));
    steps.push(action(FILL,json!({"settings":{"color":[62,158,132]}})));
    steps.push(action(FILL,json!({"selected_source":true})));
    steps.push(ScenarioStep::Check(check_region_fill));
    ToolScenario{method:"workflow/oval-intersection-fill".into(),device:device.into(),steps}
}
fn check_crossing_availability(editor:&Editor,available:bool)->Result<()>{
    let d=editor.document();
    let crossing=d.objects().iter().find(|o|o.intersection.is_some()).ok_or("lost persistent crossing identity")?;
    let circle=d.objects().iter().find(|o|o.type_id=="phenix.geometry.guide.circle").ok_or("lost dependent circle")?;
    require(circle.geometry_bindings.get("center").is_some_and(|a|a.object_id==crossing.id),"lost circle center binding")?;
    require(crossing.geometry_unavailable!=available&&circle.geometry_unavailable!=available,"dependency availability did not propagate")?;
    let visible:std::collections::BTreeSet<_>=editor.visible_objects().map(|o|o.id).collect();
    require(visible.contains(&crossing.id)==available&&visible.contains(&circle.id)==available,"stale geometry in visible scene")?;
    let scene=editor.render()?;
    require(scene.groups.iter().all(|(_,_,id)|available||!id.is_some_and(|id|id==crossing.id||id==circle.id)),"unavailable geometry rendered")?;
    if available{
        let at:Point=serde_json::from_value((*crossing.payload).clone())?;
        let center:Point=serde_json::from_value(circle.payload["center"].clone())?;
        require(close(crossing.transform.apply(at),circle.transform.apply(center)),"recovered circle center differs from crossing")?;
    }
    Ok(())
}
fn crossing_recovery_cases()->Vec<ToolScenario>{
    let device="pen";
    let mut steps=vec![action(GUIDE_LINE,json!({"settings":{"lock_snaps":true,"snap_property":"off"}}))];
    shape(&mut steps,device,GUIDE_LINE,p(120.,220.),p(520.,220.));
    shape(&mut steps,device,GUIDE_LINE,p(320.,110.),p(320.,330.));
    steps.push(action(GUIDE_LINE,json!({"construction":{"kind":"cancel"}})));
    steps.push(gesture(device,canvas_geometry::POINT_TOOL,&[p(321.,221.)]));
    steps.push(action(GUIDE_CIRCLE,json!({"settings":{"circle_method":"radius","lock_snaps":true,"snap_property":"off"}})));
    let radial=24./2_f64.sqrt();
    steps.push(gesture(device,GUIDE_CIRCLE,&[p(320.,220.),p(320.+radial,220.+radial)]));
    steps.push(action(NORMAL,json!({"settings":{"scope":"construction","alignment_distance":0.}})));
    steps.push(action(NORMAL,json!({"context":"clear"})));
    steps.push(ScenarioStep::Check(|e|check_crossing_availability(e,true)));
    // Shorten the finite guide until its crossing no longer exists,
    // then move the same source point back. The two derived definitions
    // must survive both gestures with no manually recreated objects.
    steps.push(gesture(device,NORMAL,&[p(520.,220.),p(520.,220.)]));
    steps.push(gesture(device,NORMAL,&[p(520.,220.),p(280.,220.)]));
    steps.push(ScenarioStep::Check(|e|check_crossing_availability(e,false)));
    let mut lost=steps.clone();
    lost.push(follow(true));
    lost.push(ScenarioStep::Check(check_visible));
    lost.push(ScenarioStep::Check(|e|check_crossing_availability(e,false)));
    steps.push(action(NORMAL,json!({"context":"clear"})));
    steps.push(gesture(device,NORMAL,&[p(280.,220.),p(280.,220.)]));
    steps.push(gesture(device,NORMAL,&[p(280.,220.),p(520.,220.)]));
    steps.push(ScenarioStep::Check(|e|check_crossing_availability(e,true)));
    steps.push(follow(true));
    steps.push(ScenarioStep::Check(check_visible));
    steps.push(ScenarioStep::Check(|e|check_crossing_availability(e,true)));
    vec![
        ToolScenario{method:"workflow/crossing-disappearance".into(),device:device.into(),steps:lost},
        ToolScenario{method:"workflow/crossing-disappearance-recovery".into(),device:device.into(),steps},
    ]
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
        out.push(simple_normal_case(device));
        out.push(simple_insert_case(device));
        out.push(simple_construct_case(device));
        out.push(area_segments_case(device));
        out.push(corner_touching_area_case(device));
        out.push(closed_outline_case(device));
        out.push(painted_region_case(device,false));
        out.push(painted_region_case(device,true));
        out.push(oval_intersection_case(device));
    }
    out.push(plate_case());
    out.extend(crossing_recovery_cases());
    out.push(slider_crank_case());
    out.push(equilateral_case());
    out.push(diamond_case());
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


// Use real contributed providers, not mathematical substitutes. The
// crossing point is placed at the same document coordinate for every
// shape, with a known transverse tangent and non-coincident boundaries.
#[test]
fn all_curve_guides_intersections_segments_and_fill()->Result<()>{
    use canvas_core::{Document,Transform};
    use std::collections::BTreeSet;
    struct Fixture{
        id:&'static str,payload:Value,at:Point,tangent:f64,interior:Option<Point>,
    }
    let a=0.7_f64;
    let (s,c)=a.sin_cos();
    let t=0.4_f64;let u=1.-t;
    let bez=[p(-100.,-25.),p(-30.,25.),p(30.,25.),p(100.,-25.)];
    let b=Point::new(
        u.powi(3)*bez[0].x+3.*u*u*t*bez[1].x+3.*u*t*t*bez[2].x+t.powi(3)*bez[3].x,
        u.powi(3)*bez[0].y+3.*u*u*t*bez[1].y+3.*u*t*t*bez[2].y+t.powi(3)*bez[3].y);
    let tangent=(bez[1]-bez[0])*(3.*u*u)+(bez[2]-bez[1])*(6.*u*t)+(bez[3]-bez[2])*(3.*t*t);
    let fixtures=[
        Fixture{id:"phenix.geometry.guide.line",payload:json!({"start":p(-90.,0.),"end":p(100.,0.)}),at:p(0.,0.),tangent:0.,interior:None},
        Fixture{id:"phenix.geometry.guide.ray",payload:json!({"start":p(-90.,0.),"end":p(100.,0.)}),at:p(0.,0.),tangent:0.,interior:None},
        Fixture{id:"phenix.geometry.guide.infinite-line",payload:json!({"start":p(-90.,0.),"end":p(100.,0.)}),at:p(0.,0.),tangent:0.,interior:None},
        Fixture{id:"phenix.geometry.guide.rectangle",payload:json!({"start":p(-90.,0.),"end":p(100.,65.)}),at:p(18.,0.),tangent:0.,interior:Some(p(5.,30.))},
        Fixture{id:"phenix.geometry.guide.circle",payload:json!({"center":p(0.,0.),"radius":55.}),at:p(55.*c,55.*s),tangent:c.atan2(-s),interior:Some(p(0.,0.))},
        Fixture{id:"phenix.geometry.guide.ellipse",payload:json!({"center":p(0.,0.),"axis":p(80.,0.),"minor":45.}),at:p(80.*c,45.*s),tangent:(45.*c).atan2(-80.*s),interior:Some(p(0.,0.))},
        Fixture{id:"phenix.geometry.guide.oval",payload:json!({"start":p(-100.,0.),"end":p(100.,60.)}),at:p(18.,0.),tangent:0.,interior:Some(p(0.,30.))},
        Fixture{id:"phenix.geometry.guide.cubic",payload:json!({"points":bez}),at:b,tangent:tangent.y.atan2(tangent.x),interior:None},
    ];
    let center=p(200.,200.);
    let placement=|f:&Fixture,second:bool|{
        let scale=if second{0.77}else{1.};
        let angle=if second{1.07}else{0.};
        Transform::translation(p(-f.at.x,-f.at.y))
            .then(Transform::rotation(angle-f.tangent))
            .then(Transform([scale,0.,0.,scale,0.,0.]))
            .then(Transform::translation(center))
    };
    let insert=|doc:&mut Document,f:&Fixture,second:bool|
        doc.insert_placed(0,f.id,1,f.payload.clone(),vec![],placement(f,second));
    let bounds=[0.,0.,500.,500.];
    let mut failures=Vec::new();
    let mut pairs=0;let mut segments=0;let mut fills=0;
    for (i,a) in fixtures.iter().enumerate(){
        for b in &fixtures[i..]{
            let result=(||->Result<()>{
                let mut doc=Document::default();
                let first=insert(&mut doc,a,false)?;let second=insert(&mut doc,b,true)?;
                let e=Editor::new(doc,canvas_standard::contributions()?)?;
                let read=e.read(AREA);
                let arrangement=read.construction_arrangement(bounds,0.1,&BTreeSet::new())?;
                let vertex=arrangement.vertices.iter().position(|v|close(*v,center)).ok_or("missing transverse crossing vertex")?;
                for id in [first,second]{
                    require(arrangement.edges.iter().filter(|edge|edge.span.object_id==id&&edge.vertices.contains(&vertex)).count()==2,
                        "crossing must split both native curves")?;
                }
                let hit=read.snap_match(p(200.4,199.6),4.)?.ok_or("missing intersection snap")?;
                require(hit.hit.kind==SnapKind::Intersection&&close(hit.hit.point,center)&&hit.intersection.is_some(),"crossing must offer persistent intersection snap")?;
                Ok(())
            })();
            match result{Ok(())=>pairs+=1,Err(e)=>failures.push(format!("intersection {}/{}: {e}",a.id,b.id))}
        }
        let result=(||->Result<()>{
            let mut doc=Document::default();let id=insert(&mut doc,a,false)?;
            for x in [176.,224.]{
                doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":p(x,165.),"end":p(x,235.)}))?;
            }
            let mut e=Editor::new(doc,canvas_standard::contributions()?)?;
            let stroke={
                let read=e.read(SEGMENT);
                let arrangement=read.construction_arrangement(bounds,0.1,&BTreeSet::new())?;
                let (index,edge)=arrangement.edges.iter().enumerate().find(|(_,edge)|{
                    if edge.span.object_id!=id{return false;}
                    let [v,w]=edge.vertices.map(|i|arrangement.vertices[i]);
                    (v.x.min(w.x)-176.).abs()<1e-4&&(v.x.max(w.x)-224.).abs()<1e-4&&
                    [v.y,w.y].iter().all(|y|(165. ..=235.).contains(y))
                }).ok_or("missing native segment between cutters")?;
                require(edge.vertices.iter().all(|&v|!arrangement.clipped_vertices[v]),"segment endpoints must be actual crossings")?;
                let mut stroke=Vec::new();
                // Trace only the interior, away from competing crossing edges.
                for x in [185.,195.,205.,215.]{
                    let q=edge.samples.windows(2).find_map(|w|{
                        let (a,b)=(w[0],w[1]);let dx=b.x-a.x;
                        if dx.abs()<1e-10||x<a.x.min(b.x)||x>a.x.max(b.x){None}
                        else{Some(p(x,a.y+(b.y-a.y)*(x-a.x)/dx))}
                    }).ok_or("missing interior segment sample")?;
                    stroke.push(q);
                }
                let chosen=canvas_core::trace_curve_segments(&arrangement.edges,&stroke,8.)?;
                require(chosen==vec![index],"trace must select only the intended split segment")?;
                let relation=read.arrangement_segment_relation(&arrangement,&BTreeSet::from([index]),0.1)?;
                require(!relation.is_fillable()&&relation.paths.len()==1&&relation.paths[0].spans.len()==1,"segment must be one open native span")?;
                require(relation.paths[0].spans[0].crossings.iter().all(Option::is_some),"segment endpoints must retain both crossing relations")?;
                require(!read.materialize_region(&relation)?.is_empty(),"native span must materialize")?;
                stroke
            };
            e.apply_gesture(SEGMENT,0,&scenario_samples("mouse",&stroke))?;
            let relation=selected_relation(&e)?;
            require(relation.paths.len()==1&&relation.paths[0].spans.len()==1&&relation.paths[0].spans[0].span.object_id==id,"real segment tool must commit intended source span")?;
            e.apply(OUTLINE,0,json!({"selected_source":true}))?;
            let outline=e.document().objects().last().ok_or("missing outlined segment")?;
            require(outline.type_id=="phenix.geometry.outline"&&outline.path_source.is_some(),"open segment outline must retain source link")?;
            require(e.undo()&&e.redo(),"segment outline must undo and redo")?;
            Ok(())
        })();
        match result{Ok(())=>segments+=1,Err(e)=>failures.push(format!("segment {}: {e}",a.id))}
        if let Some(interior)=a.interior{
            let result=(||->Result<()>{
                let mut doc=Document::default();let id=insert(&mut doc,a,false)?;
                let mut e=Editor::new(doc,canvas_standard::contributions()?)?;
                e.apply_gesture(AREA,0,&scenario_samples("mouse",&[placement(a,false).apply(interior)]))?;
                let relation=selected_relation(&e)?;
                require(relation.is_fillable()&&relation.paths.len()==1&&relation.paths[0].spans.iter().all(|s|s.span.object_id==id),"closed source must produce a fillable native loop")?;
                e.apply(FILL,0,json!({"selected_source":true}))?;
                check_region_fill(&e)?;
                require(e.undo()&&e.redo(),"area fill must undo and redo")?;
                Ok(())
            })();
            match result{Ok(())=>fills+=1,Err(e)=>failures.push(format!("area/fill {}: {e}",a.id))}
        }
    }
    eprintln!("curve guide matrix: {pairs}/36 intersection pairs, {segments}/8 segment outlines, {fills}/4 area fills");
    if !failures.is_empty(){return Err(failures.join("\n").into());}
    require(pairs==36&&segments==8&&fills==4,"incomplete curve guide matrix")
}


#[test]
fn circle_retains_off_axis_intersection_as_defining_point()->Result<()>{
    circle_intersection_capture(false)?;
    circle_intersection_capture(true)
}
fn circle_intersection_capture(direct:bool)->Result<()>{
    use canvas_core::{Document,GeometryAnchor,FeatureCoordinate};
    let mut doc=Document::default();
    let horizontal=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":p(100.,230.),"end":p(400.,230.)}))?;
    let vertical=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":p(260.,100.),"end":p(260.,400.)}))?;
    let mut e=Editor::new(doc,canvas_standard::contributions()?)?;
    let previous=if direct{None}else{
        e.apply(POINT,0,json!({"settings":{"lock_snaps":true}}))?;
        e.apply_gesture(POINT,0,&scenario_samples("mouse",&[p(260.,230.)]))?;
        let crossing=e.document().objects().last().ok_or("missing point")?.id;
        require(e.document().object(crossing).unwrap().intersection.is_some(),"crossing must have a persistent relation")?;
        Some(crossing)
    };
    e.apply(GUIDE_CIRCLE,0,json!({"settings":{"circle_method":"radius","lock_snaps":true,"snap_property":"off"}}))?;
    // Two taps exercise persistence of capture state across gestures.
    if direct{
        e.apply_gesture(GUIDE_CIRCLE,0,&scenario_samples("mouse",&[p(180.,180.)]))?;
        require(e.document().objects().len()==2,"first tap must not allocate document points")?;
        let _=e.preview(GUIDE_CIRCLE,&scenario_samples("mouse",&[p(260.,230.)]))?;
        require(e.document().objects().len()==2,"preview must not allocate intersection point")?;
        e.apply_gesture(GUIDE_CIRCLE,0,&scenario_samples("mouse",&[p(260.,230.)]))?;
    }else{
        e.apply_gesture(GUIDE_CIRCLE,0,&scenario_samples("mouse",&[p(180.,180.),p(260.,230.)]))?;
    }
    let circle=e.document().objects().last().ok_or("missing circle")?.id;
    let crossing=e.document().object(circle).and_then(|o|o.geometry_bindings.get("radius")).ok_or("missing radius binding")?.object_id;
    require(previous.is_none_or(|id|id==crossing),"capture must reuse existing point identity")?;
    require(e.document().object(crossing).is_some_and(|o|o.intersection.is_some()),"capture must retain intersection relation")?;
    let check=|e:&Editor,expected:Point|->Result<()>{
        let object=e.document().object(circle).ok_or("lost circle")?;
        require(object.geometry_bindings.get("radius").is_some_and(|b|b.object_id==crossing),"circle must retain defining intersection identity")?;
        let anchor=GeometryAnchor{weak:false,object_id:circle,feature:FeatureCoordinate{feature:"radius".into(),coordinate:Value::Null}};
        let actual=e.read(GUIDE_CIRCLE).resolve_geometry_anchor(&anchor)?.ok_or("missing named radius feature")?;
        require(close(actual,expected),"defining point does not follow crossing")?;
        let center:Point=serde_json::from_value(object.payload["center"].clone())?;
        require((object.payload["radius"].as_f64().unwrap_or_default()-distance(object.transform.apply(center),expected)).abs()<1e-6,
            "circle supporting radius is inconsistent with defining point")
    };
    check(&e,p(260.,230.))?;
    // The full transaction is exercised via a normal construction edit.
    e.apply(NORMAL,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply(NORMAL,0,json!({"context":"clear"}))?;
    e.apply_gesture(NORMAL,0,&scenario_samples("mouse",&[p(260.,100.)]))?;
    e.apply_gesture(NORMAL,0,&scenario_samples("mouse",&[p(260.,100.),p(300.,100.)]))?;
    // Moving the upper endpoint of the vertical guide changes the
    // crossing. Read the actual resolved intersection rather than
    // assume a particular editing gesture's transform semantics.
    let moved=e.document().object(crossing).ok_or("lost intersection")?;
    let target=world_point(moved)?;
    require(!close(target,p(260.,230.)),"source edit did not move crossing")?;
    require(moved.intersection.as_ref().is_some_and(|r|r.curves.iter().any(|c|c.object_id==horizontal)&&r.curves.iter().any(|c|c.object_id==vertical)),"intersection changed parents")?;
    check(&e,target)?;
    require(e.undo(),"missing source edit undo")?;
    check(&e,p(260.,230.))?;
    require(e.redo(),"missing source edit redo")?;
    check(&e,target)
}

#[test]
fn point_link_overlay_distinguishes_real_dependencies_from_crossing_geometry()->Result<()>{
    use canvas_core::{Color,PathCommand,Primitive};
    let mut editor=Editor::new(canvas_core::Document::default(),canvas_standard::contributions()?)?;
    editor.set_screen_extent(720.,480.)?;
    editor.set_fallback_paper(Color(255,255,255));
    let mut steps=vec![];
    setup_lines(&mut steps,GUIDE_LINE);
    steps.push(action(POINT,json!({"settings":{"lock_snaps":false,"geometry_snap_distance":0.}})));
    let (free,single,both)=(p(530.,100.),p(200.,100.),p(360.,100.));
    steps.push(gesture("mouse",POINT,&[free]));
    steps.push(action(POINT,json!({"construction":{"kind":"cancel"}})));
    shape(&mut steps,"mouse",GUIDE_LINE,p(90.,100.),p(650.,100.));
    steps.push(action(POINT,json!({"settings":{"lock_snaps":true,"geometry_snap_distance":8.}})));
    steps.push(gesture("mouse",POINT,&[single]));
    steps.push(action(POINT,json!({"construction":{"kind":"cancel"}})));
    for x in [single.x,both.x,free.x]{
        shape(&mut steps,"mouse",GUIDE_LINE,p(x,33.),p(x,218.));
    }
    steps.push(gesture("mouse",POINT,&[both]));
    normal_construction(&mut steps);
    steps.push(expect_counts(15,Some(0)));
    let case=ToolScenario{method:"point-link-visibility".into(),device:"mouse".into(),steps};
    canvas_core::run_tool_scenario(&mut editor,POINT,&case)?;
    let link_axes=|paths:Vec<Primitive>|{
        let mut axes=paths.into_iter().filter_map(|path|{
            let Primitive::Path{commands,stroke:Some(stroke),..}=path else{return None;};
            if stroke.color!=Color(148,77,32){return None;}
            let (Some(PathCommand::Move(a)),Some(PathCommand::Line(b)))=(commands.first(),commands.last()) else{return None;};
            if a.y==b.y{Some('H')}else if a.x==b.x{Some('V')}else{Some('D')}
        }).collect::<Vec<_>>();
        axes.sort_unstable();axes
    };
    for (at,want) in [(free,vec![]),(single,vec!['H']),(both,vec!['H','V'])]{
        assert_eq!(link_axes(editor.hover_overlay(NORMAL,at)?),want,"hover at {at:?}");
        assert_eq!(link_axes(editor.preview(NORMAL,&scenario_samples("mouse",&[at]))?.paths),want,"tap preview at {at:?}");
        editor.apply_gesture(NORMAL,0,&scenario_samples("mouse",&[at]))?;
        assert_eq!(link_axes(editor.overlay(NORMAL)?),want,"selection at {at:?}");
        let other=if at==both{single}else{both};
        assert!(editor.hover_overlay(NORMAL,other)?.is_empty(),"hover must not mix two points' links");
        editor.apply(NORMAL,0,json!({"context":"clear"}))?;
    }
    assert!(editor.hover_overlay(NORMAL,p(600.,160.))?.is_empty());
    assert!(link_axes(editor.hover_overlay(POINT,both)?).contains(&'V'));
    editor.apply(NORMAL,0,json!({"settings":{"scope":"artwork"}}))?;
    assert!(editor.hover_overlay(NORMAL,both)?.is_empty());
    editor.apply(NORMAL,0,json!({"settings":{"scope":"construction"}}))?;

    // Add a third guide which takes the saved point as an endpoint,
    // after the hover cache has already been warmed. Undo/redo must
    // remove/restore that incoming edge without touching the old ones.
    editor.apply(GUIDE_LINE,0,json!({"construction":{"kind":"cancel"}}))?;
    editor.apply_gesture(GUIDE_LINE,0,&scenario_samples("mouse",&[single,p(275.,177.)]))?;
    assert_eq!(link_axes(editor.hover_overlay(NORMAL,single)?),vec!['D','H']);
    assert!(editor.undo());
    assert_eq!(link_axes(editor.hover_overlay(NORMAL,single)?),vec!['H']);
    assert!(editor.redo());
    assert_eq!(link_axes(editor.hover_overlay(NORMAL,single)?),vec!['D','H']);
    Ok(())
}
