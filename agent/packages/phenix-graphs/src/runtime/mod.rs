//! Persistent cooperative execution of compiled networks.
//!
//! Captures participate in atomic publication: callers must drain them to let
//! producers progress. Idle with an open input is not end of stream.
//! Per-emission destination selection narrows existing process connections only.
//! Exported captures observe every committed emission, even an empty process
//! selection; use separate output ports when different observations are desired.
//!
//! # Streams and ownership
//!
//! `inject` returns the original value on `Full`, type mismatch or closure. A retained
//! emission waits for all selected destinations without rerunning its action.
//! `run_until_idle(budget)` yields at quiescence, delayed work or backpressure; it
//! does not imply completion. Close public inputs and drain captures to complete.
//! Feedback is legal, but full queue cycles can deadlock.
//!
//! Custom `Process::step` implementations return one `Step::Emit` at a time.
//! `Step::Complete` settles an activation; `Step::Finished` terminates the process.
//! `Step::WaitWake` keeps the activation until its `WakeHandle` fires.
//!
//! Local values use `TypeId`; encoded values use the complete versioned schema and
//! codec identity. Structural compatibility never establishes a semantic `Contract`
//! claim. Values carrying plugin/resource leases reject bare owned extraction;
//! `borrow`, `leased_shared` and `decoded` preserve the ownership boundary.
//!
//! # Requests
//!
//! A request groups the packets that one admission causes. All requests share the
//! same queues, processes and process state, so one request can wait for another.
//! A request that fails or is cancelled loses its packets, and the processes that
//! worked on it start again with fresh state. Work outside a request has no such
//! boundary: its failure fails the session.
//!
//! ```rust
//! use phenix_graph::{ComponentDef, InputKey, NetworkBuilder, SessionOptions};
//! use phenix_graph::runtime::RequestStatus;
//! use std::{num::NonZeroUsize, sync::Arc};
//! let mut network = NetworkBuilder::new();
//! let map = network.add("map", Arc::new(ComponentDef::map(|n: i64| n + 1)))?;
//! network.expose_input("input", map.input::<i64>("input")?, NonZeroUsize::new(1).unwrap())?;
//! network.expose_output("output", map.output::<i64>("output")?)?;
//! let mut session = network.build()?.compile()?.start_with_options(SessionOptions {
//!     max_requests: NonZeroUsize::new(2).unwrap(),
//!     ..Default::default()
//! });
//! let request = session.begin_request(Some("output"))?;
//! session.inject_request_key(request, InputKey::<i64>::new("input"), 2)?;
//! session.close_request(request)?;
//! session.run_until_idle(16);
//! let packet = session.take_request_output(request, "output")?.unwrap();
//! assert_eq!(packet.value().borrow::<i64>(), Some(&3));
//! assert_eq!(session.request_status(request)?, RequestStatus::Settled { captures: 1 });
//! session.release_request(request)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! `next_job` hands a job to the caller, who returns it with `complete` or `reject`.
//! The session never interrupts a job; a host that wants a deadline cancels the
//! request. Execution guards are an ordered `SessionOptions::execution_guards` list;
//! `ActivationJob::with_guard` appends to it, and teardown happens in reverse order.
//!
//! `inject_key` and `inject_request_key` pair an existing typed input key with its
//! payload. `InputKey::new` constructs a local Value; `encoded` uses the canonical
//! wire codec/schema. Keys name public exports and grant no authority or topology
//! identity. Conversion runs before admission checks, and failures retain the
//! constructed Value. Runtime-discovered inputs continue using raw `inject`.
use crate::connection::{ConnectionError, ConnectionQueue, ConnectionSet, Packet, PreparedFanout};
use crate::network::CompiledNetwork;
use crate::process::{
    ActivationJob, CancelledProcess, CompletedStep, DispatchResult, HandoffError, HandoffState,
    LocalProcessDispatcher, ProcessContext, ProcessDispatcher, ProcessExecutionGuard,
    ProcessHandoff, Step, StepTicket,
};
use crate::{CallbackPhase, Failure, FailureKind, GraphOrigin, ValidatedResourceSet, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::num::NonZeroUsize;
use std::sync::{Arc, atomic::Ordering};
mod admission;
mod bootstrap;
mod bound;
mod errors;
mod execution;
mod observation;
pub mod readiness;
mod recovery;
mod request;
mod scheduling;
// The external Loom verifier recompiles wake.rs with instrumented sync types.
// Production builds retain std types and the unchanged public runtime API.
#[allow(unexpected_cfgs)]
mod wake;
pub use errors::{CleanupStage, InputFailureReason, RuntimeError};
pub use readiness::{InputHead, Readiness, ReadinessError, ReadinessPolicy, ReadinessSnapshot};
pub use request::{
    CaptureMetadata, RequestError, RequestId, RequestInjectionError, RequestStatus, RequestWork,
};
pub use wake::{SessionNotifier, WakeHandle, WakeListener};
use wake::{WakeSignal, WakeSlot};

fn drop_packets_catching(packets: impl IntoIterator<Item = Packet>) -> bool {
    let mut panicked = false;
    for packet in packets {
        panicked |= packet.dispose_catching();
    }
    panicked
}

fn drop_prepared_catching(pending: Vec<PreparedFanout>) -> bool {
    let mut panicked = false;
    for fanout in pending {
        panicked |= drop_packets_catching(fanout.into_packets());
    }
    panicked
}

struct UnavailableProcess;
impl crate::process::Process for UnavailableProcess {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, Failure> {
        Err(RuntimeError::UnavailableProcess.failure())
    }
}

#[derive(Clone)]
pub struct SessionOptions {
    /// Capacity of each exported-output FIFO (including aliases).
    pub capture_capacity: NonZeroUsize,
    /// Explicit permission to discard emissions with no connection or capture.
    /// Entries are (process path, declared output name).
    pub discard_outputs: BTreeSet<(String, String)>,
    /// Validated host capabilities for each process path.
    pub resources: BTreeMap<String, ValidatedResourceSet>,
    pub max_requests: NonZeroUsize,
    pub dispatcher: Arc<dyn ProcessDispatcher>,
    /// Entered in order on the actual worker, torn down in reverse order.
    pub execution_guards: Vec<Arc<dyn ProcessExecutionGuard>>,
    /// Keeps native code/resources alive through jobs and queued/captured packets.
    pub lease: Option<Arc<dyn Send + Sync>>,
}
impl std::fmt::Debug for SessionOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionOptions")
            .field("capture_capacity", &self.capture_capacity)
            .field("discard_outputs", &self.discard_outputs)
            .field("resources", &self.resources)
            .field("max_requests", &self.max_requests)
            .finish_non_exhaustive()
    }
}
impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            capture_capacity: NonZeroUsize::new(16).unwrap(),
            discard_outputs: BTreeSet::new(),
            resources: BTreeMap::new(),
            max_requests: NonZeroUsize::new(64).unwrap(),
            dispatcher: Arc::new(LocalProcessDispatcher),
            execution_guards: Vec::new(),
            lease: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    /// A cooperative step or retained publication can progress now.
    Runnable,
    /// No outstanding activation or buffered input; ingress/wakes may arrive.
    Quiescent,
    /// A job, input, wake or publication is blocked.
    Waiting,
    /// All public inputs closed, all queues drained, every process ended,
    /// and no dispatched jobs or retained publications remain.
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug)]
pub struct InjectionError {
    pub reason: ConnectionError,
    pub value: Value,
}
impl std::fmt::Display for InjectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.reason.fmt(f)
    }
}
impl std::error::Error for InjectionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.reason)
    }
}

