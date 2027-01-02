//! Native account grants for the management host. A selector supplied
//! by the peer never creates a grant or chooses a secret storage path.
use crate::{
    ChatModel,
    binding::{self, Access, Binding, Model, ProjectAccess, Started, StartedFiles},
    chat_kernel, credentials, open_history, project, providers,
    routing::{Classes, Entry, Left, Reports, wait},
    session_database,
};
use credentials::AccountStore;
use phenix_agent::{
    frontend::TurnLimits,
    harness::{Composition, Environment},
};
use phenix_agent::{local::grant::open_grant, model::status::ProviderStatus};
use phenix_credentials::{IssuerProblem, SecretError, SecretSource, SecretStore};
use phenix_launcher::Plugins;
use phenix_provider::{
    AccountId, AccountIdentity, CredentialVerification, Limits, ProviderFactory, ProviderInstance,
    sign_in::{AccountSession, PendingSignIn, Progress, SignIn},
    valid_effort,
};
use phenix_sessions::{
    Account, AccountSelector, Agent, Composed, Consent, Factory, FileAccess, FileTools, Info,
    Management, Message, ModelInfo, NewSession, Parts, Project, Refusal, Route, Service,
    SessionAction, StoredSessions, UsageQuery,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    error::Error,
    fs, io,
    sync::{Arc, Mutex, MutexGuard, Weak},
};
use uuid::Uuid;
use zeroize::Zeroizing;

/// Holds the worktrees of started sessions, below the session root.
pub const WORKTREES: &str = "worktrees";

type LaunchError = Box<dyn Error + Send + Sync>;
type Granted<T> = Result<T, Refusal>;

struct Grant {
    selector: AccountSelector,
    identity: AccountIdentity,
    factory: ProviderFactory,
    slot: Arc<dyn SecretStore>,
    /// Owns the slot's content instead of a key.
    session: Option<Arc<dyn AccountSession>>,
}

const KEY_METHOD: &str = "api-key";

impl Grant {
    fn sign_in(&self) -> Option<&SignIn> {
        self.factory.sign_in()
    }

    /// How this account can be enrolled, the shortest way first.
    fn methods(&self) -> Vec<Value> {
        let browser = self.sign_in().map(|sign_in| {
            json!({"id": sign_in.id(), "label": sign_in.label(),
                "kind": "OAuthAuthorizationCode"})
        });
        let key = self
            .session
            .is_none()
            .then(|| json!({"id": KEY_METHOD, "label": "API key", "kind": "ApiKey"}));
        browser.into_iter().chain(key).collect()
    }

    /// The kind of credential in the slot. A sign-in that issues a key leaves
    /// an ordinary one.
    fn method(&self) -> &str {
        match (&self.session, self.sign_in()) {
            (Some(_), Some(sign_in)) => sign_in.id(),
            _ => KEY_METHOD,
        }
    }
}

struct Attempt {
    id: String,
    selector: AccountSelector,
    /// `None` after something else changed the account. The client learns that
    /// when it polls.
    pending: Option<Box<dyn PendingSignIn>>,
}

struct Catalog {
    revision: u64,
    models: Vec<Value>,
    source: Arc<PinnedSecret>,
}

/// Where sessions live and what those started by another session may use.
pub struct Sessions {
    pub root: PathBuf,
    pub limits: TurnLimits,
    pub service: Service,
    pub project: Option<Project>,
    /// The models that may stand in for each other.
    pub classes: Option<Classes>,
}

pub struct Host {
    plugins: Plugins,
    grants: Vec<Grant>,
    /// At most one pending per account.
    attempts: Vec<Attempt>,
    limits: Limits,
    revision: u64,
    catalogs: BTreeMap<String, Catalog>,
    sessions: Option<Sessions>,
    project: Option<project::ProjectDirectory>,
    anonymous: Vec<Model>,
    /// Levels of effort of anonymous models, by name, as far as a catalog told them.
    efforts: BTreeMap<String, Vec<String>>,
    /// Connections whose models were listed, so that their efforts are known.
    listed: BTreeSet<(String, String)>,
    /// Anonymous connections of which every model is granted.
    open: Vec<Model>,
    instances: BTreeMap<String, ProviderInstance>,
    /// The locks of the open sessions. Their compositions own them.
    leases: BTreeMap<String, Weak<fs::File>>,
}

// Save the random enrollment ID and key together in the same
// credential slot. Only the ID goes in the journal. A new enrollment, even
// of the same bytes, must never authorize an earlier conversation.
fn save_enrollment(slot: &dyn SecretStore, key: Zeroizing<String>) -> Result<(), SecretError> {
    slot.save(Zeroizing::new(format!(
        "{}\n{}",
        Uuid::new_v4(),
        key.as_str()
    )))
}

struct PinnedSecret {
    source: Arc<dyn SecretSource>,
    enrollment: Uuid,
    expected: Option<Zeroizing<String>>,
}

impl PinnedSecret {
    fn new(slot: Arc<dyn SecretStore>) -> Result<Self, SecretError> {
        let expected = slot.load()?;
        let (id, key) = expected.split_once('\n').ok_or(SecretError::Unavailable)?;
        let enrollment = Uuid::parse_str(id).map_err(|_| SecretError::Unavailable)?;
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(SecretError::Unavailable);
        }
        Ok(Self {
            source: slot,
            enrollment,
            expected: Some(expected),
        })
    }
}

impl SecretSource for PinnedSecret {
    fn load(&self) -> Result<Zeroizing<String>, SecretError> {
        let current = self.source.load()?;
        let Some(expected) = &self.expected else {
            return Ok(current);
        };
        if current.as_str() != expected.as_str() {
            return Err(SecretError::Unavailable);
        }
        let (_, key) = current.split_once('\n').ok_or(SecretError::Unavailable)?;
        Ok(Zeroizing::new(key.to_owned()))
    }
}

fn anonymous_grant(plugins: Plugins, spec: &str) -> Result<Model, LaunchError> {
    let parts: Vec<_> = spec.splitn(4, '/').collect();
    let [provider, connection, protocol, model] = parts.as_slice() else {
        return Err(io::Error::other("expected PROVIDER/CONNECTION/PROTOCOL/MODEL").into());
    };
    let factory = providers::select(plugins, provider, connection)
        .ok_or_else(|| io::Error::other("unknown anonymous connection"))?;
    if factory.requires_credential()
        || !factory.protocol_ids().any(|id| id == *protocol)
        || model.is_empty()
        || model.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(io::Error::other("invalid anonymous model grant").into());
    }
    Ok(Model {
        provider_id: (*provider).into(),
        connection_id: (*connection).into(),
        protocol_id: (*protocol).into(),
        model_id: (*model).into(),
    })
}

/// Stands for every model of a connection in a launcher's grant.
const EVERY_MODEL: &str = "*";

fn anonymous_offer(model: &Model) -> Value {
    json!({
        "anonymous": true, "provider_id": model.provider_id,
        "connection_id": model.connection_id, "protocol_id": model.protocol_id,
        "model_id": model.model_id,
    })
}

// The ACP client distinguishes removal from local storage and
// confirmation by the issuer. Never report a remote sign-out on failure.
fn sign_out_result(confirmed: bool) -> Granted<Value> {
    if confirmed {
        Ok(json!({"ok":true}))
    } else {
        Err(Refusal::invalid(json!({
            "format":"phenix.provider.error.v1","code":"RemoteRevocationUnconfirmed",
        })))
    }
}

#[test]
fn unconfirmed_remote_sign_out_is_an_explicit_warning() {
    assert_eq!(sign_out_result(true).unwrap()["ok"], true);
    let refusal = sign_out_result(false).unwrap_err();
    assert_eq!(refusal.data["code"], "RemoteRevocationUnconfirmed");
}

#[test]
fn account_problems_name_a_category_without_provider_text() {
    use phenix_graph::Failure;
    use phenix_provider_sse::Error as Transport;
    let data = |failure: Failure| provider_problem(&failure).data;
    let transport = |error: Transport<std::convert::Infallible>| {
        data(Failure::external(format!("OpenAI {error}"), error))
    };
    let refused = transport(Transport::Status(403));
    assert_eq!(
        (&refused["reason"], &refused["status"]),
        (&json!("HttpStatus"), &json!(403))
    );
    assert_eq!(transport(Transport::Unavailable)["reason"], "Network");
    let other = data(Failure::application_message("secret detail"));
    assert_eq!(other["reason"], "Response");
    assert!(!other.to_string().contains("secret"));
    let stored = |error| credential_problem(error).data["reason"].clone();
    assert_eq!(stored(SecretError::Unavailable), "CredentialStore");
    assert_eq!(stored(SecretError::Locked), "Locked");
}

#[test]
fn an_account_that_cannot_be_checked_is_not_signed_out() {
    let state = |refusal: Refusal| unusable(&refusal.data, false);
    assert_eq!(state(sign_in_required()), "SignedOut");
    assert_eq!(state(rejected()), "Rejected");
    assert_eq!(unusable(&rejected().data, true), "SigningIn");
    for (refusal, reason) in [
        (unavailable_because("Network", None), "Network"),
        (
            credential_problem(SecretError::Unavailable),
            "CredentialStore",
        ),
        (unavailable(), "Response"),
    ] {
        let expected = json!({"NotChecked": {"reason": reason}});
        assert_eq!(unusable(&refusal.data, true), expected);
    }
}

/// Unknown values are null. `reported` tells an account without limits from a
/// provider that does not report usage.
fn usage_report(status: Option<ProviderStatus>) -> Value {
    let Some(status) = status else {
        return json!({"reported": false, "observed_at": null, "windows": []});
    };
    let windows: Vec<_> = status
        .windows
        .iter()
        .map(|window| {
            json!({
                "id": window.id, "label": window.label, "scope": window.scope,
                "model": window.model, "unit": window.unit, "limit": window.limit,
                "remaining": window.remaining, "resets_at": window.resets_at,
            })
        })
        .collect();
    json!({"reported": true, "observed_at": status.observed_at, "windows": windows})
}

