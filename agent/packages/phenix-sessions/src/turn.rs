//! Runs one turn of one conversation and reports it as events.
use crate::{Message, ToolApproval, approval};
use phenix_agent::{
    AgentEvent, ToolCall, ToolOutcome,
    conversation::{Conversation, ConversationPoll},
    frontend::{TurnLimitExceeded, TurnLimits, worker::JobWorker},
    model::{ModelProblem, Need, status::ProviderReport},
};
use phenix_graph::{Failure, FailureKind};
use phenix_kernel::{
    CallbackError,
    host::{Generation, KernelHost},
};
use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// What a listener sees of a session, in order.
#[derive(Clone, Debug)]
pub enum Event {
    /// A turn begins with these messages.
    Started(Vec<Message>),
    Text(String),
    Tool {
        id: String,
        call: ToolCall,
    },
    ToolFinished {
        id: String,
        call: ToolCall,
        outcome: ToolOutcome,
    },
    Report(ProviderReport),
    /// The turn is over and, if it completed, stored.
    Ended(TurnResult),
}

/// Values the provider did not report stay absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub tool_calls: u64,
    pub failed_tools: u64,
    pub last_input_tokens: Option<u64>,
    pub last_output_tokens: Option<u64>,
    /// Sum over every model response of the turn, without cached input.
    pub tokens: Option<u64>,
    pub elapsed: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemKind {
    /// An interrupted turn needs a review first.
    Recovery,
    /// The model or its account cannot answer. The message is for the user.
    Model(Option<Need>),
    /// A limit of this program ended the turn.
    Limit,
    /// The provider is temporarily unavailable.
    Unavailable,
    Internal,
}

/// Why a turn failed, without provider text or credentials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Problem {}

