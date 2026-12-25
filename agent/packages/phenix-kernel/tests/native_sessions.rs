mod support;
use phenix_graph::{
    Interface, Value,
    component::ComponentDef,
    compose::{Edit, NetworkPatch},
    process::{
        ActivationJob, DispatchResult, LocalProcessDispatcher, Process, ProcessContext,
        ProcessDispatcher, ProcessExecutionGuard, Step,
    },
};
use phenix_kernel::{BuildOptions, Contribution, Kernel};
use phenix_plugin::{Failure, PluginInstance, Registrar};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

struct Fixture {
    calls: Arc<Mutex<Vec<i64>>>,
    drops: Arc<AtomicUsize>,
    capture: bool,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}
impl PluginInstance for Fixture {
    fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
        let calls = self.calls.clone();
        let definition = if self.capture {
            support::function(move |value| {
                calls.lock().unwrap().push(value);
                value
            })
        } else {
            support::sink(move |value| {
                calls.lock().unwrap().push(value);
            })
        };
        let mut edits = vec![
            Edit::Add {
                path: "worker".into(),
                definition,
            },
            Edit::ExposeInput {
                name: "input".into(),
                targets: vec![support::path("worker", "run")],
                capacity: support::capacity(),
            },
        ];
        if self.capture {
            edits.push(Edit::ExposeOutput {
                name: "output".into(),
                from: support::path("worker", "value"),
            });
        }
        Contribution::new("main", NetworkPatch::new(edits)).register(into)
    }
}
fn fixture(capture: bool) -> (Kernel, Arc<AtomicUsize>) {
    let calls = Arc::new(Mutex::new(vec![]));
    let drops = Arc::new(AtomicUsize::new(0));
    let options = BuildOptions::default();
    let snapshot = support::snapshot(
        "fixture",
        Fixture {
            calls: calls.clone(),
            drops: drops.clone(),
            capture,
        },
    );
    let kernel = Kernel::build_with_options(
        "bounded",
        [snapshot],
        options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
    )
    .unwrap();
    (kernel, drops)
}
#[test]
fn owned_jobs_and_captured_packets_retain_snapshot_code_after_kernel_drop() {
    let (kernel, drops) = fixture(false);
    kernel.inject("input", Value::local(1_i64)).unwrap();
    let (_, job) = kernel
        .with_session(|session| session.next_job().unwrap())
        .unwrap();
    drop(kernel);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    let completion = job.run();
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(completion);
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    let (kernel, drops) = fixture(true);
    support::run(&kernel, "input", 2);
    let packet = kernel
        .with_session(|session| session.take_output("output").unwrap().unwrap())
        .unwrap();
    drop(kernel);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert_eq!(packet.value().borrow::<i64>(), Some(&2));
    let value = packet.value().clone();
    let payload = value.leased_shared::<i64>().unwrap();
    drop(packet);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(value);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert_eq!(*payload, 2);
    drop(payload);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}
#[test]
fn concurrent_session_calls_fail_fast_and_can_retry_after_lease_release() {
    let (kernel, _) = fixture(false);
    let kernel = Arc::new(kernel);
    let owner = kernel.clone();
    let (entered, ready) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        owner
            .with_session(|_| {
                entered.send(()).unwrap();
                released.recv().unwrap();
            })
            .unwrap()
    });
    ready.recv().unwrap();

    let reader = kernel.clone();
    let (completed, completion) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        completed.send(reader.run_steps(0)).unwrap();
    });
    let result = completion.recv_timeout(std::time::Duration::from_secs(2));
    release.send(()).unwrap();
    holder.join().unwrap();
    assert_eq!(
        result.expect("contending caller blocked").unwrap_err(),
        phenix_kernel::SessionAccessError::Busy
    );
    waiter.join().unwrap();
    assert!(kernel.run_steps(0).is_ok());
}

