//! Durable conversation attempts and completed turns over granted Storage.
//! Intent is committed before dispatch; checked feedback before model continuation.
//! Interrupted effects remain explicit and require review, never automatic retry.
use crate::{
    AgentEvent, CONTRACTS_PLUGIN, FEEDBACK_CONTRACT, LOOP_PLUGIN, MODEL_CONTRACT, ModelInput,
    PROMPT_CONTRACT, PromptImage, ToolCall, ToolOutcome, ToolResult, UserPrompt,
    frontend::{Turn, TurnLimits, TurnPoll, attach_cleanup},
    harness::Extension,
    model::context::ModelContext,
};
use phenix_graph::process::{ActivationJob, CompletedStep};
use phenix_graph::{
    CaptureHandle, ComponentDef, ContractValue, Failure, IngressHandle, InputKey, Interface,
    OutputKey, PortDef, Process, ProcessContext, ProcessEmission, Step, Value,
    compose::{Edit, NetworkPatch},
    connection::Packet,
};
use phenix_kernel::{CallbackError, Contribution, ImportSpec, Kernel, Key};
use phenix_plugin::{PluginInstance, Registrar};
use phenix_storage::{Address, Session};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, Weak};
mod journal;
mod leave_out;
pub use journal::{
    ConversationCodec, ConversationHistory, PartsCodec, PromptPart, PromptParts, PromptSender,
    Recovery, TimesCodec, ToolAttempt, TurnAttempt, TurnTimes,
};

/// An ordered exchange at a UTF-8 byte boundary in the assistant text.
/// The native outcome preserves success, failure and optional partial output.
/// No live invocation or provider handle escapes into durable history.
#[derive(Clone, Debug, PartialEq, Eq, ContractValue)]
#[contract(schema = "agent.conversation.tool-exchange")]
pub struct ToolExchange {
    pub position: u64,
    pub call: ToolCall,
    pub outcome: ToolOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnRecord {
    pub prompt: String,
    pub images: Vec<PromptImage>,
    pub assistant: String,
    pub tools: Vec<ToolExchange>,
}

const OWNER: &str = "conversation-feedback";
const CAPTURE: &str = "conversation-feedback";
const INTENT: &str = "conversation-intent";
const OUTCOME: &str = "conversation-outcome";
const HISTORY: &str = "conversation-history";
const RECENT_OWNER: &str = "conversation-recent-turns";
const RECENT: &str = "conversation-recent-turns";
const MODEL: ImportSpec = ImportSpec::new("model", CONTRACTS_PLUGIN, MODEL_CONTRACT);
const PROMPT: ImportSpec = ImportSpec::new("prompt", CONTRACTS_PLUGIN, PROMPT_CONTRACT);
const IMPORT: ImportSpec = ImportSpec::new("feedback", CONTRACTS_PLUGIN, FEEDBACK_CONTRACT);

struct JournalPlugin(Conversation);
impl PluginInstance for JournalPlugin {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), phenix_plugin::Failure> {
        let history = self.0.clone();
        Contribution::dynamic("main", move |context| {
            let feedback = IMPORT.bind(context)?;
            let model = MODEL.bind(context)?;
            let prompt = PROMPT.bind(context)?;
            Ok(journal_patch(
                prompt.path(),
                feedback.path(),
                model.path(),
                history.clone(),
            ))
        })
        .require(&IMPORT)
        .require(&MODEL)
        .require(&PROMPT)
        .register(registrar)
    }
}