fn denied() -> Refusal {
    Refusal::invalid("account not authorized by launcher")
}

/// Another process has the session open.
fn in_use() -> Refusal {
    Refusal::invalid(json!({"format": "phenix.session.error.v1", "code": "InUse"}))
}

fn unavailable() -> Refusal {
    Refusal::invalid(json!({
        "format": "phenix.provider.error.v1", "code": "Unavailable",
    }))
}

fn sign_in_required() -> Refusal {
    Refusal::invalid(json!({
        "format": "phenix.provider.error.v1", "code": "AuthenticationRequired",
    }))
}

/// The provider refuses the stored credential.
fn rejected() -> Refusal {
    Refusal::invalid(json!({
        "format": "phenix.provider.error.v1", "code": "AuthenticationRequired",
        "reason": "Rejected",
    }))
}

/// `reason` names a fixed category that a client can explain. Provider
/// responses and credentials never appear here.
fn unavailable_because(reason: &str, status: Option<u32>) -> Refusal {
    let mut data = json!({
        "format": "phenix.provider.error.v1", "code": "Unavailable", "reason": reason,
    });
    if let Some(status) = status {
        data["status"] = json!(status);
    }
    Refusal::invalid(data)
}

/// The state of an account with this problem.
fn unusable(problem: &Value, signing_in: bool) -> Value {
    if problem["code"] != "AuthenticationRequired" {
        let reason = problem["reason"].as_str().unwrap_or("Response");
        json!({"NotChecked": {"reason": reason}})
    } else if signing_in {
        json!("SigningIn")
    } else if problem["reason"] == "Rejected" {
        json!("Rejected")
    } else {
        json!("SignedOut")
    }
}

fn credential_problem(error: SecretError) -> Refusal {
    match error {
        SecretError::OAuthExchangeFailed => unavailable_because("TokenRefresh", None),
        SecretError::Issuer(IssuerProblem::Unreachable) => unavailable_because("Network", None),
        SecretError::Issuer(IssuerProblem::Status(status)) => {
            unavailable_because("HttpStatus", Some(status.into()))
        }
        SecretError::Issuer(IssuerProblem::Answer(part)) => {
            let mut refusal = unavailable_because("Response", None);
            refusal.data["part"] = json!(part);
            refusal
        }
        SecretError::Locked => unavailable_because("Locked", None),
        _ => unavailable_because("CredentialStore", None),
    }
}

/// What the user can do about a sign-in that did not end with a saved account.
fn sign_in_failure(label: &str, problem: &Value) -> String {
    if problem["reason"] == "CredentialStore" || problem["reason"] == "Locked" {
        return format!(
            "You signed in to {label}, but the sign-in could not be saved. \
             Unlock your keyring, then sign in again."
        );
    }
    match problem["reason"].as_str() {
        Some("Network") => format!(
            "Phenix could not reach {label} to complete the sign-in. \
             Check the connection, then sign in again."
        ),
        Some("HttpStatus") => format!(
            "{label} could not complete the sign-in (HTTP {}). Try again later.",
            problem["status"]
        ),
        Some("Response") => format!(
            "Phenix could not verify the sign-in to {label}: {}.",
            problem["part"].as_str().unwrap_or("unknown answer")
        ),
        _ => format!("{label} did not complete the sign-in. Sign in again."),
    }
}

/// Explain a failed account request to the provider, or a failed key import.
fn provider_problem(mut error: &(dyn Error + 'static)) -> Refusal {
    use phenix_provider_sse::Error as Transport;
    loop {
        if let Some(secret) = error.downcast_ref::<SecretError>() {
            return credential_problem(*secret);
        }
        if let Some(transport) = error.downcast_ref::<Transport<std::convert::Infallible>>() {
            return match transport {
                Transport::Status(status) => unavailable_because("HttpStatus", Some(*status)),
                Transport::Unavailable | Transport::Transfer | Transport::PartialTimeout => {
                    unavailable_because("Network", None)
                }
                _ => unavailable_because("Response", None),
            };
        }
        match error.source() {
            Some(source) => error = source,
            None => return unavailable_because("Response", None),
        }
    }
}

/// Persist non-secret UUID metadata under the registry's own lock; secrets belong
/// in the granted credential store.
#[cfg(unix)]
pub fn provision_accounts(
    plugins: Plugins,
    root: &Path,
    specs: &[String],
) -> Result<Vec<String>, LaunchError> {
    use std::{
        fs::{DirBuilder, OpenOptions},
        io::{Read, Write},
        os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    };

    let directory = root.join(".accounts");
    match DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    let metadata = fs::symlink_metadata(&directory)?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::other("account registry must be private").into());
    }
    // Another launcher may be creating the same accounts.
    let registry = fs::File::open(&directory)?;
    registry.lock()?;
    let mut accounts = Vec::new();
    let mut seen = HashSet::new();
    for spec in specs {
        let (provider, connection) = spec
            .split_once('/')
            .ok_or_else(|| io::Error::other("expected PROVIDER/CONNECTION"))?;
        let selector = AccountSelector {
            provider_id: provider.into(),
            connection_id: connection.into(),
            profile_id: "provision".into(),
        };
        if !selector.valid() || !seen.insert(spec) {
            return Err(io::Error::other("invalid or duplicate provider grant").into());
        }
        let factory = providers::select(plugins, provider, connection)
            .ok_or_else(|| io::Error::other("unknown provider connection"))?;
        if !factory.requires_credential() || !factory.supports_credential_verification() {
            return Err(io::Error::other("provider has no verified credential enrollment").into());
        }
        let path = directory.join(format!("{provider}.{connection}.uuid"));
        let id = match fs::symlink_metadata(&path) {
            Ok(metadata) => {
                if !metadata.is_file()
                    || metadata.permissions().mode() & 0o077 != 0
                    || metadata.len() != 36
                {
                    return Err(io::Error::other("invalid account registry entry").into());
                }
                let mut value = String::new();
                fs::File::open(&path)?.take(37).read_to_string(&mut value)?;
                let id = AccountId::parse(&value)?;
                if value != id.as_uuid().to_string() {
                    return Err(io::Error::other("invalid account registry identity").into());
                }
                id
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let id = AccountId::generate();
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path)?;
                file.write_all(id.as_uuid().to_string().as_bytes())?;
                file.sync_all()?;
                id
            }
            Err(error) => return Err(error.into()),
        };
        accounts.push(format!("{provider}/{connection}/{}=Personal", id.as_uuid()));
    }
    Ok(accounts)
}

#[cfg(not(unix))]
pub fn provision_accounts(
    plugins: Plugins,
    _: &Path,
    _: &[String],
) -> Result<Vec<String>, LaunchError> {
    Err(io::Error::other("private account registry requires Unix").into())
}

impl Host {
    /// Each grant names an exact UUID chosen by the trusted launcher.
    /// Slot names are host-derived, not client-controlled.
    pub fn new(
        plugins: Plugins,
        store: Option<&AccountStore>,
        specs: &[String],
        anonymous_specs: &[String],
        limits: Limits,
    ) -> Result<Self, LaunchError> {
        if specs.is_empty() && anonymous_specs.is_empty() {
            return Err(io::Error::other(
                "managed sessions require an account or anonymous model grant",
            )
            .into());
        }
        let (mut anonymous, mut open) = (Vec::new(), Vec::new());
        for spec in anonymous_specs {
            let model = anonymous_grant(plugins, spec)?;
            let granted = if model.model_id == EVERY_MODEL {
                &mut open
            } else {
                &mut anonymous
            };
            if granted.contains(&model) {
                return Err(io::Error::other("duplicate anonymous model grant").into());
            }
            granted.push(model);
        }
        let mut grants = Vec::new();
        let mut seen = HashSet::new();
        for spec in specs {
            let (selector, label) = spec
                .split_once('=')
                .map_or((spec.as_str(), None), |(selector, label)| {
                    (selector, Some(label))
                });
            let parts: Vec<_> = selector.split('/').collect();
            let [provider, connection, profile] = parts.as_slice() else {
                return Err(io::Error::other("expected PROVIDER/CONNECTION/UUID[=LABEL]").into());
            };
            let id = AccountId::parse(profile)?;
            let profile_id = id.as_uuid().to_string();
            let selector = AccountSelector {
                provider_id: (*provider).into(),
                connection_id: (*connection).into(),
                profile_id: profile_id.clone(),
            };
            if !selector.valid() || !seen.insert(id) {
                return Err(io::Error::other("invalid or duplicate account grant").into());
            }
            if label.is_some_and(|label| {
                label.trim().is_empty() || label.len() > 128 || label.chars().any(char::is_control)
            }) {
                return Err(io::Error::other("invalid account label").into());
            }
            let factory = providers::select(plugins, provider, connection)
                .ok_or_else(|| io::Error::other("unknown provider connection"))?;
            if !factory.requires_credential() || !factory.supports_credential_verification() {
                return Err(
                    io::Error::other("provider has no verified credential enrollment").into(),
                );
            }
            let slot = store
                .ok_or_else(|| io::Error::other("managed accounts require a credential store"))?
                .slot(&format!("fbp.account.{provider}.{connection}.{profile_id}"))?;
            // Beginning a sign-in names only a connection. Never guess which
            // account to overwrite.
            if factory.sign_in().is_some()
                && grants.iter().any(|grant: &Grant| {
                    grant.selector.provider_id == *provider
                        && grant.selector.connection_id == *connection
                })
            {
                return Err(io::Error::other("ambiguous browser sign-in grants").into());
            }
            let session = factory
                .sign_in()
                .and_then(|sign_in| sign_in.session(slot.clone(), id));
            grants.push(Grant {
                session,
                selector,
                identity: AccountIdentity {
                    id,
                    label: label.map(str::to_owned),
                },
                factory,
                slot,
            });
        }
        Ok(Self {
            plugins,
            grants,
            attempts: Vec::new(),
            limits,
            revision: 0,
            catalogs: BTreeMap::new(),
            sessions: None,
            project: None,
            instances: BTreeMap::new(),
            leases: BTreeMap::new(),
            anonymous,
            efforts: BTreeMap::new(),
            listed: BTreeSet::new(),
            open,
        })
    }