#[test]
fn portless_sources_require_explicit_start_edits() {
    struct Source(Arc<AtomicUsize>);
    impl Process for Source {
        fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Step::Finished)
        }
    }
    struct Plugin(Arc<AtomicUsize>, bool);
    impl PluginInstance for Plugin {
        fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
            let calls = self.0.clone();
            let mut edits = vec![Edit::Add {
                path: "source".into(),
                definition: Arc::new(ComponentDef::primitive(
                    Arc::new(Interface::new([], []).unwrap()),
                    Arc::new(move || Source(calls.clone())),
                )),
            }];
            if self.1 {
                edits.push(Edit::AddSource("source".into()));
            }
            support::contribution("main", NetworkPatch::new(edits)).register(into)
        }
    }
    for explicit in [false, true] {
        let calls = Arc::new(AtomicUsize::new(0));
        let options = BuildOptions::default();
        let snapshot = support::snapshot("fixture", Plugin(calls.clone(), explicit));
        let kernel = Kernel::build_with_options(
            "source",
            [snapshot],
            options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
        )
        .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        kernel.run_steps(1).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), usize::from(explicit));
    }
}
#[test]
fn dispatcher_jobs_enter_guards_on_the_executing_worker() {
    struct Dispatcher(Arc<Mutex<Vec<ActivationJob>>>);
    impl ProcessDispatcher for Dispatcher {
        fn dispatch(&self, job: ActivationJob) -> DispatchResult {
            self.0.lock().unwrap().push(job);
            DispatchResult::Deferred
        }
    }
    struct Guard(Arc<Mutex<Vec<std::thread::ThreadId>>>);
    impl ProcessExecutionGuard for Guard {
        fn enter(&self) -> Result<Box<dyn std::any::Any>, phenix_graph::Failure> {
            self.0.lock().unwrap().push(std::thread::current().id());
            Ok(Box::new(()))
        }
    }
    let jobs = Arc::new(Mutex::new(vec![]));
    let entered = Arc::new(Mutex::new(vec![]));
    let mut options = BuildOptions::default();
    options
        .execution
        .execution_guards
        .push(Arc::new(Guard(entered.clone())));
    let snapshot = support::snapshot(
        "fixture",
        Fixture {
            calls: Arc::default(),
            drops: Arc::default(),
            capture: false,
        },
    );
    let kernel = Kernel::build_with_options(
        "worker",
        [snapshot],
        options.with_dispatcher(Arc::new(Dispatcher(jobs.clone()))),
    )
    .unwrap();
    kernel.inject("input", Value::local(1_i64)).unwrap();
    assert_eq!(kernel.run_steps(1).unwrap().steps, 1);
    assert!(entered.lock().unwrap().is_empty());
    let job = jobs.lock().unwrap().pop().unwrap();
    let (thread, completion) = std::thread::spawn(move || (std::thread::current().id(), job.run()))
        .join()
        .unwrap();
    assert_eq!(*entered.lock().unwrap(), [thread]);
    kernel
        .with_session(|session| session.complete_job(completion).unwrap())
        .unwrap();
}

#[test]
fn process_callback_reentry_fails_fast_without_holding_the_session_mutex() {
    struct WorkerDispatcher;
    impl ProcessDispatcher for WorkerDispatcher {
        fn dispatch(&self, job: ActivationJob) -> DispatchResult {
            let (send, receive) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = send.send(job.run());
            });
            DispatchResult::Completed(
                receive
                    .recv_timeout(std::time::Duration::from_secs(2))
                    .expect("kernel re-entry guard was not propagated to the worker"),
            )
        }
    }

    struct ReentrantProcess(
        Arc<Mutex<Option<std::sync::Weak<Kernel>>>>,
        Arc<Mutex<Vec<String>>>,
    );
    impl Process for ReentrantProcess {
        fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
            let kernel = self.0.lock().unwrap().as_ref().unwrap().upgrade().unwrap();
            self.1
                .lock()
                .unwrap()
                .push(kernel.with_session(|_| ()).unwrap_err().to_string());
            Ok(Step::Finished)
        }
    }

    struct Plugin(
        Arc<Mutex<Option<std::sync::Weak<Kernel>>>>,
        Arc<Mutex<Vec<String>>>,
    );
    impl PluginInstance for Plugin {
        fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
            let access = self.0.clone();
            let failures = self.1.clone();
            let source = Arc::new(ComponentDef::primitive(
                Arc::new(Interface::new([], []).unwrap()),
                Arc::new(move || ReentrantProcess(access.clone(), failures.clone())),
            ));
            support::contribution(
                "source",
                NetworkPatch::new([
                    Edit::Add {
                        path: "source".into(),
                        definition: source,
                    },
                    Edit::AddSource("source".into()),
                ]),
            )
            .register(into)
        }
    }

    let access = Arc::new(Mutex::new(None));
    let failures = Arc::new(Mutex::new(Vec::new()));
    let options = BuildOptions::default();
    let snapshot = support::snapshot("reentrant", Plugin(access.clone(), failures.clone()));
    let kernel = Kernel::build_with_options(
        "reentrant-process",
        [snapshot],
        options.with_dispatcher(Arc::new(WorkerDispatcher)),
    )
    .unwrap();
    let kernel = Arc::new(kernel);
    *access.lock().unwrap() = Some(Arc::downgrade(&kernel));

    assert_eq!(kernel.run_steps(1).unwrap().steps, 1);
    assert_eq!(
        *failures.lock().unwrap(),
        ["reentrant access to the same kernel session"]
    );
}

