use canvas_core::{Contributions, Document, Editor, Result};
use serde_json::json;
fn main() -> Result<()> {
    let contributions = Contributions::new(vec![Box::new(canvas_ink::InkType),Box::new(canvas_geometry::CircleType)], vec![Box::new(canvas_ink::Pen),Box::new(canvas_geometry::CircleTool)])?;
    let mut doc = Document::default();
    let geometry = doc.add_layer("Geometry")?;
    let mut editor = Editor::new(doc, contributions)?;
    editor.apply(canvas_ink::TOOL, 0, json!({"width":6,"samples":[{"position":{"x":70,"y":150},"pressure":0.3},{"position":{"x":100,"y":110},"pressure":0.8},{"position":{"x":135,"y":160},"pressure":1.0},{"position":{"x":180,"y":125},"pressure":0.4}]}))?;
    editor.apply(canvas_geometry::TOOL, geometry, json!({"center":{"x":320,"y":155},"radius":65}))?;
    canvas_core::save("demo.canvas", editor.document())?;
    std::fs::write("demo.svg", canvas_core::svg(&editor.render()?, 520, 300))?;
    println!("Saved demo.canvas and demo.svg");
    Ok(())
}
