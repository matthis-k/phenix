//! Owned jobs, retained publication and cooperative dispatch.
use super::*;

impl NetworkSession {
    /// Completion authority stays in the handoff; the runner owns the job.
    /// Publication retries happen here, never by re-running a completed step.
    pub fn next_job(&mut self) -> Option<(usize, ActivationJob)> {
        self.refresh();
        while let Some(index) = self.ready.pop_front() {
            self.processes[index].queued = false;
            if self.processes[index].pending.is_some() {
                self.publish(index);
                self.refresh();
                if self.terminal.is_some() {
                    return None;
                }
                continue;
            }
            let mut job = self.processes[index].handoff.next_job().unwrap();
            let ticket = job.ticket();
            job = job.with_metadata(ActivationMetadata {
                session: self.session_id,
                request: self.processes[index].request,
                process: index,
                path: self.compiled.processes()[index].path().into(),
                activation: ticket.activation(),
                step: ticket.sequence(),
                origin: self.compiled.processes()[index].origin().cloned(),
            });
            for guard in &self.execution_guards {
                job = job.with_guard(guard.clone());
            }
            return Some((index, job));
        }
        None
    }
    /// Translate one owned emission into a prepared transport transaction.
    /// False means validation has already recorded a process failure and
    /// the completion must retain its historical early-return behavior.
    fn stage_completed_emission(
        &mut self,
        index: usize,
        ticket: StepTicket,
        emission: crate::process::ProcessEmission,
    ) -> bool {
        let process = &self.compiled.processes()[index];
        let actual = emission.value.identity();
        let error = match process.interface().output(&emission.output) {
            None => Some(
                RuntimeError::UnknownOutput {
                    process: index,
                    path: process.path().into(),
                    output: emission.output.clone(),
                }
                .failure(),
            ),
            Some(port) if port.value != actual => Some(
                RuntimeError::EmissionType {
                    process: index,
                    path: process.path().into(),
                    output: emission.output.clone(),
                    expected: port.value.clone(),
                    actual,
                }
                .failure(),
            ),
            Some(_) => None,
        };
        if let Some(error) = error {
            self.fail_emission(index, ticket, emission, error);
            return false;
        }
        let outgoing = self.processes[index].outputs[&emission.output].as_slice();
        let indices = if let Some(destinations) = &emission.destinations {
            let selection = (|| -> Result<Vec<usize>, Failure> {
                let budget = outgoing
                    .iter()
                    .filter(|q| matches!(self.endpoints[**q].1, QueueEndpoint::Process { .. }))
                    .count();
                // Reject oversized process-produced lists before allocating
                // routing maps, copying targets, or preparing any payload.
                if destinations.len() > budget {
                    return Err(RuntimeError::SelectionBudget {
                        budget,
                        actual: destinations.len(),
                    }
                    .failure());
                }
                let connected: BTreeMap<_, _> = outgoing
                    .iter()
                    .filter_map(|q| match &self.endpoints[*q].1 {
                        QueueEndpoint::Process { index, port } => {
                            Some(((*index, port.as_str()), *q))
                        }
                        _ => None,
                    })
                    .collect();
                let mut selected = BTreeSet::new();
                for (position, path) in destinations.iter().enumerate() {
                    let target = self
                        .compiled
                        .resolve_input(path)
                        .ok_or_else(|| RuntimeError::UnknownSelection { position }.failure())?;
                    let queue = connected
                        .get(&(target, path.port.as_str()))
                        .ok_or_else(|| {
                            RuntimeError::UnconnectedSelection {
                                path: path.process.clone(),
                                input: path.port.clone(),
                            }
                            .failure()
                        })?;
                    if !selected.insert(*queue) {
                        return Err(RuntimeError::DuplicateSelection {
                            path: path.process.clone(),
                            input: path.port.clone(),
                        }
                        .failure());
                    }
                }
                Ok(outgoing
                    .iter()
                    .copied()
                    .filter(|q| {
                        selected.contains(q)
                            || matches!(self.endpoints[*q].1, QueueEndpoint::Capture(_))
                    })
                    .collect())
            })();
            match selection {
                Ok(indices) => indices,
                Err(error) => {
                    self.fail_emission(index, ticket, emission, error);
                    return false;
                }
            }
        } else {
            outgoing.to_vec()
        };
        if indices.is_empty()
            && emission.destinations.is_none()
            && !self.discard_outputs.contains(&(
                self.compiled.processes()[index].path().to_owned(),
                emission.output.clone(),
            ))
        {
            let error = RuntimeError::UnconnectedOutput {
                path: self.compiled.processes()[index].path().into(),
                output: emission.output.clone(),
            }
            .failure();
            self.fail_emission(index, ticket, emission, error);
            return false;
        }
        let mut packet = Packet::new(emission.value);
        packet.origin = self.compiled.processes()[index].origin().cloned();
        if let Some(lease) = &self.lease {
            packet = packet.with_lease(lease.clone());
        }
        packet.metadata = Some(Arc::new(CaptureMetadata {
            session: self.session_id,
            process: Some(index),
            output: emission.output.clone(),
            activation: ticket.activation(),
            request: self.processes[index].request,
            capture: None,
        }));
        let prepared = self.transport.prepare(&packet, &indices).map_err(|error| {
            Failure::external("fanout connection rejected", error)
                .with_kind(FailureKind::Framework)
                .retain_leases(packet.value().known_leases())
        });
        let cleanup = packet.into_value().dispose_with_cleanup(|| {
            self.enrich_failure(
                Some(index),
                RuntimeError::DestructorPanicked {
                    stage: CleanupStage::Failure,
                }
                .failure()
                .with_context(crate::FailureContext {
                    ticket: Some(ticket),
                    output: Some(emission.output.clone()),
                    phase: Some(CallbackPhase::Cleanup),
                    ..Default::default()
                }),
            )
        });
        match prepared {
            Ok(mut transaction) => {
                for queue in &indices {
                    if let QueueEndpoint::Capture(name) = &self.endpoints[*queue].1 {
                        transaction.stamp_capture(*queue, name);
                    }
                }
                self.processes[index].pending = Some(transaction);
                self.processes[index].pending_targets = indices;
                let mut cleanup = cleanup.into_iter();
                if let Some(failure) = cleanup.next() {
                    self.fail_process(index, cleanup.fold(failure, Failure::with_cleanup));
                }
            }
            Err(mut failure) => {
                let mut context = failure.context().clone();
                context.ticket = Some(ticket);
                context.output = Some(emission.output);
                failure = failure.with_context(context);
                for secondary in cleanup {
                    failure = failure.with_cleanup(secondary);
                }
                self.fail_process(index, failure);
            }
        }
        true
    }
    pub fn complete(
        &mut self,
        index: usize,
        completion: CompletedStep,
    ) -> Result<(), (HandoffError, Box<CompletedStep>)> {
        let ticket = completion.ticket();
        let Some(p) = self.processes.get_mut(index) else {
            return Err((HandoffError::ForeignCompletion, Box::new(completion)));
        };
        let result = p.handoff.complete(completion)?;
        match result {
            Ok(Step::Emit(emission)) => {
                if !self.stage_completed_emission(index, ticket, emission) {
                    return Ok(());
                }
            }
            Ok(Step::WaitWake) => {}
            Ok(Step::Finished) => self.finish(index),
            Ok(Step::Complete) => {
                self.processes[index].request = None;
            }
            Err(error) => self.fail_process(index, error),
        }
        self.refresh();
        Ok(())
    }
    pub fn reject(
        &mut self,
        index: usize,
        job: ActivationJob,
    ) -> Result<(), (HandoffError, ActivationJob)> {
        let Some(p) = self.processes.get_mut(index) else {
            return Err((HandoffError::ForeignCompletion, job));
        };
        let cleanup = p.handoff.reject(job)?;
        if let Err(failure) = cleanup {
            self.fail_process(index, failure);
        }
        self.refresh();
        Ok(())
    }
    pub fn complete_job(
        &mut self,
        completion: CompletedStep,
    ) -> Result<(), (HandoffError, Box<CompletedStep>)> {
        let Some(index) = self
            .processes
            .iter()
            .position(|p| p.handoff.owns(completion.ticket()))
        else {
            return Err((HandoffError::ForeignCompletion, Box::new(completion)));
        };
        self.complete(index, completion)
    }
    fn publish(&mut self, index: usize) {
        let transaction = self.processes[index].pending.as_mut().unwrap();
        match self.transport.commit(transaction) {
            Ok(()) => {
                self.processes[index].pending = None;
                self.processes[index].pending_targets.clear();
                self.processes[index]
                    .handoff
                    .publication_committed()
                    .unwrap();
                self.publications = self.publications.saturating_add(1);
            }
            Err(ConnectionError::Full) => {}
            Err(error) => self.fail_process(
                index,
                Failure::external("process publication failed", error)
                    .with_kind(FailureKind::Framework),
            ),
        }
    }
    /// The budget counts process steps; publication retries do not execute code
    /// and are bounded by the number of retained per-process transactions.
    /// Both drivers stop at quiescence or external backpressure. Neither spins
    /// waiting for an ingress, capture consumer, worker completion, or wake.
    pub fn run_until_idle(&mut self, budget: usize) -> RunReport {
        let before = self.publications;
        let mut steps = 0;
        while steps < budget {
            let Some((index, job)) = self.next_job() else {
                break;
            };
            let ticket = job.ticket();
            steps += 1;
            let dispatched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.dispatcher.dispatch(job)
            }));
            let dispatched = match dispatched {
                Ok(dispatched) => dispatched,
                Err(payload) => {
                    let failure =
                        crate::process::callback_panicked(CallbackPhase::Dispatch, payload);
                    if self.processes[index].handoff.outstanding() == Some(ticket) {
                        self.fail_process(index, failure);
                    }
                    break;
                }
            };
            match dispatched {
                DispatchResult::Completed(completion) => {
                    if let Err((error, _)) = self.complete(index, completion) {
                        self.fail(
                            self.enrich_failure(
                                Some(index),
                                Failure::external(
                                    "process dispatcher returned an invalid completion",
                                    error,
                                )
                                .with_kind(FailureKind::Framework),
                            ),
                        );
                        break;
                    }
                }
                DispatchResult::Deferred => {}
                DispatchResult::Rejected(job) => {
                    if let Err((error, _)) = self.reject(index, job) {
                        self.fail(
                            self.enrich_failure(
                                Some(index),
                                Failure::external(
                                    "process dispatcher returned an invalid rejected job",
                                    error,
                                )
                                .with_kind(FailureKind::Framework),
                            ),
                        );
                    }
                    break;
                }
            }
        }
        let state = self.state();
        RunReport {
            state,
            steps,
            publications: self.publications - before,
            budget_exhausted: steps == budget && state == SessionState::Runnable,
        }
    }

    fn fail_emission(
        &mut self,
        index: usize,
        ticket: StepTicket,
        emission: crate::ProcessEmission,
        failure: Failure,
    ) {
        let leases = emission.value.known_leases().to_vec();
        let mut context = failure.context().clone();
        context.output = Some(emission.output);
        context.ticket = Some(ticket);
        let mut failure = failure.with_context(context).retain_leases(&leases);
        if emission.value.dispose_catching() {
            let secondary = self.enrich_failure(
                Some(index),
                RuntimeError::DestructorPanicked {
                    stage: CleanupStage::Failure,
                }
                .failure()
                .with_context(crate::FailureContext {
                    ticket: Some(ticket),
                    output: failure.context().output.clone(),
                    phase: Some(CallbackPhase::Cleanup),
                    ..Default::default()
                })
                .retain_leases(&leases),
            );
            failure = failure.with_cleanup(secondary);
        }
        self.fail_process(index, failure);
    }
}
