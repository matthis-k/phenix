use super::*;
use canvas_core::{Color, NamedSwatch, Point};

fn palette(slots:&[(&str,&str,[u8;3])])->Result<NamedPalette>{
    NamedPalette::new(slots.iter().map(|(key,label,rgb)|((*key).into(),NamedSwatch{label:(*label).into(),rgb:*rgb})).collect())
}
fn fresh_path(kind:&str)->PathBuf{
    std::env::temp_dir().join(format!("canvas-named-color-{kind}-{}-{}.canvas",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()))
}
fn render_rgb(editor:&Editor,id:u64)->Result<Vec<Color>>{
    let scene=editor.render_subset(&BTreeSet::from([id]))?;
    Ok(scene.groups.iter().flat_map(|(_,paths,_)|paths).flat_map(|path|match path{
        Primitive::Ribbon{color,..}=>vec![*color],
        Primitive::Path{fill,stroke,..}=>fill.iter().copied().chain(stroke.iter().map(|s|s.color)).collect(),
        _=>vec![],
    }).collect())
}
fn render_ids(wire:&Value)->Vec<u64>{
    wire["groups"].as_array().unwrap().iter().filter_map(|g|g["object"].as_u64()).collect()
}
const RED:[u8;3]=[220,27,52];
const GREEN:[u8;3]=[15,175,45];
const BLUE:[u8;3]=[40,50,235];

#[test]
fn named_palette_literal_resolution_history_reopen_and_delta()->Result<()>{
    let file=fresh_path("history");
    let mut s=Session::open(file.clone())?;
    let samples=[PointerSample::new(Point::new(10.,20.),0.7),PointerSample::new(Point::new(60.,27.),0.8)];
    s.editor.update_parameter(canvas_ink::TOOL,"color",json!(RED))?;
    for _ in 0..3{s.commit(canvas_ink::TOOL,&samples)?;}
    let ids=s.editor.document().objects().iter().map(|o|o.id).collect::<Vec<_>>();
    let (a,b,literal)=(ids[0],ids[1],ids[2]);
    assert!(s.editor.set_named_color_binding(a,Some("A"))?);
    assert!(s.editor.set_named_color_binding(b,Some("B"))?);
    let authored=s.editor.document().object(a).unwrap().payload.clone();
    assert!(s.editor.set_named_palette(palette(&[("A","Ink",RED),("B","Accent",BLUE),("C","Paper",[255;3])])?)?);
    assert_eq!(render_ids(&s.scene_update(canvas_ink::TOOL,true)?),ids);
    assert_eq!(render_rgb(&s.editor,a)?,vec![Color(220,27,52)]);
    assert_eq!(render_rgb(&s.editor,b)?,vec![Color(40,50,235)]);
    assert_eq!(render_rgb(&s.editor,literal)?,vec![Color(220,27,52)]);

    // Label edit and paper-only recolor publish no committed artwork;
    // switching an exact key updates only that object, not literal ink.
    assert!(s.editor.set_named_palette(palette(&[("A","New label",RED),("B","Accent",BLUE),("C","Paper",[100;3])])?)?);
    assert!(render_ids(&s.scene_update(canvas_ink::TOOL,false)?).is_empty());
    assert!(s.editor.set_named_palette(palette(&[("A","New label",GREEN),("B","Accent",RED),("C","Paper",[255,250,10])])?)?);
    assert_eq!(render_ids(&s.scene_update(canvas_ink::TOOL,false)?),[a,b]);
    assert_eq!(render_rgb(&s.editor,a)?,vec![Color(15,175,45)]);
    assert_eq!(render_rgb(&s.editor,b)?,vec![Color(220,27,52)]);
    assert_eq!(render_rgb(&s.editor,literal)?,vec![Color(220,27,52)]);
    assert!(std::sync::Arc::ptr_eq(&authored,&s.editor.document().object(a).unwrap().payload));

    // The consumer skips revisions, so the fallback snapshot path must
    // still recolor A; casing or equal hues cannot silently relink.
    s.editor.set_named_palette(palette(&[("a","Not A",BLUE),("B","Accent",RED)])?)?;
    assert!(s.editor.undo());
    assert!(s.editor.redo());
    assert_eq!(render_ids(&s.scene_update(canvas_ink::TOOL,false)?),[a]);
    let status=s.editor.contributions().resolved_named_color(s.editor.document().object(a).unwrap(),s.editor.document().named_palette()).unwrap();
    assert!(!status.mapped);
    assert_eq!(status.color,Color(220,27,52));
    assert!(s.editor.undo());
    assert_eq!(render_ids(&s.scene_update(canvas_ink::TOOL,false)?),[a]);
    assert_eq!(render_rgb(&s.editor,a)?,vec![Color(15,175,45)]);

    let rev=s.editor.document_revision();
    assert!(s.editor.set_named_color_binding(a,Some(" invalid ")).is_err());
    assert_eq!(s.editor.document_revision(),rev);
    s.save()?;
    let opened=Session::open(file.clone())?;
    assert_eq!(opened.editor.document(),s.editor.document());
    assert_eq!(render_rgb(&opened.editor,a)?,vec![Color(15,175,45)]);
    assert!(canvas_core::svg(&opened.editor.render()?,100,100).contains("#0faf2d"));
    std::fs::remove_file(file)?;
    Ok(())
}

