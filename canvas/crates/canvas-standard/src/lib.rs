//! Default composition, not a privileged extension path.
use canvas_core::{Contributions, Result};
use phenix_plugin::{PluginCatalog, PluginSet};

pub fn plugins() -> Result<PluginSet> {
    let mut catalog = PluginCatalog::new();
    let ink = catalog.register("phenix.ink", |()| Ok(canvas_ink::InkPlugin))?;
    let geometry = catalog.register("phenix.geometry", |()| Ok(canvas_geometry::GeometryPlugin))?;
    let navigation = catalog.register("phenix.navigation", |()| Ok(canvas_navigation::NavigationPlugin))?;
    let selection = catalog.register("phenix.selection", |()| Ok(canvas_selection::SelectionPlugin))?;
    let paths = catalog.register("phenix.paths", |()| Ok(canvas_paths::PathsPlugin))?;
    let media = catalog.register("phenix.media", |()| Ok(canvas_media::MediaPlugin))?;
    let layers = catalog.register("phenix.layers", |()| Ok(canvas_layers::LayersPlugin))?;
    let table = catalog.register("phenix.table", |()| Ok(canvas_table::TablePlugin))?;
    let mut set = catalog.instance();
    set.load(&ink, ())?;
    set.load(&geometry, ())?;
    set.load(&navigation, ())?;
    set.load(&selection, ())?;
    set.load(&paths, ())?;
    set.load(&media, ())?;
    set.load(&layers, ())?;
    set.load(&table, ())?;
    Ok(set)
}

pub fn contributions() -> Result<Contributions> {
    Contributions::resolve(&plugins()?)
}

/// Initial workspace preference, ordinary configuration rather than special registration.
pub const DEFAULT_WORKSPACES: &[&str] = &[];
/// Preference migration data, not a platform-specific tool list.
pub const PREVIOUS_DEFAULT_WORKSPACES:&[&str]=&["phenix.ink.notes","phenix.navigation.workspace","phenix.selection.workspace","phenix.media.workspace","phenix.layers.workspace","phenix.table.workspace"];
/// Ordinary initial pin configuration. All other tools remain in the library.
pub const DEFAULT_SHORTCUTS:&[&str]=&[canvas_ink::TOOL,canvas_ink::ERASE,canvas_selection::SELECT,canvas_media::IMPORT,canvas_layers::TOOL];

/// Input profile values are ordinary configuration. The platform resolves
/// them against contributed tools using the same routing as user bindings.
pub const DEFAULT_INPUT_BINDINGS:&[(&str,&str,&str)]=&[
    ("stylus.primary","hold",canvas_ink::ERASE),
    ("stylus.inverted","hold",canvas_ink::ERASE),
];
