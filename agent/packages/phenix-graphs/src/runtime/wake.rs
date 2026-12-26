#[cfg(loom)]
use loom::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};
#[cfg(not(loom))]
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Default)]
struct WakeState {
    // Every notification advances this epoch, so that a WakeListener sees one that
    // came before it started to wait.
    epoch: u64,
    active: bool,
}

#[derive(Default)]
pub(super) struct WakeSignal {
    state: Mutex<WakeState>,
    changed: Condvar,
}
impl WakeSignal {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(WakeState {
                active: true,
                ..WakeState::default()
            }),
            changed: Condvar::new(),
        })
    }

    // The scheduler reads `pending` on its next refresh; the epoch only tells
    // listeners to drive the session again.
    fn wake(&self, slot: &WakeSlot) -> bool {
        let mut state = self.state.lock().unwrap();
        if !state.active || !slot.active.load(Ordering::Acquire) {
            return false;
        }
        // A swap, not a store: the scheduler swaps this flag without the lock, and
        // Loom only orders the two when both read and write.
        slot.pending.swap(true, Ordering::AcqRel);
        state.epoch = state.epoch.wrapping_add(1);
        self.changed.notify_all();
        true
    }

    // Retirement and wakes share one lock: an old handle either wakes the slot
    // before it retires, or sees that it is inactive. A restarted process gets a
    // new slot, so an old handle never reaches it.
    pub(super) fn retire(&self, slot: &WakeSlot) {
        let _state = self.state.lock().unwrap();
        slot.active.store(false, Ordering::Release);
        slot.pending.store(false, Ordering::Release);
    }

    fn notify(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        if !state.active {
            return false;
        }
        state.epoch = state.epoch.wrapping_add(1);
        self.changed.notify_all();
        true
    }
    pub(super) fn invalidate(&self) {
        let mut state = self.state.lock().unwrap();
        state.active = false;
        self.changed.notify_all();
    }
}
pub(super) struct WakeSlot {
    pub pending: AtomicBool,
    pub active: AtomicBool,
}
impl Default for WakeSlot {
    fn default() -> Self {
        Self {
            pending: AtomicBool::new(false),
            active: AtomicBool::new(true),
        }
    }
}
#[derive(Clone)]
pub struct WakeHandle {
    pub(super) slot: Arc<WakeSlot>,
    pub(super) signal: Arc<WakeSignal>,
}
impl WakeHandle {
    /// False means the registration was invalidated by finish/cancellation/drop.
    pub fn wake(&self) -> bool {
        self.signal.wake(&self.slot)
    }
}

/// Register before checking session state or a completion channel, then wait.
/// The epoch latch makes a notification between that check and wait observable.
#[cfg(not(loom))]
pub struct WakeListener {
    signal: Arc<WakeSignal>,
    observed: u64,
}
#[cfg(not(loom))]
impl WakeListener {
    pub(super) fn new(signal: Arc<WakeSignal>) -> Self {
        let observed = signal.state.lock().unwrap().epoch;
        Self { signal, observed }
    }
    pub fn wait_timeout(&mut self, timeout: Duration) -> bool {
        let state = self.signal.state.lock().unwrap();
        let (state, _) = self
            .signal
            .changed
            .wait_timeout_while(state, timeout, |s| s.active && s.epoch == self.observed)
            .unwrap();
        let notified = !state.active || state.epoch != self.observed;
        self.observed = state.epoch;
        notified
    }
}
#[derive(Clone)]
pub struct SessionNotifier(pub(super) Arc<WakeSignal>);
impl SessionNotifier {
    pub fn notify(&self) -> bool {
        self.0.notify()
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::*;

    #[test]
    fn a_retired_slot_rejects_wakes_and_its_replacement_accepts_them() {
        let signal = WakeSignal::new();
        let (old, fresh) = (WakeSlot::default(), WakeSlot::default());
        assert!(signal.wake(&old));
        assert!(old.pending.load(Ordering::Acquire));
        signal.retire(&old);
        assert!(!signal.wake(&old));
        assert!(!old.pending.load(Ordering::Acquire));
        assert!(signal.wake(&fresh));
        assert!(fresh.pending.load(Ordering::Acquire));
        assert!(!old.pending.load(Ordering::Acquire));
    }

    #[test]
    fn a_listener_sees_every_kind_of_change_once() {
        let signal = WakeSignal::new();
        let slot = WakeSlot::default();
        let mut listener = WakeListener::new(signal.clone());
        assert!(!listener.wait_timeout(Duration::ZERO));
        signal.wake(&slot);
        assert!(listener.wait_timeout(Duration::ZERO));
        assert!(!listener.wait_timeout(Duration::ZERO));
        signal.notify();
        assert!(listener.wait_timeout(Duration::ZERO));
        signal.invalidate();
        assert!(listener.wait_timeout(Duration::ZERO));
        assert!(!signal.wake(&slot));
        assert!(!signal.notify());
    }
}
