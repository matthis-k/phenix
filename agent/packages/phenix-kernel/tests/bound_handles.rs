mod support;

use phenix_graph::{
    CaptureHandle, IngressHandle, InputKey, NetworkError, OutputKey, Value,
    compose::{Edit, NetworkPatch},
    connection::ConnectionError,
    process::LocalProcessDispatcher,
    runtime::RequestError,
};
use phenix_kernel::{BuildOptions, Contribution, Kernel, Key};
use phenix_plugin::{Failure, PluginInstance, Registrar};
use std::sync::{Arc, Mutex};

struct Fixture;
impl PluginInstance for Fixture {
    fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
        Contribution::new(
            "main",
            NetworkPatch::new([
                Edit::Add {
                    path: "worker".into(),
                    definition: support::function(|value| value + 1),
                },
                Edit::ExposeInput {
                    name: "input".into(),
                    targets: vec![support::path("worker", "run")],
                    capacity: support::capacity(),
                },
                Edit::ExposeOutput {
                    name: "output".into(),
                    from: support::path("worker", "value"),
                },
                Edit::ExposeOutput {
                    name: "alias".into(),
                    from: support::path("worker", "value"),
                },
            ]),
        )
        .register(into)
    }
}
struct Handles {
    ingress: IngressHandle<i64>,
    capture: CaptureHandle,
    alias: CaptureHandle,
}
fn bind(kernel: &Kernel) -> Handles {
    let binding = kernel.compiled();
    let declaration = binding.declaration("worker").unwrap();
    let ingress = binding
        .bind_ingress("input", InputKey::new("selector"))
        .unwrap();
    let capture = binding
        .bind_capture("output", OutputKey::<i64>::new("selector"))
        .unwrap();
    assert!(
        ingress
            .matches_input(&declaration.input::<i64>("run").unwrap())
            .unwrap()
    );
    assert!(
        capture
            .matches_output(&declaration.output::<i64>("value").unwrap())
            .unwrap()
    );
    Handles {
        ingress,
        capture,
        alias: binding.capture("alias").unwrap(),
    }
}