type JournalCallback<T> = Arc<dyn Fn(&ProcessContext, T) -> Result<T, Failure> + Send + Sync>;
struct Gate<T> {
    callback: JournalCallback<T>,
    emitted: bool,
}
impl<T: Clone + Send + Sync + 'static> Process for Gate<T> {
    fn step(&mut self, context: &mut ProcessContext) -> Result<Step, Failure> {
        if self.emitted {
            self.emitted = false;
            return Ok(Step::Complete);
        }
        if context.is_cancelled() {
            return Err(Failure::application_message("journal request cancelled"));
        }
        let Some(value) = context.take("input") else {
            return Ok(if context.is_eos("input") {
                Step::Finished
            } else {
                Step::Complete
            });
        };
        let value = value
            .borrow::<T>()
            .ok_or_else(|| Failure::application_message("journal input type mismatch"))?
            .clone();
        let result = (self.callback)(context, value)?;
        self.emitted = true;
        Ok(Step::Emit(ProcessEmission::new(
            "output",
            Value::local(result),
        )))
    }
}
fn gate<T: Clone + Send + Sync + 'static>(
    callback: impl Fn(&ProcessContext, T) -> Result<T, Failure> + Send + Sync + 'static,
) -> ComponentDef {
    let callback: JournalCallback<T> = Arc::new(callback);
    ComponentDef::primitive(
        Arc::new(
            Interface::new(
                [PortDef::local::<T>("input")],
                [PortDef::local::<T>("output")],
            )
            .unwrap(),
        ),
        Arc::new(move || Gate {
            callback: callback.clone(),
            emitted: false,
        }),
    )
}
/// Change the context of each prompt on its way to the model.
fn context_step(
    change: impl Fn(&mut ModelContext) -> Result<(), Failure> + Send + Sync + 'static,
) -> ComponentDef {
    gate(move |_, input: ModelInput| {
        let ModelInput::Prompt(mut prompt) = input else {
            return Err(Failure::application_message(
                "context step expected a prompt",
            ));
        };
        change(Arc::make_mut(&mut prompt.context))?;
        Ok(ModelInput::Prompt(prompt))
    })
}

/// How many bytes of old tool results the model may see now. `None`: all.
pub type ResultsLimit = Arc<dyn Fn() -> Option<usize> + Send + Sync>;

struct RecentTurns {
    history: Conversation,
    keep: NonZeroUsize,
    results: ResultsLimit,
}
impl PluginInstance for RecentTurns {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), phenix_plugin::Failure> {
        let (history, keep, results) = (self.history.clone(), self.keep, self.results.clone());
        Contribution::dynamic("main", move |context| {
            let model = MODEL.bind(context)?;
            Ok(recent_patch(
                model.path(),
                history.clone(),
                keep,
                results.clone(),
            ))
        })
        .require(&MODEL)
        .after([Key::new(OWNER, "main")])
        .register(registrar)
    }
}

fn recent_patch(
    model: &str,
    history: Conversation,
    keep: NonZeroUsize,
    results: ResultsLimit,
) -> NetworkPatch {
    let trim = context_step(move |context| {
        let skip = history
            .before_recent(keep)
            .map_err(|error| Failure::external("history load failed", error))?;
        if let Some(limit) = results() {
            // Before turns leave, because the notes count from the first one.
            leave_out::leave_out(&mut context.history, limit);
        }
        context.history.drain(..skip.min(context.history.len()));
        Ok(())
    });
    NetworkPatch::new([
        Edit::add(RECENT, trim),
        Edit::splice(
            (HISTORY, "output"),
            (model, "input"),
            (RECENT, "input"),
            (RECENT, "output"),
        ),
    ])
}

fn journal_patch(prompt: &str, feedback: &str, model: &str, history: Conversation) -> NetworkPatch {
    let intents = history.clone();
    let intent = gate(move |context, call: ToolCall| {
        let active = intents
            .active_attempt()
            .map_err(|error| Failure::external("journal unavailable", error))?;
        if context.is_cancelled() {
            return Err(Failure::application_message("journal request cancelled"));
        }
        active.dispatch(&call)?;
        Ok(call)
    });
    let records = history.clone();
    let load = context_step(move |context| records.add_history(context));
    let outcome = gate(move |context, input: ModelInput| {
        let ModelInput::ToolResult(result) = &input else {
            return Err(Failure::application_message(
                "journal expected checked tool feedback",
            ));
        };
        let active = history
            .active_attempt()
            .map_err(|error| Failure::external("journal unavailable", error))?;
        if context.is_cancelled() {
            return Err(Failure::application_message("journal request cancelled"));
        }
        active
            .feedback(result)
            .map_err(|error| Failure::external("could not persist tool outcome", error))?;
        Ok(input)
    });
    NetworkPatch::new([
        Edit::add(HISTORY, load),
        Edit::splice(
            (prompt, "output"),
            (model, "input"),
            (HISTORY, "input"),
            (HISTORY, "output"),
        ),
        Edit::add(INTENT, intent),
        Edit::splice(
            (model, "tool"),
            (crate::TOOL_INVOCATION, "input"),
            (INTENT, "input"),
            (INTENT, "output"),
        ),
        Edit::add(OUTCOME, outcome),
        Edit::splice(
            (feedback, "output"),
            (model, "input"),
            (OUTCOME, "input"),
            (OUTCOME, "output"),
        ),
        Edit::expose_output(CAPTURE, (OUTCOME, "output")),
    ])
}

