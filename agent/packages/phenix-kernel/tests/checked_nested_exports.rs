mod support;

use phenix_graph::{
    BoundOutput, ComponentDef, NetworkError, Value,
    compose::{Edit, NetworkPatch},
    interface::{InterfacePhase, InterfaceReason},
    network::{ConnectionDef, NetworkBuilder},
    process::LocalProcessDispatcher,
    runtime::RequestQueuePolicy,
};
use phenix_kernel::{
    BuildOptions, CandidateArtifacts, ContractDefinition, Contribution, Kernel, Key,
    ResolutionError,
};
use phenix_plugin::{Failure, PluginInstance, PluginSnapshot, Registrar};
use std::sync::{Arc, Mutex};

const STAGE: &str = "checked-stage@1";
const INNER_CONTRACT: &str = "checked-inner@1";
const INNER: &str = "service/inner";
const LEAF: &str = "service/inner/leaf";
const SIDE: &str = "service/inner/side";
const MONITOR: &str = "service/monitor";

struct Provider {
    freeze_inner: bool,
}
impl PluginInstance for Provider {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        registrar.add(ContractDefinition {
            id: "stage".into(),
            contract: support::contract(STAGE),
        })?;
        let mut inner = NetworkBuilder::new();
        let leaf = inner
            .add("leaf", support::definition(false, true, 1, STAGE))
            .unwrap();
        inner
            .expose_input(
                "run",
                leaf.input::<i64>("run").unwrap(),
                support::capacity(),
            )
            .unwrap();
        inner
            .expose_output("value", leaf.output::<i64>("value").unwrap())
            .unwrap();
        inner
            .require_contract("leaf", &support::contract(STAGE))
            .unwrap();
        inner.allow_extensions().unwrap();
        if self.freeze_inner {
            registrar.add(ContractDefinition {
                id: "inner".into(),
                contract: support::contract(INNER_CONTRACT),
            })?;
            inner.claim(&support::contract(INNER_CONTRACT)).unwrap();
        }
        let mut outer = NetworkBuilder::new();
        let child = outer
            .add(
                "inner",
                Arc::new(ComponentDef::composite(inner.build().unwrap())),
            )
            .unwrap();
        outer
            .expose_input(
                "run",
                child.input::<i64>("run").unwrap(),
                support::capacity(),
            )
            .unwrap();
        outer
            .expose_output("value", child.output::<i64>("value").unwrap())
            .unwrap();
        outer.allow_extensions().unwrap();
        if self.freeze_inner {
            outer
                .require_contract("inner", &support::contract(INNER_CONTRACT))
                .unwrap();
        }
        Contribution::new(
            "provide",
            NetworkPatch::new([
                Edit::Add {
                    path: "service".into(),
                    definition: Arc::new(ComponentDef::composite(outer.build().unwrap())),
                },
                Edit::ExposeInput {
                    name: "request".into(),
                    targets: vec![support::path("service", "run")],
                    capacity: support::capacity(),
                },
                Edit::ExposeOutput {
                    name: "reply".into(),
                    from: support::path("service", "value"),
                },
            ]),
        )
        .offer("leaf", LEAF, Key::new(registrar.owner(), "stage"))
        .register(registrar)
    }
}

struct Extension {
    wrong_parent: bool,
    seen: Arc<Mutex<Vec<i64>>>,
    preview: Arc<Mutex<Option<BoundOutput<i64>>>>,
}
impl PluginInstance for Extension {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        let definition = support::definition(false, true, 7, STAGE);
        let add = Edit::Add {
            path: SIDE.into(),
            definition,
        };
        let seen = self.seen.clone();
        let preview = self.preview.clone();
        let wrong_parent = self.wrong_parent;
        // The existing self-import preview authenticates the static Add. The
        // prepared payload must still include that actual Add in final replay.
        Contribution::new("extend", NetworkPatch::new([add.clone()]))
            .offer("side", SIDE, Key::new("provider", "stage"))
            .import("leaf", Key::new("provider", "stage"))
            .import("side", Key::new("provider", "stage"))
            .prepare(move |context| {
                assert!(context.inspect_network().is_err());
                let leaf = context.bind_import("leaf")?;
                let side = context.bind_import("side")?;
                let input = side.input::<i64>("run")?;
                let output = side.output::<i64>("value")?;
                *preview.lock().unwrap() = Some(output.clone());
                let observed = seen.clone();
                Ok(CandidateArtifacts {
                    patch: Some(NetworkPatch::new([
                        add.clone(),
                        context.connect_bound_output(
                            &leaf.output::<i64>("value")?,
                            support::path(SIDE, "run"),
                            support::capacity(),
                        )?,
                        context.expose_nested_bound_input(
                            INNER,
                            "alternate",
                            &[input],
                            support::capacity(),
                        )?,
                        context.expose_nested_bound_output(
                            if wrong_parent {
                                "service/inner2"
                            } else {
                                INNER
                            },
                            "telemetry",
                            &output,
                        )?,
                        Edit::ExposeNestedInput {
                            parent: "service".into(),
                            name: "alternate".into(),
                            targets: vec![support::path(INNER, "alternate")],
                            capacity: support::capacity(),
                        },
                        Edit::ExposeInput {
                            name: "alternate".into(),
                            targets: vec![support::path("service", "alternate")],
                            capacity: support::capacity(),
                        },
                        Edit::Add {
                            path: MONITOR.into(),
                            definition: support::sink(move |value| {
                                observed.lock().unwrap().push(value)
                            }),
                        },
                        Edit::Connect(ConnectionDef {
                            from: support::path(INNER, "telemetry"),
                            to: support::path(MONITOR, "run"),
                            capacity: support::capacity(),
                        }),
                    ])),
                    ..Default::default()
                })
            })
            .register(registrar)
    }
}

