//! Runs one turn of one conversation and reports it as events.
use crate::{Message, ToolApproval, approval};
use phenix_agent::{
    AgentEvent, ToolCall, ToolOutcome,
    conversation::{Conversation, ConversationPoll},
    frontend::{TurnLimitExceeded, TurnLimits, worker::JobWorker},
    model::{
        ModelProblem, Need,
        status::{ProviderReport, Usage},
    },
};
use phenix_graph::{Failure, FailureKind};
use phenix_kernel::{CallbackError, Kernel};
use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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
    /// The model reached a usage limit. The turn goes on later or elsewhere, and
    /// its answer starts again.
    Limited(Limited),
    /// The state of the task, which the user asked for while the turn waits.
    Summary {
        model: String,
        text: String,
    },
    /// The turn is over and, if it completed, stored.
    Ended(TurnResult),
}

/// Why a turn starts its answer again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limited {
    /// The model that reached the limit, and what it reported.
    pub model: Option<String>,
    pub problem: String,
    pub next: Next,
    /// The turn waited before and was told of it then.
    pub repeated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// The turn goes on now, with this model.
    Model(Option<String>),
    /// The turn waits.
    Wait,
}

/// An event and when it began, in milliseconds since 1970.
#[derive(Clone, Debug)]
pub struct Timed {
    pub at: u64,
    pub event: Event,
}

/// Milliseconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// The times that belong to the journal's record of a turn: a run of text counts
/// once, and what the journal does not keep is left out. After a usage limit the
/// journal starts a new record for the same messages.
fn times(events: &[Timed]) -> Vec<u64> {
    let mut times = Vec::new();
    let mut in_text = false;
    let limited = |timed: &Timed| matches!(timed.event, Event::Limited(_));
    let begin = events.iter().rposition(limited).map_or(0, |last| last + 1);
    let started = events.first().filter(|_| begin > 0);
    for Timed { at, event } in started.into_iter().chain(&events[begin..]) {
        let is_text = match event {
            Event::Report(_) | Event::Limited(_) | Event::Summary { .. } | Event::Ended(_) => {
                continue;
            }
            Event::Text(text) if text.is_empty() => continue,
            Event::Text(_) => true,
            Event::Started(_) | Event::Tool { .. } | Event::ToolFinished { .. } => false,
        };
        if !(is_text && in_text) {
            times.push(*at);
        }
        in_text = is_text;
    }
    times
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
    /// How many model responses reported their usage, and the sum of it.
    pub responses: u64,
    pub usage: Usage,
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
    live: Mutex<Option<Vec<Timed>>>,
    notify: Notify,
}

type Live<'a> = MutexGuard<'a, Option<Vec<Timed>>>;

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

    /// Report something about the unfinished turn that its model did not do.
    pub(crate) fn note(&self, event: Event) {
        self.publish(&mut self.lock(), event);
    }

    fn publish(&self, live: &mut Live, event: Event) {
        (self.notify)(&event);
        let at = now();
        match (&event, live.as_mut()) {
            (Event::Started(_), _) => **live = Some(vec![Timed { at, event }]),
            (Event::Ended(_), _) => **live = None,
            (Event::Text(more), Some(events)) => match events.last_mut().map(|e| &mut e.event) {
                Some(Event::Text(text)) => text.push_str(more),
                _ => events.push(Timed { at, event }),
            },
            (_, Some(events)) => events.push(Timed { at, event }),
            (_, None) => {}
        }
    }
}