#[test]
fn handles_belong_to_one_kernel_and_one_exported_name() {
    let snapshot = support::snapshot("fixture", Fixture);
    let build = || {
        Kernel::build_with_options(
            [snapshot.clone()],
            BuildOptions::default().with_dispatcher(Arc::new(LocalProcessDispatcher)),
        )
        .unwrap()
    };
    // Two kernels of the same plugins still have separate authority.
    let (old, next) = (build(), build());
    let (handles, next_handles) = (bind(&old), bind(&next));
    next.with_session(|_| {
        // Foreign must win over recursive session access for every surface.
        assert_eq!(
            next.inject_bound(&handles.ingress, 4).unwrap_err().reason,
            ConnectionError::ForeignTopology
        );
        assert_eq!(
            next.begin_bound_request(&handles.capture).unwrap(),
            Err(RequestError::Foreign)
        );
        assert_eq!(
            next.close_bound_input(&handles.ingress).unwrap(),
            Err(ConnectionError::ForeignTopology)
        );
        assert_eq!(
            next.take_bound_output(&handles.capture)
                .unwrap()
                .unwrap_err(),
            ConnectionError::ForeignTopology
        );
        assert_eq!(
            next.bound_output_closed(&handles.capture).unwrap(),
            Err(ConnectionError::ForeignTopology)
        );
    })
    .unwrap();
    let request = old.begin_bound_request(None).unwrap().unwrap();
    let new_request = next
        .begin_bound_request(&next_handles.capture)
        .unwrap()
        .unwrap();
    let rejected = next
        .inject_bound_request(request, &next_handles.ingress, 9)
        .unwrap_err();
    assert_eq!(rejected.reason, RequestError::Foreign);
    assert_eq!(rejected.value.borrow::<i64>(), Some(&9));
    next.with_session(|_| {
        assert_eq!(
            next.inject_bound_request(new_request, &handles.ingress, 5)
                .unwrap_err()
                .reason,
            RequestError::Foreign
        );
        assert_eq!(
            next.take_bound_request_output(new_request, &handles.capture)
                .unwrap()
                .unwrap_err(),
            RequestError::Foreign
        );
    })
    .unwrap();
    old.inject_bound_request(request, &handles.ingress, 10)
        .unwrap();
    old.with_session(|session| session.close_request(request).unwrap())
        .unwrap();
    old.run_steps(32).unwrap();
    let packet = old
        .take_bound_request_output(request, &handles.capture)
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(packet.value().borrow::<i64>(), Some(&11));
    old.validate_bound_capture(request, &handles.capture, &packet)
        .unwrap()
        .unwrap();
    assert_eq!(
        old.validate_bound_capture(request, &handles.alias, &packet)
            .unwrap(),
        Err(RequestError::InvalidCapture)
    );
    assert_eq!(
        next.validate_bound_capture(new_request, &handles.capture, &packet)
            .unwrap(),
        Err(RequestError::Foreign)
    );
    let alias = old
        .take_bound_request_output(request, &handles.alias)
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        alias.metadata().unwrap().process(),
        packet.metadata().unwrap().process()
    );
    assert_eq!(
        alias.metadata().unwrap().output(),
        packet.metadata().unwrap().output()
    );
    old.validate_bound_capture(request, &handles.alias, &alias)
        .unwrap()
        .unwrap();
    old.with_session(|session| session.release_request(request).unwrap())
        .unwrap();
    assert_eq!(
        old.inject_bound_request(request, &handles.ingress, 6)
            .unwrap_err()
            .reason,
        RequestError::Stale
    );
    old.close_bound_input(&handles.ingress).unwrap().unwrap();
    old.run_steps(32).unwrap();
    assert!(old.bound_output_closed(&handles.capture).unwrap().unwrap());
    next.inject_bound_request_value(new_request, &next_handles.ingress, Value::local(20_i64))
        .unwrap();
    next.with_session(|session| session.close_request(new_request).unwrap())
        .unwrap();
    next.run_steps(32).unwrap();
    assert_eq!(
        next.take_bound_request_output(new_request, &next_handles.capture)
            .unwrap()
            .unwrap()
            .unwrap()
            .value()
            .borrow::<i64>(),
        Some(&21)
    );
}

#[test]
fn preview_endpoints_never_become_final_authority() {
    let escaped = Arc::new(Mutex::new(None));
    struct Preview(Arc<Mutex<Option<phenix_graph::BoundInput<i64>>>>);
    impl PluginInstance for Preview {
        fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
            into.add(phenix_kernel::ContractDefinition {
                id: "contract".into(),
                contract: support::contract("preview@1"),
            })?;
            let escaped = self.0.clone();
            Contribution::new("main", support::patch("provider", true, 1, "preview@1"))
                .offer("offer", "provider", Key::new("preview", "contract"))
                .import("self", Key::new("preview", "contract"))
                .prepare(move |context| {
                    let endpoint = context.bind_import("self")?.input::<i64>("run")?;
                    let patch = context.expose_bound_input(
                        "input",
                        std::slice::from_ref(&endpoint),
                        support::capacity(),
                    )?;
                    *escaped.lock().unwrap() = Some(endpoint);
                    Ok(NetworkPatch::new([
                        Edit::Add {
                            path: "provider".into(),
                            definition: support::definition(true, 1, "preview@1"),
                        },
                        patch,
                    ]))
                })
                .register(into)
        }
    }
    let options = BuildOptions::default();
    let kernel = Kernel::build_with_options(
        [support::snapshot("preview", Preview(escaped.clone()))],
        options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
    )
    .unwrap();
    let preview = escaped.lock().unwrap().take().unwrap();
    assert_eq!(
        preview.validate(kernel.compiled()),
        Err(NetworkError::ForeignScope)
    );
    let final_ingress = kernel
        .compiled()
        .bind_ingress("input", InputKey::new("input"))
        .unwrap();
    assert_eq!(
        final_ingress.matches_input(&preview),
        Err(NetworkError::ForeignScope)
    );
    kernel.inject_bound(&final_ingress, 1).unwrap();
}