    /// The user's chats can read `project`, with the consent that it needs.
    pub fn enable_sessions(
        &mut self,
        sessions: Sessions,
        project: Option<project::ProjectDirectory>,
    ) {
        self.project = project;
        self.sessions = Some(sessions);
    }

    fn sessions(&self) -> Granted<&Sessions> {
        self.sessions.as_ref().ok_or_else(denied)
    }

    fn project_access(&self) -> Option<ProjectAccess> {
        self.project.as_ref().map(|_| ProjectAccess::ApprovedReads)
    }

    fn take_attempt(&mut self, provider: &str, connection: &str, id: &str) -> Granted<Attempt> {
        let index = self
            .attempts
            .iter()
            .position(|attempt| {
                attempt.selector.provider_id == provider
                    && attempt.selector.connection_id == connection
                    && attempt.id == id
            })
            .ok_or_else(denied)?;
        Ok(self.attempts.remove(index))
    }

    fn cancel_attempts(&mut self, profile: &str) {
        for attempt in &mut self.attempts {
            if attempt.selector.profile_id == profile {
                attempt.pending = None;
            }
        }
    }

    fn invalidate(&mut self, profile: &str) {
        self.cancel_attempts(profile);
        self.catalogs.remove(profile);
        let used =
            |instance: &ProviderInstance| instance.account().id.as_uuid().to_string() == profile;
        for (id, instance) in self.instances.extract_if(.., |_, instance| used(instance)) {
            instance.revoke();
            if let Some(sessions) = &self.sessions {
                sessions
                    .service
                    .sign_out(&id, phenix_provider::REVOKED.message());
            }
        }
    }

    fn grant(&self, selector: &AccountSelector) -> Granted<&Grant> {
        self.grants
            .iter()
            .find(|grant| &grant.selector == selector)
            .ok_or_else(denied)
    }

    fn pinned_source(grant: &Grant) -> Granted<Arc<PinnedSecret>> {
        if let Some(session) = &grant.session {
            let (enrollment, source) = session
                .pin()
                .map_err(credential_problem)?
                .ok_or_else(sign_in_required)?;
            return Ok(Arc::new(PinnedSecret {
                enrollment,
                source,
                expected: None,
            }));
        }
        if grant.slot.lookup().map_err(credential_problem)?.is_none() {
            return Err(sign_in_required());
        }
        PinnedSecret::new(grant.slot.clone())
            .map(Arc::new)
            .map_err(credential_problem)
    }

    fn verified_instance(
        &self,
        grant: &Grant,
        source: Arc<PinnedSecret>,
    ) -> Granted<ProviderInstance> {
        // Keys pin exact bytes. OAuth pins a verified enrollment across refreshes.
        // Loading first tells a credential problem from a provider problem.
        source.load().map_err(credential_problem)?;
        let instance = grant
            .factory
            .authorize(self.plugins, grant.identity.clone(), source)
            .map_err(|_| unavailable())?;
        match instance.verify_credentials(self.plugins, self.limits, || false) {
            Ok(CredentialVerification::Accepted) => Ok(instance),
            outcome => {
                instance.revoke();
                Err(match outcome {
                    Err(failure) => provider_problem(&failure),
                    Ok(CredentialVerification::Rejected) => rejected(),
                    Ok(_) => unavailable(),
                })
            }
        }
    }

    /// The state of an account. A new sign-in does not hide that the present
    /// one still works. An account that could not be checked is never called
    /// signed out.
    fn account_status(&self, grant: &Grant) -> Value {
        let problem = match Self::pinned_source(grant)
            .and_then(|source| self.verified_instance(grant, source))
        {
            Ok(instance) => {
                instance.revoke();
                return json!("Authenticated");
            }
            Err(refusal) => refusal.data,
        };
        let signing_in = self
            .attempts
            .iter()
            .any(|attempt| attempt.pending.is_some() && attempt.selector == grant.selector);
        unusable(&problem, signing_in)
    }
}

/// A model that the user named and its provider confirmed.
#[derive(Clone, Serialize, Deserialize)]
struct Unlisted {
    protocol_id: String,
    id: String,
    label: Option<String>,
}

impl Host {
    /// Kept beside the accounts, for every chat of this session root.
    fn unlisted_path(&self, provider: &str, connection: &str) -> Option<PathBuf> {
        let root = &self.sessions.as_ref()?.root;
        Some(
            root.join(".accounts")
                .join(format!("{provider}.{connection}.models")),
        )
    }

    fn unlisted(&self, provider: &str, connection: &str) -> Granted<Vec<Unlisted>> {
        let Some(path) = self.unlisted_path(provider, connection) else {
            return Ok(Vec::new());
        };
        match fs::read(path) {
            Ok(stored) => serde_json::from_slice(&stored).map_err(|_| unavailable()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(_) => Err(unavailable()),
        }
    }

    fn keep_unlisted(&self, provider: &str, connection: &str, models: &[Unlisted]) -> Granted<()> {
        let path = self
            .unlisted_path(provider, connection)
            .ok_or_else(denied)?;
        let bytes = serde_json::to_vec(models).map_err(|_| unavailable())?;
        // Another process must never read half of it.
        let partial = path.with_extension(format!("{}.partial", std::process::id()));
        let mut directory = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut directory, 0o700);
        directory
            .recursive(true)
            .create(path.parent().expect("a file in the registry"))
            .and_then(|()| fs::write(&partial, bytes))
            .and_then(|()| fs::rename(&partial, &path))
            .map_err(|_| unavailable())
    }

    pub fn can_resume(&self) -> bool {
        self.sessions.is_some()
    }

    fn allows_anonymous(&self, model: &Model) -> bool {
        self.anonymous.contains(model)
            || self.open.iter().any(|open| {
                open.provider_id == model.provider_id
                    && open.connection_id == model.connection_id
                    && open.protocol_id == model.protocol_id
            })
    }

    fn anonymous_instance(&self, model: &Model) -> Granted<ProviderInstance> {
        if !self.allows_anonymous(model) {
            return Err(denied());
        }
        let factory = providers::select(self.plugins, &model.provider_id, &model.connection_id)
            .ok_or_else(denied)?;
        crate::authorize_provider(self.plugins, &factory, "anonymous").map_err(|_| denied())
    }

    /// For a connection without an account in Phenix.
    fn keyless_instance(&self, provider: &str, connection: &str) -> Granted<ProviderInstance> {
        let model = self
            .anonymous
            .iter()
            .chain(&self.open)
            .find(|model| model.provider_id == provider && model.connection_id == connection)
            .ok_or_else(denied)?;
        self.anonymous_instance(model)
    }

    /// For a connection without an account in Phenix. Null values are unknown.
    fn readiness(&self, provider: &str, connection: &str) -> Granted<Value> {
        let instance = self.keyless_instance(provider, connection)?;
        let checked = instance.readiness(self.plugins, self.limits, || false);
        instance.revoke();
        Ok(match checked {
            Ok(readiness) => json!({
                "ready": readiness.problem.is_none(),
                "message": readiness.problem.as_ref().map(|problem| problem.message()),
                "draws_from": readiness.draws_from,
            }),
            Err(_) => json!({"ready": null, "message": null, "draws_from": null}),
        })
    }

    fn select(&self, mut selection: Value) -> Granted<Selected> {
        let effort = match selection
            .as_object_mut()
            .and_then(|fields| fields.remove("effort"))
        {
            None => None,
            // A provider refuses a level that its model does not have.
            Some(Value::String(level)) if valid_effort(&level) => Some(level),
            Some(_) => return Err(denied()),
        };
        let (model, access, instance) = self.select_model(selection)?;
        Ok(Selected {
            model,
            effort,
            access,
            instance,
        })
    }

    fn select_model(&self, selection: Value) -> Granted<(Model, Access, ProviderInstance)> {
        if selection.get("anonymous").is_none() {
            return self.select_account(selection);
        }
        let mut fields = selection.clone();
        if let Some(fields) = fields.as_object_mut() {
            fields.remove("anonymous");
        }
        let model: Model = serde_json::from_value(fields).map_err(|_| denied())?;
        if anonymous_offer(&model) != selection {
            return Err(denied());
        }
        let instance = self.anonymous_instance(&model)?;
        Ok((model, Access::Anonymous, instance))
    }

    fn select_account(&self, mut selection: Value) -> Granted<(Model, Access, ProviderInstance)> {
        let object = selection.as_object_mut().ok_or_else(denied)?;
        let profile_id = object
            .remove("profile_id")
            .and_then(|v| v.as_str().map(str::to_owned))
            .ok_or_else(denied)?;
        let revision = object
            .remove("revision")
            .and_then(|v| v.as_u64())
            .ok_or_else(denied)?;
        let model: Model = serde_json::from_value(selection).map_err(|_| denied())?;
        let grant = self.grant(&AccountSelector {
            provider_id: model.provider_id.clone(),
            connection_id: model.connection_id.clone(),
            profile_id: profile_id.clone(),
        })?;
        let catalog = self.catalogs.get(&profile_id).ok_or_else(denied)?;
        if revision != catalog.revision
            || !catalog.models.iter().any(|entry| {
                entry["id"] == model.model_id
                    && entry["protocol_id"] == model.protocol_id
                    && entry["selectable"] == true
            })
        {
            return Err(denied());
        }
        let instance = self.verified_instance(grant, catalog.source.clone())?;
        Ok((
            model,
            Access::Account {
                profile_id,
                enrollment: catalog.source.enrollment,
            },
            instance,
        ))
    }

    fn compose(
        &mut self,
        id: &str,
        conversation: phenix_agent::conversation::Conversation,
        binding: &Binding,
        instance: ProviderInstance,
        lease: Arc<fs::File>,
    ) -> Granted<Composed> {
        let composed = self.build(id, conversation, binding, &instance, lease)?;
        self.activate(id, instance);
        Ok(composed)
    }

