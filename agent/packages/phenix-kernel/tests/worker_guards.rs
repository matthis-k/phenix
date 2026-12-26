mod support;

use phenix_graph::{
    Interface, PortDef,
    component::ComponentDef,
    compose::{Edit, NetworkPatch},
    process::{
        ActivationJob, DispatchResult, LocalProcessDispatcher, Process, ProcessContext,
        ProcessDispatcher, ProcessExecutionGuard, Step,
    },
    runtime::SessionState,
};
use phenix_kernel::{BuildOptions, Kernel};
use phenix_plugin::{Failure, PluginInstance, Registrar};
use std::{
    any::Any,
    sync::{Arc, Mutex, Weak, mpsc},
    thread::{self, ThreadId},
    time::Duration,
};

type Attempts = Arc<Mutex<Vec<(ThreadId, Result<(), phenix_kernel::SessionAccessError>)>>>;

#[derive(Clone, Default)]
struct Probe {
    kernel: Arc<Mutex<Option<Weak<Kernel>>>>,
    attempts: Attempts,
    entries: Arc<Mutex<Vec<(&'static str, ThreadId)>>>,
}
impl Probe {
    fn attempt(&self) {
        let kernel = self
            .kernel
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .upgrade()
            .unwrap();
        let result = kernel.with_session(|_| ());
        self.attempts
            .lock()
            .unwrap()
            .push((thread::current().id(), result));
    }
}

struct ReenterOnDrop(Probe);
impl Drop for ReenterOnDrop {
    fn drop(&mut self) {
        self.0.attempt();
    }
}

struct Guard {
    probe: Probe,
    name: &'static str,
    reenter_on_drop: bool,
}
impl ProcessExecutionGuard for Guard {
    fn enter(&self) -> Result<Box<dyn Any>, phenix_graph::Failure> {
        self.probe
            .entries
            .lock()
            .unwrap()
            .push((self.name, thread::current().id()));
        if self.reenter_on_drop {
            Ok(Box::new(ReenterOnDrop(self.probe.clone())))
        } else {
            Ok(Box::new(()))
        }
    }
}

struct JoinedWorker(Probe);
impl ProcessDispatcher for JoinedWorker {
    fn dispatch(&self, job: ActivationJob) -> DispatchResult {
        let job = job.with_guard(Arc::new(Guard {
            probe: self.0.clone(),
            name: "dispatcher",
            reenter_on_drop: false,
        }));
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let _ = send.send(job.run());
        });
        // A missing identity guard must fail the test, not hang in a worker join.
        DispatchResult::Completed(
            receive
                .recv_timeout(Duration::from_secs(2))
                .expect("worker deadlocked during same-kernel reentry"),
        )
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Process,
    GuardDrop,
    PanicPayloadDrop,
}
struct Worker {
    probe: Probe,
    mode: Mode,
}
impl Process for Worker {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        match self.mode {
            Mode::Process => self.probe.attempt(),
            Mode::GuardDrop => (),
            Mode::PanicPayloadDrop => std::panic::panic_any(ReenterOnDrop(self.probe.clone())),
        }
        Ok(Step::Finished)
    }
}
struct WorkerPlugin {
    probe: Probe,
    mode: Mode,
}
impl PluginInstance for WorkerPlugin {
    fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
        let probe = self.probe.clone();
        let mode = self.mode;
        support::contribution(
            "worker",
            NetworkPatch::new([
                Edit::Add {
                    path: "worker".into(),
                    definition: Arc::new(ComponentDef::primitive(
                        Arc::new(Interface::new([PortDef::local::<()>("run")], []).unwrap()),
                        Arc::new(move || Worker {
                            probe: probe.clone(),
                            mode,
                        }),
                    )),
                },
                Edit::expose_input("run", [("worker", "run")], support::capacity()),
            ]),
        )
        .register(into)
    }
}

