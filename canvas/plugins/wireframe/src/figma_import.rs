//! Translate a bounded, local Figma node JSON export into a neutral screen.
//! No network, asset loading, styling or reverse sync.
use canvas_core::Result;
use serde_json::{json, Value};

const MAX_SOURCE: usize = 512 * 1024;
const MAX_DEPTH: usize = 12;
const MAX_NODES: usize = 160;

fn frame(node: &Value) -> bool {
    matches!(node["type"].as_str(), Some("FRAME" | "COMPONENT" | "INSTANCE" | "COMPONENT_SET"))
}

fn selected_node(doc: &Value) -> Result<&Value> {
    if frame(doc) { return Ok(doc); }
    if frame(&doc["document"]) { return Ok(&doc["document"]); }
    if let Some(nodes) = doc["nodes"].as_object() {
        let mut selected = nodes.values().map(|n| &n["document"]).filter(|n| frame(n));
        if let Some(one) = selected.next() {
            if selected.next().is_none() { return Ok(one); }
        }
        return Err("Export exactly one Figma frame or component.".into());
    }
    Err("Choose a Figma frame, not the entire Figma document.".into())
}

fn number(val: &Value, default: f64, min: f64, max: f64) -> f64 {
    val.as_f64().filter(|n| n.is_finite()).unwrap_or(default).clamp(min, max)
}

fn extent(node: &Value, axis: &str, fallback: f64) -> f64 {
    let v = node.get(axis).unwrap_or(&Value::Null);
    let bounds = &node["absoluteBoundingBox"][axis];
    number(v, number(bounds, fallback, 0., 4096.), 0., 4096.)
}

fn size(node: &Value, horizontal: bool, root: bool) -> Value {
    if root { return json!({"kind":"fill"}); }
    let sizing = if horizontal { "layoutSizingHorizontal" } else { "layoutSizingVertical" };
    match node[sizing].as_str() {
        Some("HUG") => json!({"kind":"hug"}),
        Some("FILL") => json!({"kind":"fill"}),
        Some("FIXED") => json!({"kind":"fixed","value":extent(node,if horizontal {"width"} else {"height"},32.).max(1.)}),
        _ => Value::Null,
    }
}

fn leaf_kind(node: &Value) -> Option<&'static str> {
    if node["type"] == "TEXT" { return Some("label"); }
    let name = node["name"].as_str().unwrap_or("").to_ascii_lowercase();
    let prefix = name.split(|c: char| !c.is_ascii_alphanumeric()).find(|s| !s.is_empty());
    match prefix {
        Some("button" | "btn") => Some("button"),
        Some("slider" | "range") => Some("slider"),
        Some("switch" | "toggle") => Some("toggle"),
        Some("input" | "field" | "textbox") => Some("field"),
        _ => None,
    }
}

fn label(node: &Value) -> String {
    node["characters"].as_str().or_else(|| {
        node["children"].as_array().and_then(|v| v.iter().find_map(|x| x["characters"].as_str()))
    }).or_else(|| node["name"].as_str()).unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).take(100).collect()
}