    /// Keep other processes from opening a stored session while it is open here.
    /// A composition that replaces another one of the session shares its lock.
    fn lease(&mut self, id: &str) -> Granted<Arc<fs::File>> {
        if let Some(lease) = self.leases.get(id).and_then(Weak::upgrade) {
            return Ok(lease);
        }
        let directory = self.sessions()?.root.join(id);
        let directory = fs::File::open(directory).map_err(|_| denied())?;
        directory.try_lock().map_err(|error| match error {
            fs::TryLockError::WouldBlock => in_use(),
            fs::TryLockError::Error(_) => unavailable(),
        })?;
        let lease = Arc::new(directory);
        self.leases.retain(|_, lease| lease.strong_count() > 0);
        self.leases.insert(id.into(), Arc::downgrade(&lease));
        Ok(lease)
    }

    /// Withdraw the authority of the session's previous composition.
    fn activate(&mut self, id: &str, instance: ProviderInstance) {
        if let Some(previous) = self.instances.insert(id.into(), instance) {
            previous.revoke();
        }
    }

    fn build(
        &self,
        id: &str,
        conversation: phenix_agent::conversation::Conversation,
        binding: &Binding,
        instance: &ProviderInstance,
        lease: Arc<fs::File>,
    ) -> Granted<Composed> {
        let sessions = self.sessions()?;
        let model = &binding.model;
        let info = describe(id, binding);
        let failed = |_| unavailable();
        let mut local = Environment::new();
        let mut additional = BTreeMap::new();
        let mut approval = None;
        if let Some(started) = &binding.started {
            local =
                agent_files(local, self.plugins, sessions, id, &started.files).map_err(failed)?;
        } else if let Some(project) = &self.project {
            let destination = format!("{} / {}", model.provider_id, model.model_id);
            let (tools, gate) =
                project::tools(self.plugins, project, &destination).map_err(failed)?;
            additional.insert(project::PROJECT.into(), tools);
            approval = Some(gate);
        }
        let mut composition = Composition {
            extensions: vec![conversation.extension()],
            ..Default::default()
        };
        let parts = Parts {
            tools: local,
            ..Default::default()
        };
        let parts = sessions
            .service
            .extend(&info, &conversation, parts)
            .map_err(failed)?;
        let confined = !parts.outside_effects;
        let local = parts.compose(&mut composition);
        // An agent works without the user, so its own limits apply instead.
        let limits = if binding.started.is_some() {
            TurnLimits::default()
        } else {
            sessions.limits
        };
        let kernel = chat_kernel(
            ChatModel {
                plugins: self.plugins,
                instance: &instance.for_conversation(id),
                model,
                effort: binding.effort.as_deref(),
                limits: self.limits,
            },
            local,
            additional,
            composition,
        )
        .map_err(failed)?;
        let agent = Agent::new(kernel, conversation, limits)
            .with_unavailability_check(crate::upstream_unavailable)
            .with_lease(lease);
        let agent = match approval {
            Some(gate) => agent.with_read_only_approval(gate),
            None if confined => agent.with_confined_effects(),
            None => agent,
        };
        Ok((agent, info))
    }

    /// A model without tools for one answer. Nothing is stored.
    fn writer(&self, selection: Value) -> Granted<(Agent, ProviderInstance)> {
        let failed = |_| unavailable();
        let selected = self.select(selection)?;
        let (_, conversation) = open_history(":memory:").map_err(failed)?;
        let composition = Composition {
            extensions: vec![conversation.extension()],
            ..Default::default()
        };
        let kernel = chat_kernel(
            ChatModel {
                plugins: self.plugins,
                instance: &selected.instance,
                model: &selected.model,
                effort: selected.effort.as_deref(),
                limits: self.limits,
            },
            Environment::new(),
            BTreeMap::new(),
            composition,
        )
        .map_err(failed)?;
        let agent = Agent::new(kernel, conversation, TurnLimits::default());
        Ok((agent, selected.instance))
    }

    /// Store a new session and compose it.
    fn create(
        &mut self,
        id: &str,
        binding: &Binding,
        instance: ProviderInstance,
    ) -> Granted<Composed> {
        let path = session_database(&self.sessions()?.root, SessionAction::Create, id)
            .map_err(|_| unavailable())?;
        let lease = self.lease(id)?;
        let (registry, conversation) = open_history(&path).map_err(|_| unavailable())?;
        binding::create(&registry, binding).map_err(|_| unavailable())?;
        self.compose(id, conversation, binding, instance, lease)
    }

    /// Describe a stored session and give it a title, if this host may open it.
    fn stored_session(&self, id: &str, cwd: &Path) -> Option<(Info, String)> {
        let root = &self.sessions.as_ref()?.root;
        let path = session_database(root, SessionAction::Load, id).ok()?;
        let (registry, conversation) = open_history(&path).ok()?;
        let binding = binding::read(&registry).ok()??;
        if !binding.matches(id, cwd, self.project_access()) {
            return None;
        }
        let model = &binding.model;
        let visible = match &binding.access {
            Access::Anonymous => self.allows_anonymous(model),
            Access::Account { profile_id, .. } => self
                .grant(&AccountSelector {
                    provider_id: model.provider_id.clone(),
                    connection_id: model.connection_id.clone(),
                    profile_id: profile_id.clone(),
                })
                .is_ok(),
        };
        let info = describe(id, &binding);
        let title = info
            .name
            .clone()
            .or_else(|| title(&conversation.first_prompt().ok()??))
            .unwrap_or_else(|| format!("{} / {}  ({id})", model.provider_id, model.model_id));
        visible.then_some((info, title))
    }

    /// Authorize a stored binding again.
    fn bound_instance(&self, binding: &Binding) -> Granted<ProviderInstance> {
        let model = &binding.model;
        let (profile_id, enrollment) = match &binding.access {
            Access::Anonymous => return self.anonymous_instance(model),
            Access::Account {
                profile_id,
                enrollment,
            } => (profile_id, enrollment),
        };
        let grant = self.grant(&AccountSelector {
            provider_id: model.provider_id.clone(),
            connection_id: model.connection_id.clone(),
            profile_id: profile_id.clone(),
        })?;
        let source = Self::pinned_source(grant)?;
        if source.enrollment != *enrollment {
            return Err(denied());
        }
        let instance = self.verified_instance(grant, source)?;
        let catalog = instance
            .discover(self.plugins, &model.protocol_id, self.limits, || false)
            .map_err(|_| unavailable())?;
        if !catalog.models.contains(&model.model_id) {
            return Err(denied());
        }
        Ok(instance)
    }

    /// Names what the model draws from, like the provider list does.
    fn offer_label(&self, model: &Model, name: &str) -> String {
        providers::select(self.plugins, &model.provider_id, &model.connection_id).map_or_else(
            || format!("{} / {name}", model.provider_id),
            |factory| format!("{} / {name}", factory.label()),
        )
    }

    /// Every model of every usable account, with the selection a client would
    /// send for it.
    fn offers(&mut self) -> Vec<(ModelInfo, Value)> {
        // Only a list says which efforts a model has, and no client may have
        // asked for it yet.
        for open in self.open.clone() {
            let connection = (open.provider_id, open.connection_id);
            if !self.listed.contains(&connection) {
                let _ = self.anonymous_catalog(&connection.0, &connection.1, None);
            }
        }
        let mut offers: Vec<_> = self
            .anonymous
            .iter()
            .map(|model| {
                let info = ModelInfo {
                    id: model_name(model),
                    label: self.offer_label(model, &model.model_id),
                    efforts: (self.efforts.get(&model_name(model)).cloned()).unwrap_or_default(),
                };
                (info, anonymous_offer(model))
            })
            .collect();
        let accounts: Vec<_> = self.grants.iter().map(|g| g.selector.clone()).collect();
        for account in accounts {
            // A new catalog would invalidate the selections a client holds.
            if !self.catalogs.contains_key(&account.profile_id)
                && self.models(account.clone(), None, 1).is_err()
            {
                continue;
            }
            let Some(catalog) = self.catalogs.get(&account.profile_id) else {
                continue;
            };
            for entry in &catalog.models {
                let text = |key: &str| entry[key].as_str().unwrap_or_default().to_owned();
                let model = Model {
                    provider_id: account.provider_id.clone(),
                    connection_id: account.connection_id.clone(),
                    protocol_id: text("protocol_id"),
                    model_id: text("id"),
                };
                let info = ModelInfo {
                    id: model_name(&model),
                    label: self.offer_label(&model, &text("label")),
                    efforts: Vec::deserialize(&entry["efforts"]).unwrap_or_default(),
                };
                if offers.iter().any(|(other, _)| other.id == info.id) {
                    continue;
                }
                let selection = json!({
                    "provider_id": model.provider_id, "connection_id": model.connection_id,
                    "protocol_id": model.protocol_id, "model_id": model.model_id,
                    "profile_id": account.profile_id, "revision": catalog.revision,
                });
                offers.push((info, selection));
            }
        }
        offers
    }

    fn offer(&mut self, name: &str) -> Result<(ModelInfo, Value), String> {
        self.offers()
            .into_iter()
            .find(|(model, _)| model.id == name)
            .ok_or_else(|| format!("unknown model {name:?}"))
    }

    /// The selection for an entry of the user's lists, if an account or a grant
    /// covers it. The effort is the entry's, or the `usual` one if the model has it.
    fn listed(&mut self, entry: &Entry, usual: Option<&str>) -> Option<(Model, Value)> {
        let open = self
            .open
            .iter()
            .find(|open| entry.of(&open.provider_id, &open.connection_id))
            .map(|open| Model {
                model_id: entry.model_of(&open.protocol_id).into(),
                ..open.clone()
            });
        let (model, mut selection, efforts) = match open {
            Some(model) => {
                let efforts = self.efforts.get(&model_name(&model)).cloned();
                let selection = anonymous_offer(&model);
                (model, selection, efforts.unwrap_or_default())
            }
            None => self.offers().into_iter().find_map(|(info, selection)| {
                let model = selected_model(&selection)?;
                let named = entry.names(&model);
                named.then_some((model, selection, info.efforts))
            })?,
        };
        let known = |level: &&str| efforts.iter().any(|known| known == level);
        let usual = usual.filter(known).map(str::to_owned);
        if let Some(level) = entry
            .effort
            .clone()
            .filter(|level| efforts.is_empty() || known(&level.as_str()))
            .or(usual)
        {
            selection["effort"] = level.into();
        }
        Some((model, selection))
    }