impl Problem {
    pub fn new(kind: ProblemKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn internal(message: &str) -> Self {
        Self::new(ProblemKind::Internal, message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Complete,
    Cancelled,
    Failed(Problem),
}

#[derive(Clone, Debug)]
pub struct TurnResult {
    pub outcome: Outcome,
    /// The text after the last tool call, or all of it if that is empty.
    pub answer: String,
    pub stats: Stats,
}

impl TurnResult {
    pub(crate) fn ended(outcome: Outcome) -> Self {
        Self {
            outcome,
            answer: String::new(),
            stats: Stats::default(),
        }
    }
}

type Notify = Box<dyn Fn(&Event) + Send + Sync>;

/// Passes events on and keeps those of the unfinished turn, so that a client can
/// open a session in the middle of one.
pub struct Feed {
    /// `None` between turns. Whoever holds this lock sees a journal and a
    /// turn that belong together.
    live: Mutex<Option<Vec<Event>>>,
    notify: Notify,
}

type Live<'a> = MutexGuard<'a, Option<Vec<Event>>>;

impl Feed {
    pub fn new(notify: impl Fn(&Event) + Send + Sync + 'static) -> Self {
        Self {
            live: Mutex::default(),
            notify: Box::new(notify),
        }
    }

    pub(crate) fn lock(&self) -> Live<'_> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Report the result of the turn. Whoever runs a turn calls this after it.
    pub fn end(&self, result: &TurnResult) {
        self.publish(&mut self.lock(), Event::Ended(result.clone()));
    }

    fn publish(&self, live: &mut Live, event: Event) {
        (self.notify)(&event);
        match (&event, live.as_mut()) {
            (Event::Started(_), _) => **live = Some(vec![event]),
            (Event::Ended(_), _) => **live = None,
            (Event::Text(more), Some(events)) => match events.last_mut() {
                Some(Event::Text(text)) => text.push_str(more),
                _ => events.push(event),
            },
            (_, Some(events)) => events.push(event),
            (_, None) => {}
        }
    }
}

/// A composed model with its tools and its conversation.
pub struct Agent {
    host: KernelHost,
    history: Conversation,
    limits: TurnLimits,
    approval: Option<ToolApproval>,
    unavailable: fn(&(dyn std::error::Error + 'static)) -> bool,
    confined: bool,
}

/// Distinguishes tool calls of this process from replayed ones.
static TURNS: AtomicU64 = AtomicU64::new(0);

const INTERRUPTED: &str = "The turn was interrupted. A tool call without an outcome may or may \
not have run. Check the current state before repeating it.";

impl Agent {
    pub fn new(host: KernelHost, history: Conversation, limits: TurnLimits) -> Self {
        Self {
            host,
            history,
            limits,
            approval: None,
            unavailable: |_| false,
            confined: false,
        }
    }

    /// Only for read-only compositions with a matching resource gate.
    /// Lets the user review interrupted turns.
    pub fn with_read_only_approval(mut self, approval: ToolApproval) -> Self {
        self.approval = Some(approval);
        self
    }

    /// The composition, which stays the same as long as the agent lives.
    pub(crate) fn generation(&self) -> Weak<Generation> {
        self.host
            .active()
            .as_ref()
            .map(Arc::downgrade)
            .unwrap_or_default()
    }

    /// Let the host recognize transient upstream failures.
    pub fn with_unavailability_check(
        mut self,
        check: fn(&(dyn std::error::Error + 'static)) -> bool,
    ) -> Self {
        self.unavailable = check;
        self
    }

    /// Continue after an interrupted turn without asking the user. Only for a
    /// host that confines every effect to state the next turn can inspect, such
    /// as other sessions or a private worktree. The model is told what is unknown.
    pub fn with_confined_effects(mut self) -> Self {
        self.confined = true;
        self
    }

    pub fn history(&self) -> &Conversation {
        &self.history
    }

    /// Why the user must review an interrupted turn before the next one.
    pub(crate) fn needs_review(&self) -> Option<String> {
        if self.confined {
            return None;
        }
        let recovered = self.history.require_recovered();
        recovered.err().map(|error| error.to_string())
    }

    pub fn host(&self) -> &KernelHost {
        &self.host
    }

    /// Run one turn. Failures are part of the result, never retried.
    pub fn turn(
        &mut self,
        messages: Vec<Message>,
        worker: &mut JobWorker,
        feed: &Feed,
        cancelled: &dyn Fn() -> bool,
        ask: approval::Ask,
    ) -> TurnResult {
        let began = Instant::now();
        let mut progress = Progress::default();
        let outcome = self
            .drive(messages, worker, feed, cancelled, ask, &mut progress)
            .unwrap_or_else(Outcome::Failed);
        progress.stats.elapsed = began.elapsed();
        let tail = progress.text[progress.after_tools..].trim();
        TurnResult {
            outcome,
            answer: if tail.is_empty() {
                progress.text.trim().to_owned()
            } else {
                tail.to_owned()
            },
            stats: progress.stats,
        }
    }

    fn recover(&self, cancelled: &dyn Fn() -> bool, ask: approval::Ask) -> Result<(), Problem> {
        let failed = |_| Problem::internal("recovery failed");
        if self.confined {
            for record in self.history.recoveries().map_err(|_| failed(()))? {
                if record.attempt.review.is_none() {
                    self.history
                        .acknowledge(&record, INTERRUPTED.into())
                        .map_err(|_| failed(()))?;
                }
            }
        } else if let Some(gate) = &self.approval {
            gate.review(&self.history, ask, cancelled)
                .map_err(|_| failed(()))?;
        }
        if cancelled() {
            return Ok(());
        }
        self.history
            .require_recovered()
            .map_err(|error| Problem::new(ProblemKind::Recovery, error.to_string()))
    }

    fn drive(
        &mut self,
        messages: Vec<Message>,
        worker: &mut JobWorker,
        feed: &Feed,
        cancelled: &dyn Fn() -> bool,
        ask: approval::Ask,
        progress: &mut Progress,
    ) -> Result<Outcome, Problem> {
        self.recover(cancelled, ask)?;
        if cancelled() {
            return Ok(Outcome::Cancelled);
        }
        let number = TURNS.fetch_add(1, Ordering::Relaxed) + 1;
        let guard = approval::TurnGuard(self.approval.clone());
        let internal = Problem::internal;
        let generation = self
            .host
            .active()
            .ok_or_else(|| internal("no active composition"))?;
        // Register before admission and polling; Graph latches wakes that race
        // with Waiting.
        let mut wake = generation
            .with_session(|session| session.wake_listener())
            .map_err(|_| internal("could not subscribe to agent progress"))?;
        let prompt = Message::join(&messages);
        let parts = Message::parts(&messages);
        let mut turn = {
            let mut live = feed.lock();
            let turn = self
                .history
                .begin(&generation, prompt, self.limits)
                .map_err(|_| internal("could not admit prompt"))?;
            if !parts.is_empty() {
                turn.record_parts(parts)
                    .map_err(|_| internal("could not store who wrote the prompt"))?;
            }
            feed.publish(&mut live, Event::Started(messages));
            turn
        };
        let mut pending: Option<String> = None;
        loop {
            if cancelled() {
                turn.cancel().map_err(|_| internal("cancel failed"))?;
                return Ok(Outcome::Cancelled);
            }
            // Completion stores the turn. Publish under the same lock, so that a
            // client opening the session never sees the turn twice or not at all.
            let mut live = feed.lock();
            let poll = turn
                .poll()
                .map_err(|error| classify(&error, self.unavailable))?;
            match poll {
                ConversationPoll::Events(events) => {
                    let mut request = None;
                    for event in events {
                        match event {
                            AgentEvent::Delta(text) => {
                                progress.text.push_str(&text);
                                feed.publish(&mut live, Event::Text(text));
                            }
                            AgentEvent::ToolRequested(call) => {
                                if pending.is_some() {
                                    return Err(internal("unpaired tool request"));
                                }
                                progress.calls += 1;
                                let id = format!(
                                    "live-{}:{number}:{}",
                                    std::process::id(),
                                    progress.calls
                                );
                                pending = Some(id.clone());
                                request = Some((id.clone(), call.clone()));
                                feed.publish(&mut live, Event::Tool { id, call });
                            }
                            AgentEvent::ProviderStatus(report) => {
                                progress.observe(&report);
                                feed.publish(&mut live, Event::Report(report));
                            }
                            AgentEvent::ModelInfo(_) | AgentEvent::Completed => {}
                        }
                    }
                    drop(live);
                    if let (Some((id, call)), Some(gate)) = (request, &guard.0) {
                        gate.request(&id, &call, ask);
                    }
                }
                ConversationPoll::ToolFinished(result) => {
                    let id = pending
                        .take()
                        .ok_or_else(|| internal("unsolicited tool result"))?;
                    progress.stats.tool_calls += 1;
                    progress.stats.failed_tools += u64::from(result.outcome().failure().is_some());
                    progress.after_tools = progress.text.len();
                    let event = Event::ToolFinished {
                        id,
                        call: result.invocation().call().clone(),
                        outcome: result.outcome().clone(),
                    };
                    feed.publish(&mut live, event);
                }
                ConversationPoll::Job(job) => {
                    drop(live);
                    let Some(completion) = worker
                        .execute(job, cancelled)
                        .map_err(|_| internal("owned job worker failed"))?
                    else {
                        turn.cancel().map_err(|_| internal("cancel failed"))?;
                        return Ok(Outcome::Cancelled);
                    };
                    turn.complete_job(completion)
                        .map_err(|_| internal("agent completion refused"))?;
                }
                ConversationPoll::Complete => {
                    if pending.is_some() {
                        return Err(internal("unpaired tool notification"));
                    }
                    // The journal has the turn from here on.
                    *live = None;
                    return Ok(Outcome::Complete);
                }
                ConversationPoll::Waiting => {
                    drop(live);
                    wake.wait_timeout(Duration::from_millis(10));
                }
                ConversationPoll::Observation { .. } => {
                    return Err(internal("unexpected frontend capture"));
                }
            }
        }
    }
}

#[derive(Default)]
struct Progress {
    text: String,
    after_tools: usize,
    calls: u64,
    stats: Stats,
}

impl Progress {
    fn observe(&mut self, report: &ProviderReport) {
        let Some(usage) = &report.status.usage else {
            return;
        };
        self.stats.last_input_tokens = usage.input_tokens;
        self.stats.last_output_tokens = usage.output_tokens;
        if let Some(tokens) = tokens(report) {
            *self.stats.tokens.get_or_insert(0) += tokens;
        }
    }
}

/// Tokens of one response without cached input, if the provider reported any.
pub(crate) fn tokens(report: &ProviderReport) -> Option<u64> {
    let usage = report.status.usage.as_ref()?;
    let input = usage
        .input_tokens
        .map(|input| input.saturating_sub(usage.cached_input_tokens.unwrap_or(0)));
    match (input, usage.output_tokens) {
        (None, None) => None,
        (input, output) => Some(input.unwrap_or(0).saturating_add(output.unwrap_or(0))),
    }
}

fn classify(
    error: &CallbackError,
    unavailable: fn(&(dyn std::error::Error + 'static)) -> bool,
) -> Problem {
    let error = error.as_ref();
    if let Some(problem) = ModelProblem::from_error(error) {
        return Problem::new(ProblemKind::Model(problem.needs()), problem.message());
    }
    if let Some(limit) = TurnLimitExceeded::from_error(error) {
        return Problem::new(ProblemKind::Limit, limit.to_string());
    }
    if unavailable(error) {
        return Problem::new(
            ProblemKind::Unavailable,
            "the provider is temporarily unavailable",
        );
    }
    match cause(error) {
        Some(cause) => Problem::internal(&format!("agent turn failed: {cause}")),
        None => Problem::internal("agent turn failed"),
    }
}

/// The text of a failure that Phenix's own code or a plugin raised. Errors from
/// outside can contain private data, so they stay hidden.
fn cause<'a>(mut error: &'a (dyn std::error::Error + 'static)) -> Option<&'a str> {
    loop {
        if let Some(failure) = error.downcast_ref::<Failure>()
            && failure.kind() == FailureKind::Application
        {
            return Some(failure.summary());
        }
        error = error.source()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_turn_names_its_cause_but_no_outside_text() {
        let shown = |failure: Failure| classify(&failure.into(), |_| false).message;
        let own = Failure::application_message("no codec");
        assert_eq!(shown(own.clone()), "agent turn failed: no codec");
        assert_eq!(
            shown(Failure::external("private", own)),
            "agent turn failed: no codec"
        );
        let outside = Failure::external("private", std::io::Error::other("private"));
        assert_eq!(shown(outside), "agent turn failed");
    }
}
