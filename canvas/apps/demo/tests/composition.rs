use canvas_core::notebook::{Notebook, PageId};
use canvas_core::{Color, Contributions, Document, Editor, ObjectType, PathCommand, Point, Primitive, Result, Tool};
use serde_json::{json, Value};
fn standard() -> Contributions {
    canvas_standard::development_contributions().unwrap()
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
#[test]
fn geometry_family_owns_bezier_and_round_shapes_without_a_paths_plugin() -> Result<()> {
    let mut catalog = phenix_plugin::PluginCatalog::new();
    let shapes = catalog.register("phenix.geometry", |()| Ok(canvas_geometry::GeometryPlugin))?;
    let mut set = catalog.instance();
    set.load(&shapes, ())?;
    let entry = set.snapshot(&shapes)?;
    for contribution in [
        "phenix.geometry.circle", "phenix.geometry.cubic", "phenix.geometry.guide.cubic",
        "phenix.geometry.cubic-tool", "phenix.geometry.construct.cubic",
        "phenix.math.bernstein-power", "phenix.math.cubic-conic",
    ] {
        assert!(entry.keys().any(|(owner, _, id)| owner == "phenix.geometry" && id == contribution),
            "missing geometry-family contribution: {contribution}");
    }

    let mut doc = Document::default();
    let circle_id = doc.insert(0, "phenix.geometry.circle", 1, circle())?;
    // This is the existing on-disk Bézier type ID, not a new alias.
    let curve_id = doc.insert(0, "phenix.geometry.cubic", 1, json!({"points":[
        {"x":0.,"y":56.}, {"x":20.,"y":56.}, {"x":40.,"y":56.}, {"x":60.,"y":56.}
    ]}))?;
    let editor = Editor::new(doc.clone(), Contributions::resolve(&set)?)?;
    assert_eq!(editor.render()?.groups.len(), 2);
    let at = Point::new(22., 56.);
    let snap = editor.read(canvas_geometry::BEZIER_TOOL).snap_match(at, 1.)?.unwrap();
    assert_eq!(snap.hit.kind, canvas_core::SnapKind::Intersection);
    assert!((snap.hit.point-at).hypot()<1e-4);
    assert_ne!(circle_id, curve_id);

    set.unload(&shapes)?;
    // Running editors retain their leased implementation; newly composed
    // editors preserve old payloads until the provider is available again.
    assert!(editor.render()?.unavailable.is_empty());
    let without = Editor::new(doc.clone(), Contributions::resolve(&set)?)?;
    assert_eq!(without.render()?.unavailable, vec![circle_id, curve_id]);
    assert_eq!(without.document(), &doc);
    set.load(&shapes, ())?;
    let reopened = Editor::new(without.document().clone(), Contributions::resolve(&set)?)?;
    assert!(reopened.render()?.unavailable.is_empty());
    Ok(())
}
#[test] fn failed_edit_is_atomic() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let old=e.document().clone();
    assert!(e.apply(canvas_geometry::TOOL,0,json!({"center":{"x":30,"y":50},"radius":-1})).is_err());
    assert_eq!(e.document(),&old); assert!(!e.undo());
}
#[test] fn undo_does_not_reuse_object_identity() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    let id=e.document().objects()[0].id;
    assert!(e.undo()); assert!(e.redo()); assert!(e.undo());
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap(); assert_ne!(id,e.document().objects()[0].id); assert!(!e.redo());
}
#[test] fn missing_plugin_round_trips_through_sqlite() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    let path=std::env::temp_dir().join(format!("canvas-roundtrip-{}.canvas",std::process::id()));
    let _=std::fs::remove_file(&path);
    Notebook::create_with_document(&path,Default::default(),e.document()).unwrap();
    let without=Editor::new(Notebook::open(&path).unwrap().active_page().unwrap().document,Contributions::default()).unwrap();
    assert_eq!(without.render().unwrap().unavailable.len(),1);
    Notebook::open(&path).unwrap().save_active(PageId::FIRST,without.document()).unwrap();
    let restored=Editor::new(Notebook::open(&path).unwrap().active_page().unwrap().document,standard()).unwrap();
    assert_eq!(restored.document(),e.document()); assert_eq!(restored.render().unwrap().groups.len(),1);
    std::fs::remove_file(path).unwrap();
}
#[test] fn hidden_layer_not_rendered() {
    let mut doc=Document::default(); let layer=doc.add_layer("hidden").unwrap();
    let mut e=Editor::new(doc,standard()).unwrap(); e.apply(canvas_geometry::TOOL,layer,circle()).unwrap();
    e.apply("phenix.layers.manage",layer,json!({"op":"visible","id":layer,"value":false})).unwrap();
    assert!(e.render().unwrap().groups.is_empty()); assert_eq!(e.document().objects().len(),1);
}
#[path = "../examples/triangle-stamp/src/lib.rs"]
mod triangle_stamp;
use triangle_stamp::{External, Triangle};

#[test] fn external_type_uses_same_contract() {
    let mut catalog = phenix_plugin::PluginCatalog::new();
    let external = catalog.register("external.test", |()| Ok(External)).unwrap();
    let geometry = catalog.register("phenix.geometry", |()| Ok(canvas_geometry::GeometryPlugin)).unwrap();
    let mut set = catalog.instance();
    set.load(&external, ()).unwrap();
    set.load(&geometry, ()).unwrap();
    let mut e=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    e.apply(triangle_stamp::TOOL_ID,0,Value::Null).unwrap();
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

fn gesture(a:(f64,f64),b:(f64,f64))->[canvas_core::PointerSample;2] {
    [canvas_core::PointerSample::new(Point::new(a.0,a.1),0.5),canvas_core::PointerSample::new(Point::new(b.0,b.1),0.5)]
}
#[test] fn viewport_tools_do_not_modify_document_or_history() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let before=e.document().clone();
    assert!(!e.apply_gesture("phenix.navigation.pan",0,&gesture((0.,0.),(40.,60.))).unwrap());
    assert_eq!(e.view().offset,Point::new(40.,60.));
    let anchor=Point::new(100.,120.); let world=e.view().to_document(anchor);
    let samples=gesture((100.,120.),(100.,30.));
    let preview=e.preview("phenix.navigation.zoom",&samples).unwrap();
    assert!(!e.apply_gesture("phenix.navigation.zoom",0,&samples).unwrap());
    assert_eq!(preview.view,e.view());
    let after=e.view().to_document(anchor);
    assert!((world.x-after.x).abs()<1e-10 && (world.y-after.y).abs()<1e-10);
    assert_eq!(&before,e.document()); assert!(!e.undo());
    e.apply_gesture(canvas_geometry::TOOL,0,&gesture((100.,120.),(120.,120.))).unwrap();
    let payload=&e.document().objects()[0].payload;
    assert!((payload["center"]["x"].as_f64().unwrap()-world.x).abs()<1e-10);
}
#[test] fn rotated_camera_preserves_cross_plugin_editing_and_history() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let empty=e.document().clone();
    let view=canvas_core::Viewport{offset:Point::new(300.,200.),scale:2.,rotation:std::f64::consts::FRAC_PI_2};
    e.set_view(view).unwrap();
    assert_eq!(e.document(),&empty);assert!(!e.undo());
    let screen=|p:Point|{let at=view.to_screen(p);(at.x,at.y)};
    let start=screen(Point::new(100.,100.));let end=screen(Point::new(150.,100.));
    assert!(e.apply_gesture(canvas_ink::TOOL,0,&gesture(start,end)).unwrap());
    let ink=e.document().objects()[0].id;
    let before=e.document().clone();
    let pick=screen(Point::new(125.,100.));
    assert!(!e.apply_gesture("phenix.selection.select",0,&gesture(pick,pick)).unwrap());
    assert!(e.selection().contains(&ink));
    let moved=screen(Point::new(145.,130.));
    assert!(e.apply_gesture("phenix.selection.select",0,&gesture(pick,moved)).unwrap());
    let t=e.document().object(ink).unwrap().transform.0;
    assert!((t[4]-20.).abs()<1e-8&&(t[5]-30.).abs()<1e-8);
    assert_eq!(e.view(),view);
    assert!(e.undo());assert_eq!(e.document(),&before);
    assert_eq!(e.view(),view);
}
#[test] fn selection_and_move_work_across_plugins() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    e.apply(canvas_ink::TOOL,0,json!({"width":2,"samples":[{"position":{"x":100,"y":100},"pressure":1.},{"position":{"x":150,"y":100},"pressure":1.}]})).unwrap();
    let circle_id=e.document().objects()[0].id;
    let ink_id=e.document().objects()[1].id;
    assert!(!e.apply_gesture("phenix.selection.select",0,&gesture((40.,50.),(40.,50.))).unwrap());
    assert!(e.selection().contains(&circle_id));
    assert!(!e.overlay("phenix.selection.select").unwrap().is_empty());
    assert!(e.apply_gesture("phenix.selection.select",0,&gesture((120.,100.),(140.,130.))).unwrap());
    assert!(e.selection().contains(&ink_id));
    assert_eq!(&e.document().objects()[1].transform.0[4..],&[20.,30.]);
    assert!(e.undo()); assert_eq!(&e.document().objects()[1].transform.0[4..],&[0.,0.]);
}

#[test] fn workspace_union_is_data_and_deduplicates() {
    let c=standard();
    let built_in=c.workspaces().find(|w|w.id=="phenix.ink.notes").unwrap();
    let custom=canvas_core::Workspace::new("custom","Research",&["phenix.ink.pen","phenix.geometry.circle-tool","absent.tool"]);
    assert_eq!(c.workspace_tools([built_in,&custom]),vec!["phenix.ink.pen","phenix.ink.fineline","phenix.ink.pencil","phenix.ink.highlighter","phenix.ink.eraser","phenix.geometry.circle-tool"]);
    // Workspace choice doesn't remove any registered tools.
    let registered:std::collections::BTreeSet<_>=c.tool_ids().collect();
    assert!(registered.contains("phenix.selection.select"));
    assert!(!registered.contains("phenix.selection.rotate"));
    for w in c.workspaces(){assert!(c.workspace_tools([w]).iter().all(|id|registered.contains(id)));}
}

#[test] fn technical_tools_snap_across_independent_plugins() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    assert!(!e.apply_gesture("phenix.geometry.cubic-tool",0,&gesture((43.,51.),(60.,60.))).unwrap());
    assert!(e.apply_gesture("phenix.geometry.cubic-tool",0,&gesture((100.,80.),(120.,80.))).unwrap());
    let path=&e.document().objects().last().unwrap().payload;
    assert_eq!(path["points"][0],json!({"x":40.,"y":50.}));
    // Trace a circle using the ink plugin without a dependency on geometry.
    let samples=gesture((30.,61.),(18.,50.));
    e.apply(canvas_ink::TOOL,0,json!({"settings":{"follow_guides":true}})).unwrap();
    e.apply_gesture(canvas_ink::TOOL,0,&samples).unwrap();
    let stroke=&e.document().objects().last().unwrap().payload;
    for sample in stroke["samples"].as_array().unwrap() {
        let p=&sample["position"];
        let r=(p["x"].as_f64().unwrap()-30.).hypot(p["y"].as_f64().unwrap()-50.);
        assert!((r-10.).abs()<1e-9);
    }
}
#[test] fn guide_pen_accepts_a_plugin_defined_bezier() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply("phenix.geometry.cubic-tool",0,json!({"points":[{"x":0.,"y":0.},{"x":33.333333333333,"y":0.},{"x":66.666666666667,"y":0.},{"x":100.,"y":0.}]})).unwrap();
    e.apply(canvas_ink::TOOL,0,json!({"settings":{"follow_guides":true}})).unwrap();
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((20.,5.),(80.,-4.))).unwrap();
    let stroke=&e.document().objects()[1].payload;
    assert!(stroke["samples"].as_array().unwrap().iter().all(|s|s["position"]["y"].as_f64().unwrap().abs()<1e-8));
}

#[test] fn partial_eraser_splits_sparse_stroke_in_place_and_undoes_atomically(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let pen=canvas_ink::TOOL;let erase=canvas_ink::ERASE;
    e.apply(pen,0,json!({"settings":{"smoothing":0.,"width":4.}})).unwrap();
    e.apply_gesture(pen,0,&gesture((20.,40.),(120.,40.))).unwrap();
    e.apply_gesture(pen,0,&gesture((20.,100.),(120.,100.))).unwrap();
    let before=e.document().clone();
    let original=before.objects()[0].id;let untouched=before.objects()[1].id;
    e.apply(erase,0,json!({"settings":{"mode":"partial","radius":10.}})).unwrap();
    let samples=gesture((70.,20.),(70.,60.));
    let preview=e.preview(erase,&samples).unwrap();
    assert_eq!(preview.hidden_objects,std::collections::BTreeSet::from([original]));
    assert_eq!(preview.groups.len(),1);
    assert!(e.apply_gesture(erase,0,&samples).unwrap());
    let objects=e.document().objects();
    assert_eq!(objects.len(),3);
    assert_eq!(objects[0].id,original);
    assert_eq!(objects[2].id,untouched);
    assert!(objects[0].payload["samples"].as_array().unwrap().last().unwrap()["position"]["x"].as_f64().unwrap()<60.);
    assert!(objects[1].payload["samples"].as_array().unwrap().first().unwrap()["position"]["x"].as_f64().unwrap()>80.);
    let after=e.document().clone();
    // Undo restores content and stable IDs but must not rewind the allocator.
    assert!(e.undo());assert_eq!(e.document().objects(),before.objects());
    assert_eq!(e.document().layers(),before.layers());
    assert!(e.redo());assert_eq!(*e.document(),after);
}
#[test] fn selected_only_eraser_does_not_erase_without_selection(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((20.,40.),(120.,40.))).unwrap();
    let before=e.document().clone();
    e.apply(canvas_ink::ERASE,0,json!({"settings":{"selection_only":true}})).unwrap();
    assert!(!e.apply_gesture(canvas_ink::ERASE,0,&gesture((70.,20.),(70.,60.))).unwrap());
    assert_eq!(*e.document(),before);
}
#[test] fn eraser_removes_overlapping_ink_and_shape_art_and_is_undoable() {
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    e.apply_gesture("phenix.ink.highlighter",0,&gesture((10.,50.),(50.,50.))).unwrap();
    assert_eq!(e.document().objects().len(),2);
    let samples=gesture((30.,40.),(30.,60.));
    let art:Vec<_>=e.document().objects().iter().map(|o|o.id).collect();
    let preview=e.preview("phenix.ink.eraser",&samples).unwrap();
    assert_eq!(preview.hidden_objects.into_iter().collect::<Vec<_>>(),art);
    assert_eq!(e.document().objects().len(),2);
    e.apply_gesture("phenix.ink.eraser",0,&samples).unwrap();
    assert!(e.document().objects().is_empty());assert!(e.undo());
    assert_eq!(e.document().objects().len(),2);
    e.apply_gesture("phenix.selection.select",0,&gesture((40.,50.),(40.,50.))).unwrap();
    e.apply("phenix.selection.delete",0,Value::Null).unwrap();
    assert_eq!(e.document().objects().len(),1);
}

#[test] fn media_assets_and_annotations_roundtrip_in_one_file(){
    let root=std::env::temp_dir().join(format!("canvas-media-{}",std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source=root.join("original.pdf");let preview=root.join("preview.png");let file=root.join("notebook.canvas");
    let _=std::fs::remove_file(&file);
    std::fs::write(&source,b"%PDF-test-original").unwrap();std::fs::write(&preview,b"test-raster-preview").unwrap();
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply("phenix.media.import-pdf",0,json!({"source":source,"mime":"application/pdf","origin":{"x":0.,"y":0.},"previews":[{"path":preview,"width":100.,"height":200.,"page":0}]})).unwrap();
    e.apply_gesture("phenix.ink.pen",0,&gesture((10.,10.),(40.,40.))).unwrap();
    let media=&e.document().objects()[0];
    let assets=media.resources.clone();
    assert_eq!(e.print_regions().unwrap(),vec![[0.,0.,100.,200.]]);
    assert_eq!(e.document().asset(assets[0]).unwrap().bytes.as_ref(),b"%PDF-test-original");
    assert!(matches!(&e.render().unwrap().groups[0].1[0],Primitive::Image{..}));
    Notebook::create_with_document(&file,Default::default(),e.document()).unwrap();
    let doc=Notebook::open(&file).unwrap().active_page().unwrap().document;
    assert_eq!(doc,e.document().clone());
    assert_eq!(doc.asset(assets[1]).unwrap().bytes.as_ref(),b"test-raster-preview");
    let unknown=Editor::new(doc,Contributions::default()).unwrap();
    assert_eq!(unknown.render().unwrap().unavailable.len(),2);
    std::fs::remove_dir_all(root).unwrap();
}

#[test] fn layer_plugin_controls_active_layer_and_undo(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply("phenix.layers.manage",0,json!({"op":"add","name":"Annotations"})).unwrap();
    let layer=e.active_layer();assert_ne!(layer,0);
    e.apply_gesture("phenix.ink.pen",layer,&gesture((10.,10.),(20.,20.))).unwrap();
    assert_eq!(e.document().objects()[0].layer,layer);
    e.apply("phenix.layers.manage",layer,json!({"op":"locked","id":layer,"value":true})).unwrap();
    assert_eq!(e.active_layer(),0);
    assert!(e.apply_gesture("phenix.ink.pen",layer,&gesture((0.,0.),(1.,1.))).is_err());
    assert!(e.undo());
    assert!(e.document().layers().iter().any(|l|l.id==layer&&!l.locked));
}

#[test] fn pen_settings_are_session_data_and_strokes_retain_their_style(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let pen="phenix.ink.pen";
    e.apply_gesture(pen,0,&gesture((0.,0.),(20.,20.))).unwrap();
    assert!(!e.apply(pen,0,json!({"settings":{"width":7.,"color":[185,45,45],"smoothing":0.}})).unwrap());
    e.apply_gesture(pen,0,&gesture((30.,30.),(40.,40.))).unwrap();
    assert_eq!(e.document().objects()[0].payload["width"],json!(4.));
    assert_eq!(e.document().objects()[1].payload["width"],json!(7.));
    assert_eq!(e.document().objects()[1].payload["color"],json!([185,45,45]));
    assert!(e.undo());assert_eq!(e.document().objects().len(),1);
}
#[test] fn straight_shapes_are_cross_plugin_guides(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply_gesture("phenix.geometry.line-tool",0,&gesture((0.,0.),(100.,0.))).unwrap();
    assert!(e.apply_gesture("phenix.geometry.rectangle-tool",0,&gesture((200.,200.),(300.,300.))).unwrap());
    e.apply(canvas_ink::TOOL,0,json!({"settings":{"follow_guides":true}})).unwrap();
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((20.,3.),(80.,-5.))).unwrap();
    assert!(e.document().objects().last().unwrap().payload["samples"].as_array().unwrap().iter().all(|s|s["position"]["y"].as_f64().unwrap().abs()<1e-8));
}

#[test] fn overwriting_container_replaces_asset_id_collisions(){
    let path=std::env::temp_dir().join(format!("canvas-overwrite-{}.canvas",std::process::id()));
    let _=std::fs::remove_file(&path);
    let mut a=Document::default();let id=a.add_asset("image/png",vec![1,2,3]).unwrap();
    let mut b=Document::default();assert_eq!(id,b.add_asset("image/png",vec![4,5,6]).unwrap());
    Notebook::create_with_document(&path,Default::default(),&a).unwrap();Notebook::open(&path).unwrap().save_active(PageId::FIRST,&b).unwrap();
    assert_eq!(Notebook::open(&path).unwrap().active_page().unwrap().document,b);std::fs::remove_file(path).unwrap();
}
#[test] fn hidden_layers_reject_new_ink(){
    let mut doc=Document::default();doc.set_layer_visibility(0,false).unwrap();
    let mut e=Editor::new(doc,standard()).unwrap();
    assert!(e.apply_gesture("phenix.ink.pen",0,&gesture((0.,0.),(20.,20.))).is_err());
    assert!(e.document().objects().is_empty());
}

#[test] fn history_is_bounded_without_reusing_ids(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    for _ in 0..70 {e.apply(canvas_geometry::TOOL,0,circle()).unwrap();}
    let last=e.document().objects().last().unwrap().id;
    let mut count=0;while e.undo(){count+=1;}
    assert_eq!(count,64);assert_eq!(e.document().objects().len(),6);
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    assert!(e.document().objects().last().unwrap().id>last);
}

#[test] fn bezier_handles_are_independent_of_event_density(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.geometry.cubic-tool";
    let start=gesture((0.,0.),(20.,0.));
    assert!(!e.apply_gesture(tool,0,&start).unwrap());
    assert!(e.document().objects().is_empty());
    let end=gesture((100.,50.),(100.,70.));
    let dense=[end[0],end[0],end[1],end[1],end[1]];
    let before=e.preview(tool,&end).unwrap();
    let after=e.preview(tool,&dense).unwrap();
    let curve=|p:&canvas_core::GesturePreview|match &p.groups[0].1[0]{
        Primitive::Path{commands,..}=>format!("{:?}",commands),_=>panic!("expected curve")
    };
    assert_eq!(curve(&before),curve(&after));
    assert!(e.apply_gesture(tool,0,&dense).unwrap());
    assert_eq!(e.document().objects().last().unwrap().payload["points"],json!([
        {"x":0.,"y":0.},{"x":20.,"y":0.},{"x":100.,"y":70.},{"x":100.,"y":50.}
    ]));
    assert!(e.undo());assert!(e.document().objects().is_empty());
    assert!(!e.undo());
}
#[test] fn smoothing_emits_cubic_segments_but_raw_is_linear(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.ink.pen";
    let mut samples=gesture((0.,0.),(30.,20.)).to_vec();
    samples.insert(1,canvas_core::PointerSample::new(Point::new(10.,20.),0.5));
    let smooth=e.preview(tool,&samples).unwrap();
    assert!(matches!(&smooth.paths[0],Primitive::Path{commands,..} if matches!(commands[1],PathCommand::Cubic(..))));
    e.apply(tool,0,json!({"settings":{"width":4.,"color":[0,0,0],"smoothing":0.}})).unwrap();
    let raw=e.preview(tool,&samples).unwrap();
    assert!(matches!(&raw.paths[0],Primitive::Path{commands,..} if matches!(commands[1],PathCommand::Line(..))));
}

#[test] fn circle_can_be_constructed_with_two_taps_and_previewed(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool=canvas_geometry::TOOL;
    assert!(!e.apply_gesture(tool,0,&gesture((100.,100.),(100.,100.))).unwrap());
    assert!(e.document().objects().is_empty());
    let end=gesture((130.,140.),(130.,140.));
    let preview=e.preview(tool,&end).unwrap();
    assert!(preview.groups.iter().any(|(_,paths)|!paths.is_empty()));
    assert!(e.apply_gesture(tool,0,&end).unwrap());
    assert_eq!(*e.document().objects()[0].payload,json!({"center":{"x":100.,"y":100.},"radius":50.,"definition":{"method":"radius","point":{"x":130.,"y":140.}}}));
    assert!(e.undo());assert!(!e.undo());
}
#[test] fn rotated_ellipse_and_stadium_are_guide_shapes(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let ellipse="phenix.geometry.ellipse-tool";
    e.apply(ellipse,0,json!({"settings":{"free_orientation":true}})).unwrap();
    assert!(!e.apply_gesture(ellipse,0,&gesture((100.,100.),(130.,140.))).unwrap());
    let end=gesture((84.,112.),(84.,112.));
    assert!(!e.preview(ellipse,&end).unwrap().paths.is_empty());
    assert!(e.apply_gesture(ellipse,0,&end).unwrap());
    let obj=e.document().objects().last().unwrap();
    assert!(obj.path_source.is_some());
    assert_eq!(obj.payload["axis"],json!({"x":50.,"y":0.}));
    assert_eq!(obj.transform.apply(Point::new(0.,0.)),Point::new(100.,100.));
    assert_eq!(obj.transform.apply(Point::new(50.,0.)),Point::new(130.,140.));
    assert!((obj.payload["minor"].as_f64().unwrap()-20.).abs()<1e-9);
    let oval="phenix.geometry.oval-tool";
    e.apply(oval,0,json!({"settings":{"free_orientation":true}})).unwrap();
    let drag=gesture((350.,320.),(400.,320.));
    assert!(!e.apply_gesture(oval,0,&drag).unwrap());
    let width=gesture((350.,300.),(350.,300.));
    assert!(!e.preview(oval,&width).unwrap().paths.is_empty());
    assert!(e.apply_gesture(oval,0,&width).unwrap());
    e.apply(canvas_ink::TOOL,0,json!({"settings":{"follow_guides":true}})).unwrap();
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((320.,301.),(380.,302.))).unwrap();
    let stroke=&e.document().objects().last().unwrap().payload;
    for sample in stroke["samples"].as_array().unwrap(){
        assert!((sample["position"]["y"].as_f64().unwrap()-300.).abs()<1e-6);
    }
}
#[test] fn movement_previews_the_actual_transform_without_mutating_document(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    // Give the body, center, radius and rotation handles distinct screen
    // regions; on the previous 10-unit radius the hit areas overlap.
    e.apply(canvas_geometry::TOOL,0,json!({"center":{"x":150.,"y":150.},"radius":60.})).unwrap();
    let id=e.document().objects()[0].id;
    let tool="phenix.selection.select";
    e.apply_gesture(tool,0,&gesture((210.,150.),(210.,150.))).unwrap();
    assert!(e.selection().contains(&id));
    let drag=gesture((90.,150.),(120.,190.));
    let before=e.document().clone();
    let p=e.preview(tool,&drag).unwrap();
    assert!(p.replace_overlay);
    assert_eq!(p.object_transforms[&id].0,[1.,0.,0.,1.,30.,40.]);
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(tool,0,&drag).unwrap());
    assert_eq!(e.document().objects()[0].transform,p.object_transforms[&id]);
    assert!(e.undo());assert_eq!(e.document(),&before);
}

#[test] fn rectangle_construction_and_selection_rotation_share_transforms(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let rect="phenix.geometry.rectangle-tool";
    assert!(e.apply_gesture(rect,0,&gesture((0.,0.),(100.,40.))).unwrap());
    let rotate=gesture((50.,-25.),(95.,20.));
    assert!(e.preview(rect,&rotate).unwrap().replace_overlay);
    assert!(e.apply_gesture(rect,0,&rotate).unwrap());
    let o=e.document().objects().last().unwrap();
    let source=o.path_source.unwrap();
    let id=o.id;
    let payload=o.payload.clone();
    let q=o.transform.apply(Point::new(100.,20.));
    assert!((q.x-50.).abs()<1e-9&&(q.y-70.).abs()<1e-9);
    let select="phenix.selection.select";
    e.apply_gesture(select,0,&gesture((70.,20.),(70.,20.))).unwrap();
    assert!(e.selection().contains(&id));
    let tool=select;
    let frame=canvas_core::group_frame(&e.read(tool)).unwrap().unwrap();
    let a=frame.rotation_handle(e.read(tool).view);
    let b=canvas_core::Transform::rotation_about(frame.pivot(),std::f64::consts::FRAC_PI_2).apply(a);
    let samples=gesture((a.x,a.y),(b.x,b.y));
    let before=e.document().clone();
    let p=e.preview(tool,&samples).unwrap();
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(tool,0,&samples).unwrap());
    // Linked edits replace the reconciled preview groups, rather than
    // publishing a transform-only override for the selected appearance.
    assert!(p.hidden_objects.contains(&id)&&p.hidden_objects.contains(&source));
    let scene=e.render().unwrap();
    let committed:Vec<_>=scene.groups.into_iter().filter(|(_,_,id)|id.is_some_and(|id|p.hidden_objects.contains(&id))).map(|(transform,paths,_)|(transform,paths)).collect();
    assert_eq!(p.groups,committed);
    assert_eq!(e.document().object(id).unwrap().transform,e.document().object(source).unwrap().transform);
    assert_eq!(e.document().object(id).unwrap().payload,payload);
    assert!(e.undo());assert_eq!(e.document(),&before);
}
#[test] fn oval_direction_is_in_object_transform(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.geometry.oval-tool";
    e.apply(tool,0,json!({"settings":{"free_orientation":true}})).unwrap();
    assert!(!e.apply_gesture(tool,0,&gesture((100.,100.),(130.,140.))).unwrap());
    assert!(e.apply_gesture(tool,0,&gesture((84.,112.),(84.,112.))).unwrap());
    let o=e.document().objects().last().unwrap();
    assert!(o.path_source.is_some());
    assert_eq!(o.transform.apply(Point::new(50.,0.)),Point::new(130.,140.));
    assert!((o.payload["start"]["x"].as_f64().unwrap()+50.).abs()<1e-9);
    assert!((o.payload["end"]["y"].as_f64().unwrap()-20.).abs()<1e-9);
}

#[test] fn construction_handle_edits_are_live_and_atomic(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let circle=canvas_geometry::TOOL;
    assert!(e.apply_gesture(circle,0,&gesture((100.,100.),(140.,100.))).unwrap());
    let id=e.document().objects().last().unwrap().id;
    let source=e.document().object(id).unwrap().path_source.unwrap();
    assert!(e.selection().contains(&id));
    let drag=gesture((140.,100.),(160.,100.));
    let before=e.document().clone();
    let preview=e.preview(circle,&drag).unwrap();
    assert!(preview.hidden_objects.contains(&id));assert!(!preview.groups.is_empty());
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(circle,0,&drag).unwrap());
    assert_eq!(e.document().objects().last().unwrap().id,id);
    assert_eq!(e.document().object(id).unwrap().payload["radius"],json!(60.));
    assert_eq!(e.document().object(source).unwrap().payload["radius"],json!(60.));
    assert!(e.undo());assert_eq!(e.document(),&before);
}
#[test] fn selection_can_edit_a_shape_from_an_independent_plugin(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let path="phenix.geometry.cubic-tool";
    assert!(!e.apply_gesture(path,0,&gesture((10.,10.),(30.,10.))).unwrap());
    assert!(e.apply_gesture(path,0,&gesture((100.,50.),(120.,50.))).unwrap());
    let id=e.document().objects().last().unwrap().id;
    let drag=gesture((30.,10.),(30.,35.));
    let p=e.preview("phenix.selection.select",&drag).unwrap();
    assert!(p.hidden_objects.contains(&id));
    assert!(e.apply_gesture("phenix.selection.select",0,&drag).unwrap());
    assert_eq!(e.document().object(id).unwrap().payload["points"][1],json!({"x":30.,"y":35.}));
}

#[test] fn external_plugin_can_construct_and_adjust_without_standard_plugins(){
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let external=catalog.register("external.test",|()|Ok(External)).unwrap();
    let mut set=catalog.instance();set.load(&external,()).unwrap();
    let mut e=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    let tool=triangle_stamp::TOOL_ID;
    let tap=gesture((100.,100.),(100.,100.));
    assert!(!e.preview(tool,&tap).unwrap().groups.is_empty());
    assert!(e.apply_gesture(tool,0,&tap).unwrap());
    let o=&e.document().objects()[0];let id=o.id;
    assert_eq!(o.transform.apply(Point::new(0.,0.)),Point::new(100.,100.));
    assert!(e.selection().contains(&id));
    let drag=gesture((115.,110.),(135.,140.));
    assert!(e.preview(tool,&drag).unwrap().object_transforms.contains_key(&id));
    assert!(e.apply_gesture(tool,0,&drag).unwrap());
    assert_eq!(e.document().objects()[0].transform.apply(Point::new(0.,0.)),Point::new(120.,130.));
    assert!(e.undo());
    assert_eq!(e.document().objects()[0].transform.apply(Point::new(0.,0.)),Point::new(100.,100.));
}

#[test] fn brushes_share_settings_but_have_distinct_pressure_behavior(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let mut samples=gesture((10.,10.),(50.,10.)).to_vec();
    samples[0].pressure=0.1;samples[1].pressure=0.9;
    samples.insert(1,canvas_core::PointerSample::new(Point::new(30.,10.),0.3));
    for tool in ["phenix.ink.fineline","phenix.ink.pen","phenix.ink.pencil"]{
        let mut settings=json!({"width":4.,"color":[10,20,30],"opacity":0.8});
        if tool=="phenix.ink.pencil"{settings["texture_strength"]=json!(1.);}
        e.apply(tool,0,json!({"settings":settings})).unwrap();
        e.apply_gesture(tool,0,&samples).unwrap();
    }
    let scene=e.render().unwrap();
    let style=|p:&Primitive|match p{Primitive::Path{stroke:Some(s),..}=>(s.width,s.opacity),_=>panic!("expected stroke")};
    let fine=&scene.groups[0].1;
    let pen=&scene.groups[1].1;
    let pencil=&scene.groups[2].1;
    assert_eq!(fine.len(),1);assert_eq!(style(&fine[0]),(4.,0.8));
    assert_eq!(pen.len(),1);
    let Primitive::Ribbon{sections,..}=&pen[0]else{panic!("expected connected pressure ribbon");};
    let width=|s:&canvas_core::RibbonSection|(s.left.x-s.right.x).hypot(s.left.y-s.right.y);
    assert!(sections.iter().map(width).fold(0.,f64::max)>3.);
    assert!(sections.iter().map(width).filter(|w|*w>0.001).fold(f64::INFINITY,f64::min)<1.);
    assert!(pencil.iter().all(|p|style(p).0<1.));
    assert!(pencil.iter().any(|p|style(p).1>0.));
    assert!(e.apply("phenix.ink.pen",0,json!({"settings":{"opacity":2.}})).is_err());
}
#[test] fn construction_style_persists_across_objects_and_preview(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool=canvas_geometry::TOOL;
    e.apply(tool,0,json!({"settings":{"color":[120,40,20],"width":4.,"opacity":0.5}})).unwrap();
    let samples=gesture((100.,100.),(140.,100.));
    let p=e.preview(tool,&samples).unwrap();
    assert!(e.apply_gesture(tool,0,&samples).unwrap());
    assert_eq!(p.groups[0].1,e.render().unwrap().groups.into_iter().find(|(_,paths,_)|!paths.is_empty()).unwrap().1);
    e.apply_gesture(tool,0,&gesture((300.,300.),(340.,300.))).unwrap();
    let shapes:Vec<_>=e.document().objects().iter().filter(|o|o.path_source.is_some()).collect();
    assert_eq!(shapes.len(),2);
    assert_eq!(shapes[0].outline,shapes[1].outline);
    let first=shapes[0].id;
    e.apply(tool,0,json!({"settings":{"color":[0,0,0]}})).unwrap();
    assert_eq!(e.document().object(first).unwrap().outline.as_ref().unwrap().color,[120,40,20]);
}