    fn start(&mut self, id: &str, session: &NewSession) -> Result<Composed, String> {
        let mut selected = match &session.model {
            Some(name) => {
                let (_, selection) = self.offer(name)?;
                self.select(selection).map_err(refused)?
            }
            None => {
                let root = &self.sessions().map_err(refused)?.root;
                let stored = session_database(root, SessionAction::Load, &session.parent)
                    .and_then(|path| Ok(binding::read(&open_history(&path)?.0)?))
                    .map_err(|_| "the parent session is not stored")?
                    .ok_or("the parent session has no model")?;
                let instance = self.bound_instance(&stored).map_err(refused)?;
                Selected {
                    model: stored.model,
                    effort: stored.effort,
                    access: stored.access,
                    instance,
                }
            }
        };
        if let Some(level) = &session.effort {
            let name = model_name(&selected.model);
            let known = self.offer(&name).map(|(model, _)| model.efforts);
            match known.unwrap_or_default().as_slice() {
                [] => return Err(format!("{name} has no levels of effort to choose from")),
                levels if levels.contains(level) => selected.effort = Some(level.clone()),
                levels => return Err(format!("the effort is one of {}", levels.join(", "))),
            }
        }
        let (mut binding, instance) = selected
            .bind(id, Path::new("."), self.project_access())
            .map_err(|error| error.to_string())?;
        binding.started = Some(Started {
            parent: session.parent.clone(),
            name: session.name.clone(),
            kind: session.kind.clone(),
            files: (&session.files).into(),
        });
        self.create(id, &binding, instance)
            .map_err(|_| "the session could not be composed".into())
    }
}

/// What a client chose, authorized.
struct Selected {
    model: Model,
    effort: Option<String>,
    access: Access,
    instance: ProviderInstance,
}

impl Selected {
    fn bind(
        self,
        id: &str,
        cwd: &Path,
        project: Option<ProjectAccess>,
    ) -> io::Result<(Binding, ProviderInstance)> {
        let binding = Binding::new(id, cwd, self.model, self.effort, self.access, project)?;
        Ok((binding, self.instance))
    }
}

/// Names a model for a plugin. The connection tells what it draws from.
fn model_name(model: &Model) -> String {
    format!(
        "{}/{}/{}/{}",
        model.provider_id, model.connection_id, model.protocol_id, model.model_id
    )
}

fn describe_model(model: &Model, effort: Option<&str>) -> String {
    match effort {
        Some(level) => format!("{} / {} ({level})", model.provider_id, model.model_id),
        None => format!("{} / {}", model.provider_id, model.model_id),
    }
}

/// The model of a selection, without the account.
fn selected_model(selection: &Value) -> Option<Model> {
    let text = |key: &str| selection[key].as_str().map(str::to_owned);
    Some(Model {
        provider_id: text("provider_id")?,
        connection_id: text("connection_id")?,
        protocol_id: text("protocol_id")?,
        model_id: text("model_id")?,
    })
}

/// A stored session, which is not running.
fn describe(id: &str, binding: &Binding) -> Info {
    let mut info = Info::new(id);
    let model = &binding.model;
    info.model = Some(describe_model(model, binding.effort.as_deref()));
    info.account = Some(Account {
        provider_id: model.provider_id.clone(),
        connection_id: model.connection_id.clone(),
        profile_id: match &binding.access {
            Access::Anonymous => None,
            Access::Account { profile_id, .. } => Some(profile_id.clone()),
        },
    });
    let mut selection = json!(model);
    match &binding.access {
        Access::Anonymous => selection["anonymous"] = json!(true),
        Access::Account { profile_id, .. } => selection["profile_id"] = json!(profile_id),
    }
    if let Some(level) = &binding.effort {
        selection["effort"] = json!(level);
    }
    info.selection = Some(selection);
    if let Some(started) = &binding.started {
        info.parent = Some(started.parent.clone());
        info.name = Some(started.name.clone());
        info.kind = started.kind.clone();
        info.files = (&started.files).into();
    }
    info
}

/// Files for a session that works on its own. The launcher's project option is
/// the permission, so there is no question for each file.
fn agent_files(
    tools: Environment,
    plugins: Plugins,
    sessions: &Sessions,
    id: &str,
    files: &StartedFiles,
) -> Result<Environment, LaunchError> {
    let project = sessions.project.as_ref().map(|project| &project.path);
    match (files, project) {
        (StartedFiles::None, _) => Ok(tools),
        // The option may be absent when a stored session is opened again.
        (_, None) => Err(io::Error::other("no project was granted").into()),
        (StartedFiles::Project, Some(project)) => {
            // Nobody is there to ask.
            let (service, root) = (sessions.service.clone(), project.clone());
            let rules = service.permissions().of_agents();
            let access = FileAccess::ReadUnless(Box::new(move |path| {
                project::is_protected(&root, path, &rules)
            }));
            FileTools::find(plugins)?.add(tools, &open_grant(project, true)?, access)
        }
        (StartedFiles::Worktree(path), Some(_)) => {
            let worktrees = sessions.root.join(WORKTREES);
            if path.parent() != Some(&worktrees) {
                return Err(io::Error::other("not a worktree of this program").into());
            }
            // A removed worktree leaves the conversation readable.
            std::fs::create_dir_all(path)?;
            let (service, id) = (sessions.service.clone(), id.to_owned());
            let writer = FileAccess::Worktree(Box::new(move || service.is_writer(&id)));
            FileTools::find(plugins)?.add(tools, &open_grant(path, true)?, writer)
        }
    }
}

/// Tell a plugin no more than that.
fn refused<E>(_: E) -> String {
    "the session, its model or its account is not available".into()
}

/// Stored sessions, newest first. IDs contain the creation time followed by
/// the process sequence number.
fn session_ids(root: &Path) -> io::Result<Vec<String>> {
    let mut ids = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else { continue };
        let parts: Vec<_> = name.split('-').collect();
        if let ["s", _, stamp, seq] = parts.as_slice()
            && let (Ok(stamp), Ok(seq)) = (stamp.parse::<u128>(), seq.parse::<u64>())
        {
            ids.push((stamp, seq, name.to_owned()));
        }
    }
    ids.sort_unstable_by(|a, b| b.cmp(a));
    Ok(ids.into_iter().map(|(_, _, id)| id).collect())
}

/// The host as the session service uses it.
pub struct Starter(pub Arc<Mutex<Host>>);

impl Starter {
    fn host(&self) -> Result<MutexGuard<'_, Host>, String> {
        self.0.lock().map_err(|_| "the host failed".to_owned())
    }

    fn classes(&self) -> Option<Classes> {
        self.host().ok()?.sessions.as_ref()?.classes.clone()
    }

    /// Ask what is left for a model. A slow provider does not hold up the host.
    fn left(&self, reports: &mut Reports, model: &Model, selection: &Value) -> Left {
        let account = Account {
            provider_id: model.provider_id.clone(),
            connection_id: model.connection_id.clone(),
            profile_id: selection["profile_id"].as_str().map(str::to_owned),
        };
        let query = || self.host().ok()?.usage(&account).ok();
        reports.left(&account, &model.model_id, query)
    }
}

impl Factory for Starter {
    fn models(&self) -> Result<Vec<ModelInfo>, String> {
        Ok(self.host()?.offers().into_iter().map(|o| o.0).collect())
    }

    fn create(&self, id: &str, session: &NewSession) -> Result<Composed, String> {
        self.host()?.start(id, session)
    }

    fn stored(&self, parent: &str) -> Result<Vec<Info>, String> {
        let host = self.host()?;
        let sessions = host.sessions().map_err(refused)?;
        let mut ids = session_ids(&sessions.root).map_err(refused)?;
        ids.reverse();
        let infos = ids
            .iter()
            .filter_map(|id| host.stored_session(id, Path::new(".")))
            .map(|(info, _)| info);
        Ok(infos
            .filter(|info| info.parent.as_deref() == Some(parent))
            .collect())
    }

    fn load(&self, id: &str) -> Result<(Agent, Info), String> {
        let loaded = self.host()?.load_session(id, Path::new("."));
        loaded.map_err(refused)
    }

    fn route(&self, session: &Info, tried: &[Value]) -> Option<Route> {
        let selection = session.selection.as_ref()?;
        let current = selected_model(selection)?;
        let tried: Vec<_> = tried.iter().filter_map(selected_model).collect();
        let classes = self.classes();
        let entries = classes.map_or_else(Vec::new, |classes| classes.with(&current));
        let effort = selection["effort"].as_str();
        let mut models: Vec<_> = entries
            .iter()
            .filter_map(|entry| match entry.names(&current) {
                true => Some((current.clone(), selection.clone())),
                false => self.host().ok()?.listed(entry, effort),
            })
            .collect();
        if models.is_empty() {
            models.push((current.clone(), selection.clone()));
        }
        let mut reports = Reports::default();
        let mut spent = Vec::new();
        for (model, selection) in models {
            let left = self.left(&mut reports, &model, &selection);
            if left != Left::Maybe || tried.contains(&model) {
                spent.push(left);
                continue;
            }
            if model == current {
                return Some(Route::Same);
            }
            let mut host = self.host().ok()?;
            if let Ok(composed) = host.switch_session(&session.id, Path::new("."), selection) {
                return Some(Route::Other(Box::new(composed)));
            }
        }
        Some(wait(&spent))
    }

