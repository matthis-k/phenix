//! The plugins this build contains, from `plugins/list.json`. Nothing else in
//! the kernel names one.
use canvas_core::{Contributions, Result};
use phenix_plugin::{PluginCatalog, PluginSet};

mod selected {
    include!(concat!(env!("OUT_DIR"), "/plugins.rs"));
}
pub use selected::PLUGINS;

pub fn plugins() -> Result<PluginSet> {
    let mut catalog = PluginCatalog::new();
    let keys = selected::register(&mut catalog)?;
    let mut set = catalog.instance();
    for key in &keys { set.load(key, ())?; }
    Ok(set)
}

/// Includes tools that their plugins do not offer yet. Tests of those opt into
/// this, never the app.
pub fn development_contributions() -> Result<Contributions> {
    Contributions::resolve_in_order(&plugins()?, PLUGINS)
}

pub fn contributions() -> Result<Contributions> {
    Ok(development_contributions()?.without_deferred())
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    use canvas_input::Router;
    use std::collections::BTreeSet;

    #[test]
    fn offers_every_tool_that_is_not_deferred_and_keeps_all_objects(){
        let active=contributions().unwrap();
        let full=development_contributions().unwrap();
        let offered=active.tool_ids().collect::<BTreeSet<_>>();
        let deferred=["phenix.geometry.measurement-frame-tool","phenix.geometry.calibrate",canvas_table::TOOL,canvas_ink::SPLIT];
        assert_eq!(full.tool_ids().filter(|id|!offered.contains(id)).collect::<BTreeSet<_>>(),deferred.into_iter().collect());
        assert_eq!(active.object_ids().collect::<BTreeSet<_>>(),full.object_ids().collect());
    }
    #[test]
    fn catalogs_name_only_registered_tools_and_leave_none_out(){
        let full=development_contributions().unwrap();
        let mut listed=BTreeSet::new();
        for catalog in full.catalogs(){
            for id in catalog.tools.iter().chain(catalog.deferred){
                assert!(full.tool(id).is_some(),"{}: {id}",catalog.id);
                assert!(listed.insert(*id),"{id} is listed twice");
            }
            for id in catalog.pinned.iter().chain(catalog.approved){
                assert!(catalog.tools.contains(id),"{}: {id}",catalog.id);
            }
            let members=catalog.families.iter().flat_map(|f|f.members).map(|(id,_)|id);
            for id in members.chain(catalog.library_labels.iter().map(|(id,_)|id)){
                assert!(catalog.tools.contains(id),"{}: {id}",catalog.id);
            }
        }
        assert_eq!(listed,full.tool_ids().collect());
    }
    #[test]
    fn the_plugin_list_decides_the_order_of_tools_and_pins(){
        let active=contributions().unwrap();
        let catalogs=active.catalogs().map(|c|c.id).collect::<Vec<_>>();
        // A plugin without tools has no catalog.
        assert_eq!(catalogs,PLUGINS.iter().copied().filter(|id|catalogs.contains(id)).collect::<Vec<_>>());
        assert_eq!(active.pinned_tools(),[
            canvas_ink::TOOL,canvas_ink::ERASE,"phenix.geometry.construct.line",
            canvas_selection::SELECT,canvas_layers::TOOL,canvas_diagram::TOOL,canvas_text::TOOL,
        ]);
        let order=active.catalog_tools().iter().map(|t|t.id()).collect::<Vec<_>>();
        assert_eq!(order,active.catalogs().flat_map(|c|c.tools.iter().copied()).collect::<Vec<_>>());
    }
    // A notebook stores objects of a missing plugin with this ID, the only
    // trace of which plugin they need.
    #[test]
    fn object_types_name_their_plugin(){
        let mut catalog=PluginCatalog::new();
        let keys=selected::register(&mut catalog).unwrap();
        let mut set=catalog.instance();
        let mut known=BTreeSet::new();
        for key in &keys{set.load(key,()).unwrap();}
        let full=Contributions::resolve_in_order(&set,&PLUGINS).unwrap();
        for id in full.object_ids(){
            assert!(PLUGINS.iter().any(|plugin|id.starts_with(&format!("phenix.{plugin}."))),"{id}");
            known.insert(id);
        }
        assert!(known.len()>10);
    }
    #[test]
    fn any_plugin_can_be_left_out_with_those_that_require_it(){
        let requires=|id:&str|->Vec<String>{
            let path=format!("{}/../../plugins/{id}/plugin.json",env!("CARGO_MANIFEST_DIR"));
            let plugin:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            plugin["requires"].as_array().into_iter().flatten().map(|id|id.as_str().unwrap().into()).collect()
        };
        for left_out in PLUGINS{
            let kept=PLUGINS.iter().copied()
                .filter(|id|id!=left_out&&!requires(id).iter().any(|needed|needed==left_out)).collect::<Vec<_>>();
            let mut catalog=PluginCatalog::new();
            let keys=selected::register(&mut catalog).unwrap();
            let mut set=catalog.instance();
            for (_,key) in PLUGINS.iter().zip(&keys).filter(|(id,_)|kept.contains(id)){set.load(key,()).unwrap();}
            let without=Contributions::resolve_in_order(&set,&kept).unwrap_or_else(|e|panic!("without {left_out}: {e}"));
            Router::new(without.input_profile()).unwrap_or_else(|e|panic!("without {left_out}: {e}"));
        }
    }
    #[test]
    fn only_tools_that_matthis_accepted_are_approved(){
        let full=development_contributions().unwrap();
        assert_eq!(full.tool_ids().filter(|id|full.is_approved(id)).collect::<BTreeSet<_>>(),
            [canvas_ink::TOOL,canvas_ink::HIGHLIGHT,canvas_ink::FINELINER].into_iter().collect());
        assert!(!full.is_approved("external.future.tool"));
    }
}