struct ExternalBrush;
impl canvas_core::Brush for ExternalBrush{
    fn tool_id(&self)->&'static str{"external.test.brush"}
    fn label(&self)->&'static str{"External brush"}
    fn object_type(&self)->&dyn ObjectType{&Triangle}
    fn parameters(&self)->Vec<canvas_core::Parameter>{
        vec![canvas_core::Parameter::number("custom","Custom amount",0.5,0.,1.,&[0.,0.5,1.])]
    }
    fn build(&self,samples:&[canvas_core::PointerSample],settings:&Value,_:&canvas_core::ToolRead<'_>)->Result<Value>{
        if samples.is_empty()||settings["custom"].as_f64()!=Some(0.8){return Err("custom brush did not receive parameters".into());}
        Ok(Value::Null)
    }
}
struct ExternalBrushPlugin;
impl phenix_plugin::PluginInstance for ExternalBrushPlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(canvas_core::ObjectContribution(Box::new(Triangle)))?;
        r.add(canvas_core::ToolContribution(Box::new(canvas_core::BrushTool(ExternalBrush))))
    }
}
#[test] fn independent_brush_can_define_its_own_parameters_and_renderer(){
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let plugin=catalog.register("external.brush",|()|Ok(ExternalBrushPlugin)).unwrap();
    let mut set=catalog.instance();set.load(&plugin,()).unwrap();
    let mut e=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    let tool="external.test.brush";
    let panel=e.parameter_panel(tool).unwrap().unwrap();
    assert_eq!(panel.values["custom"],json!(0.5));
    e.apply(tool,0,json!({"settings":{"custom":0.8}})).unwrap();
    let samples=gesture((10.,20.),(30.,40.));
    let preview=e.preview(tool,&samples).unwrap();
    e.apply_gesture(tool,0,&samples).unwrap();
    assert_eq!(preview.paths,e.render().unwrap().groups[0].1);
}

#[test] fn procedural_materials_are_deterministic_and_preserve_settings(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let mut samples=gesture((10.,20.),(130.,20.)).to_vec();
    samples[0].pressure=0.5;samples[1].pressure=1.;
    let tool="phenix.ink.pencil";
    for hardness in [0.15,0.5,0.85]{
        e.apply(tool,0,json!({"settings":{"hardness":hardness}})).unwrap();
        let first=e.preview(tool,&samples).unwrap();
        assert_eq!(first.paths,e.preview(tool,&samples).unwrap().paths);
        assert!(first.paths.len()>1);
        // Preview and committed rendering have identical material detail
        // regardless of zoom. A longer stroke only extends deposition.
        let zoom=canvas_core::Viewport{offset:Point::new(0.,0.),scale:4.,..Default::default()};
        e.set_view(zoom).unwrap();
        let magnified:Vec<_>=samples.iter().map(|s|canvas_core::PointerSample{position:Point::new(s.position.x*4.,s.position.y*4.),..*s}).collect();
        let full=e.preview(tool,&magnified).unwrap();
        e.set_view(canvas_core::Viewport::default()).unwrap();
        e.apply_gesture(tool,0,&samples).unwrap();
        let scene=e.render().unwrap();
        assert_eq!(full.paths,scene.groups.last().unwrap().1);
        assert_eq!(first.paths,full.paths);
    }
    let scene=e.render().unwrap();
    assert_ne!(scene.groups[0].1,scene.groups[1].1);
    assert_ne!(scene.groups[1].1,scene.groups[2].1);
    let doc=e.document().clone();
    let reopened=Editor::new(doc,standard()).unwrap();
    assert_eq!(scene.groups,reopened.render().unwrap().groups);
    assert!(e.apply("phenix.ink.pencil",0,json!({"settings":{"grain":0.}})).is_err());
}
#[test] fn procedural_grain_uses_distance_not_event_count(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.ink.pencil";
    e.apply(tool,0,json!({"settings":{"smoothing":0.,"pressure_opacity":0.,"base":0.,"texture_strength":1.}})).unwrap();
    let sample=|x|canvas_core::PointerSample::new(Point::new(x,20.),1.);
    let sparse=[sample(0.),sample(100.)];
    let dense=[sample(0.),sample(25.),sample(50.),sample(75.),sample(100.)];
    let a=e.preview(tool,&sparse).unwrap();
    let b=e.preview(tool,&dense).unwrap();
    // Floating-point interpolation may differ by a few ULPs at segment boundaries.
    assert_eq!(a.paths.len(),b.paths.len());
    for (a,b) in a.paths.iter().zip(&b.paths){
        if let (Primitive::Path{commands:a,..},Primitive::Path{commands:b,..})=(a,b){
            assert_eq!(a.len(),b.len());
            for (a,b) in a.iter().zip(b){
                match (a,b){
                    (PathCommand::Move(a),PathCommand::Move(b))|(PathCommand::Line(a),PathCommand::Line(b))=>assert!((a.x-b.x).hypot(a.y-b.y)<1e-9),
                    _=>panic!("expected grain dab")
                }
            }
        }else{panic!("expected grain path")}
    }
}

#[test] fn parameter_presentation_preserves_linear_opacity_and_logarithmic_width(){
    let e=Editor::new(Document::default(),standard()).unwrap();
    let p=e.parameter_panel("phenix.ink.pen").unwrap().unwrap();
    let width=p.parameters.iter().find(|p|p.key=="width").unwrap();
    let opacity=p.parameters.iter().find(|p|p.key=="opacity").unwrap();
    assert!(width.quick&&width.logarithmic&&!width.percentage);
    assert!(opacity.quick&&!opacity.logarithmic&&opacity.percentage);
}

#[test] fn pending_shape_is_reversible_and_navigation_does_not_consume_captures(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.geometry.ellipse-tool";
    e.apply(tool,0,json!({"settings":{"free_orientation":true}})).unwrap();
    assert!(!e.interaction_status(tool).unwrap().unwrap().pending);
    assert!(!e.apply_gesture(tool,0,&gesture((100.,100.),(150.,100.))).unwrap());
    let status=e.interaction_status(tool).unwrap().unwrap();
    assert!(status.pending&&status.hint.contains("perpendicular"));
    e.set_view(canvas_core::Viewport{offset:Point::new(20.,40.),scale:2.,..Default::default()}).unwrap();
    assert!(e.interaction_status(tool).unwrap().unwrap().pending);
    e.apply(tool,0,status.back.unwrap()).unwrap();
    assert!(!e.interaction_status(tool).unwrap().unwrap().pending);
    assert!(e.document().objects().is_empty());
    assert!(!e.undo());
}

#[test] fn table_attachment_resize_and_undo_use_generic_controls(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let table="phenix.table.create";let pen="phenix.ink.pen";
    assert!(e.apply_gesture(table,0,&gesture((100.,100.),(300.,300.))).unwrap());
    let table_id=e.document().objects()[0].id;
    assert!(e.apply_gesture(pen,0,&gesture((225.,125.),(250.,145.))).unwrap());
    let ink=e.document().objects()[1].clone();
    assert_eq!(ink.attachment.as_ref().unwrap().parent,table_id);
    // First column resize: second column's contents translate, not scale.
    let drag=gesture((200.,150.),(240.,150.));
    assert!(e.hover_overlay(table,Point::new(200.,150.)).unwrap().len()>0);
    assert!(e.hover_overlay(table,Point::new(160.,150.)).unwrap().is_empty());
    assert!(!e.control_hit(pen,Point::new(200.,150.)).unwrap());
    assert!(!e.preview(table,&drag).unwrap().groups.is_empty());
    assert!(e.apply_gesture(table,0,&drag).unwrap());
    let moved=&e.document().objects()[1];
    assert_eq!(moved.attachment,ink.attachment);
    assert!((moved.transform.0[4]-ink.transform.0[4]-40.).abs()<1e-8);
    assert_eq!(&moved.transform.0[..4],&ink.transform.0[..4]);
    assert_eq!(moved.payload,ink.payload);
    assert!(e.undo());assert_eq!(e.document().objects()[1],ink);
    assert!(e.redo());
}

#[test] fn table_alignment_stretch_is_reversible_and_track_ids_survive_insertion(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let table="phenix.table.create";let pen="phenix.ink.pen";
    e.apply_gesture(table,0,&gesture((100.,100.),(300.,300.))).unwrap();
    e.apply_gesture(pen,0,&gesture((225.,125.),(250.,145.))).unwrap();
    let original=e.document().objects()[1].clone();
    let intrinsic=original.layout_base.unwrap();
    e.apply_gesture(table,0,&gesture((225.,125.),(225.,125.))).unwrap();
    // Enter alignment mode below the grid. The visual joystick is centered
    // beside the focused cell, with independent stretch toggles above it.
    let tap=|e:&mut Editor,x:f64,y:f64|e.apply_gesture(table,0,&gesture((x,y),(x,y))).unwrap();
    assert!(!tap(&mut e,162.5,325.));
    assert!(!e.control_hit(table,Point::new(200.,150.)).unwrap());
    tap(&mut e,350.,150.);
    tap(&mut e,337.5,100.);
    tap(&mut e,362.5,100.);
    assert_ne!(e.document().objects()[1].transform.0[..4],original.transform.0[..4]);
    tap(&mut e,337.5,100.);
    tap(&mut e,362.5,100.);
    assert_eq!(e.document().objects()[1].transform.0[..4],original.transform.0[..4]);
    assert_eq!(e.document().objects()[1].layout_base,Some(intrinsic));
    // Column mode has insert buttons at boundaries and delete at centers.
    tap(&mut e,137.5,325.);
    assert!(e.hover_overlay(table,Point::new(200.,150.)).unwrap().is_empty());
    tap(&mut e,200.,75.);
    assert_eq!(e.document().objects()[1].attachment,original.attachment);
    assert_eq!(e.document().objects()[1].payload,original.payload);
    let before=e.document().objects().len();
    tap(&mut e,150.,75.);
    assert_eq!(e.document().objects().len(),before);
    assert!(e.undo());
}

#[test] fn table_position_selector_snaps_only_unstretched_axes(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let table="phenix.table.create";
    e.apply_gesture(table,0,&gesture((100.,100.),(300.,300.))).unwrap();
    let tap=|e:&mut Editor,x:f64,y:f64|e.apply_gesture(table,0,&gesture((x,y),(x,y))).unwrap();
    assert!(!tap(&mut e,162.5,325.));
    tap(&mut e,337.5,100.); // stretch x
    e.apply_gesture(table,0,&gesture((350.,150.),(372.,171.))).unwrap();
    let align=&e.document().objects()[0].payload["alignment"]["1:3"];
    assert_eq!(align["horizontal"],"stretch");
    assert_eq!(align["vertical"],"end");
    assert!(e.undo());
    assert_eq!(e.document().objects()[0].payload["alignment"]["1:3"]["horizontal"],"stretch");
}

#[test] fn document_snapshots_share_immutable_stroke_payloads(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let pen="phenix.ink.pen";
    e.apply_gesture(pen,0,&gesture((10.,10.),(40.,40.))).unwrap();
    let snapshot=e.document().clone();
    e.apply_gesture(pen,0,&gesture((50.,50.),(80.,80.))).unwrap();
    assert!(std::sync::Arc::ptr_eq(&snapshot.objects()[0].payload,&e.document().objects()[0].payload));
    assert!(e.undo());
    assert_eq!(snapshot.objects()[0],e.document().objects()[0]);
}

#[test] fn neutral_pen_tilt_survives_viewport_and_serialization(){
    let a=canvas_core::PointerSample{position:Point::new(20.,40.),pressure:0.4,time_ms:None,input_speed:None,tilt:Some(canvas_core::PenTilt{inclination:0.7,azimuth:Some(3.1)})};
    let b=canvas_core::PointerSample{position:Point::new(40.,40.),pressure:0.8,time_ms:None,input_speed:None,tilt:Some(canvas_core::PenTilt{inclination:0.9,azimuth:Some(-3.1)})};
    let mid=a.interpolate(b,0.5);
    assert!(mid.tilt.unwrap().azimuth.unwrap().abs()>3.);
    let decoded:canvas_core::PointerSample=serde_json::from_value(serde_json::to_value(a).unwrap()).unwrap();
    assert_eq!(a,decoded);
    let legacy:canvas_core::PointerSample=serde_json::from_value(json!({"position":{"x":10.,"y":20.},"pressure":0.5})).unwrap();
    assert!(legacy.tilt.is_none());
    let samples=canvas_core::document_samples(&[a,b],canvas_core::Viewport{offset:Point::new(0.,0.),scale:2.,..Default::default()}).unwrap();
    assert_eq!(samples[0].position,Point::new(10.,20.));
    assert_eq!(samples[0].tilt,a.tilt);
}
#[test] fn graphite_side_shading_and_stationary_deposition(){
    let e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.ink.pencil";
    let sample=|x,tilt|canvas_core::PointerSample{position:Point::new(x,30.),pressure:0.85,tilt,time_ms:None,input_speed:None};
    let upright=[sample(10.,None),sample(110.,None)];
    let flat=Some(canvas_core::PenTilt{inclination:1.3,azimuth:Some(0.)});
    let shaded=[sample(10.,flat),sample(110.,flat)];
    let a=e.preview(tool,&upright).unwrap();
    let b=e.preview(tool,&shaded).unwrap();
    let height=|paths:&[Primitive]|{
        let mut min=f64::INFINITY;let mut max=f64::NEG_INFINITY;
        for p in paths{if let Primitive::Path{commands,..}=p{for c in commands{if let PathCommand::Move(p)=c{min=min.min(p.y);max=max.max(p.y);}}}}
        max-min
    };
    assert!(height(&b.paths)>height(&a.paths)*1.5);
    let stationary=[upright[0],upright[0],upright[0],upright[1]];
    assert_eq!(e.preview(tool,&stationary).unwrap().paths,a.paths);
}

#[test] fn incremental_eraser_matches_full_sweep(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let pen="phenix.ink.pen";let eraser=canvas_ink::ERASE;
    for i in 0..20{let x=20.+i as f64*25.;e.apply_gesture(pen,0,&gesture((x,20.),(x,70.))).unwrap();}
    let samples:Vec<_>=(0..21).map(|i|canvas_core::PointerSample::new(Point::new(10.+i as f64*25.,45.),0.5)).collect();
    let first=e.preview(eraser,&samples[..10]).unwrap();
    let history=first.history(10);
    let incremental=e.preview_incremental(eraser,&samples,Some(&history)).unwrap();
    assert_eq!(incremental.hidden_objects,e.preview(eraser,&samples).unwrap().hidden_objects);
    let history=incremental.history(samples.len());
    e.apply_gesture_incremental(eraser,0,&samples,Some(&history)).unwrap();assert!(e.document().objects().is_empty());
    assert!(e.undo());assert_eq!(e.document().objects().len(),20);
}
#[test] fn layer_rows_expose_actions_and_reorder(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.layers.manage";
    e.apply(tool,0,json!({"op":"add","name":"Ink"})).unwrap();
    let layer=e.active_layer();
    let panel=e.row_panel(tool).unwrap().unwrap();
    assert_eq!(panel.rows.len(),2);assert!(panel.rows[0].selected);
    assert!(panel.reorder.is_some());let target=e.document().layers()[0].id;
    e.apply(tool,0,json!({"op":"reorder","id":layer,"target":target})).unwrap();
    assert_eq!(e.document().layers()[0].id,layer);
    e.apply(tool,0,json!({"op":"delete","id":layer})).unwrap();
    assert_eq!(e.document().layers().len(),1);assert!(e.undo());
}
#[test] fn imported_image_selects_and_exposes_resize(){
    let root=std::env::temp_dir().join(format!("canvas-image-select-{}",std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source=root.join("source");let preview=root.join("preview");
    std::fs::write(&source,b"original").unwrap();std::fs::write(&preview,b"preview").unwrap();
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply("phenix.media.import",0,json!({"source":source,"mime":"image/png","origin":{"x":0.,"y":0.},"previews":[{"path":preview,"width":100.,"height":200.,"page":null}]})).unwrap();
    let id=e.document().objects()[0].id;
    assert!(e.selection().contains(&id));assert_eq!(e.take_requested_tool().as_deref(),Some("phenix.selection.select"));
    e.apply_gesture("phenix.selection.select",0,&gesture((100.,200.),(150.,300.))).unwrap();
    let rect=&e.document().objects()[0].payload["rect"];
    assert_eq!(rect[2],json!(150.));assert_eq!(rect[3],json!(300.));
    std::fs::remove_dir_all(root).unwrap();
}

#[test] fn selection_context_copy_cut_paste_duplicate_is_atomic(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let select="phenix.selection.select";
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    let id=e.document().objects()[0].id;
    let menu=e.context_menu(select,Point::new(30.,40.)).unwrap().unwrap();
    let cut=menu.choices.iter().find(|c|c.label=="Cut").unwrap().input.clone();
    assert!(e.apply(select,0,cut).unwrap());
    assert!(e.document().objects().is_empty());assert!(e.clipboard().is_some());
    assert!(e.undo());assert_eq!(e.document().objects()[0].id,id);
    let menu=e.context_menu(select,Point::new(200.,200.)).unwrap().unwrap();
    let paste=menu.choices.iter().find(|c|c.label=="Paste here").unwrap().input.clone();
    assert!(e.apply(select,0,paste).unwrap());assert_eq!(e.document().objects().len(),2);
    let pasted=&e.document().objects()[1];assert_ne!(pasted.id,id);assert_eq!(pasted.payload,e.document().objects()[0].payload);
    let menu=e.context_menu(select,Point::new(210.,200.)).unwrap().unwrap();
    let copy=menu.choices.iter().find(|c|c.label=="Copy").unwrap().input.clone();
    assert!(!e.apply(select,0,copy).unwrap());
    assert!(e.undo());assert_eq!(e.document().objects().len(),1);
    assert!(e.clipboard().is_some());
}
#[test] fn clipboard_remaps_embedded_images_between_documents(){
    let root=std::env::temp_dir().join(format!("canvas-copy-image-{}",std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source=root.join("source");let preview=root.join("preview");
    std::fs::write(&source,b"original").unwrap();std::fs::write(&preview,b"preview").unwrap();
    let mut a=Editor::new(Document::default(),standard()).unwrap();
    a.apply("phenix.media.import",0,json!({"source":source,"mime":"image/png","origin":{"x":0.,"y":0.},"previews":[{"path":preview,"width":100.,"height":200.,"page":null}]})).unwrap();
    let id=a.document().objects()[0].id;
    a.apply("phenix.selection.select",0,json!({"context":"copy","ids":[id]})).unwrap();
    let mut doc=Document::default();doc.add_asset("image/png",vec![1]).unwrap();
    let mut b=Editor::new(doc,standard()).unwrap();b.set_clipboard(a.clipboard().cloned());
    b.apply("phenix.selection.select",0,json!({"context":"paste","at":{"x":50.,"y":50.}})).unwrap();
    let o=&b.document().objects()[0];let asset=o.payload["asset"].as_u64().unwrap();
    assert_eq!(b.document().asset(asset).unwrap().bytes.as_ref(),b"preview");
    assert!(b.selection().contains(&o.id));assert!(b.render().is_ok());
    std::fs::remove_dir_all(root).unwrap();
}

#[test] fn clipboard_copies_container_children_with_new_ownership(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply_gesture("phenix.table.create",0,&gesture((100.,100.),(300.,300.))).unwrap();
    e.apply_gesture("phenix.ink.pen",0,&gesture((125.,125.),(150.,145.))).unwrap();
    let table=e.document().objects()[0].id;
    let original=e.document().objects()[1].clone();
    assert_eq!(original.attachment.as_ref().unwrap().parent,table);
    e.apply("phenix.selection.select",0,json!({"context":"duplicate","ids":[table]})).unwrap();
    assert_eq!(e.document().objects().len(),4);
    let parent=&e.document().objects()[2];let child=&e.document().objects()[3];
    assert_eq!(child.attachment.as_ref().unwrap().parent,parent.id);
    assert_eq!(child.attachment.as_ref().unwrap().slot,original.attachment.as_ref().unwrap().slot);
    assert_eq!(child.layout_base,original.layout_base);
    assert_eq!(child.payload,original.payload);
    assert!(e.undo());assert_eq!(e.document().objects().len(),2);
}

#[test] fn table_range_row_column_and_mass_alignment(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let table="phenix.table.create";
    e.apply(table,0,json!({"settings":{"rows":3.,"columns":3.}})).unwrap();
    e.apply_gesture(table,0,&gesture((100.,100.),(400.,400.))).unwrap();
    let tap=|e:&mut Editor,x:f64,y:f64|e.apply_gesture(table,0,&gesture((x,y),(x,y))).unwrap();
    assert!(!tap(&mut e,162.5,425.));
    let before=e.document().clone();
    assert!(e.touch_target(table,Point::new(150.,150.)).unwrap());
    assert!(!e.control_hit(table,Point::new(150.,150.)).unwrap());
    let range=gesture((150.,150.),(250.,250.));
    let preview=e.preview(table,&range).unwrap();
    assert!(preview.replace_overlay&&!preview.paths.is_empty()&&preview.object_transforms.is_empty());
    assert!(!e.apply_gesture(table,0,&range).unwrap());
    assert_eq!(*e.document(),before);
    // Range midpoint is y=200; joystick center x=450.
    assert!(tap(&mut e,470.,220.));
    let a=&e.document().objects()[0].payload["alignment"];
    for k in ["1:4","1:5","2:4","2:5"]{assert_eq!(a[k]["horizontal"],"end");assert_eq!(a[k]["vertical"],"end");}
    assert!(a["3:6"].is_null());
    // Row header selects every column of row 3.
    assert!(!tap(&mut e,75.,350.));
    assert!(tap(&mut e,437.5,300.));
    let a=&e.document().objects()[0].payload["alignment"];
    for k in ["3:4","3:5","3:6"]{assert_eq!(a[k]["horizontal"],"stretch");}
    // Column header selects every row of column 2, including mixed alignment.
    assert!(!tap(&mut e,250.,75.));
    assert!(tap(&mut e,430.,230.));
    let a=&e.document().objects()[0].payload["alignment"];
    for k in ["1:5","2:5","3:5"]{assert_eq!(a[k]["horizontal"],"start");assert_eq!(a[k]["vertical"],"start");}
    // Top-left header selects all. One undo restores all nine cells at once.
    assert!(!tap(&mut e,75.,75.));
    let previous=e.document().clone();
    assert!(tap(&mut e,462.5,200.));
    let a=&e.document().objects()[0].payload["alignment"];
    assert_eq!(a.as_object().unwrap().len(),9);
    assert!(a.as_object().unwrap().values().all(|v|v["vertical"]=="stretch"));
    assert!(e.undo());assert_eq!(*e.document(),previous);
}

#[test] fn selection_offers_its_two_tools_and_tables_stay_deferred(){
    let c=canvas_standard::contributions().unwrap();
    assert_eq!(c.tool_ids().filter(|id|id.starts_with("phenix.selection.")).collect::<std::collections::BTreeSet<_>>(),
        ["phenix.selection.select","phenix.selection.delete"].into_iter().collect());
    assert!(!c.tool_ids().any(|id|id=="phenix.table.create"));
}
#[test] fn context_routing_is_independent_of_active_brush(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    let pen=canvas_ink::TOOL;let at=Point::new(40.,50.);
    assert!(e.routed_context_menu(pen,at,false).unwrap().is_none());
    let routed=e.routed_context_menu(pen,at,true).unwrap().unwrap();
    assert_eq!(routed.sections.len(),1);
    let section=&routed.sections[0];assert_eq!(section.tool,"phenix.selection.select");
    let copy=section.menu.choices.iter().find(|c|c.label=="Copy").unwrap().input.clone();
    assert!(!e.apply(&section.tool,0,copy).unwrap());
    assert!(e.clipboard().is_some());
}
#[test] fn rectangular_and_lasso_selection_move_multiple_objects(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply(canvas_geometry::TOOL,0,circle()).unwrap();
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((70.,80.),(90.,80.))).unwrap();
    let before=e.document().clone();
    let select="phenix.selection.select";
    assert!(e.touch_target(select,Point::new(0.,0.)).unwrap());
    assert!(!e.apply_gesture(select,0,&gesture((0.,0.),(100.,100.))).unwrap());
    assert_eq!(e.selection().len(),2);assert_eq!(*e.document(),before);
    assert!(e.apply_gesture(select,0,&gesture((50.,60.),(70.,80.))).unwrap());
    assert!(e.document().objects().iter().all(|o|o.transform.0[4..]==[20.,20.]));
    assert_eq!(e.selection().len(),2);assert!(e.undo());assert_eq!(*e.document(),before);
    e.apply_gesture(select,0,&gesture((0.,0.),(0.,0.))).unwrap();
    let points=[(10.,30.),(50.,30.),(50.,70.),(10.,70.),(10.,30.)].map(|(x,y)|canvas_core::PointerSample::new(Point::new(x,y),1.));
    e.apply(select,0,json!({"settings":{"strategy":"lasso"}})).unwrap();
    assert!(!e.apply_gesture(select,0,&points).unwrap());
    assert_eq!(e.selection().len(),1);assert!(e.selection().contains(&e.document().objects()[0].id));
}

struct ContextContributor(&'static str);
impl Tool for ContextContributor{
    fn id(&self)->&'static str{self.0}
    fn label(&self)->&'static str{"External action"}
    fn global_context_menu(&self)->bool{true}
    fn context_menu(&self,_:&canvas_core::ToolRead<'_>,at:Point)->Result<Option<canvas_core::ToolMenu>>{
        Ok(Some(canvas_core::ToolMenu{title:self.0.into(),choices:vec![canvas_core::MenuChoice{label:"Inspect".into(),input:json!({"at":at})}]}))
    }
    fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:Value)->Result<()>{*ctx.settings=input;Ok(())}
}
struct ContextPlugin;
impl phenix_plugin::PluginInstance for ContextPlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(canvas_core::ToolContribution(Box::new(ContextContributor("external.context.a"))))?;
        r.add(canvas_core::ToolContribution(Box::new(ContextContributor("external.context.b"))))
    }
}
#[test] fn independent_context_providers_compose_without_host_special_cases(){
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let p=catalog.register("external.context",|()|Ok(ContextPlugin)).unwrap();
    let mut set=catalog.instance();set.load(&p,()).unwrap();
    let mut e=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    let at=Point::new(10.,20.);
    assert!(e.routed_context_menu("unregistered.active",at,false).unwrap().is_none());
    let menu=e.routed_context_menu("unregistered.active",at,true).unwrap().unwrap();
    assert_eq!(menu.sections.len(),2);
    for section in menu.sections{
        assert!(!e.apply(&section.tool,0,section.menu.choices[0].input.clone()).unwrap());
    }
    // An active tool's explicit menu wins over global fallback.
    let menu=e.routed_context_menu("external.context.a",at,true).unwrap().unwrap();
    assert_eq!(menu.sections.len(),1);assert_eq!(menu.sections[0].tool,"external.context.a");
}

static CACHE_RENDER_COUNT:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
struct CachedTestObject;
impl ObjectType for CachedTestObject{
    fn id(&self)->&'static str{"external.cache.object"}
    fn validate(&self,_:u32,_:&Value)->Result<()>{Ok(())}
    fn render(&self,_:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        CACHE_RENDER_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
        let x=p.as_f64().unwrap_or(20.);
        out.push(Primitive::Path{commands:vec![PathCommand::Move(Point::new(x,0.)),PathCommand::Line(Point::new(x,100.))],fill:None,stroke:Some(canvas_core::Stroke{color:Color(0,0,0),width:2.,opacity:1.})});Ok(())
    }
}
struct CachedTestTool;
impl Tool for CachedTestTool{
    fn id(&self)->&'static str{"external.cache.tool"}
    fn label(&self)->&'static str{"Cache test"}
    fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:Value)->Result<()>{
        if let Some(id)=input["id"].as_u64(){
            if let Some(x)=input["x"].as_f64(){ctx.document.set_payload(id,json!(x))?;}
            else{ctx.document.translate(id,Point::new(10.,0.))?;}
        }else{ctx.document.insert(ctx.layer,"external.cache.object",1,json!(20.))?;}
        Ok(())
    }
}
struct CachedTestPlugin;
impl phenix_plugin::PluginInstance for CachedTestPlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(canvas_core::ObjectContribution(Box::new(CachedTestObject)))?;
        r.add(canvas_core::ToolContribution(Box::new(CachedTestTool)))
    }
}
#[test] fn geometry_is_reused_and_invalidates_on_payload_change(){
    use std::sync::atomic::Ordering::Relaxed;
    CACHE_RENDER_COUNT.store(0,Relaxed);
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let plugin=catalog.register("external.cache",|()|Ok(CachedTestPlugin)).unwrap();
    let mut set=catalog.instance();set.load(&plugin,()).unwrap();
    let mut e=Editor::new(Document::default(),Contributions::resolve(&set).unwrap()).unwrap();
    let tool="external.cache.tool";
    e.apply(tool,0,Value::Null).unwrap();
    e.render().unwrap();e.render().unwrap();
    assert_eq!(CACHE_RENDER_COUNT.load(Relaxed),1);
    let id=e.document().objects()[0].id;
    e.apply(tool,0,json!({"id":id})).unwrap();e.render().unwrap();
    assert_eq!(CACHE_RENDER_COUNT.load(Relaxed),1);
    e.apply(tool,0,json!({"id":id,"x":50.})).unwrap();e.render().unwrap();
    assert_eq!(CACHE_RENDER_COUNT.load(Relaxed),2);
    assert!(e.undo());e.render().unwrap();assert_eq!(CACHE_RENDER_COUNT.load(Relaxed),3);
}
#[test] fn document_resources_can_have_multiple_independent_placements(){
    let mut d=Document::default();
    let asset=d.add_asset("application/pdf",vec![1,2,3]).unwrap();
    assert_eq!(d.add_asset("application/pdf",vec![1,2,3]).unwrap(),asset);
    let a=d.insert_with_resources(0,"external.reader",1,json!({"page":3}),vec![asset]).unwrap();
    let b=d.insert_with_resources(0,"external.reader",1,json!({"page":8}),vec![asset]).unwrap();
    d.set_payload(a,json!({"page":4})).unwrap();
    assert_eq!(d.objects()[1].id,b);assert_eq!(d.objects()[1].payload["page"],8);
    assert_eq!(d.assets().count(),1);
    let path=std::env::temp_dir().join(format!("canvas-resource-{}.canvas",std::process::id()));
    Notebook::create_with_document(&path,Default::default(),&d).unwrap();let mut loaded=Notebook::open(&path).unwrap().active_page().unwrap().document;
    assert_eq!(loaded.assets().count(),1);
    assert_eq!(loaded.asset(asset).unwrap().bytes.as_ref(),&[1,2,3]);
    assert_eq!(loaded.objects()[0].payload["page"],4);
    assert_eq!(loaded.objects()[1].payload["page"],8);
    assert!(loaded.objects().iter().all(|o|o.resources==vec![asset]));
    loaded.remove(a).unwrap();loaded.remove(b).unwrap();assert_eq!(loaded.assets().count(),1);
    Notebook::open(&path).unwrap().save_active(PageId::FIRST,&loaded).unwrap();let reopened=Notebook::open(&path).unwrap().active_page().unwrap().document;
    assert!(reopened.objects().is_empty());assert_eq!(reopened.assets().count(),1);
    std::fs::remove_file(path).unwrap();
}

#[test] fn long_textured_strokes_keep_grain_and_reject_pathological_allocations_atomically(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.ink.pencil";
    e.apply(tool,0,json!({"settings":{"width":2.65,"smoothing":0.,"grain":0.32}})).unwrap();
    let samples=[canvas_core::PointerSample::new(Point::new(0.,0.),1.),canvas_core::PointerSample::new(Point::new(7000.,0.),1.)];
    let preview=e.preview(tool,&samples).unwrap();
    let mut early=0;let mut late=0;
    for p in &preview.paths{
        let Primitive::Path{commands,stroke:Some(stroke),..}=p else{panic!("expected graphite dabs")};
        assert!(stroke.width<=0.32+1e-9,"grain changed as stroke grew");
        for c in commands{
            if let PathCommand::Move(p)=c{
                if p.x<1000.{early+=1;}
                if p.x>6000.{late+=1;}
            }
        }
    }
    assert!(early>0&&late>0);
    let density=late as f64/early as f64;
    assert!((0.85..1.15).contains(&density),"tail pigment density changed: {density}");
    assert!(e.apply_gesture(tool,0,&samples).unwrap());
    assert_eq!(preview.paths,e.render().unwrap().groups[0].1);
    let before=e.document().clone();
    let huge=[samples[0],canvas_core::PointerSample::new(Point::new(1e9,0.),1.)];
    assert!(e.preview(tool,&huge).is_err());
    assert!(e.apply_gesture(tool,0,&huge).is_err());
    assert_eq!(e.document(),&before);
}