    fn summarize(
        &self,
        request: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(String, String), String> {
        let entries = self.classes().map(|classes| classes.summary());
        let entries = entries.unwrap_or_default();
        if entries.is_empty() {
            return Err("the model classes have no \"summary\" class".into());
        }
        let mut reports = Reports::default();
        for entry in entries {
            if cancelled() {
                break;
            }
            let Some((model, selection)) = self.host()?.listed(&entry, None) else {
                continue;
            };
            if self.left(&mut reports, &model, &selection) != Left::Maybe {
                continue;
            }
            let composed = self.host()?.writer(selection);
            let Ok((mut agent, instance)) = composed else {
                continue;
            };
            let answer = agent.answer(Message::user(request), cancelled);
            instance.revoke();
            if let Some(answer) = answer {
                return Ok((describe_model(&model, None), answer));
            }
        }
        Err("no model of the \"summary\" class could answer".into())
    }
}

/// The beginning of a prompt as one line.
fn title(prompt: &str) -> Option<String> {
    const LENGTH: usize = 80;
    let words = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let line: String = words
        .chars()
        .filter(|character| !character.is_control())
        .take(LENGTH)
        .collect();
    (!line.is_empty()).then_some(line)
}

impl Management for Host {
    fn can_create_sessions(&self) -> bool {
        self.sessions.is_some()
    }

    fn providers(&mut self) -> Granted<Value> {
        let descriptions = providers::descriptions(self.plugins).map_err(|_| unavailable())?;
        let mut entries = Vec::new();
        for provider in descriptions.as_array().ok_or_else(unavailable)? {
            let id = provider["id"].as_str().ok_or_else(unavailable)?;
            let mut connections = Vec::new();
            for connection in provider["connections"].as_array().ok_or_else(unavailable)? {
                let connection_id = connection["id"].as_str().ok_or_else(unavailable)?;
                let granted = self.grants.iter().find(|grant| {
                    grant.selector.provider_id == id
                        && grant.selector.connection_id == connection_id
                });
                let auth = granted.map(Grant::methods).unwrap_or_default();
                connections.push(json!({
                    "id": connection_id,
                    "label": connection["label"],
                    "auth_methods": auth,
                    "protocols": connection["protocols"],
                }));
            }
            entries.push(json!({
                "id": id,
                "label": id,
                "connections": connections,
            }));
        }
        // The launcher loads an immutable catalog for this process.
        Ok(json!({"revision": 1, "providers": entries}))
    }

    fn capabilities(&mut self) -> Granted<Value> {
        let profiles: Vec<_> = self
            .grants
            .iter()
            .map(|grant| {
                json!({
                    "provider_id": grant.selector.provider_id,
                    "connection_id": grant.selector.connection_id,
                    "profile_id": grant.selector.profile_id,
                    "import": grant.session.is_none(),
                    "revoke": true,
                    "bind_environment": false,
                })
            })
            .collect();
        Ok(json!({"profiles": profiles}))
    }

    fn status(&mut self, provider: &str, connection: &str) -> Granted<Value> {
        let profiles: Vec<_> = self
            .grants
            .iter()
            .filter(|grant| {
                grant.selector.provider_id == provider && grant.selector.connection_id == connection
            })
            .map(|grant| {
                json!({
                    "id": grant.selector.profile_id,
                    "label": grant.identity.label.as_deref().unwrap_or(&grant.selector.profile_id),
                    "method_id": grant.method(),
                    "status": self.account_status(grant),
                })
            })
            .collect();
        let mut status = json!({
            "provider_id": provider,
            "connection_id": connection,
            "profiles": profiles,
        });
        if profiles.is_empty() {
            status["readiness"] = self.readiness(provider, connection)?;
        }
        Ok(status)
    }

    fn unlock(&mut self, account: &AccountSelector) -> Granted<()> {
        self.grant(account)?
            .slot
            .unlock()
            .map_err(credential_problem)
    }

    fn auth_begin(&mut self, provider: &str, connection: &str, method: &str) -> Granted<Value> {
        let grant = self
            .grants
            .iter()
            .find(|grant| {
                grant.selector.provider_id == provider && grant.selector.connection_id == connection
            })
            .ok_or_else(denied)?;
        let sign_in = grant
            .sign_in()
            .filter(|sign_in| sign_in.id() == method)
            .ok_or_else(denied)?
            .clone();
        // Saving needs an open keyring. Ask before the browser opens, not after
        // the user has signed in there.
        grant.slot.unlock().map_err(credential_problem)?;
        let (selector, session) = (grant.selector.clone(), grant.session.clone());
        self.cancel_attempts(&selector.profile_id);
        let (pending, url) = match (&session, sign_in.key()) {
            (Some(session), _) => session.begin(),
            (None, Some(key)) => key.begin(),
            (None, None) => return Err(denied()),
        }
        .map_err(credential_problem)?;
        let id = Uuid::new_v4().to_string();
        self.attempts.push(Attempt {
            id: id.clone(),
            selector,
            pending: Some(pending),
        });
        Ok(json!({"OpenBrowser":{"attempt_id":id,"url":url}}))
    }

    fn auth_cancel(&mut self, provider: &str, connection: &str, id: &str) -> Granted<Value> {
        self.take_attempt(provider, connection, id)?;
        Ok(json!("Cancelled"))
    }

    fn auth_poll(&mut self, provider: &str, connection: &str, id: &str) -> Granted<Value> {
        let mut attempt = self.take_attempt(provider, connection, id)?;
        let Some(pending) = &mut attempt.pending else {
            return Ok(json!("Cancelled"));
        };
        let failure = match pending.poll() {
            Ok(Progress::Waiting) => {
                self.attempts.push(attempt);
                return Ok(json!("Pending"));
            }
            Ok(Progress::Expired) => return Ok(json!("Expired")),
            Ok(Progress::Complete) => {
                self.invalidate(&attempt.selector.profile_id);
                None
            }
            Ok(Progress::Key(key)) => self
                .import(attempt.selector.clone(), key)
                .err()
                .map(|refusal| refusal.data),
            Err(SecretError::OAuthExchangeFailed | SecretError::InvalidOAuthCallback) => {
                Some(Value::Null)
            }
            Err(error) => Some(credential_problem(error).data),
        };
        let grant = self.grant(&attempt.selector)?;
        if let Some(failure) = failure {
            return Ok(json!({"Failed": {"reason": {
                "code": "AuthenticationRequired",
                "message": sign_in_failure(&grant.factory.label(), &failure),
            }}}));
        }
        Ok(json!({"Completed": {"profile": {
            "id": grant.selector.profile_id, "method_id": grant.method(),
            "label": grant.identity.label.as_deref().unwrap_or(&grant.selector.profile_id),
        }}}))
    }

    fn models(
        &mut self,
        account: AccountSelector,
        cursor: Option<&str>,
        limit: usize,
    ) -> Granted<Value> {
        let grant = self.grant(&account)?;
        let offset = if let Some(cursor) = cursor {
            let (revision, offset) = cursor.split_once(':').ok_or_else(denied)?;
            let revision: u64 = revision.parse().map_err(|_| denied())?;
            let offset: usize = offset.parse().map_err(|_| denied())?;
            let catalog = self.catalogs.get(&account.profile_id).ok_or_else(denied)?;
            if revision != catalog.revision || offset == 0 || offset >= catalog.models.len() {
                return Err(denied());
            }
            catalog.source.load().map_err(|_| unavailable())?;
            offset
        } else {
            let source = Self::pinned_source(grant)?;
            let instance = self.verified_instance(grant, source.clone())?;
            let result = (|| -> Granted<Vec<Value>> {
                let mut models = Vec::new();
                for protocol in grant.factory.protocol_ids() {
                    let catalog = instance
                        .discover(self.plugins, protocol, self.limits, || false)
                        .map_err(|failure| provider_problem(&failure))?;
                    for model in catalog.models {
                        models.push(json!({
                            "id": model,
                            "label": catalog.labels.get(&model).unwrap_or(&model),
                            "images": catalog.images.get(&model),
                            "efforts": catalog.efforts.get(&model),
                            "connection_id": account.connection_id,
                            "protocol_id": protocol,
                            "endpoint_id": account.connection_id,
                            "selectable": self.sessions.is_some(),
                            "origin": "Discovered",
                        }));
                    }
                }
                Ok(models)
            })();
            instance.revoke();
            let models = result?;
            self.revision = self.revision.checked_add(1).ok_or_else(unavailable)?;
            self.catalogs.insert(
                account.profile_id.clone(),
                Catalog {
                    revision: self.revision,
                    models,
                    source,
                },
            );
            0
        };
        let catalog = self.catalogs.get(&account.profile_id).ok_or_else(denied)?;
        let end = offset.saturating_add(limit).min(catalog.models.len());
        let next_cursor =
            (end < catalog.models.len()).then(|| format!("{}:{end}", catalog.revision));
        Ok(json!({
            "profile_id": account.profile_id,
            "revision": catalog.revision,
            "models": &catalog.models[offset..end],
            "next_cursor": next_cursor,
        }))
    }

