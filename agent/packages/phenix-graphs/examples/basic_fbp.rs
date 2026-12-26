//! Two local closure components, including a genuinely zero-output sink.
use phenix_graph::{component::ComponentDef, network::NetworkBuilder, runtime::SessionState};
use std::{
    num::NonZeroUsize,
    sync::{Arc, Mutex},
};

fn main() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let collected = seen.clone();
    let mut b = NetworkBuilder::new();
    let map = b
        .add(
            "double",
            Arc::new(ComponentDef::map(|n: i64| format!("value: {}", n * 2))),
        )
        .unwrap();
    let sink = b
        .add(
            "sink",
            Arc::new(ComponentDef::sink(move |text: &String| {
                println!("{text}");
                collected.lock().unwrap().push(text.clone());
            })),
        )
        .unwrap();
    let capacity = NonZeroUsize::new(1).unwrap();
    b.expose_input("numbers", map.input::<i64>("input").unwrap(), capacity)
        .unwrap();
    b.connect(
        map.output::<String>("output").unwrap(),
        sink.input::<String>("input").unwrap(),
        capacity,
    )
    .unwrap();
    let mut session = b.build().unwrap().compile().unwrap().start();
    for n in 1..=3_i64 {
        session.inject_local("numbers", n).unwrap();
        session.run_until_idle(64);
    }
    session.close_input("numbers").unwrap();
    assert_eq!(session.run_until_idle(64).state, SessionState::Completed);
    assert_eq!(*seen.lock().unwrap(), ["value: 2", "value: 4", "value: 6"]);
}

#[test]
fn closure_pipeline_terminates() {
    main();
}
