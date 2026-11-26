use canvas_core::{Color, Contributions, Document, Editor, ObjectType, PathCommand, Point, Primitive, Result, Tool};
use serde_json::{json, Value};
fn standard() -> Contributions {
    canvas_standard::contributions().unwrap()
}
fn circle() -> Value { json!({"center":{"x":30,"y":50},"radius":10}) }
#[test] fn core_has_no_tools_or_objects() {
    let core=Editor::new(Document::default(),Contributions::default()).unwrap();
    assert_eq!(core.contributions().tool_ids().count(),0);
    assert_eq!(core.contributions().object_ids().count(),0);
    assert!(core.render().unwrap().groups.is_empty());
}
#[test] fn unrelated_plugins_render_together() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    e.apply(canvas_ink::TOOL,0,json!({"width":2,"samples":[{"position":{"x":1,"y":2},"pressure":0.2},{"position":{"x":3,"y":5},"pressure":0.8}]})).unwrap();
    assert_eq!(e.render().unwrap().groups.len(),2);
}
#[test] fn failed_edit_is_atomic() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let old=e.document().clone();
    assert!(e.apply(canvas_geometry::TOOL,0,json!({"center":{"x":30,"y":50},"radius":-1})).is_err());
    assert_eq!(e.document(),&old); assert!(!e.undo());
}
#[test] fn undo_does_not_reuse_object_identity() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let id=e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    assert!(e.undo()); assert!(e.redo()); assert!(e.undo());
    assert_ne!(id,e.apply(canvas_geometry::TOOL,0,circle()).unwrap()); assert!(!e.redo());
}
#[test] fn missing_plugin_round_trips_through_sqlite() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    let path=std::env::temp_dir().join(format!("canvas-roundtrip-{}.canvas",std::process::id()));
    let _=std::fs::remove_file(&path);
    canvas_core::save(&path,e.document()).unwrap();
    let without=Editor::new(canvas_core::load(&path).unwrap(),Contributions::default()).unwrap();
    assert_eq!(without.render().unwrap().unavailable.len(),1);
    canvas_core::save(&path,without.document()).unwrap();
    let restored=Editor::new(canvas_core::load(&path).unwrap(),standard()).unwrap();
    assert_eq!(restored.document(),e.document()); assert_eq!(restored.render().unwrap().groups.len(),1);
    std::fs::remove_file(path).unwrap();
}
#[test] fn hidden_layer_not_rendered() {
    let mut doc=Document::default(); let layer=doc.add_layer("hidden").unwrap();
    doc.set_layer_visibility(layer,false).unwrap();
    let mut e=Editor::new(doc,standard()).unwrap(); e.apply(canvas_geometry::TOOL,layer,circle()).unwrap();
    assert!(e.render().unwrap().groups.is_empty()); assert_eq!(e.document().objects().len(),1);
}
struct Triangle;
impl ObjectType for Triangle {
    fn id(&self)-> &'static str { "external.test.triangle" }
    fn validate(&self,schema:u32,payload:&Value)->Result<()> { if schema==1 && payload.is_null() { Ok(()) } else { Err("bad triangle".into()) } }
    fn render(&self,schema:u32,payload:&Value,out:&mut Vec<Primitive>)->Result<()> {
        self.validate(schema,payload)?;
        out.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(0.,0.)),PathCommand::Line(Point::new(30.,0.)),PathCommand::Line(Point::new(15.,20.)),PathCommand::Close],fill:Some(Color(0,0,0)),stroke:None}); Ok(())
    }
}
struct TriangleTool;
impl Tool for TriangleTool {
    fn id(&self)-> &'static str { "external.test.stamp" }
    fn apply(&self,doc:&mut Document,layer:u64,input:Value)->Result<u64> { doc.insert(layer,Triangle.id(),1,input) }
}
struct External;
impl phenix_plugin::PluginInstance for External {
    fn contribute(&self, into: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
        into.add(canvas_core::ObjectContribution(Box::new(Triangle)))?;
        into.add(canvas_core::ToolContribution(Box::new(TriangleTool)))?;
        Ok(())
    }
}
#[test] fn external_type_uses_same_contract() {
    let mut catalog = phenix_plugin::PluginCatalog::new();
    let external = catalog.register("external.test", |()| Ok(External)).unwrap();
    let geometry = catalog.register("phenix.geometry", |()| Ok(canvas_geometry::GeometryPlugin)).unwrap();
    let mut set = catalog.instance();
    set.load(&external, ()).unwrap();
    set.load(&geometry, ()).unwrap();
    let mut e=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    e.apply("external.test.stamp",0,Value::Null).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap(); assert_eq!(e.render().unwrap().groups.len(),2);
    set.unload(&external).unwrap();
    // Old editor leases remain valid; new compositions no longer see the plugin.
    assert_eq!(e.render().unwrap().groups.len(), 2);
    let without = Editor::new(e.document().clone(), Contributions::resolve(&set).unwrap()).unwrap();
    assert_eq!(without.render().unwrap().unavailable.len(), 1);
}
#[test] fn duplicate_contributions_rejected() {
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let a=catalog.register("external.a", |()| Ok(External)).unwrap();
    let b=catalog.register("external.b", |()| Ok(External)).unwrap();
    let mut set=catalog.instance();
    set.load(&a,()).unwrap(); set.load(&b,()).unwrap();
    assert!(Contributions::resolve(&set).is_err());
}