fn translate(node: &Value, root: bool, depth: usize, budget: &mut usize) -> Result<Value> {
    if depth > MAX_DEPTH || *budget == 0 { return Err("This Figma frame is too complex for one wireframe.".into()); }
    *budget -= 1;
    let mode = node["layoutMode"].as_str().unwrap_or("NONE");
    let leaf = (!root).then(|| leaf_kind(node)).flatten();
    let has_children = node["children"].as_array().is_some_and(|v| !v.is_empty());
    if root && !matches!(mode, "HORIZONTAL" | "VERTICAL") {
        return Err("The selected Figma frame needs horizontal or vertical Auto Layout.".into());
    }
    let kind = leaf.unwrap_or(match mode {
        "HORIZONTAL" => "row",
        "VERTICAL" => "column",
        _ => "box",
    });
    let container = leaf.is_none() && matches!(mode, "HORIZONTAL" | "VERTICAL");
    let mut result = json!({"kind":kind});
    for (name, horizontal) in [("width",true),("height",false)] {
        let v = size(node,horizontal,root);
        if !v.is_null() { result[name] = v; }
        else if !container && leaf.is_none() {
            result[name] = json!({"kind":"fixed","value":extent(node,name,80.).max(1.)});
        }
    }
    if !container {
        let text = if has_children && leaf.is_none() {
            format!("{} · placeholder", label(node)).chars().take(100).collect::<String>()
        } else { label(node) };
        if !text.is_empty() { result["label"] = json!(text); }
        return Ok(result);
    }
    let alignment = match node["counterAxisAlignItems"].as_str() {
        Some("CENTER") => "center",
        Some("MAX") => "end",
        _ => "start",
    };
    let justification = match node["primaryAxisAlignItems"].as_str() {
        Some("SPACE_BETWEEN") => "space_between",
        Some("CENTER") => "center",
        Some("MAX") => "end",
        _ => "start",
    };
    result["align"] = json!(alignment);
    result["justify"] = json!(justification);
    result["wrap"] = json!(node["layoutWrap"] == "WRAP");
    result["padding"] = json!(["paddingTop","paddingRight","paddingBottom","paddingLeft"]
        .map(|k| number(&node[k],0.,0.,512.)));
    result["gap"] = json!(number(&node["itemSpacing"],0.,0.,512.));
    let mut children = Vec::new();
    if let Some(items) = node["children"].as_array() {
        for child in items.iter().filter(|n| n["visible"] != false) {
            if child["layoutPositioning"] == "ABSOLUTE" {
                // Do not insert absolutely placed overlays into flex flow.
                continue;
            }
            children.push(translate(child,false,depth+1,budget)?);
        }
    }
    result["children"] = json!(children);
    Ok(result)
}

pub(crate) fn convert(source: &str) -> Result<Value> {
    if source.len() > MAX_SOURCE { return Err("Figma JSON exceeds 512 KiB. Export one frame.".into()); }
    let parsed: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))?;
    let node = selected_node(&parsed)?;
    let mut budget = MAX_NODES;
    Ok(json!({
        "title":node["name"].as_str().unwrap_or("Imported screen").chars().map(|c| if c.is_control() { ' ' } else { c }).take(80).collect::<String>(),
        "width":extent(node,"width",420.).clamp(120.,4096.),
        "height":extent(node,"height",740.).clamp(120.,4096.),
        "root":translate(node,true,0,&mut budget)?
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_one_selected_autolayout_frame_without_theme() {
        let imported = convert(r##"{"nodes":{"1:2":{"document":{"type":"FRAME","name":"Settings",
          "layoutMode":"VERTICAL","absoluteBoundingBox":{"width":380,"height":620},
          "paddingLeft":18,"itemSpacing":10,"counterAxisAlignItems":"CENTER",
          "children":[{"type":"TEXT","characters":"Preferences","layoutSizingHorizontal":"FILL","fills":["#885522"]},
          {"type":"INSTANCE","name":"Slider / Thickness","layoutSizingVertical":"FIXED","height":32},
          {"type":"FRAME","name":"Controls","layoutMode":"HORIZONTAL","layoutWrap":"WRAP","children":[{"type":"RECTANGLE","name":"Button / Apply"}]}]
        }}}}"##).unwrap();
        assert_eq!(imported["width"], 380.);
        let root=&imported["root"];
        assert_eq!(root["padding"][3],18.);
        assert_eq!(root["align"],"center");
        assert_eq!(root["children"][0]["width"]["kind"],"fill");
        assert!(root["children"][0].get("fills").is_none());
        assert_eq!(root["children"][1]["kind"],"slider");
        assert_eq!(root["children"][2]["wrap"],true);
        assert_eq!(root["children"][2]["children"][0]["kind"],"button");
    }

    #[test]
    fn refuses_unsupported_root_instead_of_claiming_fidelity() {
        assert!(convert(r#"{"type":"FRAME","layoutMode":"NONE"}"#).is_err());
        assert!(convert(r#"{"type":"DOCUMENT"}"#).is_err());
    }
}
