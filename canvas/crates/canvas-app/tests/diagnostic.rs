use canvas_core::{Document,Point,SemanticCommand,SemanticRecorder,SemanticRecording,Viewport,scenario_samples};

#[test]
fn semantic_diagnostic_roundtrip_preserves_pen_dynamics_and_history()->canvas_core::Result<()>{
    let initial=Document::default();
    let mut recorder=SemanticRecorder::new(initial.clone(),canvas_standard::contributions()?,"test-build".into())?;
    let samples=scenario_samples("pen",&[Point::new(10.123456789012345,20.),Point::new(110.,55.),Point::new(160.,31.)]);
    recorder.execute(SemanticCommand::Gesture{tool:canvas_ink::TOOL.into(),samples})?;
    assert_eq!(recorder.editor().document().objects().len(),1);
    recorder.execute(SemanticCommand::Undo)?;
    recorder.execute(SemanticCommand::Redo)?;
    recorder.execute(SemanticCommand::View{view:Viewport{offset:Point::new(20.,40.),scale:1.75,rotation:0.2}})?;
    let expected=recorder.editor().document().clone();
    let trace=recorder.finish();
    assert_eq!(trace.event_count(),4);
    let mut bytes=vec![];trace.write(&mut bytes)?;
    let imported=SemanticRecording::read(bytes.as_slice())?;
    assert!(imported.replay("different-build",canvas_standard::contributions()?).is_err());
    let replayed=imported.replay("test-build",canvas_standard::contributions()?)?;
    assert_eq!(replayed.document(),&expected);
    assert_eq!(initial,Document::default());
    let mut value:serde_json::Value=serde_json::from_slice(&bytes)?;
    value["events"][0]["revision"]=serde_json::json!(999);
    let bad=SemanticRecording::read(serde_json::to_vec(&value)?.as_slice())?;
    let err=bad.replay("test-build",canvas_standard::contributions()?).err().expect("expected divergence");
    assert!(err.to_string().contains("event 0"));
    value["events"][0]["sequence"]=serde_json::json!(1);
    assert!(SemanticRecording::read(serde_json::to_vec(&value)?.as_slice()).is_err());
    assert!(SemanticRecording::read(&bytes[..bytes.len()/2]).is_err());
    Ok(())
}

#[test]
fn diagnostic_bundle_import_and_exact_scenario_conversion()->canvas_core::Result<()>{
    use canvas_core::{DiagnosticBundle,Editor,run_tool_scenario};
    let mut recorder=SemanticRecorder::new(Document::default(),canvas_standard::contributions()?,"test-build".into())?;
    recorder.execute(SemanticCommand::Gesture{tool:canvas_ink::TOOL.into(),
        samples:scenario_samples("pen",&[Point::new(4.,5.),Point::new(44.,55.)])})?;
    let expected=recorder.editor().document().clone();
    let trace=recorder.finish();
    let bundle=serde_json::json!({"bundle_schema":1,"semantic":trace,"native":{"metadata":{},"truncated":false,
        "events":[{"kind":"tablet","sequence":0,"elapsed_us":12},{"kind":"commit","sequence":1,"elapsed_us":35}]}});
    let imported=DiagnosticBundle::read(serde_json::to_vec(&bundle)?.as_slice())?;
    let mut checkpoints=Vec::new();
    imported.semantic.replay_observed("test-build",canvas_standard::contributions()?,|i,_|{checkpoints.push(i);Ok(())})?;
    assert_eq!(checkpoints,vec![0,1]);
    let scenario=imported.semantic.to_tool_scenario("diagnostic/pen".into(),"pen".into())?;
    let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    run_tool_scenario(&mut editor,canvas_ink::TOOL,&scenario)?;
    assert_eq!(editor.document(),&expected);
    let mut bad=bundle;bad["native"]["events"][1]["sequence"]=serde_json::json!(4);
    assert!(DiagnosticBundle::read(serde_json::to_vec(&bad)?.as_slice()).is_err());
    Ok(())
}

#[test]
fn diagnostic_construction_action_authority_and_replay()->canvas_core::Result<()>{
    use canvas_core::Editor;
    let tool="phenix.geometry.rectangle-tool";
    let mut recorder=SemanticRecorder::new(Document::default(),canvas_standard::contributions()?,"test-build".into())?;
    recorder.execute(SemanticCommand::Gesture{tool:tool.into(),
        samples:scenario_samples("pen",&[Point::new(100.,100.),Point::new(220.,170.)])})?;
    recorder.execute(SemanticCommand::Action{tool:tool.into(),input:serde_json::json!({"construction":{"kind":"accept"}})})?;
    let trace=recorder.finish();
    assert!(!trace.truncated());
    let editor=trace.replay("test-build",canvas_standard::contributions()?)?;
    assert_eq!(editor.document().objects().len(),2);
    assert!(editor.selection().is_empty());
    let blank=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    assert!(!blank.diagnostic_action_allowed(canvas_ink::TOOL,&serde_json::json!({"file":"/tmp/forbidden"})));
    let mut value=serde_json::to_value(&trace)?;
    value["events"][1]["command"]["tool"]=serde_json::json!(canvas_ink::TOOL);
    let imported=SemanticRecording::read(serde_json::to_vec(&value)?.as_slice())?;
    assert!(imported.replay("test-build",canvas_standard::contributions()?).err().unwrap().to_string().contains("unauthorized diagnostic action at event 1"));
    Ok(())
}

#[test]
fn semantic_replay_remembers_authoring_context_for_auto_selection()->canvas_core::Result<()>{
    let normal="phenix.selection.select";
    let guide="phenix.geometry.construct.line";
    let mut doc=Document::default();
    let reference=doc.insert(0,"phenix.geometry.guide.line",1,
        serde_json::json!({"start":{"x":40.,"y":110.},"end":{"x":220.,"y":110.}}))?;
    let mut recorder=SemanticRecorder::new(doc.clone(),canvas_standard::contributions()?,"test-build".into())?;
    for tool in [guide,"phenix.navigation.pan",normal]{
        recorder.execute(SemanticCommand::ActivateTool{tool:tool.into()})?;
    }
    recorder.execute(SemanticCommand::Gesture{tool:normal.into(),
        samples:scenario_samples("pen",&[Point::new(120.,110.)])})?;
    assert_eq!(recorder.editor().selection(),&[reference].into());
    let mut bytes=vec![];
    recorder.finish().write(&mut bytes)?;
    let recording=SemanticRecording::read(bytes.as_slice())?;
    let replayed=recording.replay("test-build",canvas_standard::contributions()?)?;
    assert_eq!(replayed.selection(),&[reference].into());
    assert_eq!(replayed.document(),&doc);
    assert!(replayed.interaction_status(normal)?.unwrap().hint.starts_with("Construction"));
    Ok(())
}
