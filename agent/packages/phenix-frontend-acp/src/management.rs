//! The `_phenix` management requests. ACP owns wire decoding; account storage,
//! verification and authority remain in the host that `run` supplies.
use crate::refused;
use agent_client_protocol as acp;
use phenix_sessions::{Account, AccountSelector, Management};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/providers/list", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProviderList {
    scope: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/providers/auth/status", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProviderStatus {
    scope: String,
    provider_id: String,
    connection_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/providers/models", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProviderModels {
    scope: String,
    provider_id: String,
    connection_id: String,
    /// Absent for a connection without an account in Phenix.
    profile_id: Option<String>,
    cursor: Option<String>,
    limit: usize,
    /// The user asked to open a locked keyring for this.
    #[serde(default)]
    unlock: bool,
    /// A model that a connection without an account runs but does not list.
    #[serde(default)]
    name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/providers/usage", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProviderUsage {
    scope: String,
    provider_id: String,
    connection_id: String,
    /// Null for a connection that needs no sign-in in Phenix.
    profile_id: Option<String>,
}

impl ProviderUsage {
    pub(crate) fn account(self) -> acp::Result<Account> {
        let account = Account {
            provider_id: self.provider_id,
            connection_id: self.connection_id,
            profile_id: self.profile_id,
        };
        if self.scope != "user" || !account.valid() {
            return Err(super::invalid("invalid account selector"));
        }
        Ok(account)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/credentials/capabilities", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct Capabilities {}

#[derive(Clone, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/credentials/import", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct Import {
    provider_id: String,
    connection_id: String,
    profile_id: String,
    secret: String,
}

impl std::fmt::Debug for Import {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CredentialImport([redacted])")
    }
}

impl Drop for Import {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/credentials/revoke", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct Revoke {
    provider_id: String,
    connection_id: String,
    profile_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/providers/auth/begin", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct AuthBegin {
    scope: String,
    provider_id: String,
    connection_id: String,
    method_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/providers/auth/poll", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct AuthPoll {
    scope: String,
    provider_id: String,
    connection_id: String,
    attempt_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcRequest)]
#[request(method = "_phenix/providers/auth/cancel", response = Value)]
#[serde(deny_unknown_fields)]
pub(crate) struct AuthCancel {
    scope: String,
    provider_id: String,
    connection_id: String,
    attempt_id: String,
}

pub(crate) enum Request {
    AuthBegin(AuthBegin),
    AuthPoll(AuthPoll),
    AuthCancel(AuthCancel),

    Providers(ProviderList),
    Status(ProviderStatus),
    Models(ProviderModels),
    Capabilities,
    Import(Import),
    Revoke(Revoke),
}

