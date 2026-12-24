//! The plugin manifest format: an object keyed by plugin name. Each value names
//! a Rust function (`entry`) and the Cargo dependency that owns it (`package`).
//! The function returns a `Result<impl PluginInstance, _>`. With `options`, it
//! receives them as JSON text and checks them itself. `requires` names plugins
//! that must be listed too.
use serde::Deserialize;
use std::{collections::BTreeMap, fmt::Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plugin {
    package: String,
    entry: String,
    #[serde(default)]
    requires: Vec<String>,
    options: Option<serde_json::Value>,
}

/// Emit a slice expression of `(plugin name, constructor)` pairs.
pub fn generate(json: &str) -> Result<String, String> {
    let values: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(json).map_err(|error| error.to_string())?;
    let mut plugins = BTreeMap::new();
    for (name, value) in values {
        let plugin: Plugin =
            serde_json::from_value(value).map_err(|error| format!("plugin {name:?}: {error}"))?;
        plugins.insert(name, plugin);
    }
    for (name, plugin) in &plugins {
        for required in &plugin.requires {
            if !plugins.contains_key(required) {
                return Err(format!(
                    "plugin {name:?} requires {required:?}, which is not listed"
                ));
            }
        }
    }
    let mut code = String::from("&[\n");
    for (name, plugin) in plugins {
        let call = call(plugin).map_err(|error| format!("plugin {name:?}: {error}"))?;
        writeln!(code, "    ({name:?}, || Ok(Box::new({call}?))),").expect("write to string");
    }
    code.push_str("]\n");
    Ok(code)
}

fn call(plugin: Plugin) -> Result<String, String> {
    let Plugin {
        package,
        entry,
        options,
        ..
    } = plugin;
    if package.is_empty() || !is_path(&entry) {
        return Err(format!(
            "expected a package and a crate::function entry, got {package:?} and {entry:?}"
        ));
    }
    let options = options.map_or_else(String::new, |options| format!("{:?}", options.to_string()));
    Ok(format!("::{entry}({options})"))
}

fn is_path(entry: &str) -> bool {
    entry.contains("::")
        && entry.split("::").all(|segment| {
            !segment.starts_with(|c: char| c.is_ascii_digit())
                && !segment.is_empty()
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
}