#[test]
fn process_callback_does_not_hold_kernel_session_mutex() {
    struct Probe(
        Arc<Mutex<Option<std::sync::Weak<Kernel>>>>,
        Arc<Mutex<Option<Result<(), String>>>>,
    );
    impl Process for Probe {
        fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
            let kernel = self.0.lock().unwrap().as_ref().unwrap().upgrade().unwrap();
            let result = kernel
                .with_session(|_| ())
                .map_err(|error| error.to_string());
            *self.1.lock().unwrap() = Some(result);
            Ok(Step::Finished)
        }
    }

    struct Plugin(
        Arc<Mutex<Option<std::sync::Weak<Kernel>>>>,
        Arc<Mutex<Option<Result<(), String>>>>,
    );
    impl PluginInstance for Plugin {
        fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
            let kernel = self.0.clone();
            let result = self.1.clone();
            let source = Arc::new(ComponentDef::primitive(
                Arc::new(Interface::new([], []).unwrap()),
                Arc::new(move || Probe(kernel.clone(), result.clone())),
            ));
            support::contribution(
                "probe",
                NetworkPatch::new([
                    Edit::Add {
                        path: "probe".into(),
                        definition: source,
                    },
                    Edit::AddSource("probe".into()),
                ]),
            )
            .register(into)
        }
    }

    let kernel_ref = Arc::new(Mutex::new(None));
    let result = Arc::new(Mutex::new(None));
    let options = BuildOptions::default();
    let snapshot = support::snapshot(
        "session-lock-probe",
        Plugin(kernel_ref.clone(), result.clone()),
    );
    let kernel = Kernel::build_with_options(
        "session-lock-probe",
        [snapshot],
        options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
    )
    .unwrap();
    let kernel = Arc::new(kernel);
    *kernel_ref.lock().unwrap() = Some(Arc::downgrade(&kernel));

    assert_eq!(kernel.run_steps(1).unwrap().steps, 1);
    assert_eq!(
        *result.lock().unwrap(),
        Some(Err("reentrant access to the same kernel session".into()))
    );
}

#[test]
fn request_scopes_are_bounded_authenticated_and_reusable_after_release() {
    use phenix_graph::runtime::{RequestError, RequestStatus};
    let mut options = BuildOptions::default();
    options.execution.max_requests = support::capacity();
    let snapshot = support::snapshot(
        "fixture",
        Fixture {
            calls: Arc::default(),
            drops: Arc::default(),
            capture: true,
        },
    );
    let kernel = Kernel::build_with_options(
        "requests",
        [snapshot],
        options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
    )
    .unwrap();
    let request = kernel
        .with_session(|session| {
            let request = session.begin_request(Some("output")).unwrap();
            assert_eq!(
                session.begin_request(Some("output")),
                Err(RequestError::Full)
            );
            session
                .inject_request_local(request, "input", 9_i64)
                .unwrap();
            session.close_request(request).unwrap();
            request
        })
        .unwrap();
    kernel.run_steps(100).unwrap();
    kernel
        .with_session(|session| {
            let packet = session.take_output("output").unwrap().unwrap();
            assert_eq!(packet.metadata().unwrap().request(), Some(request));
            assert_eq!(packet.metadata().unwrap().capture(), Some("output"));
            assert_eq!(packet.value().borrow::<i64>(), Some(&9));
            assert_eq!(
                session.request_status(request),
                Ok(RequestStatus::Settled { captures: 1 })
            );
            session.release_request(request).unwrap();
            assert_eq!(session.request_status(request), Err(RequestError::Stale));
            assert!(session.begin_request(Some("output")).is_ok());
        })
        .unwrap();
}
