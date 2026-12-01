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

/// Complete development composition, including deferred tools. Tests of
/// retained implementations deliberately opt into this, never the app.
pub fn development_contributions() -> Result<Contributions> {
    Contributions::resolve(&plugins()?)
}

/// Product scope is separate from readiness. Future tools are not
/// automatically exposed merely because a plugin contributes them.
pub const ACTIVE_TOOLS:&[&str]=&[
    canvas_ink::TOOL,canvas_ink::HIGHLIGHT,canvas_ink::FINELINER,canvas_ink::PENCIL,canvas_ink::ERASE,
    canvas_navigation::PAN,canvas_navigation::ZOOM,
    canvas_selection::SELECT,canvas_selection::DELETE,
    "phenix.geometry.line-tool",canvas_geometry::TOOL,"phenix.geometry.rectangle-tool",
    "phenix.geometry.ellipse-tool","phenix.geometry.oval-tool",canvas_paths::TOOL,
    "phenix.geometry.construct.line","phenix.geometry.construct.circle","phenix.geometry.construct.rectangle",
    "phenix.geometry.construct.ellipse","phenix.geometry.construct.oval","phenix.paths.construct.cubic",
    canvas_layers::TOOL,canvas_media::IMPORT,canvas_geometry::POINT_TOOL,
    "phenix.geometry.construct.infinite-line","phenix.geometry.construct.ray",canvas_geometry::ANGLE_TOOL,
    canvas_geometry::SEGMENT_TOOL,canvas_geometry::AREA_TOOL,canvas_geometry::FILL_TOOL,canvas_geometry::OUTLINE_TOOL,
];

pub fn contributions() -> Result<Contributions> {
    Ok(development_contributions()?.restrict_tools(|id|ACTIVE_TOOLS.contains(&id)))
}

#[cfg(test)]
#[test]
fn active_product_scope_is_exact_and_deferred_content_remains_available(){
    use std::collections::BTreeSet;
    let active=contributions().unwrap();
    let full=development_contributions().unwrap();
    let actual=active.tool_ids().collect::<BTreeSet<_>>();
    assert_eq!(actual,ACTIVE_TOOLS.iter().copied().collect());
    let deferred=["phenix.geometry.measurement-frame-tool","phenix.geometry.calibrate",canvas_media::PDF_IMPORT,canvas_table::TOOL];
    assert_eq!(full.tool_ids().filter(|id|!actual.contains(id)).collect::<BTreeSet<_>>(),deferred.into_iter().collect());
    assert_eq!(active.object_ids().collect::<BTreeSet<_>>(),full.object_ids().collect());
    for id in ["phenix.geometry.measurement-frame",canvas_media::TYPE,canvas_table::TYPE]{
        assert!(active.object_ids().any(|s|s==id));
    }
    assert!(active.workspaces().all(|w|w.tools.iter().any(|id|actual.contains(id.as_str()))));
    assert!(DEFAULT_SHORTCUTS.iter().all(|id|actual.contains(id)));
    for id in USER_APPROVED_TOOLS{assert!(actual.contains(id));}
}

/// Explicit product acceptance by the product owner. New contributions
/// default to work in progress; automated tests never grant acceptance.
/// See docs/user-test.md for the acceptance criteria and current feedback.
pub const USER_APPROVED_TOOLS:&[&str]=&[canvas_ink::TOOL,canvas_ink::HIGHLIGHT,canvas_ink::FINELINER];
pub fn tool_readiness(id:&str)->&'static str{
    if USER_APPROVED_TOOLS.contains(&id){"approved"}else{"work_in_progress"}
}
#[cfg(test)]
#[test]
fn readiness_requires_explicit_product_acceptance(){
    assert_eq!(tool_readiness(canvas_ink::TOOL),"approved");
    assert_eq!(tool_readiness(canvas_ink::HIGHLIGHT),"approved");
    assert_eq!(tool_readiness(canvas_ink::FINELINER),"approved");
    assert_eq!(tool_readiness(canvas_ink::PENCIL),"work_in_progress");
    assert_eq!(tool_readiness(canvas_table::TOOL),"work_in_progress");
    assert_eq!(tool_readiness("external.future.tool"),"work_in_progress");
}

#[cfg(test)]
#[test]
fn standard_ink_lineup_is_deliberately_small(){
    let contributions=contributions().expect("valid standard composition");
    let actual=contributions.tool_ids().filter(|id|id.starts_with("phenix.ink.")).collect::<std::collections::BTreeSet<_>>();
    let expected=[canvas_ink::TOOL,canvas_ink::FINELINER,canvas_ink::PENCIL,canvas_ink::HIGHLIGHT,canvas_ink::ERASE].into_iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(actual,expected);
}