fn check_worker_reentry(mode: Mode) {
    let probe = Probe::default();
    let mut options = BuildOptions::default();
    options.execution.execution_guards.push(Arc::new(Guard {
        probe: probe.clone(),
        name: "application",
        reenter_on_drop: matches!(mode, Mode::GuardDrop),
    }));
    let snapshot = support::snapshot(
        "worker",
        WorkerPlugin {
            probe: probe.clone(),
            mode,
        },
    );
    let kernel = Kernel::build_with_options(
        [snapshot],
        options.with_dispatcher(Arc::new(JoinedWorker(probe.clone()))),
    )
    .unwrap();
    let kernel = Arc::new(kernel);
    *probe.kernel.lock().unwrap() = Some(Arc::downgrade(&kernel));
    kernel
        .inject("run", phenix_graph::Value::local(()))
        .unwrap();

    let driver = thread::current().id();
    let report = kernel.run_steps(1).unwrap();
    assert_eq!(report.steps, 1);
    let failure = kernel
        .with_session(|session| {
            session
                .failure()
                .map(phenix_graph::Failure::summary)
                .map(str::to_owned)
        })
        .unwrap();
    if matches!(mode, Mode::PanicPayloadDrop) {
        assert_eq!(report.state, SessionState::Failed);
        assert!(
            failure
                .as_deref()
                .unwrap()
                .contains("process step panicked")
        );
    } else {
        assert_ne!(report.state, SessionState::Failed, "{failure:?}");
        assert_eq!(failure, None);
    }

    let attempts = probe.attempts.lock().unwrap();
    assert_eq!(attempts.len(), 1, "expected exactly one reentry attempt");
    let (worker, result) = &attempts[0];
    assert_ne!(*worker, driver);
    assert_eq!(
        result.as_ref().map_err(|error| *error),
        Err(phenix_kernel::SessionAccessError::Reentrant)
    );
    assert_eq!(
        *probe.entries.lock().unwrap(),
        [("application", *worker), ("dispatcher", *worker)],
    );
}

#[test]
fn dispatcher_guard_append_preserves_kernel_identity_on_joined_worker() {
    check_worker_reentry(Mode::Process);
}

#[test]
fn application_guard_drop_reentry_is_rejected_on_worker() {
    check_worker_reentry(Mode::GuardDrop);
}

#[test]
fn panic_payload_drop_reentry_is_rejected_and_session_failure_is_contained() {
    check_worker_reentry(Mode::PanicPayloadDrop);
}