#[cfg(test)]
mod input_profile_tests {
    use super::*;
    use canvas_input::{Frame,Router,Effect};
    fn frame(tool:&str,device:&str,signals:&[&str])->Frame {
        Frame{active_tool:tool.into(),device:device.into(),signals:signals.iter().map(|s|s.to_string()).collect(),busy:false}
    }
    #[test]
    fn temporary_selection_is_a_hold_not_a_tool_change(){
        let mut router=Router::new(contributions().unwrap().input_profile()).unwrap();
        for device in ["mouse","pen","trackpad","touch"]{
            let ink=canvas_ink::TOOL;
            let select=canvas_selection::SELECT;
            let held=router.update(&frame(ink,device,&["key.q"]));
            assert_eq!(held.tool,select);
            assert!(held.effects.is_empty());
            for (modifier,operation) in [("mod.shift","add"),("mod.ctrl","subtract")]{
                let held=router.update(&frame(ink,device,&["key.q",modifier]));
                assert_eq!(held.tool,select);
                assert_eq!(held.hold_input["settings"]["operation"],operation);
                assert!(held.effects.is_empty());
            }
            assert_eq!(router.update(&frame(ink,device,&[])).tool,ink);
        }
        assert_eq!(router.update(&frame(canvas_ink::TOOL,"pen",&["key.q","stylus.primary"])).tool,canvas_ink::ERASE);
    }
    #[test]
    fn touch_commands_share_undo_redo_intent(){
        let mut router=Router::new(contributions().unwrap().input_profile()).unwrap();
        for (signal,target) in [("touch.tap2","app.undo"),("touch.tap3","app.redo")]{
            assert!(router.update(&frame(canvas_ink::TOOL,"mouse",&[signal])).effects.is_empty());
            router.update(&frame(canvas_ink::TOOL,"touch",&[]));
            let out=router.update(&frame(canvas_ink::TOOL,"touch",&[signal]));
            assert!(matches!(out.effects.as_slice(),[Effect::Action{target:actual,..}] if actual==target));
            assert!(router.update(&frame(canvas_ink::TOOL,"touch",&[signal])).effects.is_empty());
            router.update(&frame(canvas_ink::TOOL,"touch",&[]));
        }
    }
    #[test]
    fn conventional_commands_and_selection_hold_coexist() {
        let mut router=Router::new(contributions().unwrap().input_profile()).expect("valid default profile");
        for device in ["mouse","pen"] {
            router.reset();
            let select=canvas_selection::SELECT;
            for (modifier,operation) in [("mod.shift","add"),("mod.ctrl","subtract")]{
                let held=router.update(&frame(select,device,&[modifier]));
                assert_eq!(held.tool,select);
                assert_eq!(held.hold_input["settings"]["operation"],operation);
            }
            let undo=router.update(&frame(select,device,&["mod.ctrl","key.z"]));
            assert_eq!(undo.tool,select);
            assert!(matches!(undo.effects.as_slice(),[Effect::Action{target,..}] if target=="app.undo"));
            router.update(&frame(select,device,&["mod.ctrl"]));
            let redo=router.update(&frame(select,device,&["mod.ctrl","key.y"]));
            assert!(matches!(redo.effects.as_slice(),[Effect::Action{target,..}] if target=="app.redo"));
            router.update(&frame(select,device,&[]));
            let copy=router.update(&frame(select,device,&["mod.ctrl","key.c"]));
            assert!(matches!(copy.effects.as_slice(),[Effect::Action{target,input}] if target==select && input["context"]=="copy"));
            assert_eq!(router.update(&frame(canvas_ink::TOOL,device,&["mod.shift"])).tool,canvas_ink::TOOL);
        }
    }
}