#[test] fn pressure_opacity_uses_one_connected_strip_for_pen_and_fineliner(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let samples=[canvas_core::PointerSample::new(Point::new(0.,0.),0.1),canvas_core::PointerSample::new(Point::new(100.,0.),0.5),canvas_core::PointerSample::new(Point::new(200.,0.),0.9)];
    for tool in [canvas_ink::TOOL,"phenix.ink.fineline"]{
        e.apply(tool,0,json!({"settings":{"pressure_opacity":1.,"smoothing":1.}})).unwrap();
        let p=e.preview(tool,&samples).unwrap();assert_eq!(p.paths.len(),1);
        let Primitive::Ribbon{sections,..}=&p.paths[0]else{panic!("expected ribbon");};
        assert!(sections.windows(2).all(|w|w[0].opacity<=w[1].opacity));
        assert!(sections.first().unwrap().opacity<sections.last().unwrap().opacity);
        e.apply_gesture(tool,0,&samples).unwrap();
        assert_eq!(p.paths,e.render().unwrap().groups.last().unwrap().1);
    }
}

#[test] fn diameter_construction_and_vertical_oval(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    for tool in ["phenix.geometry.ellipse-tool","phenix.geometry.oval-tool"]{
        e.apply(tool,0,json!({"settings":{"free_orientation":true,"diameter":true}})).unwrap();
        e.apply_gesture(tool,0,&gesture((100.,200.),(200.,200.))).unwrap();
        assert!(e.apply_gesture(tool,0,&gesture((150.,280.),(150.,280.))).unwrap());
        let o=e.document().objects().last().unwrap();
        assert_eq!(o.transform.apply(Point::new(0.,0.)),Point::new(150.,200.));
        assert!(e.render().is_ok());
    }
}
#[test] fn enclosed_selection_and_group_rotation(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let select="phenix.selection.select";
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((30.,30.),(70.,30.))).unwrap();
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((60.,60.),(120.,60.))).unwrap();
    e.apply(select,0,json!({"settings":{"contained":true}})).unwrap();
    e.apply_gesture(select,0,&gesture((0.,0.),(90.,90.))).unwrap();
    assert_eq!(e.selection().len(),1);
    e.apply_gesture(select,0,&gesture((0.,0.),(150.,100.))).unwrap();
    assert_eq!(e.selection().len(),2);
    let before=e.document().clone();
    let rotate=select;
    let frame=canvas_core::group_frame(&e.read(rotate)).unwrap().unwrap();
    let a=frame.rotation_handle(e.read(rotate).view);
    let b=canvas_core::Transform::rotation_about(frame.pivot(),std::f64::consts::FRAC_PI_2).apply(a);
    let g=gesture((a.x,a.y),(b.x,b.y));
    let preview=e.preview(rotate,&g).unwrap();assert_eq!(preview.object_transforms.len(),2);
    assert!(e.apply_gesture(rotate,0,&g).unwrap());
    assert_eq!(e.selection().len(),2);
    assert!(e.document().objects().iter().all(|o|o.transform!=canvas_core::Transform::default()));
    assert!(e.undo());assert_eq!(*e.document(),before);
}

#[test] fn fineliner_construction_defaults_to_guides_and_smooths_freehand(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let t=canvas_ink::FINELINER;
    assert_eq!(e.parameter_panel(t).unwrap().unwrap().values["follow_guides"],json!(false));
    e.set_interaction_profile(canvas_core::InteractionProfile::Construction).unwrap();
    let guide="phenix.geometry.construct.circle";
    e.apply_gesture(guide,0,&gesture((100.,100.),(150.,100.))).unwrap();
    let panel=e.parameter_panel(t).unwrap().unwrap();
    assert_eq!(panel.values["follow_guides"],json!(true));
    assert_eq!(panel.values["smoothing"],json!(0.75));
    assert!(!e.overlay(t).unwrap().is_empty());
    e.apply_gesture(t,0,&gesture((151.,101.),(100.,153.))).unwrap();
    let o=e.document().objects().last().unwrap();
    assert_eq!(o.payload["smoothing"],json!(0.));
    assert_eq!(o.payload["pressure"],json!(false));
    for sample in o.payload["samples"].as_array().unwrap(){
        let p=&sample["position"];
        assert!(((p["x"].as_f64().unwrap()-100.).hypot(p["y"].as_f64().unwrap()-100.)-50.).abs()<1e-6);
    }
    e.apply_gesture(t,0,&gesture((250.,250.),(300.,270.))).unwrap();
    let o=e.document().objects().last().unwrap();
    assert_eq!(o.payload["smoothing"],json!(0.75));
    e.apply(t,0,json!({"settings":{"follow_guides":false}})).unwrap();
    assert!(e.overlay(t).unwrap().is_empty());
    e.apply_gesture(t,0,&gesture((151.,101.),(100.,153.))).unwrap();
    let o=e.document().objects().last().unwrap();
    assert_eq!(o.payload["smoothing"],json!(0.75));
}
#[test] fn invisible_construction_guides_work_with_any_brush(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let guide="phenix.geometry.construct.circle";
    e.apply_gesture(guide,0,&gesture((100.,100.),(150.,100.))).unwrap();
    assert!(e.render().unwrap().groups[0].1.is_empty());
    assert!(!e.overlay(guide).unwrap().is_empty());
    assert!(e.overlay(canvas_ink::TOOL).unwrap().is_empty());
    for tool in [canvas_ink::TOOL,canvas_ink::FINELINER,canvas_ink::PENCIL,canvas_ink::HIGHLIGHT]{
        e.apply(tool,0,json!({"settings":{"follow_guides":true}})).unwrap();
        e.apply_gesture(tool,0,&gesture((151.,101.),(100.,153.))).unwrap();
        let o=e.document().objects().last().unwrap();
        for sample in o.payload["samples"].as_array().unwrap(){
            let p=&sample["position"];
            assert!(((p["x"].as_f64().unwrap()-100.).hypot(p["y"].as_f64().unwrap()-100.)-50.).abs()<1e-6);
        }
    }
}

#[test] fn texture_prefix_does_not_reflow_at_length_threshold(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let tool="phenix.ink.pencil";
    e.apply(tool,0,json!({"settings":{"smoothing":0.,"width":10.,"grain":0.32}})).unwrap();
    let short=gesture((0.,0.),(300.,0.));
    let long=gesture((0.,0.),(9000.,0.));
    let positions=|p:&canvas_core::GesturePreview|{
        let mut points=vec![];
        for primitive in &p.paths{if let Primitive::Path{commands,..}=primitive{
            for c in commands{if let PathCommand::Move(p)=c{if p.x<290.{points.push((p.x.to_bits(),p.y.to_bits()));}}}
        }}
        points.sort_unstable();points
    };
    let a=e.preview(tool,&short).unwrap();
    let b=e.preview(tool,&long).unwrap();
    assert!(!positions(&a).is_empty());assert_eq!(positions(&a),positions(&b));
}

#[test] fn table_dimensions_are_discrete_plugin_parameters(){
    let spec=[canvas_core::Parameter::number("count","Count",2.,1.,8.,&[]).integer()];
    assert!(canvas_core::resolve_parameters(&spec,&json!({"count":4})).is_ok());
    assert!(canvas_core::resolve_parameters(&spec,&json!({"count":3.5})).is_err());
    assert!(canvas_core::resolve_parameters(&spec,&json!({"count":0})).is_err());
    let plain=[canvas_core::Parameter::number("size","Size",2.,1.,8.,&[])];
    assert!(canvas_core::resolve_parameters(&plain,&json!({"size":3.5})).is_ok());
}

#[test] fn aligned_shapes_initialize_boundary_drafts_and_rotated_rectangle_uses_two_gestures(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    for (i,tool) in ["phenix.geometry.ellipse-tool","phenix.geometry.oval-tool","phenix.geometry.rectangle-tool"].into_iter().enumerate(){
        let x=100.+200.*i as f64;
        e.apply(tool,0,json!({"settings":{"boundaries":true}})).unwrap();
        assert!(!e.apply_gesture(tool,0,&gesture((x,100.),(x+80.,160.))).unwrap());
        assert_eq!(e.document().objects().len(),2*i);
        e.apply(tool,0,json!({"construction":{"kind":"confirm"}})).unwrap();
    }
    let t="phenix.geometry.rectangle-tool";e.apply(t,0,json!({"settings":{"free_orientation":true}})).unwrap();
    assert!(!e.apply_gesture(t,0,&gesture((800.,100.),(830.,140.))).unwrap());
    assert!(e.apply_gesture(t,0,&gesture((784.,112.),(784.,112.))).unwrap());
    assert_eq!(e.document().objects().len(),8);
    assert_eq!(e.render().unwrap().groups.iter().filter(|(_,p,_)|!p.is_empty()).count(),4);
}

#[test] fn semantic_details_are_shared_by_geometry_and_tables_but_not_quick_shapes_or_exports(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let has=|p:&[Primitive]|p.iter().any(|p|matches!(p,Primitive::OverlayLabel{..}));
    let g=gesture((100.,100.),(150.,100.));
    assert!(!has(&e.preview(canvas_geometry::TOOL,&g).unwrap().paths));
    let guide="phenix.geometry.construct.circle";assert!(has(&e.preview(guide,&g).unwrap().paths));
    e.apply_gesture(guide,0,&g).unwrap();assert!(has(&e.overlay(guide).unwrap()));
    let table="phenix.table.create";e.apply_gesture(table,0,&gesture((300.,300.),(450.,450.))).unwrap();
    assert!(has(&e.overlay(table).unwrap()));
    assert!(e.render().unwrap().groups.iter().all(|(_,p,_)|!has(p)));
}

#[test]
fn merged_bounds_support_corner_resize_then_rotation_for_all_three_shapes()->Result<()>{
    for tool in ["phenix.geometry.rectangle-tool","phenix.geometry.ellipse-tool","phenix.geometry.oval-tool",
        "phenix.geometry.construct.rectangle","phenix.geometry.construct.ellipse","phenix.geometry.construct.oval"]{
        let mut e=Editor::new(Document::default(),standard())?;
        e.apply(tool,0,json!({"settings":{"boundaries":true}}))?;
        assert!(!e.apply_gesture(tool,0,&gesture((100.,100.),(200.,180.)))?);
        assert!(e.interaction_status(tool)?.unwrap().confirm.is_some());
        assert!(!e.apply_gesture(tool,0,&gesture((200.,180.),(230.,210.)))?);
        let transform=canvas_core::Transform::rotation_about(Point::new(165.,155.),0.4);
        e.apply(tool,0,json!({"construction":{"kind":"rotate_draft","transform":transform}}))?;
        e.apply(tool,0,json!({"construction":{"kind":"confirm"}}))?;
        assert_eq!(e.document().objects().len(),if tool.contains(".construct."){1}else{2});
        assert!(e.document().objects().last().unwrap().transform.0[1].abs()>0.1);
        assert!(e.undo());
        assert!(e.document().objects().is_empty());
    }
    Ok(())
}
#[test]
fn all_ink_brushes_preview_contact_without_committing_ink()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let tool=canvas_ink::PENCIL;
    e.apply(tool,0,json!({"settings":{"width":10.}}))?;
    let before=e.document().clone();
    let center=Point::new(100.,100.);
    let bounds=|paths:Vec<Primitive>|{
        let mut xs=vec![];let mut ys=vec![];
        for path in paths{
            if let Primitive::Path{commands,..}=path{
                for c in commands{if let PathCommand::Move(p)|PathCommand::Line(p)=c{xs.push(p.x);ys.push(p.y);}}
            }
        }
        let span=|v:&[f64]|v.iter().copied().fold(f64::NEG_INFINITY,f64::max)-v.iter().copied().fold(f64::INFINITY,f64::min);
        (span(&xs),span(&ys))
    };
    let upright=canvas_core::PointerSample::new(center,0.);
    for brush in [canvas_ink::TOOL,canvas_ink::FINELINER,canvas_ink::HIGHLIGHT,canvas_ink::PENCIL]{
        e.apply(brush,0,json!({"settings":{"width":10.}}))?;
        let extent=bounds(e.hover_sample(brush,upright)?);
        assert!((extent.0-10.).abs()<1e-6&&(extent.1-10.).abs()<1e-6,"{brush}");
        e.apply(brush,0,json!({"settings":{"width":20.}}))?;
        let extent=bounds(e.hover_sample(brush,upright)?);
        assert!((extent.0-20.).abs()<1e-6&&(extent.1-20.).abs()<1e-6,"{brush}");
        e.apply(brush,0,json!({"settings":{"width":10.}}))?;
    }
    e.apply(canvas_ink::TOOL,0,json!({"settings":{"pressure_range":[0.,0.5]}}))?;
    let limited=bounds(e.hover_sample(canvas_ink::TOOL,upright)?);
    assert!((limited.0-5.2).abs()<1e-6);
    let normal=bounds(e.hover_sample(tool,upright)?);
    assert!(normal.0>0.&&(normal.0-normal.1).abs()<1e-6);
    let tilted=canvas_core::PointerSample{tilt:Some(canvas_core::PenTilt{inclination:1.3,azimuth:Some(0.)}),..upright};
    let side=bounds(e.hover_sample(tool,tilted)?);
    assert!(side.1>normal.1*2.&&side.1>side.0);
    assert_eq!(e.document(),&before);
    assert!(!e.undo());
    Ok(())
}

#[test] fn four_boundaries_remain_a_draft_until_explicit_confirmation(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();let t="phenix.geometry.rectangle-tool";
    e.apply(t,0,json!({"settings":{"boundaries":true}})).unwrap();
    assert!(!e.apply_gesture(t,0,&gesture((100.,100.),(200.,180.))).unwrap());
    assert!(e.document().objects().is_empty());let status=e.interaction_status(t).unwrap().unwrap();assert!(status.confirm.is_some());
    let drag=gesture((100.,140.),(75.,150.));assert!(!e.apply_gesture(t,0,&drag).unwrap());
    let confirm=e.interaction_status(t).unwrap().unwrap().confirm.unwrap();e.apply(t,0,confirm).unwrap();
    let o=e.document().objects().last().unwrap();assert!(o.path_source.is_some());assert_eq!(o.construction.as_ref().unwrap()["boundaries"],json!(true));assert_eq!(o.payload["start"],json!({"x":75.,"y":100.}));assert_eq!(o.payload["end"],json!({"x":200.,"y":180.}));assert!(e.undo());assert!(e.document().objects().is_empty());
}

#[test] fn reversible_guide_traversal_trims_and_retains_dynamics(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply_gesture("phenix.geometry.construct.circle",0,&gesture((100.,100.),(150.,100.))).unwrap();
    let t=canvas_ink::TOOL;e.apply(t,0,json!({"settings":{"follow_guides":true,"reversible_guides":true}})).unwrap();
    let sample=|angle:f64,pressure,time|{let a=angle.to_radians();let mut s=canvas_core::PointerSample::new(Point::new(100.+50.*a.cos(),100.+50.*a.sin()),pressure);s.time_ms=Some(time);s};
    let samples=[sample(0.,0.2,100.),sample(45.,0.4,150.),sample(90.,0.8,200.),sample(45.,1.,250.)];
    let preview=e.preview(t,&samples).unwrap();assert!(preview.paths.iter().any(|p|matches!(p,Primitive::OverlayLabel{text,..} if text=="45.00°")));
    e.apply_gesture(t,0,&samples).unwrap();let o=e.document().objects().last().unwrap();let s=o.payload["samples"].as_array().unwrap();
    let last=s.last().unwrap();assert!((last["pressure"].as_f64().unwrap()-0.4).abs()<1e-8);assert!(last["time_ms"].as_f64().unwrap()<=50.001);assert!(last["input_speed"].as_f64().is_some());
    assert!((last["position"]["x"].as_f64().unwrap()-samples[1].position.x).abs()<1e-8);
}

#[test] fn crossing_snap_works_between_contributed_curves(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    for (a,b) in [((100.,100.),(200.,200.)),((100.,200.),(200.,100.))]{
        assert!(e.apply("phenix.geometry.line-tool",0,json!({"start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}})).unwrap());
    }
    assert_eq!(e.document().objects().len(),2);
    let t=canvas_geometry::TOOL;
    e.apply_gesture(t,0,&gesture((152.,149.),(230.,150.))).unwrap();
    let o=e.document().objects().last().unwrap();
    let c=&o.payload["center"];assert!((c["x"].as_f64().unwrap()-150.).abs()<1e-6);assert!((c["y"].as_f64().unwrap()-150.).abs()<1e-6);
}

#[test] fn guided_stroke_retraced_to_origin_creates_no_ink_or_undo_entry(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply_gesture("phenix.geometry.construct.circle",0,&gesture((100.,100.),(150.,100.))).unwrap();
    let t=canvas_ink::TOOL;e.apply(t,0,json!({"settings":{"follow_guides":true}})).unwrap();
    let sample=|x,y|canvas_core::PointerSample::new(Point::new(x,y),0.5);
    let samples=[sample(150.,100.),sample(100.,150.),sample(150.,100.)];
    assert!(e.preview(t,&samples).unwrap().paths.is_empty());
    assert!(!e.apply_gesture(t,0,&samples).unwrap());assert_eq!(e.document().objects().len(),1);
    assert!(e.undo());assert!(e.document().objects().is_empty());
}
#[test] fn guided_stroke_crosses_closed_curve_seam_and_preserves_original_direction(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply_gesture("phenix.geometry.construct.circle",0,&gesture((100.,100.),(150.,100.))).unwrap();
    let t=canvas_ink::TOOL;e.apply(t,0,json!({"settings":{"follow_guides":true}})).unwrap();
    let sample=|a:f64|canvas_core::PointerSample::new(Point::new(100.+50.*a.to_radians().cos(),100.+50.*a.to_radians().sin()),0.5);
    let samples=[sample(330.),sample(350.),sample(10.),sample(40.),sample(10.)];
    assert!(e.preview(t,&samples).unwrap().paths.iter().any(|p|matches!(p,Primitive::OverlayLabel{text,..} if text=="40.00°")));
    assert!(e.apply_gesture(t,0,&samples).unwrap());
}

#[test] fn guide_tap_is_still_a_dot_when_host_sends_down_and_up(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply_gesture("phenix.geometry.construct.circle",0,&gesture((100.,100.),(150.,100.))).unwrap();
    let t=canvas_ink::TOOL;e.apply(t,0,json!({"settings":{"follow_guides":true}})).unwrap();
    let samples=gesture((150.,100.),(150.,100.));assert!(e.apply_gesture(t,0,&samples).unwrap());
    assert_eq!(e.document().objects().len(),2);
}
#[test] fn metadata_labels_are_not_shape_specific_or_exported(){
    let mut p=canvas_core::Presentation::default();
    p.label("Column 3",Point::new(100.,100.),Point::new(0.,-1.),16.);
    let mut out=vec![];p.emit(canvas_core::Viewport::default(),canvas_core::MeasurementFormat::default(),&mut out);
    assert!(matches!(&out[0],Primitive::OverlayLabel{text,position,..} if text=="Column 3"&&*position==Point::new(100.,84.)));
}

#[test] fn boundary_snap_aligns_the_whole_segment_not_only_the_pointer(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    e.apply("phenix.geometry.line-tool",0,json!({"start":{"x":75.,"y":85.},"end":{"x":75.,"y":90.}})).unwrap();
    let t="phenix.geometry.rectangle-tool";e.apply(t,0,json!({"settings":{"boundaries":true}})).unwrap();
    e.apply_gesture(t,0,&gesture((100.,100.),(200.,180.))).unwrap();
    let drag=gesture((100.,145.),(79.,150.));
    let preview=e.preview(t,&drag).unwrap();
    let indicator=preview.paths.iter().find_map(|p|match p{
        Primitive::Path{commands,stroke:Some(s),..} if s.color==e.read(t).construction_accent()=>Some((commands,s.width)),
        _=>None,
    }).expect("snapped boundary shows a visible target indicator");
    assert!(preview.paths.iter().any(|p|matches!(p,Primitive::Path{commands,stroke:Some(s),..}
        if commands==indicator.0 && s.color==canvas_core::Color(255,255,255) && s.width>indicator.1)));
    e.apply_gesture(t,0,&drag).unwrap();
    let confirm=e.interaction_status(t).unwrap().unwrap().confirm.unwrap();e.apply(t,0,confirm).unwrap();
    assert_eq!(e.document().objects().last().unwrap().payload["start"],json!({"x":75.,"y":100.}));
}
#[test] fn collision_layout_keeps_fixed_anchor_and_moves_flexible_label_outward(){
    use canvas_core::{Presentation,MeasurementFormat,Viewport};
    let mut p=Presentation::default();let anchor=Point::new(100.,100.);
    p.label("outer",anchor,Point::new(0.,-1.),0.);
    p.label("fixed",anchor,Point::new(0.,0.),0.);
    let mut out=vec![];p.emit(Viewport::default(),MeasurementFormat::default(),&mut out);
    assert_eq!(out.len(),2);
    assert!(matches!(&out[0],Primitive::OverlayLabel{position,text,..} if *position==anchor&&text=="fixed"));
    assert!(matches!(&out[1],Primitive::OverlayLabel{position,text,..} if position.y<80.&&text=="outer"));
}

#[test]fn calibration_is_document_scoped_and_frames_override_without_zoom_dependence(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let cal="phenix.geometry.calibrate";let frame="phenix.geometry.measurement-frame-tool";
    e.apply(cal,0,json!({"unit":"cm"})).unwrap();e.apply(cal,0,json!({"scale":"5"})).unwrap();
    e.apply_gesture(frame,0,&gesture((100.,100.),(300.,300.))).unwrap();
    let id=e.document().objects()[0].id;e.apply(cal,0,json!({"frame":id,"scale":"20"})).unwrap();
    let t="phenix.geometry.construct.circle";
    let label=|p:&[Primitive],v:&str|p.iter().any(|p|matches!(p,Primitive::OverlayLabel{text,..} if text==v));
    assert!(label(&e.preview(t,&gesture((170.,170.),(210.,170.))).unwrap().paths,"R 2.00 cm"));
    assert!(label(&e.preview(t,&gesture((400.,400.),(440.,400.))).unwrap().paths,"R 8.00 cm"));
    e.set_view(canvas_core::Viewport{offset:Point::new(0.,0.),scale:2.,..Default::default()}).unwrap();
    assert!(label(&e.preview(t,&gesture((340.,340.),(420.,340.))).unwrap().paths,"R 2.00 cm"));
    let saved=serde_json::to_vec(e.document()).unwrap();let doc:Document=serde_json::from_slice(&saved).unwrap();
    assert_eq!(doc.measurement(),e.document().measurement());assert_eq!(doc.objects()[0].payload["units_per_mm"],json!(2.));
    assert!(e.apply(cal,0,json!({"scale":"0"})).is_err());
    assert!(e.undo());assert!(e.document().objects()[0].payload["units_per_mm"].is_null());
}

#[test] fn reference_calibration_changes_only_target_region_and_inherits_until_overridden(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();
    let c="phenix.geometry.calibrate";let f="phenix.geometry.measurement-frame-tool";
    e.apply(c,0,json!({"unit":"cm"})).unwrap();e.apply(c,0,json!({"scale":5.})).unwrap();
    e.apply_gesture(f,0,&gesture((100.,100.),(300.,300.))).unwrap();
    let id=e.document().objects()[0].id;
    let t="phenix.geometry.construct.circle";let g=gesture((170.,170.),(210.,170.));
    let has=|p:&[Primitive],v:&str|p.iter().any(|p|matches!(p,Primitive::OverlayLabel{text,..} if text==v));
    assert!(has(&e.preview(t,&g).unwrap().paths,"R 8.00 cm"));
    assert!(!e.apply_gesture(c,0,&gesture((150.,150.),(250.,150.))).unwrap());
    assert_eq!(e.document().measurement().units_per_mm,0.5);
    assert!(e.apply(c,0,json!({"calibrate_reference":true,"known":"5"})).unwrap());
    assert_eq!(e.document().objects()[0].payload["units_per_mm"],json!(2.));
    assert_eq!(e.document().measurement().units_per_mm,0.5);
    assert!(has(&e.preview(t,&g).unwrap().paths,"R 2.00 cm"));
    e.apply(c,0,json!({"unit":"mm"})).unwrap();
    assert!(has(&e.preview(t,&g).unwrap().paths,"R 20.00 mm"));
    e.apply(c,0,json!({"reset_frame":id})).unwrap();
    assert!(has(&e.preview(t,&g).unwrap().paths,"R 80.00 mm"));
}

#[test] fn representation_conversion_preserves_rotated_geometry(){
    let mut e=Editor::new(Document::default(),standard()).unwrap();let t="phenix.geometry.rectangle-tool";
    e.apply(t,0,json!({"settings":{"boundaries":true}})).unwrap();
    e.apply_gesture(t,0,&gesture((100.,100.),(200.,180.))).unwrap();
    let transform=canvas_core::Transform::rotation_about(Point::new(150.,140.),0.5);
    e.apply(t,0,json!({"construction":{"kind":"rotate_draft","transform":transform}})).unwrap();
    e.apply(t,0,json!({"construction":{"kind":"confirm"}})).unwrap();
    let before=e.document().objects().last().unwrap().clone();let source=before.path_source.unwrap();assert_eq!(before.transform,transform);
    e.apply(t,0,json!({"construction":{"kind":"convert","id":before.id,"method":{"free_orientation":true}}})).unwrap();
    let after=e.document().object(before.id).unwrap();assert_eq!(after.payload,before.payload);assert_eq!(after.transform,before.transform);assert_eq!(after.construction.as_ref().unwrap()["free_orientation"],json!(true));
    assert_eq!(e.document().object(source).unwrap().construction,after.construction);
    assert!(e.undo());assert_eq!(e.document().object(before.id).unwrap(),&before);
}

#[test] fn contextual_parameter_sweeps_use_the_actual_brush_without_mutating_state()->Result<()>{
    let e=Editor::new(Document::default(),standard())?;
    let id=canvas_ink::TOOL;
    let initial=e.parameter_panel(id)?.unwrap().values;
    let before=e.document().clone();
    let viewport=canvas_core::SweepViewport{width:192.,height:40.};
    let sweep=e.parameter_sweep(id,"width",&initial,viewport)?.expect("ink supports width preview");
    let Primitive::Ribbon{sections,color}= &sweep.paths[0] else{panic!("expected a continuous ribbon")};
    let section_width=|s:&canvas_core::RibbonSection|(s.left.x-s.right.x).hypot(s.left.y-s.right.y);
    let inside:Vec<_>=sections.iter().filter(|s|s.left.x>0.&&s.left.x<viewport.width/sweep.scale).collect();
    assert!(inside.len()>20);
    assert!(inside.windows(2).all(|w|section_width(w[0])<=section_width(w[1])+1e-8));
    assert!(section_width(inside.last().unwrap())>100.*section_width(inside[0]));
    assert_eq!(*color,Color(39,72,108));
    let mut changed=initial.clone();
    changed["opacity"]=json!(0.25);changed["color"]=json!([250,0,0]);changed["width"]=json!(30.);
    let changed_sweep=e.parameter_sweep(id,"width",&changed,viewport)?.unwrap();
    let Primitive::Ribbon{sections:next,color}= &changed_sweep.paths[0] else{panic!("expected ribbon")};
    assert_eq!(*color,Color(250,0,0));
    assert_eq!(sections.len(),next.len());
    for (a,b) in sections.iter().zip(next){assert_eq!((a.left,a.right),(b.left,b.right));assert_eq!(b.opacity,0.25);}
    let graphite=e.parameter_sweep("phenix.ink.pencil","grain",&Value::Null,viewport)?.unwrap();
    assert!(graphite.paths.is_empty()&&!graphite.contacts.is_empty());
    let mut fine=0_f32;let mut coarse=0_f32;
    for c in &graphite.contacts{
        let x=f64::from((c.start[0]+c.end[0])*0.5);
        if x<viewport.width/graphite.scale*0.1{fine=fine.max(c.grain[0]);}
        if x>viewport.width/graphite.scale*0.9{coarse=coarse.max(c.grain[0]);}
    }
    assert!(fine>0.&&coarse>fine);
    let sample=e.parameter_sweep("phenix.ink.pencil","",&Value::Null,viewport)?.unwrap();
    assert!(sample.paths.is_empty()&&!sample.contacts.is_empty());
    assert_eq!(e.parameter_panel(id)?.unwrap().values,initial);
    assert_eq!(e.document(),&before);
    assert!(e.parameter_sweep(id,"follow_guides",&initial,viewport)?.is_none());
    Ok(())
}

#[test] fn parallel_parameter_preview_batch_preserves_order_and_isolates_errors()->Result<()>{
    use canvas_core::{SweepRequest,SweepViewport};
    let e=Editor::new(Document::default(),standard())?;
    let viewport=SweepViewport{width:160.,height:36.};
    let requests=[("phenix.ink.pencil","grain"),("phenix.ink.pen","width"),("missing.tool","width"),("phenix.ink.pen","follow_guides"),("phenix.ink.pencil","opacity")].map(|(tool,key)|SweepRequest{tool:tool.into(),key:key.into(),values:Value::Null,viewport});
    let batch=e.parameter_sweeps(&requests);
    assert_eq!(batch.len(),requests.len());
    assert!(batch[2].is_err());assert!(batch[3].as_ref().unwrap().is_none());
    for i in [0,1,4]{assert_eq!(batch[i].as_ref().unwrap(),&e.parameter_sweep(&requests[i].tool,&requests[i].key,&requests[i].values,viewport)?);}
    Ok(())
}

#[test] fn detached_parameter_preview_is_stable_across_live_edits()->Result<()>{
    use canvas_core::{SweepRequest,SweepViewport};
    let mut e=Editor::new(Document::default(),standard())?;
    let id=canvas_ink::TOOL;
    let viewport=SweepViewport{width:160.,height:36.};
    let requests=[SweepRequest{tool:id.into(),key:String::new(),values:Value::Null,viewport}];
    let expected=e.parameter_sweep(id,"",&Value::Null,viewport)?;
    let snapshot=e.parameter_preview_snapshot();
    let revision=e.document_revision();
    let before=e.document().clone();
    let update=e.update_parameter(id,"width",json!(25.))?;
    assert!(update.changed&&!update.refresh_scene&&!update.document_changed);
    assert_eq!(e.document_revision(),revision);
    assert_eq!(e.document(),&before);
    assert!(!e.update_parameter(id,"width",json!(25.))?.changed);
    assert!(e.update_parameter(id,"width",json!(-1.)).is_err());
    let latest=e.parameter_sweep(id,"",&Value::Null,viewport)?;
    assert_ne!(latest,expected);
    let detached=std::thread::spawn(move||snapshot.parameter_sweeps(&requests));
    assert_eq!(detached.join().unwrap().remove(0)?,expected);
    let toggle=e.update_parameter(id,"follow_guides",json!(true))?;
    assert!(toggle.changed&&toggle.refresh_scene&&!toggle.document_changed);
    assert_eq!(e.document_revision(),revision);
    Ok(())
}

#[test] fn graphite_hardness_controls_material_transfer_not_grain_size()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let tool="phenix.ink.pencil";
    let settings=|hardness:f64|json!({"settings":{"hardness":hardness,"width":3.5,"grain":0.32,"smoothing":0.,"pressure_opacity":0.,"opacity":1.,"coverage":1.,"texture_strength":1.}});
    let samples=|pressure|[canvas_core::PointerSample::new(Point::new(0.,20.),pressure),canvas_core::PointerSample::new(Point::new(500.,20.),pressure)];
    let metrics=|paths:&[Primitive]|{
        let mut count=0usize;let mut optical_mass=0.;let mut max_width:f64=0.;
        for p in paths{
            let Primitive::Path{commands,stroke:Some(stroke),..}=p else{panic!("expected grain deposits")};
            let n=commands.len()/2;
            count+=n;optical_mass+=n as f64*stroke.opacity*stroke.width.powi(2);
            max_width=max_width.max(stroke.width);
        }
        (count,optical_mass,max_width)
    };
    let mut matrix=vec![];
    for hardness in [0.,0.5,1.]{
        e.apply(tool,0,settings(hardness))?;
        let mut row=vec![];
        for pressure in [0.15,0.5,1.]{
            let input=samples(pressure);
            let scene=e.preview(tool,&input)?;
            let m=metrics(&scene.paths);
            assert!(m.0>0&&m.1>0.&&m.2<=0.32+1e-9);
            row.push(m);
        }
        assert!(row.windows(2).all(|w|w[0].0<=w[1].0&&w[0].1<w[1].1));
        matrix.push(row);
    }
    for p in 0..3{
        assert!(matrix[0][p].0>matrix[2][p].0);
        assert!(matrix[0][p].1>matrix[1][p].1&&matrix[1][p].1>matrix[2][p].1);
    }
    e.apply(tool,0,settings(0.25))?;
    let input=samples(0.5);
    let preview=e.preview(tool,&input)?;
    assert!(e.apply_gesture(tool,0,&input)?);
    assert_eq!(e.document().objects()[0].payload["texture"]["hardness"],json!(0.25));
    let rendered=e.render()?;
    assert_eq!(preview.paths,rendered.groups[0].1);
    let reopened=Editor::new(e.document().clone(),standard())?;
    assert_eq!(rendered.groups,reopened.render()?.groups);
    let viewport=canvas_core::SweepViewport{width:192.,height:40.};
    let sweep=e.parameter_sweep(tool,"hardness",&Value::Null,viewport)?.unwrap();
    assert!(sweep.paths.is_empty()&&!sweep.contacts.is_empty());
    let (mut soft,mut hard,mut ns,mut nh)=(0.,0.,0,0);
    let length=viewport.width/sweep.scale;
    for c in &sweep.contacts{
        let x=f64::from((c.start[0]+c.end[0])*0.5);
        let weight=f64::from(c.transfer[2]);
        if (0. ..length*0.25).contains(&x){soft+=weight;ns+=1;}
        if (length*0.75..length).contains(&x){hard+=weight;nh+=1;}
    }
    assert!(ns>0&&nh>0&&soft/f64::from(ns)>hard/f64::from(nh)&&hard>0.);
    assert!(e.apply(tool,0,settings(1.1)).is_err());
    assert!(e.parameter_sweep(canvas_ink::FINELINER,"hardness",&Value::Null,viewport)?.is_none());
    Ok(())
}