#[test]
fn named_graphite_palette_changes_contact_rgb_only_and_clipboard_preserves_key()->Result<()>{
    let mut src=Session::open(fresh_path("graphite"))?;
    let mut dst=Session::open(fresh_path("paste"))?;
    let samples=[PointerSample::new(Point::new(10.,20.),0.7),PointerSample::new(Point::new(45.,26.),0.8)];
    src.commit(canvas_ink::PENCIL,&samples)?;
    let id=src.editor.document().objects()[0].id;
    let base=src.editor.document().object(id).unwrap().payload["color"].clone();
    src.editor.set_named_color_binding(id,Some("Graphite slot"))?;
    let contacts=|s:&Session,id|{
        s.editor.contributions().contact_segments(s.editor.document().object(id).unwrap(),s.editor.document().named_palette())
    };
    let before=contacts(&src,id)?.ok_or("missing native graphite contacts")?;
    src.editor.set_named_palette(palette(&[("Graphite slot","Red",RED)])?)?;
    let after=contacts(&src,id)?.unwrap();
    assert!(!before.is_empty());
    assert_eq!(before.len(),after.len());
    for (mut a,b) in before.into_iter().zip(after){
        assert_eq!(b.material[..3],RED.map(|x|x as f32/255.));
        a.material[..3].copy_from_slice(&b.material[..3]);
        assert_eq!(a,b);
    }
    assert!(render_rgb(&src.editor,id)?.iter().all(|c|*c==Color(220,27,52)));
    src.editor.apply("phenix.selection.select",0,json!({"context":"copy","ids":[id]}))?;
    dst.editor.set_clipboard(src.editor.clipboard().cloned());
    dst.editor.apply("phenix.selection.select",0,json!({"context":"paste"}))?;
    let pasted=&dst.editor.document().objects()[0];
    assert_eq!(pasted.payload["color_slot"],"Graphite slot");
    assert_eq!(pasted.payload["color"],base);
    let id=pasted.id;
    assert!(!dst.editor.contributions().resolved_named_color(pasted,dst.editor.document().named_palette()).unwrap().mapped);
    dst.editor.set_named_palette(palette(&[("Graphite slot","Named Blue",BLUE)])?)?;
    assert_eq!(contacts(&dst,id)?.unwrap()[0].material[..3],BLUE.map(|x|x as f32/255.));
    Ok(())
}

#[test]
fn named_active_preset_switch_reverses_paper_and_preview_without_changing_authored_color()->Result<()>{
    let mut s=Session::open(fresh_path("presets"))?;
    let make=|active:&str|->Result<canvas_core::PaintCatalog>{
        Ok(canvas_core::PaintCatalog{
            presets:std::sync::Arc::new(BTreeMap::from([
                ("Day".into(),palette(&[("A","Ink",RED),("C","Paper",[250,240,208])])?),
                ("Night".into(),palette(&[("A","Ink",GREEN),("C","Paper",[36,56,91])])?),
            ])),
            active:Some(active.into()),paper:Some(canvas_core::PaperPaint{slot:Some("C".into()),fallback:[255;3]}),pattern:None,page_pattern:None,
        })
    };
    let samples=[PointerSample::new(Point::new(10.,20.),0.7),PointerSample::new(Point::new(60.,27.),0.8)];
    s.editor.set_paint_catalog(make("Day")?)?;
    s.editor.apply(canvas_ink::TOOL,0,json!({"settings":{"color":RED,"color_slot":"A"}}))?;
    s.commit(canvas_ink::TOOL,&samples)?;
    let linked=s.editor.document().objects()[0].id;
    s.editor.update_parameter(canvas_ink::TOOL,"color",json!(RED))?;
    s.commit(canvas_ink::TOOL,&samples)?;
    let fixed=&s.editor.document().objects()[1];
    assert!(fixed.payload.get("color_slot").is_none());
    assert_eq!(s.editor.document().object(linked).unwrap().payload["color_slot"],"A");
    assert_eq!(s.editor.document().object(linked).unwrap().payload["color"],json!(RED));
    s.scene_update(canvas_ink::TOOL,true)?;
    s.editor.set_paint_catalog(make("Night")?)?;
    assert_eq!(render_ids(&s.scene_update(canvas_ink::TOOL,false)?),[linked]);
    let paper=|editor:&Editor|editor.document().paint_catalog().paper.as_ref().unwrap().resolve(editor.document().named_palette());
    assert_eq!(paper(&s.editor),[36,56,91]);
    assert_eq!(render_rgb(&s.editor,linked)?,vec![Color(15,175,45)]);
    assert!(s.editor.undo());
    assert_eq!(render_ids(&s.scene_update(canvas_ink::TOOL,false)?),[linked]);
    assert_eq!(paper(&s.editor),[250,240,208]);
    assert_eq!(render_rgb(&s.editor,linked)?,vec![Color(220,27,52)]);
    Ok(())
}
