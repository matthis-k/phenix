//! Declarative plugins for the frontend composition. Resolution uses the
//! regular plugin catalog; the frontend alone instantiates the component.
use canvas_core::Result;
use phenix_plugin::{Contribution, Failure, PluginCatalog, PluginInstance, Registrar};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const KIND: &str = "canvas.frontend.presenter";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Presenter {
    id: String,
    slot: String,
    capability: String,
    component: String,
}

impl Contribution for Presenter {
    const KIND: &'static str = KIND;
    fn id(&self) -> &str { &self.id }
}

struct DeclarativePresenter(Presenter);
impl PluginInstance for DeclarativePresenter {
    fn contribute(&self, into: &mut Registrar) -> std::result::Result<(), Failure> {
        into.add(self.0.clone())
    }
}

/// A complete, trusted frontend composition. Empty slots are intentional;
/// there is no automatic built-in fallback. Duplicate ownership is an error.
pub fn resolve(profile: &str) -> Result<Value> {
    let declarations: Vec<Presenter> = serde_json::from_str(profile)?;
    if declarations.len() > 16 { return Err("too many frontend presenters".into()); }
    let valid_name = |name: &str| !name.is_empty() && name.len() <= 96 &&
        name.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'));
    let mut catalog = PluginCatalog::new();
    let mut keys = Vec::new();
    for spec in declarations {
        if !valid_name(&spec.slot) || !valid_name(&spec.capability) ||
            !(spec.component.starts_with("qrc:/") || spec.component.starts_with("file:///")) ||
            !spec.component.ends_with(".qml") || spec.component.len() > 4096 ||
            spec.component.contains(['\n', '\r', '?', '#']) {
            return Err("invalid frontend presenter declaration".into());
        }
        let name = spec.id.clone();
        keys.push(catalog.register(&name, move |()| Ok(DeclarativePresenter(spec.clone())))?);
    }
    let mut set = catalog.instance();
    for key in &keys { set.load(key, ())?; }
    let mut slots = BTreeMap::new();
    for plugin in set.snapshots() {
        for (_, kind, id) in plugin.keys() {
            if kind != KIND { continue; }
            let p = plugin.get::<Presenter>(id).ok_or("invalid frontend presenter contribution")?;
            if slots.insert(p.slot.clone(),json!({
                "id":p.id,"capability":p.capability,"component":p.component
            })).is_some() {
                return Err(format!("multiple frontend presenters for slot {}", p.slot).into());
            }
        }
    }
    Ok(json!(slots))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presenter_profiles_resolve_by_slot_not_by_bundled_identity() -> Result<()> {
        assert_eq!(resolve("[]")?, json!({}));
        let popup = json!({"id":"example.alt","slot":"tool-popup","capability":"canvas.surface.wheel","component":"file:///tmp/Presenter.qml"});
        let chosen=resolve(&json!([popup.clone()]).to_string())?;
        assert_eq!(chosen["tool-popup"]["id"],"example.alt");
        let mut duplicate=popup.clone();
        duplicate["id"]=json!("example.other");
        assert!(resolve(&json!([popup.clone(),duplicate]).to_string()).is_err());
        let mut remote=popup;
        remote["component"]=json!("https://example.com/Presenter.qml");
        assert!(resolve(&json!([remote]).to_string()).is_err());
        Ok(())
    }
}
