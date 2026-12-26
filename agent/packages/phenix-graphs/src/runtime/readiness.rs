//! When an idle process may start, and which inputs it gets.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadinessError {
    UnknownPort { port: String },
    InvalidSelection { port: String },
}
impl std::fmt::Display for ReadinessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownPort { port } => write!(f, "unknown readiness port {port}"),
            Self::InvalidSelection { port } => write!(f, "invalid readiness selection for {port}"),
        }
    }
}
impl std::error::Error for ReadinessError {}
impl ReadinessError {
    fn failure(self) -> Failure {
        Failure::external(format!("{self}"), self).with_kind(FailureKind::Framework)
    }
}

/// Which inputs an idle process needs. All selected packets belong to the same
/// request, or to none.
#[derive(Clone, Default)]
pub enum Readiness {
    /// One packet on any input.
    #[default]
    Any,
    /// One packet on every input.
    All,
    Custom(Arc<dyn ReadinessPolicy>),
}
impl Readiness {
    pub fn from_policy(policy: impl ReadinessPolicy + 'static) -> Self {
        Self::Custom(Arc::new(policy))
    }

    fn correlated(&self) -> bool {
        matches!(self, Self::Custom(policy) if policy.correlated())
    }

    fn select(&self, snapshot: &ReadinessSnapshot) -> Vec<String> {
        let mut available = snapshot
            .heads
            .iter()
            .filter(|head| head.available)
            .map(|head| head.port.clone());
        match self {
            Self::Any => available.next().into_iter().collect(),
            Self::All => {
                let available: Vec<_> = available.collect();
                if available.len() == snapshot.heads.len() {
                    available
                } else {
                    vec![]
                }
            }
            Self::Custom(policy) => policy.select(snapshot),
        }
    }
}
impl std::fmt::Debug for Readiness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Any => "Any",
            Self::All => "All",
            Self::Custom(_) => "Custom",
        })
    }
}

#[derive(Clone, Debug)]
pub struct InputHead {
    pub port: String,
    pub available: bool,
    /// Every writer of this input has closed and its packets are consumed.
    pub closed: bool,
}
#[derive(Clone, Debug)]
pub struct ReadinessSnapshot {
    pub request: Option<RequestId>,
    pub heads: Vec<InputHead>,
}
pub trait ReadinessPolicy: Send + Sync {
    /// Look for this request's packets behind those of other requests. Packets
    /// outside a request are always taken in queue order.
    fn correlated(&self) -> bool {
        false
    }

    /// Select input ports; an empty selection waits. Every selected port must be
    /// available or closed, and at least one must be available. The answer must
    /// depend on the snapshot only: the session asks again when its queues change,
    /// not when other state does.
    fn select(&self, snapshot: &ReadinessSnapshot) -> Vec<String>;
}

/// A packet's queue and its position in that queue.
type PacketPosition = (usize, usize);

pub(super) struct Reservation {
    pub(super) ports: Vec<(usize, Option<PacketPosition>)>,
    request: Option<RequestId>,
}

impl NetworkSession {
    fn packet_for(
        &self,
        index: usize,
        port: usize,
        request: Option<RequestId>,
        correlated: bool,
    ) -> Option<PacketPosition> {
        let input = &self.processes[index].inputs[port];
        let depth = if correlated && request.is_some() {
            usize::MAX
        } else {
            1
        };
        (0..input.queues.len()).find_map(|offset| {
            let queue = input.queues[(input.cursor + offset) % input.queues.len()];
            self.transport.queues()[queue]
                .packets()
                .take(depth)
                .position(|packet| packet.request() == request)
                .map(|position| (queue, position))
        })
    }

    /// The requests with a packet that this process could take next, in queue order.
    fn candidates(&self, index: usize, order: &[usize]) -> Vec<Option<RequestId>> {
        let p = &self.processes[index];
        let correlated = p.readiness.correlated();
        let mut candidates = vec![];
        for port in order {
            let input = &p.inputs[*port];
            for offset in 0..input.queues.len() {
                let queue = input.queues[(input.cursor + offset) % input.queues.len()];
                for (position, packet) in self.transport.queues()[queue]
                    .packets()
                    .take(if correlated { usize::MAX } else { 1 })
                    .enumerate()
                {
                    let request = packet.request();
                    // A packet outside a request is never taken out of queue order.
                    if (position == 0 || request.is_some()) && !candidates.contains(&request) {
                        candidates.push(request);
                    }
                }
            }
        }
        // Taking a request from behind another one must not starve the others:
        // continue after the request that was selected last.
        if correlated {
            candidates.sort_unstable();
            let next = candidates.partition_point(|request| *request <= p.last_request);
            candidates.rotate_left(next);
        }
        candidates
    }

    pub(super) fn selection(&self, index: usize) -> Result<Reservation, Failure> {
        let p = &self.processes[index];
        let count = p.inputs.len();
        let order: Vec<_> = (0..count)
            .map(|offset| (p.cursor + offset) % count)
            .collect();
        for request in self.candidates(index, &order) {
            let packets: Vec<_> = order
                .iter()
                .map(|port| self.packet_for(index, *port, request, p.readiness.correlated()))
                .collect();
            let snapshot = ReadinessSnapshot {
                request,
                heads: order
                    .iter()
                    .zip(&packets)
                    .map(|(port, packet)| InputHead {
                        port: p.inputs[*port].name.clone(),
                        available: packet.is_some(),
                        closed: self.input_closed(index, *port),
                    })
                    .collect(),
            };
            let names = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                p.readiness.select(&snapshot)
            }))
            .map_err(|payload| {
                crate::process::callback_panicked(CallbackPhase::Readiness, payload)
            })?;
            let mut ports: Vec<(usize, Option<PacketPosition>)> = vec![];
            for name in names {
                let position = order
                    .iter()
                    .position(|port| p.inputs[*port].name == name)
                    .ok_or_else(|| ReadinessError::UnknownPort { port: name.clone() }.failure())?;
                let (port, packet) = (order[position], packets[position]);
                if ports.iter().any(|(selected, _)| *selected == port)
                    || (packet.is_none() && !snapshot.heads[position].closed)
                {
                    return Err(ReadinessError::InvalidSelection { port: name }.failure());
                }
                ports.push((port, packet));
            }
            if ports.iter().any(|(_, packet)| packet.is_some()) {
                return Ok(Reservation { ports, request });
            }
        }
        // Nothing to take: report newly closed inputs, so that the process can finish.
        Ok(Reservation {
            ports: (0..count)
                .filter(|port| !p.inputs[*port].eos_delivered && self.input_closed(index, *port))
                .map(|port| (port, None))
                .collect(),
            request: None,
        })
    }

    /// Take the selected packets out of their queues.
    pub(super) fn reserve(&mut self, index: usize, selected: Reservation) -> ProcessContext {
        let mut inputs = BTreeMap::new();
        let mut closed = vec![];
        let p = &mut self.processes[index];
        p.request = selected.request;
        p.last_request = selected.request;
        for (port, packet) in selected.ports {
            let input = &mut p.inputs[port];
            if let Some((queue, position)) = packet {
                let packet = self.transport.pop_at(queue, position).unwrap();
                inputs.insert(input.name.clone(), packet.into_value());
                input.cursor = (input.queues.iter().position(|q| *q == queue).unwrap() + 1)
                    % input.queues.len();
            } else {
                input.eos_delivered = true;
                closed.push(input.name.clone());
            }
            p.cursor = (port + 1) % p.inputs.len();
        }
        ProcessContext::new(inputs, closed).with_resources(p.resources.clone())
    }
}