fn options(queue: RequestQueuePolicy, enabled: bool) -> BuildOptions {
    let mut options = BuildOptions::default();
    options.execution.request_queue_policy = queue;
    let selections = [
        (Key::new("extension", "leaf"), Key::new("provider", "leaf")),
        (Key::new("extension", "side"), Key::new("extension", "side")),
    ];
    if enabled {
        options.imports.selections.extend(selections.clone());
        options.imports.allow = Some(selections.into());
    }
    options
}

fn execute(kernel: &Kernel, value: i64) {
    let capture = kernel.compiled().capture("reply").unwrap();
    let request = kernel.begin_bound_request(&capture).unwrap().unwrap();
    kernel
        .with_session(|session| {
            session
                .inject_request(request, "request", Value::local(value))
                .unwrap();
            session.close_request(request).unwrap();
        })
        .unwrap();
    assert!(!kernel.run_steps(128).unwrap().budget_exhausted);
    let packet = kernel
        .take_bound_request_output(request, &capture)
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(packet.value().borrow::<i64>(), Some(&(value + 1)));
    kernel
        .validate_bound_capture(request, &capture, &packet)
        .unwrap()
        .unwrap();
    kernel
        .with_session(|session| {
            assert!(session.failure().is_none());
            session.release_request(request).unwrap();
        })
        .unwrap();
}

fn build(
    provider: &PluginSnapshot,
    extension: Option<&PluginSnapshot>,
    options: BuildOptions,
) -> Result<Kernel, ResolutionError> {
    Kernel::build_with_options(
        "nested",
        [provider].into_iter().chain(extension).cloned(),
        options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
    )
}