impl Request {
    pub(crate) fn dispatch(self, host: &mut dyn Management) -> acp::Result<Value> {
        match self {
            Self::Providers(request) if request.scope == "user" => {
                host.providers().map_err(refused)
            }
            Self::Status(request) if request.scope == "user" => {
                let selector = AccountSelector {
                    provider_id: request.provider_id,
                    connection_id: request.connection_id,
                    profile_id: "status".into(),
                };
                if !selector.valid() {
                    return Err(super::invalid("invalid provider connection"));
                }
                host.status(&selector.provider_id, &selector.connection_id)
                    .map_err(refused)
            }
            Self::Models(request) if request.scope == "user" => {
                let keyless = request.profile_id.is_none();
                let selector = AccountSelector {
                    provider_id: request.provider_id,
                    connection_id: request.connection_id,
                    profile_id: request.profile_id.unwrap_or_else(|| "keyless".into()),
                };
                let named = request.name.as_deref();
                if !selector.valid()
                    || !(1..=256).contains(&request.limit)
                    || named.is_some_and(|name| {
                        !keyless || name.len() > 128 || name.chars().any(char::is_control)
                    })
                {
                    return Err(super::invalid("invalid model catalog request"));
                }
                if keyless {
                    return host
                        .anonymous_catalog(&selector.provider_id, &selector.connection_id, named)
                        .map_err(refused);
                }
                if request.unlock {
                    host.unlock(&selector).map_err(refused)?;
                }
                host.models(selector, request.cursor.as_deref(), request.limit)
                    .map_err(refused)
            }
            Self::AuthBegin(request) if request.scope == "user" => {
                let selector = AccountSelector {
                    provider_id: request.provider_id,
                    connection_id: request.connection_id,
                    profile_id: request.method_id,
                };
                if !selector.valid() {
                    return Err(super::invalid("invalid authorization selector"));
                }
                host.auth_begin(
                    &selector.provider_id,
                    &selector.connection_id,
                    &selector.profile_id,
                )
                .map_err(refused)
            }
            Self::AuthPoll(request) if request.scope == "user" => {
                let selector = AccountSelector {
                    provider_id: request.provider_id,
                    connection_id: request.connection_id,
                    profile_id: request.attempt_id,
                };
                if !selector.valid() {
                    return Err(super::invalid("invalid authorization selector"));
                }
                host.auth_poll(
                    &selector.provider_id,
                    &selector.connection_id,
                    &selector.profile_id,
                )
                .map_err(refused)
            }
            Self::AuthCancel(request) if request.scope == "user" => {
                let selector = AccountSelector {
                    provider_id: request.provider_id,
                    connection_id: request.connection_id,
                    profile_id: request.attempt_id,
                };
                if !selector.valid() {
                    return Err(super::invalid("invalid authorization selector"));
                }
                host.auth_cancel(
                    &selector.provider_id,
                    &selector.connection_id,
                    &selector.profile_id,
                )
                .map_err(refused)
            }
            Self::Capabilities => host.capabilities().map_err(refused),
            Self::Import(mut request) => {
                let account = AccountSelector {
                    provider_id: std::mem::take(&mut request.provider_id),
                    connection_id: std::mem::take(&mut request.connection_id),
                    profile_id: std::mem::take(&mut request.profile_id),
                };
                let secret = Zeroizing::new(std::mem::take(&mut request.secret));
                if !account.valid()
                    || secret.is_empty()
                    || secret.len() > 16 * 1024
                    || !secret.bytes().all(|byte| byte.is_ascii_graphic())
                {
                    return Err(super::invalid("invalid credential import"));
                }
                host.import(account, secret).map_err(refused)
            }
            Self::Revoke(request) => {
                let account = AccountSelector {
                    provider_id: request.provider_id,
                    connection_id: request.connection_id,
                    profile_id: request.profile_id,
                };
                if !account.valid() {
                    return Err(super::invalid("invalid account selector"));
                }
                host.revoke(account).map_err(refused)
            }
            _ => Err(super::invalid("unsupported management scope")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_sessions::Refusal;
    use serde_json::json;

    #[derive(Default)]
    struct Host {
        imports: usize,
    }

    impl Management for Host {
        fn providers(&mut self) -> Result<Value, Refusal> {
            Ok(json!({"revision": 1, "providers": []}))
        }
        fn capabilities(&mut self) -> Result<Value, Refusal> {
            Ok(json!({"profiles": []}))
        }
        fn status(&mut self, _: &str, _: &str) -> Result<Value, Refusal> {
            Ok(json!({"profiles": []}))
        }
        fn import(&mut self, _: AccountSelector, _: Zeroizing<String>) -> Result<Value, Refusal> {
            self.imports += 1;
            Ok(json!({"ok": true}))
        }
        fn revoke(&mut self, _: AccountSelector) -> Result<Value, Refusal> {
            Ok(json!({"ok": true}))
        }
    }

    #[test]
    fn import_validation_precedes_host_dispatch_and_debug_redacts() {
        let request = |profile: &str, secret: &str| Import {
            provider_id: "provider".into(),
            connection_id: "api".into(),
            profile_id: profile.into(),
            secret: secret.into(),
        };
        let mut host = Host::default();
        assert!(!format!("{:?}", request("personal", "fixture-key")).contains("fixture-key"));
        assert!(
            Request::Import(request("../other", "fixture-key"))
                .dispatch(&mut host)
                .is_err()
        );
        assert!(
            Request::Import(request("personal", "bad\nkey"))
                .dispatch(&mut host)
                .is_err()
        );
        assert_eq!(host.imports, 0);
        assert_eq!(
            Request::Import(request("personal", "fixture-key"))
                .dispatch(&mut host)
                .unwrap()["ok"],
            true
        );
        assert_eq!(host.imports, 1);
    }
}