/// Bounded append-only attempt identities over one host-granted dataset.
/// Each attempt is revisioned through intent, outcome and settlement. Hosts
/// must not delete or overwrite records outside this API. Clones share a live
/// driver binding. The host must serialize access to this dataset across
/// separately opened instances; Storage CAS does not fence native effects.
#[derive(Clone)]
pub struct Conversation {
    session: Session,
    address: Address,
    images: Option<Address>,
    parts: Option<Address>,
    times: Option<Address>,
    max_turns: Option<usize>,
    max_turn_bytes: Option<usize>,
    active: Arc<Mutex<Weak<journal::Active>>>,
}
impl Conversation {
    pub fn new(
        session: Session,
        address: Address,
        max_turns: Option<usize>,
        max_turn_bytes: Option<usize>,
    ) -> Self {
        Self {
            session,
            address,
            images: None,
            parts: None,
            times: None,
            max_turns,
            max_turn_bytes,
            active: Default::default(),
        }
    }

    /// Accept prompts with images and keep them in this dataset, which the host
    /// registers with [`crate::ImagesCodec`]. They do not count toward
    /// `max_turn_bytes`.
    pub fn with_images(mut self, address: Address) -> Self {
        self.images = Some(address);
        self
    }

    /// Remember who wrote the prompts in this dataset, which the host registers
    /// with [`PartsCodec`]. See [`ConversationTurn::record_parts`].
    pub fn with_parts(mut self, address: Address) -> Self {
        self.parts = Some(address);
        self
    }

    /// Remember when things happened in this dataset, which the host registers
    /// with [`TimesCodec`]. See [`ConversationTurn::record_times`].
    pub fn with_times(mut self, address: Address) -> Self {
        self.times = Some(address);
        self
    }

    /// Ordinary steps on the loop's prompt, tool and checked-feedback edges. The
    /// prompt step adds this conversation to the model's context.
    /// Tools in local and additional environments pass through them. A failed intent
    /// write emits no invocation. Capture observes only durably recorded outcomes.
    pub fn extension(&self) -> Extension {
        Extension::new(OWNER, JournalPlugin(self.clone()), |options, model| {
            for (id, offer) in [
                ("feedback", Key::new(LOOP_PLUGIN, "feedback")),
                ("prompt", Key::new(LOOP_PLUGIN, "prompt")),
                ("model", model.offer.clone()),
            ] {
                let import = Key::new(OWNER, id);
                if let Some(allow) = &mut options.imports.allow {
                    allow.insert((import.clone(), offer.clone()));
                }
                options.imports.selections.insert(import, offer);
            }
            Ok(())
        })
    }

    /// Show the model only the newest completed turns that the user took part in,
    /// and the turns between and after them. So reports of other sessions never
    /// push the user's messages out. At least `keep` turns stay, and `keep`
    /// older ones leave at once: the start of the conversation then changes
    /// rarely, and providers can cache it. If `results` gives a limit, long tool results
    /// from before the latest turn also leave, together once they exceed that
    /// many bytes. A note names each as `TURN.CALL`, both counted from 1 in the
    /// stored history, so that the host can offer to show it again. Requires
    /// [`Conversation::extension`]; the stored history stays complete.
    pub fn recent_turns(&self, keep: NonZeroUsize, results: ResultsLimit) -> Extension {
        let plugin = RecentTurns {
            history: self.clone(),
            keep,
            results,
        };
        Extension::new(RECENT_OWNER, plugin, move |options, model| {
            let import = Key::new(RECENT_OWNER, "model");
            if let Some(allow) = &mut options.imports.allow {
                allow.insert((import.clone(), model.offer.clone()));
            }
            options
                .imports
                .selections
                .insert(import, model.offer.clone());
            Ok(())
        })
    }