#[cfg(test)]
mod diagram_workflows {
    use super::*;
    use canvas_core::{Document, Editor, Point, PointerSample, Transform};
    use serde_json::json;
    use canvas_diagram::{EDGE,NODE,TOOL};

    fn session()->Editor {Editor::new(Document::default(),contributions().unwrap()).unwrap()}
    fn path(points:&[(f64,f64)])->Vec<PointerSample>{
        points.iter().map(|&(x,y)|PointerSample::new(Point::new(x,y),0.7)).collect()
    }
    fn draw(e:&mut Editor,tool:&str,points:&[(f64,f64)]){
        e.apply_gesture(tool,0,&path(points)).unwrap();
    }
    #[test]
    fn hand_drawn_ink_and_ports_follow_nodes_without_capturing_passing_ink(){
        let mut e=session();
        draw(&mut e,TOOL,&[(100.,100.),(250.,200.)]);
        draw(&mut e,TOOL,&[(400.,100.),(550.,200.)]);
        draw(&mut e,TOOL,&[(250.,150.),(330.,150.),(399.,150.)]);
        assert_eq!(e.document().objects()[2].type_id,EDGE);
        assert!(e.document().objects()[2].attachment.is_none());
        draw(&mut e,canvas_ink::FINELINER,&[(133.,138.),(148.,128.),(150.,145.),(205.,190.),(275.,222.)]);
        let ink=e.document().objects()[3].id;
        assert_eq!(e.document().objects()[3].attachment.as_ref().unwrap().parent,1);
        draw(&mut e,canvas_ink::TOOL,&[(86.,166.),(99.,171.),(138.,176.)]);
        let outside=e.document().objects()[4].clone();
        assert!(outside.attachment.is_none());
        let delta=Transform::translation(Point::new(37.,80.));
        let ink_before=e.document().object(ink).unwrap().transform;
        let preview=e.preview(TOOL,&path(&[(168.,161.),(205.,241.)])).unwrap();
        assert!(preview.hidden_objects.contains(&3),"old connector is replaced during drag");
        assert_eq!(preview.object_transforms[&ink],ink_before.then(delta));
        draw(&mut e,TOOL,&[(168.,161.),(205.,241.)]);
        let objects=e.document().objects();
        assert_eq!(objects[0].transform,Transform::translation(Point::new(137.,180.)));
        assert_eq!(objects[2].payload["start"],json!(Point::new(287.,230.)));
        assert_eq!(objects[2].payload["end"],json!(Point::new(400.,150.)));
        assert_eq!(objects[3].transform,ink_before.then(delta));
        assert_eq!(objects[4],outside);
        let reopened:Document=serde_json::from_slice(&serde_json::to_vec(e.document()).unwrap()).unwrap();
        let mut loaded=Editor::new(reopened,contributions().unwrap()).unwrap();
        draw(&mut loaded,TOOL,&[(175.,210.)]);
        loaded.apply(canvas_selection::DELETE,0,json!({})).unwrap();
        assert_eq!(loaded.document().objects().len(),2,"the node, attached ink and connector are removed together");
        assert_eq!(loaded.document().objects()[1],outside);
        assert!(loaded.undo());
        assert_eq!(loaded.document().objects().len(),5);
    }
    #[test]
    fn mermaid_flowchart_round_trip_is_native_and_import_is_atomic(){
        let mut e=session();
        let input="flowchart LR\n A[\"Start\"] --> B{\"Ready?\"}\n B -->|Yes| C(\"Ship\")\n B -->|No| A";
        e.apply(TOOL,0,json!({"action":"import","source":input})).unwrap();
        assert_eq!(e.document().objects().iter().filter(|o|o.type_id==NODE).count(),3);
        assert_eq!(e.document().objects().iter().filter(|o|o.type_id==EDGE).count(),3);
        let before=e.document().clone();
        let err=e.apply(TOOL,0,json!({"action":"import","source":"flowchart LR\n A-->B\n click A evil"})).unwrap_err();
        assert!(err.to_string().contains("3"),"{err}");
        assert_eq!(e.document(),&before);
        let export=e.row_panel(TOOL).unwrap().unwrap().actions.into_iter().find(|row|row.label=="Export Mermaid").unwrap().text.unwrap();
        assert!(export.read_only&&export.multiline);
        assert!(export.initial.contains("Ready?")&&export.initial.contains("|\"Yes\"|"));
        assert!(e.undo());
        assert!(e.document().objects().is_empty(),"import is one undo step");
        e.apply(TOOL,0,json!({"action":"import","source":export.initial})).unwrap();
        assert_eq!(e.document().objects().len(),6);
    }
    #[test]
    fn diamond_corners_do_not_own_ink(){
        let mut e=session();
        e.apply(TOOL,0,json!({"settings":{"form":"diamond"}})).unwrap();
        draw(&mut e,TOOL,&[(100.,100.),(250.,200.)]);
        draw(&mut e,canvas_ink::TOOL,&[(106.,106.),(165.,130.)]);
        draw(&mut e,canvas_ink::TOOL,&[(175.,144.),(191.,151.)]);
        assert!(e.document().objects()[1].attachment.is_none());
        assert!(e.document().objects()[2].attachment.is_some());
    }
}

