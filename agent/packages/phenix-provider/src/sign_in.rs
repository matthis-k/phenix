//! Browser sign-in, declared by a connection and run by the host. A provider
//! either issues an ordinary key, or keeps renewable tokens of its own.
use crate::AccountId;
use phenix_credentials::{SecretError, SecretSource, SecretStore};
use std::sync::Arc;
use uuid::Uuid;
use zeroize::Zeroizing;

pub enum Progress {
    Waiting,
    Expired,
    /// The provider's session is saved.
    Complete,
    /// An issued key. The host verifies and saves it like an entered one.
    Key(Zeroizing<String>),
}

/// One attempt. Dropping it closes its callback listener.
pub trait PendingSignIn: Send {
    /// Called repeatedly until the attempt ends. Must not wait for the user.
    fn poll(&mut self) -> Result<Progress, SecretError>;
}

/// An attempt and the URL that the user opens.
pub type Begun = (Box<dyn PendingSignIn>, String);

/// Obtains a key for the connection, next to entering one.
pub trait KeySignIn: Send + Sync {
    fn begin(&self) -> Result<Begun, SecretError>;
}

/// One verified enrollment and read access to its current token.
pub type Pin = (Uuid, Arc<dyn SecretSource>);

/// One account whose credential slot belongs to the provider's sign-in.
pub trait AccountSession: Send + Sync {
    fn begin(&self) -> Result<Begun, SecretError>;

    /// `None` means that nobody is signed in, as opposed to a store that
    /// cannot be read.
    fn pin(&self) -> Result<Option<Pin>, SecretError>;

    /// Whether the provider confirmed it. The local tokens are always cleared.
    fn sign_out(&self) -> Result<bool, SecretError>;
}

/// The connection's sign-in and its presentation.
#[derive(Clone)]
pub struct SignIn {
    id: String,
    label: String,
    kind: Kind,
}

type OpenSession = dyn Fn(Arc<dyn SecretStore>, AccountId) -> Arc<dyn AccountSession> + Send + Sync;

#[derive(Clone)]
enum Kind {
    Key(Arc<dyn KeySignIn>),
    Session(Arc<OpenSession>),
}

impl SignIn {
    /// `label` is the action, such as "Sign in with OpenRouter".
    pub fn for_key(id: &str, label: &str, sign_in: impl KeySignIn + 'static) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: Kind::Key(Arc::new(sign_in)),
        }
    }

    /// Replaces entering a key for this connection.
    pub fn for_session(
        id: &str,
        label: &str,
        open: impl Fn(Arc<dyn SecretStore>, AccountId) -> Arc<dyn AccountSession>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: Kind::Session(Arc::new(open)),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    /// The session of one account, unless this sign-in issues ordinary keys.
    /// Create one per account: it coordinates token renewal.
    pub fn session(
        &self,
        slot: Arc<dyn SecretStore>,
        account: AccountId,
    ) -> Option<Arc<dyn AccountSession>> {
        match &self.kind {
            Kind::Key(_) => None,
            Kind::Session(open) => Some(open(slot, account)),
        }
    }

    /// Whether accounts keep their own session instead of a key.
    pub fn owns_credential(&self) -> bool {
        matches!(self.kind, Kind::Session(_))
    }

    pub fn key(&self) -> Option<&dyn KeySignIn> {
        match &self.kind {
            Kind::Key(sign_in) => Some(sign_in.as_ref()),
            Kind::Session(_) => None,
        }
    }
}