    fn anonymous_catalog(
        &mut self,
        provider: &str,
        connection: &str,
        name: Option<&str>,
    ) -> Granted<Value> {
        let granted: Vec<_> = self
            .open
            .iter()
            .filter(|open| open.provider_id == provider && open.connection_id == connection)
            .cloned()
            .collect();
        if granted.is_empty() {
            return Err(denied());
        }
        let mut unlisted = self.unlisted(provider, connection)?;
        let (mut models, mut example) = (Vec::new(), None);
        for open in granted {
            let instance = self.anonymous_instance(&open)?;
            let confirmed = name.map(|name| {
                instance.confirm(self.plugins, &open.protocol_id, name, self.limits, || false)
            });
            let catalog = instance.discover(self.plugins, &open.protocol_id, self.limits, || false);
            instance.revoke();
            let catalog = catalog.map_err(|failure| provider_problem(&failure))?;
            if let Some(confirmed) = confirmed {
                let listing = confirmed.map_err(|failure| {
                    Refusal::invalid(json!({
                        "format": "phenix.provider.error.v1", "code": "Unavailable",
                        "reason": "UnlistedModel", "message": failure.to_string(),
                    }))
                })?;
                unlisted.retain(|other| other.id != listing.id);
                unlisted.push(Unlisted {
                    protocol_id: open.protocol_id.clone(),
                    id: listing.id,
                    label: listing.label,
                });
                self.keep_unlisted(provider, connection, &unlisted)?;
            }
            example = example.or(catalog.unlisted_example);
            let listed: Vec<_> = catalog
                .models
                .into_iter()
                .map(|id| {
                    let label = catalog.labels.get(&id).cloned();
                    let images = catalog.images.get(&id).copied();
                    let efforts = catalog.efforts.get(&id).cloned();
                    (id, label, images, efforts)
                })
                .collect();
            let added = unlisted
                .iter()
                .filter(|model| {
                    model.protocol_id == open.protocol_id
                        && !listed.iter().any(|(id, ..)| *id == model.id)
                })
                .map(|model| (model.id.clone(), model.label.clone(), None, None))
                .collect::<Vec<_>>();
            for (id, label, images, efforts) in listed.into_iter().chain(added) {
                models.push(json!({
                    "id": id,
                    "label": label.as_deref().unwrap_or(&id),
                    "images": images,
                    "efforts": efforts,
                    "connection_id": connection,
                    "protocol_id": open.protocol_id,
                    "endpoint_id": connection,
                    "selectable": self.sessions.is_some(),
                    "origin": "Discovered",
                }));
                // Agents that a chat starts can use it too.
                let model = Model {
                    model_id: id,
                    ..open.clone()
                };
                if let Some(levels) = efforts {
                    self.efforts.insert(model_name(&model), levels);
                }
                if !self.anonymous.contains(&model) {
                    self.anonymous.push(model);
                }
            }
        }
        self.listed.insert((provider.into(), connection.into()));
        Ok(
            json!({"profile_id": null, "revision": 0, "models": models, "next_cursor": null,
            "unlisted_example": example}),
        )
    }

    fn import(&mut self, account: AccountSelector, secret: Zeroizing<String>) -> Granted<Value> {
        let grant = self.grant(&account)?;
        if grant.session.is_some() {
            return Err(denied());
        }
        match credentials::enroll(
            self.plugins,
            &grant.factory,
            grant.identity.clone(),
            |key| save_enrollment(grant.slot.as_ref(), key),
            secret,
            self.limits,
            || false,
        )
        .map_err(|error| provider_problem(error.as_ref()))?
        {
            CredentialVerification::Accepted => {
                self.invalidate(&account.profile_id);
                Ok(json!({"ok": true}))
            }
            CredentialVerification::Rejected => Err(rejected()),
            CredentialVerification::Unsupported => Err(unavailable()),
        }
    }

    fn project_reads(&self) -> Option<Consent> {
        self.project.as_ref().map(|project| project.reads)
    }

    fn anonymous_models(&self) -> Vec<Value> {
        self.anonymous.iter().map(anonymous_offer).collect()
    }

    fn create_session(&mut self, id: &str, cwd: &Path, selection: Value) -> Granted<Composed> {
        let (binding, instance) = self
            .select(selection)?
            .bind(id, cwd, self.project_access())
            .map_err(|_| denied())?;
        self.create(id, &binding, instance)
    }

    fn can_start_sessions(&self) -> bool {
        self.sessions
            .as_ref()
            .is_some_and(|sessions| sessions.service.has_plugins())
    }

    fn can_list_sessions(&self) -> bool {
        self.sessions.is_some()
    }

    fn list_sessions(&self, cwd: &Path, cursor: Option<&str>) -> Granted<StoredSessions> {
        const PAGE: usize = 32;
        let ids = session_ids(&self.sessions()?.root).map_err(|_| unavailable())?;
        // The cursor is an opaque ID, never a path to open.
        let start = match cursor {
            Some(id) => {
                ids.iter()
                    .position(|known| known == id)
                    .ok_or_else(denied)?
                    + 1
            }
            None => 0,
        };
        let mut result = Vec::new();
        let mut next = None;
        for (index, id) in ids.iter().enumerate().skip(start) {
            result.extend(self.stored_session(id, cwd));
            if result.len() == PAGE {
                if index + 1 < ids.len() {
                    next = Some(id.clone())
                }
                break;
            }
        }
        Ok((result, next))
    }

    fn load_session(&mut self, id: &str, cwd: &Path) -> Granted<Composed> {
        let root = &self.sessions()?.root;
        let path = session_database(root, SessionAction::Load, id).map_err(|_| denied())?;
        let lease = self.lease(id)?;
        let (registry, conversation) = open_history(&path).map_err(|_| denied())?;
        let binding = binding::read(&registry)
            .map_err(|_| denied())?
            .filter(|value| value.matches(id, cwd, self.project_access()))
            .ok_or_else(denied)?;
        let instance = self.bound_instance(&binding)?;
        self.compose(id, conversation, &binding, instance, lease)
    }

    fn session_closed(&mut self, id: &str) {
        if let Some(instance) = self.instances.remove(id) {
            instance.revoke();
        }
    }

    fn can_report_usage(&self) -> bool {
        self.sessions.is_some()
    }

    fn usage(&self, account: &Account) -> Granted<UsageQuery> {
        let instance = match &account.profile_id {
            Some(profile_id) => {
                let grant = self.grant(&AccountSelector {
                    provider_id: account.provider_id.clone(),
                    connection_id: account.connection_id.clone(),
                    profile_id: profile_id.clone(),
                })?;
                // The provider checks the credential when it answers.
                grant
                    .factory
                    .authorize(
                        self.plugins,
                        grant.identity.clone(),
                        Self::pinned_source(grant)?,
                    )
                    .map_err(|_| unavailable())?
            }
            None => self.keyless_instance(&account.provider_id, &account.connection_id)?,
        };
        let (plugins, limits) = (self.plugins, self.limits);
        Ok(Box::new(move || {
            let report = instance.usage(plugins, limits, || false);
            instance.revoke();
            report
                .map(usage_report)
                .map_err(|failure| provider_problem(&failure))
        }))
    }

    fn can_switch_models(&self) -> bool {
        self.sessions.is_some()
    }

    fn switch_session(&mut self, id: &str, cwd: &Path, selection: Value) -> Granted<Composed> {
        let root = &self.sessions()?.root;
        let path = session_database(root, SessionAction::Load, id).map_err(|_| denied())?;
        let lease = self.lease(id)?;
        let (registry, conversation) = open_history(&path).map_err(|_| denied())?;
        let stored = binding::edit(&registry)
            .map_err(|_| denied())?
            .filter(|stored| stored.binding().matches(id, cwd, self.project_access()))
            .ok_or_else(denied)?;
        let Selected {
            model,
            effort,
            access,
            instance,
        } = self.select(selection)?;
        let binding = stored.rebound(model, effort, access);
        // A failure up to the stored change leaves the old model usable.
        let composed = self.build(id, conversation, &binding, &instance, lease)?;
        stored.store(&binding).map_err(|_| unavailable())?;
        self.activate(id, instance);
        Ok(composed)
    }

