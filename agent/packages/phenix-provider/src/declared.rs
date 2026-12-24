//! A provider declared as data instead of Rust.
use crate::{
    Anonymous, ApiKey, ConnectionDefinition, Endpoint, ProtocolDefinition, ProviderDefinition,
};
use phenix_graph::Failure;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    id: String,
    /// What a request draws from, such as "Groq API".
    label: Option<String>,
    endpoint: String,
    auth: Auth,
    /// Protocol IDs to options for the plugin offering them.
    protocol: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Auth {
    Bearer,
    Anonymous,
    /// An API key sent in the named header.
    Header(String),
}

/// Plugin entry point: a provider with one connection, `api`, described by JSON.
pub fn declared(options: &str) -> Result<ProviderDefinition, Failure> {
    let Options {
        id,
        label,
        endpoint,
        auth,
        protocol,
    } = serde_json::from_str(options)
        .map_err(|error| Failure::application_message(error.to_string()))?;
    let endpoint = Endpoint::new(&endpoint)?;
    let protocols = protocol
        .into_iter()
        .map(|(id, options)| ProtocolDefinition::named(&id, options))
        .collect::<Result<_, _>>()?;
    let mut connection = match auth {
        Auth::Bearer => ConnectionDefinition::new("api", endpoint, ApiKey::bearer(), protocols),
        Auth::Anonymous => ConnectionDefinition::new("api", endpoint, Anonymous, protocols),
        Auth::Header(name) => {
            ConnectionDefinition::new("api", endpoint, ApiKey::header(&name)?, protocols)
        }
    }?;
    if let Some(label) = label {
        connection = connection.with_label(&label);
    }
    ProviderDefinition::new(&id, vec![connection])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_describe_one_provider() {
        let provider = |auth: &str| {
            declared(&format!(
                r#"{{"id": "x", "endpoint": "https://example.com/v1", "auth": {auth},
                    "protocol": {{"chat-completions": {{"route": "chat"}}}}}}"#
            ))
        };
        for auth in [
            r#""bearer""#,
            r#""anonymous""#,
            r#"{"header": "x-api-key"}"#,
        ] {
            let definition = provider(auth).unwrap();
            assert_eq!(definition.connection_ids().collect::<Vec<_>>(), ["api"]);
        }
        for (options, reason) in [
            (provider(r#""none""#), "unknown variant `none`"),
            (declared("{}"), "missing field `id`"),
            (
                declared(r#"{"id": "x", "typo": 1}"#),
                "unknown field `typo`",
            ),
        ] {
            let error = options.err().unwrap().to_string();
            assert!(error.contains(reason), "{error}");
        }
    }
}