#[test]
fn freeform_frame_scope_routes_edits_and_survives_reload()->canvas_core::Result<()>{
    use canvas_core::{Document,Editor,Point,PointerSample};
    use serde_json::json;
    let mut e=Editor::new(Document::default(),contributions()?)?;
    let layers=canvas_layers::TOOL;
    let frames=canvas_layers::FRAME_TOOL;
    let pen=canvas_ink::TOOL;
    let select=canvas_selection::SELECT;
    let input=|x,y|PointerSample::new(Point::new(x,y),0.7);
    let at=|e:&mut Editor,tool:&str,x,y,u,v|e.apply_gesture(tool,e.active_layer(),&[input(x,y),input(u,v)]);
    let command=|e:&mut Editor,op|e.apply(layers,e.active_layer(),op);
    command(&mut e,json!({"op":"add","name":"Root sketch"}))?;
    let root=e.active_layer();
    assert!(at(&mut e,frames,110.,120.,310.,340.)?);
    let a=e.document().layer_scope(e.active_layer()).unwrap();
    let a_base=e.active_layer();
    command(&mut e,json!({"op":"rename_frame","id":a,"name":"Rising Phoenix"}))?;
    command(&mut e,json!({"op":"add","name":"Feathers"}))?;
    let af=e.active_layer();
    assert!(at(&mut e,pen,140.,180.,250.,235.)?);
    let a_ink=e.document().objects().last().unwrap().id;
    assert!(!at(&mut e,select,430.,400.,430.,400.)?);
    assert_eq!(e.active_layer(),root);
    assert!(at(&mut e,frames,430.,120.,630.,340.)?);
    let b=e.document().layer_scope(e.active_layer()).unwrap();
    assert_ne!(a,b);
    command(&mut e,json!({"op":"add","name":"Feathers"}))?;
    let bf=e.active_layer();
    assert!(at(&mut e,pen,450.,180.,590.,235.)?);
    let b_ink=e.document().objects().last().unwrap().id;
    assert!(command(&mut e,json!({"op":"visible","id":af,"value":false})).is_err());
    assert!(command(&mut e,json!({"op":"reorder","id":bf,"target":af})).is_err());
    command(&mut e,json!({"op":"page"}))?;
    assert_eq!(e.active_layer(),root);
    let a_before=e.document().object(a_ink).unwrap().transform;
    let b_before=e.document().object(b_ink).unwrap().transform;
    assert!(at(&mut e,select,145.,120.,166.,120.)?);
    assert_eq!(e.document().object(a_ink).unwrap().transform.0[4],a_before.0[4]+21.);
    assert_eq!(e.document().object(b_ink).unwrap().transform,b_before);
    assert!(e.undo());
    assert_eq!(e.document().object(a_ink).unwrap().transform,a_before);
    command(&mut e,json!({"op":"visible","id":root,"value":false}))?;
    assert!(!e.visible_objects().any(|o|[a,b,a_ink,b_ink].contains(&o.id)));
    assert!(e.undo());
    command(&mut e,json!({"op":"active","id":root}))?;
    assert!(!at(&mut e,select,170.,120.,170.,120.)?);
    assert_eq!(e.active_layer(),af);
    let panel=e.row_panel(layers)?.unwrap();
    assert_eq!(panel.title,"Layers · Rising Phoenix");
    assert_eq!(panel.rows.len(),2);
    command(&mut e,json!({"op":"visible","id":af,"value":false}))?;
    assert_eq!(e.active_layer(),a_base);
    let visible=e.visible_objects().map(|o|o.id).collect::<Vec<_>>();
    assert!(!visible.contains(&a_ink)&&visible.contains(&b_ink));
    assert!(e.undo());
    assert!(e.visible_objects().any(|o|o.id==a_ink));
    let before=e.document().object(b_ink).unwrap().transform;
    // Child layer stack remains distinct even when nested.
    let nested=e.apply(frames,e.active_layer(),json!({"start":[150.,250.],"end":[240.,320.]}));
    nested?;
    let c=e.document().layer_scope(e.active_layer()).unwrap();
    assert_eq!(e.document().layer_scope(e.document().object(c).unwrap().layer),Some(a));
    assert_eq!(e.document().object(b_ink).unwrap().transform,before);
    let saved=serde_json::to_string(e.document())?;
    let loaded:Document=serde_json::from_str(&saved)?;
    let mut reopened=Editor::new(loaded,contributions()?)?;
    assert_eq!(reopened.document().layer_scope(reopened.active_layer()),None);
    assert!(reopened.document().is_layer_scope(c));
    reopened.focus_frame_layers(Some(b))?;
    assert_eq!(reopened.active_layer(),bf);
    assert!(reopened.read(select).hit_test(Point::new(200.,210.),4.)?.is_none());
    Ok(())
}

