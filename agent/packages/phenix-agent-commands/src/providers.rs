//! The providers declared by the loaded plugins. Protocol implementation and
//! credentials are independent; no provider-specific branch runs in the graph.
use phenix_graph::Failure;
use phenix_plugin::{Contribution, PluginSet};
use phenix_provider::{ProviderDefinition, ProviderFactory};
use std::collections::BTreeSet;

/// Two plugins must not declare one provider, and a loaded plugin must offer
/// every protocol a provider names.
pub fn check(plugins: &PluginSet) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    for snapshot in plugins.snapshots() {
        for (_, kind, id) in snapshot.keys() {
            if kind != ProviderDefinition::KIND {
                continue;
            }
            let failed = |error: &dyn std::fmt::Display| {
                format!("plugin {:?}: provider {id:?}: {error}", snapshot.name())
            };
            if !ids.insert(id.to_owned()) {
                return Err(failed(&"already declared by another plugin"));
            }
            let definition = snapshot
                .get::<ProviderDefinition>(id)
                .ok_or_else(|| failed(&"unexpected contribution type"))?;
            for connection in definition.connection_ids() {
                ProviderFactory::select(plugins, snapshot.name(), id, connection)
                    .map_err(|error| failed(&error))?;
            }
        }
    }
    Ok(())
}

/// Report actual loaded declarations, not a second list of provider names.
/// Presence describes host configuration, not remote authentication or
/// verified model-level compatibility.
pub fn ids(plugins: &PluginSet) -> Vec<String> {
    let mut ids = Vec::new();
    for snapshot in plugins.snapshots() {
        for (_, kind, id) in snapshot.keys() {
            if kind == ProviderDefinition::KIND {
                ids.push(id.to_owned());
            }
        }
    }
    ids.sort();
    ids
}

/// Declaration metadata for management clients; never a model offer or
/// verified account. Iterate actual loaded revisions instead of an ID table.
pub fn descriptions(plugins: &PluginSet) -> Result<serde_json::Value, Failure> {
    let mut providers = Vec::new();
    for snapshot in plugins.snapshots() {
        for (_, kind, id) in snapshot.keys() {
            if kind != ProviderDefinition::KIND {
                continue;
            }
            let definition = snapshot
                .get::<ProviderDefinition>(id)
                .ok_or_else(|| Failure::application_message("provider missing"))?;
            let mut connections = Vec::new();
            for connection in definition.connection_ids() {
                let factory = ProviderFactory::select(plugins, snapshot.name(), id, connection)?;
                connections.push(serde_json::json!({
                    "id": connection,
                    "label": factory.label(),
                    "protocols": factory.protocol_ids().collect::<Vec<_>>(),
                    "requires_credential": factory.requires_credential(),
                    "supports_credential_verification": factory.supports_credential_verification(),
                    "reports_usage": factory.reports_usage(),
                }));
            }
            providers.push(serde_json::json!({
                "id": id,
                "plugin": snapshot.name(),
                "revision": snapshot.revision(),
                "connections": connections,
            }));
        }
    }
    Ok(serde_json::Value::Array(providers))
}

pub fn select(plugins: &PluginSet, id: &str, connection: &str) -> Option<ProviderFactory> {
    // A plugin name need not match the provider it contributes.
    let snapshot = plugins
        .snapshots()
        .find(|snapshot| snapshot.get::<ProviderDefinition>(id).is_some())?;
    ProviderFactory::select(plugins, snapshot.name(), id, connection).ok()
}

