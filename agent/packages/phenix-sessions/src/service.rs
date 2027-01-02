//! The open sessions of one process, their queues and their limits.
use crate::{
    Account, Agent, Answer, Composed, Context, Event, Feed, Finished, Limited, Next, Outcome,
    Parts, Problem, ProblemKind, Question, Sandboxes, SessionPlugin, Timed, TurnResult, now,
    summary, turn::tokens,
};
use phenix_agent::{
    UserPrompt,
    conversation::{Conversation, PromptPart, PromptSender},
    frontend::worker::JobWorker,
    model::Need,
};
use phenix_graph::network::CompiledNetwork;
use phenix_kernel::{CallbackError, Kernel};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, Weak,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Who wrote a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    User,
    /// Another session, by ID and name.
    Session {
        id: String,
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub origin: Origin,
    pub prompt: UserPrompt,
    /// Start a turn. Otherwise the message waits for the next one.
    pub wake: bool,
}

/// Between the messages of one prompt.
const SEPARATOR: &str = "\n\n";

impl Message {
    pub fn user(prompt: impl Into<UserPrompt>) -> Self {
        Self {
            origin: Origin::User,
            prompt: prompt.into(),
            wake: true,
        }
    }

    pub fn from_session(id: &str, name: &str, prompt: impl Into<UserPrompt>) -> Self {
        Self {
            origin: Origin::Session {
                id: id.into(),
                name: name.into(),
            },
            prompt: prompt.into(),
            wake: true,
        }
    }

    pub fn quiet(mut self) -> Self {
        self.wake = false;
        self
    }

    /// The prompt the model sees for one turn.
    pub(crate) fn join(messages: &[Self]) -> UserPrompt {
        let texts: Vec<_> = messages.iter().map(|m| &*m.prompt.text).collect();
        UserPrompt {
            text: texts.join(SEPARATOR),
            images: messages
                .iter()
                .flat_map(|message| message.prompt.images.iter().cloned())
                .collect(),
        }
    }

    /// What [`Message::split`] needs to undo `join`. Nothing for one message of
    /// the user.
    pub fn parts(messages: &[Self]) -> Vec<PromptPart> {
        if let [message] = messages
            && message.origin == Origin::User
        {
            return Vec::new();
        }
        messages
            .iter()
            .map(|message| PromptPart {
                sender: match &message.origin {
                    Origin::User => None,
                    Origin::Session { id, name } => Some(PromptSender {
                        id: id.clone(),
                        name: name.clone(),
                    }),
                },
                text_bytes: message.prompt.text.len() as u64,
                images: message.prompt.images.len() as u64,
            })
            .collect()
    }

    /// The messages of a stored prompt. Parts that do not fit the prompt are
    /// ignored, and the whole prompt counts as the user's.
    pub fn split(prompt: UserPrompt, parts: &[PromptPart]) -> Vec<Self> {
        Self::try_split(&prompt, parts).unwrap_or_else(|| vec![Self::user(prompt)])
    }

    fn try_split(prompt: &UserPrompt, parts: &[PromptPart]) -> Option<Vec<Self>> {
        let (mut text, mut images) = (&*prompt.text, &*prompt.images);
        let mut messages = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            if index > 0 {
                text = text.strip_prefix(SEPARATOR)?;
            }
            let (own, rest) = text.split_at_checked(usize::try_from(part.text_bytes).ok()?)?;
            let (pictures, others) = images.split_at_checked(usize::try_from(part.images).ok()?)?;
            (text, images) = (rest, others);
            let prompt = UserPrompt {
                text: own.into(),
                images: pictures.to_vec(),
            };
            messages.push(match &part.sender {
                Some(sender) => Self::from_session(&sender.id, &sender.name, prompt),
                None => Self::user(prompt),
            });
        }
        (!messages.is_empty() && text.is_empty() && images.is_empty()).then_some(messages)
    }
}

/// What a session can do now. Each state accepts different actions, so how the
/// last turn ended is not a state but [`Last`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Only on disk.
    Stored,
    /// The next message starts at once.
    Idle,
    /// Has a message but may not start yet.
    Waiting,
    /// Also while plugins act on the finished turn.
    Running,
    /// Was told to stop and has not ended yet.
    Stopping,
    /// Cannot go on now. Waiting messages are kept. Only a usage limit with
    /// [`Info::retry_at`] can end without the user.
    Blocked(Block),
    /// The host composes it again, for example with another model.
    Switching,
}

/// Why a session is blocked. The user solves it and then sends a message or
/// switches the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// The account is signed out or not accepted.
    SignIn,
    UsageLimit,
    /// The account cannot use the model.
    Model,
    /// A tool was interrupted and its result is unknown.
    Review,
}

impl Block {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SignIn => "sign-in",
            Self::UsageLimit => "usage-limit",
            Self::Model => "model",
            Self::Review => "review",
        }
    }

    fn after(problem: &Problem) -> Option<Self> {
        match problem.kind {
            ProblemKind::Recovery => Some(Self::Review),
            ProblemKind::Model(need) => need.map(|need| match need {
                Need::SignIn => Self::SignIn,
                Need::Allowance => Self::UsageLimit,
                Need::Model => Self::Model,
            }),
            // A later message may work without any change by the user.
            ProblemKind::Limit | ProblemKind::Unavailable | ProblemKind::Internal => None,
        }
    }
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stored => "stored",
            Self::Idle => "idle",
            Self::Waiting => "waiting",
            Self::Running => "running",
            Self::Stopping => "stopping",
            Self::Blocked(_) => "blocked",
            Self::Switching => "switching",
        }
    }

    pub fn block(self) -> Option<Block> {
        match self {
            Self::Blocked(block) => Some(block),
            _ => None,
        }
    }
}

/// How the last turn ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Last {
    Complete,
    /// Stopped by the user or its parent.
    Stopped,
    Failed,
}

impl Last {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub id: String,
    pub parent: Option<String>,
    pub name: Option<String>,
    /// Set by the plugin that started the session, for its own use.
    pub kind: Option<String>,
    /// `provider / model`, for display.
    pub model: Option<String>,
    /// Whose usage limits apply.
    pub account: Option<Account>,
    /// What a client would send to select the same model and effort, except the
    /// revision of a catalog.
    pub selection: Option<serde_json::Value>,
    pub files: Files,
    pub state: State,
    /// How the last turn in this process ended.
    pub last: Option<Last>,
    /// Why the session is blocked, or why the last turn failed.
    pub problem: Option<String>,
    /// When a session that reached a usage limit tries again by itself, in
    /// milliseconds since 1970.
    pub retry_at: Option<u64>,
    /// The model that reached a usage limit, if this session went on with
    /// another one because of it.
    pub instead_of: Option<String>,
    /// The running turn waits until the user allows or denies a tool.
    pub asking: bool,
    /// Messages that wait for a turn.
    pub queued: usize,
    /// Tokens used in this process, without cached input, as far as the
    /// provider reports them.
    pub tokens: u64,
    /// What plugins tell clients about this session; see [`Service::publish`].
    pub published: Published,
}

