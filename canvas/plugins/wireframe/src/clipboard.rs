use super::{figma_import, model::Screen};
use canvas_core::Result;
use serde::Deserialize;

pub(crate) const HANDOFF_FORMAT: &str = "phenix.canvas.wireframe-handoff";
const MAX_SOURCE: usize = 256 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format { Canvas, Figma }

fn candidate(source: &str) -> Option<(Format, &str)> {
    if source.is_empty() || source.len() > MAX_SOURCE { return None; }
    let source = source.trim_start_matches('\u{feff}').trim_start();
    if !source.starts_with('{') { return None; }
    if source.contains(HANDOFF_FORMAT) { return Some((Format::Canvas, source)); }
    if source.contains("\"layoutMode\"") && source.contains("\"type\"") {
        return Some((Format::Figma, source));
    }
    None
}

#[derive(Deserialize)]
struct Handoff<'a> {
    format: &'a str,
    version: u32,
    screen: Screen,
}

fn decode(src: &str, format: Format) -> Result<Screen> {
    let screen = match format {
        Format::Canvas => {
            // Trust the editable source only, not the derived handoff preview.
            let spec: Handoff<'_> = serde_json::from_str(src)?;
            if spec.format != HANDOFF_FORMAT || spec.version != 1 {
                return Err("Unsupported wireframe design spec.".into());
            }
            spec.screen
        }
        Format::Figma => serde_json::from_value(figma_import::convert(src)?)?,
    };
    screen.validate()?;
    Ok(screen)
}

pub(crate) fn import(source: &str) -> Result<Screen> {
    let (format, source) = candidate(source).ok_or("Unsupported clipboard wireframe format.")?;
    decode(source, format)
}

/// Returns 1 for a native design spec, 2 for supported Figma Auto Layout, or 0.
///
/// # Safety
/// If non-null and supported in length, bytes must reference len readable bytes
/// for this synchronous call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn phenix_wireframe_clipboard_format(bytes: *const u8, len: usize) -> u8 {
    if bytes.is_null() || len == 0 || len > MAX_SOURCE { return 0; }
    // SAFETY: the frontend provides a live QByteArray for the duration of this call.
    let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
    let Ok(source) = std::str::from_utf8(bytes) else { return 0; };
    let Some((format, source)) = candidate(source) else { return 0; };
    if decode(source, format).is_err() { return 0; }
    match format { Format::Canvas => 1, Format::Figma => 2 }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use super::*;
    fn detect(source: &str) -> u8 {
        // SAFETY: The input slice supplies its own byte length and remains readable throughout
        // format detection.
        unsafe { phenix_wireframe_clipboard_format(source.as_ptr(), source.len()) }
    }

    #[test]
    fn native_design_spec_round_trips_authored_styles_and_ignores_geometry_cache() {
        let mut original = Screen::settings_preset();
        original.root.at_mut(&[1, 0]).unwrap().style.radius = 13.;
        original.root.at_mut(&[1, 0]).unwrap().style.fill = Some([5, 28, 91]);
        let raw = super::super::handoff(&original).unwrap();
        assert_eq!(detect(&raw), 1);
        let mut exported: serde_json::Value = serde_json::from_str(&raw).unwrap();
        exported["resolved_layout"] = json!({"elements": ["ignored"]});
        let restored = import(&exported.to_string()).unwrap();
        assert_eq!(serde_json::to_value(restored).unwrap(), serde_json::to_value(original).unwrap());
        exported["version"] = json!(2);
        assert_eq!(detect(&exported.to_string()), 0);
        exported["version"] = json!(1);
        exported["screen"]["root"]["children"][1]["gap"] = json!(-10.);
        assert_eq!(detect(&exported.to_string()), 0);
    }

    #[test]
    fn candidates_require_a_supported_schema_and_valid_model() {
        let figma = r#"{"type":"FRAME","name":"Settings","layoutMode":"VERTICAL","children":[{"type":"TEXT","characters":"Preferences"}]}"#;
        assert_eq!(detect(figma), 2);
        assert_eq!(import(figma).unwrap().root.children[0].label, "Preferences");
        for invalid in ["plain text", "flowchart LR\nA-->B", "[]", "{}", "{malformed",
            r#"{"format":"phenix.canvas.wireframe-handoff","version":1,"screen":{}}"#,
            r#"{"type":"DOCUMENT","child":{"type":"FRAME","layoutMode":"HORIZONTAL"}}"#,
            r#"{"type":"FRAME","layoutMode":"NONE"}"#,
            r#"{"type":"FRAME","layoutMode":"VERTICAL""#] {
            assert_eq!(detect(invalid), 0);
        }
        assert_eq!(detect(&" ".repeat(MAX_SOURCE + 1)), 0);
    }

    #[test]
    fn paste_undo_preserves_existing_object() {
        use canvas_core::*;
        use super::super::{handoff, WireframePlugin, TOOL};
        let mut catalog = phenix_plugin::PluginCatalog::new();
        let plugin = catalog.register("phenix.wireframe", |()| Ok(WireframePlugin)).unwrap();
        let mut set = catalog.instance();
        set.load(&plugin, ()).unwrap();
        let mut e = Editor::new(Document::default(), Contributions::resolve(&set).unwrap()).unwrap();
        e.apply(TOOL, 0, json!({"action":"blank"})).unwrap();
        let original = e.document().objects()[0].id;
        let spec = handoff(&Screen::settings_preset()).unwrap();
        let paste = |source:&str| json!({"action":"paste_wireframe","source":source,"screen":[240., 180.]});
        assert!(e.apply(TOOL, 0, paste("{}")).is_err());
        assert_eq!(e.document().objects().len(), 1);
        e.apply(TOOL, 0, paste(&spec)).unwrap();
        assert_eq!(e.document().objects().len(), 2);
        assert_eq!(e.document().objects()[1].transform, Transform::translation(Point::new(240.,180.)));
        assert!(e.undo());
        assert_eq!(e.document().objects().len(), 1);
        assert_eq!(e.document().objects()[0].id, original);
    }
}