    /// How many completed turns the model no longer sees.
    fn before_recent(&self, keep: NonZeroUsize) -> phenix_storage::Result<usize> {
        // A prompt without recorded parts is entirely the user's.
        let by_user = |parts: &Vec<PromptPart>| {
            parts.is_empty() || parts.iter().any(|part| part.sender.is_none())
        };
        let parts = self.read_history()?.parts;
        let by_user: Vec<_> = parts
            .iter()
            .enumerate()
            .filter(|(_, parts)| by_user(parts))
            .map(|(index, _)| index)
            .collect();
        let extra = by_user.len().saturating_sub(keep.get());
        // Whole groups only: the start must stay the same for as long as
        // possible, because providers cache it.
        let dropped = extra - extra % keep;
        Ok(if dropped == 0 { 0 } else { by_user[dropped] })
    }

    /// Freeze completed history and reviewed interruption context
    /// at the next prompt. Unreviewed attempts are rejected at admission.
    fn add_history(&self, context: &mut ModelContext) -> Result<(), Failure> {
        let records = self
            .read_history()
            .map_err(|error| Failure::external("history load failed", error))?;
        context.history = records.turns;
        context.recovery = records
            .recoveries
            .into_iter()
            .filter(|record| record.attempt.review.is_some() && !record.attempt.tools.is_empty())
            .map(|record| record.summary())
            .collect();
        Ok(())
    }

    pub fn begin<'a>(
        &'a self,
        kernel: &'a Kernel,
        prompt: UserPrompt,
        limits: TurnLimits,
    ) -> Result<ConversationTurn<'a>, CallbackError> {
        let ingress = kernel
            .compiled()
            .bind_ingress(crate::PROMPT, InputKey::<UserPrompt>::new(crate::PROMPT))?;
        self.begin_with(kernel, &ingress, prompt.clone(), prompt, limits)
    }

    /// The caller owns job execution and cancellation. The intent record is
    /// created before graph admission, so even process exit leaves evidence.
    pub fn begin_with<'a, T: Send + Sync + 'static>(
        &'a self,
        kernel: &'a Kernel,
        ingress: &IngressHandle<T>,
        input: T,
        prompt: UserPrompt,
        limits: TurnLimits,
    ) -> Result<ConversationTurn<'a>, CallbackError> {
        let capture = kernel
            .compiled()
            .bind_capture(CAPTURE, OutputKey::<ModelInput>::new(CAPTURE))?;
        let active = self.start_attempt(prompt, limits.max_tool_calls)?;
        let mut turn = match Turn::begin_with(kernel, ingress, input, limits) {
            Ok(turn) => turn,
            Err(error) => {
                active.cancel();
                return Err(error);
            }
        };
        turn.observe(capture);
        Ok(ConversationTurn {
            turn,
            active,
            closed: false,
        })
    }

    /// Synchronous convenience using the same durable driver as external
    /// frontends. Streamed output and external effects cannot be rolled back.
    pub fn run_turn(
        &self,
        kernel: &Kernel,
        prompt: UserPrompt,
        limits: TurnLimits,
        mut emit: impl FnMut(&AgentEvent),
    ) -> Result<(), CallbackError> {
        let mut wake = kernel.with_session(|session| session.wake_listener())?;
        let mut turn = self.begin(kernel, prompt, limits)?;
        let result = (|| -> Result<(), CallbackError> {
            loop {
                match turn.poll()? {
                    ConversationPoll::Events(events) => {
                        for event in events {
                            emit(&event);
                        }
                    }
                    ConversationPoll::Job(job) => {
                        turn.complete_job(job.run()).map_err(|(error, _)| error)?;
                    }
                    ConversationPoll::Waiting => {
                        wake.wait_timeout(std::time::Duration::from_millis(10));
                    }
                    ConversationPoll::Complete => return Ok(()),
                    ConversationPoll::ToolFinished(_) => {}
                    ConversationPoll::Observation { .. } => unreachable!("no extra capture"),
                }
            }
        })();
        result.map_err(|error| turn.cleanup_error(error))
    }
}

