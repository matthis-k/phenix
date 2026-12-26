//! Sign in with ChatGPT for an open-source native client.
//!
//! The standard OIDC client assumes the client ID is known at authorization.
//! OpenAI issues it at the callback and requires an extra host ID and resource.
//! Keep those fields here, use openidconnect for PKCE and signed claims, and
//! keep the callback open until the exact verified account is saved.
//! <https://developers.openai.com/siwc/token-sharing-open-source/sign-in>
use phenix_credentials::{
    IssuerProblem, SecretError, SecretSource, SecretStore,
    oauth::{CallbackError, GeneratedPkce, LoopbackHost, OAuthLoopbackListener},
};
use phenix_provider::sign_in::{AccountSession, Begun, PendingSignIn, Pin, Progress};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;
use zeroize::Zeroizing;

mod oauth_oidc;
mod siwc;
pub(super) mod siwc_models;
mod siwc_transport;
mod siwc_verified;

use SecretError::{InvalidEncoding, InvalidOAuthCallback, OAuthExchangeFailed, Unavailable};
use siwc::{AuthorizationAttempt, Registration};
use siwc_transport::{TransportError, exchange_token, issuer_jwks};
use siwc_verified::{
    TokenEnvelope, VerificationError, refresh_form, verify_chatgpt_identity,
    verify_chatgpt_persisted_identity,
};

pub const METHOD: &str = "chatgpt-sign-in";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    host: Uuid,
    client: String,
    subject: Option<String>,
    login: Option<Login>,
}

#[derive(Serialize, Deserialize)]
struct Login {
    enrollment: Uuid,
    nonce: String,
    expires: u64,
    tokens: TokenEnvelope,
}

fn exchange_problem(problem: TransportError) -> SecretError {
    match problem {
        TransportError::Rejected => OAuthExchangeFailed,
        other => issuer_problem(other, "sign-in tokens"),
    }
}

/// These keys are public, so a refusal says nothing about the account.
fn keys_problem(problem: TransportError) -> SecretError {
    issuer_problem(problem, "signing keys")
}

fn issuer_problem(problem: TransportError, part: &'static str) -> SecretError {
    SecretError::Issuer(match problem {
        TransportError::Network | TransportError::Timeout | TransportError::Tls => {
            IssuerProblem::Unreachable
        }
        TransportError::HttpStatus(status) => IssuerProblem::Status(status),
        _ => IssuerProblem::Answer(part),
    })
}

fn identity_problem(problem: VerificationError) -> SecretError {
    SecretError::Issuer(IssuerProblem::Answer(match problem {
        VerificationError::InvalidTokenResponse => "sign-in tokens",
        VerificationError::InvalidJwks => "signing keys",
        VerificationError::InvalidIdToken => "identity token",
        VerificationError::MissingPlanPermission => "permission to use the plan",
        VerificationError::IncorrectAccount => "account",
    }))
}

fn now() -> Result<u64, SecretError> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Unavailable)?
        .as_secs())
}

/// Share this coordinator between every model and catalog in one account.
/// Other processes may use the account too, so a renewal also holds the slot: the
/// issuer accepts each refresh token once.
#[derive(Clone)]
pub struct Account {
    slot: Arc<dyn SecretStore>,
    operation: Arc<Mutex<()>>,
    host: Uuid,
}

/// The right to change the account, in this process and among all.
type Turn<'a> = (MutexGuard<'a, ()>, Option<std::fs::File>);

impl Account {
    pub fn new(slot: Arc<dyn SecretStore>, host: Uuid) -> Self {
        Self {
            slot,
            operation: Arc::default(),
            host,
        }
    }

    fn turn(&self) -> Result<Turn<'_>, SecretError> {
        let guard = self.operation.lock().map_err(|_| Unavailable)?;
        Ok((guard, self.slot.hold()?))
    }

    fn read(&self) -> Result<Option<Record>, SecretError> {
        let Some(raw) = self.slot.lookup()? else {
            return Ok(None);
        };
        let record: Record = serde_json::from_str(&raw).map_err(|_| InvalidEncoding)?;
        if record.host != self.host
            || record.client.is_empty()
            || record.client == "dynamic_agent_client"
        {
            return Err(InvalidEncoding);
        }
        Ok(Some(record))
    }

    fn write(&self, record: &Record) -> Result<(), SecretError> {
        self.slot.save(Zeroizing::new(
            serde_json::to_string(record).map_err(|_| InvalidEncoding)?,
        ))
    }

    /// The registration that a new sign-in continues. One that cannot be used,
    /// for example of another host, must not prevent signing in again.
    fn registration(&self) -> Result<Option<Record>, SecretError> {
        match self.read() {
            Err(InvalidEncoding) => Ok(None),
            result => result,
        }
    }
}