/// Values by key. Only the plugin that publishes one and the clients that look
/// for its key know what it means.
pub type Published = BTreeMap<String, serde_json::Value>;

impl Info {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            parent: None,
            name: None,
            kind: None,
            model: None,
            account: None,
            selection: None,
            files: Files::None,
            state: State::Stored,
            last: None,
            problem: None,
            retry_at: None,
            instead_of: None,
            asking: false,
            queued: 0,
            tokens: 0,
            published: Published::new(),
        }
    }

    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id)
    }
}

/// Limits on the sessions that one session starts. They do not limit messages
/// that the user writes. Without any, sessions work until they are done or the
/// user stops them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// Sessions started in total.
    pub sessions: Option<usize>,
    /// Sessions running at the same time. Others wait.
    pub running: Option<usize>,
    /// Turns of one session that were not started by the user.
    pub turns: Option<usize>,
    /// Tokens of all started sessions together.
    pub tokens: Option<u64>,
}

/// A model that a new session can use. The ID is opaque to plugins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    /// Levels of effort to choose from, from low to high. Empty if the provider
    /// reports none.
    pub efforts: Vec<String>,
}

/// Which files a started session may use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Files {
    #[default]
    None,
    /// Read the granted project.
    Project,
    /// Read this worktree of the project, and change it while the session is the
    /// writer; see [`Service::set_writer`].
    Worktree(PathBuf),
}

#[derive(Clone, Debug)]
pub struct NewSession {
    pub parent: String,
    pub name: String,
    pub kind: Option<String>,
    /// `None` uses the parent's model.
    pub model: Option<String>,
    /// `None` uses the model's default, or the parent's effort with its model.
    pub effort: Option<String>,
    pub files: Files,
}

/// How a turn goes on after its model reached a usage limit.
pub enum Route {
    /// With the model that the session has.
    Same,
    /// With another model, already bound to the session.
    Other(Box<Composed>),
    /// No allowed model has usage left.
    Wait {
        /// When a provider says that this changes, in milliseconds since 1970.
        until: Option<u64>,
        /// Another model may have usage earlier, but its provider does not say when.
        maybe_sooner: bool,
    },
}

/// The host's side of starting sessions. It decides which accounts, models and
/// files exist. Calls may block on the network.
pub trait Factory: Send + Sync {
    fn models(&self) -> Result<Vec<ModelInfo>, String>;
    /// Compose and store a session. The description names its model and account.
    fn create(&self, id: &str, session: &NewSession) -> Result<Composed, String>;
    /// Stored sessions that `parent` started, oldest first.
    fn stored(&self, _parent: &str) -> Result<Vec<Info>, String> {
        Ok(Vec::new())
    }
    /// Compose a stored session again.
    fn load(&self, _id: &str) -> Result<(Agent, Info), String> {
        Err("this program cannot open stored sessions".into())
    }
    /// Choose the model that goes on with a turn of this session. `refused` are
    /// the selections that reached a limit since the last wait. `None` ends the
    /// turn, and the session is blocked until the user acts.
    fn route(&self, _session: &Info, _refused: &[serde_json::Value]) -> Option<Route> {
        None
    }
    /// Let a model that the user chose for this write about a task that waits for
    /// usage. Returns the name of the model and its text.
    fn summarize(
        &self,
        _request: &str,
        _cancelled: &dyn Fn() -> bool,
    ) -> Result<(String, String), String> {
        Err("this program has no model for summaries".into())
    }
}

/// A Git project that started sessions may work on.
#[derive(Clone, Debug)]
pub struct Project {
    pub path: PathBuf,
    /// Fixed commands that check a worktree, by name.
    pub checks: BTreeMap<String, Vec<String>>,
}

/// What the host gives the service, once.
pub struct Setup {
    pub factory: Box<dyn Factory>,
    pub plugins: Vec<Arc<dyn SessionPlugin>>,
    pub project: Option<Project>,
    /// Sessions may run any command with the user's permissions. The user's chats
    /// run them here, others in their worktree.
    pub shell: Option<PathBuf>,
    /// The user's rules for commands and file tools.
    pub permissions: Option<Sandboxes>,
    /// Private directory for plugin data.
    pub directory: PathBuf,
}

/// Follows every session. Methods run on session threads and must not block,
/// except for [`Listener::ask`]. They may call the service.
pub trait Listener: Send + Sync {
    /// Events of one session arrive in order.
    fn event(&self, _session: &str, _event: &Event) {}
    /// A session was opened or changed its state, queue or model. Do not call
    /// the service from here.
    fn changed(&self, _session: &Info) {}
    /// The user or a parent stopped this session, running or not.
    fn stopped(&self, _session: &str) {}
    /// A plugin recorded a fact worth analyzing later.
    fn record(&self, _record: &serde_json::Value) {}
    /// Ask the user about a tool call. `None` if this listener cannot.
    fn ask(
        &self,
        _session: &str,
        _question: &Question,
        _cancelled: &dyn Fn() -> bool,
    ) -> Option<Answer> {
        None
    }
}

/// Receives the result of the turn that a message was part of.
type Done = Box<dyn FnOnce(TurnResult) + Send>;

struct Queued {
    message: Message,
    done: Option<Done>,
}

/// The tries of one turn.
#[derive(Default)]
struct Trial {
    /// The selections that were refused since the last wait.
    refused: Vec<serde_json::Value>,
    /// The model that reached the limit, and what it reported.
    limited: Option<(Option<String>, String)>,
    /// The turn runs on a model that the user did not choose for it.
    moved: bool,
    waits: usize,
}

struct Wanted {
    stop: bool,
    done: Box<dyn FnOnce(Result<(), String>) + Send>,
}

/// Why a wait for usage is over.
#[derive(PartialEq, Eq)]
enum Resume {
    Time,
    /// The user switched the model or wrote a message.
    Unblocked,
    Stopped,
}

const RUN: u8 = 0;
const CANCEL: u8 = 1;
const OVER_BUDGET: u8 = 2;
const SIGNED_OUT: u8 = 3;

