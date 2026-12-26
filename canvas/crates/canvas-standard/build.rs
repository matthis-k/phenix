//! Writes the plugin list as Rust, from `plugins/list.json` and each listed
//! plugin's `plugin.json`.
use serde_json::Value;
use std::{env, error::Error, fs, path::Path};

fn read(path: &Path) -> Result<Value, Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", path.display());
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("../../plugins");
    let list: Vec<String> = serde_json::from_value(read(&folder.join("list.json"))?)?;
    let mut ids = String::new();
    let mut register = String::new();
    for (index, id) in list.iter().enumerate() {
        if list[..index].contains(id) {
            return Err(format!("plugins/list.json names {id} twice").into());
        }
        let plugin = read(&folder.join(id).join("plugin.json"))?;
        for needed in plugin["requires"].as_array().into_iter().flatten() {
            if !list.iter().any(|other| Some(other.as_str()) == needed.as_str()) {
                return Err(format!("{id} requires {needed}, which plugins/list.json lacks").into());
            }
        }
        // A plugin may consist of Qt files only.
        let Some(entry) = plugin["rust"]["entry"].as_str() else { continue };
        ids += &format!("{id:?}, ");
        register += &format!("catalog.register({id:?}, |()| Ok({entry}))?, ");
    }
    let code = format!(
        "/// Plugins with a Rust part, in the list's order.\n\
         pub const PLUGINS: &[&str] = &[{ids}];\n\
         #[allow(unused_variables)]\n\
         pub fn register(catalog: &mut phenix_plugin::PluginCatalog)\n\
             -> Result<Vec<phenix_plugin::PluginKey<()>>, phenix_plugin::Failure> {{\n\
             Ok(vec![{register}])\n\
         }}\n"
    );
    fs::write(Path::new(&env::var("OUT_DIR")?).join("plugins.rs"), code)?;
    Ok(())
}
