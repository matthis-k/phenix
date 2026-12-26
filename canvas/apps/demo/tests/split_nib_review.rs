use canvas_core::notebook::Notebook;
use canvas_core::{Color,Document,Editor,Point,PointerSample,Primitive,Result};
use serde_json::json;

fn colors(primitives:&[Primitive])->Vec<Color>{
    primitives.iter().filter_map(|p|match p{Primitive::Ribbon{color,..}=>Some(*color),_=>None}).collect()
}

#[test]
fn development_split_nib_preserves_both_colors_when_reopened_in_the_app()->Result<()>{
    let tool=canvas_ink::SPLIT;
    let mut e=Editor::new(Document::default(),canvas_standard::development_contributions()?)?;
    assert!(!e.contributions().is_approved(tool));
    e.apply(tool,0,json!({"settings":{"color":[27,120,240],"secondary_color":[240,71,38],"width":18.}}))?;
    let expected=vec![Color(27,120,240),Color(240,71,38)];
    let samples=[PointerSample::new(Point::new(40.,90.),0.4),PointerSample::new(Point::new(120.,90.),0.95),
        PointerSample::new(Point::new(180.,40.),0.7)];
    let preview=e.preview(tool,&samples)?;
    let marks=colors(&preview.paths);
    let groups:Vec<_>=preview.groups.iter().flat_map(|(_,p)|colors(p)).collect();
    assert!(marks==expected||groups==expected);
    assert!(e.document().objects().is_empty());
    assert!(e.apply_gesture(tool,0,&samples)?);
    let scene=e.render()?;
    assert_eq!(colors(&scene.groups.last().unwrap().1),expected);
    let original=&e.document().objects()[0];
    assert_eq!(original.payload["color"],json!([27,120,240]));
    assert_eq!(original.payload["secondary_color"],json!([240,71,38]));
    e.apply(tool,0,json!({"settings":{"secondary_color":[7,31,96]}}))?;
    let panel=e.parameter_panel(tool)?.unwrap();
    assert_eq!(panel.values["color"],json!([27,120,240]));
    assert_eq!(panel.values["secondary_color"],json!([7,31,96]));
    assert_eq!(colors(&e.render()?.groups[0].1),expected,"editing the tool must not recolor a saved stroke");
    let path=std::env::temp_dir().join(format!("phenix-split-nib-review-{}.canvas",std::process::id()));
    let _=std::fs::remove_file(&path);
    Notebook::create_with_document(&path,Default::default(),e.document())?;
    let reopened=Notebook::open(&path)?.active_page()?.document;
    std::fs::remove_file(path)?;
    assert_eq!(&reopened,e.document());
    let product=canvas_standard::contributions()?;
    assert!(!product.tool_ids().any(|id|id==tool));
    assert!(product.workspaces().all(|w|!w.tools.iter().any(|id|id==tool)));
    let reopened=Editor::new(reopened,product)?;
    assert_eq!(colors(&reopened.render()?.groups[0].1),expected);
    Ok(())
}