#[test]
fn prepared_private_add_connect_and_checked_exports_reach_enclosing_monitor_atomically() {
    for queue in [
        RequestQueuePolicy::SharedFifo,
        RequestQueuePolicy::BoundedLanes,
    ] {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let preview = Arc::new(Mutex::new(None));
        let extension = |wrong_parent| Extension {
            wrong_parent,
            seen: seen.clone(),
            preview: preview.clone(),
        };
        let provider = support::snapshot(
            "provider",
            Provider {
                freeze_inner: false,
            },
        );
        let old = build(&provider, None, options(queue, false)).unwrap();
        execute(&old, 2);
        assert!(seen.lock().unwrap().is_empty());
        let old_outer = old.compiled().inspect("service").unwrap();
        let old_leaf = old.compiled().inspect(LEAF).unwrap();

        let rejected = support::snapshot("extension", extension(true));
        let error = build(&provider, Some(&rejected), options(queue, true))
            .err()
            .unwrap();
        let ResolutionError::Composition {
            contribution,
            cause,
        } = &error
        else {
            panic!("{error}");
        };
        assert_eq!(*contribution, Key::new("extension", "extend"));
        assert_eq!(
            cause.source().unwrap().downcast_ref::<NetworkError>(),
            Some(&NetworkError::InvalidProjection("service/inner2".into()))
        );
        preview.lock().unwrap().take().unwrap();

        let extender = support::snapshot("extension", extension(false));
        let active = build(&provider, Some(&extender), options(queue, true)).unwrap();
        assert!(active.compiled().inspect(MONITOR).is_ok());
        // Release the escaped preview after checking it, so its preparation
        // lease cannot cycle through the fixture plugin.
        let escaped = preview.lock().unwrap().take().unwrap();
        assert_eq!(
            active
                .compiled()
                .capture("reply")
                .unwrap()
                .matches_output(&escaped),
            Err(NetworkError::ForeignScope)
        );
        drop(escaped);
        assert!(seen.lock().unwrap().is_empty());
        execute(&active, 5);
        assert_eq!(*seen.lock().unwrap(), vec![13]);
        execute(&old, 5);
        assert_eq!(*seen.lock().unwrap(), vec![13]);

        // This route bypasses the original leaf, exercising both nested input
        // projections and the side's nested output into the enclosing monitor.
        let request = active.begin_bound_request(None).unwrap().unwrap();
        active
            .with_session(|session| {
                session
                    .inject_request(request, "alternate", Value::local(5_i64))
                    .unwrap();
                session.close_request(request).unwrap();
            })
            .unwrap();
        assert!(!active.run_steps(128).unwrap().budget_exhausted);
        assert_eq!(*seen.lock().unwrap(), vec![13, 12]);
        active
            .with_session(|session| {
                assert!(session.failure().is_none());
                assert!(
                    session
                        .take_request_output(request, "reply")
                        .unwrap()
                        .is_none()
                );
                session.release_request(request).unwrap();
            })
            .unwrap();

        let outer = active.compiled().inspect("service").unwrap();
        let inner = active.compiled().inspect(INNER).unwrap();
        let leaf = active.compiled().inspect(LEAF).unwrap();
        assert_eq!(
            outer.interface.input("run"),
            old_outer.interface.input("run")
        );
        assert_eq!(outer.interface.outputs(), old_outer.interface.outputs());
        assert_eq!(
            outer.interface.inputs().len(),
            old_outer.interface.inputs().len() + 1
        );
        assert!(outer.interface.input("alternate").is_some());
        assert_eq!(outer.claims, old_outer.claims);
        // Each Kernel build issues a fresh contribution child origin, retaining
        // the unchanged provider revision's ancestry rather than origin equality.
        assert!(
            outer
                .origin
                .as_ref()
                .unwrap()
                .belongs_to(&phenix_graph::GraphOrigin::from_root(
                    provider.revision_identity().clone(),
                ))
        );
        assert!(old_outer.origin.as_ref().unwrap().belongs_to(
            &phenix_graph::GraphOrigin::from_root(provider.revision_identity().clone(),)
        ));
        assert_eq!(leaf.definition_key, old_leaf.definition_key);
        assert_eq!(leaf.origin, outer.origin);
        assert_eq!(leaf.claims, old_leaf.claims);
        assert_eq!(inner.origin, outer.origin);
        assert!(inner.interface.input("alternate").is_some());
        assert!(inner.interface.output("telemetry").is_some());
        assert!(outer.interface.output("telemetry").is_none());
        for path in [SIDE, MONITOR] {
            let added = active.compiled().inspect(path).unwrap();
            let origin = added.origin.as_ref().unwrap();
            assert!(origin.belongs_to(&phenix_graph::GraphOrigin::from_root(
                extender.revision_identity().clone(),
            )));
            assert_eq!(added.declared_origin.as_ref(), Some(origin));
            assert!(!origin.belongs_to(&phenix_graph::GraphOrigin::from_root(
                provider.revision_identity().clone(),
            )));
        }
        active
            .compiled()
            .check_implementation(LEAF, &support::contract(STAGE))
            .unwrap();
        active
            .compiled()
            .check_implementation(SIDE, &support::contract(STAGE))
            .unwrap();
    }
}

#[test]
fn nested_export_cannot_grow_an_exact_claimed_and_required_inner_interface() {
    for queue in [
        RequestQueuePolicy::SharedFifo,
        RequestQueuePolicy::BoundedLanes,
    ] {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let preview = Arc::new(Mutex::new(None));
        let provider = support::snapshot("provider", Provider { freeze_inner: true });
        let base = build(&provider, None, options(queue, false)).unwrap();
        base.compiled()
            .check_implementation(INNER, &support::contract(INNER_CONTRACT))
            .unwrap();
        execute(&base, 5);

        let extender = support::snapshot(
            "extension",
            Extension {
                wrong_parent: false,
                seen: seen.clone(),
                preview: preview.clone(),
            },
        );
        let error = build(&provider, Some(&extender), options(queue, true))
            .err()
            .expect("nested export must preserve exact inner contract");
        let ResolutionError::Compilation {
            cause: NetworkError::Interface(cause),
        } = &error
        else {
            panic!("{error}");
        };
        assert_eq!(cause.reason.as_ref(), &InterfaceReason::ExtraPort);
        assert_eq!(cause.phase, InterfacePhase::Compiled);
        assert_eq!(cause.contract.as_deref(), Some(INNER_CONTRACT));
        assert_eq!(cause.endpoint.as_deref(), Some("input alternate"));
        preview.lock().unwrap().take().unwrap();
        assert!(seen.lock().unwrap().is_empty());
    }
}