struct Entry {
    info: Info,
    queue: VecDeque<Queued>,
    running: Option<Arc<AtomicU8>>,
    /// The user started the running turn.
    by_user: bool,
    reserved: bool,
    /// Leaves the table when its turn has ended.
    closing: bool,
    block: Option<Block>,
    /// The session's thread holds a turn that waits for usage.
    paused: bool,
    /// The user wants to read the state of the task that waits.
    wanted: Option<Wanted>,
    /// Counts stops, so that a start in progress can notice one.
    stops: u64,
    /// Turns that the user did not start.
    turns: usize,
    history: Conversation,
    agent: Arc<Mutex<Agent>>,
    /// Beside the agent, which a running turn keeps locked.
    kernel: Weak<Kernel>,
    feed: Arc<Feed>,
}

impl Entry {
    fn info(&self) -> Info {
        Info {
            state: self.state(),
            queued: self.queue.iter().filter(|q| q.message.wake).count(),
            ..self.info.clone()
        }
    }

    fn state(&self) -> State {
        match (&self.running, self.block) {
            (Some(signal), _) if signal.load(Ordering::Acquire) == RUN => State::Running,
            (Some(_), _) => State::Stopping,
            (None, _) if self.reserved => State::Switching,
            (None, Some(block)) => State::Blocked(block),
            (None, None) if self.has_message() => State::Waiting,
            (None, None) => State::Idle,
        }
    }

    /// Whether a message waits that starts a turn.
    fn has_message(&self) -> bool {
        self.queue.iter().any(|queued| queued.message.wake)
    }

    fn block(&mut self, block: Block, problem: String) {
        self.block = Some(block);
        self.info.retry_at = None;
        self.info.problem = Some(problem);
    }

    fn unblock(&mut self) {
        if self.block.take().is_some() {
            self.info.problem = None;
            self.info.retry_at = None;
        }
    }

    /// Use another composition of the same journal.
    fn adopt(&mut self, agent: Agent, info: Info) {
        self.history = agent.history().clone();
        self.kernel = Arc::downgrade(agent.kernel());
        *lock(&self.agent) = agent;
        if info.model.is_some() {
            self.info.model = info.model;
            self.info.account = info.account;
            self.info.selection = info.selection;
        }
    }

    fn stop(&mut self) -> VecDeque<Queued> {
        if let Some(signal) = &self.running {
            signal.store(CANCEL, Ordering::Release);
        }
        self.stops += 1;
        std::mem::take(&mut self.queue)
    }
}

#[derive(Default)]
struct Table {
    sessions: BTreeMap<String, Entry>,
    limits: Option<Limits>,
    /// Children of a session that are being created.
    starting: BTreeMap<String, usize>,
    writers: BTreeSet<String>,
    /// By session, which need not be open.
    published: BTreeMap<String, Published>,
}

impl Table {
    fn info(&self, id: &str) -> Option<Info> {
        let mut info = self.sessions.get(id)?.info();
        info.published = self.published.get(id).cloned().unwrap_or_default();
        Some(info)
    }

    fn children<'a>(&'a self, parent: &'a str) -> impl Iterator<Item = &'a Entry> {
        self.sessions
            .values()
            .filter(move |entry| entry.info.parent.as_deref() == Some(parent))
    }

    /// The token limit, if the sessions that `parent` started have reached it.
    fn spent(&self, parent: &str) -> Option<u64> {
        let limit = self.limits?.tokens?;
        let tokens: u64 = self.children(parent).map(|e| e.info.tokens).sum();
        (tokens >= limit).then_some(limit)
    }

    /// Whether the next turn of this session may start now.
    fn ready(&self, id: &str) -> bool {
        let Some(entry) = self.sessions.get(id) else {
            return false;
        };
        if entry.reserved || entry.closing || entry.block.is_some() || !entry.has_message() {
            return false;
        }
        let from_user = |queued: &Queued| queued.message.origin == Origin::User;
        let running = self.limits.and_then(|limits| limits.running);
        match (&entry.info.parent, running) {
            (Some(parent), Some(limit)) if !entry.queue.iter().any(from_user) => {
                self.children(parent)
                    .filter(|e| e.running.is_some())
                    .count()
                    < limit
            }
            _ => true,
        }
    }
}

struct Shared {
    table: Mutex<Table>,
    wake: Condvar,
    listeners: RwLock<Vec<Arc<dyn Listener>>>,
    /// Keeps `changed` calls in the order of the changes.
    announcing: Mutex<()>,
    setup: OnceLock<Setup>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    closed: AtomicBool,
    started_at: u128,
    next: AtomicU64,
}

const MAX_SESSIONS: usize = 64;
const MAX_QUEUE: usize = 32;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Cheap to clone. All clones are the same service.
#[derive(Clone)]
pub struct Service(Arc<Shared>);

impl Default for Service {
    fn default() -> Self {
        Self::new()
    }
}

/// Between two tries of a turn that waits for usage, unless a provider says when
/// it has some again. The last one repeats.
const WAIT_MINUTES: [u64; 4] = [5, 15, 30, 60];
/// How often a wait looks at the clock. A computer that slept stops the timer of
/// a thread, not the clock.
const CLOCK: Duration = Duration::from_secs(20);

/// Keeps an idle session from starting a turn.
pub struct Reservation {
    service: Service,
    id: String,
}

impl Reservation {
    /// Continue the session with another composition of the same journal. Its
    /// account was checked again, so this ends a block by the account. A
    /// `switched` model also ends one by a usage limit or the model.
    pub fn replace(&self, agent: Agent, info: Info, switched: bool) {
        let mut table = lock(&self.service.0.table);
        if let Some(entry) = table.sessions.get_mut(&self.id) {
            entry.adopt(agent, info);
            if switched {
                entry.info.instead_of = None;
            }
            let solved = match entry.block {
                Some(Block::SignIn) => true,
                Some(Block::UsageLimit | Block::Model) => switched,
                Some(Block::Review) | None => false,
            };
            if solved {
                entry.unblock();
            }
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Some(entry) = lock(&self.service.0.table).sessions.get_mut(&self.id) {
            entry.reserved = false;
        }
        self.service.announce(&self.id);
        self.service.0.wake.notify_all();
    }
}

impl Service {
    pub fn new() -> Self {
        let started_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        Self(Arc::new(Shared {
            table: Mutex::default(),
            wake: Condvar::new(),
            listeners: RwLock::default(),
            announcing: Mutex::default(),
            setup: OnceLock::new(),
            threads: Mutex::default(),
            closed: AtomicBool::new(false),
            started_at,
            next: AtomicU64::new(0),
        }))
    }

