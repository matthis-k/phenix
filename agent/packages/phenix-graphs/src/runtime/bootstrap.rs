//! Native session construction phases: validate before callbacks, spawn, wire, activate.
use super::*;

/// Reject static configuration before invoking any plugin-owned factory.
fn check_options(compiled: &CompiledNetwork, options: &SessionOptions) -> Option<Failure> {
    let unknown = options
        .resources
        .keys()
        .find(|path| compiled.process_index(path).is_none())
        .map(|path| RuntimeError::UnknownConfiguration { path: path.clone() });
    let invalid_discard = || {
        options
            .discard_outputs
            .iter()
            .find(|(path, output)| {
                compiled.process_index(path).is_none_or(|index| {
                    compiled.processes()[index]
                        .interface()
                        .output(output)
                        .is_none()
                })
            })
            .map(|(path, output)| RuntimeError::InvalidDiscard {
                path: path.clone(),
                output: output.clone(),
            })
    };
    unknown.or_else(invalid_discard).map(RuntimeError::failure)
}

fn spawn_processes(
    compiled: &CompiledNetwork,
    options: &SessionOptions,
    mut initial_failure: Option<Failure>,
) -> (Vec<RuntimeProcess>, Option<Failure>) {
    let processes: Vec<_> = compiled
        .processes()
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let handoff = {
                let process = if initial_failure.is_some() {
                    Box::new(UnavailableProcess) as Box<dyn crate::process::Process>
                } else {
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        p.factory().spawn()
                    })) {
                        Ok(process) => process,
                        Err(payload) => {
                            initial_failure = Some(
                                crate::process::callback_panicked(
                                    CallbackPhase::Construct,
                                    payload,
                                )
                                .with_context(
                                    crate::FailureContext {
                                        process: Some(index),
                                        path: Some(p.path().into()),
                                        phase: Some(CallbackPhase::Construct),
                                        ..Default::default()
                                    },
                                ),
                            );
                            Box::new(UnavailableProcess)
                        }
                    }
                };
                let handoff = ProcessHandoff::new(process);
                match &options.lease {
                    Some(lease) => handoff.with_lease(lease.clone()),
                    None => handoff,
                }
            };
            let readiness = if initial_failure.is_some() {
                Readiness::default()
            } else {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    p.factory().readiness()
                })) {
                    Ok(readiness) => readiness,
                    Err(payload) => {
                        initial_failure = Some(
                            crate::process::callback_panicked(
                                CallbackPhase::FactoryReadiness,
                                payload,
                            )
                            .with_context(crate::FailureContext {
                                process: Some(index),
                                path: Some(p.path().into()),
                                phase: Some(CallbackPhase::FactoryReadiness),
                                ..Default::default()
                            }),
                        );
                        Readiness::default()
                    }
                }
            };
            RuntimeProcess {
                handoff,
                inputs: p
                    .interface()
                    .inputs()
                    .keys()
                    .map(|name| InputPort {
                        name: name.clone(),
                        queues: vec![],
                        cursor: 0,
                        eos_delivered: false,
                    })
                    .collect(),
                outputs: p
                    .interface()
                    .outputs()
                    .keys()
                    .map(|name| (name.clone(), vec![]))
                    .collect(),
                pending: None,
                pending_targets: vec![],
                readiness,
                cursor: 0,
                last_request: None,
                queued: false,
                done: false,
                wake: Arc::new(WakeSlot::default()),
                request: None,
                resources: options.resources.get(p.path()).cloned().unwrap_or_default(),
            }
        })
        .collect();

    (processes, initial_failure)
}

struct WiredQueues {
    queues: Vec<ConnectionQueue>,
    endpoints: Vec<(QueueEndpoint, QueueEndpoint)>,
    ingress: BTreeMap<String, Vec<usize>>,
    captures: BTreeMap<String, usize>,
}

fn wire_queues(
    compiled: &CompiledNetwork,
    options: &SessionOptions,
    processes: &mut [RuntimeProcess],
) -> WiredQueues {
    let mut queues = vec![];
    let mut endpoints = vec![];
    let mut ingress = BTreeMap::new();
    let mut captures = BTreeMap::new();
    for edge in compiled.connections() {
        let (from, output) = edge.from();
        let (to, input) = edge.to();
        let index = queues.len();
        queues.push(ConnectionQueue::new(
            edge.capacity(),
            compiled.processes()[from].interface().outputs()[output]
                .value
                .clone(),
        ));
        processes[from].outputs.get_mut(output).unwrap().push(index);
        processes[to]
            .inputs
            .iter_mut()
            .find(|p| p.name == input)
            .unwrap()
            .queues
            .push(index);
        endpoints.push((
            QueueEndpoint::Process {
                index: from,
                port: output.into(),
            },
            QueueEndpoint::Process {
                index: to,
                port: input.into(),
            },
        ));
    }
    for (name, targets) in compiled.inputs() {
        let mut indices = vec![];
        for (to, input) in targets {
            let index = queues.len();
            queues.push(ConnectionQueue::new(
                compiled.ingress_capacities()[name],
                compiled.interface().inputs()[name].value.clone(),
            ));
            processes[*to]
                .inputs
                .iter_mut()
                .find(|p| p.name == *input)
                .unwrap()
                .queues
                .push(index);
            endpoints.push((
                QueueEndpoint::Input,
                QueueEndpoint::Process {
                    index: *to,
                    port: input.clone(),
                },
            ));
            indices.push(index);
        }
        ingress.insert(name.clone(), indices);
    }
    for (name, (from, output)) in compiled.outputs() {
        let index = queues.len();
        queues.push(ConnectionQueue::new(
            options.capture_capacity,
            compiled.interface().outputs()[name].value.clone(),
        ));
        processes[*from]
            .outputs
            .get_mut(output)
            .unwrap()
            .push(index);
        endpoints.push((
            QueueEndpoint::Process {
                index: *from,
                port: output.clone(),
            },
            QueueEndpoint::Capture(name.clone()),
        ));
        captures.insert(name.clone(), index);
    }

    WiredQueues {
        queues,
        endpoints,
        ingress,
        captures,
    }
}

impl NetworkSession {
    pub(super) fn new(compiled: CompiledNetwork, mut options: SessionOptions) -> Self {
        if let Some(lease) = compiled.execution_lease() {
            options.lease = Some(crate::network::HandleLeases::append(
                options.lease.take(),
                vec![lease],
            ));
        }
        let failure = check_options(&compiled, &options);
        let (mut processes, failure) = spawn_processes(&compiled, &options, failure);
        let WiredQueues {
            queues,
            endpoints,
            ingress,
            captures,
        } = wire_queues(&compiled, &options, &mut processes);
        let mut session = Self {
            compiled,
            transport: ConnectionSet::new(queues),
            processes,
            ingress,
            captures,
            endpoints,
            ready: VecDeque::new(),
            terminal: None,
            failure: None,
            publications: 0,
            discard_outputs: options.discard_outputs,
            session_id: request::session_id(),
            next_request: 0,
            max_requests: options.max_requests.get(),
            requests: BTreeMap::new(),
            signal: WakeSignal::new(),
            dispatcher: options.dispatcher,
            execution_guards: options.execution_guards,
            lease: options.lease,
        };
        match failure {
            Some(failure) => session.fail(failure),
            // A process without inputs has nothing to wait for and finishes here.
            None => session.refresh(),
        }
        session
    }
}
