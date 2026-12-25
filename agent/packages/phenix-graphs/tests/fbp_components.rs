use phenix_graph::network::{NetworkBuilder, NetworkDef, NetworkError};
use phenix_graph::process::{Process, ProcessContext, ProcessFactory, Step};
use phenix_graph::{ComponentDef, Interface, PortDef};
use std::cell::Cell;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Noop;
impl Process for Noop {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        Ok(Step::Finished)
    }
}
fn factory() -> Arc<dyn ProcessFactory> {
    Arc::new(|| Noop)
}
fn cap(value: usize) -> NonZeroUsize {
    NonZeroUsize::new(value).unwrap()
}
fn io() -> Arc<Interface> {
    Arc::new(
        Interface::new(
            [PortDef::local::<i64>("in")],
            [PortDef::local::<i64>("out")],
        )
        .unwrap(),
    )
}
fn primitive() -> Arc<ComponentDef> {
    Arc::new(ComponentDef::primitive(io(), factory()))
}
#[test]
fn projection_identifier_is_not_an_incomplete_boundary_reason() {
    let mut builder = NetworkBuilder::new();
    let leaf = builder.node("leaf", io(), factory()).unwrap();
    let output = leaf.output::<i64>("out").unwrap();
    builder
        .expose_output("incomplete public boundary", output.clone())
        .unwrap();
    let error = builder
        .expose_output("incomplete public boundary", output)
        .unwrap_err();
    assert_eq!(
        error,
        NetworkError::InvalidProjection("incomplete public boundary".into())
    );
    assert_ne!(error, NetworkError::IncompletePublicBoundary);
}
fn paths(network: &phenix_graph::CompiledNetwork) -> Vec<&str> {
    network
        .processes()
        .iter()
        .map(|process| process.path())
        .collect()
}

#[test]
fn zero_input_zero_output_sources_sinks_and_multioutput_are_native() {
    let mut builder = NetworkBuilder::new();
    let empty = builder
        .node("empty", Arc::new(Interface::default()), factory())
        .unwrap();
    let source = builder
        .node(
            "source",
            Arc::new(
                Interface::new(
                    [],
                    [
                        PortDef::local::<i64>("left"),
                        PortDef::local::<String>("right"),
                    ],
                )
                .unwrap(),
            ),
            factory(),
        )
        .unwrap();
    let sink = builder
        .node(
            "sink",
            Arc::new(
                Interface::new(
                    [
                        PortDef::local::<i64>("numbers"),
                        PortDef::local::<String>("text"),
                    ],
                    [],
                )
                .unwrap(),
            ),
            factory(),
        )
        .unwrap();
    builder
        .connect(
            source.output::<i64>("left").unwrap(),
            sink.input::<i64>("numbers").unwrap(),
            cap(1),
        )
        .unwrap();
    builder
        .connect(
            source.output::<String>("right").unwrap(),
            sink.input::<String>("text").unwrap(),
            cap(2),
        )
        .unwrap();
    builder.start(&source).unwrap();
    builder.start(&empty).unwrap();
    assert!(matches!(
        builder.start(&sink),
        Err(NetworkError::InvalidSource(_))
    ));
    assert!(empty.input::<()>("in").is_err());
    assert!(empty.output::<()>("out").is_err());
    let compiled = builder.build().unwrap().compile().unwrap();
    assert!(compiled.interface().inputs().is_empty());
    assert!(compiled.interface().outputs().is_empty());
    assert_eq!(paths(&compiled), ["empty", "sink", "source"]);
    assert_eq!(compiled.source_starts(), [0, 2]);
    assert_eq!(compiled.connections().len(), 2);
}