#[test]
fn reused_os_worker_clears_failed_guards_without_removing_inherited_identity() {
    #[derive(Clone, Copy, Debug)]
    enum Exit {
        Reject,
        EnterPanic,
        DropReentry,
        DropPanic,
        Clean,
    }
    struct Token(Probe, Probe, bool);
    impl Drop for Token {
        fn drop(&mut self) {
            self.0.attempt();
            self.1.attempt();
            if self.2 {
                panic!("application token teardown panic");
            }
        }
    }
    struct ExitGuard(Probe, Probe, Exit);
    impl ProcessExecutionGuard for ExitGuard {
        fn enter(&self) -> Result<Box<dyn Any>, phenix_graph::Failure> {
            self.0.attempt();
            self.1.attempt();
            match self.2 {
                Exit::Reject => Err(phenix_graph::Failure::application_message(
                    "application guard rejected",
                )),
                Exit::EnterPanic => {
                    std::panic::panic_any(Token(self.0.clone(), self.1.clone(), false))
                }
                Exit::DropReentry | Exit::DropPanic => Ok(Box::new(Token(
                    self.0.clone(),
                    self.1.clone(),
                    matches!(self.2, Exit::DropPanic),
                ))),
                Exit::Clean => Ok(Box::new(())),
            }
        }
    }

    let independent = Kernel::build([], Arc::new(LocalProcessDispatcher)).unwrap();
    let independent = Arc::new(independent);
    let independent_probe = Probe::default();
    *independent_probe.kernel.lock().unwrap() = Some(Arc::downgrade(&independent));
    let (send, receive) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
    let worker = thread::spawn(move || {
        for task in receive {
            task();
        }
    });
    let worker_id = worker.thread().id();
    for inherited in [false, true] {
        for exit in [
            Exit::Reject,
            Exit::EnterPanic,
            Exit::DropReentry,
            Exit::DropPanic,
            Exit::Clean,
        ] {
            // A fresh real job follows each failed job on the same OS worker.
            // The session itself may remain Failed; TLS must not outlive run().
            for current in [exit, Exit::Clean] {
                let independent_before = independent_probe.attempts.lock().unwrap().len();
                let probe = Probe::default();
                let mut options = BuildOptions::default();
                options.execution.execution_guards.push(Arc::new(ExitGuard(
                    probe.clone(),
                    independent_probe.clone(),
                    current,
                )));
                let snapshot = support::snapshot(
                    "worker",
                    WorkerPlugin {
                        probe: probe.clone(),
                        mode: Mode::Process,
                    },
                );
                let kernel = Kernel::build_with_options(
                    [snapshot],
                    options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
                )
                .unwrap();
                let kernel = Arc::new(kernel);
                *probe.kernel.lock().unwrap() = Some(Arc::downgrade(&kernel));
                kernel
                    .inject("run", phenix_graph::Value::local(()))
                    .unwrap();
                let (_, job) = kernel.with_session(|s| s.next_job().unwrap()).unwrap();
                let (done, completion) = mpsc::channel();
                let worker_kernel = kernel.clone();
                let independent = independent.clone();
                send.send(Box::new(move || {
                    assert_eq!(thread::current().id(), worker_id);
                    let result = if inherited {
                        worker_kernel
                            .with_session(|_| {
                                let completion = job.run();
                                // KernelExecutionGuard::inherit did not own this
                                // outer marker and must not remove it on teardown.
                                assert_eq!(
                                    worker_kernel.with_session(|_| ()),
                                    Err(phenix_kernel::SessionAccessError::Reentrant)
                                );
                                independent.with_session(|_| ()).unwrap();
                                completion
                            })
                            .unwrap()
                    } else {
                        job.run()
                    };
                    worker_kernel.with_session(|_| ()).unwrap();
                    independent.with_session(|_| ()).unwrap();
                    done.send(result).unwrap();
                }))
                .unwrap();
                let completion = completion
                    .recv_timeout(Duration::from_secs(5))
                    .expect("reused worker failed to finish guard cleanup");
                kernel
                    .with_session(|s| s.complete_job(completion).unwrap())
                    .unwrap();
                let failed = kernel.with_session(|s| s.failure().is_some()).unwrap();
                assert_eq!(
                    failed,
                    matches!(current, Exit::Reject | Exit::EnterPanic | Exit::DropPanic),
                    "{current:?}, inherited={inherited}"
                );
                let attempts = probe.attempts.lock().unwrap();
                assert_eq!(
                    attempts.len(),
                    match current {
                        Exit::Reject => 1,
                        Exit::EnterPanic | Exit::Clean => 2,
                        Exit::DropReentry | Exit::DropPanic => 3,
                    }
                );
                for (thread, result) in attempts.iter() {
                    assert_eq!(*thread, worker_id);
                    assert_eq!(*result, Err(phenix_kernel::SessionAccessError::Reentrant));
                }
                // Keep callback observations outside the contained panic path:
                // an independent-kernel failure must not look like the expected
                // application guard rejection or teardown panic.
                let independent_attempts = independent_probe.attempts.lock().unwrap();
                assert_eq!(
                    independent_attempts.len() - independent_before,
                    match current {
                        Exit::Reject | Exit::Clean => 1,
                        Exit::EnterPanic | Exit::DropReentry | Exit::DropPanic => 2,
                    }
                );
                for (thread, result) in independent_attempts.iter() {
                    assert_eq!(*thread, worker_id);
                    assert_eq!(*result, Ok(()));
                }
            }
        }
    }
    drop(send);
    worker.join().unwrap();
}
