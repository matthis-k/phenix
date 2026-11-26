//! Default composition, not a privileged extension path.
use canvas_core::{Contributions, Result};
use phenix_plugin::{PluginCatalog, PluginSet};

pub fn plugins() -> Result<PluginSet> {
    let mut catalog = PluginCatalog::new();
    let ink = catalog.register("phenix.ink", |()| Ok(canvas_ink::InkPlugin))?;
    let geometry = catalog.register("phenix.geometry", |()| Ok(canvas_geometry::GeometryPlugin))?;
    let mut set = catalog.instance();
    set.load(&ink, ())?;
    set.load(&geometry, ())?;
    Ok(set)
}

pub fn contributions() -> Result<Contributions> {
    Contributions::resolve(&plugins()?)
}