/// Initial workspace preference, ordinary configuration rather than special registration.
pub const DEFAULT_WORKSPACES: &[&str] = &[];
/// Preference migration data, not a platform-specific tool list.
pub const PREVIOUS_DEFAULT_WORKSPACES:&[&str]=&["phenix.ink.notes","phenix.navigation.workspace","phenix.selection.workspace","phenix.media.workspace","phenix.layers.workspace","phenix.table.workspace"];
/// Ordinary initial pin configuration. All other tools remain in the library.
pub const DEFAULT_SHORTCUTS:&[&str]=&[canvas_ink::TOOL,canvas_ink::ERASE,canvas_selection::SELECT,canvas_layers::TOOL];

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
        Binding::new(&["mouse.middle"],&["mouse","trackpad"],Mode::Hold,canvas_navigation::PAN,80),
        Binding::new(&["key.space"],&["mouse","pen","trackpad","touch"],Mode::Hold,canvas_navigation::PAN,20),
        Binding::new(&["key.z"],&["mouse","pen","trackpad","touch"],Mode::Hold,canvas_navigation::ZOOM,20),
        Binding::new(&["key.q"],&["mouse","pen","trackpad","touch"],Mode::Hold,canvas_selection::SELECT,20),
        Binding::new(&["key.p"],&[],Mode::Select,canvas_ink::TOOL,10),
        Binding::new(&["key.e"],&[],Mode::Select,canvas_ink::ERASE,10),
        Binding::new(&["key.v"],&[],Mode::Select,canvas_selection::SELECT,10),
        Binding::new(&["key.l"],&[],Mode::Select,canvas_selection::SELECT,10),
        Binding::new(&["key.delete"],&[],Mode::Action,canvas_selection::DELETE,30),
        Binding::new(&["key.enter"],&[],Mode::Action,"app.confirm",30),
        Binding::new(&["key.escape"],&[],Mode::Action,"app.cancel",30),
        Binding::new(&["touch.tap2"],&["touch"],Mode::Action,"app.undo",30),
        Binding::new(&["touch.tap3"],&["touch"],Mode::Action,"app.redo",30),
    ];
    for b in &mut bindings {
        if b.chord==["key.l"]{b.input=r#"{"settings":{"strategy":"lasso"}}"#.parse().expect("static selection strategy");}
        b.exact_modifiers=b.chord.iter().any(|s|s.starts_with("key.")||s.starts_with("touch.tap"));
        b.allow_during_gesture=b.target=="app.cancel";
        if b.allow_during_gesture {b.input=format!(r#"{{"target":"{}","input":{{"context":"clear"}}}}"#,canvas_selection::SELECT).parse().expect("static command");}
    }
    // Modifier scopes preserve drawing/geometry-specific meanings of Shift.
    for (signal,operation) in [("mod.shift","add"),("mod.ctrl","subtract"),("mod.meta","subtract"),("mod.alt","subtract")] {
        let mut b=Binding::new(&[signal],&["mouse","pen","trackpad","touch"],Mode::Hold,canvas_selection::SELECT,10);
        b.tools=vec![canvas_selection::SELECT.into()];b.exact_modifiers=true;
        b.input=format!(r#"{{"settings":{{"operation":"{}"}}}}"#,operation).parse().expect("static selection operation");
        bindings.push(b);
    }
    // Temporary selection supports the same membership modifiers even
    // when the permanent tool is a brush or construction tool.
    for (signal,operation) in [("mod.shift","add"),("mod.ctrl","subtract"),("mod.meta","subtract"),("mod.alt","subtract")] {
        let mut b=Binding::new(&["key.q",signal],&["mouse","pen","trackpad","touch"],Mode::Hold,canvas_selection::SELECT,21);
        b.exact_modifiers=true;
        b.input=format!(r#"{{"settings":{{"operation":"{}"}}}}"#,operation).parse().expect("static selection operation");
        bindings.push(b);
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
        for (key,operation) in [("key.a","all"),("key.c","copy"),("key.x","cut"),("key.v","paste"),("key.d","duplicate")] {
            let mut b=Binding::new(&[modifier,key],&[],Mode::Action,canvas_selection::SELECT,40);
            b.exact_modifiers=true;b.input=format!(r#"{{"context":"{}"}}"#,operation).parse().expect("static command");bindings.push(b);
        }
    }
    bindings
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
        let mut router=Router::new(desktop_input_profile()).unwrap();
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
        let mut router=Router::new(desktop_input_profile()).unwrap();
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
        let mut router=Router::new(desktop_input_profile()).expect("valid default profile");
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