#[test]
fn associative_snap_preserves_semantic_segment_fraction()->Result<()>{
    use canvas_core::{GeometryAnchor,SnapKind,Transform};
    let mut doc=Document::default();
    let line=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":0,"y":0},"end":{"x":90,"y":0}}))?;
    let e=Editor::new(doc.clone(),standard())?;
    let read=e.read(canvas_ink::TOOL);
    let query=Point::new(60.,1.);
    let snap=read.snap_match(query,2.)?.unwrap();
    assert_eq!(snap.hit.kind,SnapKind::Curve);
    assert_eq!(snap.hit.point,read.snap_hit(query,2.)?.unwrap().point);
    let target=snap.target.unwrap();
    assert_eq!(target.object_id,line);
    assert_eq!(target.feature.feature,"segment");
    assert!((target.feature.coordinate.as_f64().unwrap()-2./3.).abs()<1e-12);
    let target:GeometryAnchor=serde_json::from_value(serde_json::to_value(target)?)?;
    doc.set_payload(line,json!({"start":{"x":0,"y":0},"end":{"x":150,"y":60}}))?;
    doc.set_transform(line,Transform::translation(Point::new(10.,20.)))?;
    doc.set_layer_visibility(0,false)?;
    let changed=Editor::new(doc,standard())?;
    let point=changed.read(canvas_ink::TOOL).resolve_geometry_anchor(&target)?.unwrap();
    assert!((point.x-110.).abs()<1e-10&&(point.y-60.).abs()<1e-10);
    let mut invalid=target;invalid.feature.feature="unknown".into();
    assert!(changed.read(canvas_ink::TOOL).resolve_geometry_anchor(&invalid)?.is_none());
    Ok(())
}
#[test]
fn associative_circle_preserves_local_angle_and_named_center()->Result<()>{
    let mut doc=Document::default();
    let id=doc.insert(0,canvas_geometry::TYPE,1,json!({"center":{"x":0,"y":0},"radius":10}))?;
    let e=Editor::new(doc.clone(),standard())?;
    let read=e.read(canvas_ink::TOOL);
    let center=read.snap_match(Point::new(0.,0.),0.1)?.unwrap().target.unwrap();
    assert_eq!(center.feature.feature,"center");
    let d=10./2_f64.sqrt();
    let arc=read.snap_match(Point::new(d,d),0.1)?.unwrap().target.unwrap();
    assert_eq!(arc.feature.feature,"circumference");
    assert!((arc.feature.coordinate.as_f64().unwrap()-0.125).abs()<1e-10);
    doc.set_payload(id,json!({"center":{"x":5,"y":7},"radius":20}))?;
    let moved=Editor::new(doc,standard())?;
    let read=moved.read(canvas_ink::TOOL);
    assert_eq!(read.resolve_geometry_anchor(&center)?,Some(Point::new(5.,7.)));
    let p=read.resolve_geometry_anchor(&arc)?.unwrap();
    assert!((p.x-5.-2.*d).abs()<1e-9&&(p.y-7.-2.*d).abs()<1e-9);
    Ok(())
}

#[test]
fn geometry_bindings_propagate_and_reject_cycles()->Result<()>{
    use canvas_core::{GeometryAnchor,FeatureCoordinate};
    let mut doc=Document::default();
    let line="phenix.geometry.line";
    let ends=|ax:f64,ay:f64,bx:f64,by:f64|json!({"start":{"x":ax,"y":ay},"end":{"x":bx,"y":by}});
    let a=doc.insert(0,line,1,ends(0.,0.,90.,0.))?;
    let b=doc.insert(0,line,1,ends(60.,0.,60.,90.))?;
    let c=doc.insert(0,line,1,ends(60.,45.,100.,45.))?;
    let target=|id,t|GeometryAnchor{weak:false,object_id:id,feature:FeatureCoordinate{feature:"segment".into(),coordinate:json!(t)}};
    doc.bind_geometry(b,"start",target(a,2./3.))?;
    doc.bind_geometry(c,"start",target(b,0.5))?;
    let original=doc.clone();
    assert!(doc.bind_geometry(a,"start",target(c,0.5)).is_err());
    assert_eq!(doc,original);
    // A plugin mutates ordinary geometry using the existing transaction API.
    struct EditLine;
    impl Tool for EditLine{
        fn id(&self)->&'static str{"external.test.edit-line"}
        fn label(&self)->&'static str{"Edit line"}
        fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:Value)->Result<()>{
            let id=input["id"].as_u64().ok_or("missing object")?;
            ctx.document.set_payload(id,input["payload"].clone())
        }
    }
    struct TestPlugin;
    impl phenix_plugin::PluginInstance for TestPlugin{
        fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
            r.add(canvas_core::ToolContribution(Box::new(EditLine)))
        }
    }
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let geometry=catalog.register("phenix.geometry",|()|Ok(canvas_geometry::GeometryPlugin))?;
    let test=catalog.register("external.test.geometry",|()|Ok(TestPlugin))?;
    let mut set=catalog.instance();set.load(&geometry,())?;set.load(&test,())?;
    let mut e=Editor::new(doc,Contributions::resolve(&set)?)?;
    let select="external.test.edit-line";
    let before=e.document().clone();
    assert!(e.apply(select,0,json!({"id":a,"payload":ends(0.,0.,150.,60.)}))?);
    let read=e.read(select);
    let pa=read.resolve_geometry_anchor(&target(a,2./3.))?.unwrap();
    assert!((pa.x-100.).abs()<1e-8&&(pa.y-40.).abs()<1e-8);
    let pb=e.document().object(b).unwrap();
    let p:Point=serde_json::from_value(pb.payload["start"].clone())?;
    assert!((pb.transform.apply(p).x-pa.x).abs()<1e-8&&(pb.transform.apply(p).y-pa.y).abs()<1e-8);
    let pc=read.resolve_geometry_anchor(&target(b,0.5))?.unwrap();
    let child=e.document().object(c).unwrap();
    let p:Point=serde_json::from_value(child.payload["start"].clone())?;
    assert!((child.transform.apply(p).x-pc.x).abs()<1e-8&&(child.transform.apply(p).y-pc.y).abs()<1e-8);
    assert_ne!(e.document(),&before);
    let after=e.document().clone();
    assert!(e.undo());assert_eq!(e.document(),&before);
    assert!(e.redo());assert_eq!(e.document(),&after);
    let mut saved:Document=serde_json::from_value(serde_json::to_value(&after)?)?;
    assert_eq!(saved,after);
    let mut unlocked=saved.clone();
    assert!(unlocked.unbind_geometry(b,"start")?);
    assert_eq!(unlocked.object(b).unwrap().payload,saved.object(b).unwrap().payload);
    let detached=saved.object(b).unwrap().payload.clone();
    saved.remove(a)?;
    assert_eq!(saved.object(b).unwrap().payload,detached);
    assert!(saved.object(b).unwrap().geometry_bindings.is_empty());
    assert!(saved.object(c).unwrap().geometry_bindings.contains_key("start"));
    saved.validate()?;
    Ok(())
}

#[test]
fn distance_snapping_applies_to_segments_and_curved_guide_tracing()->Result<()>{
    let line="phenix.geometry.line-tool";
    let mut e=Editor::new(Document::default(),standard())?;
    assert_eq!(e.parameter_panel(line)?.unwrap().values["distance_step"],json!(1.));
    e.apply(line,0,json!({"settings":{"snap_property":"length","distance_step":5.,"snap_distances":[23.],"distance_snap_tolerance":1.}}))?;
    e.apply_gesture(line,0,&gesture((0.,0.),(23.7,0.)))?;
    let end:Point=serde_json::from_value(e.document().objects().last().unwrap().payload["end"].clone())?;
    assert!((end.x-23.).abs()<1e-8);
    assert!(end.y.abs()<1e-8);

    let mut e=Editor::new(Document::default(),standard())?;
    e.apply_gesture("phenix.geometry.construct.circle",0,&gesture((100.,100.),(150.,100.)))?;
    let t=canvas_ink::FINELINER;
    e.apply(t,0,json!({"settings":{"follow_guides":true,"snap_property":"length","distance_step":5.}}))?;
    let a=30_f64.to_radians();
    e.apply_gesture(t,0,&gesture((150.,100.),(100.+50.*a.cos(),100.+50.*a.sin())))?;
    let stroke=e.document().objects().last().unwrap();
    let samples=stroke.payload["samples"].as_array().unwrap();
    let end:Point=serde_json::from_value(samples.last().unwrap()["position"].clone())?;
    assert!(((end.y-100.).atan2(end.x-100.)*50.-25.).abs()<0.01);
    for sample in samples{
        let p:Point=serde_json::from_value(sample["position"].clone())?;
        assert!(((p.x-100.).hypot(p.y-100.)-50.).abs()<1e-6);
    }
    Ok(())
}

#[test]
fn active_multi_method_tools_have_complete_unique_icon_catalogs()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    for (tool,count) in [
        ("phenix.geometry.circle-tool",5),("phenix.geometry.construct.circle",5),
        ("phenix.geometry.rectangle-tool",5),("phenix.geometry.construct.rectangle",5),
        ("phenix.geometry.ellipse-tool",4),("phenix.geometry.construct.ellipse",4),
        ("phenix.geometry.oval-tool",4),("phenix.geometry.construct.oval",4),
        ("phenix.geometry.cubic-tool",3),("phenix.geometry.construct.cubic",3),
    ]{
        let panel=e.parameter_panel(tool)?.unwrap();
        assert_eq!(panel.construction_modes.len(),count, "{tool}");
        let mut assets=std::collections::BTreeSet::new();
        for mode in panel.construction_modes{
            assert!(!mode.icon.path.is_empty()&&mode.icon.accent.is_some());
            assert!(assets.insert((mode.icon.path,mode.icon.accent)),"duplicate glyph: {tool}");
            e.apply(tool,0,json!({"settings":mode.settings}))?;
            assert_eq!(e.parameter_panel(tool)?.unwrap().construction_modes.iter().filter(|m|m.selected).count(),1);
        }
    }
    for (tool,key,count) in [
        ("phenix.ink.eraser","mode",2),("phenix.selection.select","strategy",2),
        ("phenix.selection.select","operation",3),("phenix.selection.select","contained",2),
        ("phenix.geometry.line-tool","snap_property",3),
    ]{
        let panel=e.parameter_panel(tool)?.unwrap();
        let p=panel.parameters.iter().find(|p|p.key==key).unwrap();
        let canvas_core::ParameterKind::IconChoice{choices,icons}=&p.kind else{panic!("missing icons: {tool}/{key}");};
        assert_eq!(choices.len(),count);
        assert_eq!(icons.len(),count);
        assert!(icons.iter().all(|icon|!icon.path.is_empty()));
    }
    Ok(())
}

#[test]
fn circle_construction_modes_share_geometry_and_expose_static_icons()->Result<()>{
    for (method,points) in [
        ("radius",vec![Point::new(100.,100.),Point::new(150.,100.)]),
        ("diameter",vec![Point::new(50.,100.),Point::new(150.,100.)]),
        ("three_points",vec![Point::new(100.,50.),Point::new(150.,100.),Point::new(100.,150.)]),
    ]{
        let mut e=Editor::new(Document::default(),standard())?;
        let tool=canvas_geometry::TOOL;
        e.apply(tool,0,json!({"settings":{"circle_method":method}}))?;
        let panel=e.parameter_panel(tool)?.unwrap();
        assert_eq!(panel.construction_modes.len(),5);
        assert_eq!(panel.construction_modes.iter().filter(|m|m.selected).count(),1);
        assert!(panel.construction_modes.iter().all(|m|!m.icon.path.is_empty()&&m.icon.accent.is_some()));
        if method=="three_points"{
            for point in points{e.apply_gesture(tool,0,&[canvas_core::PointerSample::new(point,1.)])?;}
        }else{
            let a=points[0];let b=points[1];
            e.apply_gesture(tool,0,&gesture((a.x,a.y),(b.x,b.y)))?;
        }
        let object=&e.document().objects()[0];
        assert_eq!(object.payload["center"],json!({"x":100.,"y":100.}));
        assert_eq!(object.payload["radius"],json!(50.));
        assert_eq!(object.construction.as_ref().unwrap()["circle_method"],method);
    }
    Ok(())
}

#[test]
fn snapping_profiles_are_independent_per_tool_and_survive_mode_switches()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let line="phenix.geometry.line-tool";
    let reference="phenix.geometry.construct.line";
    let pen=canvas_ink::FINELINER;
    for (tool,step,angle) in [(line,2.5,1.),(reference,10.,15.),(pen,0.5,0.1)]{
        e.apply(tool,0,json!({"settings":{"snap_property":"length","distance_step":step,"angle_step":angle,"snap_distances":[12.5]}}))?;
        e.apply(tool,0,json!({"settings":{"snap_property":"off"}}))?;
        e.apply(tool,0,json!({"settings":{"snap_property":"angle"}}))?;
        let values=e.parameter_panel(tool)?.unwrap().values;
        assert_eq!(values["angle_step"],json!(angle));
        assert_eq!(values["distance_step"],json!(step));
        assert_eq!(values["snap_distances"],json!([12.5]));
        e.apply(tool,0,json!({"settings":{"snap_property":"length"}}))?;
    }
    e.apply(reference,0,json!({"settings":{"snap_property":"off"}}))?;
    e.apply(pen,0,json!({"settings":{"snap_property":"angle"}}))?;
    for (tool,mode,step) in [(line,"length",2.5),(reference,"off",10.),(pen,"angle",0.5)]{
        let values=e.parameter_panel(tool)?.unwrap().values;
        assert_eq!(values["snap_property"],json!(mode));
        assert_eq!(values["distance_step"],json!(step));
    }
    assert!(e.apply(line,0,json!({"settings":{"distance_step":-1.}})).is_err());
    assert_eq!(e.parameter_panel(line)?.unwrap().values["distance_step"],json!(2.5));
    Ok(())
}

#[test]
fn only_selected_snap_property_changes_geometry()->Result<()>{
    let tool="phenix.geometry.line-tool";
    for (mode,length,angle) in [("off",23.7,43.),("length",25.,43.),("angle",23.7,45.)]{
        let mut e=Editor::new(Document::default(),standard())?;
        e.apply(tool,0,json!({"settings":{"snap_property":mode,"angle_step":5.,"distance_step":5.}}))?;
        let raw=43_f64.to_radians();
        e.apply_gesture(tool,0,&gesture((0.,0.),(23.7*raw.cos(),23.7*raw.sin())))?;
        let end:Point=serde_json::from_value(e.document().objects().last().unwrap().payload["end"].clone())?;
        assert!((end.x.hypot(end.y)-length).abs()<1e-8);
        assert!((end.y.atan2(end.x).to_degrees()-angle).abs()<1e-8);
    }
    let mut e=Editor::new(Document::default(),standard())?;
    e.apply_gesture("phenix.geometry.construct.circle",0,&gesture((100.,100.),(150.,100.)))?;
    let tool=canvas_ink::FINELINER;
    e.apply(tool,0,json!({"settings":{"follow_guides":true,"snap_property":"angle","angle_step":5.,"distance_step":10.}}))?;
    let raw=43_f64.to_radians();
    e.apply_gesture(tool,0,&gesture((150.,100.),(100.+50.*raw.cos(),100.+50.*raw.sin())))?;
    let stroke=e.document().objects().last().unwrap();
    let end:Point=serde_json::from_value(stroke.payload["samples"].as_array().unwrap().last().unwrap()["position"].clone())?;
    assert!(((end.y-100.).atan2(end.x-100.).to_degrees()-45.).abs()<1e-6);
    Ok(())
}

#[test]
fn line_capture_uses_configurable_steps_priorities_and_geometry_precedence()->Result<()>{
    let tool="phenix.geometry.line-tool";
    for (step,raw,expected) in [(5.,27.,25.),(0.1,27.34,27.3),(7.,43.,45.),(0.,43.,45.),(0.,27.,27.)]{
        let mut e=Editor::new(Document::default(),standard())?;
        assert_eq!(e.parameter_panel(tool)?.unwrap().values["angle_step"],json!(5.));
        e.apply(tool,0,json!({"settings":{"snap_property":"angle","angle_step":step}}))?;
        let a: f64=raw;
        let b=(100.*a.to_radians().cos(),100.*a.to_radians().sin());
        e.apply_gesture(tool,0,&gesture((0.,0.),b))?;
        let o=&e.document().objects().last().unwrap();
        let p:Point=serde_json::from_value(o.payload["end"].clone())?;
        assert!((p.y.atan2(p.x).to_degrees()-expected).abs()<1e-8);
        assert!((p.x.hypot(p.y)-100.).abs()<1e-8);
        assert!(o.construction.as_ref().is_none_or(|s|s.get("angle_step").is_none()));
    }
    let mut e=Editor::new(Document::default(),standard())?;
    e.apply(tool,0,json!({"settings":{"snap_property":"angle","angle_step":5.,"snap_angles":[17.],"angle_snap_tolerance":3.}}))?;
    let raw=18_f64.to_radians();
    e.apply_gesture(tool,0,&gesture((0.,0.),(100.*raw.cos(),100.*raw.sin())))?;
    let p:Point=serde_json::from_value(e.document().objects().last().unwrap().payload["end"].clone())?;
    assert!((p.y.atan2(p.x).to_degrees()-17.).abs()<1e-8);
    let mut doc=Document::default();
    doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":100.,"y":20.},"end":{"x":100.,"y":50.}}))?;
    let mut e=Editor::new(doc,standard())?;
    e.apply_gesture(tool,0,&gesture((0.,0.),(101.,31.)))?;
    let p:Point=serde_json::from_value(e.document().objects().last().unwrap().payload["end"].clone())?;
    assert!((p.x-100.).abs()<1e-8&&(p.y-31.).abs()<1e-8);
    Ok(())
}

#[test]
fn construction_snaps_can_lock_explicitly_and_support_free_mode()->Result<()>{
    let mut doc=Document::default();
    let guide=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":0,"y":0},"end":{"x":90,"y":0}}))?;
    let mut e=Editor::new(doc,standard())?;
    let line="phenix.geometry.line-tool";
    e.apply(line,0,json!({"settings":{"lock_snaps":true}}))?;
    // Two taps exercise pending capture identity across separate gestures.
    e.apply_gesture(line,0,&gesture((60.,1.),(60.,1.)))?;
    e.apply_gesture(line,0,&gesture((60.,80.),(60.,80.)))?;
    let child=e.document().objects().last().unwrap();
    assert_eq!(child.type_id,"phenix.geometry.line");
    let child_id=child.id;
    let source=child.path_source.unwrap();
    let child=e.document().object(source).unwrap();
    assert_eq!(child.geometry_bindings["start"].object_id,guide);
    assert!((child.geometry_bindings["start"].feature.coordinate.as_f64().unwrap()-2./3.).abs()<1e-10);
    e.apply(line,0,json!({"construction":{"kind":"unlock","id":child_id,"handle":"start"}}))?;
    let detached=&e.document().object(source).unwrap().geometry_bindings["start"];
    assert_ne!(detached.object_id,guide);
    assert_eq!(e.document().object(detached.object_id).unwrap().type_id,"phenix.geometry.guide.point");
    assert_eq!(e.document().object(child_id).unwrap().payload["start"],json!({"x":60.,"y":0.}));
    assert!(e.undo());
    assert_eq!(e.document().object(source).unwrap().geometry_bindings["start"].object_id,guide);
    // Use a different tool so the selected line's adjustment handles do not
    // intercept a fresh construction gesture.
    let free="phenix.geometry.cubic-tool";
    e.apply(free,0,json!({"settings":{"lock_snaps":false}}))?;
    e.apply_gesture(free,0,&gesture((30.,1.),(20.,30.)))?;
    e.apply_gesture(free,0,&gesture((120.,60.),(100.,80.)))?;
    let child=e.document().objects().last().unwrap();
    assert_eq!(child.type_id,"phenix.geometry.cubic");
    assert!(e.document().object(child.path_source.unwrap()).unwrap().geometry_bindings.is_empty());
    let p:Point=serde_json::from_value(child.payload["points"][0].clone())?;
    assert!((p.x-30.).abs()<1e-10&&p.y.abs()<1e-10);
    Ok(())
}
#[test]
fn bezier_endpoint_tangent_acquires_holds_releases_and_reacquires()->Result<()>{
    let tool="phenix.geometry.cubic-tool";
    for (observations,enabled,expected) in [
        (vec![(4.,30.),(15.,30.)],true,0.),
        (vec![(4.,30.),(25.,30.),(15.,30.)],true,15.),
        (vec![(4.,30.),(25.,30.),(15.,30.),(3.,30.),(18.,30.)],true,0.),
        (vec![(10.,30.)],true,10.),
        (vec![(4.,30.),(15.,30.)],false,15.),
        // Returning near the anchor can produce wildly varying angular
        // readings, but must not release a valid existing latch.
        (vec![(4.,30.),(170.,1.),(90.,5.),(15.,30.)],true,0.),
        // Nor should a tiny apparently aligned movement acquire it.
        (vec![(0.,1.),(15.,30.)],true,15.),
    ]{
        let mut doc=Document::default();
        doc.insert(0,"phenix.geometry.cubic",1,json!({"points":[{"x":10.,"y":100.},{"x":40.,"y":100.},{"x":70.,"y":100.},{"x":100.,"y":100.}]}))?;
        let mut e=Editor::new(doc,standard())?;
        let defaults=e.parameter_panel(tool)?.unwrap().values;
        assert_eq!(defaults["tangent_snap"],json!(false));
        assert_eq!(defaults["tangent_acquire"],json!(5.));
        assert_eq!(defaults["tangent_release"],json!(20.));
        assert_eq!(defaults["tangent_baseline"],json!(12.));
        e.apply(tool,0,json!({"settings":{"tangent_snap":enabled}}))?;
        let origin=Point::new(100.,100.);
        let mut samples=vec![canvas_core::PointerSample::new(origin,1.)];
        for (angle,length) in observations{
            let a:f64=angle;
            let (sin,cos)=a.to_radians().sin_cos();
            samples.push(canvas_core::PointerSample::new(Point::new(origin.x+length*cos,origin.y+length*sin),1.));
        }
        assert!(!e.apply_gesture(tool,0,&samples)?);
        assert!(e.apply_gesture(tool,0,&gesture((240.,150.),(210.,130.)))?);
        let curve=e.document().objects().last().unwrap();
        let p:Point=serde_json::from_value(curve.payload["points"][1].clone())?;
        let dx=p.x-origin.x;let dy=p.y-origin.y;
        assert!((dy.atan2(dx).to_degrees()-expected).abs()<1e-8);
        assert!((dx.hypot(dy)-30.).abs()<1e-8);
    }
    Ok(())
}

#[test]
fn bezier_endpoints_can_share_one_persistent_feature()->Result<()>{
    let mut doc=Document::default();
    let guide=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":0,"y":0},"end":{"x":90,"y":0}}))?;
    let mut e=Editor::new(doc,standard())?;
    let tool="phenix.geometry.cubic-tool";
    e.apply(tool,0,json!({"settings":{"lock_snaps":true}}))?;
    e.apply_gesture(tool,0,&gesture((60.,1.),(90.,30.)))?;
    e.apply_gesture(tool,0,&gesture((60.,1.),(30.,30.)))?;
    let o=e.document().objects().last().unwrap();
    let o=e.document().object(o.path_source.unwrap()).unwrap();
    assert_eq!(o.geometry_bindings.len(),2);
    assert_eq!(o.geometry_bindings["start"],o.geometry_bindings["end"]);
    assert_eq!(o.geometry_bindings["start"].object_id,guide);
    assert_eq!(o.payload["points"][0],o.payload["points"][3]);
    assert_ne!(o.payload["points"][1],o.payload["points"][2]);
    Ok(())
}

#[test]
fn associative_handle_preview_matches_commit_and_preserves_unrelated_objects()->Result<()>{
    use canvas_core::{Adjustment,GeometryAnchor,FeatureCoordinate,Transform};
    let mut doc=Document::default();
    let ends=|ax:f64,ay:f64,bx:f64,by:f64|json!({"start":{"x":ax,"y":ay},"end":{"x":bx,"y":by}});
    let line="phenix.geometry.line";
    let a=doc.insert(0,line,1,ends(10.,20.,100.,20.))?;
    let b=doc.insert(0,line,1,ends(70.,20.,70.,100.))?;
    let unrelated=doc.insert(0,line,1,ends(200.,200.,300.,300.))?;
    doc.bind_geometry(b,"start",GeometryAnchor{weak:false,object_id:a,feature:FeatureCoordinate{feature:"segment".into(),coordinate:json!(2./3.)}})?;
    let mut e=Editor::new(doc,standard())?;
    let tool="phenix.geometry.line-tool";
    let before=e.document().clone();
    let edit=Adjustment{id:a,transform:Transform::default(),payload:Some(ends(10.,20.,160.,50.))};
    let preview=canvas_core::preview_adjustment(&e.read(tool),&edit)?;
    assert_eq!(e.document(),&before);
    assert_eq!(preview.hidden_objects,std::collections::BTreeSet::from([a,b]));
    assert_eq!(preview.groups.len(),2);
    assert!(!preview.hidden_objects.contains(&unrelated));
    e.apply(tool,0,json!({"construction":{"kind":"adjust","edit":edit}}))?;
    let scene=e.render()?;
    let committed=scene.groups.into_iter().filter(|(_,_,id)|id.is_some_and(|id|id==a||id==b)).map(|(t,p,_)|(t,p)).collect::<Vec<_>>();
    assert_eq!(preview.groups,committed);
    assert_eq!(e.document().object(unrelated),before.object(unrelated));
    Ok(())
}

#[test]
fn associative_transform_preview_updates_dependent_geometry()->Result<()>{
    use canvas_core::{GeometryAnchor,FeatureCoordinate};
    let mut doc=Document::default();
    let line="phenix.geometry.line";
    let a=doc.insert(0,line,1,json!({"start":{"x":20,"y":40},"end":{"x":140,"y":40}}))?;
    let b=doc.insert(0,line,1,json!({"start":{"x":100,"y":40},"end":{"x":100,"y":120}}))?;
    doc.bind_geometry(b,"start",GeometryAnchor{weak:false,object_id:a,feature:FeatureCoordinate{feature:"segment".into(),coordinate:json!(2./3.)}})?;
    let mut e=Editor::new(doc,standard())?;
    let tool="phenix.selection.select";
    let samples=gesture((60.,40.),(70.,60.));
    let before=e.document().clone();
    let p=e.preview(tool,&samples)?;
    assert_eq!(e.document(),&before);
    assert!(p.object_transforms.contains_key(&a));
    assert!(p.hidden_objects.contains(&b));
    assert_eq!(p.groups.len(),1);
    assert!(e.apply_gesture(tool,0,&samples)?);
    let scene=e.render()?;
    let (_,paths,_)=scene.groups.iter().find(|(_,_,id)|*id==Some(b)).unwrap();
    assert_eq!(&p.groups[0].1,paths);
    Ok(())
}

#[test]
fn deferred_tools_are_unregistered_but_existing_tables_open()->Result<()>{
    let mut author=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    author.apply_gesture("phenix.table.create",0,&gesture((20.,20.),(180.,120.)))?;
    let original=author.document().clone();
    let mut app=Editor::new(original.clone(),canvas_standard::contributions()?)?;
    assert_eq!(app.document(),&original);
    assert_eq!(app.render()?.groups,author.render()?.groups);
    for id in ["phenix.table.create","phenix.geometry.measurement-frame-tool","phenix.geometry.calibrate"]{
        assert!(!app.contributions().tool_ids().any(|tool|tool==id));
        assert!(app.apply(id,0,Value::Null).is_err());
    }
    let pdf="phenix.media.import-pdf";
    assert!(app.contributions().tool_ids().any(|tool|tool==pdf));
    assert!(app.apply(pdf,0,Value::Null).is_err(),"an enabled importer still requires staged input");
    assert_eq!(app.document(),&original);
    Ok(())
}

#[test]
fn construction_point_is_invisible_snappable_and_movable()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    let point=canvas_geometry::POINT_TOOL;
    e.apply_gesture(point,0,&gesture((40.,40.),(40.,40.)))?;
    let id=e.document().objects()[0].id;
    assert!(e.render()?.groups.iter().all(|(_,p,_)|p.is_empty()));
    assert!(!e.overlay(point)?.is_empty());
    assert_eq!(e.read(point).snap_match(Point::new(43.,42.),5.)?.unwrap().hit.kind,canvas_core::SnapKind::Anchor);
    e.apply_gesture(point,0,&gesture((40.,40.),(40.,40.)))?;
    assert_eq!(e.document().objects().len(),1);
    assert!(e.selection().contains(&id));
    let bezier="phenix.geometry.cubic-tool";
    e.apply(bezier,0,json!({"settings":{"lock_snaps":true}}))?;
    e.apply_gesture(bezier,0,&gesture((41.,40.),(70.,60.)))?;
    e.apply_gesture(bezier,0,&gesture((150.,90.),(120.,110.)))?;
    let b=e.document().objects().last().unwrap().id;
    let source=e.document().object(b).unwrap().path_source.unwrap();
    assert_eq!(e.document().object(source).unwrap().geometry_bindings["start"].object_id,id);
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply("phenix.selection.select",0,json!({"context":"properties","object":id.to_string()}))?;
    let samples=gesture((40.,40.),(55.,65.));
    assert!(e.preview("phenix.selection.select",&samples)?.hidden_objects.contains(&b));
    e.apply_gesture("phenix.selection.select",0,&samples)?;
    let curve=e.document().object(b).unwrap();
    let p:Point=serde_json::from_value(curve.payload["points"][0].clone())?;
    let p=curve.transform.apply(p);
    assert!((p.x-55.).abs()<1e-8&&(p.y-65.).abs()<1e-8);
    assert!(e.undo());
    Ok(())
}

#[test]
fn infinite_line_and_ray_are_unbounded_and_clipped_to_the_view()->Result<()>{
    use canvas_core::{PathCommand,Primitive};
    let mut e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    e.set_screen_extent(320.,200.)?;
    let line="phenix.geometry.construct.infinite-line";
    let ray="phenix.geometry.construct.ray";
    e.apply_gesture(line,0,&gesture((100.,40.),(140.,40.)))?;
    e.apply_gesture(ray,0,&gesture((100.,120.),(140.,120.)))?;
    let read=e.read(line);
    let hit=read.snap_match(Point::new(-1000.,41.),2.)?.unwrap();
    assert!((hit.hit.point.x+1000.).abs()<1e-8&&(hit.hit.point.y-40.).abs()<1e-8);
    let target=hit.target.unwrap();
    assert_eq!(target.feature.feature,"axis");
    assert!(target.feature.coordinate.as_f64().unwrap()<0.);
    let hit=read.snap_match(Point::new(1000.,121.),2.)?.unwrap();
    assert!((hit.hit.point.x-1000.).abs()<1e-8&&(hit.hit.point.y-120.).abs()<1e-8);
    assert!(read.snap_match(Point::new(-1000.,121.),2.)?.is_none());
    let paths=e.overlay(line)?;
    let segment=|a:Point,b:Point|paths.iter().any(|p|matches!(p,Primitive::Path{commands,..} if commands==&vec![PathCommand::Move(a),PathCommand::Line(b)]));
    assert!(segment(Point::new(0.,40.),Point::new(320.,40.)));
    assert!(segment(Point::new(100.,120.),Point::new(320.,120.)));
    let tip=|p:Point|paths.iter().any(|path|matches!(path,Primitive::Path{commands,..}
        if commands.windows(3).any(|s|matches!(s,[PathCommand::Move(_),PathCommand::Line(at),PathCommand::Line(_)] if *at==p))));
    assert!(tip(Point::new(305.,40.))&&tip(Point::new(15.,40.)));
    assert!(tip(Point::new(305.,120.))&&!tip(Point::new(115.,120.)));
    assert!(e.render()?.groups.iter().all(|(_,p,_)|p.is_empty()));
    Ok(())
}