/// Durable frontend poll. A model completion event is provisional; only
/// Complete proves native settlement and successful persistence.
pub enum ConversationPoll {
    Events(Vec<AgentEvent>),
    ToolFinished(ToolResult),
    Observation { index: usize, packet: Packet },
    Job(ActivationJob),
    Waiting,
    Complete,
}

/// One native turn with durable intent/outcome gates. Partial assistant text
/// is flushed at tool boundaries and settlement, not every delta. Cancellation
/// performs no Storage writes; recovery retains the last committed boundary.
pub struct ConversationTurn<'a> {
    turn: Turn<'a>,
    active: Arc<journal::Active>,
    closed: bool,
}
impl ConversationTurn<'_> {
    /// Keep who wrote which part of the prompt. Models never see this.
    pub fn record_parts(&self, parts: Vec<PromptPart>) -> Result<(), CallbackError> {
        Ok(self.active.record_parts(parts)?)
    }
    /// Keep when the parts of this turn began; see [`TurnTimes`]. Without a
    /// dataset for them this does nothing.
    pub fn record_times(&self, times: Vec<u64>) -> Result<(), CallbackError> {
        Ok(self.active.record_times(times)?)
    }
    pub fn observe(&mut self, capture: CaptureHandle) {
        self.turn.observe(capture);
    }
    pub fn poll(&mut self) -> Result<ConversationPoll, CallbackError> {
        if self.closed {
            return Err(std::io::Error::other("conversation turn is closed").into());
        }
        self.poll_inner().map_err(|error| self.cleanup_error(error))
    }
    fn poll_inner(&mut self) -> Result<ConversationPoll, CallbackError> {
        match self.turn.poll()? {
            TurnPoll::Events(events) => {
                for event in &events {
                    if let AgentEvent::Delta(text) = event {
                        self.active.delta(text)?;
                    }
                }
                Ok(ConversationPoll::Events(events))
            }
            TurnPoll::Observation { index: 0, packet } => {
                let Some(ModelInput::ToolResult(result)) = packet.value().borrow::<ModelInput>()
                else {
                    return Err(std::io::Error::other("expected journaled tool feedback").into());
                };
                Ok(ConversationPoll::ToolFinished(result.clone()))
            }
            TurnPoll::Observation { index, packet } => Ok(ConversationPoll::Observation {
                index: index - 1,
                packet,
            }),
            TurnPoll::Complete => {
                self.active.complete()?;
                self.closed = true;
                Ok(ConversationPoll::Complete)
            }
            TurnPoll::Job(job) => Ok(ConversationPoll::Job(job)),
            TurnPoll::Waiting => Ok(ConversationPoll::Waiting),
        }
    }
    pub fn complete_job(
        &self,
        completion: CompletedStep,
    ) -> Result<(), (CallbackError, Box<CompletedStep>)> {
        self.turn.complete_job(completion)
    }
    /// Retire native work without waiting for journal writes. An in-flight write
    /// may finish; its late native completion is rejected. Unknown effects require
    /// review after the old driver and its outstanding effects are retired.
    pub fn cancel(&mut self) -> Result<(), CallbackError> {
        if self.closed {
            return Ok(());
        }
        self.active.cancel();
        let retired = self.turn.cancel();
        self.closed = retired.is_ok();
        retired
    }

    fn cleanup_error(&mut self, primary: CallbackError) -> CallbackError {
        attach_cleanup(primary, self.cancel())
    }
}
impl Drop for ConversationTurn<'_> {
    fn drop(&mut self) {
        let _ = self.cancel();
    }
}
