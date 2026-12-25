use phenix_graph::{
    ComponentDef, Interface, NetworkBuilder, PortDef, Process, ProcessContext, ProcessFactory,
    Step,
    runtime::{Readiness, ReadinessPolicy, ReadinessSnapshot, RequestError, SessionState},
};
use std::{
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

fn one() -> NonZeroUsize {
    NonZeroUsize::new(1).unwrap()
}

struct Consume;
impl Process for Consume {
    fn step(&mut self, cx: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        cx.take("in");
        Ok(Step::Complete)
    }
}

struct PolicyFactory(Readiness);
impl ProcessFactory for PolicyFactory {
    fn spawn(&self) -> Box<dyn Process> {
        Box::new(Consume)
    }

    fn readiness(&self) -> Readiness {
        self.0.clone()
    }
}

#[test]
fn resolved_factory_readiness_is_validated_before_scheduling() {
    for policy in [
        Readiness::optional(vec![], vec!["missing".into()]),
        Readiness::optional(vec![], vec![]),
        Readiness::at_least(NonZeroUsize::new(2).unwrap()),
    ] {
        let mut builder = NetworkBuilder::new();
        let root = builder
            .add("root", Arc::new(ComponentDef::map(|value: i64| value)))
            .unwrap();
        let sink = builder
            .node(
                "sink",
                Arc::new(Interface::new([PortDef::local::<i64>("in")], []).unwrap()),
                Arc::new(PolicyFactory(policy)),
            )
            .unwrap();
        builder
            .expose_input("input", root.input::<i64>("input").unwrap(), one())
            .unwrap();
        builder
            .connect(
                root.output::<i64>("output").unwrap(),
                sink.input::<i64>("in").unwrap(),
                one(),
            )
            .unwrap();
        let mut session = builder.build().unwrap().compile().unwrap().start();
        assert_eq!(session.state(), SessionState::Failed);
        assert!(
            session
                .failure()
                .map(phenix_graph::Failure::summary)
                .unwrap()
                .contains("process sink:")
        );
        assert_eq!(session.begin_request(None), Err(RequestError::Stale));
        assert_eq!(session.run_until_idle(8).steps, 0);
    }
}

struct NotifiedPolicy {
    calls: Arc<AtomicUsize>,
    enabled: Arc<AtomicBool>,
}
impl ReadinessPolicy for NotifiedPolicy {
    fn notification_driven(&self) -> bool {
        true
    }

    fn select(&self, snapshot: &ReadinessSnapshot) -> Vec<String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.enabled.load(Ordering::SeqCst) {
            snapshot
                .heads
                .iter()
                .filter(|head| head.available)
                .map(|head| head.port.clone())
                .collect()
        } else {
            vec![]
        }
    }
}

#[test]
fn leased_factory_readiness_keeps_targeted_notification_contract() {
    for leased in [false, true] {
        let calls = Arc::new(AtomicUsize::new(0));
        let enabled = Arc::new(AtomicBool::new(false));
        let mut builder = NetworkBuilder::new();
        let sink = builder
            .node(
                "sink",
                Arc::new(Interface::new([PortDef::local::<i64>("in")], []).unwrap()),
                Arc::new(PolicyFactory(Readiness::new(Arc::new(NotifiedPolicy {
                    calls: calls.clone(),
                    enabled: enabled.clone(),
                })))),
            )
            .unwrap();
        builder
            .expose_input("input", sink.input::<i64>("in").unwrap(), one())
            .unwrap();
        for index in 0..4 {
            let name = format!("idle-{index}");
            let idle = builder
                .add(&name, Arc::new(ComponentDef::sink(|_: &i64| {})))
                .unwrap();
            builder
                .expose_input(name, idle.input::<i64>("input").unwrap(), one())
                .unwrap();
        }
        let compiled = builder.build().unwrap().compile().unwrap();
        let compiled = if leased {
            compiled.with_lease(Arc::new(()))
        } else {
            compiled
        };
        let mut session = compiled.start();
        let notifier = session.process_notifier("sink").unwrap();
        session.inject_local("input", 1_i64).unwrap();
        session.run_until_idle(1);
        let before = calls.load(Ordering::SeqCst);
        assert!(before > 0);
        for _ in 0..10 {
            assert_eq!(session.run_until_idle(1).steps, 0);
        }
        assert_eq!(calls.load(Ordering::SeqCst), before, "leased={leased}");
        enabled.store(true, Ordering::SeqCst);
        assert!(notifier.notify());
        assert_eq!(session.run_until_idle(8).steps, 1);
        assert_eq!(calls.load(Ordering::SeqCst), before + 1);
        assert_eq!(session.state(), SessionState::Quiescent);
        assert!(
            session
                .failure()
                .map(phenix_graph::Failure::summary)
                .is_none()
        );
    }
}