/// A composed model with its tools and its conversation.
pub struct Agent {
    kernel: Arc<Kernel>,
    history: Conversation,
    limits: TurnLimits,
    approval: Option<ToolApproval>,
    unavailable: fn(&(dyn std::error::Error + 'static)) -> bool,
    confined: bool,
    _lease: Option<Arc<std::fs::File>>,
}

/// Distinguishes tool calls of this process from replayed ones.
static TURNS: AtomicU64 = AtomicU64::new(0);

const INTERRUPTED: &str = "The turn was interrupted. A tool call without an outcome may or may \
not have run. Check the current state before repeating it.";

impl Agent {
    pub fn new(kernel: Arc<Kernel>, history: Conversation, limits: TurnLimits) -> Self {
        Self {
            kernel,
            history,
            limits,
            approval: None,
            unavailable: |_| false,
            confined: false,
            _lease: None,
        }
    }

    /// Only for read-only compositions with a matching resource gate.
    /// Lets the user review interrupted turns.
    pub fn with_read_only_approval(mut self, approval: ToolApproval) -> Self {
        self.approval = Some(approval);
        self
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

    /// Keep a file lock for as long as this composition exists.
    pub fn with_lease(mut self, lease: Arc<std::fs::File>) -> Self {
        self._lease = Some(lease);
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

    /// The composition, which stays the same as long as the agent lives.
    pub fn kernel(&self) -> &Arc<Kernel> {
        &self.kernel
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
        self.attempt(messages, false, worker, feed, cancelled, ask)
    }

    /// Ask one question outside of any session. `None` if there is no answer.
    pub fn answer(&mut self, question: Message, cancelled: &dyn Fn() -> bool) -> Option<String> {
        let mut worker = JobWorker::new().ok()?;
        let feed = Feed::new(|_| {});
        let deny: approval::Ask = &mut |_| approval::Answer::Deny;
        let result = self.turn(vec![question], &mut worker, &feed, cancelled, deny);
        let complete = result.outcome == Outcome::Complete && !result.answer.is_empty();
        complete.then_some(result.answer)
    }

    /// Run a turn, or run it `again` after a failure that [`Feed::end`] did not
    /// report. Listeners see one turn.
    pub(crate) fn attempt(
        &mut self,
        messages: Vec<Message>,
        again: bool,
        worker: &mut JobWorker,
        feed: &Feed,
        cancelled: &dyn Fn() -> bool,
        ask: approval::Ask,
    ) -> TurnResult {
        let began = Instant::now();
        let mut progress = Progress {
            again,
            ..Progress::default()
        };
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
        let kernel = self.kernel.clone();
        // Register before admission and polling; Graph latches wakes that race
        // with Waiting.
        let mut wake = kernel
            .with_session(|session| session.wake_listener())
            .map_err(|_| internal("could not subscribe to agent progress"))?;
        let prompt = Message::join(&messages);
        let parts = Message::parts(&messages);
        let mut turn = {
            let mut live = feed.lock();
            let turn = self
                .history
                .begin(&kernel, prompt, self.limits)
                .map_err(|_| internal("could not admit prompt"))?;
            if !parts.is_empty() {
                turn.record_parts(parts)
                    .map_err(|_| internal("could not store who wrote the prompt"))?;
            }
            if !progress.again {
                feed.publish(&mut live, Event::Started(messages));
            }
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
                    // The journal has the turn from here on. It is complete
                    // without its times.
                    let events = live.take().unwrap_or_default();
                    let _ = turn.record_times(times(&events));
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
    /// Listeners know about this turn from an earlier try.
    again: bool,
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
        self.stats.responses += 1;
        self.stats.usage.add(usage);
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
    fn a_turn_that_started_again_counts_the_times_of_its_last_record() {
        let limited = Event::Limited(Limited {
            model: None,
            problem: String::new(),
            next: Next::Wait,
            repeated: false,
        });
        let events = [
            Event::Started(Vec::new()),
            Event::Text("lost".into()),
            limited,
            Event::Text("kept".into()),
        ];
        let timed = |(at, event)| Timed { at, event };
        let events: Vec<_> = (1..).zip(events).map(timed).collect();
        assert_eq!(times(&events), [1, 4]);
        assert_eq!(times(&events[..2]), [1, 2]);
    }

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
