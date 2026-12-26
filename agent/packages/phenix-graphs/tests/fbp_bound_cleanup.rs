//! Every detached handle releases the leases it was given, even hostile ones.
use phenix_graph::{
    BoundDeclaration, CompiledNetwork, Failure, InputKey, Interface, NetworkBuilder, OutputKey,
    PortDef, Process, ProcessContext, Step,
};
use std::{
    num::NonZeroUsize,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, Weak},
};

type Log = Arc<Mutex<Vec<(&'static str, &'static str)>>>;
type Owners = Vec<Weak<dyn Send + Sync>>;

struct PanicPayload {
    name: &'static str,
    log: Log,
    owners: Owners,
}
impl Drop for PanicPayload {
    fn drop(&mut self) {
        assert!(
            self.owners.iter().all(|owner| owner.upgrade().is_some()),
            "panic payload lost code owners"
        );
        self.log.lock().unwrap().push((self.name, "payload"));
        // Exercise bounded containment of a second, destructor-originated panic.
        panic!("panic payload destructor");
    }
}

struct Probe {
    name: &'static str,
    log: Log,
    owners: Owners,
    hostile: bool,
}
impl Drop for Probe {
    fn drop(&mut self) {
        assert!(
            self.owners.iter().all(|owner| owner.upgrade().is_some()),
            "value lost code owners"
        );
        self.log.lock().unwrap().push((self.name, "drop"));
        if self.hostile {
            std::panic::panic_any(PanicPayload {
                name: self.name,
                log: self.log.clone(),
                owners: self.owners.clone(),
            });
        }
    }
}

struct Idle;
impl Process for Idle {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, Failure> {
        Ok(Step::Finished)
    }
}
fn network() -> CompiledNetwork {
    let mut builder = NetworkBuilder::new();
    let worker = builder
        .node(
            "worker",
            Arc::new(
                Interface::new(
                    [PortDef::local::<i64>("in")],
                    [PortDef::local::<i64>("out")],
                )
                .unwrap(),
            ),
            Arc::new(|| Idle),
        )
        .unwrap();
    builder
        .expose_input(
            "input",
            worker.input::<i64>("in").unwrap(),
            NonZeroUsize::new(1).unwrap(),
        )
        .unwrap();
    builder
        .expose_output("output", worker.output::<i64>("out").unwrap())
        .unwrap();
    builder.build().unwrap().compile().unwrap()
}
fn probe(name: &'static str, log: &Log, owners: &Owners, hostile: bool) -> Probe {
    Probe {
        name,
        log: log.clone(),
        owners: owners.clone(),
        hostile,
    }
}
fn declaration(compiled: &CompiledNetwork, path: &str, log: &Log) -> (BoundDeclaration, Owners) {
    let guard: Arc<dyn Send + Sync> = Arc::new(());
    let guard_owners = vec![Arc::downgrade(&guard)];
    let first: Arc<dyn Send + Sync> = Arc::new(probe("lease1", log, &guard_owners, true));
    let second: Arc<dyn Send + Sync> = Arc::new(probe("lease2", log, &guard_owners, true));
    let owners = vec![
        Arc::downgrade(&guard),
        Arc::downgrade(&first),
        Arc::downgrade(&second),
    ];
    (
        compiled
            .declaration(path)
            .unwrap()
            .with_lease(guard)
            .with_lease(first)
            .with_lease(second),
        owners,
    )
}
fn assert_cleaned(log: &Log, names: &[&'static str], owners: &Owners) {
    let events = log.lock().unwrap();
    for &name in names {
        assert_eq!(
            events
                .iter()
                .filter(|event| **event == (name, "drop"))
                .count(),
            1,
            "{events:?}"
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| **event == (name, "payload"))
                .count(),
            1,
            "{events:?}"
        );
    }
    let lease2 = events
        .iter()
        .position(|event| *event == ("lease2", "drop"))
        .unwrap();
    let lease1 = events
        .iter()
        .position(|event| *event == ("lease1", "drop"))
        .unwrap();
    assert!(lease2 < lease1, "lease cleanup must be reverse: {events:?}");
    for &name in names.iter().filter(|name| !name.starts_with("lease")) {
        assert!(
            events
                .iter()
                .position(|event| *event == (name, "payload"))
                .unwrap()
                < lease2,
            "{events:?}"
        );
    }
    assert!(owners.iter().all(|owner| owner.upgrade().is_none()));
}

#[test]
fn every_detached_handle_contains_each_final_hostile_lease_and_panic_payload() {
    for kind in ["declaration", "input", "output", "ingress", "capture"] {
        let compiled = network();
        let log = Log::default();
        let (declaration, owners) = declaration(&compiled, "worker", &log);
        let handle: Box<dyn Send + Sync> = match kind {
            "declaration" => Box::new(declaration.clone()),
            "input" => Box::new(declaration.input::<i64>("in").unwrap()),
            "output" => Box::new(declaration.output::<i64>("out").unwrap()),
            _ => {
                // Public exports issue their own handles; attach the exact same
                // explicit owners without granting an internal endpoint privilege.
                let held: Vec<_> = owners
                    .iter()
                    .map(|owner| owner.upgrade().unwrap())
                    .collect();
                if kind == "ingress" {
                    let mut ingress = compiled
                        .bind_ingress("input", InputKey::<i64>::new("in"))
                        .unwrap();
                    for lease in held {
                        ingress = ingress.with_lease(lease);
                    }
                    Box::new(ingress)
                } else {
                    let mut capture = compiled
                        .bind_capture("output", OutputKey::<i64>::new("out"))
                        .unwrap();
                    for lease in held {
                        capture = capture.with_lease(lease);
                    }
                    Box::new(capture)
                }
            }
        };
        drop((declaration, compiled));
        assert!(
            catch_unwind(AssertUnwindSafe(|| drop(handle))).is_ok(),
            "{kind}"
        );
        assert_cleaned(&log, &["lease1", "lease2"], &owners);
    }
}