#[test]
fn angle_guide_uses_two_rays_and_attaches_vertex()->Result<()>{
    let mut e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    let point=canvas_geometry::POINT_TOOL;
    let angle=canvas_geometry::ANGLE_TOOL;
    e.apply_gesture(point,0,&gesture((40.,100.),(40.,100.)))?;
    let vertex=e.document().objects()[0].id;
    e.apply(angle,0,json!({"settings":{"lock_snaps":true}}))?;
    e.apply_gesture(angle,0,&gesture((40.,100.),(120.,100.)))?;
    e.apply_gesture(angle,0,&gesture((40.,30.),(40.,30.)))?;
    assert_eq!(e.document().objects().len(),2);
    let guide=e.document().objects().last().unwrap();
    assert_eq!(guide.geometry_bindings["vertex"].object_id,vertex);
    let id=guide.id;
    let read=e.read(angle);
    let first=read.snap_match(Point::new(240.,101.),3.)?.unwrap();
    assert_eq!(first.target.unwrap().feature.feature,"first-arm");
    let second=read.snap_match(Point::new(41.,-100.),3.)?.unwrap();
    assert_eq!(second.target.unwrap().feature.feature,"second-arm");
    assert!(read.snap_match(Point::new(-100.,100.),3.)?.is_none());
    assert!(e.render()?.groups.iter().all(|(_,p,_)|p.is_empty()));
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply("phenix.selection.select",0,json!({"context":"properties","object":vertex.to_string()}))?;
    e.apply_gesture("phenix.selection.select",0,&gesture((40.,100.),(60.,120.)))?;
    let guide=e.document().object(id).unwrap();
    let p:Point=serde_json::from_value(guide.payload["vertex"].clone())?;
    assert_eq!(guide.transform.apply(p),Point::new(60.,120.));
    assert!(e.undo());
    Ok(())
}

#[test]
fn rotation_defaults_and_exact_guide_alignment()->Result<()>{
    use canvas_core::{SelectionFrame,Transform};
    let mut doc=Document::default();
    let angle=33.4_f64.to_radians();
    let (sin,cos)=angle.sin_cos();
    // A construction line near the prospective upper edge.
    let center=Point::new(50.+20.*sin,20.-20.*cos);
    let point=|distance:f64|Point::new(center.x+distance*cos,center.y+distance*sin);
    doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":point(-100.),"end":point(100.)}))?;
    let e=Editor::new(doc,standard())?;
    let tool="phenix.selection.select";
    let defaults=e.parameter_panel(tool)?.unwrap().values;
    assert_eq!(defaults["rotation_step"],json!(0.));
    assert_eq!(defaults["rotation_follow_guides"],json!(true));
    let frame=SelectionFrame{bounds:[0.,0.,100.,40.],transform:Transform::default()};
    let a=Point::new(100.,20.);
    let raw=32.6_f64.to_radians();
    let b=Point::new(50.+50.*raw.cos(),20.+50.*raw.sin());
    let ctx=e.read(tool);
    let aligned=canvas_core::snapped_rotation(&ctx,frame,a,b,None,&defaults)?;
    assert!((aligned.to_degrees()-33.4).abs()<1e-8);
    let settings=json!({"rotation_follow_guides":false,"rotation_step":1.});
    let stepped=canvas_core::snapped_rotation(&ctx,frame,a,b,None,&settings)?;
    assert!((stepped.to_degrees()-33.).abs()<1e-8);
    let settings=json!({"rotation_follow_guides":false,"rotation_step":0.});
    let free=canvas_core::snapped_rotation(&ctx,frame,a,b,None,&settings)?;
    assert!((free.to_degrees()-32.6).abs()<1e-8);
    Ok(())
}

#[test]
fn interaction_profiles_preserve_preferences_and_change_unset_defaults()->Result<()>{
    use canvas_core::InteractionProfile;
    let mut e=Editor::new(Document::default(),standard())?;
    let line="phenix.geometry.line-tool";
    let rotate="phenix.selection.select";
    let panel=|editor:&Editor,id|editor.parameter_panel(id).unwrap().unwrap().values;
    assert_eq!(panel(&e,line)["snap_property"],json!("off"));
    assert_eq!(panel(&e,line)["lock_snaps"],json!(false));
    assert_eq!(panel(&e,rotate)["rotation_step"],json!(0.));
    e.apply(line,0,json!({"settings":{"angle_step":10.}}))?;
    e.set_interaction_profile(InteractionProfile::Construction)?;
    assert_eq!(panel(&e,line)["snap_property"],json!("angle"));
    assert_eq!(panel(&e,line)["lock_snaps"],json!(true));
    assert_eq!(panel(&e,line)["angle_step"],json!(10.));
    assert_eq!(panel(&e,rotate)["rotation_step"],json!(5.));
    assert_eq!(panel(&e,line)["geometry_snap_distance"],json!(8.));
    e.set_interaction_profile(InteractionProfile::Normal)?;
    assert_eq!(panel(&e,line)["snap_property"],json!("off"));
    assert_eq!(panel(&e,line)["angle_step"],json!(10.));
    assert_eq!(panel(&e,line)["geometry_snap_distance"],json!(5.));
    assert_eq!(panel(&e,line)["lock_snaps"],json!(false));
    let guide="phenix.geometry.construct.line";
    assert_eq!(panel(&e,guide)["lock_snaps"],json!(true));
    e.apply(line,0,json!({"settings":{"lock_snaps":false}}))?;
    e.set_interaction_profile(InteractionProfile::Construction)?;
    assert_eq!(panel(&e,line)["lock_snaps"],json!(false));
    assert_eq!(panel(&e,guide)["lock_snaps"],json!(true));
    assert_eq!(e.document_revision(),0);
    Ok(())
}

#[test]
fn normal_alignment_is_transient_local_and_preserves_other_axis()->Result<()>{
    use std::collections::BTreeSet;
    let mut e=Editor::new(Document::default(),standard())?;
    let rect="phenix.geometry.rectangle-tool";
    e.apply(rect,0,json!({"start":{"x":10.,"y":20.},"end":{"x":50.,"y":50.}}))?;
    e.apply(rect,0,json!({"start":{"x":100.,"y":30.},"end":{"x":140.,"y":60.}}))?;
    let id=e.document().objects()[0].id;
    let ids=BTreeSet::from([id]);
    let raw=Point::new(60.,7.);
    let select="phenix.selection.select";
    let aligned=e.read(select).translation_alignment(&ids,raw)?;
    assert_eq!(aligned.guides.len(),1);
    assert_eq!(aligned.guides[0].0.y,aligned.guides[0].1.y);
    let delta=aligned.delta;
    assert!((delta.x-raw.x).abs()<1e-9);
    assert!((delta.y-10.).abs()<1e-9);
    e.apply(select,0,json!({"settings":{"alignment_distance":0.}}))?;
    assert_eq!(e.read(select).aligned_translation(&ids,raw)?,raw);
    assert!(e.document().object(id).unwrap().geometry_bindings.is_empty());
    Ok(())
}

#[test]
fn resize_snaps_to_other_geometry_and_preview_reports_actual_target()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let tool="phenix.geometry.line-tool";
    e.apply_gesture(tool,0,&gesture((20.,20.),(60.,20.)))?;
    let id=e.document().objects().last().unwrap().id;
    let source=e.document().object(id).unwrap().path_source.unwrap();
    let endpoint_id=e.document().object(source).unwrap().geometry_bindings["end"].object_id;
    // The reference must not select itself; insert it before selecting the receiver again.
    e.apply("phenix.geometry.construct.point",0,json!({"x":100.,"y":40.}))?;
    e.apply("phenix.selection.select",0,json!({"start":{"x":40.,"y":20.},"end":{"x":40.,"y":20.}}))?;
    assert!(e.selection().contains(&id));
    let samples=gesture((60.,20.),(98.,41.));
    let (edit,feedback)=canvas_core::adjustment_with_feedback(&e.read("phenix.selection.select"),Point::new(60.,20.),Point::new(98.,41.),None)?.unwrap();
    assert_eq!(feedback.snap.unwrap().point,Point::new(100.,40.));
    let endpoint:Point=serde_json::from_value(edit.payload.unwrap()["end"].clone())?;
    assert_eq!(endpoint,Point::new(100.,40.));
    let preview=e.preview("phenix.selection.select",&samples)?;
    assert!(preview.hidden_objects.contains(&id));
    e.apply_gesture("phenix.selection.select",0,&samples)?;
    let endpoint:Point=serde_json::from_value(e.document().object(id).unwrap().payload["end"].clone())?;
    assert_eq!(endpoint,Point::new(100.,40.));
    assert_eq!(e.document().object(source).unwrap().geometry_bindings["end"].object_id,endpoint_id);
    assert_eq!(e.document().object(source).unwrap().payload["end"],json!({"x":100.,"y":40.}));
    Ok(())
}

#[test]
fn quick_shapes_commit_on_release_and_construction_keeps_adjustable_drafts()->Result<()>{
    use canvas_core::InteractionProfile;
    for tool in ["phenix.geometry.rectangle-tool","phenix.geometry.ellipse-tool","phenix.geometry.oval-tool"]{
        let mut e=Editor::new(Document::default(),standard())?;
        let drag=gesture((100.,100.),(200.,160.));
        assert_eq!(e.parameter_panel(tool)?.unwrap().values["boundaries"],json!(false));
        assert!(e.apply_gesture(tool,0,&drag)?);
        assert!(!e.interaction_status(tool)?.unwrap().pending);
        let quick=e.document().objects().last().unwrap().clone();
        assert_eq!(quick.construction.as_ref().unwrap()["boundaries"],json!(false));
        assert!(e.undo());
        e.set_interaction_profile(InteractionProfile::Construction)?;
        assert_eq!(e.parameter_panel(tool)?.unwrap().values["boundaries"],json!(true));
        assert!(!e.apply_gesture(tool,0,&drag)?);
        assert!(e.interaction_status(tool)?.unwrap().pending);
        assert!(e.set_interaction_profile(InteractionProfile::Normal).is_err());
        let confirm=e.interaction_status(tool)?.unwrap().confirm.unwrap();
        e.apply(tool,0,confirm)?;
        let precise=e.document().objects().last().unwrap();
        assert_eq!(precise.payload,quick.payload);
        assert_eq!(precise.transform,quick.transform);
        assert_eq!(precise.construction.as_ref().unwrap()["boundaries"],json!(true));
        // Explicit method selection overrides profile without changing its identity.
        let quick_mode=e.parameter_panel(tool)?.unwrap().construction_modes.into_iter().find(|m|m.label=="Quick diagonal").unwrap();
        e.apply(tool,0,json!({"settings":quick_mode.settings}))?;
        assert!(e.apply_gesture(tool,0,&gesture((300.,300.),(400.,360.)))?);
        assert_eq!(e.document().objects().len(),4);
        assert_eq!(e.render()?.groups.iter().filter(|(_,p,_)|!p.is_empty()).count(),2);
    }
    Ok(())
}

#[test]
fn rounded_shape_axis_alignment_changes_one_dimension_and_reports_projection()->Result<()>{
    for tool in ["phenix.geometry.ellipse-tool","phenix.geometry.oval-tool"]{
        let mut e=Editor::new(Document::default(),standard())?;
        assert!(e.apply_gesture(tool,0,&gesture((100.,100.),(200.,160.)))?);
        let id=e.document().objects().last().unwrap().id;
        e.apply("phenix.geometry.construct.point",0,json!({"x":229.,"y":150.}))?;
        assert!(e.selection().contains(&id));
        let a=Point::new(200.,130.);let b=Point::new(226.,137.);
        let (edit,feedback)=canvas_core::adjustment_with_feedback(&e.read(tool),a,b,None)?.unwrap();
        assert!(edit.payload.is_some());
        assert_eq!(feedback.guides,vec![(Point::new(229.,130.),Point::new(229.,150.))]);
        let expected=edit.payload.unwrap();
        let before=e.read(tool).bounds(id)?.unwrap();
        assert!(e.apply_gesture(tool,0,&gesture((a.x,a.y),(b.x,b.y)))?);
        assert_eq!(*e.document().object(id).unwrap().payload,expected);
        let after=e.read(tool).bounds(id)?.unwrap();
        assert!((after[2]-before[2]-29.).abs()<1e-6);
        assert!((after[1]-before[1]).abs()<1e-6&&(after[3]-before[3]).abs()<1e-6);
        assert!(e.document().object(id).unwrap().geometry_bindings.is_empty());
    }
    Ok(())
}

#[test]
fn partial_eraser_incremental_preview_retains_unaffected_fragments()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let pen=canvas_ink::TOOL;let eraser=canvas_ink::ERASE;
    e.apply(pen,0,json!({"settings":{"smoothing":0.,"width":4.}}))?;
    for y in [40.,100.]{
        e.apply_gesture(pen,0,&gesture((20.,y),(120.,y)))?;
    }
    e.apply(eraser,0,json!({"settings":{"mode":"partial","radius":10.}}))?;
    let samples:Vec<_>=[10.,70.,130.].into_iter().map(|y|canvas_core::PointerSample::new(Point::new(70.,y),0.5)).collect();
    let first=e.preview(eraser,&samples[..2])?;
    assert_eq!(first.hidden_objects.len(),1);
    assert_eq!(first.groups.len(),1);
    let incremental=e.preview_incremental(eraser,&samples,Some(&first.history(2)))?;
    assert_eq!(incremental.hidden_objects.len(),2);
    assert_eq!(incremental.groups.len(),2);
    assert_eq!(incremental.groups[0],first.groups[0]);
    let repeated=e.preview_incremental(eraser,&samples,Some(&incremental.history(samples.len())))?;
    assert_eq!(incremental.groups,repeated.groups);
    assert_eq!(e.document().objects().len(),2);
    e.apply_gesture_incremental(eraser,0,&samples,Some(&repeated.history(samples.len())))?;
    assert_eq!(e.document().objects().len(),4);
    assert!(e.undo());assert_eq!(e.document().objects().len(),2);
    Ok(())
}

#[test]
fn eraser_default_is_whole_stroke_and_explicit_partial_survives_profile_changes()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let tool=canvas_ink::ERASE;
    assert_eq!(e.parameter_panel(tool)?.unwrap().values["mode"],json!("stroke"));
    e.set_interaction_profile(canvas_core::InteractionProfile::Construction)?;
    assert_eq!(e.parameter_panel(tool)?.unwrap().values["mode"],json!("stroke"));
    e.apply(tool,0,json!({"settings":{"mode":"partial"}}))?;
    e.set_interaction_profile(canvas_core::InteractionProfile::Normal)?;
    assert_eq!(e.parameter_panel(tool)?.unwrap().values["mode"],json!("partial"));
    Ok(())
}

#[test]
fn navigation_preserves_selection_draft_history_and_preview_commit_agree()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let pen=canvas_ink::TOOL;
    e.apply_gesture(pen,0,&gesture((20.,20.),(80.,20.)))?;
    e.apply_gesture("phenix.selection.select",0,&gesture((50.,20.),(50.,20.)))?;
    let selection=e.selection().clone();
    let before=e.document().clone();
    let revision=e.document_revision();
    e.set_view(canvas_core::Viewport{offset:Point::new(0.123,-0.456),scale:1.789,..Default::default()})?;
    let stationary=gesture((50.,70.),(50.,70.));
    for tool in ["phenix.navigation.pan","phenix.navigation.zoom"]{
        let original_view=e.view();
        assert_eq!(e.preview(tool,&stationary)?.view,original_view);
        assert!(!e.apply_gesture(tool,0,&stationary)?);
        assert_eq!(e.view(),original_view);
        let samples=gesture((40.,100.),(90.,40.));
        let expected=e.preview(tool,&samples)?.view;
        e.apply_gesture(tool,0,&samples)?;
        assert_eq!(e.view(),expected);
        assert_eq!(e.selection(),&selection);
        assert_eq!(e.document_revision(),revision);
        assert_eq!(e.document(),&before);
    }
    let tool=canvas_geometry::TOOL;
    assert!(!e.apply_gesture(tool,0,&gesture((300.,300.),(300.,300.)))?);
    assert!(e.interaction_status(tool)?.unwrap().pending);
    e.apply_gesture("phenix.navigation.pan",0,&gesture((100.,100.),(140.,150.)))?;
    assert!(e.interaction_status(tool)?.unwrap().pending);
    assert_eq!(e.document_revision(),revision);
    assert!(e.undo());assert!(e.document().objects().is_empty());
    Ok(())
}

#[test]
fn accelerated_partial_erase_reuses_fragment_material_and_matches_commit()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let pencil=canvas_ink::PENCIL;
    let eraser=canvas_ink::ERASE;
    e.apply(pencil,0,json!({"settings":{"width":14.,"smoothing":0.}}))?;
    e.apply_gesture(pencil,0,&gesture((20.,70.),(220.,70.)))?;
    let id=e.document().objects()[0].id;
    e.apply(eraser,0,json!({"settings":{"mode":"partial","radius":10.}}))?;
    let samples=gesture((120.,30.),(120.,110.));
    let preview=e.contact_preview(eraser,&samples,None)?.unwrap();
    assert!(preview.hidden_objects.contains(&id));
    assert_eq!(preview.contact_groups.len(),1);
    assert_eq!(preview.contact_groups[0].source,Some(id));
    assert!(preview.groups.is_empty());
    let retained=e.contact_preview(eraser,&samples,Some(&preview.history(samples.len())))?.unwrap();
    assert_eq!(retained.contact_groups[0].contacts,preview.contact_groups[0].contacts);
    e.apply_gesture_incremental(eraser,0,&samples,Some(&retained.history(samples.len())))?;
    assert_eq!(e.document().objects().len(),2);
    let mut expected=vec![];
    for o in e.document().objects(){expected.extend(e.contributions().contact_segments(o,e.document().named_palette())?.unwrap());}
    assert_eq!(expected,preview.contact_groups[0].contacts);
    Ok(())
}

#[test]
fn shared_selection_pivot_is_transient_and_rotates_single_and_group()->Result<()>{
    use canvas_core::{group_frame,selection_rotation_pivot,Transform};
    let select="phenix.selection.select";
    for group in [false,true]{
        let mut e=Editor::new(Document::default(),standard())?;
        e.apply_gesture(canvas_ink::TOOL,0,&gesture((40.,40.),(140.,40.)))?;
        if group{e.apply_gesture(canvas_ink::TOOL,0,&gesture((40.,100.),(140.,100.)))?;}
        e.apply(select,0,json!({"context":"all"}))?;
        e.apply(select,0,json!({"settings":{"rotation_step":0.,"rotation_follow_guides":false}}))?;
        let frame=group_frame(&e.read(select))?.unwrap();
        let center=frame.pivot();
        let a=Point::new(center.x+10.,center.y);
        let b=Point::new(a.x+30.,a.y+20.);
        let before=e.document().clone();let revision=e.document_revision();
        let g=gesture((a.x,a.y),(b.x,b.y));
        assert!(e.control_hit(select,a)?);
        let p=e.preview(select,&g)?;
        assert!(p.replace_overlay&&p.object_transforms.is_empty());
        assert_eq!(e.document(),&before);
        assert!(!e.apply_gesture(select,0,&g)?);
        assert_eq!(e.document_revision(),revision);
        let pivot=Point::new(center.x+30.,center.y+20.);
        assert_eq!(selection_rotation_pivot(&e.read(select),frame),pivot);
        let a=frame.rotation_handle(e.read(select).view);
        let b=Transform::rotation_about(pivot,std::f64::consts::FRAC_PI_2).apply(a);
        let g=gesture((a.x,a.y),(b.x,b.y));
        let p=e.preview(select,&g)?;
        assert_eq!(p.object_transforms.len(),if group{2}else{1});
        assert!(e.apply_gesture(select,0,&g)?);
        for o in e.document().objects(){
            let expected=Transform::rotation_about(pivot,std::f64::consts::FRAC_PI_2);
            assert!((o.transform.0[4]-expected.0[4]).abs()<1e-6);
            assert!((o.transform.0[5]-expected.0[5]).abs()<1e-6);
        }
        assert!(e.undo());assert_eq!(e.document(),&before);
        assert!(e.selection().is_empty());
    }
    Ok(())
}

#[test]
fn temporary_selection_settings_are_scoped_to_preview_and_commit()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let select="phenix.selection.select";
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((30.,40.),(90.,40.)))?;
    e.apply_gesture(canvas_ink::TOOL,0,&gesture((30.,100.),(90.,100.)))?;
    e.apply_gesture(select,0,&gesture((60.,40.),(60.,40.)))?;
    let g=gesture((60.,100.),(60.,100.));
    let patch=json!({"operation":"add"});
    let before=e.document_revision();
    let preview=e.with_gesture_settings(select,&patch,|e|e.preview(select,&g))?;
    assert!(preview.replace_overlay);
    assert_eq!(e.selection().len(),1);
    assert_eq!(e.parameter_panel(select)?.unwrap().values["operation"],"new");
    assert!(!e.with_gesture_settings(select,&patch,|e|e.apply_gesture(select,0,&g))?);
    assert_eq!(e.selection().len(),2);
    assert_eq!(e.document_revision(),before);
    assert_eq!(e.parameter_panel(select)?.unwrap().values["operation"],"new");
    assert!(e.with_gesture_settings::<()>(select,&patch,|_|Err("deliberate failure".into())).is_err());
    assert_eq!(e.parameter_panel(select)?.unwrap().values["operation"],"new");
    assert!(e.with_gesture_settings(select,&json!({"operation":"invalid"}),|_|Ok(())).is_err());
    e.apply_gesture(select,0,&gesture((200.,200.),(200.,200.)))?;
    assert!(e.selection().is_empty());
    Ok(())
}

#[test]
fn completed_reference_accepts_outside_tap_and_rigid_move_snaps_both_ends()->Result<()>{
    let tool="phenix.geometry.construct.line";
    for (target,dx) in [(Point::new(103.,80.),83.),(Point::new(143.,80.),83.)]{
        let mut e=Editor::new(Document::default(),standard())?;
        e.apply("phenix.geometry.construct.point",0,json!({"x":target.x,"y":target.y}))?;
        e.apply(tool,0,json!({"settings":{"snap_property":"off","lock_snaps":false}}))?;
        e.apply_gesture(tool,0,&gesture((20.,20.),(60.,20.)))?;
        let id=e.document().objects().last().unwrap().id;
        assert!(e.selection().contains(&id));
        e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":8.}}))?;
        let before=e.document_revision();
        // Raw displacement 80,59: the chosen endpoint is three units
        // short and one unit high. The other end remains rigidly attached.
        let g=gesture((40.,20.),(120.,79.));
        let p=e.preview("phenix.selection.select",&g)?;
        assert!(p.replace_overlay);
        assert!(e.apply_gesture("phenix.selection.select",0,&g)?);
        let o=e.document().object(id).unwrap();
        assert!((o.transform.0[4]-dx).abs()<1e-6);
        assert!((o.transform.0[5]-60.).abs()<1e-6);
        let revision=e.document_revision();
        assert!(revision>before);
        let tap=gesture((250.,250.),(250.,250.));
        assert!(!e.apply_gesture("phenix.selection.select",0,&tap)?);
        assert!(e.selection().is_empty());
        assert_eq!(e.document_revision(),revision);
        assert!(!e.interaction_status(tool)?.is_some_and(|s|s.pending));
    }
    Ok(())
}

#[test]
fn same_construction_tool_accepts_outside_without_creating_a_new_point()->Result<()>{
    for tool in ["phenix.geometry.construct.infinite-line","phenix.geometry.construct.ray","phenix.geometry.construct.line"]{
        let mut e=Editor::new(Document::default(),standard())?;
        e.apply(tool,0,json!({"settings":{"snap_property":"off","lock_snaps":false}}))?;
        e.apply_gesture(tool,0,&gesture((40.,40.),(140.,40.)))?;
        assert_eq!(e.selection().len(),1, "{tool}");
        let revision=e.document_revision();
        let before=e.document().clone();
        let tap=gesture((180.,150.),(184.,150.));
        let p=e.preview(tool,&tap)?;
        assert!(p.groups.is_empty(),"{tool}: acceptance must not preview a new shape");
        assert!(!e.apply_gesture(tool,0,&tap)?);
        assert!(e.selection().is_empty(),"{tool}: acceptance must clear selection");
        assert!(!e.interaction_status(tool)?.is_some_and(|s|s.pending),"{tool}: acceptance must not start capture");
        assert_eq!(e.document_revision(),revision);
        assert_eq!(e.document(),&before);
        // The next intentional capture is not swallowed.
        e.apply_gesture(tool,0,&gesture((180.,150.),(240.,150.)))?;
        assert!(e.document_revision()>revision);
    }
    Ok(())
}

#[test]
fn shared_quick_draw_keeps_topology_and_skips_only_post_commit_adjustment()->Result<()>{
    for tool in ["phenix.geometry.line-tool","phenix.geometry.construct.line"]{
        let mut results=Vec::new();
        for quick_draw in [false,true]{
            let mut editor=Editor::new(Document::default(),standard())?;
            editor.set_quick_draw(quick_draw);
            let first=gesture((30.,30.),(100.,50.));
            assert!(editor.apply_gesture(tool,0,&first)?);
            let before=editor.document().clone();
            let revision=editor.document_revision();
            let object=before.objects().last().unwrap();
            let guide=before.object(object.path_source.unwrap_or(object.id)).unwrap();
            assert_eq!(guide.geometry_bindings.len(),2,"{tool}: both defining points survive");
            let status=editor.interaction_status(tool)?;
            assert_eq!(status.is_some_and(|s|s.accept_adjustment.is_some()),!quick_draw);
            if !quick_draw{
                assert!(!editor.apply_gesture(tool,0,&gesture((180.,150.),(182.,150.)))?);
                assert_eq!(editor.document_revision(),revision);
                assert_eq!(editor.document(),&before);
            }
            assert!(editor.selection().is_empty());
            assert!(editor.apply_gesture(tool,0,&gesture((100.,50.),(180.,120.)))?);
            assert!(editor.undo(),"{tool}: each capture is still a single undo");
            assert_eq!(editor.document().objects(),before.objects());
            results.push(before);
        }
        assert_eq!(results[0],results[1],"{tool}: only selection policy may differ");
    }
    let point="phenix.geometry.construct.point";
    for quick_draw in [false,true]{
        let mut editor=Editor::new(Document::default(),standard())?;
        editor.set_quick_draw(quick_draw);
        assert!(editor.apply_gesture(point,0,&gesture((30.,30.),(30.,30.)))?);
        assert_eq!(editor.selection().is_empty(),quick_draw);
        if !quick_draw{
            assert!(!editor.apply_gesture(point,0,&gesture((160.,120.),(160.,120.)))?);
            assert!(editor.selection().is_empty());
        }
        assert!(editor.apply_gesture(point,0,&gesture((160.,120.),(160.,120.)))?);
        assert_eq!(editor.document().objects().len(),2);
    }
    Ok(())
}

#[test]
fn quick_draw_does_not_confirm_a_draft_early_or_mistake_a_loop_for_a_tap()->Result<()>{
    let tool="phenix.geometry.construct.circle";
    let mut editor=Editor::new(Document::default(),standard())?;
    editor.set_quick_draw(true);
    editor.apply(tool,0,json!({"settings":{"circle_method":"square_bounds"}}))?;
    assert!(!editor.apply_gesture(tool,0,&gesture((60.,60.),(120.,130.)))?);
    assert!(editor.document().objects().is_empty());
    assert!(editor.interaction_status(tool)?.is_some_and(|s|s.pending&&s.confirm.is_some()));
    let [a,b]=gesture((260.,220.),(320.,260.));
    let loop_end=canvas_core::PointerSample{position:a.position,..b};
    assert!(!editor.apply_gesture(tool,0,&[a,b,loop_end])?);
    assert!(editor.document().objects().is_empty());
    let confirm=editor.interaction_status(tool)?.unwrap().confirm.unwrap();
    assert!(editor.apply(tool,0,confirm)?);
    assert!(editor.selection().is_empty());
    assert!(!editor.document().objects().is_empty());
    Ok(())
}

#[test]
fn diagnostic_replay_keeps_quick_draw_from_initial_context()->Result<()>{
    use canvas_core::{SemanticCapture,SemanticCommand};
    let mut editor=Editor::new(Document::default(),standard())?;
    editor.set_quick_draw(true);
    let mut capture=SemanticCapture::start(&editor,"quick-draw-test".into())?;
    let tool="phenix.geometry.construct.line";
    let samples=gesture((30.,30.),(100.,50.));
    let started=std::time::Instant::now();
    let result=editor.apply_gesture(tool,0,&samples);
    capture.observe(&editor,SemanticCommand::Gesture{tool:tool.into(),samples:samples.to_vec()},started,&result);
    assert!(result?);
    let replay=capture.finish(&editor).replay("quick-draw-test",standard())?;
    assert!(replay.quick_draw());
    assert!(replay.selection().is_empty());
    assert_eq!(replay.document(),editor.document());
    Ok(())
}

#[test]
fn construction_hover_and_diagonal_accept_then_snap_start()->Result<()>{
    let tool="phenix.geometry.construct.line";
    let mut e=Editor::new(Document::default(),standard())?;
    e.apply(tool,0,json!({"settings":{"snap_property":"off","lock_snaps":false}}))?;
    e.apply_gesture(tool,0,&gesture((20.,20.),(100.,100.)))?;
    let first=e.document().objects().last().unwrap().id;
    assert!(e.selection().contains(&first));
    // Inside the old rectangular frame, but far from the actual line,
    // handles, and pivot: this is an acceptance tap, not a translation.
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    let overlay=e.overlay("phenix.selection.select")?;
    assert!(overlay.iter().any(|p|matches!(p,Primitive::Path{stroke:Some(s),..} if (s.width-3.).abs()<1e-8)));
    // A six-pixel pen drift outside the selected guide is acceptance,
    // not the beginning of a new segment.
    let tap=gesture((30.,90.),(30.,90.));
    assert!(!e.apply_gesture("phenix.selection.select",0,&tap)?);
    assert!(e.selection().is_empty());
    let hover=e.hover_overlay(tool,Point::new(60.,60.))?;
    assert!(hover.iter().any(|p|matches!(p,Primitive::Path{stroke:Some(s),commands,..} if (s.width-2.5).abs()<1e-8 && commands.len()>=2)));
    assert!(!e.hover_overlay(tool,Point::new(102.,100.))?.is_empty());
    let p=e.preview(tool,&gesture((102.,100.),(170.,130.)))?;
    assert!(!p.groups.is_empty()||!p.paths.is_empty());
    e.apply_gesture(tool,0,&gesture((102.,100.),(170.,130.)))?;
    assert_eq!(e.document().objects().len(),6);
    let last=e.document().objects().last().unwrap();
    let start:Point=serde_json::from_value(last.payload["start"].clone())?;
    assert_eq!(last.transform.apply(start),Point::new(100.,100.));
    assert_ne!(last.geometry_bindings["start"],e.document().object(first).unwrap().geometry_bindings["end"]);
    Ok(())
}

#[test]
fn construction_tool_can_edit_reference_from_another_shape_provider()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let line="phenix.geometry.construct.line";
    let point="phenix.geometry.construct.point";
    e.apply(line,0,json!({"settings":{"snap_property":"off","lock_snaps":false}}))?;
    e.apply_gesture(line,0,&gesture((20.,20.),(100.,100.)))?;
    let id=e.document().objects().last().unwrap().id;
    // Switching tools leaves the old selection available for snapping,
    // but does not arm it for editing by the new tool.
    // Normal edits the committed guide, not the Point insertion tool.
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply("phenix.selection.select",0,json!({"context":"properties","object":id.to_string()}))?;
    assert!(e.selection().contains(&id));
    let g=gesture((100.,100.),(130.,90.));
    let p=e.preview("phenix.selection.select",&g)?;
    assert!(p.replace_overlay);
    e.apply_gesture("phenix.selection.select",0,&g)?;
    let o=e.document().object(id).unwrap();
    let end:Point=serde_json::from_value(o.payload["end"].clone())?;
    assert_eq!(o.transform.apply(end),Point::new(130.,90.));
    assert_eq!(e.document().objects().len(),3);
    Ok(())
}


#[test]
fn construction_context_menu_targets_editable_guides_across_tools()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let line="phenix.geometry.construct.line";
    let point=canvas_geometry::POINT_TOOL;
    e.apply(line,0,json!({"settings":{"snap_property":"off","lock_snaps":false}}))?;
    e.apply_gesture(line,0,&gesture((20.,20.),(100.,100.)))?;
    let line_id=e.document().objects().last().unwrap().id;
    e.apply_gesture(point,0,&gesture((200.,200.),(200.,200.)))?;
    let point_id=e.document().objects().last().unwrap().id;
    assert_ne!(line_id,point_id);
    // One Normal context menu handles every provider.
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    for (at,id) in [(Point::new(60.,60.),line_id),(Point::new(200.,200.),point_id)]{
        e.apply("phenix.selection.select",0,json!({"context":"clear"}))?;
        let menu=e.context_menu("phenix.selection.select",at)?.expect("guide context menu");
        let delete=menu.choices.iter().find(|c|c.label=="Delete").unwrap().input.clone();
        assert!(e.apply("phenix.selection.select",0,delete)?);
        assert!(e.document().object(id).is_none());
        assert!(e.undo());
        assert!(e.document().object(id).is_some());
    }
    // Ordinary painted geometry is not a construction reference.
    e.apply(canvas_geometry::TOOL,0,json!({"center":{"x":300.,"y":300.},"radius":20.}))?;
    assert!(e.context_menu(line,Point::new(320.,300.))?.is_none());
    Ok(())
}

