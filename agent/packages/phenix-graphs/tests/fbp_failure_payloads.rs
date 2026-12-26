//! Adapter definition ownership and contained final snapshot/typed-owner cleanup.
use phenix_graph::{
    CallbackPhase, Failure, FailureKind, GraphOrigin, Value,
    connection::{
        AdapterRef, ConnectionError, ConnectionQueue, ConnectionSet, EdgeAdapter, FanoutTarget,
        Packet, PacketDestructorPanicked,
    },
};
use std::{
    error::Error,
    fmt,
    num::NonZeroUsize,
    sync::{Arc, Mutex, Weak},
};

type Events = Arc<Mutex<Vec<usize>>>;

#[derive(Debug)]
struct Witness {
    owners: Vec<Weak<()>>,
    events: Events,
    event: usize,
}
impl Witness {
    fn check(&self) {
        assert!(self.owners.iter().all(|owner| owner.upgrade().is_some()));
    }
}
impl Drop for Witness {
    fn drop(&mut self) {
        self.check();
        self.events.lock().unwrap().push(self.event);
    }
}

#[derive(Debug)]
struct Cause {
    witness: Option<Witness>,
    panic: bool,
}
impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.witness.as_ref().unwrap().check();
        f.write_str("adapter concrete cause")
    }
}
impl Error for Cause {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.witness.as_ref().unwrap().check();
        None
    }
}
impl Drop for Cause {
    fn drop(&mut self) {
        let witness = self.witness.take().unwrap();
        witness.check();
        if self.panic {
            std::panic::panic_any(witness);
        }
        drop(witness);
    }
}

struct Input(Events);
impl Drop for Input {
    fn drop(&mut self) {
        self.0.lock().unwrap().push(0);
    }
}

struct PanickingLease(Option<Witness>);
impl Drop for PanickingLease {
    fn drop(&mut self) {
        let witness = self.0.take().unwrap();
        witness.check();
        witness.events.lock().unwrap().push(witness.event - 100);
        std::panic::panic_any(witness);
    }
}

struct Ordinary {
    leases: Vec<Weak<PanickingLease>>,
    witness: Witness,
}
impl Drop for Ordinary {
    fn drop(&mut self) {
        assert!(self.leases.iter().all(|lease| lease.upgrade().is_some()));
        self.witness.check();
    }
}

#[test]
fn leased_failure_reports_actual_contained_cause_panic_without_cloning_or_detaching() {
    for shared in [false, true] {
        let events = Events::default();
        let code = Arc::new(());
        let envelope = Arc::new(());
        let owners = vec![Arc::downgrade(&code), Arc::downgrade(&envelope)];
        let failure = Failure::external(
            "exact failure",
            Cause {
                witness: Some(Witness {
                    owners: owners.clone(),
                    events: events.clone(),
                    event: 1,
                }),
                panic: true,
            },
        )
        .with_lease(code);
        let address = failure.source().unwrap().downcast_ref::<Cause>().unwrap() as *const Cause;
        let source = Value::local(failure).with_lease(envelope);
        let managed = source.leased_shared::<Failure>().unwrap();
        assert!(std::ptr::eq(source.borrow::<Failure>().unwrap(), &*managed));
        assert_eq!(
            managed.source().unwrap().downcast_ref::<Cause>().unwrap() as *const Cause,
            address
        );
        let other = shared.then(|| managed.clone());
        assert!(
            !source.dispose_catching(),
            "shared payload cleanup is deferred"
        );
        assert!(events.lock().unwrap().is_empty());
        assert_eq!(managed.dispose_catching(), !shared);
        if let Some(other) = other {
            assert!(events.lock().unwrap().is_empty());
            assert!(owners.iter().all(|owner| owner.upgrade().is_some()));
            assert_eq!(
                other.source().unwrap().downcast_ref::<Cause>().unwrap() as *const Cause,
                address
            );
            assert!(other.dispose_catching());
        }
        assert_eq!(*events.lock().unwrap(), [1]);
        assert!(owners.iter().all(|owner| owner.upgrade().is_none()));
    }
}

#[test]
fn unrelated_leased_payloads_keep_the_same_managed_cleanup_contract() {
    for panics in [false, true] {
        struct Payload(Option<Witness>, bool);
        impl Drop for Payload {
            fn drop(&mut self) {
                let witness = self.0.take().unwrap();
                if self.1 {
                    std::panic::panic_any(witness);
                }
                drop(witness);
            }
        }
        let events = Events::default();
        let lease = Arc::new(());
        let weak = Arc::downgrade(&lease);
        let source = Value::local(Payload(
            Some(Witness {
                owners: vec![weak.clone()],
                events: events.clone(),
                event: 1,
            }),
            panics,
        ))
        .with_lease(lease);
        let managed = source.leased_shared::<Payload>().unwrap();
        drop(source);
        assert_eq!(managed.dispose_catching(), panics);
        assert_eq!(*events.lock().unwrap(), [1]);
        assert!(weak.upgrade().is_none());
    }
}
