use canvas_core::{Document, Editor, Point, PointerSample, Primitive, Result};
use serde_json::{json, Value};

const SELECT: &str = canvas_selection::SELECT;
const RECT: &str = "phenix.geometry.rectangle-tool";
const GUIDE_RECT: &str = "phenix.geometry.guide.rectangle";
const FILL: &str = "phenix.geometry.fill";

fn sample(x: f64, y: f64) -> PointerSample {
    PointerSample::new(Point::new(x, y), 1.0)
}

fn select_action(e: &mut Editor, input: Value) -> Result<bool> {
    e.apply(SELECT, e.active_layer(), input)
}

fn draw_rectangle(e: &mut Editor) -> Result<(u64, u64)> {
    e.apply_gesture(RECT, e.active_layer(), &[sample(80., 160.), sample(240., 260.)])?;
    let art = e.document().objects().iter().find(|o| o.type_id == "phenix.geometry.rectangle")
        .ok_or("missing rectangle artwork")?;
    let guide = art.path_source.ok_or("missing paired construction guide")?;
    assert_eq!(e.document().object(guide).unwrap().type_id, GUIDE_RECT);
    Ok((art.id, guide))
}

fn fill_rectangle(e: &mut Editor) -> Result<u64> {
    e.apply_gesture(FILL, e.active_layer(), &[sample(150., 200.)])?;
    let fill = e.document().objects().iter().find(|o| o.type_id == FILL)
        .ok_or("missing linked fill")?;
    assert!(fill.region_source.is_some());
    Ok(fill.id)
}

#[test]
fn cut_removes_and_pastes_the_private_guide_with_quick_shape() -> Result<()> {
    let mut e = Editor::new(Document::default(), canvas_standard::contributions()?)?;
    let (art, guide) = draw_rectangle(&mut e)?;
    let original = e.document().clone();

    assert!(select_action(&mut e, json!({"context":"cut","ids":[art]}))?);
    assert!(e.document().objects().is_empty(), "cut left a fillable ghost guide");
    assert!(e.undo());
    assert_eq!(e.document(), &original);
    assert!(e.redo());
    assert!(e.document().objects().is_empty());

    assert!(select_action(&mut e, json!({"context":"paste","at":{"x":460.,"y":410.}}))?);
    assert_eq!(e.document().objects().len(), 2);
    assert_eq!(e.selection().len(), 1, "private guide should not become a second selection root");
    let pasted = e.document().object(*e.selection().first().unwrap()).unwrap();
    let pasted_guide = pasted.path_source.unwrap();
    assert_ne!(pasted.id, art);
    assert_ne!(pasted_guide, guide);
    assert_eq!(e.document().object(pasted_guide).unwrap().type_id, GUIDE_RECT);
    assert_eq!(e.document().object(pasted_guide).unwrap().transform, pasted.transform);
    Ok(())
}

#[test]
fn cut_keeps_guide_that_still_bounds_an_unselected_fill() -> Result<()> {
    let mut e = Editor::new(Document::default(), canvas_standard::contributions()?)?;
    let (art, guide) = draw_rectangle(&mut e)?;
    let fill = fill_rectangle(&mut e)?;
    let prior = e.document().object(fill).unwrap().clone();
    assert!(select_action(&mut e, json!({"context":"cut","ids":[art]}))?);
    assert!(e.document().object(art).is_none());
    assert!(e.document().object(guide).is_some());
    assert_eq!(e.document().object(fill), Some(&prior));
    assert!(select_action(&mut e, json!({"context":"paste","at":{"x":460.,"y":410.}}))?);
    let pasted = e.document().object(*e.selection().first().unwrap()).unwrap();
    assert_ne!(pasted.path_source, Some(guide));
    assert_eq!(e.document().object(fill), Some(&prior));
    Ok(())
}

#[test]
fn copy_remaps_locked_or_hidden_fill_sources_but_cut_remains_protected() -> Result<()> {
    for (op, value) in [("locked", true), ("visible", false)] {
        let mut e = Editor::new(Document::default(), canvas_standard::contributions()?)?;
        e.apply("phenix.geometry.construct.rectangle", 0,
            json!({"start":{"x":80.,"y":160.}, "end":{"x":240.,"y":260.}}))?;
        let source = e.document().objects()[0].id;
        e.apply(canvas_layers::TOOL, 0, json!({"op":"add","name":"Paint"}))?;
        let layer = e.active_layer();
        let fill = fill_rectangle(&mut e)?;
        e.apply(canvas_layers::TOOL, layer, json!({"op":op,"id":0,"value":value}))?;
        let before = e.document().clone();

        // Copy is non-mutating; explicit attempts to select protected
        // geometry and destructive Cut retain their original safeguards.
        assert!(!select_action(&mut e, json!({"context":"copy","ids":[fill]}))?);
        assert!(select_action(&mut e, json!({"context":"copy","ids":[source]})).is_err());
        assert!(select_action(&mut e, json!({"context":"cut","ids":[fill]})).is_err());
        assert_eq!(e.document(), &before);
        assert!(select_action(&mut e, json!({"context":"paste","at":{"x":460.,"y":410.}}))?);
        let pasted_id = *e.selection().first().unwrap();
        let pasted = e.document().object(pasted_id).unwrap();
        let relation = pasted.region_source.as_ref().unwrap();
        let new_source = relation.paths[0].spans[0].span.object_id;
        assert_ne!(new_source, source);
        assert_eq!(e.document().object(source), before.object(source));
        assert_eq!(e.document().object(new_source).unwrap().layer, layer);
        assert!(e.render()?.groups.iter().any(|(_, paths, id)| {
            *id == Some(pasted_id) && paths.iter().any(|p| matches!(p, Primitive::Path { fill: Some(_), .. }))
        }));
    }
    Ok(())
}
