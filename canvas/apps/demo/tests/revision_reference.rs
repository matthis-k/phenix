//! Revision-independent workload: copied unchanged into the baseline worktree.
use canvas_core::{Document,Editor,Point,PointerSample};
use serde_json::json;
use std::{hint::black_box,time::Instant};

fn reference(name:&str,iterations:usize,mut op:impl FnMut()){
    for _ in 0..5{op();}
    let mut runs=[0u128;5];
    for run in &mut runs{
        let start=Instant::now();
        for _ in 0..iterations{op();}
        *run=start.elapsed().as_nanos()/iterations as u128;
    }
    runs.sort_unstable();
    println!("canvas_bench scenario={name} iterations={iterations} ns_per_op={}",runs[2]);
}
fn stroke(n:usize)->Vec<PointerSample>{
    (0..n).map(|i|{
        let x=30.+i as f64*1.7;
        PointerSample::new(Point::new(x,75.+(x/7.).sin()*12.),0.15+(i%17) as f64*0.05)
    }).collect()
}
#[test]
#[ignore="release-mode revision comparison"]
fn revision_reference(){
    let mut e=Editor::new(Document::default(),canvas_standard::contributions().unwrap()).unwrap();
    for i in 0..100{
        let x=(i%10) as f64*100.+50.;
        let y=(i/10) as f64*100.+50.;
        e.apply(canvas_geometry::TOOL,0,json!({"center":{"x":x,"y":y},"radius":15.})).unwrap();
        let samples=[PointerSample::new(Point::new(x-20.,y+25.),0.3),PointerSample::new(Point::new(x+20.,y+25.),0.7)];
        e.apply_gesture(canvas_ink::TOOL,0,&samples).unwrap();
    }
    assert_eq!(e.render().unwrap().groups.len(),200);
    let samples=stroke(128);
    for (name,tool) in [
        ("mixed_pen",canvas_ink::TOOL),
        ("mixed_pencil",canvas_ink::PENCIL),
        ("mixed_eraser",canvas_ink::ERASE),
        ("mixed_selection","phenix.selection.select"),
        ("mixed_circle",canvas_geometry::TOOL),
        ("mixed_pan","phenix.navigation.pan"),
    ]{
        reference(name,30,||{black_box(e.preview(tool,&samples).unwrap());});
    }
    let long=stroke(2048);
    reference("long_pen_full",30,||{black_box(e.preview(canvas_ink::TOOL,&long).unwrap());});
    let textured=stroke(512);
    reference("long_pencil_full",15,||{black_box(e.preview(canvas_ink::PENCIL,&textured).unwrap());});
    reference("warm_scene_200",30,||{black_box(e.render().unwrap());});
    let pair=[PointerSample::new(Point::new(20.,30.),0.4),PointerSample::new(Point::new(60.,80.),0.8)];
    reference("commit_undo_200",30,||{
        assert!(e.apply_gesture(canvas_ink::TOOL,0,&pair).unwrap());
        assert!(e.undo());
    });
}