#[test]
fn construction_unlocks_bindings_across_reference_providers()->Result<()>{
    use canvas_core::{FeatureCoordinate,GeometryAnchor};
    let mut doc=Document::default();
    let parent=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":0.,"y":0.},"end":{"x":90.,"y":0.}}))?;
    let child=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":60.,"y":0.},"end":{"x":60.,"y":80.}}))?;
    doc.bind_geometry(child,"start",GeometryAnchor{weak:false,object_id:parent,feature:FeatureCoordinate{feature:"segment".into(),coordinate:json!(2./3.)}})?;
    let mut e=Editor::new(doc,standard())?;
    let tool="phenix.selection.select";
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    let unlock=json!({"context":"detach-handle","object":child.to_string(),"handle":"start"});
    let menu=e.context_menu(tool,Point::new(60.,40.))?.expect("Normal context menu");
    let choice=menu.choices.iter().find(|c|c.label=="Detach start").expect("cross-provider detach");
    assert_eq!(choice.input,unlock);
    assert!(e.apply(tool,0,choice.input.clone())?);
    let detached=&e.document().object(child).unwrap().geometry_bindings["start"];
    assert_ne!(detached.object_id,parent);
    assert_eq!(e.document().object(detached.object_id).unwrap().type_id,"phenix.geometry.guide.point");
    assert_eq!(e.read(tool).resolve_geometry_anchor(detached)?,Some(Point::new(60.,0.)));
    assert!(e.undo());
    assert_eq!(e.document().object(child).unwrap().geometry_bindings["start"].object_id,parent);
    Ok(())
}

#[test]
fn construction_default_lock_binds_and_explicit_off_does_not()->Result<()>{
    for locked in [true,false]{
        let mut doc=Document::default();
        let parent=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":0.,"y":0.},"end":{"x":90.,"y":0.}}))?;
        let mut e=Editor::new(doc,standard())?;
        let tool="phenix.geometry.construct.line";
        if !locked{e.apply(tool,0,json!({"settings":{"lock_snaps":false}}))?;}
        e.apply_gesture(tool,0,&gesture((60.,1.),(60.,80.)))?;
        let child=e.document().objects().last().unwrap();
        assert_ne!(child.id,parent);
        let start=&child.geometry_bindings["start"];
        if locked{
            assert_eq!(start.object_id,parent);
            assert!((start.feature.coordinate.as_f64().unwrap()-2./3.).abs()<1e-10);
        }else{
            assert_ne!(start.object_id,parent);
            assert_eq!(e.document().object(start.object_id).unwrap().type_id,"phenix.geometry.guide.point");
        }
        assert_eq!(e.document().object(child.geometry_bindings["end"].object_id).unwrap().type_id,"phenix.geometry.guide.point");
    }
    Ok(())
}

#[test]
fn curve_bound_point_shows_locus_and_moves_all_attached_geometry()->Result<()>{
    use canvas_core::{FeatureCoordinate,GeometryAnchor};
    let mut doc=Document::default();
    let source=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":20.,"y":100.},"end":{"x":220.,"y":100.}}))?;
    let point=doc.insert(0,"phenix.geometry.guide.point",1,json!({"x":100.,"y":100.}))?;
    let child=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":100.,"y":100.},"end":{"x":170.,"y":160.}}))?;
    let binding=GeometryAnchor{weak:false,object_id:source,feature:FeatureCoordinate{feature:"segment".into(),coordinate:json!(0.4)}};
    let incidence=GeometryAnchor{weak:false,object_id:point,feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null}};
    doc.bind_geometry(point,"point",binding.clone())?;
    doc.bind_geometry(child,"start",incidence.clone())?;
    let mut e=Editor::new(doc,standard())?;
    let tool="phenix.selection.select";
    e.apply(tool,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply(tool,0,json!({"context":"properties","object":point.to_string()}))?;
    let overlay=e.overlay(tool)?;
    assert!(overlay.iter().any(|p|matches!(p,Primitive::OverlayLabel{text,..} if text=="Move along guide")));
    assert!(overlay.iter().any(|p|matches!(p,Primitive::Path{commands,stroke:Some(s),..} if s.color==canvas_core::Color(148,77,32)&&s.width==2.5&&commands.first()==Some(&PathCommand::Move(Point::new(20.,100.)))&&commands.last()==Some(&PathCommand::Line(Point::new(220.,100.))))));
    assert!(overlay.iter().any(|p|matches!(p,Primitive::Path{commands,fill:None,..}
        if commands.contains(&PathCommand::Line(Point::new(81.,100.)))&&commands.contains(&PathCommand::Line(Point::new(119.,100.))))));
    let before=e.document().clone();
    let drag=gesture((100.,100.),(150.,125.));
    let preview=e.preview(tool,&drag)?;
    assert!(preview.hidden_objects.contains(&point)&&preview.hidden_objects.contains(&child));
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(tool,0,&drag)?);
    let at=|id,key:&str|->Result<Point>{
        let o=e.document().object(id).ok_or("missing geometry")?;
        let p=if key=="point"{(*o.payload).clone()}else{o.payload[key].clone()};
        Ok(o.transform.apply(serde_json::from_value(p)?))
    };
    assert_eq!(at(point,"point")?,Point::new(150.,100.));
    assert_eq!(at(child,"start")?,Point::new(150.,100.));
    assert_eq!(e.document().object(child).unwrap().geometry_bindings["start"],incidence);
    let next=&e.document().object(point).unwrap().geometry_bindings["point"];
    assert_eq!(next.object_id,binding.object_id);
    assert_eq!(next.feature.feature,binding.feature.feature);
    assert!(e.undo());
    assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn shared_point_edit_from_either_guide_preserves_incidence_and_history()->Result<()>{
    use canvas_core::{GeometryAnchor,FeatureCoordinate};
    let mut doc=Document::default();
    let point=doc.insert(0,"phenix.geometry.guide.point",1,json!({"x":100.,"y":100.}))?;
    let ends=|ax:f64,ay:f64,bx:f64,by:f64|json!({"start":{"x":ax,"y":ay},"end":{"x":bx,"y":by}});
    let a=doc.insert(0,"phenix.geometry.guide.line",1,ends(20.,100.,100.,100.))?;
    let b=doc.insert(0,"phenix.geometry.guide.line",1,ends(100.,100.,180.,180.))?;
    let anchor=GeometryAnchor{weak:false,object_id:point,feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null}};
    doc.bind_geometry(a,"end",anchor.clone())?;
    doc.bind_geometry(b,"start",anchor.clone())?;
    let mut e=Editor::new(doc,standard())?;
    let tool="phenix.selection.select";
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    let at=|doc:&Document,id:u64,handle:&str|->Result<Point>{
        let o=doc.object(id).unwrap();
        let p:Point=serde_json::from_value(if handle=="point"{(*o.payload).clone()}else{o.payload[handle].clone()})?;
        Ok(o.transform.apply(p))
    };
    for (selected,from,to) in [(a,(100.,100.),(112.,85.)),(b,(112.,85.),(130.,110.))]{
        e.apply(tool,0,json!({"context":"properties","object":selected.to_string()}))?;
        let before=e.document().clone();
        let g=gesture(from,to);
        let preview=e.preview(tool,&g)?;
        assert!(preview.hidden_objects.contains(&point));
        assert!(preview.hidden_objects.contains(&a));
        assert!(preview.hidden_objects.contains(&b));
        assert_eq!(e.document(),&before);
        assert!(e.apply_gesture(tool,0,&g)?);
        let p=Point::new(to.0,to.1);
        assert_eq!(at(e.document(),point,"point")?,p);
        assert_eq!(at(e.document(),a,"end")?,p);
        assert_eq!(at(e.document(),b,"start")?,p);
        assert_eq!(e.document().object(a).unwrap().geometry_bindings["end"],anchor);
        assert_eq!(e.document().object(b).unwrap().geometry_bindings["start"],anchor);
        let after=e.document().clone();
        assert!(e.undo());assert_eq!(e.document(),&before);
        assert!(e.redo());assert_eq!(e.document(),&after);
    }
    Ok(())
}

#[test]
fn snapping_to_bound_reference_endpoint_reuses_point_identity()->Result<()>{
    use canvas_core::{GeometryAnchor,FeatureCoordinate};
    let mut doc=Document::default();
    let point=doc.insert(0,"phenix.geometry.guide.point",1,json!({"x":100.,"y":100.}))?;
    let guide=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":20.,"y":100.},"end":{"x":100.,"y":100.}}))?;
    let target=GeometryAnchor{weak:false,object_id:point,feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null}};
    doc.bind_geometry(guide,"end",target.clone())?;
    let mut e=Editor::new(doc,standard())?;
    let tool="phenix.geometry.construct.line";
    e.apply(tool,0,json!({"settings":{"snap_property":"off","lock_snaps":true}}))?;
    let captured=e.read(tool).snap_match(Point::new(100.,100.),5.)?.unwrap().target.unwrap();
    assert!(captured.object_id==guide||captured.object_id==point);
    assert!(e.apply_gesture(tool,0,&gesture((100.,100.),(170.,145.)))?);
    let child=e.document().objects().last().unwrap();
    assert_eq!(child.geometry_bindings["start"],target);
    assert_ne!(child.id,guide);
    Ok(())
}

#[test]
fn construction_creates_and_reuses_free_defining_points()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let tool="phenix.geometry.construct.line";
    e.apply(tool,0,json!({"settings":{"snap_property":"off","lock_snaps":true}}))?;
    assert!(e.apply_gesture(tool,0,&gesture((20.,30.),(100.,100.)))?);
    let first=e.document().objects().last().unwrap().clone();
    assert_eq!(e.document().objects().len(),3);
    let a=first.geometry_bindings["start"].object_id;
    let b=first.geometry_bindings["end"].object_id;
    assert_ne!(a,b);
    assert_eq!(e.document().object(a).unwrap().type_id,"phenix.geometry.guide.point");
    assert_eq!(e.document().object(b).unwrap().type_id,"phenix.geometry.guide.point");
    // Accept the pending first segment before starting a new one at its endpoint.
    let before=e.document().clone();
    assert!(!e.apply_gesture(tool,0,&gesture((300.,300.),(300.,300.)))?);
    assert!(e.selection().is_empty());
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(tool,0,&gesture((100.,100.),(180.,40.)))?);
    let second=e.document().objects().last().unwrap().clone();
    assert_eq!(second.geometry_bindings["start"].object_id,b);
    let c=second.geometry_bindings["end"].object_id;
    assert_ne!(c,a);assert_ne!(c,b);
    assert_eq!(e.document().objects().len(),5);
    assert!(e.undo());
    // Undo restores content, but allocated identities are never recycled.
    assert_eq!(e.document().objects(),before.objects());
    assert_eq!(e.document().layers(),before.layers());
    let restored=serde_json::to_value(e.document())?;
    let original=serde_json::to_value(&before)?;
    assert!(restored["next_id"].as_u64().unwrap()>original["next_id"].as_u64().unwrap());
    assert!(e.redo());
    assert_eq!(e.document().objects().len(),5);
    Ok(())
}

#[test]
fn unlock_shared_defining_point_splits_incidence_without_losing_position()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let tool="phenix.geometry.construct.line";
    e.apply(tool,0,json!({"settings":{"snap_property":"off","lock_snaps":true}}))?;
    assert!(e.apply_gesture(tool,0,&gesture((20.,30.),(100.,100.)))?);
    let first=e.document().objects().last().unwrap().id;
    let shared=e.document().object(first).unwrap().geometry_bindings["end"].clone();
    assert!(!e.apply_gesture(tool,0,&gesture((300.,300.),(300.,300.)))?);
    assert!(e.selection().is_empty());
    assert!(e.apply_gesture(tool,0,&gesture((100.,100.),(180.,40.)))?);
    let second=e.document().objects().last().unwrap().id;
    let before=e.document().clone();
    assert_eq!(before.object(second).unwrap().geometry_bindings["start"],shared);
    assert!(e.apply("phenix.selection.select",0,json!({"context":"detach-handle","object":second.to_string(),"handle":"start"}))?);
    let detached=e.document().object(second).unwrap().geometry_bindings["start"].clone();
    assert_ne!(detached.object_id,shared.object_id);
    assert_eq!(e.read(tool).resolve_geometry_anchor(&detached)?,e.read(tool).resolve_geometry_anchor(&shared)?);
    assert_eq!(e.document().object(first).unwrap().geometry_bindings["end"],shared);
    assert!(e.undo());
    // Undo restores content, but allocated identities are never recycled.
    assert_eq!(e.document().objects(),before.objects());
    assert_eq!(e.document().layers(),before.layers());
    let restored=serde_json::to_value(e.document())?;
    let original=serde_json::to_value(&before)?;
    assert!(restored["next_id"].as_u64().unwrap()>original["next_id"].as_u64().unwrap());
    Ok(())
}

#[test]
fn exact_path_ink_follows_source_and_can_be_deleted_independently()->Result<()>{
    let mut doc=Document::default();
    let source=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":20.,"y":30.},"end":{"x":100.,"y":30.}}))?;
    let ink=doc.insert(0,canvas_ink::FINELINER_PATH_TYPE,1,serde_json::to_value(canvas_ink::FinelinerPath::default())?)?;
    doc.bind_path_source(ink,source)?;
    assert!(doc.bind_path_source(source,ink).is_err());
    let mut e=Editor::new(doc,standard())?;
    let tool="phenix.selection.select";
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply(tool,0,json!({"context":"properties","object":source.to_string()}))?;
    assert!(e.apply_gesture(tool,0,&gesture((100.,30.),(130.,70.)))?);
    let visual:canvas_ink::FinelinerPath=serde_json::from_value((*e.document().object(ink).unwrap().payload).clone())?;
    assert_eq!(visual.paths,vec![vec![canvas_core::PathCommand::Move(Point::new(20.,30.)),canvas_core::PathCommand::Line(Point::new(130.,70.))]]);
    assert_eq!(visual.width,1.5);
    assert_eq!(e.document().object(ink).unwrap().path_source,Some(source));
    let before=e.document().clone();
    let mut removed=before.clone();
    removed.remove(ink)?;
    assert!(removed.object(source).is_some());
    let mut removed_source=before.clone();
    removed_source.remove(source)?;
    assert!(removed_source.object(ink).is_none());
    assert!(e.undo());
    assert!(e.redo());
    assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn quick_circle_owns_appearance_and_has_a_linked_construction_definition()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let quick=canvas_geometry::TOOL;
    let guide="phenix.selection.select";
    e.apply(quick,0,json!({"settings":{"color":[120,40,20],"width":1.5}}))?;
    assert!(e.apply_gesture(quick,0,&gesture((100.,100.),(140.,100.)))?);
    assert_eq!(e.document().objects().len(),2);
    let visual=e.document().objects().last().unwrap().clone();
    assert_eq!(visual.type_id,canvas_geometry::TYPE);
    let source=visual.path_source.unwrap();
    assert_eq!(e.document().object(source).unwrap().type_id,"phenix.geometry.guide.circle");
    assert_eq!(e.render()?.groups.iter().filter(|(_,p,_)|!p.is_empty()).count(),1);
    assert!(e.apply_gesture(quick,0,&gesture((140.,100.),(160.,100.)))?);
    assert_eq!(e.document().object(source).unwrap().payload["radius"],json!(60.));
    e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply(guide,0,json!({"context":"properties","object":source.to_string()}))?;
    let before=e.document().clone();
    let g=gesture((160.,100.),(180.,100.));
    let preview=e.preview(guide,&g)?;
    assert!(preview.hidden_objects.contains(&visual.id));
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(guide,0,&g)?);
    let updated=e.document().object(visual.id).unwrap();
    assert_eq!(updated.payload["radius"],json!(80.));
    assert_eq!(updated.outline,visual.outline);
    assert!(e.undo());assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn shared_geometry_transform_plan_moves_each_identity_once()->Result<()>{
    use canvas_core::{GeometryAnchor,FeatureCoordinate,Transform};
    use std::collections::BTreeSet;
    let mut doc=Document::default();
    let point=doc.insert(0,"phenix.geometry.guide.point",1,json!({"x":100.,"y":100.}))?;
    let ends=|ax:f64,ay:f64,bx:f64,by:f64|json!({"start":{"x":ax,"y":ay},"end":{"x":bx,"y":by}});
    let a=doc.insert(0,"phenix.geometry.guide.line",1,ends(20.,100.,100.,100.))?;
    let b=doc.insert(0,"phenix.geometry.guide.line",1,ends(100.,100.,180.,180.))?;
    let target=GeometryAnchor{weak:false,object_id:point,feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null}};
    doc.bind_geometry(a,"end",target.clone())?;
    doc.bind_geometry(b,"start",target)?;
    let source=doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":{"x":300.,"y":200.},"radius":40.}))?;
    let visual=doc.insert(0,canvas_geometry::TYPE,1,json!({"center":{"x":300.,"y":200.},"radius":40.}))?;
    doc.bind_path_source(visual,source)?;
    let e=Editor::new(doc,standard())?;
    let change=Transform::translation(Point::new(25.,15.));
    let ids=BTreeSet::from([a,b,point,source,visual]);
    let plan=canvas_core::geometry_transform_plan(&e.read("phenix.selection.select"),&ids,change)?;
    assert_eq!(plan.len(),4);
    for id in [point,a,b,source]{assert_eq!(plan[&id],change);}
    assert!(!plan.contains_key(&visual));
    let single=canvas_core::geometry_transform_plan(&e.read("phenix.selection.select"),&BTreeSet::from([visual]),change)?;
    assert_eq!(single.len(),1);
    assert_eq!(single[&source],change);
    Ok(())
}

#[test]
fn linked_rectangle_keeps_shape_style_and_tracks_reference_edits()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let quick="phenix.geometry.rectangle-tool";
    e.apply(quick,0,json!({"settings":{"color":[120,40,20],"width":1.5}}))?;
    assert!(e.apply_gesture(quick,0,&gesture((100.,100.),(200.,160.)))?);
    let visual=e.document().objects().last().unwrap().clone();
    let source=visual.path_source.unwrap();
    assert_eq!(visual.type_id,"phenix.geometry.rectangle");
    assert_eq!(e.document().object(source).unwrap().type_id,"phenix.geometry.guide.rectangle");
    assert_eq!(e.render()?.groups.iter().filter(|(_,p,_)|!p.is_empty()).count(),1);
    let before=e.document().clone();
    let edit=canvas_core::Adjustment{id:source,transform:visual.transform,payload:Some(json!({"start":{"x":100.,"y":100.},"end":{"x":230.,"y":180.}}))};
    let guide="phenix.selection.select";
    let preview=canvas_core::preview_adjustment(&e.read(guide),&edit)?;
    assert!(preview.hidden_objects.contains(&visual.id));
    assert_eq!(e.document(),&before);
    e.apply(guide,0,json!({"context":"adjust","ids":[source],"edit":edit}))?;
    let updated=e.document().object(visual.id).unwrap();
    assert_eq!(updated.payload,e.document().object(source).unwrap().payload);
    assert_eq!(updated.payload["end"],json!({"x":230.,"y":180.}));
    assert_eq!(updated.outline,visual.outline);
    assert!(e.undo());
    assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn rounded_quick_shapes_follow_reference_edits_without_losing_style()->Result<()>{
    for (quick,_guide,source_type,handle) in [
        ("phenix.geometry.ellipse-tool","phenix.geometry.construct.ellipse","phenix.geometry.guide.ellipse","first"),
        ("phenix.geometry.oval-tool","phenix.geometry.construct.oval","phenix.geometry.guide.oval","length"),
    ]{
        let mut e=Editor::new(Document::default(),standard())?;
        e.apply(quick,0,json!({"settings":{"color":[120,40,20],"width":1.5}}))?;
        assert!(e.apply_gesture(quick,0,&gesture((100.,100.),(200.,160.)))?);
        let visual=e.document().objects().last().unwrap().clone();
        let source=visual.path_source.unwrap();
        assert_eq!(e.document().object(source).unwrap().type_id,source_type);
        assert_eq!(e.render()?.groups.iter().filter(|(_,p,_)|!p.is_empty()).count(),1);
        let before=e.document().clone();
        let guide="phenix.selection.select";
        e.apply("phenix.selection.select",0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
        e.apply(guide,0,json!({"context":"properties","object":source.to_string()}))?;
        let (edit,_)=canvas_core::adjustment_with_feedback(&e.read(guide),Point::new(200.,130.),Point::new(230.,130.),None)?.unwrap();
        assert_eq!(edit.id,source,"{handle}");
        let preview=canvas_core::preview_adjustment(&e.read(guide),&edit)?;
        assert!(preview.hidden_objects.contains(&visual.id));
        assert_eq!(e.document(),&before);
        e.apply(guide,0,json!({"context":"adjust","ids":[source],"edit":edit}))?;
        let updated=e.document().object(visual.id).unwrap();
        assert_eq!(updated.payload,e.document().object(source).unwrap().payload);
        assert_ne!(updated.payload,visual.payload);
        assert_eq!(updated.outline,visual.outline);
        assert!(e.undo());
        assert_eq!(e.document(),&before);
    }
    Ok(())
}

#[test]
fn quick_line_materializes_endpoints_and_moves_appearance_with_reference()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let quick="phenix.geometry.line-tool";
    assert!(e.apply_gesture(quick,0,&gesture((20.,20.),(100.,20.)))?);
    let visual=e.document().objects().last().unwrap().clone();
    let source=visual.path_source.unwrap();
    let guide=e.document().object(source).unwrap();
    assert_eq!(guide.type_id,"phenix.geometry.guide.line");
    assert_eq!(guide.geometry_bindings.len(),2);
    assert_eq!(e.document().objects().len(),4);
    assert_eq!(e.render()?.groups.iter().filter(|(_,p,_)|!p.is_empty()).count(),1);
    let endpoint=guide.geometry_bindings["end"].object_id;
    let before=e.document().clone();
    assert!(e.apply_gesture(quick,0,&gesture((100.,20.),(130.,50.)))?);
    assert_eq!(e.document().object(visual.id).unwrap().payload["end"],json!({"x":130.,"y":50.}));
    assert_eq!(e.document().object(source).unwrap().payload,e.document().object(visual.id).unwrap().payload);
    assert_eq!(e.document().object(source).unwrap().geometry_bindings["end"].object_id,endpoint);
    assert!(e.undo());
    assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn linked_shapes_use_one_snap_curve_and_exclude_their_own_definition()->Result<()>{
    use std::collections::BTreeSet;
    let mut e=Editor::new(Document::default(),standard())?;
    let tool="phenix.geometry.line-tool";
    assert!(e.apply_gesture(tool,0,&gesture((20.,20.),(100.,20.)))?);
    let visual=e.document().objects().last().unwrap().id;
    let source=e.document().object(visual).unwrap().path_source.unwrap();
    let read=e.read(tool);
    let near=Point::new(60.,21.);
    assert_eq!(read.nearby_tangents(near,5.,|_|true)?.len(),1);
    let target=read.snap_match(near,5.)?.unwrap().target.unwrap();
    assert_eq!(target.object_id,source);
    for id in [visual,source]{
        let excluded=BTreeSet::from([id]);
        assert!(read.snap_hit_excluding(near,5.,&excluded)?.is_none());
        assert!(read.snap_hit_excluding(Point::new(100.,20.),5.,&excluded)?.is_none());
    }
    Ok(())
}

#[test]
fn copying_linked_geometry_preserves_dependencies_without_selecting_them()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let tool="phenix.geometry.line-tool";
    assert!(e.apply_gesture(tool,0,&gesture((20.,20.),(100.,20.)))?);
    let visual=e.document().objects().last().unwrap().id;
    let source=e.document().object(visual).unwrap().path_source.unwrap();
    let original=e.document().object(source).unwrap().geometry_bindings.clone();
    let select="phenix.selection.select";
    e.apply(select,0,json!({"context":"duplicate","ids":[visual]}))?;
    assert_eq!(e.document().objects().len(),8);
    assert_eq!(e.selection().len(),1);
    let duplicate=*e.selection().iter().next().unwrap();
    let copy=e.document().object(duplicate).unwrap();
    assert_eq!(copy.type_id,"phenix.geometry.line");
    let new_source=copy.path_source.unwrap();
    assert_ne!(new_source,source);
    let new=e.document().object(new_source).unwrap();
    assert_eq!(new.geometry_bindings.len(),2);
    for (key,binding) in &new.geometry_bindings{
        assert_ne!(binding.object_id,original[key].object_id);
        assert!(e.document().object(binding.object_id).is_some());
    }
    assert_eq!(e.render()?.groups.iter().filter(|(_,p,_)|!p.is_empty()).count(),2);
    assert!(e.undo());
    assert_eq!(e.document().objects().len(),4);
    // Copying both the source and appearance must still traverse source dependencies.
    e.apply(select,0,json!({"context":"duplicate","ids":[source,visual]}))?;
    assert_eq!(e.document().objects().len(),8);
    assert_eq!(e.selection().len(),2);
    Ok(())
}

#[test]
fn cutting_construction_source_preserves_removed_linked_artwork()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let quick="phenix.geometry.rectangle-tool";
    assert!(e.apply_gesture(quick,0,&gesture((100.,100.),(200.,160.)))?);
    let visual=e.document().objects().last().unwrap().id;
    let source=e.document().object(visual).unwrap().path_source.unwrap();
    let select="phenix.selection.select";
    assert!(e.apply(select,0,json!({"context":"cut","ids":[source]}))?);
    assert!(e.document().objects().is_empty());
    assert!(e.apply(select,0,json!({"context":"paste","at":{"x":300.,"y":300.}}))?);
    assert_eq!(e.document().objects().len(),2);
    let restored=e.document().objects().last().unwrap();
    assert_eq!(restored.type_id,"phenix.geometry.rectangle");
    assert!(e.document().object(restored.path_source.unwrap()).is_some());
    assert_eq!(e.render()?.groups.iter().filter(|(_,p,_)|!p.is_empty()).count(),1);
    Ok(())
}

#[test]
fn remembered_selection_scope_controls_tap_region_and_select_all()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    assert!(e.apply_gesture("phenix.geometry.line-tool",0,&gesture((20.,20.),(100.,20.)))?);
    let visual=e.document().objects().last().unwrap().id;
    let select="phenix.selection.select";
    e.apply(select,0,json!({"context":"all"}))?;
    assert_eq!(e.selection(),&std::collections::BTreeSet::from([visual]));
    let region=json!({"region":[{"x":0.,"y":0.},{"x":150.,"y":0.},{"x":150.,"y":60.},{"x":0.,"y":60.}]});
    e.apply(select,0,region.clone())?;
    assert_eq!(e.selection(),&std::collections::BTreeSet::from([visual]));
    e.apply(select,0,json!({"settings":{"scope":"construction"}}))?;
    assert!(e.selection().is_empty());
    e.apply(select,0,region.clone())?;
    assert_eq!(e.selection().len(),3);
    assert!(!e.selection().contains(&visual));
    e.apply(select,0,json!({"context":"clear"}))?;
    e.apply(select,0,json!({"start":{"x":60.,"y":20.},"end":{"x":60.,"y":20.}}))?;
    assert_eq!(e.selection().len(),1);
    assert!(!e.selection().contains(&visual));
    assert_eq!(e.parameter_panel(select)?.unwrap().values["scope"],json!("construction"));
    e.apply(select,0,json!({"settings":{"scope":"both"}}))?;
    e.apply(select,0,json!({"context":"all"}))?;
    assert_eq!(e.selection().len(),4);
    e.apply(select,0,region)?;
    assert_eq!(e.selection().len(),4);
    Ok(())
}

#[test]
fn linked_geometry_deletion_keeps_shared_definitions_and_detaches_removed_anchors()->Result<()>{
    use canvas_core::{GeometryAnchor,FeatureCoordinate};
    let mut doc=Document::default();
    let point=doc.insert(0,"phenix.geometry.guide.point",1,json!({"x":20.,"y":20.}))?;
    let ends=json!({"start":{"x":20.,"y":20.},"end":{"x":100.,"y":20.}});
    let guide=doc.insert(0,"phenix.geometry.guide.line",1,ends.clone())?;
    doc.bind_geometry(guide,"start",GeometryAnchor{weak:false,object_id:point,feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null}})?;
    let a=doc.insert(0,"phenix.geometry.line",1,ends.clone())?;
    let b=doc.insert(0,"phenix.geometry.line",1,ends)?;
    doc.bind_path_source(a,guide)?;
    doc.bind_path_source(b,guide)?;
    let mut e=Editor::new(doc,standard())?;
    let select="phenix.selection.select";
    let before=e.document().clone();
    e.apply(select,0,json!({"context":"delete","ids":[a]}))?;
    assert!(e.document().object(a).is_none());
    assert!(e.document().object(guide).is_some());
    assert!(e.document().object(b).is_some());
    assert!(e.document().object(point).is_some());
    assert!(e.undo());assert_eq!(e.document(),&before);
    e.apply(select,0,json!({"context":"delete","ids":[point]}))?;
    assert!(e.document().object(guide).unwrap().geometry_bindings.is_empty());
    assert_eq!(e.document().object(guide).unwrap().payload,before.object(guide).unwrap().payload);
    assert!(e.document().object(a).is_some()&&e.document().object(b).is_some());
    assert!(e.undo());assert_eq!(e.document(),&before);
    e.apply(select,0,json!({"context":"delete","ids":[guide]}))?;
    assert_eq!(e.document().objects().len(),1);
    assert!(e.document().object(point).is_some());
    assert!(e.undo());assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn linked_translation_alignment_excludes_its_definition_and_points()->Result<()>{
    use std::collections::BTreeSet;
    let mut e=Editor::new(Document::default(),standard())?;
    let tool="phenix.geometry.line-tool";
    assert!(e.apply_gesture(tool,0,&gesture((20.,20.),(100.,20.)))?);
    let visual=e.document().objects().last().unwrap().id;
    let source=e.document().object(visual).unwrap().path_source.unwrap();
    let select="phenix.selection.select";
    e.apply(select,0,json!({"settings":{"alignment_distance":8.}}))?;
    let raw=Point::new(4.,4.);
    for id in [visual,source]{
        let aligned=e.read(select).translation_alignment(&BTreeSet::from([id]),raw)?;
        assert_eq!(aligned.delta,raw);
        assert!(aligned.guides.is_empty());
    }
    // A standalone reference is eligible even when it has no painted paths.
    e.apply("phenix.geometry.construct.line",0,json!({"start":{"x":120.,"y":50.},"end":{"x":200.,"y":50.}}))?;
    let raw=Point::new(70.,26.);
    let from_visual=e.read(select).translation_alignment(&BTreeSet::from([visual]),raw)?;
    let from_source=e.read(select).translation_alignment(&BTreeSet::from([source]),raw)?;
    assert_eq!(from_visual.delta,from_source.delta);
    assert!((from_visual.delta.y-30.).abs()<1e-8);
    assert!(!from_visual.guides.is_empty());
    Ok(())
}

#[test]
fn copying_standalone_construction_preserves_defining_points_and_paste_origin()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let tool="phenix.geometry.construct.line";
    assert!(e.apply_gesture(tool,0,&gesture((20.,20.),(100.,20.)))?);
    let source=e.document().objects().last().unwrap().id;
    let original=e.document().object(source).unwrap().geometry_bindings.clone();
    assert_eq!(original.len(),2);
    assert_eq!(e.document().objects().len(),3);
    let select="phenix.selection.select";
    e.apply(select,0,json!({"context":"copy","ids":[source]}))?;
    assert_eq!(e.clipboard().unwrap().origin(),Point::new(60.,20.));
    assert!(e.apply(select,0,json!({"context":"paste","at":{"x":300.,"y":200.}}))?);
    assert_eq!(e.document().objects().len(),6);
    assert_eq!(e.selection().len(),1);
    let new=e.document().object(*e.selection().iter().next().unwrap()).unwrap();
    assert_eq!(new.type_id,"phenix.geometry.guide.line");
    assert_eq!(new.geometry_bindings.len(),2);
    for (key,x) in [("start",260.),("end",340.)]{
        let binding=&new.geometry_bindings[key];
        assert_ne!(binding.object_id,original[key].object_id);
        let point=e.read(select).resolve_geometry_anchor(binding)?.unwrap();
        assert!((point.x-x).abs()<1e-8&&(point.y-200.).abs()<1e-8);
    }
    assert!(e.render()?.groups.iter().all(|(_,p,_)|p.is_empty()));
    assert!(e.undo());
    assert_eq!(e.document().objects().len(),3);
    Ok(())
}

#[test]
fn sparse_fast_oval_trace_follows_cap_and_not_the_pointer_chord()->Result<()>{
    use canvas_core::PointerSample;
    let mut e=Editor::new(Document::default(),standard())?;
    // Horizontal stadium: right semicircle centered at (450,150), r=50.
    e.apply("phenix.geometry.construct.oval",0,json!({"start":{"x":100.,"y":100.},"end":{"x":500.,"y":200.}}))?;
    let tool=canvas_ink::FINELINER;
    let mut reference=None;
    for reversible in [true,false]{
        e.apply(tool,0,json!({"settings":{"follow_guides":true,"reversible_guides":reversible,"snap_property":"off"}}))?;
        for duration in [1.,1000.]{
            let mut first=PointerSample::new(Point::new(450.,100.),1.);
            let mut last=PointerSample::new(Point::new(450.,200.),1.);
            first.time_ms=Some(0.);last.time_ms=Some(duration);
            let input=[first,last];
            let preview=e.preview(tool,&input)?;
            assert!(!preview.paths.is_empty()||preview.groups.iter().any(|(_,p)|!p.is_empty()));
            assert!(e.apply_gesture(tool,0,&input)?);
            let stroke=e.document().objects().last().unwrap();
            let samples:Vec<PointerSample>=serde_json::from_value(stroke.payload["samples"].clone())?;
            assert!(samples.len()>40);
            let points:Vec<_>=samples.iter().map(|s|s.position).collect();
            for p in &points{
                assert!(p.x>=450.-1e-5,"trace jumped to the other side: {p:?}");
                assert!(((p.x-450.).hypot(p.y-150.)-50.).abs()<1e-5);
            }
            assert!(points.iter().any(|p|p.x>499.9),"missing semicircle extremum");
            for w in points.windows(2){
                let mid=Point::new((w[0].x+w[1].x)/2.,(w[0].y+w[1].y)/2.);
                assert!((50.-(mid.x-450.).hypot(mid.y-150.))<=0.05+1e-8);
                assert!((w[1].x-w[0].x).hypot(w[1].y-w[0].y)<=2.+1e-8);
            }
            if let Some(expected)=&reference{assert_eq!(&points,expected);}else{reference=Some(points);}
            assert_eq!(samples.last().unwrap().time_ms,Some(duration));
            assert!(e.undo());
        }
    }
    Ok(())
}