impl AccountSession for Account {
    /// Keep identity hints and bearer tokens out of the ACP browser URL.
    fn begin(&self) -> Result<Begun, SecretError> {
        let _guard = self.operation.lock().map_err(|_| Unavailable)?;
        let saved = self.registration()?;
        let listener = OAuthLoopbackListener::bind(LoopbackHost::Address, Duration::from_secs(300))
            .map_err(|_| Unavailable)?;
        let pending = Pending {
            account: self.clone(),
            host_id: self.host.urn().to_string(),
            redirect: listener.redirect_uri(),
            listener,
            pkce: GeneratedPkce::new(),
            client: saved.as_ref().map(|record| record.client.clone()),
            enrollment: saved.and_then(|record| record.login.map(|login| login.enrollment)),
        };
        let url = pending
            .attempt()
            .authorization_url()
            .map_err(|_| InvalidOAuthCallback)?;
        Ok((Box::new(pending), url))
    }

    fn pin(&self) -> Result<Option<Pin>, SecretError> {
        let _guard = self.operation.lock().map_err(|_| Unavailable)?;
        let Some(record) = self.read()? else {
            return Ok(None);
        };
        let Some(login) = record.login else {
            return Ok(None);
        };
        let enrollment = login.enrollment;
        Ok(Some((
            enrollment,
            Arc::new(Access {
                account: self.clone(),
                enrollment,
                client: record.client,
                subject: record.subject.ok_or(Unavailable)?,
            }),
        )))
    }

    /// Always clear local tokens, retaining just the registration for reauthorization.
    fn sign_out(&self) -> Result<bool, SecretError> {
        let _turn = self.turn()?;
        let mut record = self.read()?.ok_or(Unavailable)?;
        let Some(login) = record.login.take() else {
            return Ok(true);
        };
        let remote =
            siwc_transport::revoke_renewable_session(&login.tokens.refresh_token, &record.client)
                .is_ok();
        self.write(&record)?;
        Ok(remote)
    }
}

struct Pending {
    account: Account,
    host_id: String,
    redirect: String,
    listener: OAuthLoopbackListener,
    pkce: GeneratedPkce,
    client: Option<String>,
    enrollment: Option<Uuid>,
}

impl PendingSignIn for Pending {
    fn poll(&mut self) -> Result<Progress, SecretError> {
        let callback = match self.listener.poll() {
            Ok(Some(request)) => request,
            Ok(None) => return Ok(Progress::Waiting),
            Err(CallbackError::Expired) => return Ok(Progress::Expired),
            Err(_) => return Err(InvalidOAuthCallback),
        };
        match self.complete(callback.uri()) {
            Ok(_) => {
                let _ = callback.confirm();
                Ok(Progress::Complete)
            }
            Err(error) => {
                let _ = callback.reject();
                Err(error)
            }
        }
    }
}

impl Pending {
    fn attempt(&self) -> AuthorizationAttempt<'_> {
        AuthorizationAttempt {
            registration: match &self.client {
                Some(client) => Registration::Returning {
                    issued_client_id: client,
                    id_token_hint: None,
                    login_hint: None,
                },
                None => Registration::First { app_name: "Phenix" },
            },
            host_id: &self.host_id,
            redirect_uri: &self.redirect,
            state: self.pkce.state(),
            nonce: self.pkce.nonce(),
            pkce_challenge: self.pkce.challenge(),
        }
    }

    fn complete(&self, uri: &str) -> Result<siwc_verified::VerifiedChatGptIdentity, SecretError> {
        let callback = self
            .attempt()
            .accept_callback(uri)
            .map_err(|_| InvalidOAuthCallback)?;
        let client = callback.issued_client_id().to_owned();
        let form = callback
            .exchange_form(self.pkce.verifier())
            .map_err(|_| InvalidOAuthCallback)?;
        let _turn = self.account.turn()?;
        let saved = self.account.registration()?;
        if saved.as_ref().map(|r| &r.client) != self.client.as_ref()
            || saved
                .as_ref()
                .and_then(|r| r.login.as_ref())
                .map(|l| l.enrollment)
                != self.enrollment
        {
            return Err(Unavailable);
        }
        let record = match saved {
            Some(record) => record,
            None => {
                // A failed code exchange must not create another dynamic agent on retry.
                let registration = Record {
                    host: self.account.host,
                    client,
                    subject: None,
                    login: None,
                };
                self.account.write(&registration)?;
                registration
            }
        };
        let tokens = exchange_token(&form).map_err(exchange_problem)?;
        let jwks = issuer_jwks().map_err(keys_problem)?;
        self.account
            .enroll(record, self.pkce.nonce(), tokens, &jwks)
    }
}