#[derive(Clone, Debug)]
pub struct RunReport {
    pub state: SessionState,
    /// Dispatch attempts, including deferred or rejected owned jobs.
    pub steps: usize,
    pub publications: usize,
    pub budget_exhausted: bool,
}

/// Where a queue starts or ends.
#[derive(Clone, Debug)]
enum QueueEndpoint {
    Process { index: usize, port: String },
    Input,
    Capture(String),
}

#[derive(Clone, Debug)]
pub struct ActivationMetadata {
    pub session: u64,
    pub request: Option<RequestId>,
    pub process: usize,
    pub path: String,
    pub activation: u64,
    pub step: u64,
    pub origin: Option<GraphOrigin>,
}

struct InputPort {
    name: String,
    queues: Vec<usize>,
    cursor: usize,
    eos_delivered: bool,
}
struct RuntimeProcess {
    handoff: ProcessHandoff,
    inputs: Vec<InputPort>,
    outputs: BTreeMap<String, Vec<usize>>,
    pending: Option<PreparedFanout>,
    pending_targets: Vec<usize>,
    readiness: Readiness,
    /// The input port that selection looks at first.
    cursor: usize,
    /// The last request that a correlated policy selected.
    last_request: Option<RequestId>,
    queued: bool,
    done: bool,
    wake: Arc<WakeSlot>,
    request: Option<RequestId>,
    resources: ValidatedResourceSet,
}

pub struct NetworkSession {
    compiled: CompiledNetwork,
    transport: ConnectionSet,
    processes: Vec<RuntimeProcess>,
    ingress: BTreeMap<String, Vec<usize>>,
    captures: BTreeMap<String, usize>,
    /// The writer and the reader of each queue.
    endpoints: Vec<(QueueEndpoint, QueueEndpoint)>,
    ready: VecDeque<usize>,
    terminal: Option<SessionState>,
    failure: Option<Failure>,
    publications: usize,
    discard_outputs: BTreeSet<(String, String)>,
    session_id: u64,
    next_request: u64,
    max_requests: usize,
    requests: BTreeMap<RequestId, request::RequestScope>,
    signal: Arc<WakeSignal>,
    dispatcher: Arc<dyn ProcessDispatcher>,
    execution_guards: Vec<Arc<dyn ProcessExecutionGuard>>,
    // Last field: compiled factories, process state, transports, dispatchers,
    // grants and policy trait objects must be destroyed before the code lease.
    lease: Option<Arc<dyn Send + Sync>>,
}

impl CompiledNetwork {
    pub fn start(&self) -> NetworkSession {
        self.start_with_options(SessionOptions::default())
    }
    pub fn start_with_options(&self, options: SessionOptions) -> NetworkSession {
        NetworkSession::new(self.clone(), options)
    }
}

impl Drop for NetworkSession {
    fn drop(&mut self) {
        self.signal.invalidate();
        for guard in std::mem::take(&mut self.execution_guards).into_iter().rev() {
            if let Err(payload) =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(guard)))
            {
                crate::discard_panic_payload(payload);
            }
        }
    }
}