#[test]
fn duplicate_board_copies_nested_layer_stacks_and_keeps_source_independent()->canvas_core::Result<()>{
    use canvas_core::{Document,Editor,Point,PointerSample};
    use serde_json::json;
    let mut e=Editor::new(Document::default(),contributions()?)?;
    let manage=canvas_layers::TOOL;
    let frame=canvas_layers::FRAME_TOOL;
    e.apply(frame,0,json!({"start":[60.,80.],"end":[360.,380.]}))?;
    let parent=e.document().layer_scope(e.active_layer()).unwrap();
    let source_layer=e.active_layer();
    e.apply(manage,source_layer,json!({"op":"add","name":"Feathers"}))?;
    let feathers=e.active_layer();
    e.apply(frame,feathers,json!({"start":[120.,135.],"end":[240.,260.]}))?;
    let child_layer=e.active_layer();
    let child=e.document().layer_scope(child_layer).unwrap();
    let sample=|x,y|PointerSample::new(Point::new(x,y),0.7);
    assert!(e.apply_gesture(canvas_ink::TOOL,child_layer,&[sample(140.,155.),sample(190.,220.)])?);
    let source_ink=e.document().objects().last().unwrap().id;
    e.rename_placement(parent,"Rising")?;
    let copy=e.duplicate_placement(parent,"Rising copy",Point::new(330.,0.))?;
    let doc=e.document();
    let children=doc.frame_descendants(copy);
    assert_eq!(children.len(),2);
    let cloned_child=*children.first().unwrap();
    let cloned_ink=*children.last().unwrap();
    assert_eq!(doc.layer_scope(doc.object(cloned_ink).unwrap().layer),Some(cloned_child));
    assert_ne!(doc.object(cloned_ink).unwrap().layer,child_layer);
    assert_eq!(doc.object(cloned_ink).unwrap().payload,doc.object(source_ink).unwrap().payload);
    assert_eq!(doc.object(cloned_ink).unwrap().transform.0[4]-doc.object(source_ink).unwrap().transform.0[4],330.);
    assert_ne!(child,cloned_child);
    assert_eq!(doc.layer_scope(doc.object(cloned_child).unwrap().layer),Some(copy));
    assert_ne!(doc.object(cloned_child).unwrap().layer,feathers);
    assert_eq!(doc.scoped_layers(Some(copy)).map(|l|l.name.as_str()).collect::<Vec<_>>(),["Layer 1","Feathers"]);
    assert_eq!(doc.object(parent).unwrap().display_name.as_deref(),Some("Rising"));
    assert_eq!(doc.object(copy).unwrap().display_name.as_deref(),Some("Rising copy"));
    assert_eq!(doc.object(copy).unwrap().transform.0[4]-doc.object(parent).unwrap().transform.0[4],330.);
    assert!(e.undo());
    assert!(e.document().object(copy).is_none());
    assert!(e.document().object(child).is_some());
    Ok(())
}