    /// Let sessions start others, and start the session plugins.
    pub fn configure(&self, setup: Setup) -> Result<(), CallbackError> {
        self.0
            .setup
            .set(setup)
            .map_err(|_| io::Error::other("the session service is already configured"))?;
        for plugin in &self.setup().expect("just set").plugins {
            plugin.start(self)?;
        }
        Ok(())
    }

    fn setup(&self) -> Option<&Setup> {
        self.0.setup.get()
    }

    pub fn has_plugins(&self) -> bool {
        self.setup().is_some_and(|setup| !setup.plugins.is_empty())
    }

    pub fn project(&self) -> Option<&Project> {
        self.setup()?.project.as_ref()
    }

    /// Where the user's chats run commands; see [`Setup::shell`].
    pub fn shell(&self) -> Option<&PathBuf> {
        self.setup()?.shell.as_ref()
    }

    /// The user's rules for what each kind of sandbox may do.
    pub fn permissions(&self) -> &Sandboxes {
        static OPEN: Sandboxes = Sandboxes::OPEN;
        let permissions = self.setup().and_then(|setup| setup.permissions.as_ref());
        permissions.unwrap_or(&OPEN)
    }

    /// Whether commands that sessions cause run in a sandbox. Only the user's own
    /// checks do without.
    pub fn is_confined(&self) -> bool {
        self.setup()
            .is_some_and(|setup| setup.shell.is_some() || setup.permissions.is_some())
    }

    pub fn directory(&self) -> Option<&PathBuf> {
        Some(&self.setup()?.directory)
    }

    pub fn models(&self) -> Result<Vec<ModelInfo>, String> {
        self.setup()
            .ok_or("this program cannot start sessions")?
            .factory
            .models()
    }

    /// Let every session plugin add its parts to a session being composed.
    pub fn extend(
        &self,
        session: &Info,
        history: &Conversation,
        mut parts: Parts,
    ) -> Result<Parts, CallbackError> {
        if let Some(setup) = self.setup() {
            let context = Context {
                service: self,
                session,
                history,
            };
            for plugin in &setup.plugins {
                parts = plugin.extend(&context, parts)?;
            }
        }
        Ok(parts)
    }

    pub fn listen(&self, listener: Arc<dyn Listener>) {
        self.0
            .listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(listener);
    }

