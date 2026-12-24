//! Sign-in that a connection offers instead of a key the user pastes.
use phenix_credentials::{SecretError, SecretSource, SecretStore};
use std::sync::Arc;
use uuid::Uuid;

/// Declared by a provider with `ConnectionDefinition::with_sign_in`. The host
/// chooses where the account's credential is stored.
pub trait SignIn: Send + Sync {
    /// Stable method ID, for example `chatgpt-sign-in`.
    fn method(&self) -> &str;
    /// What the user sees, for example "Sign in with ChatGPT".
    fn label(&self) -> &str;
    /// Open one account. `id` stays the same across restarts.
    fn account(&self, slot: Arc<dyn SecretStore>, id: Uuid) -> Arc<dyn SignInAccount>;
}

/// One verified sign-in and read access to its current credential.
pub struct SignedIn {
    /// Changes with every new sign-in, not when a token is refreshed.
    pub enrollment: Uuid,
    pub credential: Arc<dyn SecretSource>,
}

pub trait SignInAccount: Send + Sync {
    /// Start a sign-in and return the page to open in the user's browser.
    fn begin(&self) -> Result<(Box<dyn SignInAttempt>, String), SecretError>;
    /// `None` means that nobody is signed in, as opposed to a store that
    /// cannot be read.
    fn signed_in(&self) -> Result<Option<SignedIn>, SecretError>;
    /// Always removes the local credential. The result says whether the
    /// provider confirmed the sign-out.
    fn sign_out(&self) -> Result<bool, SecretError>;
}

/// A sign-in waiting for the user. Dropping it cancels the sign-in.
pub trait SignInAttempt: Send {
    fn poll(&mut self) -> Result<SignInProgress, SecretError>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignInProgress {
    Waiting,
    Expired,
    Complete,
}
