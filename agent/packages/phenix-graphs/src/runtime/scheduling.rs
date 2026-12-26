//! Which processes can run, and the handles that wake them.
use super::*;

impl NetworkSession {
    /// Resumes one process that returned `Step::WaitWake`.
    pub fn wake_handle(&self, path: &str) -> Option<WakeHandle> {
        let index = self.compiled.process_index(path)?;
        (!self.processes[index].done && self.terminal.is_none()).then(|| WakeHandle {
            slot: self.processes[index].wake.clone(),
            signal: self.signal.clone(),
        })
    }
    pub fn wake_listener(&self) -> WakeListener {
        WakeListener::new(self.signal.clone())
    }
    pub fn notifier(&self) -> SessionNotifier {
        SessionNotifier(self.signal.clone())
    }

    pub(super) fn input_closed(&self, index: usize, port: usize) -> bool {
        self.processes[index].inputs[port]
            .queues
            .iter()
            .all(|queue| self.transport.queues()[*queue].is_eos())
    }

    /// Every writer has closed, but the packets that are left never satisfy the policy.
    fn stranded(&self, index: usize) -> bool {
        let mut queues = self.processes[index]
            .inputs
            .iter()
            .flat_map(|port| &port.queues)
            .map(|queue| &self.transport.queues()[*queue]);
        queues.clone().all(ConnectionQueue::writer_closed) && queues.any(|queue| !queue.is_empty())
    }

    /// Admit new work and queue what can run. True if the process finished. Its
    /// outputs then closed, which can end the processes behind it.
    fn refresh_process(&mut self, index: usize) -> bool {
        if self.processes[index].done {
            return false;
        }
        match self.processes[index].handoff.state() {
            HandoffState::WaitingWake => {
                if self.processes[index]
                    .wake
                    .pending
                    .swap(false, Ordering::AcqRel)
                {
                    self.processes[index].handoff.resume_wake().unwrap();
                }
            }
            HandoffState::Idle => {
                let selected = match self.selection(index) {
                    Ok(selected) => selected,
                    Err(error) => {
                        self.fail_process(index, error);
                        return false;
                    }
                };
                if !selected.ports.is_empty() {
                    let context = self.reserve(index, selected);
                    if let Err((error, _)) = self.processes[index].handoff.admit(context) {
                        self.fail_process(
                            index,
                            Failure::external("process reservation failed", error)
                                .with_kind(FailureKind::Framework),
                        );
                        return false;
                    }
                } else if self.processes[index]
                    .inputs
                    .iter()
                    .all(|port| port.eos_delivered)
                {
                    self.finish(index);
                    return true;
                } else if self.stranded(index) {
                    self.fail_input(index, InputFailureReason::Stranded);
                    return false;
                }
            }
            _ => {}
        }
        let p = &self.processes[index];
        let targets = || {
            p.pending_targets
                .iter()
                .map(|queue| &self.transport.queues()[*queue])
        };
        let runnable = p.handoff.state() == HandoffState::Ready
            || (p.pending.is_some()
                && (targets().any(|queue| queue.reader_closed() || queue.writer_closed())
                    || targets().all(|queue| !queue.is_full())));
        if runnable && !p.queued {
            self.processes[index].queued = true;
            self.ready.push_back(index);
        }
        false
    }

    /// Look at every process again after queues, wakes or processes changed.
    pub(super) fn refresh(&mut self) {
        loop {
            let mut finished = false;
            for index in 0..self.processes.len() {
                if self.terminal.is_some() {
                    return;
                }
                finished |= self.refresh_process(index);
            }
            if !finished {
                return;
            }
        }
    }
}
