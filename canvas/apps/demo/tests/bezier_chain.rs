use canvas_core::{Document, Editor, Point, PointerSample, Result, Transform};
use serde_json::json;

#[test]
fn editor_converts_links_edits_and_undoes_bezier_chain() -> Result<()> {
    let fit = "phenix.geometry.fit-bezier";
    let select = "phenix.selection.select";
    let mut doc = Document::default();
    let ink = doc.insert(0, "phenix.ink.stroke", 1, json!({
        "width": 2.,
        "samples":[{"position":{"x":100.,"y":100.},"pressure":1.}, {"position":{"x":220.,"y":100.},"pressure":1.}]
    }))?;
    let placement = Transform::translation(Point::new(0., 20.));
    doc.set_transform(ink, placement)?;
    let mut editor = Editor::new(doc.clone(), canvas_standard::contributions()?)?;
    let location = Point::new(148., 118.);
    let samples = [PointerSample::new(location, 1.), PointerSample::new(location, 1.)];
    editor.apply_gesture(select, 0, &samples)?;
    assert!(editor.selection().contains(&ink));
    let menu = editor.touch_context_menu(select,location)?.1.ok_or("missing conversion menu")?
        .sections.into_iter().find(|s|s.tool==fit).ok_or("missing Bézier section")?.menu;
    let convert = menu.choices.iter().find(|c| c.input["spans"] == 2).ok_or("missing span option")?;
    assert!(editor.apply(fit, 0, convert.input.clone())?);
    let c = editor.document().object(ink).ok_or("lost original ID")?;
    assert_eq!(c.transform, placement);
    assert_eq!(c.type_id, "phenix.geometry.bezier-chain");
    let menu = editor.touch_context_menu(select,location)?.1.ok_or("missing Bézier context menu")?
        .sections.into_iter().find(|s|s.tool==fit).ok_or("missing Bézier section")?.menu;
    let add_point = menu.choices.iter().find(|c| c.label == "Add linked point").ok_or("missing point option")?;
    let insert = menu.choices.iter().find(|c| c.label == "Insert editable knot").ok_or("missing knot option")?;
    assert!(editor.apply(fit, 0, add_point.input.clone())?);
    let point = editor.document().objects().last().unwrap().id;
    let bound = editor.document().object(point).unwrap();
    let bound_pos:Point = serde_json::from_value(bound.payload.as_ref().clone())?;
    assert!((bound_pos-Point::new(148., 120.)).hypot() < 1e-4);
    assert_eq!(bound.geometry_bindings["point"].object_id, ink);
    assert!(editor.apply(fit, 0, insert.input.clone())?);
    let c = editor.document().object(ink).unwrap();
    assert_eq!(c.payload["spans"].as_array().unwrap().len(), 3);
    let after_insert:Point = serde_json::from_value(editor.document().object(point).unwrap().payload.as_ref().clone())?;
    assert!((after_insert-bound_pos).hypot() < 1e-8);
    let target = Point::new(148., 150.);
    assert!(editor.apply_gesture(select, 0, &[PointerSample::new(bound_pos, 1.), PointerSample::new(target, 1.)])?);
    let moved:Point = serde_json::from_value(editor.document().object(point).unwrap().payload.as_ref().clone())?;
    assert!((moved-target).hypot() < 1e-4, "{moved:?} != {target:?}");
    assert!(editor.undo()); // move
    assert!(editor.undo()); // split
    assert!(editor.undo()); // link
    assert!(editor.undo()); // conversion
    assert_eq!(editor.document().object(ink), doc.object(ink));
    Ok(())
}

