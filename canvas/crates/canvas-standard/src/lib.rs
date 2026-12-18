//! Default composition, not a privileged extension path.
use canvas_core::{Contributions, Result};
use phenix_plugin::{PluginCatalog, PluginSet};

pub fn plugins() -> Result<PluginSet> {
    let mut catalog = PluginCatalog::new();
    let ink = catalog.register("phenix.ink", |()| Ok(canvas_ink::InkPlugin))?;
    let geometry = catalog.register("phenix.geometry", |()| Ok(canvas_geometry::GeometryPlugin))?;
    let navigation = catalog.register("phenix.navigation", |()| Ok(canvas_navigation::NavigationPlugin))?;
    let selection = catalog.register("phenix.selection", |()| Ok(canvas_selection::SelectionPlugin))?;
    let media = catalog.register("phenix.media", |()| Ok(canvas_media::MediaPlugin))?;
    let layers = catalog.register("phenix.layers", |()| Ok(canvas_layers::LayersPlugin))?;
    let table = catalog.register("phenix.table", |()| Ok(canvas_table::TablePlugin))?;
    let diagram = catalog.register("phenix.diagram", |()| Ok(canvas_diagram::DiagramPlugin))?;
    let text = catalog.register("phenix.text", |()| Ok(canvas_text::TextPlugin))?;
    let wireframe = catalog.register("phenix.wireframe", |()| Ok(canvas_wireframe::WireframePlugin))?;
    let mut set = catalog.instance();
    set.load(&ink, ())?;
    set.load(&geometry, ())?;
    set.load(&navigation, ())?;
    set.load(&selection, ())?;
    set.load(&media, ())?;
    set.load(&layers, ())?;
    set.load(&table, ())?;
    set.load(&diagram, ())?;
    set.load(&text, ())?;
    set.load(&wireframe, ())?;
    Ok(set)
}

/// Complete development composition, including deferred tools. Tests of
/// retained implementations deliberately opt into this, never the app.
pub fn development_contributions() -> Result<Contributions> {
    Contributions::resolve(&plugins()?)
}

/// Ordered product catalog, independent of registry order and readiness.
/// Keep related tools adjacent, simplest first within each family. Pin and
/// workspace preferences still own the layout of their explicit shortcuts.
pub const ACTIVE_TOOLS:&[&str]=&[
    canvas_diagram::TOOL, canvas_text::TOOL, canvas_wireframe::TOOL,
    // Brushes, from a constant fine line to pressure and textured ink.
    canvas_ink::FINELINER,canvas_ink::HIGHLIGHT,canvas_ink::TOOL,canvas_ink::PENCIL,canvas_ink::ERASE,
    canvas_navigation::PAN,canvas_navigation::ZOOM,canvas_selection::SELECT,canvas_selection::DELETE,
    // Construction: primitives first; tools operating on existing guides last.
    canvas_geometry::POINT_TOOL,
    "phenix.geometry.construct.line","phenix.geometry.construct.ray","phenix.geometry.construct.infinite-line",
    canvas_geometry::ANGLE_TOOL,
    GUIDE_ELLIPSE,GUIDE_CIRCLE,
    "phenix.geometry.construct.arc","phenix.geometry.construct.elliptical-arc","phenix.geometry.construct.oval",
    "phenix.geometry.construct.rectangle","phenix.geometry.construct.square",
    "phenix.geometry.construct.parallelogram","phenix.geometry.construct.quadrilateral",
    canvas_geometry::POLYGON_FREE_TOOL,canvas_geometry::REGULAR_POLYGON_TOOL,canvas_geometry::EQUAL_POLYGON_TOOL,
    "phenix.paths.construct.cubic",
    canvas_geometry::SEGMENT_TOOL,canvas_geometry::AREA_TOOL,canvas_geometry::SYMMETRY_TOOL,
    // Artwork shapes and the operations that reuse them.
    "phenix.geometry.line-tool",ELLIPSE,CIRCLE,"phenix.geometry.oval-tool",
    "phenix.geometry.rectangle-tool",canvas_geometry::BEZIER_TOOL,"phenix.paths.fit-bezier",canvas_geometry::OUTLINE_TOOL,canvas_geometry::FILL_TOOL,
    canvas_layers::TOOL,canvas_layers::FRAME_TOOL,canvas_media::RESOURCE_TOOL,canvas_media::IMPORT,canvas_media::PDF_IMPORT,
];

