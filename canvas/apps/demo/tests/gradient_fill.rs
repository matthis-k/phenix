use canvas_core::notebook::Notebook;
use canvas_core::{Document, Editor, PathPaint, Point, Primitive, Result, scenario_samples};
use canvas_geometry::FILL_TOOL as FILL;
use serde_json::json;

fn editor() -> Result<Editor> {
    let mut e=Editor::new(Document::default(),canvas_standard::contributions()?)?;
    e.set_screen_extent(800.,600.)?;
    for (a,b) in [((100,100),(500,100)),((500,100),(500,420)),((500,420),(100,420)),
        ((100,420),(100,100)),((300,100),(300,420))] {
        e.apply("phenix.geometry.construct.line",0,json!({"start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}))?;
    }
    Ok(e)
}
fn gesture(e:&mut Editor,xy:&[(f64,f64)])->Result<bool>{
    let points:Vec<_>=xy.iter().map(|&(x,y)|Point::new(x,y)).collect();
    e.apply_gesture(FILL,0,&scenario_samples("mouse",&points))
}
fn count(e:&Editor)->usize {e.document().objects().iter().filter(|o|o.type_id==FILL).count()}
fn selected(e:&Editor)->u64{*e.selection().first().unwrap()}
fn paint(e:&Editor,id:u64)->PathPaint {
    serde_json::from_value(e.document().object(id).unwrap().payload["paint"].clone()).unwrap()
}
fn update(e:&mut Editor,key:&str,v:serde_json::Value)->Result<()> {e.update_parameter(FILL,key,v)?;Ok(())}

#[test]
fn confirm_does_not_duplicate_a_filled_face_and_the_next_face_is_independent()->Result<()>{
    let mut e=editor()?;
    assert!(gesture(&mut e,&[(165.,160.)])?);
    let first=selected(&e);
    assert_eq!(count(&e),1);
    assert!(e.interaction_status(FILL)?.unwrap().confirm.is_none());
    assert!(!e.apply(FILL,0,json!({"source":first}))?);
    assert!(!gesture(&mut e,&[(160.,190.)])?);
    assert_eq!(selected(&e),first);
    assert!(gesture(&mut e,&[(365.,160.)])?);
    assert_eq!(count(&e),2);
    assert_ne!(selected(&e),first);
    assert!(e.undo());
    assert_eq!(count(&e),1);
    assert!(e.document().object(first).is_some());
    Ok(())
}

#[test]
fn ray_ramp_handles_and_independent_band_width_round_trip()->Result<()>{
    let mut e=editor()?;
    update(&mut e,"fill_mode",json!("linear"))?;
    update(&mut e,"color",json!([220,50,20]))?;
    update(&mut e,"color_end",json!([40,90,220]))?;
    update(&mut e,"opacity_end",json!(0.))?;
    assert!(gesture(&mut e,&[(150.,160.)])?);
    let id=selected(&e);
    let PathPaint::Linear{a,b,stops}=paint(&e,id)else{panic!("linear fill expected")};
    assert_eq!((a,b),(Point::new(0.1,0.5),Point::new(0.9,0.5)));
    assert_eq!(stops[1].rgba,[40,90,220,0]);
    let samples=scenario_samples("mouse",&[Point::new(280.,260.),Point::new(285.,200.)]);
    let preview=e.preview(FILL,&samples)?;
    assert!(preview.hidden_objects.contains(&id));
    assert!(preview.groups.iter().any(|(_,p)|matches!(&p[0],Primitive::PaintedPath{paint:PathPaint::Linear{..},..})));
    assert!(gesture(&mut e,&[(280.,260.),(285.,200.)])?);
    let PathPaint::Linear{b:moved,..}=paint(&e,id)else{panic!()};
    assert!(moved.y<b.y && moved.x>b.x);
    assert!(e.undo());
    assert_eq!(paint(&e,id),PathPaint::Linear{a,b,stops});
    assert!(e.redo());
    assert!(!gesture(&mut e,&[(150.,160.)])?);
    assert_eq!(selected(&e),id);
    update(&mut e,"fill_mode",json!("radial"))?;
    assert!(gesture(&mut e,&[(270.,228.),(260.,210.)])?);
    assert!(matches!(paint(&e,id),PathPaint::Radial{b,..} if b.y<0.4));
    update(&mut e,"fill_mode",json!("band"))?;
    assert!(gesture(&mut e,&[(200.,288.),(200.,308.)])?);
    let expected=paint(&e,id);
    assert!(matches!(expected,PathPaint::Band{a,b,width,..} if a==Point::new(0.15,0.5)&&b==Point::new(0.85,0.5)&&width>0.20));
    let path=std::env::temp_dir().join(format!("canvas-gradient-reopen-{}.canvas",std::process::id()));
    let _=std::fs::remove_file(&path);
    Notebook::create_with_document(&path,Default::default(),e.document())?;
    let reopened=Editor::new(Notebook::open(&path)?.active_page()?.document,canvas_standard::contributions()?)?;
    std::fs::remove_file(path)?;
    assert_eq!(paint(&reopened,id),expected);
    Ok(())
}

#[test]
fn color_pins_add_recolor_move_remove_and_undo()->Result<()>{
    let mut e=editor()?;
    update(&mut e,"fill_mode",json!("pins"))?;
    assert!(gesture(&mut e,&[(165.,160.)])?);
    let id=selected(&e);
    assert!(matches!(paint(&e,id),PathPaint::Pins{pins} if pins.len()==2));
    assert!(gesture(&mut e,&[(200.,200.)])?);
    assert!(matches!(paint(&e,id),PathPaint::Pins{pins} if pins.len()==3 && pins[2].point.y==0.3125));
    update(&mut e,"color",json!([221,42,19]))?;
    update(&mut e,"opacity",json!(0.5))?;
    assert!(matches!(paint(&e,id),PathPaint::Pins{pins} if pins[2].rgba==[221,42,19,128] && pins[0].rgba!=pins[2].rgba));
    assert!(gesture(&mut e,&[(200.,200.),(103.,102.)])?);
    assert!(matches!(paint(&e,id),PathPaint::Pins{pins} if pins[2].point==Point::ZERO));
    let remove=e.interaction_status(FILL)?.unwrap().secondary.unwrap().input;
    assert!(e.apply(FILL,0,remove)?);
    assert!(matches!(paint(&e,id),PathPaint::Pins{pins} if pins.len()==2));
    assert!(e.undo());
    assert!(matches!(paint(&e,id),PathPaint::Pins{pins} if pins.len()==3));
    Ok(())
}

#[test]
fn sweep_preserves_previously_filled_face_membership()->Result<()>{
    let mut e=editor()?;
    assert!(gesture(&mut e,&[(165.,160.)])?);
    let first=selected(&e);
    let previous=e.document().object(first).unwrap().payload.clone();
    assert!(gesture(&mut e,&[(165.,180.),(370.,180.)])?);
    let second=selected(&e);
    assert_eq!(count(&e),2);
    assert_eq!(e.document().object(first).unwrap().payload,previous);
    // Neither existing face receives overlapping output when visited again.
    assert!(!gesture(&mut e,&[(165.,180.)])?);
    assert_eq!(selected(&e),first);
    assert!(!gesture(&mut e,&[(365.,180.)])?);
    assert_eq!(selected(&e),second);
    Ok(())
}