#[test]
fn live_viewport_uses_notebook_local_target_and_ordinary_undo()->canvas_core::Result<()>{
    use canvas_core::{Document,Editor,Point,PointerSample};
    use serde_json::json;
    let mut e=Editor::new(Document::default(),contributions()?)?;
    let create=|e:&mut Editor,id:&str| e.apply(canvas_layers::TOOL,e.active_layer(),json!({
        "op":"add_viewport","screen":{"x":200.,"y":170.},"name":"Detail",
        "target":{"page_id":id,"center":[550.,120.],"size":[320.,240.],"rotation":0.4}}));
    assert!(create(&mut e,"-1").is_err());
    assert!(e.document().objects().is_empty());
    assert!(create(&mut e,"17")?);
    let id=e.document().objects()[0].id;
    let original=e.document().objects()[0].payload.clone();
    let copy=e.duplicate_placement(id,"Detail copy",Point::new(350.,0.))?;
    assert_eq!(e.document().object(copy).unwrap().payload,original);
    assert!(!e.document().is_layer_scope(id));
    assert!(e.undo());
    assert!(e.document().object(copy).is_none());
    let click=PointerSample::new(Point::new(360.,170.),0.7);
    e.apply_gesture(canvas_selection::SELECT,e.active_layer(),&[click,click])?;
    assert!(canvas_core::ClipboardFragment::capture_for_cut(&e.read(canvas_selection::SELECT),e.selection()).is_err());
    assert!(e.document().object(id).is_some());
    let a=PointerSample::new(Point::new(520.,410.),0.7);
    let b=PointerSample::new(Point::new(580.,445.),0.7);
    e.apply_gesture(canvas_selection::SELECT,e.active_layer(),&[a,b])?;
    let resized=e.document().object(id).unwrap();
    assert_eq!(resized.payload["target"],original["target"]);
    assert_eq!(resized.payload["width"],380.);
    assert_eq!(resized.payload["height"],275.);
    assert!(e.undo());
    assert_eq!(e.document().object(id).unwrap().payload,original);
    Ok(())
}