/// A named preset selects a registered implementation without rewriting
/// authored geometry, custom bindings, or stored tool preferences.
pub struct ToolVariants {
    pub id: &'static str,
    pub label: &'static str,
    pub selector: &'static str,
    pub members: &'static [(&'static str,&'static str)],
}
const GUIDE_CIRCLE:&str="phenix.geometry.construct.circle";
const GUIDE_ELLIPSE:&str="phenix.geometry.construct.ellipse";
const CIRCLE:&str=canvas_geometry::TOOL;
const ELLIPSE:&str="phenix.geometry.ellipse-tool";
const ARC:&str="phenix.geometry.construct.arc";
const ELLIPTICAL_ARC:&str="phenix.geometry.construct.elliptical-arc";

pub const TOOL_FAMILIES: &[ToolVariants] = &[
    ToolVariants {id:"line",label:"Line",selector:"Bounds",members:&[
        ("phenix.geometry.construct.line","Segment"),
        ("phenix.geometry.construct.ray","Ray"),
        ("phenix.geometry.construct.infinite-line","Infinite"),
    ]},
    ToolVariants {id:"conic",label:"Ellipse",selector:"",members:&[
        (GUIDE_ELLIPSE,"Ellipse"),
        (GUIDE_CIRCLE,"Circle"),
        (ARC,"Arc"),
        (ELLIPTICAL_ARC,"Elliptical arc"),
    ]},
    ToolVariants {id:"art-conic",label:"Ellipse",selector:"",members:&[
        (ELLIPSE,"Ellipse"),
        (CIRCLE,"Circle"),
    ]},
    ToolVariants {id:"polygon",label:"Polygon",selector:"Constraint",members:&[
        ("phenix.geometry.construct.rectangle","Rectangle"),
        ("phenix.geometry.construct.square","Square"),
        ("phenix.geometry.construct.parallelogram","Parallelogram"),
        ("phenix.geometry.construct.quadrilateral","Free 4-sided"),
        (canvas_geometry::POLYGON_FREE_TOOL,"Free"),
        (canvas_geometry::REGULAR_POLYGON_TOOL,"Regular"),
        (canvas_geometry::EQUAL_POLYGON_TOOL,"Equal angles"),
    ]},
    ToolVariants {id:"extract",label:"Extract",selector:"Target",members:&[
        (canvas_geometry::SEGMENT_TOOL,"Curve segments"),
        (canvas_geometry::AREA_TOOL,"Area segments"),
    ]},
];

pub fn tool_variant(id:&str)->Option<(&'static ToolVariants,&'static str)> {
    TOOL_FAMILIES.iter().find_map(|family|family.members.iter()
        .find_map(|(member,label)|(*member==id).then_some((family,*label))))
}

/// Controls are orthogonal: each route keeps the other properties unchanged.
/// Keep the preset names in the catalog even if no button bears that name.
pub struct PresetAxis {
    pub key: &'static str,
    pub label: &'static str,
    pub options: [(&'static str,&'static str,&'static str);2],
}
pub fn preset_axes(id:&str)->Vec<PresetAxis>{
    let radii=|free,equal,free_icon,equal_icon|PresetAxis{
        key:"__preset_radii",label:"Radii",options:[("Free",free,free_icon),("Equal",equal,equal_icon)]
    };
    if [ELLIPSE,CIRCLE].contains(&id){
        return vec![radii(ELLIPSE,CIRCLE,ELLIPSE,CIRCLE)]
    }
    // Rows change bounds, columns change radii. Moving on one axis must
    // preserve the setting on the other axis, even from a named shortcut.
    let conics=[[GUIDE_ELLIPSE,GUIDE_CIRCLE],[ELLIPTICAL_ARC,ARC]];
    let Some((row,col))=conics.iter().enumerate().find_map(|(row,group)|
        group.iter().position(|&member|member==id).map(|col|(row,col)))
        else{return vec![]};
    let [full,arc]=[conics[0][col],conics[1][col]];
    vec![radii(conics[row][0],conics[row][1],GUIDE_ELLIPSE,GUIDE_CIRCLE),
        PresetAxis{key:"__preset_bounds",label:"Bounds",options:[("Full",full,full),("Arc",arc,arc)]}]
}

/// Keep settings whose meaning is unchanged when switching presets. Each
/// endpoint still owns its state when that endpoint is not present.
pub fn preset_shared_parameters(family:&str)->&'static [&'static str]{
    match family{
        "line"=>&["line_method","curve_angle","arrow_start","arrow_end"],
        "conic"=>&["start","end","sweep_direction"],
        "art-conic"=>&["color","width","opacity","solid_fill"],
        _=>&[],
    }
}

/// Presentation policy for changing the side count without exposing redundant
/// variants. Shortcuts retain their tool ID and are excluded from the selector.
pub struct PolygonVariant {
    pub sides: [u8;2],
    pub alias_for: Option<&'static str>,
    pub default_fallback: Option<&'static str>,
    pub side_fallbacks: &'static [(u8,&'static str)],
}