    fn listeners(&self) -> Vec<Arc<dyn Listener>> {
        self.0
            .listeners
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn record(&self, record: &serde_json::Value) {
        for listener in self.listeners() {
            listener.record(record);
        }
    }

    fn announce(&self, id: &str) {
        let _order = lock(&self.0.announcing);
        let Some(info) = self.info(id) else { return };
        for listener in self.listeners() {
            listener.changed(&info);
        }
    }

    pub fn set_limits(&self, limits: Limits) {
        lock(&self.0.table).limits = Some(limits);
        self.0.wake.notify_all();
    }

    pub fn limits(&self) -> Option<Limits> {
        lock(&self.0.table).limits
    }

    /// A fresh session ID. IDs sort by process start and then by age.
    pub fn next_id(&self) -> String {
        let next = self.0.next.fetch_add(1, Ordering::Relaxed) + 1;
        format!("s-{}-{}-{next}", std::process::id(), self.0.started_at)
    }

    pub fn info(&self, id: &str) -> Option<Info> {
        lock(&self.0.table).info(id)
    }

    /// Tell clients something about a session, open or not. It replaces what
    /// was published under this key.
    pub fn publish(&self, id: &str, key: &str, value: serde_json::Value) {
        lock(&self.0.table)
            .published
            .entry(id.into())
            .or_default()
            .insert(key.into(), value);
        self.announce(id);
    }

    pub fn published(&self, id: &str) -> Published {
        let table = lock(&self.0.table);
        table.published.get(id).cloned().unwrap_or_default()
    }

    /// Look at the network that the turns of a session run on. A running turn
    /// does not delay it.
    pub fn inspect<T>(&self, id: &str, look: impl FnOnce(&CompiledNetwork) -> T) -> Option<T> {
        let kernel = lock(&self.0.table).sessions.get(id)?.kernel.upgrade()?;
        Some(look(kernel.compiled()))
    }

    /// The sessions that `parent` started, oldest first.
    pub fn children(&self, parent: &str) -> Vec<Info> {
        let table = lock(&self.0.table);
        let mut children: Vec<_> = table
            .children(parent)
            .filter_map(|entry| table.info(&entry.info.id))
            .collect();
        children.sort_by_key(|info| {
            let mut parts = info
                .id
                .rsplitn(3, '-')
                .map(|part| part.parse().unwrap_or(0));
            let next: u128 = parts.next().unwrap_or(0);
            (parts.next().unwrap_or(0), next)
        });
        children
    }

    pub fn at_capacity(&self) -> bool {
        lock(&self.0.table).sessions.len() >= MAX_SESSIONS
    }

    /// Whether this session may change its worktree now.
    pub fn is_writer(&self, id: &str) -> bool {
        lock(&self.0.table).writers.contains(id)
    }

    /// How often this session was stopped since it was opened.
    pub fn stops(&self, id: &str) -> Option<u64> {
        lock(&self.0.table)
            .sessions
            .get(id)
            .map(|entry| entry.stops)
    }

    /// The session need not be open.
    pub fn set_writer(&self, id: &str, writer: bool) {
        let mut table = lock(&self.0.table);
        if writer {
            table.writers.insert(id.into());
        } else {
            table.writers.remove(id);
        }
    }

    /// Sessions that `parent` started, oldest first, also those that are stored
    /// but not open.
    pub fn started_by(&self, parent: &str) -> Result<Vec<Info>, String> {
        let open = self.children(parent);
        let setup = self.setup().ok_or("this program cannot start sessions")?;
        let mut sessions = setup.factory.stored(parent)?;
        sessions.retain(|stored| !open.iter().any(|info| info.id == stored.id));
        sessions.extend(open);
        Ok(sessions)
    }

    /// Find a session that `parent` started, and open it if it is only stored.
    pub fn find(&self, parent: &str, name: &str) -> Result<Info, String> {
        let named = |sessions: Vec<Info>| {
            let mut found = sessions.into_iter().rev();
            found.find(|info| info.name.as_deref() == Some(name))
        };
        if let Some(info) = named(self.children(parent)) {
            return Ok(info);
        }
        let stored = named(self.started_by(parent)?).ok_or_else(|| format!("no agent {name:?}"))?;
        let setup = self.setup().ok_or("this program cannot start sessions")?;
        let (agent, info) = setup.factory.load(&stored.id)?;
        // A client may have opened it in the meantime.
        if self.info(&stored.id).is_none() {
            self.open(info.clone(), agent)?;
        }
        Ok(info)
    }

    /// Add a composed session and give it a thread.
    pub fn open(&self, info: Info, agent: Agent) -> Result<(), String> {
        let id = info.id.clone();
        let feed = Arc::new(Feed::new({
            // The session thread owns the service, not the other way around.
            let (shared, id) = (Arc::downgrade(&self.0), id.clone());
            move |event| {
                if let Some(shared) = shared.upgrade() {
                    Self(shared).observe(&id, event);
                }
            }
        }));
        let worker = JobWorker::new().map_err(|error| error.to_string())?;
        let review = agent.needs_review();
        {
            let mut table = lock(&self.0.table);
            if self.0.closed.load(Ordering::Acquire) {
                return Err("the program is closing".into());
            }
            if table.sessions.len() >= MAX_SESSIONS {
                return Err("too many open sessions".into());
            }
            if table.sessions.contains_key(&id) {
                return Err("this session is already open".into());
            }
            let parent = info.parent.as_ref().and_then(|id| table.sessions.get(id));
            if parent.is_some_and(|parent| parent.closing) {
                return Err("the session that started this one is closing".into());
            }
            let mut entry = Entry {
                info,
                queue: VecDeque::new(),
                running: None,
                by_user: false,
                reserved: false,
                closing: false,
                block: None,
                paused: false,
                wanted: None,
                stops: 0,
                turns: 0,
                history: agent.history().clone(),
                kernel: Arc::downgrade(agent.kernel()),
                agent: Arc::new(Mutex::new(agent)),
                feed: feed.clone(),
            };
            if let Some(problem) = review {
                entry.block(Block::Review, problem);
            }
            table.sessions.insert(id.clone(), entry);
        }
        let (service, session) = (self.clone(), id.clone());
        let thread = thread::Builder::new()
            .name("phenix-session".into())
            .spawn(move || service.drive(&session, &feed, worker));
        match thread {
            Ok(thread) => lock(&self.0.threads).push(thread),
            Err(error) => {
                lock(&self.0.table).sessions.remove(&id);
                return Err(error.to_string());
            }
        }
        self.announce(&id);
        Ok(())
    }

    /// Start a session for `session.parent`, which must be open.
    pub fn start(&self, session: &NewSession) -> Result<Info, String> {
        let setup = self.setup().ok_or("this program cannot start sessions")?;
        let parent = &session.parent;
        let stops = {
            let mut table = lock(&self.0.table);
            let entry = table
                .sessions
                .get(parent)
                .ok_or("the parent session is not open")?;
            if entry.info.parent.is_some() {
                return Err("a started session cannot start others".into());
            }
            let stops = entry.stops;
            let starting = table.starting.get(parent).copied().unwrap_or(0);
            if let Some(limits) = table.limits {
                let started = table.children(parent).count() + starting;
                if let Some(limit) = limits.sessions.filter(|limit| started >= *limit) {
                    return Err(format!("limit of {limit} agents reached"));
                }
                if let Some(limit) = table.spent(parent) {
                    return Err(budget_reached(limit));
                }
            }
            *table.starting.entry(parent.clone()).or_default() += 1;
            stops
        };
        let id = self.next_id();
        let started = setup
            .factory
            .create(&id, session)
            .and_then(|(agent, composed)| {
                let info = Info {
                    parent: Some(parent.clone()),
                    name: Some(session.name.clone()),
                    kind: session.kind.clone(),
                    files: session.files.clone(),
                    ..composed
                };
                self.open(info.clone(), agent).map(|()| info)
            });
        let stopped = {
            let mut table = lock(&self.0.table);
            if let Some(count) = table.starting.get_mut(parent) {
                *count -= 1;
            }
            table.sessions.get(parent).is_none_or(|e| e.stops != stops)
        };
        if stopped && started.is_ok() {
            self.withdraw(&id);
            return Err("the parent session was stopped".into());
        }
        started
    }

    /// Queue a message. `done` runs once: after the turn, or when the session
    /// is stopped first. A message from the user also ends a block.
    pub fn send(
        &self,
        id: &str,
        message: Message,
        done: impl FnOnce(TurnResult) + Send + 'static,
    ) -> Result<(), String> {
        let starts;
        {
            let mut guard = lock(&self.0.table);
            if self.0.closed.load(Ordering::Acquire) {
                return Err("the program is closing".into());
            }
            let table = &mut *guard;
            let entry = table.sessions.get(id).ok_or("unknown session")?;
            if entry.queue.len() >= MAX_QUEUE {
                return Err("too many messages are waiting".into());
            }
            if entry.closing {
                return Err("the session is closing".into());
            }
            let by_user = message.origin == Origin::User;
            // Whoever started the session could wait forever. A report to the
            // user's own session waits with the other messages.
            if entry.block.is_some() && !entry.paused && !by_user && entry.info.parent.is_some() {
                let problem = entry.info.problem.as_deref().unwrap_or_default();
                return Err(format!(
                    "the session is blocked until the user acts: {problem}"
                ));
            }
            if let (Some(parent), Some(limits)) = (&entry.info.parent, table.limits)
                && !by_user
            {
                if let Some(limit) = table.spent(parent) {
                    return Err(budget_reached(limit));
                }
                if let Some(limit) = limits.turns.filter(|limit| entry.turns >= *limit) {
                    return Err(format!("limit of {limit} turns reached"));
                }
            }
            let entry = table.sessions.get_mut(id).expect("checked above");
            if by_user {
                // The user knows about the block and wants to try again.
                entry.unblock();
            }
            entry.queue.push_back(Queued {
                message,
                done: Some(Box::new(done)),
            });
            // A turn that starts now is announced as running, not as waiting.
            starts = entry.running.is_none() && table.ready(id);
        }
        self.0.wake.notify_all();
        if !starts {
            self.announce(id);
        }
        Ok(())
    }

    /// Stop this session's turn, drop its waiting messages and do the same for
    /// every session it started.
    pub fn stop(&self, id: &str) {
        let mut dropped = Vec::new();
        let ids: Vec<_> = {
            let mut table = lock(&self.0.table);
            let ids: Vec<_> = std::iter::once(id.to_owned())
                .chain(table.children(id).map(|entry| entry.info.id.clone()))
                .collect();
            for id in &ids {
                if let Some(entry) = table.sessions.get_mut(id) {
                    dropped.extend(entry.stop());
                }
            }
            ids
        };
        self.0.wake.notify_all();
        for queued in dropped {
            settle(queued, &TurnResult::ended(Outcome::Cancelled));
        }
        for id in ids {
            self.announce(&id);
            for listener in self.listeners() {
                listener.stopped(&id);
            }
        }
    }

    /// Let another model write the state of a task that waits for usage, and then
    /// `stop` it or let it wait on. If nothing could be written, it waits on.
    /// `done` runs once.
    pub fn summarize(
        &self,
        id: &str,
        stop: bool,
        done: impl FnOnce(Result<(), String>) + Send + 'static,
    ) {
        let refused = {
            let mut table = lock(&self.0.table);
            match table.sessions.get_mut(id) {
                Some(entry) if entry.paused && entry.wanted.is_none() => {
                    let done = Box::new(done);
                    entry.wanted = Some(Wanted { stop, done });
                    None
                }
                _ => Some(done),
            }
        };
        match refused {
            Some(done) => done(Err("the session does not wait for usage".into())),
            None => self.0.wake.notify_all(),
        }
    }

    /// Block a session whose account is gone. Its turn fails with `problem`,
    /// and its messages wait.
    pub fn sign_out(&self, id: &str, problem: &str) {
        if let Some(entry) = lock(&self.0.table).sessions.get_mut(id) {
            entry.block(Block::SignIn, problem.into());
            if let Some(signal) = &entry.running {
                let _ =
                    signal.compare_exchange(RUN, SIGNED_OUT, Ordering::AcqRel, Ordering::Acquire);
            }
        }
        self.announce(id);
    }

    /// Keep the session idle while the host composes it again. `None` if a turn
    /// is running or about to run.
    pub fn reserve(&self, id: &str) -> Option<Reservation> {
        let mut table = lock(&self.0.table);
        let entry = table.sessions.get_mut(id)?;
        if entry.running.is_some()
            || entry.reserved
            || entry.closing
            || entry.block.is_none() && entry.has_message()
        {
            return None;
        }
        entry.reserved = true;
        Some(Reservation {
            service: self.clone(),
            id: id.into(),
        })
    }

    /// Stop a session and forget it, together with the sessions it started.
    /// They stay stored. A running turn ends first, and until then the session
    /// cannot be opened again. Returns the IDs. A started session closes only
    /// with its parent, which may wait for its report.
    pub fn close_session(&self, id: &str) -> Result<Vec<String>, String> {
        {
            let table = lock(&self.0.table);
            let entry = table.sessions.get(id).ok_or("unknown session")?;
            let parent = entry.info.parent.as_ref();
            if parent.is_some_and(|parent| table.sessions.contains_key(parent)) {
                return Err("close the session that started this one".into());
            }
        }
        Ok(self.remove(id))
    }

    /// Close a session that [`Self::start`] returned but that nobody will use,
    /// for example because another one that it needs could not start.
    pub fn withdraw(&self, id: &str) {
        self.remove(id);
    }

    fn remove(&self, id: &str) -> Vec<String> {
        let ids: Vec<_> = {
            let mut table = lock(&self.0.table);
            let ids: Vec<_> = std::iter::once(id.to_owned())
                .chain(table.children(id).map(|entry| entry.info.id.clone()))
                .collect();
            for id in &ids {
                if let Some(entry) = table.sessions.get_mut(id) {
                    entry.closing = true;
                }
            }
            ids
        };
        self.stop(id);
        for id in &ids {
            self.forget(id);
        }
        ids
    }

    /// Whether the session was closed but its turn has not ended.
    pub fn is_closing(&self, id: &str) -> bool {
        let table = lock(&self.0.table);
        table.sessions.get(id).is_some_and(|entry| entry.closing)
    }

    /// Remove a closing session whose turn has ended.
    fn forget(&self, id: &str) {
        let order = lock(&self.0.announcing);
        let removed = {
            let mut table = lock(&self.0.table);
            table
                .sessions
                .extract_if(id.to_owned()..=id.to_owned(), |_, entry| {
                    entry.closing && entry.running.is_none() && !entry.paused
                })
                .next()
        };
        let Some((_, entry)) = removed else { return };
        self.0.wake.notify_all();
        let info = Info {
            state: State::Stored,
            asking: false,
            ..entry.info
        };
        for listener in self.listeners() {
            listener.changed(&info);
        }
        // Dropping the composition can run code of plugins.
        drop(order);
    }

    /// Show a session's past to a new client: the journal, and the events of the
    /// unfinished turn. Later events reach the listeners after `show` returns,
    /// so nothing is lost or repeated.
    pub fn replay<T>(
        &self,
        id: &str,
        show: impl FnOnce(&Conversation, Option<&[Timed]>) -> T,
    ) -> Option<T> {
        let (history, feed) = {
            let table = lock(&self.0.table);
            let entry = table.sessions.get(id)?;
            (entry.history.clone(), entry.feed.clone())
        };
        let live = feed.lock();
        Some(show(&history, live.as_deref()))
    }

    /// Stop everything and wait for the session threads.
    pub fn close(&self) -> Result<(), CallbackError> {
        let dropped: Vec<_> = {
            let mut table = lock(&self.0.table);
            self.0.closed.store(true, Ordering::Release);
            table.sessions.values_mut().flat_map(Entry::stop).collect()
        };
        self.0.wake.notify_all();
        for queued in dropped {
            settle(queued, &TurnResult::ended(Outcome::Cancelled));
        }
        let threads = std::mem::take(&mut *lock(&self.0.threads));
        let mut panicked = false;
        for thread in threads {
            panicked |= thread.join().is_err();
        }
        if panicked {
            return Err(io::Error::other("a session thread panicked").into());
        }
        Ok(())
    }

    pub fn is_closed(&self) -> bool {
        self.0.closed.load(Ordering::Acquire)
    }

    /// Runs under the session's feed lock.
    fn observe(&self, id: &str, event: &Event) {
        if let Event::Report(report) = event
            && let Some(tokens) = tokens(report)
        {
            let mut table = lock(&self.0.table);
            let mut parent = None;
            if let Some(entry) = table.sessions.get_mut(id) {
                entry.info.tokens = entry.info.tokens.saturating_add(tokens);
                parent = entry.info.parent.clone();
            }
            if let Some(parent) = parent
                && table.spent(&parent).is_some()
            {
                for entry in table.children(&parent).filter(|entry| !entry.by_user) {
                    if let Some(signal) = &entry.running {
                        let _ = signal.compare_exchange(
                            RUN,
                            OVER_BUDGET,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        );
                    }
                }
            }
        }
        for listener in self.listeners() {
            listener.event(id, event);
        }
    }

    /// The messages of the next turn: every waiting message from other
    /// sessions, up to the first one from the user. Quiet messages join it.
    /// `None` once the session with this feed is closed.
    fn next_turn(&self, id: &str, feed: &Arc<Feed>) -> Option<(Vec<Queued>, Arc<AtomicU8>)> {
        let mut table = lock(&self.0.table);
        loop {
            if self.0.closed.load(Ordering::Acquire) {
                return None;
            }
            // The ID may belong to a session that was opened again.
            let entry = table.sessions.get(id)?;
            if entry.closing || !Arc::ptr_eq(&entry.feed, feed) {
                return None;
            }
            if table.ready(id) {
                break;
            }
            table = self
                .0
                .wake
                .wait(table)
                .unwrap_or_else(PoisonError::into_inner);
        }
        let entry = table.sessions.get_mut(id)?;
        let mut batch: Vec<Queued> = Vec::new();
        while let Some(queued) = entry.queue.pop_front() {
            let user = queued.message.origin == Origin::User;
            if user && batch.iter().any(|queued| queued.message.wake) {
                entry.queue.push_front(queued);
                break;
            }
            batch.push(queued);
            if user {
                break;
            }
        }
        entry.by_user = batch.iter().any(|q| q.message.origin == Origin::User);
        entry.turns += usize::from(!entry.by_user);
        let signal = Arc::new(AtomicU8::new(RUN));
        entry.running = Some(signal.clone());
        entry.info.problem = None;
        Some((batch, signal))
    }

    /// Let the plugins act on a finished turn before the next one starts.
    fn finished(
        &self,
        id: &str,
        batch: &[Queued],
        result: &TurnResult,
        cancelled: &dyn Fn() -> bool,
    ) {
        let session = lock(&self.0.table)
            .sessions
            .get(id)
            .map(|entry| (entry.info(), entry.history.clone()));
        let (Some(setup), Some((session, history))) = (self.setup(), session) else {
            return;
        };
        let context = Context {
            service: self,
            session: &session,
            history: &history,
        };
        let from_user: Vec<_> = batch
            .iter()
            .filter(|queued| queued.message.origin == Origin::User)
            .map(|queued| &*queued.message.prompt.text)
            .collect();
        let turn = Finished {
            from_user: (!from_user.is_empty()).then(|| from_user.join(SEPARATOR)),
            result,
            cancelled,
        };
        for plugin in &setup.plugins {
            plugin.finished(&context, &turn);
        }
    }

    fn asking(&self, id: &str, asking: bool) {
        if let Some(entry) = lock(&self.0.table).sessions.get_mut(id) {
            entry.info.asking = asking;
        }
        self.announce(id);
    }

    /// Say why a turn was stopped if it was not the user who did it.
    fn explain_stop(&self, id: &str, signal: &AtomicU8, mut result: TurnResult) -> TurnResult {
        if result.outcome != Outcome::Cancelled {
            return result;
        }
        let problem = match signal.load(Ordering::Acquire) {
            OVER_BUDGET => self
                .limits()
                .and_then(|limits| limits.tokens)
                .map(|limit| Problem::new(ProblemKind::Limit, budget_reached(limit))),
            SIGNED_OUT => self.info(id).and_then(|info| {
                let kind = ProblemKind::Model(Some(Need::SignIn));
                Some(Problem::new(kind, info.problem?))
            }),
            _ => None,
        };
        if let Some(problem) = problem {
            result.outcome = Outcome::Failed(problem);
        }
        result
    }

    /// After a usage limit, find a model that can go on, or wait until there is
    /// one. `true`: run the same messages again.
    fn goes_on(
        &self,
        id: &str,
        turn: &[Message],
        feed: &Feed,
        signal: &Arc<AtomicU8>,
        result: &mut TurnResult,
        trial: &mut Trial,
    ) -> bool {
        let Outcome::Failed(problem) = &result.outcome else {
            return false;
        };
        match problem.kind {
            ProblemKind::Model(Some(Need::Allowance)) => {}
            // The user did not choose this model for the turn, so it is no
            // reason to end it.
            ProblemKind::Model(Some(_)) if trial.moved => {}
            _ => return false,
        }
        let (Some(setup), Some(mut session)) = (self.setup(), self.info(id)) else {
            return false;
        };
        trial.refused.extend(session.selection.clone());
        if !trial.moved || trial.limited.is_none() {
            trial.limited = Some((session.model.clone(), problem.message.clone()));
        }
        let (model, problem) = trial.limited.clone().expect("set above");
        let limited = |next, repeated| {
            Event::Limited(Limited {
                model: model.clone(),
                problem: problem.clone(),
                next,
                repeated,
            })
        };
        while signal.load(Ordering::Acquire) == RUN {
            let (until, maybe_sooner) = match setup.factory.route(&session, &trial.refused) {
                None => return false,
                Some(Route::Same) if trial.refused.is_empty() => return true,
                Some(Route::Same) => (None, true),
                Some(Route::Other(composed)) => {
                    let (agent, info) = *composed;
                    let next = Next::Model(info.model.clone());
                    self.go_on_with(id, agent, info, model.clone());
                    feed.note(limited(next, false));
                    self.announce(id);
                    trial.moved = true;
                    return true;
                }
                Some(Route::Wait {
                    until,
                    maybe_sooner,
                }) => (until, maybe_sooner),
            };
            feed.note(limited(Next::Wait, trial.waits > 0));
            let minutes = WAIT_MINUTES[trial.waits.min(WAIT_MINUTES.len() - 1)];
            trial.waits += 1;
            let guess = now() + minutes * 60_000;
            let at = match until {
                Some(until) if maybe_sooner => until.min(guess),
                Some(until) => until,
                None => guess,
            };
            trial.refused.clear();
            trial.moved = false;
            match self.pause(id, turn, feed, signal, &problem, at) {
                Resume::Stopped => break,
                Resume::Unblocked => return true,
                Resume::Time => {}
            }
            let Some(info) = self.info(id) else { break };
            session = info;
        }
        signal.store(CANCEL, Ordering::Release);
        result.outcome = Outcome::Cancelled;
        false
    }

    /// Write the state of a waiting task, and stop it if the user wants that.
    fn write_state(
        &self,
        id: &str,
        turn: &[Message],
        feed: &Feed,
        wanted: Wanted,
        cancelled: &dyn Fn() -> bool,
    ) {
        let written = (|| {
            let (history, unread) = {
                let table = lock(&self.0.table);
                let entry = table.sessions.get(id).ok_or("unknown session")?;
                let unread = entry.queue.iter().map(|queued| queued.message.clone());
                (entry.history.clone(), unread.collect::<Vec<_>>())
            };
            let request = summary::request(&history, turn, &unread, &self.children(id));
            let setup = self.setup().ok_or("this program cannot start sessions")?;
            let (model, text) = setup.factory.summarize(&request, cancelled)?;
            if cancelled() {
                return Err("the session was stopped".into());
            }
            if wanted.stop {
                // The turn has no other answer. Without a place in the journal
                // the user can still read this one now.
                let answer = format!("State until now, written by {model}:\n\n{text}");
                let _ = history.answer(Message::join(turn), Message::parts(turn), answer);
            }
            feed.note(Event::Summary { model, text });
            Ok(())
        })();
        if written.is_ok() && wanted.stop {
            self.stop(id);
        }
        (wanted.done)(written);
    }

    /// Give the running session a composition with another model.
    fn go_on_with(&self, id: &str, agent: Agent, info: Info, limited: Option<String>) {
        if let Some(entry) = lock(&self.0.table).sessions.get_mut(id) {
            // Back to the model that the user chose.
            let back = entry.info.instead_of == info.model;
            entry.info.instead_of = limited.filter(|_| !back);
            entry.adopt(agent, info);
        }
    }

    /// Let the turn wait at a usage limit. Until then the user can switch the
    /// model, send a message to try again at once, or stop it.
    fn pause(
        &self,
        id: &str,
        turn: &[Message],
        feed: &Feed,
        signal: &Arc<AtomicU8>,
        problem: &str,
        at: u64,
    ) -> Resume {
        let mut table = lock(&self.0.table);
        let Some(entry) = table.sessions.get_mut(id) else {
            return Resume::Stopped;
        };
        if signal.load(Ordering::Acquire) != RUN {
            return Resume::Stopped;
        }
        let stops = entry.stops;
        entry.running = None;
        entry.paused = true;
        entry.block(Block::UsageLimit, problem.into());
        entry.info.retry_at = Some(at);
        drop(table);
        self.0.wake.notify_all();
        self.announce(id);
        let mut table = lock(&self.0.table);
        let ended = |entry: Option<&Entry>| {
            let closed = self.0.closed.load(Ordering::Acquire);
            closed || entry.is_none_or(|entry| entry.closing || entry.stops != stops)
        };
        let resume = loop {
            let Some(entry) = table
                .sessions
                .get_mut(id)
                .filter(|entry| !ended(Some(entry)))
            else {
                break Resume::Stopped;
            };
            if let Some(wanted) = entry.wanted.take() {
                drop(table);
                let cancelled = || ended(lock(&self.0.table).sessions.get(id));
                self.write_state(id, turn, feed, wanted, &cancelled);
                table = lock(&self.0.table);
                continue;
            }
            let left = at.saturating_sub(now());
            match entry.block {
                _ if entry.reserved => {}
                None => break Resume::Unblocked,
                Some(Block::UsageLimit) if left == 0 => break Resume::Time,
                Some(_) => {}
            }
            // A sign-in may take longer than the wait.
            let nap = match left {
                0 => CLOCK,
                left => CLOCK.min(Duration::from_millis(left)),
            };
            table = self
                .0
                .wake
                .wait_timeout(table, nap)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        };
        let mut unwanted = None;
        if let Some(entry) = table.sessions.get_mut(id) {
            if entry.block == Some(Block::UsageLimit) {
                entry.unblock();
            }
            entry.paused = false;
            entry.running = Some(signal.clone());
            unwanted = entry.wanted.take();
        }
        drop(table);
        if let Some(wanted) = unwanted {
            (wanted.done)(Err("the session does not wait any more".into()));
        }
        self.announce(id);
        resume
    }

    fn drive(&self, id: &str, feed: &Arc<Feed>, mut worker: JobWorker) {
        while let Some((batch, signal)) = self.next_turn(id, feed) {
            self.announce(id);
            let agent = lock(&self.0.table).sessions[id].agent.clone();
            let messages: Vec<_> = batch.iter().map(|q| q.message.clone()).collect();
            let cancelled = || signal.load(Ordering::Acquire) != RUN;
            let mut ask = |question: &Question| {
                self.asking(id, true);
                let answer = self
                    .listeners()
                    .iter()
                    .find_map(|listener| listener.ask(id, question, &cancelled));
                self.asking(id, false);
                answer.unwrap_or(Answer::Deny)
            };
            let mut trial = Trial::default();
            let result = loop {
                let again = trial.limited.is_some();
                let mut result = lock(&agent).attempt(
                    messages.clone(),
                    again,
                    &mut worker,
                    feed,
                    &cancelled,
                    &mut ask,
                );
                if !self.goes_on(id, &messages, feed, &signal, &mut result, &mut trial) {
                    break self.explain_stop(id, &signal, result);
                }
            };
            feed.end(&result);
            self.finished(id, &batch, &result, &cancelled);
            let review = match result.outcome {
                Outcome::Complete => None,
                _ => lock(&agent).needs_review(),
            };
            if let Some(entry) = lock(&self.0.table).sessions.get_mut(id) {
                entry.running = None;
                entry.info.last = Some(match &result.outcome {
                    Outcome::Complete => Last::Complete,
                    Outcome::Cancelled => Last::Stopped,
                    Outcome::Failed(_) => Last::Failed,
                });
                // The account may have been signed out during the turn.
                if entry.block.is_none() {
                    if let Outcome::Failed(problem) = &result.outcome {
                        entry.info.problem = Some(problem.message.clone());
                        entry.block = Block::after(problem);
                    }
                    if let Some(problem) = review {
                        entry.block(Block::Review, problem);
                    }
                }
            }
            self.0.wake.notify_all();
            self.announce(id);
            self.forget(id);
            for queued in batch {
                settle(queued, &result);
            }
        }
    }
}

fn settle(queued: Queued, result: &TurnResult) {
    if let Some(done) = queued.done {
        done(result.clone());
    }
}

fn budget_reached(limit: u64) -> String {
    format!("limit of {limit} tokens reached")
}