#[test]
fn builder_scope_is_checked_for_connect_export_and_start() {
    let mut a = NetworkBuilder::new();
    let mut b = NetworkBuilder::new();
    let a_node = a.node("same", io(), factory()).unwrap();
    let b_node = b.node("same", io(), factory()).unwrap();
    assert!(matches!(
        b.connect(
            a_node.output::<i64>("out").unwrap(),
            b_node.input::<i64>("in").unwrap(),
            cap(1)
        ),
        Err(NetworkError::ForeignScope)
    ));
    assert!(matches!(
        b.expose_input("request", a_node.input::<i64>("in").unwrap(), cap(1)),
        Err(NetworkError::ForeignScope)
    ));
    assert!(matches!(
        b.expose_output("result", a_node.output::<i64>("out").unwrap()),
        Err(NetworkError::ForeignScope)
    ));
    assert!(matches!(b.start(&a_node), Err(NetworkError::ForeignScope)));
    let b = b.build().unwrap();
    assert!(b.connections().is_empty());
    assert!(b.interface().inputs().is_empty());
    assert!(b.interface().outputs().is_empty());
}

#[test]
fn conflicting_projections_reject_without_overwriting_the_first_declaration() {
    let mut builder = NetworkBuilder::new();
    let a = builder.add("a", primitive()).unwrap();
    let b = builder.add("b", primitive()).unwrap();
    builder
        .expose_input("request", a.input::<i64>("in").unwrap(), cap(1))
        .unwrap();
    assert!(
        builder
            .expose_input("request", a.input::<i64>("in").unwrap(), cap(1))
            .is_err()
    );
    assert!(
        builder
            .expose_input("request", b.input::<i64>("in").unwrap(), cap(2))
            .is_err()
    );
    builder
        .expose_output("result", a.output::<i64>("out").unwrap())
        .unwrap();
    assert!(
        builder
            .expose_output("result", b.output::<i64>("out").unwrap())
            .is_err()
    );
    let definition = builder.build().unwrap();
    assert_eq!(definition.input_projections()["request"].targets.len(), 1);
    assert_eq!(definition.output_projections()["result"].process, "a");
}

#[test]
fn physical_data_cycles_and_self_feedback_are_not_recursive_definitions() {
    let mut builder = NetworkBuilder::new();
    let a = builder.add("a", primitive()).unwrap();
    let b = builder.add("b", primitive()).unwrap();
    builder
        .connect(
            a.output::<i64>("out").unwrap(),
            a.input::<i64>("in").unwrap(),
            cap(1),
        )
        .unwrap();
    builder
        .connect(
            a.output::<i64>("out").unwrap(),
            b.input::<i64>("in").unwrap(),
            cap(2),
        )
        .unwrap();
    builder
        .connect(
            b.output::<i64>("out").unwrap(),
            a.input::<i64>("in").unwrap(),
            cap(3),
        )
        .unwrap();
    let compiled = builder.build().unwrap().compile().unwrap();
    assert_eq!(compiled.processes().len(), 2);
    assert_eq!(compiled.connections().len(), 3);
    assert!(compiled.source_starts().is_empty());
}

struct Counter(Cell<usize>);
impl Process for Counter {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        self.0.set(self.0.get() + 1);
        if self.0.get() == 1 {
            Ok(Step::Yield)
        } else {
            Ok(Step::Finished)
        }
    }
}

#[test]
fn compilation_never_spawns_and_reused_factories_produce_independent_mutable_processes() {
    let spawns = Arc::new(AtomicUsize::new(0));
    let calls = spawns.clone();
    let factory: Arc<dyn ProcessFactory> = Arc::new(move || {
        calls.fetch_add(1, Ordering::SeqCst);
        Counter(Cell::new(0))
    });
    let definition = Arc::new(ComponentDef::primitive(
        Arc::new(Interface::default()),
        factory,
    ));
    let mut builder = NetworkBuilder::new();
    builder.add("a", definition.clone()).unwrap();
    builder.add("b", definition).unwrap();
    let network = builder.build().unwrap();
    let compiled = network.compile().unwrap();
    network.compile().unwrap();
    assert_eq!(spawns.load(Ordering::SeqCst), 0);
    let mut processes: Vec<_> = (0..2)
        .flat_map(|_| {
            compiled
                .processes()
                .iter()
                .map(|process| process.factory().spawn())
        })
        .collect();
    assert_eq!(spawns.load(Ordering::SeqCst), 4);
    let mut context = ProcessContext::default();
    for process in &mut processes {
        assert!(matches!(process.step(&mut context).unwrap(), Step::Yield));
    }
    for process in &mut processes {
        assert!(matches!(
            process.step(&mut context).unwrap(),
            Step::Finished
        ));
    }
}

