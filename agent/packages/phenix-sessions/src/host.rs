//! What `run` lends a front end that opens its own sessions.
use crate::{Agent, Consent, Info};
use phenix_kernel::CallbackError;
use serde_json::Value;
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use zeroize::Zeroizing;

/// Whether a session is new or stored under this ID already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionAction {
    Create,
    Load,
}

/// Finds the identity of the workspace at a path that the user's client named.
pub type Workspace<'a> = &'a dyn Fn(&Path) -> Result<String, CallbackError>;
/// Composes the session with this ID in a workspace identity.
pub type Compose<'a> = &'a mut dyn FnMut(SessionAction, &str, &str) -> Result<Agent, CallbackError>;

/// How sessions get their model and tools.
pub enum Source<'a> {
    /// `run` selected both already.
    Preselected {
        workspace: Workspace<'a>,
        compose: Compose<'a>,
    },
    /// The user selects them for each session within the grants of `run`.
    Managed(SharedManagement),
}

/// Management calls take turns with sessions that start others.
pub type SharedManagement = Arc<Mutex<dyn Management + Send>>;

/// Why the host does not carry out a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    /// The request names something that is invalid or not allowed.
    Invalid,
    /// The host does not offer this operation.
    Unsupported,
}

/// A refused request. `data` may be shown to the user.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub kind: RefusalKind,
    pub data: Value,
}

impl Refusal {
    pub fn invalid(data: impl Into<Value>) -> Self {
        Self {
            kind: RefusalKind::Invalid,
            data: data.into(),
        }
    }

    pub fn unsupported() -> Self {
        Self {
            kind: RefusalKind::Unsupported,
            data: Value::Null,
        }
    }
}

/// Exact selector, not proof of authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountSelector {
    pub provider_id: String,
    pub connection_id: String,
    pub profile_id: String,
}

impl AccountSelector {
    pub fn valid(&self) -> bool {
        [&self.provider_id, &self.connection_id, &self.profile_id]
            .into_iter()
            .all(|id| {
                !id.is_empty()
                    && id.len() <= 64
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
            })
    }
}

/// What a session draws from, to compare and to ask about. It is no authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub provider_id: String,
    pub connection_id: String,
    /// `None` if the connection needs no sign-in in Phenix.
    pub profile_id: Option<String>,
}

impl Account {
    pub fn valid(&self) -> bool {
        AccountSelector {
            provider_id: self.provider_id.clone(),
            connection_id: self.connection_id.clone(),
            profile_id: self.profile_id.clone().unwrap_or_else(|| "none".into()),
        }
        .valid()
    }
}

/// A composed session and its description.
pub type Composed = (Agent, Info);
/// Stored sessions with their titles, and the cursor of the next page.
pub type StoredSessions = (Vec<(Info, String)>, Option<String>);
/// A prepared provider request. It runs apart from the host, so that a slow
/// provider does not hold up other management requests.
pub type UsageQuery = Box<dyn FnOnce() -> Result<Value, Refusal> + Send>;

/// A host implements only operations it explicitly authorizes.
/// Responses and errors must never expose credentials or provider bodies.
pub trait Management {
    fn providers(&mut self) -> Result<Value, Refusal>;
    fn capabilities(&mut self) -> Result<Value, Refusal>;
    fn status(&mut self, provider: &str, connection: &str) -> Result<Value, Refusal>;
    /// Ask the user to open where the credential of this account is kept.
    fn unlock(&mut self, _account: &AccountSelector) -> Result<(), Refusal> {
        Err(Refusal::unsupported())
    }
    fn auth_begin(
        &mut self,
        _provider: &str,
        _connection: &str,
        _method_id: &str,
    ) -> Result<Value, Refusal> {
        Err(Refusal::unsupported())
    }
    fn auth_poll(
        &mut self,
        _provider: &str,
        _connection: &str,
        _attempt_id: &str,
    ) -> Result<Value, Refusal> {
        Err(Refusal::unsupported())
    }
    fn auth_cancel(
        &mut self,
        _provider: &str,
        _connection: &str,
        _attempt_id: &str,
    ) -> Result<Value, Refusal> {
        Err(Refusal::unsupported())
    }
    fn models(
        &mut self,
        _account: AccountSelector,
        _cursor: Option<&str>,
        _limit: usize,
    ) -> Result<Value, Refusal> {
        Err(Refusal::unsupported())
    }
    fn import(
        &mut self,
        account: AccountSelector,
        secret: Zeroizing<String>,
    ) -> Result<Value, Refusal>;
    fn revoke(&mut self, account: AccountSelector) -> Result<Value, Refusal>;

    fn can_create_sessions(&self) -> bool {
        false
    }

    /// Named anonymous routes are distinct from verified accounts.
    fn anonymous_models(&self) -> Vec<Value> {
        Vec::new()
    }

    /// What such a connection offers now, if the launcher granted all of it.
    /// With `name`, first ask the provider about this model, which it does not
    /// list, and keep it in the catalog from then on.
    fn anonymous_catalog(
        &mut self,
        _provider: &str,
        _connection: &str,
        _name: Option<&str>,
    ) -> Result<Value, Refusal> {
        Err(Refusal::unsupported())
    }

    /// What chats need to read ordinary files of the project, if they can.
    fn project_reads(&self) -> Option<Consent> {
        None
    }

    /// Whether sessions can start others that the client may open.
    fn can_start_sessions(&self) -> bool {
        false
    }

    fn can_list_sessions(&self) -> bool {
        false
    }

    /// List local metadata only. Every load must still check authorization.
    fn list_sessions(&self, _cwd: &Path, _cursor: Option<&str>) -> Result<StoredSessions, Refusal> {
        Err(Refusal::unsupported())
    }

    /// Revalidate the durable binding even when this session is already live.
    fn load_session(&mut self, _id: &str, _cwd: &Path) -> Result<Composed, Refusal> {
        Err(Refusal::unsupported())
    }

    /// The session was closed. Withdraw the authority of its composition. Its
    /// journal stays, so it can be loaded again.
    fn session_closed(&mut self, _id: &str) {}

    fn can_report_usage(&self) -> bool {
        false
    }

    /// Prepare a usage report for an account. It needs no session.
    fn usage(&self, _account: &Account) -> Result<UsageQuery, Refusal> {
        Err(Refusal::unsupported())
    }

    fn can_switch_models(&self) -> bool {
        false
    }

    /// Continue a session with another explicitly selected model. The host
    /// validates the selection as for a new session and rebinds the journal.
    /// The new provider receives the earlier conversation.
    fn switch_session(
        &mut self,
        _id: &str,
        _cwd: &Path,
        _selection: Value,
    ) -> Result<Composed, Refusal> {
        Err(Refusal::unsupported())
    }

    /// A managed session is composed only after the host validates an
    /// explicit selection. The wire metadata is a selector, not authority.
    fn create_session(
        &mut self,
        _id: &str,
        _cwd: &Path,
        _selection: Value,
    ) -> Result<Composed, Refusal> {
        Err(Refusal::unsupported())
    }
}
