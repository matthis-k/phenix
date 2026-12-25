use phenix_graph::compose::{
    ComposeError, Composer, ConnectionKey, Edit, Footprint, InvalidEditReason, NetworkPatch,
    Registration,
};
use phenix_graph::contract::Contract;
use phenix_graph::network::{ConnectionDef, NetworkBuilder, NetworkDef, PortPath};
use phenix_graph::process::{Process, ProcessContext, Step};
use phenix_graph::{ComponentDef, GraphOrigin, InputKey, Interface, PortDef};
use std::num::NonZeroUsize;
use std::sync::Arc;

struct Idle;
impl Process for Idle {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        Ok(Step::Finished)
    }
}
fn cap() -> NonZeroUsize {
    NonZeroUsize::new(7).unwrap()
}
fn port(process: &str, name: &str) -> PortPath {
    PortPath {
        process: process.into(),
        port: name.into(),
    }
}
fn key(a: &str, b: &str) -> ConnectionKey {
    ConnectionKey::new(port(a, "out"), port(b, "in"))
}
fn edge(a: &str, b: &str) -> ConnectionDef {
    ConnectionDef {
        from: port(a, "out"),
        to: port(b, "in"),
        capacity: cap(),
    }
}
/// Compiling must never run a factory.
fn component(inputs: &[&'static str], outputs: &[&'static str]) -> ComponentDef {
    ComponentDef::primitive(
        Arc::new(
            Interface::new(
                inputs.iter().map(|name| PortDef::local::<i64>(*name)),
                outputs.iter().map(|name| PortDef::local::<i64>(*name)),
            )
            .unwrap(),
        ),
        Arc::new(|| -> Idle { panic!("composition must not instantiate") }),
    )
}
fn primitive() -> Arc<ComponentDef> {
    Arc::new(component(&["in"], &["out"]))
}
fn add(path: &str) -> Edit {
    Edit::add(path, primitive())
}
fn splice_edit(id: &str) -> Edit {
    Edit::splice(("a", "out"), ("b", "in"), (id, "in"), (id, "out"))
}
fn reg(id: &str, deps: &[&str], edits: Vec<Edit>) -> Registration {
    Registration::new(
        id,
        deps.iter().map(|s| (*s).into()),
        GraphOrigin::default(),
        NetworkPatch::new(edits),
    )
}
fn splice(id: &str, dependencies: &[&str]) -> Registration {
    reg(id, dependencies, vec![add(id), splice_edit(id)])
}
/// `a` feeds `b`, plus an unconnected source.
fn base() -> NetworkDef {
    let mut builder = NetworkBuilder::new();
    let a = builder.add("a", primitive()).unwrap();
    let b = builder.add("b", primitive()).unwrap();
    let source = builder
        .add("source", Arc::new(component(&[], &["out"])))
        .unwrap();
    builder
        .connect(
            a.output::<i64>("out").unwrap(),
            b.input::<i64>("in").unwrap(),
            cap(),
        )
        .unwrap();
    builder
        .expose_input("request", a.input::<i64>("in").unwrap(), cap())
        .unwrap();
    builder
        .expose_output("result", b.output::<i64>("out").unwrap())
        .unwrap();
    builder.start(&source).unwrap();
    builder.build().unwrap()
}
fn edges(composer: &Composer) -> Vec<ConnectionDef> {
    let mut edges = composer.network().connections().to_vec();
    edges.sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
    edges
}
fn contract(outputs: &[&'static str]) -> Contract {
    let interface = component(&["in"], outputs).interface().clone();
    Contract::new("composition/worker", interface).unwrap()
}

#[test]
fn an_edit_that_does_not_apply_names_its_reason_and_changes_nothing() {
    use InvalidEditReason::*;

    for (edit, reason) in [
        (add("a"), DuplicateComponent { path: "a".into() }),
        (
            Edit::Connect(edge("a", "b")),
            DuplicateConnection {
                connection: key("a", "b"),
            },
        ),
        (
            Edit::Disconnect(key("b", "a")),
            MissingDisconnection {
                connection: key("b", "a"),
            },
        ),
        (
            Edit::expose_input("request", [port("a", "in")], cap()),
            DuplicateInputExport {
                name: "request".into(),
            },
        ),
        (
            Edit::expose_input("new", Vec::<PortPath>::new(), cap()),
            EmptyInputProjection { name: "new".into() },
        ),
        (
            Edit::expose_input("new", [port("missing", "in")], cap()),
            MissingInputComponent {
                name: "new".into(),
                target: port("missing", "in"),
            },
        ),
        (
            Edit::expose_input("new", [port("a", "absent")], cap()),
            MissingInputPort {
                name: "new".into(),
                target: port("a", "absent"),
            },
        ),
        (
            Edit::expose_output("result", port("a", "out")),
            DuplicateOutputExport {
                name: "result".into(),
            },
        ),
        (
            Edit::expose_output("new", port("missing", "out")),
            MissingOutputComponent {
                name: "new".into(),
                target: port("missing", "out"),
            },
        ),
        (
            Edit::expose_output("new", port("a", "absent")),
            MissingOutputPort {
                name: "new".into(),
                target: port("a", "absent"),
            },
        ),
        (
            Edit::AddSource("source".into()),
            DuplicateSource {
                path: "source".into(),
            },
        ),
        (
            Edit::splice(
                ("b", "out"),
                ("a", "in"),
                ("scratch", "in"),
                ("scratch", "out"),
            ),
            MissingSpliceConnection {
                anchor: key("b", "a"),
                connection: key("b", "a"),
            },
        ),
    ] {
        let mut composer = Composer::new(base()).unwrap();
        composer.register(reg("keeper", &[], vec![])).unwrap();
        let handle = composer
            .compiled()
            .bind_ingress("request", InputKey::<i64>::new("in"))
            .unwrap();
        let error = composer
            .register(reg("bad", &["keeper"], vec![add("scratch"), edit]))
            .unwrap_err();
        assert_eq!(
            error,
            ComposeError::InvalidEdit {
                registration: "bad".into(),
                reason: Box::new(reason)
            }
        );
        assert!(!composer.network().instances().contains_key("scratch"));
        assert_eq!(composer.network().connections(), base().connections());
        // Same generation, so handles stay valid, and the name is still free.
        handle.validate(composer.compiled()).unwrap();
        composer.register(reg("bad", &[], vec![])).unwrap();
    }
}

#[test]
fn a_rejected_edit_does_not_retain_its_factory() {
    let definition = primitive();
    let weak = Arc::downgrade(&definition);
    let mut composer = Composer::new(base()).unwrap();
    let error = composer
        .register(reg("bad", &[], vec![Edit::add("a", definition)]))
        .unwrap_err();
    assert!(weak.upgrade().is_none());
    assert!(error.to_string().contains("bad"));
}

#[test]
fn a_network_that_does_not_compile_is_discarded() {
    let wrong = component(&["in"], &[])
        .claim(&contract(&[]))
        .map(Arc::new)
        .unwrap();
    let claimed = component(&["in"], &["out"])
        .claim(&contract(&["out"]))
        .map(Arc::new)
        .unwrap();
    for edits in [
        vec![add("extra"), Edit::Connect(edge("extra", "missing"))],
        vec![Edit::expose_input(
            "in",
            [port("a", "in"), port("missing", "in")],
            cap(),
        )],
        vec![Edit::AddSource("a".into())],
        // Two definitions of one contract.
        vec![Edit::add("x", claimed), Edit::add("y", wrong)],
    ] {
        let mut composer = Composer::new(base()).unwrap();
        assert!(matches!(
            composer.register(reg("bad", &[], edits)),
            Err(ComposeError::Network(_))
        ));
        assert_eq!(composer.network().instances().len(), 3);
        assert_eq!(composer.network().connections(), base().connections());
        assert_eq!(composer.network().interface(), base().interface());
        composer.register(reg("bad", &[], vec![])).unwrap();
    }
}

#[test]
fn dependencies_are_registered_first_and_ids_once() {
    let mut composer = Composer::default();
    assert_eq!(
        composer.register(reg("a", &["absent"], vec![])).err(),
        Some(ComposeError::MissingDependency {
            registration: "a".into(),
            dependency: "absent".into()
        })
    );
    composer.register(reg("a", &[], vec![])).unwrap();
    assert_eq!(
        composer.register(reg("a", &[], vec![])).err(),
        Some(ComposeError::DuplicateRegistration("a".into()))
    );
}

#[test]
fn only_a_dependent_may_write_what_another_registration_wrote() {
    let cases: [(Vec<Edit>, Vec<Edit>, Footprint); 5] = [
        (
            vec![add("x")],
            vec![add("x")],
            Footprint::Component("x".into()),
        ),
        (
            vec![Edit::Disconnect(key("a", "b"))],
            vec![Edit::Connect(edge("a", "b"))],
            Footprint::Connection(key("a", "b")),
        ),
        (
            vec![add("x"), splice_edit("x")],
            vec![Edit::Disconnect(key("a", "x"))],
            Footprint::Connection(key("a", "x")),
        ),
        (
            vec![Edit::expose_input("extra", [port("a", "in")], cap())],
            vec![Edit::expose_input("extra", [port("b", "in")], cap())],
            Footprint::InputExport("extra".into()),
        ),
        (
            vec![Edit::expose_output("extra", port("a", "out"))],
            vec![Edit::expose_output("extra", port("b", "out"))],
            Footprint::OutputExport("extra".into()),
        ),
    ];
    for (first, second, footprint) in cases {
        let mut composer = Composer::new(base()).unwrap();
        composer.register(reg("first", &[], first)).unwrap();
        composer
            .register(reg("between", &["first"], vec![]))
            .unwrap();
        assert_eq!(
            composer.register(reg("second", &[], second.clone())).err(),
            Some(ComposeError::Conflict {
                first: "first".into(),
                second: "second".into(),
                footprint: Box::new(footprint)
            })
        );
        // An indirect dependency is enough to get past the conflict.
        let result = composer.register(reg("second", &["between"], second));
        assert!(!matches!(result, Err(ComposeError::Conflict { .. })));
    }
}

#[test]
fn unrelated_registrations_give_the_same_network_in_every_order() {
    let registrations = [
        reg("x", &[], vec![add("x"), Edit::Connect(edge("b", "x"))]),
        reg("y", &[], vec![add("y"), Edit::Connect(edge("b", "y"))]),
        splice("z", &[]),
        reg("w", &[], vec![Edit::expose_output("w", port("a", "out"))]),
    ];
    let compose = |order: &[usize]| {
        let mut composer = Composer::new(base()).unwrap();
        for index in order {
            composer.register(registrations[*index].clone()).unwrap();
        }
        composer
    };
    let expected = compose(&[0, 1, 2, 3]);
    for a in 0..4 {
        for b in (0..4).filter(|b| *b != a) {
            for c in (0..4).filter(|c| ![a, b].contains(c)) {
                let actual = compose(&[a, b, c, 6 - a - b - c]);
                assert_eq!(edges(&actual), edges(&expected));
                assert_eq!(actual.network().interface(), expected.network().interface());
                let paths = |composer: &Composer| -> Vec<String> {
                    let processes = composer.compiled().processes();
                    processes.iter().map(|p| p.path().into()).collect()
                };
                assert_eq!(paths(&actual), paths(&expected));
            }
        }
    }
}

#[test]
fn added_components_carry_the_origin_of_their_registration() {
    let origin = GraphOrigin::default();
    let mut composer = Composer::new(base()).unwrap();
    composer
        .register(Registration::new(
            "x",
            [],
            origin.clone(),
            NetworkPatch::new([add("x")]),
        ))
        .unwrap();
    composer.register(reg("y", &[], vec![add("y")])).unwrap();
    let origin_of = |path| composer.compiled().inspect(path).unwrap().origin();
    assert_eq!(origin_of("x"), Some(&origin));
    assert!(origin_of("y").is_some_and(|other| *other != origin));
    assert_eq!(origin_of("a"), None);
}

#[test]
fn dependent_splices_of_one_edge_form_a_chain() {
    let mut composer = Composer::new(base()).unwrap();
    composer.register(splice("x", &[])).unwrap();
    assert!(matches!(
        composer.register(splice("z", &[])),
        Err(ComposeError::Conflict { .. })
    ));
    composer.register(splice("z", &["x"])).unwrap();
    assert_eq!(
        edges(&composer),
        [edge("a", "x"), edge("x", "z"), edge("z", "b")]
    );
    // One patch can splice the edge more than once, too.
    let mut composer = Composer::new(base()).unwrap();
    composer
        .register(reg(
            "both",
            &[],
            vec![add("x"), add("z"), splice_edit("x"), splice_edit("z")],
        ))
        .unwrap();
    assert_eq!(
        edges(&composer),
        [edge("a", "x"), edge("x", "z"), edge("z", "b")]
    );
}

#[test]
fn a_splice_whose_edge_is_gone_names_the_anchor_and_the_edge_it_looked_for() {
    let mut composer = Composer::new(base()).unwrap();
    composer.register(splice("x", &[])).unwrap();
    let edits = vec![add("z"), Edit::Disconnect(key("x", "b")), splice_edit("z")];
    assert_eq!(
        composer.register(reg("bad", &["x"], edits)).err(),
        Some(ComposeError::InvalidEdit {
            registration: "bad".into(),
            reason: Box::new(InvalidEditReason::MissingSpliceConnection {
                anchor: key("a", "b"),
                connection: key("x", "b")
            }),
        })
    );
    // The failed splice did not move the anchor.
    composer.register(splice("z", &["x"])).unwrap();
}

#[test]
fn a_dependent_can_rewire_around_a_component_it_did_not_add() {
    let mut composer = Composer::new(base()).unwrap();
    composer.register(splice("x", &[])).unwrap();
    let edits = vec![
        add("y"),
        Edit::Disconnect(key("a", "x")),
        Edit::Disconnect(key("x", "b")),
        Edit::Connect(edge("a", "y")),
        Edit::Connect(edge("y", "b")),
    ];
    composer.register(reg("swap", &["x"], edits)).unwrap();
    assert_eq!(edges(&composer), [edge("a", "y"), edge("y", "b")]);
}