#[test]
fn editor_span_count_changes_are_local_and_respect_linked_and_protected_knots() -> Result<()> {
    let fit = "phenix.geometry.fit-bezier";
    let select = "phenix.selection.select";
    let mut doc = Document::default();
    let ink = doc.insert(0, "phenix.ink.stroke", 1, json!({
        "width": 2.,
        "samples":[{"position":{"x":100.,"y":100.},"pressure":1.}, {"position":{"x":340.,"y":100.},"pressure":1.}]
    }))?;
    let mut e = Editor::new(doc, canvas_standard::contributions()?)?;
    let pick = Point::new(156., 100.);
    e.apply_gesture(select, 0, &[PointerSample::new(pick, 1.)])?;
    e.apply(fit, 0, json!({"object":ink,"spans":2}))?;
    assert!(e.apply_gesture(select, 0, &[PointerSample::new(Point::new(220.,100.),1.),
        PointerSample::new(Point::new(220.,128.),1.)])?);
    let spans = |e:&Editor| e.document().object(ink).unwrap().payload["spans"].clone();
    let edited = spans(&e);
    let menu = e.touch_context_menu(select,Point::new(145.,106.))?.1.ok_or("missing chain context")?
        .sections.into_iter().find(|s|s.tool==fit).ok_or("missing Bézier section")?.menu;
    let add = menu.choices.iter().find(|c|c.label=="Insert editable knot").ok_or("missing split action")?;
    let t = add.input["insert_at"].as_f64().unwrap();
    e.apply(fit, 0, add.input.clone())?;
    let split = spans(&e);
    assert_eq!(split.as_array().unwrap().len(), 3);
    assert_eq!(split[2], edited[1], "the unrelated edited span must not change");
    let remove = json!({"object":ink,"remove_at":t});
    let protect = |protect| json!({"object":ink,"knot_at":t,"protect":protect});
    e.apply(fit, 0, protect(true))?;
    assert!(e.apply(fit, 0, remove.clone()).is_err());
    e.apply(fit, 0, protect(false))?;
    e.apply(fit, 0, json!({"object":ink,"link_at":t}))?;
    let linked = e.document().objects().last().unwrap().id;
    let snapshot = e.document().clone();
    assert!(e.apply(fit, 0, remove.clone()).is_err());
    assert_eq!(e.document(), &snapshot);
    let original_point:Point = serde_json::from_value(e.document().object(linked).unwrap().payload.as_ref().clone())?;
    e.apply(select, 0, json!({"settings":{"scope":"construction"}}))?;
    e.apply_gesture(select, 0, &[PointerSample::new(original_point,1.)])?;
    assert!(e.selection().contains(&linked));
    let toward = Point::new(196., 112.);
    assert!(e.apply_gesture(select, 0, &[PointerSample::new(original_point,1.),PointerSample::new(toward,1.)])?);
    let slid = e.document().object(linked).unwrap();
    let binding = &slid.geometry_bindings["point"];
    assert_eq!(binding.object_id, ink);
    assert!(binding.feature.coordinate.as_f64().unwrap() > t);
    assert_eq!(spans(&e), split, "sliding a linked point cannot alter its curve");
    // Select the artwork again and remove the now-unprotected exact split.
    e.apply(select, 0, json!({"settings":{"scope":"artwork"}}))?;
    e.apply_gesture(select, 0, &[PointerSample::new(Point::new(100.,100.),1.)])?;
    assert!(e.selection().contains(&ink));
    e.apply(fit, 0, remove)?;
    let merged = spans(&e);
    assert_eq!(merged.as_array().unwrap().len(), 2);
    assert_eq!(merged[1], edited[1]);
    let slid_hidden = e.document().object(linked).unwrap();
    assert_eq!(slid_hidden.geometry_bindings["point"].object_id, ink);
    Ok(())
}

#[test]
fn editor_can_pull_an_arbitrary_curve_location_without_moving_knots() -> Result<()> {
    let fit = "phenix.geometry.fit-bezier";
    let select = "phenix.selection.select";
    let mut doc = Document::default();
    let ink = doc.insert(0, "phenix.ink.stroke", 1, json!({
        "width": 2.,
        "samples":[{"position":{"x":100.,"y":100.},"pressure":1.}, {"position":{"x":340.,"y":100.},"pressure":1.}]
    }))?;
    let mut e = Editor::new(doc, canvas_standard::contributions()?)?;
    let pick = Point::new(157., 100.);
    e.apply_gesture(select, 0, &[PointerSample::new(pick, 1.)])?;
    e.apply(fit, 0, json!({"object":ink,"spans":2}))?;
    let curve = |e:&Editor| e.document().object(ink).unwrap().payload.as_ref().clone();
    let before = curve(&e);
    let menu = e.touch_context_menu(select,pick)?.1.ok_or("missing chain context")?
        .sections.into_iter().find(|s|s.tool==fit).ok_or("missing Bézier section")?.menu;
    let pull = menu.choices.iter().find(|c|c.label=="Pull curve here").ok_or("missing pull action")?;
    assert!(!e.apply(fit, 0, pull.input.clone())?, "arming is not a document edit");
    assert_eq!(curve(&e), before);
    let target = Point::new(170., 125.);
    let drag = [PointerSample::new(pick,1.),PointerSample::new(target,1.)];
    let preview = e.preview(select, &drag)?;
    assert!(preview.hidden_objects.contains(&ink), "preview replaces the dragged curve");
    assert_eq!(curve(&e), before, "preview never writes geometry");
    assert!(e.apply_gesture(select, 0, &drag)?);
    let after = curve(&e);
    assert_eq!(before["start"], after["start"]);
    assert_eq!(before["spans"][0]["end"], after["spans"][0]["end"]);
    assert_eq!(before["spans"][1], after["spans"][1], "the other span stays unchanged");
    assert!(e.control_hit(select,target)?, "the pull handle follows the requested delta");
    assert!(e.undo());
    assert_eq!(curve(&e), before);
    assert!(!e.control_hit(select,pick)?, "undo removes transient controls");
    Ok(())
}
