//! Model-check the *actual* production wake.rs, substituting only Loom's
//! instrumented Mutex, Condvar, Arc and AtomicBool for their std equivalents.
//! Build ONLY with RUSTFLAGS="--cfg loom" inside this independent crate.
#![allow(unexpected_cfgs)]

#[cfg(not(loom))]
compile_error!("This verifier requires RUSTFLAGS='--cfg loom'");

#[cfg(loom)]
#[allow(dead_code, unexpected_cfgs)]
mod wake {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/phenix-graphs/src/runtime/wake.rs"
    ));

    #[cfg(test)]
    mod loom_checks {
        use super::*;
        use loom::thread;
        use std::sync::atomic::{AtomicUsize, Ordering as CountOrdering};

        // Explicitly bounded exploration rather than a false claim of
        // exhaustiveness. The test logs how many schedules were explored.
        fn check(name: &'static str, case: impl Fn() + Send + Sync + 'static) {
            let schedules = std::sync::Arc::new(AtomicUsize::new(0));
            let progress = schedules.clone();
            let mut model = loom::model::Builder::new();
            model.max_threads = 3;
            model.max_branches = 1_000;
            model.preemption_bound = Some(2);
            model.max_permutations = Some(20_000);
            model.check(move || {
                case();
                progress.fetch_add(1, CountOrdering::Relaxed);
            });
            let explored = schedules.load(CountOrdering::Relaxed);
            assert!(explored > 1, "{name}: no meaningful schedule exploration");
            println!("{name}: explored {explored} Loom schedules (max 20000, preemptions <= 2)");
        }

        #[test]
        fn a_wake_racing_retirement_never_marks_the_retired_slot() {
            check("wake vs retirement", || {
                let signal = WakeSignal::new();
                let slot = Arc::new(WakeSlot::default());
                let waking = {
                    let (signal, slot) = (signal.clone(), slot.clone());
                    thread::spawn(move || signal.wake(&slot))
                };
                let retiring = {
                    let (signal, slot) = (signal.clone(), slot.clone());
                    thread::spawn(move || signal.retire(&slot))
                };
                let woken = waking.join().unwrap();
                retiring.join().unwrap();
                assert!(!slot.active.load(Ordering::Acquire));
                assert!(!slot.pending.load(Ordering::Acquire));
                assert!(!signal.wake(&slot));
                assert_eq!(signal.state.lock().unwrap().epoch, u64::from(woken));
            });
        }

        #[test]
        fn an_old_handle_never_reaches_the_replacement() {
            check("retired slot vs replacement", || {
                let signal = WakeSignal::new();
                let old = Arc::new(WakeSlot::default());
                let fresh = Arc::new(WakeSlot::default());
                let waking = {
                    let (signal, old) = (signal.clone(), old.clone());
                    thread::spawn(move || {
                        signal.wake(&old);
                        signal.wake(&old);
                    })
                };
                let replacing = {
                    let (signal, old) = (signal.clone(), old.clone());
                    thread::spawn(move || signal.retire(&old))
                };
                waking.join().unwrap();
                replacing.join().unwrap();
                assert!(!old.pending.load(Ordering::Acquire));
                assert!(!fresh.pending.load(Ordering::Acquire));
                assert!(signal.wake(&fresh));
                assert!(fresh.pending.load(Ordering::Acquire));
            });
        }

        #[test]
        fn a_wake_is_seen_by_the_scheduler_or_stays_pending() {
            check("wakes vs scheduler refresh", || {
                let signal = WakeSignal::new();
                let slot = Arc::new(WakeSlot::default());
                let waking = {
                    let (signal, slot) = (signal.clone(), slot.clone());
                    thread::spawn(move || assert!(signal.wake(&slot)))
                };
                let refreshing = {
                    let slot = slot.clone();
                    // The scheduler takes the flag without the signal's lock.
                    thread::spawn(move || {
                        let first = slot.pending.swap(false, Ordering::AcqRel);
                        let second = slot.pending.swap(false, Ordering::AcqRel);
                        assert!(!(first && second), "one wake resumed twice");
                        first || second
                    })
                };
                waking.join().unwrap();
                let seen = refreshing.join().unwrap();
                assert_ne!(seen, slot.pending.swap(false, Ordering::AcqRel));
                assert_eq!(signal.state.lock().unwrap().epoch, 1);
            });
        }

        #[test]
        fn a_plugin_lock_held_across_a_wake_cannot_deadlock() {
            check("plugin lock vs wake", || {
                let signal = WakeSignal::new();
                let slot = Arc::new(WakeSlot::default());
                let plugin = Arc::new(Mutex::new(()));
                let threads = [false, true].map(|through_slot| {
                    let (signal, slot) = (signal.clone(), slot.clone());
                    let plugin = plugin.clone();
                    thread::spawn(move || {
                        let _guard = plugin.lock().unwrap();
                        assert!(if through_slot {
                            signal.wake(&slot)
                        } else {
                            signal.notify()
                        });
                    })
                });
                signal.notify();
                for thread in threads {
                    thread.join().unwrap();
                }
                assert_eq!(signal.state.lock().unwrap().epoch, 3);
                assert!(slot.pending.load(Ordering::Acquire));
            });
        }

        #[test]
        fn an_ended_session_rejects_late_wakes() {
            check("notifications vs invalidation", || {
                let signal = WakeSignal::new();
                let slot = Arc::new(WakeSlot::default());
                let notifying = {
                    let (signal, slot) = (signal.clone(), slot.clone());
                    thread::spawn(move || {
                        u64::from(signal.wake(&slot)) + u64::from(signal.notify())
                    })
                };
                let ending = {
                    let signal = signal.clone();
                    thread::spawn(move || signal.invalidate())
                };
                let accepted = notifying.join().unwrap();
                ending.join().unwrap();
                assert!(!signal.notify());
                assert!(!signal.wake(&slot));
                let state = signal.state.lock().unwrap();
                assert!(!state.active);
                assert_eq!(state.epoch, accepted);
            });
        }
    }
}
