//! Conversations that run side by side in one process, below every front end.
//!
//! A [`Service`] owns the open sessions. Each has its own thread, model,
//! journal and message queue, so a message to a busy session waits for its
//! turn. A front end and a plugin use the same calls: they send messages, cancel
//! turns and listen. A session may start others and becomes their parent.
//!
//! A [`SessionPlugin`] adds tools and instructions to sessions. Plugins reach
//! the service only through it, so removing the plugin removes the feature.
mod approval;
mod frontend;
mod host;
mod permissions;
mod plugin;
mod service;
mod summary;
mod tools;
mod turn;

pub use approval::{Answer, Consent, Question, ToolApproval};
pub use frontend::{Frontend, Run, frontends};
pub use host::{
    Account, AccountSelector, Compose, Composed, Management, Refusal, RefusalKind, SessionAction,
    SharedManagement, Source, StoredSessions, UsageQuery, Workspace,
};
pub use permissions::{Access, Permissions, Sandboxes};
pub use plugin::{Context, Finished, Parts, SessionExtension, SessionPlugin, plugins};
pub use service::{
    Block, Factory, Files, Info, Last, Limits, Listener, Message, ModelInfo, NewSession, Origin,
    Project, Reservation, Route, Service, Setup, State,
};
pub use tools::{Directory, FileAccess, FileTools, Grants, ToolGrant, ToolOptions};
pub use turn::{
    Agent, Event, Feed, Limited, Next, Outcome, Problem, ProblemKind, Stats, Timed, TurnResult, now,
};