/// The plugins these tests use, loaded as a launcher would.
#[cfg(test)]
pub fn fixture() -> phenix_launcher::Plugins {
    static PLUGINS: std::sync::OnceLock<PluginSet> = std::sync::OnceLock::new();
    PLUGINS.get_or_init(|| {
        let plugins = phenix_launcher::load(&[
            ("run", || Ok(Box::new(crate::run()?))),
            ("tools.files", || Ok(Box::new(phenix_tools_local::files()?))),
            ("tools.commands", || {
                Ok(Box::new(phenix_tools_local::commands()?))
            }),
            ("protocols", || {
                Ok(Box::new(phenix_provider_openai::protocols()?))
            }),
            ("provider.openai", || {
                Ok(Box::new(phenix_provider_openai::definition()?))
            }),
            ("provider.openrouter", || {
                Ok(Box::new(phenix_provider_openrouter::definition()?))
            }),
            ("provider.anonymous", || {
                Ok(Box::new(phenix_provider::declared(
                    r#"{"id": "anonymous", "endpoint": "https://example.com/v1", "auth": "anonymous",
                        "protocol": {"chat-completions": {"route": "chat"}}}"#,
                )?))
            }),
        ])
        .unwrap();
        check(&plugins).unwrap();
        plugins
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn management_metadata_reports_declared_verification_not_authentication() {
        let catalog = descriptions(fixture()).unwrap();
        let providers = catalog.as_array().unwrap();
        assert_eq!(providers.len(), ids(fixture()).len());
        let connection = |id: &str| {
            &providers
                .iter()
                .find(|provider| provider["id"] == id)
                .unwrap()["connections"][0]
        };
        assert_eq!(connection("openrouter")["requires_credential"], true);
        assert_eq!(
            connection("openrouter")["supports_credential_verification"],
            true
        );
        assert_eq!(
            connection("openai")["supports_credential_verification"],
            true
        );
        assert_eq!(connection("anonymous")["requires_credential"], false);
        assert!(connection("openrouter").get("authenticated").is_none());
        let plan = select(fixture(), "openai", "chatgpt").unwrap();
        assert!(plan.supports_credential_verification());
        assert_eq!(plan.protocol_ids().collect::<Vec<_>>(), vec!["responses"]);
        assert_eq!(
            connection("openai")["protocols"],
            serde_json::json!(["chat-completions"])
        );
    }

    #[test]
    fn a_failed_check_names_the_plugin() {
        use phenix_launcher::{Constructor, load};
        const OPENAI: Constructor = || Ok(Box::new(phenix_provider_openai::definition()?));
        const BASIC: Constructor = || Ok(Box::new(phenix_provider_openai::protocols()?));
        const UNKNOWN_OPTION: Constructor = || {
            Ok(Box::new(phenix_provider::declared(
                r#"{"id": "example", "endpoint": "https://example.com/v1", "auth": "bearer",
                    "protocol": {"chat-completions": {"route": "chat", "typo": 1}}}"#,
            )?))
        };
        assert!(check(&load(&[]).unwrap()).is_ok());
        // A protocol plugin may come after the providers that name it.
        assert!(check(&load(&[("first", OPENAI), ("second", BASIC)]).unwrap()).is_ok());
        for (manifest, reasons) in [
            (
                &[("first", OPENAI)][..],
                [
                    "\"first\"",
                    "\"openai\"",
                    "no loaded plugin offers protocol",
                ],
            ),
            (
                &[("basic", BASIC), ("first", OPENAI), ("second", OPENAI)],
                ["\"second\"", "\"openai\"", "already declared"],
            ),
            (
                &[("basic", BASIC), ("first", UNKNOWN_OPTION)],
                ["\"first\"", "\"example\"", "unknown field `typo`"],
            ),
        ] {
            let error = check(&load(manifest).unwrap()).unwrap_err();
            for reason in reasons {
                assert!(error.contains(reason), "{error}");
            }
        }
    }

    #[test]
    fn provider_names_are_unique_and_selection_is_explicit() {
        let ids = ids(fixture());
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
        for id in ids {
            let selected = select(fixture(), &id, "api").unwrap();
            assert_eq!(selected.plugin_id(), format!("provider.{id}"));
        }
        assert!(select(fixture(), "missing", "api").is_none());
    }
}
