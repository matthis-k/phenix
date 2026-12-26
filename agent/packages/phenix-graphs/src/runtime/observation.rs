//! Passive snapshots of committed session state.
use super::*;

impl NetworkSession {
    pub fn output_closed(&self, name: &str) -> Result<bool, ConnectionError> {
        let index = *self
            .captures
            .get(name)
            .ok_or(ConnectionError::InvalidDestination)?;
        let queue = &self.transport.queues()[index];
        Ok(queue.is_eos() || queue.reader_closed())
    }
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    pub(super) fn is_completed(&self) -> bool {
        self.processes.iter().all(|p| p.done)
            && self
                .transport
                .queues()
                .iter()
                .all(ConnectionQueue::is_empty)
            && self
                .ingress
                .values()
                .flatten()
                .all(|q| self.transport.queues()[*q].writer_closed())
    }

    /// Passive snapshot of already committed scheduler state.
    /// A newly delivered wake is scheduled by the next driver operation,
    /// never by a status query; no user readiness policy runs here.
    pub fn state(&self) -> SessionState {
        if let Some(state) = self.terminal {
            return state;
        }
        if !self.ready.is_empty()
            || self.processes.iter().any(|process| {
                process.handoff.state() == HandoffState::WaitingWake
                    && process.wake.pending.load(Ordering::Acquire)
            })
        {
            return SessionState::Runnable;
        }
        if self.is_completed() {
            return SessionState::Completed;
        }
        if self
            .transport
            .queues()
            .iter()
            .any(|queue| !queue.is_empty())
            || self.processes.iter().any(|p| {
                p.pending.is_some()
                    || matches!(
                        p.handoff.state(),
                        HandoffState::Dispatched | HandoffState::WaitingWake
                    )
            })
        {
            return SessionState::Waiting;
        }
        SessionState::Quiescent
    }
}
