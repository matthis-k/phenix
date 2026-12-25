//! Ordinary plugins author and splice high-level agent stages.
//! Deterministic string stages prove topology and authority, not LLM features.
use phenix_graph::{
    ComponentDef, GraphOrigin, Value,
    compose::{Composer, ConnectionKey, Edit, NetworkPatch, Registration},
    network::{ConnectionDef, PortPath},
};
use std::{num::NonZeroUsize, sync::Arc};

fn capacity() -> NonZeroUsize {
    NonZeroUsize::new(2).unwrap()
}

fn stage(name: &'static str) -> Arc<ComponentDef> {
    Arc::new(ComponentDef::map::<String, String, _>(move |input| {
        format!("{name}[{input}]")
    }))
}

fn path(component: &str, port: &str) -> PortPath {
    PortPath {
        process: component.to_owned(),
        port: port.to_owned(),
    }
}

fn edge(from: &str, to: &str) -> ConnectionDef {
    ConnectionDef {
        from: path(from, "output"),
        to: path(to, "input"),
        capacity: capacity(),
    }
}

fn key(from: &str, to: &str) -> ConnectionKey {
    ConnectionKey::new(path(from, "output"), path(to, "input"))
}

fn registration(id: &str, dependencies: &[&str], edits: Vec<Edit>) -> Registration {
    Registration::new(
        id,
        dependencies.iter().map(|id| (*id).to_owned()),
        GraphOrigin::default(),
        NetworkPatch::new(edits),
    )
}

fn execute(composer: &Composer) -> String {
    let mut session = composer.compiled().start();
    session
        .inject("prompt", Value::local(String::from("Q")))
        .unwrap();
    let result = session.run_until_idle(128);
    assert!(!result.budget_exhausted);
    let packet = session.take_output("reply").unwrap().unwrap();
    packet.value().borrow::<String>().unwrap().clone()
}

#[test]
fn a_preset_and_independent_plugins_edit_agent_semantics() {
    // An empty network has no distinguished agent component.
    let mut composer = Composer::default();
    assert!(composer.compiled().processes().is_empty());

    let mut preset: Vec<_> = ["memory", "model", "tools", "reply"]
        .map(|name| Edit::add(name, stage(name)))
        .into();
    for (from, to) in [("memory", "model"), ("model", "tools"), ("tools", "reply")] {
        preset.push(Edit::Connect(edge(from, to)));
    }
    preset.extend([
        Edit::expose_input("prompt", [path("memory", "input")], capacity()),
        Edit::expose_output("reply", path("reply", "output")),
    ]);
    composer
        .register(registration("preset", &[], preset))
        .unwrap();
    assert_eq!(execute(&composer), "reply[tools[model[memory[Q]]]]");

    // Two plugins that do not know each other each add one stage.
    let splice = |id: &'static str, anchor: ConnectionKey| {
        let edits = vec![
            Edit::add(id, stage(id)),
            Edit::Splice {
                anchor,
                input: path(id, "input"),
                output: path(id, "output"),
            },
        ];
        registration(id, &["preset"], edits)
    };
    composer
        .register(splice("redaction", key("tools", "reply")))
        .unwrap();
    composer
        .register(splice("compaction", key("memory", "model")))
        .unwrap();
    assert_eq!(
        execute(&composer),
        "reply[redaction[tools[model[compaction[memory[Q]]]]]]"
    );
}