impl Account {
    fn enroll(
        &self,
        mut record: Record,
        nonce: &str,
        tokens: TokenEnvelope,
        keys: &[u8],
    ) -> Result<siwc_verified::VerifiedChatGptIdentity, SecretError> {
        let identity = verify_chatgpt_identity(
            &tokens,
            keys,
            &record.client,
            nonce,
            record.subject.as_deref(),
        )
        .map_err(identity_problem)?;
        debug_assert_eq!(record.client, identity.issued_client_id());
        record.subject = Some(identity.subject().to_owned());
        record.login = Some(Login {
            enrollment: Uuid::new_v4(),
            nonce: nonce.to_owned(),
            expires: now()?.saturating_add(tokens.expires_in),
            tokens,
        });
        self.write(&record)?;
        Ok(identity)
    }
}

struct Access {
    account: Account,
    enrollment: Uuid,
    client: String,
    subject: String,
}

impl SecretSource for Access {
    fn load(&self) -> Result<Zeroizing<String>, SecretError> {
        let _turn = self.account.turn()?;
        let mut record = self.account.read()?.ok_or(Unavailable)?;
        let login = record.login.as_mut().ok_or(Unavailable)?;
        if login.enrollment != self.enrollment
            || record.client != self.client
            || record.subject.as_ref() != Some(&self.subject)
        {
            return Err(Unavailable);
        }
        siwc::require_token_granted_plan_scope(&login.tokens.granted_scope)
            .map_err(|_| Unavailable)?;
        let now = now()?;
        if login.expires <= now.saturating_add(60) {
            let form = Zeroizing::new(
                refresh_form(&record.client, &login.tokens.refresh_token)
                    .map_err(|_| InvalidEncoding)?,
            );
            let jwks = issuer_jwks().map_err(keys_problem)?;
            let tokens = exchange_token(&form).map_err(exchange_problem)?;
            verify_chatgpt_persisted_identity(
                &tokens,
                &jwks,
                &record.client,
                &login.nonce,
                &self.subject,
            )
            .map_err(identity_problem)?;
            login.expires = now.saturating_add(tokens.expires_in);
            login.tokens = tokens;
            let value = Zeroizing::new(login.tokens.access_token.clone());
            self.account.write(&record)?;
            return Ok(value);
        }
        Ok(Zeroizing::new(login.tokens.access_token.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_credentials::MemorySecret;
    // Signed offline with a disposable RSA key. Only the public key and
    // test token are retained. The test exercises the real OIDC verifier.
    const KEYS:&[u8]=br#"{"keys":[{"kty":"RSA","alg":"RS256","use":"sig","kid":"fixture","n":"k8e3oCq3J0gjnw0so8cHluwRy2A6tPy2-q-pmm80IDiAQInb05Xig90bMzCYi_4VwlKHtc1R3ffujGQhfmUTgwkEyBLqnum-Oa-Ei3kkMPVf7D-kl0Ymw0iqDc-qMheO-ZsT0WALXFT1owbyH5DpNJFGU3dLd9sA2dI5pA4DL3kagbtrDC9D6FjR211PXO7gvuXyfibhA1AtvQ8VlV2diCMBCouuIS2SPzfX-yx4txJb1mGBIV1pSWylkCFsADoE0F2sHGGVkyptl_JQN6AT-X6Dls74yrD2n42WXX664CmRsxt2OpS6c6dCwcr2qlvl1VcUFoL5h51mGL855nJ5pw","e":"AQAB"}]}"#;
    const JWT: &str = "eyJraWQiOiJmaXh0dXJlIiwiYWxnIjoiUlMyNTYiLCJ0eXAiOiJKV1QifQ.eyJpc3MiOiJodHRwczovL2F1dGgub3BlbmFpLmNvbSIsInN1YiI6ImFjY291bnQtc3ViamVjdCIsImF1ZCI6Imlzc3VlZC1pZCIsImV4cCI6NDEwMjQ0NDgwMCwiaWF0IjoxNzY3MjI1NjAwLCJub25jZSI6InNpZ25lZC10ZXN0LW5vbmNlLTAxMjM0NTY3ODkwMTIzNDUifQ.Zg0gfrJb4Au1AjvhO6XUUS6FADigZK6o7RQP_LaMKNaZkFBOKtVxRGcvvoDtxvgL2aKqsqYCr398a8q6NKhkbtKS5jAZWa62U8EpoybvBpxhnGavylfoA2nbdCZPTenlu_c-eGmcxBcAugmZiF6lxAhJZbfO9QhlnPHtbqAVXGneK6qurRsXoJUF29oeArosLEKa6iliCzEKggh0fvCC_HoYTJjRbStapqfCVBdy9gRS3lW1p3kvKTjJ2OcEVKFnUn4ahIZPyGmxjptctGrxX4RzIu7xsb7VzCm-rSHdmSgu4fe178hQo-Vp0Cdt6pAb9nwQpQFUgESPWv4n8yo8Jg";
    const NONCE: &str = "signed-test-nonce-0123456789012345";

    fn envelope() -> TokenEnvelope {
        TokenEnvelope {
            access_token: "access-fixture".into(),
            refresh_token: "refresh-fixture".into(),
            id_token: JWT.into(),
            expires_in: 3600,
            granted_scope: "openid chatgpt.tokens.use.direct".into(),
        }
    }

    #[test]
    fn verify_then_save_before_use_and_invalidate_old_enrollments() {
        let slot = Arc::new(MemorySecret::new(Zeroizing::new(String::new())));
        let account = Account::new(slot.clone(), Uuid::new_v4());
        let registration = || Record {
            host: account.host,
            client: "issued-id".into(),
            subject: None,
            login: None,
        };
        account.write(&registration()).unwrap();
        assert!(account.pin().unwrap().is_none());
        assert!(
            account
                .enroll(
                    registration(),
                    "wrong-nonce-0123456789012345",
                    envelope(),
                    KEYS
                )
                .is_err()
        );
        let mut no_scope = envelope();
        no_scope.granted_scope = "openid".into();
        assert!(
            account
                .enroll(registration(), NONCE, no_scope, KEYS)
                .is_err()
        );
        assert!(account.pin().unwrap().is_none());
        account
            .enroll(registration(), NONCE, envelope(), KEYS)
            .unwrap();
        let (id, source) = account.pin().unwrap().unwrap();
        assert_eq!(source.load().unwrap().as_str(), "access-fixture");
        let (pending, url) = account.begin().unwrap();
        assert!(url.contains("client_id=issued-id") && !url.contains("agent_name_hint"));
        assert!(!url.contains(JWT) && !url.contains("fixture"));
        drop(pending);
        let mut wrong = registration();
        wrong.subject = Some("different-subject".into());
        assert!(account.enroll(wrong, NONCE, envelope(), KEYS).is_err());
        assert_eq!(account.pin().unwrap().unwrap().0, id);
        account
            .enroll(registration(), NONCE, envelope(), KEYS)
            .unwrap();
        assert_ne!(account.pin().unwrap().unwrap().0, id);
        assert!(source.load().is_err());
        // What another host saved is not used, and does not block a sign-in.
        let other = Account::new(slot.clone(), Uuid::new_v4());
        assert!(other.pin().is_err());
        assert!(other.begin().unwrap().1.contains("agent_name_hint"));
        slot.clear().unwrap();
        assert!(account.pin().is_err());
    }

    #[test]
    fn real_loopback_callback_remains_unverified_until_provider_oidc() {
        use std::{
            io::{Read, Write},
            net::TcpStream,
        };

        let generated = GeneratedPkce::new();
        let mut listener =
            OAuthLoopbackListener::bind(LoopbackHost::Address, Duration::from_secs(30)).unwrap();
        let redirect_uri = listener.redirect_uri();
        let attempt = AuthorizationAttempt {
            registration: Registration::First { app_name: "Phenix" },
            host_id: "urn:uuid:123e4567-e89b-12d3-a456-426614174000",
            redirect_uri: &redirect_uri,
            state: generated.state(),
            nonce: generated.nonce(),
            pkce_challenge: generated.challenge(),
        };
        assert!(attempt.authorization_url().unwrap().starts_with("https://"));
        let callback_uri = format!(
            "{redirect_uri}?state={}&code=short-lived-code&client_id=oaiapp_issued",
            generated.state()
        );
        let host = redirect_uri
            .strip_prefix("http://")
            .unwrap()
            .split('/')
            .next()
            .unwrap();
        let target = callback_uri
            .strip_prefix(&format!("http://{host}"))
            .unwrap();
        let mut browser = TcpStream::connect(host).unwrap();
        write!(browser, "GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let candidate = listener.poll().unwrap().unwrap();
        let correlated = attempt.accept_callback(candidate.uri()).unwrap();
        assert_eq!(correlated.issued_client_id(), "oaiapp_issued");
        let form = correlated.exchange_form(generated.verifier()).unwrap();
        assert!(form.contains("grant_type=authorization_code"));
        assert!(!form.contains("client_secret"));

        // State correlation and a code are not OIDC proof: the browser must
        // not see a successful sign-in before the verified provider finishes.
        candidate.reject().unwrap();
        let mut result = String::new();
        browser.read_to_string(&mut result).unwrap();
        assert!(result.starts_with("HTTP/1.1 400 Bad Request"));
        assert!(!result.contains("short-lived-code"));
    }
}