#[test]
fn persistent_intersection_point_follows_parents_and_recovers_lost_branch()->Result<()>{
    let mut e=Editor::new(Document::default(),standard())?;
    let line="phenix.geometry.construct.line";
    let point=canvas_geometry::POINT_TOOL;
    let select="phenix.selection.select";
    e.apply(line,0,json!({"settings":{"snap_property":"off","lock_snaps":true}}))?;
    assert!(e.apply_gesture(line,0,&gesture((20.,100.),(220.,100.)))?);
    let first=e.document().objects().last().unwrap().id;
    let endpoint=e.document().object(first).unwrap().geometry_bindings["end"].object_id;
    e.apply(line,0,json!({"construction":{"kind":"cancel"}}))?;
    assert!(e.apply_gesture(line,0,&gesture((120.,20.),(120.,180.)))?);
    let second=e.document().objects().last().unwrap().id;
    assert!(e.apply_gesture(point,0,&gesture((121.,101.),(121.,101.)))?);
    let id=e.document().objects().last().unwrap().id;
    let relation=e.document().object(id).unwrap().intersection.clone().ok_or("point was not persistently bound")?;
    assert_eq!(relation.curves.iter().map(|a|a.object_id).collect::<std::collections::BTreeSet<_>>(),std::collections::BTreeSet::from([first,second]));
    let at=|e:&Editor,id:u64|->Result<Point>{
        let o=e.document().object(id).ok_or("missing point")?;
        Ok(o.transform.apply(serde_json::from_value((*o.payload).clone())?))
    };
    let close=|a:Point,b:Point|(a.x-b.x).hypot(a.y-b.y)<1e-5;
    assert!(close(at(&e,id)?,Point::new(120.,100.)));
    e.apply(select,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply(select,0,json!({"context":"clear"}))?;
    e.apply_gesture(select,0,&gesture((220.,100.),(220.,100.)))?;
    assert!(e.selection().contains(&endpoint));
    let before=e.document().clone();
    let drag=gesture((220.,100.),(220.,140.));
    let preview=e.preview(select,&drag)?;
    assert!(preview.hidden_objects.contains(&id)||preview.object_transforms.contains_key(&id));
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(select,0,&drag)?);
    assert!(close(at(&e,id)?,Point::new(120.,120.)));
    let after=e.document().clone();
    assert!(e.undo());assert_eq!(e.document(),&before);
    assert!(e.redo());assert_eq!(e.document(),&after);
    e.apply_gesture(select,0,&gesture((220.,140.),(220.,140.)))?;
    let lost=gesture((220.,140.),(80.,140.));
    let preview=e.preview(select,&lost)?;
    assert!(preview.hidden_objects.contains(&id));
    assert_eq!(e.document(),&after);
    assert!(e.apply_gesture(select,0,&lost)?);
    let unavailable=e.document().clone();
    assert!(e.document().object(id).unwrap().geometry_unavailable);
    assert!(e.document().object(id).unwrap().intersection.is_some());
    assert!(e.visible_objects().all(|o|o.id!=id));
    assert!(e.document().editable_object(id).is_none());
    assert!(e.undo());
    assert_eq!(e.document(),&after);
    assert!(e.redo());
    assert_eq!(e.document(),&unavailable);

    // Reopen while the crossing is missing. Its identity and oriented
    // branch must survive serialization, not just the in-memory history.
    let path=std::env::temp_dir().join(format!("canvas-unavailable-intersection-{}.canvas",std::process::id()));
    let _=std::fs::remove_file(&path);
    Notebook::create_with_document(&path,Default::default(),&unavailable)?;
    let saved=Notebook::open(&path)?.active_page()?.document;
    std::fs::remove_file(&path)?;
    assert_eq!(saved,unavailable);
    let mut reopened=Editor::new(saved,standard())?;
    assert!(reopened.visible_objects().all(|o|o.id!=id));
    assert!(reopened.document().editable_object(id).is_none());
    assert_eq!(reopened.document().object(id).unwrap().intersection,unavailable.object(id).unwrap().intersection);
    reopened.apply(select,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    reopened.apply_gesture(select,0,&gesture((80.,140.),(80.,140.)))?;
    assert!(reopened.selection().contains(&endpoint));
    assert!(reopened.apply_gesture(select,0,&gesture((80.,140.),(220.,140.)))?);
    assert!(!reopened.document().object(id).unwrap().geometry_unavailable);
    assert!(close(at(&reopened,id)?,Point::new(120.,120.)));
    assert_eq!(reopened.document().object(id).unwrap().intersection.as_ref().unwrap().orientation,relation.orientation);
    assert!(reopened.undo());
    assert_eq!(reopened.document(),&unavailable);

    // Explicit fragment duplication is lossless even for a retained
    // unavailable definition. It stays invisible until its remapped
    // parents cross again; the original must remain unaffected.
    let mut copied=Editor::new(unavailable.clone(),standard())?;
    copied.apply(select,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    assert!(copied.apply(select,0,json!({"context":"duplicate","ids":[id]}))?);
    let copy=copied.document().objects().iter().find(|o|o.id!=id&&o.intersection.is_some()).ok_or("missing copied intersection")?.id;
    let copy_object=copied.document().object(copy).unwrap();
    assert!(copy_object.geometry_unavailable);
    assert!(copied.selection().is_empty());
    assert!(copied.visible_objects().all(|o|o.id!=id&&o.id!=copy));
    let copied_first=copy_object.intersection.as_ref().unwrap().curves.iter().find_map(|a|{
        let o=copied.document().object(a.object_id)?;
        let end=o.geometry_bindings.get("end")?.object_id;
        let p=at(&copied,end).ok()?;
        close(p,Point::new(100.,160.)).then_some((o.id,end))
    }).ok_or("missing remapped endpoint")?;
    assert_ne!(copied_first.0,first);
    assert_ne!(copied_first.1,endpoint);
    copied.apply_gesture(select,0,&gesture((100.,160.),(100.,160.)))?;
    assert!(copied.selection().contains(&copied_first.1));
    assert!(copied.apply_gesture(select,0,&gesture((100.,160.),(240.,160.)))?);
    assert!(!copied.document().object(copy).unwrap().geometry_unavailable);
    assert!(copied.document().object(id).unwrap().geometry_unavailable);
    assert!(close(at(&copied,copy)?,Point::new(140.,140.)));

    e.apply(select,0,json!({"context":"clear"}))?;
    e.apply_gesture(select,0,&gesture((80.,140.),(80.,140.)))?;
    assert!(e.apply_gesture(select,0,&gesture((80.,140.),(220.,140.)))?);
    assert!(!e.document().object(id).unwrap().geometry_unavailable);
    assert!(close(at(&e,id)?,Point::new(120.,120.)));
    assert_eq!(e.document().object(id).unwrap().intersection.as_ref().unwrap().orientation,after.object(id).unwrap().intersection.as_ref().unwrap().orientation);
    let after=e.document().clone();
    assert!(e.apply(select,0,json!({"context":"delete","ids":[first]})).is_err());
    assert_eq!(e.document(),&after);
    e.apply(select,0,json!({"context":"detach-intersection","ids":[id]}))?;
    assert!(e.document().object(id).unwrap().intersection.is_none());
    assert!(close(at(&e,id)?,Point::new(120.,120.)));
    e.apply(select,0,json!({"context":"clear"}))?;
    assert!(e.apply_gesture(select,0,&gesture((220.,140.),(220.,160.)))?);
    assert!(close(at(&e,id)?,Point::new(120.,120.)),"detached point followed its former guide");
    assert!(e.undo());
    assert!(e.undo());assert_eq!(e.document(),&after);
    e.apply(select,0,json!({"context":"duplicate","ids":[id]}))?;
    let copy=*e.selection().first().ok_or("missing copied point")?;
    assert_ne!(copy,id);
    let copied=e.document().object(copy).unwrap().intersection.as_ref().unwrap();
    assert!(copied.curves.iter().all(|a|a.object_id!=first&&a.object_id!=second));
    assert!(close(at(&e,copy)?,Point::new(140.,140.)));
    Ok(())
}

#[test]
fn normal_line_properties_respect_dependencies_and_share_preview_transaction()->Result<()>{
    use canvas_core::{FeatureCoordinate,GeometryAnchor,PropertyChange};
    let mut doc=Document::default();
    let a=doc.insert(0,"phenix.geometry.guide.point",1,json!({"x":20.,"y":100.}))?;
    let b=doc.insert(0,"phenix.geometry.guide.point",1,json!({"x":120.,"y":100.}))?;
    let c=doc.insert(0,"phenix.geometry.guide.point",1,json!({"x":180.,"y":160.}))?;
    let anchor=|id|GeometryAnchor{weak:false,object_id:id,feature:FeatureCoordinate{feature:"point".into(),coordinate:Value::Null}};
    let line=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":20.,"y":100.},"end":{"x":120.,"y":100.}}))?;
    doc.bind_geometry(line,"start",anchor(a))?;doc.bind_geometry(line,"end",anchor(b))?;
    let brace=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":120.,"y":100.},"end":{"x":180.,"y":160.}}))?;
    doc.bind_geometry(brace,"start",anchor(b))?;doc.bind_geometry(brace,"end",anchor(c))?;
    let appearance=doc.insert(0,"phenix.geometry.line",1,json!({"start":{"x":20.,"y":100.},"end":{"x":120.,"y":100.}}))?;
    doc.bind_path_source(appearance,line)?;
    let mut e=Editor::new(doc,standard())?;
    let normal="phenix.selection.select";
    let fields=e.read(normal).geometry_properties(appearance)?;
    let length=fields.iter().find(|f|f.key=="length").unwrap();
    assert!(length.read_only_reason.is_none());
    let change=PropertyChange{key:"length".into(),value:length.value*1.5,reference:Some("start".into())};
    let before=e.document().clone();
    let edit=e.read(normal).geometry_property_adjustment(appearance,&change)?;
    assert_eq!(edit.id,line);
    let p=canvas_core::preview_adjustment(&e.read(normal),&edit)?;
    assert!(p.hidden_objects.contains(&appearance)&&p.hidden_objects.contains(&brace));
    assert_eq!(e.document(),&before);
    e.apply(normal,0,json!({"context":"set-property","ids":[appearance],"change":change}))?;
    assert_eq!(e.selection(),&std::collections::BTreeSet::from([appearance]));
    let expected=json!({"x":170.,"y":100.});
    for (id,key) in [(line,"end"),(brace,"start"),(appearance,"end")]{
        let actual:Point=serde_json::from_value(e.document().object(id).unwrap().payload[key].clone())?;
        assert!((actual.x-170.).abs()<1e-8&&(actual.y-100.).abs()<1e-8);
    }
    let actual:Point=serde_json::from_value((*e.document().object(b).unwrap().payload).clone())?;
    let wanted:Point=serde_json::from_value(expected)?;
    assert!((actual.x-wanted.x).abs()<1e-8&&(actual.y-wanted.y).abs()<1e-8);
    assert!(e.undo());assert_eq!(e.document(),&before);
    Ok(())
}
#[test]
fn constrained_line_properties_are_read_only_when_both_endpoints_depend_on_other_curves()->Result<()>{
    use canvas_core::{FeatureCoordinate,GeometryAnchor};
    let mut doc=Document::default();
    let parent=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":0.,"y":100.},"end":{"x":200.,"y":100.}}))?;
    let line=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":50.,"y":100.},"end":{"x":150.,"y":100.}}))?;
    for (key,t) in [("start",0.25),("end",0.75)]{
        doc.bind_geometry(line,key,GeometryAnchor{weak:false,object_id:parent,feature:FeatureCoordinate{feature:"segment".into(),coordinate:json!(t)}})?;
    }
    let mut e=Editor::new(doc,standard())?;
    let normal="phenix.selection.select";
    let fields=e.read(normal).geometry_properties(line)?;
    let dimensions=fields.iter().filter(|f|!f.toggle).collect::<Vec<_>>();
    assert_eq!(dimensions.len(),6);
    assert!(dimensions.into_iter().all(|f|f.read_only_reason.is_some()));
    for key in ["arrow_start","arrow_end"] {
        assert!(fields.iter().find(|f|f.key==key).is_some_and(|f|f.toggle&&f.read_only_reason.is_none()));
    }
    let before=e.document().clone();
    assert!(e.apply(normal,0,json!({"context":"set-property","ids":[line],"change":{"key":"length","value":42.}})).is_err());
    assert_eq!(e.document(),&before);
    for key in ["arrow_start","arrow_end"] {
        assert!(e.apply(normal,0,json!({"context":"set-property","ids":[line],"change":{"key":key,"value":1.}}))?);
    }
    let old=before.object(line).unwrap();
    let new=e.document().object(line).unwrap();
    assert_eq!(new.payload["arrowheads"],"both");
    assert_eq!(new.payload["start"],old.payload["start"]);
    assert_eq!(new.payload["end"],old.payload["end"]);
    assert_eq!(new.geometry_bindings,old.geometry_bindings);
    Ok(())
}


#[test]
fn pen_hold_context_respects_selection_controls_without_losing_the_group()->Result<()>{
    let mut doc=Document::default();
    let line=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":100.,"y":100.},"end":{"x":220.,"y":100.}}))?;
    let other=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":100.,"y":200.},"end":{"x":220.,"y":200.}}))?;
    let mut e=Editor::new(doc,standard())?;
    let select="phenix.selection.select";
    e.apply(select,0,json!({"settings":{"scope":"construction"}}))?;
    e.apply_gesture(select,0,&gesture((200.,100.),(200.,100.)))?;
    assert_eq!(e.selection(),&std::collections::BTreeSet::from([line]));
    let before=e.document().clone();
    assert!(e.pen_context_menu(select,Point::new(100.,100.))?.is_none());
    assert!(e.pen_context_menu(select,Point::new(198.,110.))?.is_some());
    assert!(e.pen_context_menu("phenix.ink.pen",Point::new(198.,110.))?.is_none());
    e.apply(select,0,json!({"context":"all"}))?;
    let group=canvas_core::group_frame(&e.read(select))?.unwrap();
    assert!(e.pen_context_menu(select,group.rotation_handle(Default::default()))?.is_none());
    let (anchor,keyboard)=e.keyboard_selection_context(select)?.ok_or("missing keyboard selection context")?;
    assert_eq!(anchor,e.view().to_screen(group.pivot()));
    assert_eq!(keyboard.sections[0].tool,select);
    assert!(e.keyboard_selection_context("phenix.ink.pen")?.is_none());
    let routed=e.pen_context_menu(select,Point::new(135.,125.))?.ok_or("missing group context")?;
    let delete=routed.sections[0].menu.choices.iter().find(|c|c.label=="Delete").ok_or("missing delete")?;
    assert_eq!(serde_json::from_value::<std::collections::BTreeSet<u64>>(delete.input["ids"].clone())?,
        std::collections::BTreeSet::from([line,other]));
    assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn selected_line_context_halo_and_editing_representation_preserve_geometry()->Result<()>{
    let mut doc=Document::default();
    let line=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":100.,"y":100.},"end":{"x":220.,"y":100.}}))?;
    let mut e=Editor::new(doc,standard())?;
    let normal="phenix.selection.select";
    e.apply(normal,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply_gesture(normal,0,&gesture((160.,100.),(160.,100.)))?;
    assert!(e.selection().contains(&line));
    let before=e.document().object(line).unwrap().payload.clone();
    let menu=e.context_menu(normal,Point::new(160.,125.))?.ok_or("missing selected context halo")?;
    let action=menu.choices.iter().find(|c|c.input["mode"]=="origin-direction").ok_or("missing representation choice")?;
    e.apply(normal,0,action.input.clone())?;
    assert_eq!(&e.document().object(line).unwrap().payload,&before);
    assert_eq!(e.document().object(line).unwrap().construction.as_ref().unwrap()["editing_representation"],"origin-direction");
    assert!(e.context_menu(normal,Point::new(160.,160.))?.is_none());
    // Move origin; direction and length are unchanged.
    e.apply_gesture(normal,0,&gesture((100.,100.),(100.,140.)))?;
    let check=|e:&Editor,a:Point,b:Point|{
        let o=e.document().object(line).unwrap();
        for (key,want) in [("start",a),("end",b)]{
            let actual:Point=serde_json::from_value(o.payload[key].clone()).unwrap();
            assert!((o.transform.apply(actual)-want).hypot()<1e-7);
        }
    };
    check(&e,Point::new(100.,140.),Point::new(220.,140.));
    // Rotate the directional handle; the radius of rotation stays 120.
    e.apply_gesture(normal,0,&gesture((220.,140.),(100.,200.)))?;
    check(&e,Point::new(100.,140.),Point::new(100.,260.));
    let menu=e.context_menu(normal,Point::new(125.,200.))?.ok_or("missing rotated halo")?;
    let action=menu.choices.iter().find(|c|c.input["mode"]=="endpoints").ok_or("missing endpoint mode")?;
    e.apply(normal,0,action.input.clone())?;
    check(&e,Point::new(100.,140.),Point::new(100.,260.));
    e.apply_gesture(normal,0,&gesture((100.,260.),(140.,280.)))?;
    check(&e,Point::new(100.,140.),Point::new(140.,280.));
    assert!(e.undo());
    check(&e,Point::new(100.,140.),Point::new(100.,260.));
    assert!(e.undo());
    assert_eq!(e.document().object(line).unwrap().construction.as_ref().unwrap()["editing_representation"],"origin-direction");
    Ok(())
}


#[test]
fn circle_context_switch_generates_three_points_only_on_edit()->Result<()>{
    let mut doc=Document::default();
    let circle=doc.insert(0,"phenix.geometry.guide.circle",1,json!({
        "center":{"x":200.,"y":200.},"radius":60.,
        "definition":{"method":"radius","point":{"x":236.,"y":248.}}
    }))?;
    let mut e=Editor::new(doc,standard())?;
    let normal="phenix.selection.select";
    e.apply(normal,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply_gesture(normal,0,&gesture((260.,200.),(260.,200.)))?;
    assert!(e.selection().contains(&circle));
    let before=e.document().object(circle).unwrap().payload.clone();
    let menu=e.context_menu(normal,Point::new(280.,200.))?.ok_or("missing circle context")?;
    let action=menu.choices.iter().find(|c|c.input["mode"]=="three_points").ok_or("missing circle mode")?;
    e.apply(normal,0,action.input.clone())?;
    assert_eq!(e.document().object(circle).unwrap().payload,before);
    let angle=48_f64.atan2(36.)+std::f64::consts::TAU/3.;
    let (x,y)=(200.+60.*angle.cos(),200.+60.*angle.sin());
    e.apply_gesture(normal,0,&gesture((x,y),(x-10.,y+8.)))?;
    let after=e.document().object(circle).unwrap();
    assert!(after.payload.get("three_point_angles").is_some());
    assert_eq!(after.payload["definition"]["point"],before["definition"]["point"]);
    assert!(e.undo());
    assert_eq!(e.document().object(circle).unwrap().payload,before);
    assert!(e.redo());
    assert!(e.document().object(circle).unwrap().payload.get("three_point_angles").is_some());
    Ok(())
}


#[test]
fn same_axis_gestures_produce_same_oriented_extents_across_shape_families()->Result<()>{
    use canvas_core::Transform;
    let c=Point::new(300.,300.);
    let a=Point::new(270.,260.);
    let b=Point::new(330.,340.);
    let width=Point::new(284.,312.);
    let expected=Transform::axis_frame(c,Point::new(30.,40.)).unwrap();
    let pair=|p:Point|(p.x,p.y);
    for (tool,kind) in [
        ("phenix.geometry.construct.rectangle","rectangle"),
        ("phenix.geometry.construct.ellipse","ellipse"),
        ("phenix.geometry.construct.oval","oval"),
    ]{
        let mut results=vec![];
        for diameter in [false,true]{
            let mut e=Editor::new(Document::default(),standard())?;
            let settings=if kind=="rectangle"{json!({"free_orientation":true,"axis_origin":if diameter{"diameter"}else{"center"},"boundaries":false,"geometry_snap_distance":0.,"snap_property":"off"})}
                else{json!({"free_orientation":true,"diameter":diameter,"boundaries":false,"geometry_snap_distance":0.,"snap_property":"off"})};
            e.apply(tool,0,json!({"settings":settings}))?;
            assert!(!e.apply_gesture(tool,0,&gesture(pair(if diameter{a}else{c}),pair(b)))?);
            assert!(e.document().objects().is_empty());
            assert!(e.apply_gesture(tool,0,&gesture(pair(width),pair(width)))?);
            let o=e.document().objects().last().ok_or("missing constructed shape")?;
            for (x,y) in o.transform.0.iter().zip(expected.0){assert!((x-y).abs()<1e-8,"{kind}: incorrect axis frame");}
            if kind=="ellipse"{
                assert!((o.payload["axis"]["x"].as_f64().unwrap()-50.).abs()<1e-8);
                assert!((o.payload["minor"].as_f64().unwrap()-20.).abs()<1e-8);
            }else{
                let start:Point=serde_json::from_value(o.payload["start"].clone())?;
                let end:Point=serde_json::from_value(o.payload["end"].clone())?;
                assert!((start-Point::new(-50.,-20.)).hypot()<1e-8);
                assert!((end-Point::new(50.,20.)).hypot()<1e-8);
            }
            results.push((o.payload.clone(),o.transform));
        }
        assert_eq!(results[0],results[1],"{kind}: centered and diameter gestures diverged");
    }
    Ok(())
}


#[test]
fn circle_square_bounds_share_diagonal_and_confirmation_workflow()->Result<()>{
    for tool in ["phenix.geometry.circle-tool","phenix.geometry.construct.circle"]{
        for method in ["square_diagonal","square_bounds"]{
            let mut e=Editor::new(Document::default(),standard())?;
            e.apply(tool,0,json!({"settings":{"circle_method":method,"geometry_snap_distance":0.,"snap_property":"off"}}))?;
            let committed=e.apply_gesture(tool,0,&gesture((100.,100.),(180.,140.)))?;
            assert_eq!(committed,method=="square_diagonal");
            if method=="square_bounds"{
                assert!(e.document().objects().is_empty());
                assert!(e.interaction_status(tool)?.unwrap().confirm.is_some());
                e.apply(tool,0,json!({"construction":{"kind":"confirm"}}))?;
            }
            let o=e.document().objects().last().ok_or("missing circle")?;
            let center:Point=serde_json::from_value(o.payload["center"].clone())?;
            assert!((center-Point::new(130.,130.)).hypot()<1e-8);
            assert!((o.payload["radius"].as_f64().unwrap()-30.).abs()<1e-8);
            assert!(o.geometry_bindings.is_empty());
            assert!(e.undo());
            assert!(e.document().objects().is_empty());
        }
    }
    Ok(())
}


#[test]
fn tangent_contact_does_not_block_independent_closed_region_fill()->Result<()>{
    let mut doc=Document::default();
    let circle=doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":{"x":150.,"y":120.},"radius":50.}))?;
    doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":50.,"y":70.},"end":{"x":250.,"y":70.}}))?;
    let mut e=Editor::new(doc,standard())?;
    for scale in [0.5,1.,2.,8.]{
        let error=0.15/scale;
        let arrangement=e.read("phenix.geometry.fill").construction_arrangement([0.,0.,320.,240.],error,&Default::default())?;
        assert_eq!(arrangement.faces.len(),1,"scale {scale}");
        let relation=e.read("phenix.geometry.fill").arrangement_area_relation(&arrangement,&std::collections::BTreeSet::from([0]),error)?;
        assert!(relation.is_fillable());
        assert_eq!(relation.sources().collect::<std::collections::BTreeSet<_>>(),std::collections::BTreeSet::from([circle]));
    }
    assert!(e.apply_gesture("phenix.geometry.fill",0,&gesture((150.,120.),(150.,120.)))?);
    assert_eq!(e.document().objects().len(),3);
    Ok(())
}

#[test]
fn region_turn_binds_selected_neighbors_instead_of_unrelated_incident_guide()->Result<()>{
    use canvas_core::{Arrangement,ArrangementEdge,CurveSpan};
    let p=Point::new;
    let vertices=vec![p(10.,10.),p(20.,20.),p(0.,20.),p(0.,10.)];
    let mut doc=Document::default();
    let mut edge=|a:usize,b:usize|->Result<ArrangementEdge>{
        let id=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":vertices[a],"end":vertices[b]}))?;
        Ok(ArrangementEdge{span:CurveSpan{object_id:id,feature:"segment".into(),start:0.,end:1.},vertices:[a,b],samples:vec![vertices[a],vertices[b]]})
    };
    // Put the unselected guide first so the previous index-based policy
    // would choose it at the shared vertex. The selected path is reversed
    // along the second guide, then forward along the third.
    let edges=vec![edge(0,1)?,edge(0,2)?,edge(0,3)?];
    let unrelated=edges[0].span.object_id;
    let first=edges[1].span.object_id;
    let second=edges[2].span.object_id;
    let arrangement=Arrangement{vertices,clipped_vertices:vec![false;4],edges,periodic_features:Default::default(),faces:vec![],boundaries:vec![]};
    let editor=Editor::new(doc,standard())?;
    for (directed,expected) in [(vec![-2,3],[first,second]),(vec![-3,2],[second,first])]{
        let r=editor.read("phenix.selection.select").arrangement_region_relation(&arrangement,&[(false,directed)],0.01)?;
        let spans=&r.paths[0].spans;
        assert_eq!(spans.len(),2);
        let a=spans[0].crossings[1].as_ref().ok_or("missing first turn binding")?;
        let b=spans[1].crossings[0].as_ref().ok_or("missing second turn binding")?;
        assert_eq!(a.curves.each_ref().map(|x|x.object_id),expected);
        assert_eq!(b.curves.each_ref().map(|x|x.object_id),[expected[1],expected[0]]);
        assert_eq!(a.orientation,-b.orientation);
        assert!(!r.sources().any(|id|id==unrelated));
    }
    Ok(())
}


#[test]
fn contiguous_region_spans_do_not_depend_on_incidental_cuts()->Result<()>{
    use canvas_core::{Arrangement,ArrangementEdge,CurveSpan};
    let p=Point::new;
    let vertices=vec![p(0.,0.),p(10.,0.),p(20.,0.),p(10.,10.)];
    let mut doc=Document::default();
    let line=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":vertices[0],"end":vertices[2]}))?;
    let cutter=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":vertices[1],"end":vertices[3]}))?;
    let edge=|id,a:usize,b:usize,start,end|ArrangementEdge{
        span:CurveSpan{object_id:id,feature:"segment".into(),start,end},
        vertices:[a,b],samples:vec![vertices[a],vertices[b]]
    };
    let arrangement=Arrangement{edges:vec![edge(line,0,1,0.,0.5),edge(line,1,2,0.5,1.),edge(cutter,1,3,0.,1.)],
        vertices,clipped_vertices:vec![false;4],periodic_features:Default::default(),faces:vec![],boundaries:vec![]};
    let editor=Editor::new(doc,standard())?;
    for (path,start,end) in [(vec![1,2],0.,1.),(vec![-2,-1],1.,0.)]{
        let r=editor.read("phenix.selection.select").arrangement_region_relation(&arrangement,&[(false,path)],0.01)?;
        assert_eq!(r.paths[0].spans.len(),1);
        let s=&r.paths[0].spans[0];
        assert_eq!((s.span.start,s.span.end),(start,end));
        assert!(s.crossings.iter().all(Option::is_none));
        assert!(!r.sources().any(|id|id==cutter));
        assert_eq!(arrangement.relation_edges(&r),std::collections::BTreeSet::from([0,1]));
    }
    // A genuinely selected partial interval must still bind its end.
    let r=editor.read("phenix.selection.select").arrangement_region_relation(&arrangement,&[(false,vec![1])],0.01)?;
    assert!(r.paths[0].spans[0].crossings[1].is_some());
    assert!(r.sources().any(|id|id==cutter));
    Ok(())
}


#[test]
fn periodic_region_spans_merge_across_seam_without_incidental_dependency()->Result<()>{
    use canvas_core::{Arrangement,ArrangementEdge,CurveSpan};
    let p=Point::new;
    let vertices=vec![p(10.,0.),p(0.,10.),p(-10.,0.),p(0.,-10.),p(20.,0.)];
    let mut doc=Document::default();
    let circle=doc.insert(0,"phenix.geometry.guide.circle",1,json!({"center":p(0.,0.),"radius":10.}))?;
    let cutter=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":vertices[0],"end":vertices[4]}))?;
    let edge=|id,feature:&str,a:usize,b:usize,start,end|ArrangementEdge{
        span:CurveSpan{object_id:id,feature:feature.into(),start,end},
        vertices:[a,b],samples:vec![vertices[a],vertices[b]]
    };
    let arrangement=Arrangement{
        edges:vec![edge(circle,"circumference",0,1,0.,0.25),edge(circle,"circumference",1,2,0.25,0.5),
            edge(circle,"circumference",2,3,0.5,0.75),edge(circle,"circumference",3,0,0.75,1.),
            edge(cutter,"segment",0,4,0.,1.)],
        vertices,clipped_vertices:vec![false;5],
        periodic_features:std::collections::BTreeMap::from([(circle,std::collections::BTreeSet::from(["circumference".into()]))]),
        faces:vec![],boundaries:vec![]
    };
    let editor=Editor::new(doc,standard())?;
    for (path,start,end) in [(vec![3,4,1,2],0.,1.),(vec![-2,-1,-4,-3],1.,0.)]{
        let r=editor.read("phenix.selection.select").arrangement_region_relation(&arrangement,&[(true,path)],0.01)?;
        assert_eq!(r.paths[0].spans.len(),1);
        let s=&r.paths[0].spans[0];
        assert_eq!((s.span.start,s.span.end),(start,end));
        assert!(s.crossings.iter().all(Option::is_none));
        assert_eq!(r.sources().collect::<Vec<_>>(),vec![circle]);
        assert_eq!(arrangement.relation_edges(&r),std::collections::BTreeSet::from([0,1,2,3]));
    }
    Ok(())
}

#[test]
fn paper_snap_is_opt_in_for_construction_and_art_line_only() -> canvas_core::Result<()> {
    use canvas_core::paper::PaperGrid;
    let art="phenix.geometry.line-tool";
    let construction="phenix.geometry.construct.line";
    let free="phenix.ink.pen";
    let ruled=PaperGrid::new(1,32.,32.).unwrap();
    let samples=gesture((21.,34.),(93.,34.));
    let measure=|e:&Editor, kind:&str|{
        let o=e.document().objects().iter().find(|o|o.type_id==kind).unwrap();
        let start=serde_json::from_value::<Point>(o.payload["start"].clone()).unwrap();
        let end=serde_json::from_value::<Point>(o.payload["end"].clone()).unwrap();
        (start,end)
    };
    for (tool,kind) in [(art,"phenix.geometry.line"),(construction,"phenix.geometry.guide.line")] {
        let mut off=Editor::new(Document::default(),standard())?;
        let initial=off.document().clone();
        off.set_paper_grid(ruled);
        assert_eq!(&initial,off.document());
        assert!(!off.undo());
        off.apply_gesture(tool,0,&samples)?;
        assert_eq!(measure(&off,kind),(Point::new(21.,34.),Point::new(93.,34.)));

        let mut on=Editor::new(Document::default(),standard())?;
        on.set_paper_grid(ruled);
        on.update_parameter(tool,"snap_to_paper",json!("lines"))?;
        assert!(!on.hover_overlay(tool,Point::new(93.,34.))?.is_empty());
        on.apply_gesture(tool,0,&samples)?;
        assert_eq!(measure(&on,kind),(Point::new(21.,32.),Point::new(93.,32.)));
        let authored=on.document().clone();
        on.set_paper_grid(PaperGrid::new(4,45.,61.).unwrap());
        assert_eq!(on.document(),&authored);
        assert!(on.document().objects().iter().all(|obj|obj.intersection.is_none()));
    }

    let mut blank=Editor::new(Document::default(),standard())?;
    let mut patterned=Editor::new(Document::default(),standard())?;
    patterned.set_paper_grid(ruled);
    assert!(patterned.update_parameter(free,"snap_to_paper",json!("lines")).is_err());
    patterned.update_parameter(art,"snap_to_paper",json!("lines"))?;
    patterned.update_parameter(construction,"snap_to_paper",json!("lines"))?;
    blank.apply_gesture(free,0,&samples)?;
    patterned.apply_gesture(free,0,&samples)?;
    assert_eq!(blank.document(),patterned.document());
    Ok(())
}

#[test]
fn paper_does_not_replace_real_construction_targets_or_create_associative_links() -> canvas_core::Result<()> {
    use canvas_core::paper::PaperGrid;
    let tool="phenix.geometry.construct.line";
    let mut e=Editor::new(Document::default(),standard())?;
    e.set_paper_grid(PaperGrid::new(1,32.,32.).unwrap());
    e.apply("phenix.geometry.construct.point",0,json!({"x":25.,"y":38.}))?;
    let real=e.document().objects()[0].id;
    e.update_parameter(tool,"snap_to_paper",json!("lines"))?;
    e.update_parameter(tool,"lock_snaps",json!(true))?;
    e.apply_gesture(tool,0,&gesture((25.,33.),(95.,33.)))?;
    let line=e.document().objects().iter().find(|o|o.type_id=="phenix.geometry.guide.line").unwrap();
    assert_eq!(line.payload["start"],json!({"x":25.,"y":38.}));
    assert_eq!(line.payload["end"],json!({"x":95.,"y":32.}));
    assert_eq!(line.geometry_bindings["start"].object_id,real);
    let b=e.document().object(line.geometry_bindings["end"].object_id).unwrap();
    assert!(b.geometry_bindings.is_empty() && b.intersection.is_none() && b.path_source.is_none());
    assert_eq!(*b.payload,json!({"x":95.,"y":32.}));
    Ok(())
}

#[test]
fn borrowed_angle_baseline_distinguishes_tap_drag_and_position_only()->Result<()>{
    let tool="phenix.geometry.construct.angle";
    let select="phenix.selection.select";
    let mut doc=Document::default();
    let line=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":30.,"y":100.},"end":{"x":250.,"y":100.}}))?;
    let fixture=doc.clone();
    let configure=|e:&mut Editor,lock|e.apply(tool,0,json!({"settings":{"snap_property":"off","lock_snaps":lock}}));
    let pos=|o:&canvas_core::Object,key:&str|serde_json::from_value::<Point>(o.payload[key].clone()).map(|p|o.transform.apply(p));
    let near=|p:Point,q:Point|(p.x-q.x).hypot(p.y-q.y)<1e-6;
    let mut e=Editor::new(doc,standard())?;
    configure(&mut e,true)?;
    let start=gesture((100.,102.),(100.,102.));
    let preview=e.preview(tool,&start)?;
    assert!(!preview.paths.is_empty());
    assert_eq!(e.document(),&fixture,"preview must not create dependencies");
    assert!(!e.apply_gesture(tool,0,&start)?);
    let status=e.interaction_status(tool)?.unwrap();
    assert_eq!(status.secondary.as_ref().unwrap().label,"Position only");
    assert_eq!(e.document(),&fixture,"only the completed angle is materialized");
    assert!(e.apply_gesture(tool,0,&gesture((155.,45.),(155.,45.)))?);
    let angle=e.document().objects().last().unwrap().id;
    let o=e.document().object(angle).unwrap();
    assert_eq!(o.geometry_bindings["vertex"].object_id,line);
    assert_eq!(o.geometry_bindings["first"].object_id,line);
    assert!(o.geometry_bindings.get("second").is_none());
    let delta0=pos(o,"second")?-pos(o,"vertex")?;
    assert!((delta0.x-55.).hypot(delta0.y+55.)<1e-6);
    e.apply(select,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
    e.apply(select,0,json!({"context":"clear"}))?;
    e.apply_gesture(select,0,&gesture((250.,100.),(250.,100.)))?;
    assert!(e.apply_gesture(select,0,&gesture((250.,100.),(30.,320.)))?);
    let o=e.document().object(angle).unwrap();
    assert!(near(pos(o,"vertex")?,Point::new(30.,170.)));
    let rotated=pos(o,"second")?-pos(o,"vertex")?;
    assert!((rotated.x-55.).hypot(rotated.y-55.)<1e-6,"angle should turn with its guide");
    assert!(e.undo());
    assert!(near(pos(e.document().object(angle).unwrap(),"vertex")?,Point::new(100.,100.)));

    // A stroke retains the old path even if its down event hit the guide.
    let mut e=Editor::new(fixture.clone(),standard())?;
    configure(&mut e,true)?;
    assert!(!e.apply_gesture(tool,0,&gesture((100.,100.),(160.,146.)))?);
    assert!(e.interaction_status(tool)?.unwrap().secondary.is_none());
    assert!(e.apply_gesture(tool,0,&gesture((155.,45.),(155.,45.)))?);
    let o=e.document().objects().last().unwrap();
    assert_eq!(o.geometry_bindings["vertex"].object_id,line);
    assert!(!o.geometry_bindings.contains_key("first"));
    assert!(near(pos(o,"first")?,Point::new(160.,146.)));

    // Position only keeps the vertex, even if the free first arm is tapped.
    let mut e=Editor::new(fixture.clone(),standard())?;
    configure(&mut e,true)?;
    e.apply_gesture(tool,0,&start)?;
    let action=e.interaction_status(tool)?.unwrap().secondary.unwrap();
    e.apply(tool,0,action.input)?;
    assert!(e.interaction_status(tool)?.unwrap().secondary.is_none());
    e.apply_gesture(tool,0,&gesture((151.,100.),(151.,100.)))?;
    e.apply_gesture(tool,0,&gesture((150.,49.),(150.,49.)))?;
    let o=e.document().objects().last().unwrap();
    assert_eq!(o.geometry_bindings.len(),1);
    assert_eq!(o.geometry_bindings["vertex"].object_id,line);
    assert!(near(pos(o,"first")?,Point::new(151.,100.)));

    // Reusing direction when Stay attached is off is a one-time copy.
    let mut e=Editor::new(fixture,standard())?;
    configure(&mut e,false)?;
    assert!(!e.apply_gesture(tool,0,&start)?);
    assert!(e.interaction_status(tool)?.unwrap().secondary.is_some());
    e.apply_gesture(tool,0,&gesture((150.,49.),(150.,49.)))?;
    let o=e.document().objects().last().unwrap();
    assert!(o.geometry_bindings.is_empty());
    assert!(near(pos(o,"vertex")?,Point::new(100.,100.)));
    assert_eq!(pos(o,"first")?.y,100.);
    Ok(())
}

#[test]
fn borrowed_baseline_uses_explicit_direction_at_crossings_and_is_shared_by_axis_tools()->Result<()>{
    let angle="phenix.geometry.construct.angle";
    let mut doc=Document::default();
    let h=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":30.,"y":100.},"end":{"x":250.,"y":100.}}))?;
    let v=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":100.,"y":35.},"end":{"x":100.,"y":240.}}))?;
    let mut e=Editor::new(doc.clone(),standard())?;
    e.apply(angle,0,json!({"settings":{"snap_property":"off","lock_snaps":true}}))?;
    let tap=|e:&mut Editor,tool,x,y|e.apply_gesture(tool,0,&gesture((x,y),(x,y)));
    assert!(!tap(&mut e,angle,100.,100.)?);
    assert!(e.interaction_status(angle)?.unwrap().secondary.is_none(),"do not choose a direction for the user");
    assert!(!tap(&mut e,angle,100.,164.)?);
    assert!(e.interaction_status(angle)?.unwrap().secondary.is_some());
    assert!(tap(&mut e,angle,155.,150.)?);
    let o=e.document().objects().last().unwrap();
    let cross=e.document().object(o.geometry_bindings["vertex"].object_id).unwrap().intersection.as_ref().unwrap();
    assert_eq!(cross.curves.iter().map(|g|g.object_id).collect::<std::collections::BTreeSet<_>>(),[h,v].into());
    assert_eq!(o.geometry_bindings["first"].object_id,v);

    for tool in ["phenix.geometry.construct.rectangle","phenix.geometry.construct.ellipse","phenix.geometry.construct.oval"]{
        let mut e=Editor::new(doc.clone(),standard())?;
        e.apply(tool,0,json!({"settings":{"free_orientation":true,"boundaries":true,"snap_property":"off","lock_snaps":false}}))?;
        assert!(!tap(&mut e,tool,170.,100.)?, "{tool}");
        let status=e.interaction_status(tool)?.unwrap();
        assert_eq!(status.secondary.as_ref().map(|action|action.label.as_str()),Some("Position only"),"{tool}: {}",status.hint);
        assert!(e.apply_gesture(tool,0,&gesture((170.,100.),(170.,151.)))?);
        assert_eq!(e.document().objects().len(),3);
        let shape=e.document().objects().last().unwrap();
        assert!(shape.geometry_bindings.is_empty(),"axis only seeds the draft");
        let center=if tool.ends_with("rectangle"){
            let start:Point=serde_json::from_value(shape.payload["start"].clone())?;
            let end:Point=serde_json::from_value(shape.payload["end"].clone())?;
            assert!((end.x-start.x-220.).abs()<1e-8,"use full segment width");
            assert!((end.y-start.y-51.).abs()<1e-8,"use the sideways drag for height");
            shape.transform.apply(start)
        }else{
            shape.transform.apply(Point::new(0.,0.))
        };
        let expected=if tool.ends_with("rectangle"){30.}else{140.};
        assert!((center.x-expected).abs()<1e-8&&(center.y-100.).abs()<1e-8,"{tool}: {center:?}");
    }
    for tool in ["phenix.geometry.construct.rectangle","phenix.geometry.construct.ellipse","phenix.geometry.construct.oval"]{
        let mut manual=Editor::new(doc.clone(),standard())?;
        manual.apply(tool,0,json!({"settings":{"free_orientation":true,"boundaries":true,"snap_property":"off"}}))?;
        assert!(!manual.apply_gesture(tool,0,&gesture((170.,100.),(230.,165.)))?);
        assert!(manual.interaction_status(tool)?.unwrap().secondary.is_none(),"{tool}: a drag must keep manual construction");
        assert!(tap(&mut manual,tool,128.,176.)?);
        let shape=manual.document().objects().last().unwrap();
        let base=shape.transform.apply(Point::new(0.,0.));
        assert!((base.x-170.).abs()<1e-8&&(base.y-100.).abs()<1e-8,"{tool}: retain the stroke's own origin");
        let direction=shape.transform.apply(Point::new(1.,0.))-base;
        assert!(direction.y.abs()>0.5,"{tool}: retain the stroke's own direction");
    }
    let circle="phenix.geometry.construct.circle";
    let mut manual_circle=Editor::new(doc.clone(),standard())?;
    manual_circle.apply(circle,0,json!({"settings":{"circle_method":"diameter","lock_snaps":false}}))?;
    assert!(manual_circle.apply_gesture(circle,0,&gesture((170.,100.),(230.,165.)))?);
    assert_eq!(manual_circle.document().objects().last().unwrap().payload["center"],json!({"x":200.,"y":132.5}));
    let mut diameter=Editor::new(doc.clone(),standard())?;
    diameter.apply(circle,0,json!({"settings":{"circle_method":"diameter","lock_snaps":true}}))?;
    assert!(tap(&mut diameter,circle,170.,100.)?);
    let disk=diameter.document().objects().last().unwrap();
    assert_eq!(disk.payload["center"],json!({"x":140.,"y":100.}));
    assert_eq!(disk.payload["radius"],110.);
    assert_eq!(disk.geometry_bindings.len(),2);
    assert!(disk.geometry_bindings.values().all(|target|target.object_id==h));
    let bezier="phenix.geometry.construct.cubic";
    let mut curve=Editor::new(doc.clone(),standard())?;
    curve.apply(bezier,0,json!({"settings":{"cubic_method":"control-points","lock_snaps":true}}))?;
    for (i,(x,y)) in [(100.,100.),(141.,58.),(173.,59.),(217.,144.)].into_iter().enumerate(){assert_eq!(tap(&mut curve,bezier,x,y)?,i==3);}
    let cubic=curve.document().objects().last().unwrap();
    let point=curve.document().object(cubic.geometry_bindings["start"].object_id).unwrap();
    assert!(point.intersection.is_some(),"Bézier anchors share the same crossing identity");
    let plain="phenix.geometry.construct.line";
    let mut e=Editor::new(doc,standard())?;
    assert!(!tap(&mut e,plain,170.,100.)?);
    assert!(e.interaction_status(plain)?.unwrap().secondary.is_none());
    assert_eq!(e.document().objects().len(),2,"a line tap is still just an endpoint");
    Ok(())
}

#[test]
fn borrowed_shape_axis_follows_base_during_each_drag_update_and_detaches()->Result<()>{
    let guide="phenix.geometry.construct.line";
    let select="phenix.selection.select";
    let tap=|e:&mut Editor,tool,x,y|e.apply_gesture(tool,0,&gesture((x,y),(x,y)));
    let same=|a:Point,b:Point|(a-b).hypot()<1e-6;
    for (tool,attached) in [
        ("phenix.geometry.construct.rectangle",true),
        ("phenix.geometry.construct.ellipse",true),
        ("phenix.geometry.construct.oval",true),
        ("phenix.geometry.construct.rectangle",false),
    ]{
        let mut doc=Document::default();
        let base=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":30.,"y":100.},"end":{"x":250.,"y":100.}}))?;
        let mut e=Editor::new(doc,standard())?;
        e.apply(tool,0,json!({"settings":{"free_orientation":true,"lock_snaps":attached,"snap_property":"off"}}))?;
        assert!(!tap(&mut e,tool,170.,100.)?);
        assert!(e.apply_gesture(tool,0,&gesture((170.,100.),(170.,151.)))?);
        let id=e.document().objects().last().unwrap().id;
        assert_eq!(e.document().object(id).unwrap().geometry_bindings.len(),if attached{2}else{0});
        e.apply(select,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
        e.apply(guide,0,json!({"construction":{"kind":"select","id":base}}))?;
        let before=e.document().clone();
        let origin=before.object(id).unwrap().transform.apply(Point::new(0.,0.));
        for (dx,dy) in [(12.,14.),(24.,32.)]{
            let drag=gesture((190.,100.),(190.+dx,100.+dy));
            let preview=e.preview(select,&drag)?;
            assert_eq!(e.document(),&before);
            let transformed=preview.object_transforms.get(&id);
            let replaced=preview.reference_overrides.contains(&id);
            assert_eq!(transformed.is_some()||replaced,attached,"{tool}: live dependent update");
            if attached{
                let target=Point::new(origin.x+dx,origin.y+dy);
                let found=transformed.is_some_and(|t|same(t.apply(Point::new(0.,0.)),target))
                    || (replaced&&preview.groups.iter().any(|(t,_)|same(t.apply(Point::new(0.,0.)),target)));
                assert!(found,"{tool}: expected the shape itself at {target:?} before pen-up");
            }
        }
        let drag=gesture((190.,100.),(214.,132.));
        assert!(e.apply_gesture(select,0,&drag)?);
        let result=e.document().object(id).unwrap();
        let expected=if attached{Point::new(origin.x+24.,origin.y+32.)}else{origin};
        assert!(same(result.transform.apply(Point::new(0.,0.)),expected),"{tool}: commit matches preview");
        assert_eq!(result.payload,before.object(id).unwrap().payload);
        assert!(e.undo());
        assert_eq!(e.document(),&before);
        if attached{
            assert_eq!(e.read(select).geometry_binding_handles(id)?,vec!["base".to_owned()]);
            e.apply(select,0,json!({"context":"detach-handle","object":id.to_string(),"handle":"base"}))?;
            let detached=e.document().object(id).unwrap();
            assert!(detached.geometry_bindings.is_empty());
            assert_eq!(detached.transform,before.object(id).unwrap().transform);
            e.apply(guide,0,json!({"construction":{"kind":"select","id":base}}))?;
            e.apply_gesture(select,0,&drag)?;
            assert!(same(e.document().object(id).unwrap().transform.apply(Point::new(0.,0.)),origin));
        }
    }
    Ok(())
}

#[test]
fn external_capture_flow_reuses_and_exposes_geometry_across_plugins()->Result<()>{
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let external=catalog.register("external.test",|()|Ok(External))?;
    let geometry=catalog.register("phenix.geometry",|()|Ok(canvas_geometry::GeometryPlugin))?;
    let selection=catalog.register("phenix.selection",|()|Ok(canvas_selection::SelectionPlugin))?;
    let mut set=catalog.instance();
    set.load(&external,())?;set.load(&geometry,())?;set.load(&selection,())?;
    let mut doc=Document::default();
    let base=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":30.,"y":100.},"end":{"x":250.,"y":100.}}))?;
    let mut e=Editor::new(doc,Contributions::resolve(&set)?)?;
    let triangle=triangle_stamp::BASE_TRIANGLE_TOOL;
    let choose=gesture((175.,100.),(175.,100.));
    // Keep the explicit geometry in the draft independently of the current
    // persistence toggle; its value on commit alone decides whether to bind.
    e.apply(triangle,0,json!({"settings":{"lock_snaps":false}}))?;
    assert!(!e.apply_gesture(triangle,0,&choose)?);
    assert!(e.interaction_status(triangle)?.unwrap().secondary.is_some());
    e.apply(triangle,0,json!({"settings":{"lock_snaps":true}}))?;
    assert!(e.apply_gesture(triangle,0,&gesture((175.,100.),(182.,40.)))?);
    let triangle_object=e.document().objects().last().unwrap();
    let triangle_id=triangle_object.id;
    assert_eq!(triangle_object.geometry_bindings.len(),2);
    assert!(triangle_object.geometry_bindings.values().all(|target|target.object_id==base));
    assert_eq!(triangle_object.payload.as_ref(),&json!({"base":220.,"height":-60.}));
    let disk="phenix.geometry.construct.circle";
    e.apply(disk,0,json!({"settings":{"circle_method":"diameter","lock_snaps":true}}))?;
    assert!(e.apply_gesture(disk,0,&gesture((195.,70.),(195.,70.)))?);
    let disk_object=e.document().objects().last().unwrap();
    let disk_id=disk_object.id;
    assert_eq!(disk_object.geometry_bindings.len(),2);
    assert!(disk_object.geometry_bindings.values().all(|target|target.object_id==triangle_id));
    let select="phenix.selection.select";
    e.apply(select,0,json!({"settings":{"scope":"both","alignment_distance":0.}}))?;
    e.apply("phenix.geometry.construct.line",0,json!({"construction":{"kind":"select","id":base}}))?;
    let before=e.document().clone();
    let drag=gesture((185.,100.),(215.,137.));
    let preview=e.preview(select,&drag)?;
    for id in [triangle_id,disk_id]{
        assert!(preview.hidden_objects.contains(&id)||preview.object_transforms.contains_key(&id),
            "preview should update both downstream plugins");
    }
    assert_eq!(e.document(),&before);
    assert!(e.apply_gesture(select,0,&drag)?);
    assert_eq!(e.document().object(triangle_id).unwrap().transform.apply(Point::new(0.,0.)),Point::new(60.,137.));
    assert_eq!(e.document().object(disk_id).unwrap().payload["center"],json!({"x":225.,"y":107.}));
    assert!(e.undo());
    assert_eq!(e.document(),&before);
    Ok(())
}

#[test]
fn reused_axis_modes_follow_base_rotation_and_resizing_without_scaling_perpendicular_extent()->Result<()>{
    let select="phenix.selection.select";
    let line="phenix.geometry.construct.line";
    let rect="phenix.geometry.construct.rectangle";
    let ellipse="phenix.geometry.construct.ellipse";
    let oval="phenix.geometry.construct.oval";
    let close=|a:f64,b:f64|(a-b).abs()<1e-6;
    for (tool,rect_mode,diameter) in [(rect,"base",false),(rect,"center",false),(rect,"diameter",false),
                                      (ellipse,"",false),(ellipse,"",true),(oval,"",false),(oval,"",true)]{
        let mut doc=Document::default();
        let base=doc.insert(0,"phenix.geometry.guide.line",1,json!({"start":{"x":30.,"y":100.},"end":{"x":250.,"y":100.}}))?;
        let mut e=Editor::new(doc,standard())?;
        let mut settings=json!({"free_orientation":true,"lock_snaps":true,"snap_property":"off"});
        if tool==rect{settings["axis_origin"]=json!(rect_mode);}else{settings["diameter"]=json!(diameter);}
        e.apply(tool,0,json!({"settings":settings}))?;
        assert!(!e.apply_gesture(tool,0,&gesture((175.,100.),(175.,100.)))?);
        assert!(e.apply_gesture(tool,0,&gesture((175.,100.),(182.,151.)))?);
        let id=e.document().objects().last().unwrap().id;
        e.apply(select,0,json!({"settings":{"scope":"construction","alignment_distance":0.}}))?;
        e.apply(line,0,json!({"construction":{"kind":"select","id":base}}))?;
        let before=e.document().clone();
        let edit=gesture((250.,100.),(30.,430.));
        assert!(e.preview(select,&edit)?.reference_overrides.contains(&id),"{tool} {rect_mode}");
        assert_eq!(e.document(),&before);
        assert!(e.apply_gesture(select,0,&edit)?);
        let o=e.document().object(id).unwrap();
        let origin=o.transform.apply(Point::new(0.,0.));
        assert!(close(origin.x,30.));
        assert!(close(origin.y,if rect_mode=="base"{100.}else{265.}));
        let tangent=o.transform.apply(Point::new(1.,0.))-origin;
        assert!(close(tangent.x,0.)&&close(tangent.y,1.));
        let p=&o.payload;
        let (axial,side)=if tool==ellipse{
            (2.*p["axis"]["x"].as_f64().unwrap(),p["minor"].as_f64().unwrap())
        }else{
            (p["end"]["x"].as_f64().unwrap()-p["start"]["x"].as_f64().unwrap(),
             (p["end"]["y"].as_f64().unwrap()-p["start"]["y"].as_f64().unwrap())/
             if rect_mode=="base"{1.}else{2.})
        };
        assert!(close(axial,330.)&&close(side,51.),"{tool} {rect_mode}: {axial}, {side}");
    }
    Ok(())
}

#[test]
fn normal_auto_scope_follows_authoring_but_explicit_overrides_win()->Result<()>{
    let normal="phenix.selection.select";
    let guide="phenix.geometry.construct.line";
    let pen="phenix.ink.pen";
    let pan="phenix.navigation.pan";
    let eraser=canvas_ink::ERASE;
    let mut doc=Document::default();
    let line=|y|json!({"start":{"x":80.,"y":y},"end":{"x":260.,"y":y}});
    let artwork=doc.insert(0,"phenix.geometry.line",1,line(130.))?;
    let reference=doc.insert(0,"phenix.geometry.guide.line",1,line(210.))?;
    let mut e=Editor::new(doc.clone(),standard())?;
    let hit=|editor:&mut Editor,y|editor.apply_gesture(normal,0,&gesture((160.,y),(160.,y)));
    let hint=|editor:&Editor|->Result<String>{Ok(editor.interaction_status(normal)?.unwrap().hint)};

    assert_eq!(e.parameter_panel(normal)?.unwrap().values["scope"],"auto");
    e.activate_tool(normal)?;
    assert!(hint(&e)?.starts_with("Artwork"));
    hit(&mut e,130.)?;
    assert_eq!(e.selection(),&[artwork].into());
    e.activate_tool(guide)?;
    e.activate_tool(pan)?;
    e.activate_tool(normal)?;
    assert!(hint(&e)?.starts_with("Construction"));
    assert!(e.selection().is_empty(),"stale artwork shouldn't be editable in Construction");
    assert!(!e.overlay(normal)?.is_empty(),"guides are visible before the first hit");
    hit(&mut e,210.)?;
    assert_eq!(e.selection(),&[reference].into());
    // An eraser shortcut doesn't switch the editing context back to artwork.
    e.activate_tool(eraser)?;
    e.activate_tool(normal)?;
    assert_eq!(e.selection(),&[reference].into());

    e.activate_tool(pen)?;
    e.activate_tool(normal)?;
    assert!(hint(&e)?.starts_with("Artwork"));
    assert!(e.selection().is_empty(),"stale guide shouldn't be editable in Artwork");
    assert!(e.overlay(normal)?.is_empty(),"artwork scope does not leave guide marks on the page");
    hit(&mut e,210.)?;
    assert!(e.selection().is_empty());

    e.apply(normal,0,json!({"settings":{"scope":"both"}}))?;
    e.activate_tool(guide)?;
    e.activate_tool(normal)?;
    assert!(hint(&e)?.starts_with("Artwork and construction"));
    e.apply(normal,0,json!({"region":[{"x":50.,"y":100.},{"x":290.,"y":100.},{"x":290.,"y":240.},{"x":50.,"y":240.}]}))?;
    assert_eq!(e.selection(),&[artwork,reference].into());
    e.apply(normal,0,json!({"settings":{"scope":"artwork"}}))?;
    assert_eq!(e.selection(),&[artwork].into());
    e.activate_tool(guide)?;
    e.activate_tool(normal)?;
    assert!(hint(&e)?.starts_with("Artwork"));
    e.apply(normal,0,json!({"settings":{"scope":"auto"}}))?;
    assert!(hint(&e)?.starts_with("Construction"));
    let mut next=Editor::new(doc.clone(),standard())?;
    next.inherit_selection_preferences(&e);
    assert!(hint(&next)?.starts_with("Construction"));
    e.apply(normal,0,json!({"settings":{"scope":"both"}}))?;
    next.inherit_selection_preferences(&e);
    assert!(hint(&next)?.starts_with("Artwork and construction"));
    assert_eq!(e.document(),&doc);
    assert!(!e.undo(),"scope changes and tool switches must not insert undo entries");
    Ok(())
}

#[test]
fn diagram_partial_cut_preserves_same_editor_edges_without_linking_unrelated_documents()->Result<()>{
    let mut scene=Editor::new(Document::default(),standard())?;
    scene.apply("phenix.diagram.edit",0,json!({"action":"import","source":"flowchart LR\nA[Start] --> B[End]"}))?;
    let ids=scene.document().objects().iter().filter(|o|o.type_id=="phenix.diagram.node").map(|o|o.id).collect::<Vec<_>>();
    let select="phenix.selection.select";
    let at=json!({"x":320.,"y":500.});
    let before=scene.document().clone();
    let paste=json!({"context":"paste","at":at});
    let edges=|e:&Editor|e.document().objects().iter().filter(|o|o.type_id=="phenix.diagram.connector").count();
    let exports_link=|e:&Editor|->Result<bool>{
        Ok(e.row_panel("phenix.diagram.edit")?.unwrap().actions.iter()
            .filter_map(|a|a.text.as_ref()).any(|t|t.read_only&&t.initial.contains("-->")))
    };
    let connector=before.objects().iter().find(|o|o.type_id=="phenix.diagram.connector").unwrap().id;
    assert!(scene.apply(select,0,json!({"context":"cut","ids":[ids[0],connector]})).is_err());
    assert_eq!(scene.document(),&before);
    scene.apply(select,0,json!({"context":"cut","ids":[ids[0]]}))?;
    assert_eq!(edges(&scene),0);
    assert!(scene.document().object(ids[1]).is_some());
    let partial=scene.clipboard().cloned();
    assert!(scene.undo());
    scene.apply(select,0,paste.clone())?;
    // The original graph was restored, so Paste is a portable copy.
    assert_eq!(scene.document().objects().len(),4);
    assert_eq!(edges(&scene),1);
    assert!(scene.undo());
    scene.apply(select,0,json!({"context":"cut","ids":[ids[0]]}))?;
    scene.apply(select,0,paste.clone())?;
    assert_eq!(scene.document().objects().len(),3);
    assert_eq!(edges(&scene),1);
    let edge=scene.document().objects().iter().find(|o|o.type_id=="phenix.diagram.connector").unwrap();
    assert_eq!(edge.geometry_bindings.len(),4);
    assert_eq!(edge.geometry_bindings["end"].object_id,ids[1]);
    assert_ne!(edge.geometry_bindings["start"].object_id,ids[0]);
    assert!(exports_link(&scene)?);
    scene.apply(select,0,paste.clone())?;
    assert_eq!(scene.document().objects().len(),4);
    assert_eq!(edges(&scene),1);
    assert!(scene.undo());
    let mut outside=Editor::new(Document::default(),standard())?;
    outside.set_clipboard(partial.clone());
    outside.apply(select,0,paste.clone())?;
    assert_eq!(outside.document().objects().len(),1);
    assert_eq!(edges(&outside),0);
    assert!(!exports_link(&outside)?);
    let mut matching_ids=Editor::new(before.clone(),standard())?;
    matching_ids.set_clipboard(partial.clone());
    matching_ids.apply(select,0,paste.clone())?;
    assert_eq!(edges(&matching_ids),1); // existing edge only, despite identical IDs and payload

    // Cut both nodes and transfer to a document whose IDs are unrelated.
    assert!(scene.undo()&&scene.undo());
    assert_eq!(scene.document().objects(),before.objects());
    scene.apply(select,0,json!({"context":"cut","ids":ids}))?;
    assert!(scene.document().objects().is_empty());
    outside.set_clipboard(scene.clipboard().cloned());
    outside.apply(select,0,paste)?;
    let edge=outside.document().objects().iter().find(|o|o.type_id=="phenix.diagram.connector").unwrap();
    assert_eq!(edge.geometry_bindings.len(),4);
    assert!(edge.geometry_bindings.values().all(|anchor|anchor.object_id!=1&&
        outside.document().object(anchor.object_id).is_some_and(|o|o.type_id=="phenix.diagram.node")));
    assert!(outside.render().is_ok());
    assert!(exports_link(&outside)?);

    // A surviving editor is insufficient if the external node no longer exists.
    assert!(scene.undo());
    scene.apply(select,0,json!({"context":"cut","ids":[ids[0]]}))?;
    scene.apply(select,0,json!({"context":"delete","ids":[ids[1]]}))?;
    scene.apply(select,0,json!({"context":"paste","at":{"x":200.,"y":580.}}))?;
    assert_eq!(scene.document().objects().len(),1);
    assert_eq!(edges(&scene),0);
    Ok(())
}

#[test]
fn reconnected_diagram_labels_and_ink_survive_backup_and_reopen()->Result<()>{
    use canvas_core::notebook::{Notebook,PageId,PageLayout};
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let scratch=Scratch(std::env::temp_dir().join(format!("canvas-diagram-backup-{}",std::process::id())));
    std::fs::create_dir(&scratch.0)?;
    let source=scratch.0.join("original.canvas");
    let backup=scratch.0.join("backup.canvas");
    let book=Notebook::create(&source,PageLayout::default())?;

    let mut scene=Editor::new(Document::default(),standard())?;
    let diagram="phenix.diagram.edit";
    let select="phenix.selection.select";
    scene.apply(diagram,0,json!({"action":"import","source":"flowchart LR\nA[Café π] --> B[学校]"}))?;
    let start=scene.document().objects().iter().find(|o|o.type_id=="phenix.diagram.node").unwrap().id;
    scene.apply(select,0,json!({"context":"cut","ids":[start]}))?;
    scene.apply(select,0,json!({"context":"paste","at":{"x":200.,"y":350.}}))?;
    let moved=scene.document().clone();
    assert!(scene.undo()&&scene.redo());
    assert_eq!(scene.document().objects(),moved.objects());
    scene.apply("phenix.text.edit",0,json!({"action":"paste","text":"Cafe\u{301} → 学校","screen":{"x":90.,"y":550.}}))?;
    scene.apply(canvas_ink::TOOL,0,json!({"width":2,"samples":[
        {"position":{"x":30,"y":680},"pressure":0.2},{"position":{"x":100,"y":715},"pressure":0.8}
    ]}))?;
    let mermaid=|e:&Editor|->Result<String>{
        let panel=e.row_panel(diagram)?.ok_or("missing diagram panel")?;
        let source=panel.actions.into_iter().filter_map(|a|a.text)
            .find(|a|a.read_only&&a.initial.contains("-->"))
            .ok_or("missing Mermaid export")?.initial;
        Ok(source)
    };
    let expected_source=mermaid(&scene)?;
    assert!(expected_source.contains("Café π")&&expected_source.contains("学校"));
    let expected_svg=canvas_core::svg(&scene.render()?,1000,800);

    let page=book.append_page(PageId::FIRST,Some(scene.document()),PageLayout::default())?.info.id;
    book.snapshot_to(&backup)?;
    let copy=Notebook::open(&backup)?;
    assert_eq!(copy.active_page()?.info.id,page);
    let reopened=Editor::new(copy.load_page(PageId::FIRST)?.document,standard())?;
    assert_eq!(mermaid(&reopened)?,expected_source);
    assert_eq!(canvas_core::svg(&reopened.render()?,1000,800),expected_svg);
    assert_eq!(reopened.document().objects().len(),5);
    Ok(())
}

fn moved_diagram_edges(delete_peer:bool) -> Result<(usize,usize,usize)> {
    let mut e=Editor::new(Document::default(),standard())?;
    let diagram="phenix.diagram.edit";let select="phenix.selection.select";
    e.apply(diagram,0,json!({"action":"import","source":"flowchart LR\nA[Start] --> B[First]\nA --> C[Second]"}))?;
    let edges:Vec<_>=e.document().objects().iter().filter(|o|o.type_id=="phenix.diagram.connector")
        .map(|o|(o.geometry_bindings["start"].object_id,o.geometry_bindings["end"].object_id)).collect();
    assert_eq!(edges.len(),2);assert_eq!(edges[0].0,edges[1].0);assert_ne!(edges[0].1,edges[1].1);
    e.apply(select,0,json!({"context":"cut","ids":[edges[0].0]}))?;
    if delete_peer {e.apply(select,0,json!({"context":"delete","ids":[edges[0].1]}))?;}
    assert!(e.document().object(edges[1].1).is_some());
    e.apply(select,0,json!({"context":"paste","at":{"x":200.,"y":350.}}))?;
    let live=e.document().objects().iter().filter(|o|o.type_id=="phenix.diagram.connector").count();
    let panel=e.row_panel(diagram)?.unwrap();
    let exported=panel.actions.iter().filter_map(|a|a.text.as_ref()).filter(|t|t.read_only)
        .map(|t|t.initial.matches("-->").count()).max().unwrap_or(0);
    Ok((edges.len(),live,exported))
}

#[test]
fn cut_keeps_each_surviving_diagram_connection() -> Result<()> {
    assert_eq!(moved_diagram_edges(false)?,(2,2,2));
    assert_eq!(moved_diagram_edges(true)?,(2,1,1));
    Ok(())
}
