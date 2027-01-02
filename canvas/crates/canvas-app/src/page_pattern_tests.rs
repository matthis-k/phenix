use super::*;
use canvas_core::{notebook::PageSize, paper::PaperPattern};

const TWO_TONE: &str = "phenix.two-tone";

fn open(name: &str) -> Result<Session> {
    Session::open(std::env::temp_dir().join(format!("canvas-pattern-{name}-{}.canvas", std::process::id())))
}
fn ruled(s: &mut Session) -> Result<()> {
    set(s, "ruled", &json!({"spacing": 7.}))
}

#[test]
fn every_pattern_describes_itself_and_keeps_shared_settings() -> Result<()> {
    let mut s = open("carry")?;
    ruled(&mut s)?;
    let red = json!({"slot": null, "fallback": [200, 20, 20]});
    set(&mut s, "ruled", &json!({"rule": red}))?;
    set(&mut s, TWO_TONE, &json!({}))?;
    let (pattern, values) = current(&s);
    assert_eq!(pattern.id, TWO_TONE);
    assert!((values["spacing"].as_f64().unwrap() - 7.).abs() < 1e-9);
    assert_eq!((&values["rule"], &values["every"]), (&red, &json!(5.)));
    let layers = pattern.paint(&values, s.editor.document());
    assert_eq!(layers.len(), 2);
    assert!((layers[1].x - 5. * layers[0].x).abs() < 1e-9);
    assert_eq!((layers[0].rgb, layers[1].rgb), (Some([200, 20, 20]), None));
    // Back to a built-in pattern with the edited spacing and color.
    set(&mut s, TWO_TONE, &json!({"spacing": 10.}))?;
    set(&mut s, "dots", &json!({}))?;
    let (pattern, values) = current(&s);
    assert_eq!((pattern.id, &values["rule"]), ("dots", &red));
    assert!((values["spacing"].as_f64().unwrap() - 10.).abs() < 1e-9);
    Ok(())
}

#[test]
fn a_contributed_pattern_is_undoable_and_refuses_foreign_settings() -> Result<()> {
    let mut s = open("undo")?;
    ruled(&mut s)?;
    set(&mut s, TWO_TONE, &json!({"every": 4.}))?;
    for bad in [json!({"every": 2.5}), json!({"every": 99.}), json!({"glow": 1.}), json!({"rule": "red"}), json!([])] {
        assert!(set(&mut s, TWO_TONE, &bad).is_err(), "{bad}");
    }
    assert!(set(&mut s, "missing", &json!({})).is_err());
    assert_eq!(current(&s).1["every"], 4.);
    s.editor.undo();
    assert_eq!(current(&s).0.id, "ruled");
    s.editor.redo();
    assert_eq!(current(&s).0.id, TWO_TONE);
    Ok(())
}

#[test]
fn snapping_follows_the_finest_lines() -> Result<()> {
    let mut s = open("snap")?;
    ruled(&mut s)?;
    set(&mut s, TWO_TONE, &json!({"spacing": 10.}))?;
    let tool = "phenix.geometry.construct.line";
    let (kind, x, _) = s.editor.read(tool).paper_lattice().configuration();
    assert_eq!(kind, PaperPattern::Grid as u32);
    assert!((x - 10. * 96. / 25.4).abs() < 1e-9);
    Ok(())
}

#[test]
fn uneven_sides_survive_a_new_spacing_and_another_pattern() -> Result<()> {
    let mut s = open("uneven")?;
    set(&mut s, "grid", &json!({"width": 5., "height": 10.}))?;
    set(&mut s, "grid", &json!({"spacing": 10.}))?;
    set(&mut s, "dots", &json!({}))?;
    let values = current(&s).1;
    assert!((values["width"].as_f64().unwrap() - 10.).abs() < 1e-9);
    assert!((values["height"].as_f64().unwrap() - 20.).abs() < 1e-9);
    assert_eq!(s.page.layout.size, PageSize::Infinite);
    Ok(())
}

#[test]
fn a_missing_plugin_leaves_its_pattern_in_the_page() -> Result<()> {
    let mut s = open("missing")?;
    ruled(&mut s)?;
    let stored = StoredPattern { id: "someone.else".into(), values: json!({"wave": 3}) };
    let mut catalog = s.editor.document().paint_catalog().clone();
    catalog.page_pattern = Some(stored.clone());
    s.editor.set_paint_catalog(catalog)?;
    assert_eq!(current(&s).0.id, "ruled");
    set(&mut s, "ruled", &json!({"spacing": 10.}))?;
    s.dirty = true;
    s.save()?;
    let saved = s.notebook.as_ref().unwrap();
    assert_eq!(saved.active_page()?.document.paint_catalog().page_pattern, Some(stored));
    assert_eq!(saved.catalog()?.pages[0].pattern.as_deref(), Some("someone.else"));
    set(&mut s, "dots", &json!({}))?;
    assert!(s.editor.document().paint_catalog().page_pattern.is_none(), "choosing another pattern replaces it");
    Ok(())
}
