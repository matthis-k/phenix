//! An ordinary tool plugin, in a host which loads no standard plugins.
#[path = "support/triangle_stamp.rs"]
mod stamp;

use canvas_core::{Contributions, Document, Editor, Point, PointerSample, Result};
use phenix_plugin::PluginCatalog;

fn main() -> Result<()> {
    let mut catalog = PluginCatalog::new();
    let plugin = catalog.register("external.test", |()| Ok(stamp::External))?;
    let mut plugins = catalog.instance();
    plugins.load(&plugin, ())?;
    let mut editor = Editor::new(Document::default(), Contributions::resolve(&plugins)?)?;

    // A real normalized pen/finger/mouse tap uses the same construction recipe.
    let point = PointerSample::new(Point::new(12., 12.), 1.);
    if !editor.apply_gesture(stamp::TOOL_ID, 0, &[point])? {
        return Err("Triangle tap did not commit".into());
    }
    let scene = editor.render()?;
    println!("{}", canvas_core::svg(&scene, 56, 44));
    Ok(())
}