pub const POLYGON_SIDES: [u8;2]=[3,16];

pub fn polygon_variant(id:&str)->Option<PolygonVariant>{
    use canvas_geometry::{POLYGON_FREE_TOOL as FREE,REGULAR_POLYGON_TOOL as REGULAR,EQUAL_POLYGON_TOOL as EQUAL};
    let (sides,alias_for,default_fallback,side_fallbacks):(_,_,_,&[_])=match id{
        FREE|REGULAR=>(POLYGON_SIDES,None,None,&[]),
        EQUAL=>([5,POLYGON_SIDES[1]],None,None,&[
            (3,REGULAR),(4,"phenix.geometry.construct.rectangle"),
        ]),
        "phenix.geometry.construct.rectangle"|"phenix.geometry.construct.parallelogram"=>
            ([4,4],None,Some(FREE),&[]),
        "phenix.geometry.construct.square"=>([4,4],Some(REGULAR),Some(REGULAR),&[]),
        "phenix.geometry.construct.quadrilateral"=>([4,4],Some(FREE),Some(FREE),&[]),
        _=>return None,
    };
    Some(PolygonVariant{sides,alias_for,default_fallback,side_fallbacks})
}

pub fn browse_tool_label(id:&str)->Option<&'static str>{
    match id{
        "phenix.geometry.construct.oval"=>Some("Stadium"),
        "phenix.paths.construct.cubic"=>Some("Bézier"),
        _=>None,
    }
}

/// One catalog order for every presenter; the editor's registry and tool
/// semantics remain independent. Other composed tools fall back to stable IDs.
pub fn catalog_tools(contributions:&Contributions)->Vec<&dyn canvas_core::Tool>{
    let mut tools:Vec<_>=contributions.tools().collect();
    tools.sort_by_key(|tool|(
        ACTIVE_TOOLS.iter().position(|id|*id==tool.id()).unwrap_or(usize::MAX),
        tool.id()));
    tools
}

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
    assert_eq!(catalog_tools(&active).iter().map(|t|t.id()).collect::<Vec<_>>(),ACTIVE_TOOLS);
    let dev_order:Vec<_>=catalog_tools(&full).iter().map(|t|t.id()).collect();
    assert_eq!(&dev_order[..ACTIVE_TOOLS.len()],ACTIVE_TOOLS);
    let deferred=["phenix.geometry.measurement-frame-tool","phenix.geometry.calibrate",canvas_table::TOOL,canvas_ink::SPLIT];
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
pub const DEFAULT_SHORTCUTS:&[&str]=&[
    canvas_ink::TOOL,canvas_ink::ERASE,"phenix.geometry.construct.line",
    canvas_selection::SELECT,canvas_layers::TOOL,canvas_diagram::TOOL,canvas_text::TOOL,
];

/// Project registered tools into the standard UI taxonomy without changing
/// the contributors' original grouping or their persisted tool identities.
pub fn geometry_mode(group:&str)->Option<&'static str>{
    match group{
        "canvas.construction.references"=>Some("construct"),
        "phenix.geometry.shapes"=>Some("draw"),
        _=>None,
    }
}
pub const GEOMETRY_GROUP:&str="phenix.geometry.tools";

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
        let mut paste=Binding::new(&[modifier,"key.v"],&[],Mode::Action,"app.paste",40);
        paste.exact_modifiers=true;
        paste.input=format!(r#"{{"target":"{}","input":{{"context":"paste"}}}}"#,canvas_selection::SELECT)
            .parse().expect("static clipboard command");
        bindings.push(paste);
        for (key,operation) in [("key.a","all"),("key.c","copy"),("key.x","cut"),("key.d","duplicate")] {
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