    fn revoke(&mut self, account: AccountSelector) -> Granted<Value> {
        let grant = self.grant(&account)?;
        if let Some(session) = grant.session.clone() {
            self.invalidate(&account.profile_id);
            return sign_out_result(session.sign_out().map_err(|_| unavailable())?);
        }
        grant.slot.clear().map_err(|_| unavailable())?;
        self.invalidate(&account.profile_id);
        // API key removal is local only; it is not provider-side revocation.
        Ok(json!({"ok": true}))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;

    #[test]
    fn a_title_is_the_beginning_of_the_prompt_on_one_line() {
        assert_eq!(title(" fix\n\tit\u{1b} \n").as_deref(), Some("fix it"));
        assert_eq!(title(&"ä".repeat(99)).unwrap().chars().count(), 80);
        assert_eq!(title(" \n"), None);
    }

    #[test]
    fn a_sign_in_that_was_not_saved_does_not_blame_the_provider() {
        let problem = |error| sign_in_failure("ChatGPT plan", &credential_problem(error).data);
        assert!(problem(SecretError::Unavailable).contains("Unlock your keyring"));
        assert!(problem(SecretError::Locked).contains("Unlock your keyring"));
        assert!(problem(SecretError::OAuthExchangeFailed).contains("did not complete"));
        // What the issuer did not decide is no refusal, and says what went wrong.
        let issuer = |cause| problem(SecretError::Issuer(cause));
        assert!(issuer(IssuerProblem::Unreachable).contains("could not reach"));
        assert!(issuer(IssuerProblem::Status(503)).contains("HTTP 503"));
        assert!(issuer(IssuerProblem::Answer("identity token")).ends_with(": identity token."));
    }

    #[test]
    fn anonymous_grants_never_downgrade_keyed_connections() {
        for spec in [
            "openrouter/api/chat-completions/model",
            "anonymous/api/unknown/model",
            "anonymous/api/chat-completions/",
            "anonymous/api/chat-completions/bad name",
            "anonymous/unknown/chat-completions/model",
        ] {
            assert!(anonymous_grant(providers::fixture(), spec).is_err());
        }
    }

    #[test]
    fn pinned_credentials_never_follow_slot_replacement_or_removal() {
        let slot = Arc::new(phenix_credentials::MemorySecret::new(Zeroizing::new(
            "original".into(),
        )));
        assert!(PinnedSecret::new(slot.clone()).is_err());
        save_enrollment(slot.as_ref(), Zeroizing::new("original".into())).unwrap();
        let source = PinnedSecret::new(slot.clone()).unwrap();
        assert_eq!(source.load().unwrap().as_str(), "original");
        save_enrollment(slot.as_ref(), Zeroizing::new("original".into())).unwrap();
        assert!(source.load().is_err());
        let next = PinnedSecret::new(slot.clone()).unwrap();
        assert_ne!(next.enrollment, source.enrollment);
        save_enrollment(slot.as_ref(), Zeroizing::new("other-account".into())).unwrap();
        assert!(next.load().is_err());
        slot.clear().unwrap();
        assert!(source.load().is_err());
    }

    #[test]
    fn provisioned_account_identity_survives_restart_and_corruption_fails_closed() {
        let root = std::env::temp_dir().join(format!(
            "phenix-managed-registry-{}",
            AccountId::generate().as_uuid()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let _lock = crate::lock_session_root(&root, crate::Ownership::Shared).unwrap();
        let specs = vec!["openrouter/api".into()];
        let first = provision_accounts(providers::fixture(), &root, &specs).unwrap();
        let second = provision_accounts(providers::fixture(), &root, &specs).unwrap();
        assert_eq!(first, second);
        assert!(
            provision_accounts(providers::fixture(), &root, &["anonymous/api".into()]).is_err()
        );
        let registry = root.join(".accounts/openrouter.api.uuid");
        std::fs::write(&registry, "invalid").unwrap();
        assert!(provision_accounts(providers::fixture(), &root, &specs).is_err());
        drop(_lock);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[test]
#[cfg(target_os = "linux")]
fn project_access_keeps_granted_authentication_and_rejects_key_import_for_browser_login() {
    let accounts: Vec<_> = ["openai/api", "openai/chatgpt", "openrouter/api"]
        .iter()
        .map(|pair| format!("{pair}/{}", Uuid::new_v4()))
        .collect();
    let mut host = Host::new(
        providers::fixture(),
        Some(&AccountStore::new("keyring", None).unwrap()),
        &accounts,
        &[],
        Limits::default(),
    )
    .unwrap();
    let before = host.providers().unwrap();
    let capabilities = host.capabilities().unwrap();
    let grants = crate::fixture_grants(&[
        "--workspace",
        std::env::current_dir().unwrap().to_str().unwrap(),
    ]);
    host.project = Some(project::directory(&grants, true).unwrap());
    assert_eq!(host.providers().unwrap(), before);
    assert_eq!(host.capabilities().unwrap(), capabilities);
    let account = host.grants[1].selector.clone();
    assert_eq!(capabilities["profiles"][1]["import"], false);
    assert!(
        host.import(account, Zeroizing::new("not-a-token".into()))
            .is_err()
    );
    assert!(host.auth_begin("openai", "api", "chatgpt-sign-in").is_err());
    assert!(host.auth_begin("openai", "chatgpt", "api-key").is_err());
    assert!(host.auth_poll("openai", "chatgpt", "stale").is_err());
    let openai = before["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "openai")
        .unwrap();
    let connections = openai["connections"].as_array().unwrap();
    assert!(connections.iter().any(|c| c["id"] == "chatgpt"
        && c["label"] == "ChatGPT plan"
        && c["auth_methods"][0]["kind"] == "OAuthAuthorizationCode"));
    assert!(
        connections
            .iter()
            .any(|c| c["id"] == "api" && c["auth_methods"][0]["kind"] == "ApiKey")
    );
    // A sign-in that issues a key is offered next to entering one.
    let openrouter = before["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "openrouter")
        .unwrap();
    let methods = openrouter["connections"][0]["auth_methods"]
        .as_array()
        .unwrap();
    assert_eq!(methods[0]["id"], "openrouter-sign-in");
    assert_eq!(methods[1]["kind"], "ApiKey");
    assert_eq!(capabilities["profiles"][2]["import"], true);
    let begun = host
        .auth_begin("openrouter", "api", "openrouter-sign-in")
        .unwrap();
    let attempt = begun["OpenBrowser"]["attempt_id"].as_str().unwrap();
    assert_eq!(
        host.auth_poll("openrouter", "api", attempt).unwrap(),
        "Pending"
    );
    // A second sign-in for the account cancels the first and says so. Other
    // accounts are not affected.
    struct Waiting;
    impl PendingSignIn for Waiting {
        fn poll(&mut self) -> Result<Progress, SecretError> {
            Ok(Progress::Waiting)
        }
    }
    host.attempts.push(Attempt {
        id: "other".into(),
        selector: host.grants[1].selector.clone(),
        pending: Some(Box::new(Waiting)),
    });
    let again = host
        .auth_begin("openrouter", "api", "openrouter-sign-in")
        .unwrap();
    let poll = |host: &mut Host, id: &str| host.auth_poll("openrouter", "api", id);
    assert_eq!(poll(&mut host, attempt).unwrap(), "Cancelled");
    assert!(poll(&mut host, attempt).is_err());
    assert_eq!(
        host.auth_poll("openai", "chatgpt", "other").unwrap(),
        "Pending"
    );
    let attempt = again["OpenBrowser"]["attempt_id"].as_str().unwrap();
    assert_eq!(poll(&mut host, attempt).unwrap(), "Pending");
    host.auth_cancel("openrouter", "api", attempt).unwrap();
    assert!(host.auth_poll("openrouter", "api", attempt).is_err());
}

#[test]
fn a_keyless_connection_reports_readiness_only_if_granted() {
    let offers = ["anonymous/api/chat-completions/model".to_owned()];
    let mut host = Host::new(providers::fixture(), None, &[], &offers, Limits::default()).unwrap();
    let status = host.status("anonymous", "api").unwrap();
    assert_eq!(status["readiness"]["ready"], true);
    assert_eq!(status["profiles"], json!([]));
    assert!(host.status("claude-code", "local").is_err());
}

#[test]
fn a_grant_of_every_model_covers_its_connection_only() {
    let host = |spec: &str| {
        let specs = [spec.to_owned()];
        Host::new(providers::fixture(), None, &[], &specs, Limits::default()).unwrap()
    };
    let offer = |provider: &str, id: &str| {
        json!({"anonymous": true, "provider_id": provider, "connection_id": "api",
            "protocol_id": "chat-completions", "model_id": id})
    };
    let mut open = host("anonymous/api/chat-completions/*");
    let mut one = host("anonymous/api/chat-completions/model");
    let new = offer("anonymous", "new");
    assert!(open.select(new.clone()).is_ok());
    assert!(one.select(new.clone()).is_err());
    let mut leveled = new.clone();
    leveled["effort"] = json!("high");
    let effort = |selection: Value| open.select(selection).ok().and_then(|found| found.effort);
    assert_eq!(effort(leveled.clone()).as_deref(), Some("high"));
    assert_eq!(effort(new.clone()), None);
    for bad in [json!("--resume"), json!(""), json!(3), json!(null)] {
        leveled["effort"] = bad;
        assert!(open.select(leveled.clone()).is_err());
    }
    assert!(one.anonymous_catalog("anonymous", "api", None).is_err());
    assert!(
        open.anonymous_catalog("claude-code", "local", None)
            .is_err()
    );
    assert!(open.select(offer("openrouter", "new")).is_err());
    let mut extra = new;
    extra["profile_id"] = json!("x");
    assert!(open.select(extra).is_err());
    // The pattern itself is not a model that a client could choose.
    assert!(open.anonymous_models().is_empty());
}

#[test]
fn a_confirmed_model_stays_in_the_catalog() {
    use phenix_provider::{
        Anonymous, ConnectionDefinition, Endpoint, ModelDiscovery, ModelListing,
        ObservationContext, ProtocolDefinition, ProviderDefinition,
    };
    struct Known;
    impl ModelDiscovery for Known {
        fn discover(
            &self,
            _: ObservationContext<'_>,
        ) -> Result<Vec<String>, phenix_graph::Failure> {
            Ok(vec!["new".into()])
        }
        fn unlisted_example(&self) -> Option<&str> {
            Some("Old")
        }
        fn confirm(
            &self,
            name: &str,
            _: ObservationContext<'_>,
        ) -> Result<ModelListing, phenix_graph::Failure> {
            match name {
                "Old" => Ok(ModelListing {
                    label: Some(name.into()),
                    ..ModelListing::from("old-1".to_owned())
                }),
                _ => Err(phenix_graph::Failure::application_message("unknown")),
            }
        }
    }
    let plugins = phenix_launcher::load(&[
        ("protocols", || {
            Ok(Box::new(phenix_provider_openai::protocols()?))
        }),
        ("provider.known", || {
            let protocol = ProtocolDefinition::named("chat-completions", json!({"route": "chat"}))?
                .with_discovery(Known);
            let endpoint = Endpoint::new("https://example.com/v1")?;
            let connection = ConnectionDefinition::new("api", endpoint, Anonymous, vec![protocol])?;
            Ok(Box::new(ProviderDefinition::new(
                "known",
                vec![connection],
            )?))
        }),
    ])
    .unwrap();
    let plugins: Plugins = Box::leak(Box::new(plugins));
    let root = std::env::temp_dir().join(format!("phenix-unlisted-{}", Uuid::new_v4()));
    let host = || {
        let specs = ["known/api/chat-completions/*".to_owned()];
        let mut host = Host::new(plugins, None, &[], &specs, Limits::default()).unwrap();
        let sessions = Sessions {
            root: root.clone(),
            limits: TurnLimits::default(),
            service: Service::default(),
            project: None,
            classes: None,
        };
        host.enable_sessions(sessions, None);
        host
    };
    let ids = |catalog: Value| -> Vec<Value> {
        let models = catalog["models"].as_array().unwrap();
        models.iter().map(|model| model["label"].clone()).collect()
    };
    let mut first = host();
    let catalog = first.anonymous_catalog("known", "api", None).unwrap();
    assert_eq!(catalog["unlisted_example"], "Old");
    assert_eq!(ids(catalog), ["new"]);
    let refused = first.anonymous_catalog("known", "api", Some("Odd"));
    assert_eq!(refused.unwrap_err().data["reason"], "UnlistedModel");
    for _ in 0..2 {
        let catalog = first
            .anonymous_catalog("known", "api", Some("Old"))
            .unwrap();
        assert_eq!(ids(catalog), ["new", "Old"]);
    }
    assert_eq!(
        ids(host().anonymous_catalog("known", "api", None).unwrap()),
        ["new", "Old"]
    );
    // An agent can use them, and their efforts, before any client asks for the list.
    let offers = host().offers();
    let offered: Vec<_> = offers.iter().map(|(model, _)| model.id.as_str()).collect();
    let name = |id: &str| format!("known/api/chat-completions/{id}");
    assert_eq!(offered, [name("new"), name("old-1")]);
    fs::remove_dir_all(&root).unwrap();
}