#[test]
fn definitions_are_send_sync_and_ports_cannot_be_mutated_through_public_views() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<ComponentDef>();
    send_sync::<NetworkDef>();
    send_sync::<phenix_graph::CompiledNetwork>();
    let definition = primitive();
    let mut detached = definition.interface().inputs()["in"].clone();
    detached.name = "changed".into();
    assert!(definition.interface().input("in").is_some());
    assert!(definition.interface().input("changed").is_none());
}

#[test]
fn duplicate_instances_invalid_process_names_and_duplicate_edges_fail_without_mutation() {
    let mut builder = NetworkBuilder::new();
    for name in ["", ".", "..", "nested/name", "bad\nname"] {
        assert!(builder.add(name, primitive()).is_err());
    }
    let node = builder.add("node", primitive()).unwrap();
    assert!(matches!(
        builder.add("node", primitive()),
        Err(NetworkError::DuplicateInstance(_))
    ));
    builder
        .connect(
            node.output::<i64>("out").unwrap(),
            node.input::<i64>("in").unwrap(),
            cap(1),
        )
        .unwrap();
    assert!(matches!(
        builder.connect(
            node.output::<i64>("out").unwrap(),
            node.input::<i64>("in").unwrap(),
            cap(2)
        ),
        Err(NetworkError::DuplicateConnection { .. })
    ));
    let network = builder.build().unwrap();
    assert_eq!(network.instances().len(), 1);
    assert_eq!(network.connections().len(), 1);
}

#[test]
fn input_fanout_and_aliases_keep_their_capacities() {
    let mut builder = NetworkBuilder::new();
    let a = builder.add("a", primitive()).unwrap();
    let b = builder.add("b", primitive()).unwrap();
    for (name, component, capacity) in [("both", &a, 7), ("both", &b, 7), ("alias", &a, 9)] {
        builder
            .expose_input(name, component.input::<i64>("in").unwrap(), cap(capacity))
            .unwrap();
    }
    for name in ["result", "alias"] {
        builder
            .expose_output(name, a.output::<i64>("out").unwrap())
            .unwrap();
    }
    let compiled = builder.build().unwrap().compile().unwrap();
    assert_eq!(
        compiled.inputs()["both"],
        [(0, "in".into()), (1, "in".into())]
    );
    assert_eq!(compiled.inputs()["alias"], [(0, "in".into())]);
    assert_eq!(compiled.ingress_capacities()["both"], cap(7));
    assert_eq!(compiled.ingress_capacities()["alias"], cap(9));
    assert_eq!(compiled.outputs()["result"], compiled.outputs()["alias"]);
}

#[test]
fn only_components_marked_as_sources_start() {
    let mut builder = NetworkBuilder::new();
    let empty = || Arc::new(Interface::default());
    builder.node("idle", empty(), factory()).unwrap();
    let selected = builder.node("selected", empty(), factory()).unwrap();
    builder.start(&selected).unwrap();
    let compiled = builder.build().unwrap().compile().unwrap();
    assert_eq!(paths(&compiled), ["idle", "selected"]);
    assert_eq!(compiled.source_starts(), [1]);
}

#[test]
fn compilation_does_not_depend_on_authoring_order() {
    let compile = |names: [&str; 3], edges: [(&str, &str); 2]| {
        let mut builder = NetworkBuilder::new();
        let refs = names.map(|name| builder.add(name, primitive()).unwrap());
        let find = |name| {
            refs.iter()
                .find(|component| component.path() == name)
                .unwrap()
        };
        for (from, to) in edges {
            let from = find(from).output::<i64>("out").unwrap();
            let to = find(to).input::<i64>("in").unwrap();
            builder.connect(from, to, cap(2)).unwrap();
        }
        builder.build().unwrap().compile().unwrap()
    };
    let first = compile(["a", "a-", "z"], [("a", "a-"), ("a-", "z")]);
    let second = compile(["z", "a-", "a"], [("a-", "z"), ("a", "a-")]);
    assert_eq!(paths(&first), ["a", "a-", "z"]);
    assert_eq!(paths(&first), paths(&second));
    assert_eq!(first.connections(), second.connections());
}
