//! Observational release-mode microbenchmark; no hardware-dependent threshold.
//! cargo run --release --locked -p canvas-demo --example sparse_commit
use canvas_core::{Document, Editor, Point, PointerSample, Result, Transform};
use std::time::Instant;

fn main() -> Result<()> {
    let tool = canvas_ink::TOOL;
    let input = [
        PointerSample::new(Point::new(30., 20.), 0.3),
        PointerSample::new(Point::new(45., 30.), 0.5),
        PointerSample::new(Point::new(65., 40.), 0.8),
        PointerSample::new(Point::new(80., 50.), 0.6),
    ];
    let mut seed = Editor::new(Document::default(), canvas_standard::contributions()?)?;
    seed.apply_gesture_incremental(tool, 0, &input, None)?;
    let ink = &seed.document().objects()[0];
    println!("offscreen_objects\tmedian_commit_ms\tp95_commit_ms");
    for count in [100, 1_000, 10_000] {
        let mut d = Document::default();
        for n in 0..count {
            let at = Point::new(10_000. + n as f64 * 80., 20_000.);
            d.insert_placed(0, &ink.type_id, ink.schema, (*ink.payload).clone(),
                vec![], Transform::translation(at))?;
        }
        let mut e = Editor::new(d, canvas_standard::contributions()?)?;
        let mut times = Vec::new();
        for i in 0..24 {
            let start = Instant::now();
            let changed = e.apply_gesture_incremental(tool, 0, &input, None)?;
            let elapsed = start.elapsed().as_secs_f64() * 1_000.;
            assert!(changed);
            assert_eq!(e.last_changes().unwrap().objects.len(), 1);
            assert!(e.undo());
            assert_eq!(e.document().objects().len(), count);
            if i>=3 {times.push(elapsed);}
        }
        times.sort_unstable_by(f64::total_cmp);
        println!("{count}\t{:.3}\t{:.3}", times[10], times[19]);
    }
    Ok(())
}
