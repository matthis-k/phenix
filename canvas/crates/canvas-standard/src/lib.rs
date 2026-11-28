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

/// Ordinary editable profile data. The router knows neither these tools nor
/// the application's command names. Platforms only normalize their events.
pub fn desktop_input_profile()->Vec<canvas_input::Binding> {
    use canvas_input::{Binding,Mode};
    let mut bindings=vec![
        Binding::new(&["stylus.inverted"],&["pen"],Mode::Hold,canvas_ink::ERASE,100),
        Binding::new(&["stylus.primary"],&["pen"],Mode::Hold,canvas_ink::ERASE,90),
        Binding::new(&["mouse.middle"],&["mouse"],Mode::Hold,canvas_navigation::PAN,80),
        Binding::new(&["key.space"],&["mouse","pen"],Mode::Hold,canvas_navigation::PAN,20),
        Binding::new(&["key.z"],&["mouse","pen"],Mode::Hold,canvas_navigation::ZOOM,20),
        Binding::new(&["key.p"],&[],Mode::Select,canvas_ink::TOOL,10),
        Binding::new(&["key.e"],&[],Mode::Select,canvas_ink::ERASE,10),
        Binding::new(&["key.v"],&[],Mode::Select,canvas_selection::SELECT,10),
        Binding::new(&["key.enter"],&[],Mode::Action,"app.confirm",30),
        Binding::new(&["key.escape"],&[],Mode::Action,"app.cancel",30),
    ];
    for b in &mut bindings {
        b.exact_modifiers=b.chord.iter().any(|s|s.starts_with("key."));
        b.allow_during_gesture=b.target=="app.cancel";
    }
    for modifier in ["mod.ctrl","mod.meta"] {
        for (keys,target) in [
            (vec![modifier,"key.z"],"app.undo"),
            (vec![modifier,"mod.shift","key.z"],"app.redo"),
            (vec![modifier,"key.y"],"app.redo"),
            (vec![modifier,"key.s"],"app.save"),
        ] {
            let mut b=Binding::new(&keys,&[],Mode::Action,target,40);
            b.exact_modifiers=true;
            bindings.push(b);
        }
    }
    bindings
}
