//! The models that a key can use. The listing requires a valid key, so it also
//! checks one.
use crate::{VERSION_HEADER, fail};
use phenix_graph::Failure;
use phenix_provider::{
    CredentialVerification, CredentialVerifier, ModelDiscovery, ModelListing, ObservationContext,
};
use phenix_provider_sse::{Error, Request, get_json};
use serde_json::Value;

pub(crate) struct Catalog;

impl Catalog {
    /// `None` if Anthropic rejects the key.
    fn observe(
        &self,
        context: ObservationContext<'_>,
    ) -> Result<Option<Vec<ModelListing>>, Failure> {
        let target = context.authority.target("models")?;
        let mut headers = target.authorize()?.into_headers();
        headers.push(VERSION_HEADER.to_owned().into());
        let headers: Vec<_> = headers.iter().map(|value| value.as_str()).collect();
        // The largest page. The default one leaves models out.
        let endpoint = format!("{}?limit=1000", target.url());
        match get_json(
            Request {
                endpoint: &endpoint,
                body: b"",
                headers: &headers,
                timeout: context.limits.timeout,
                response_bytes: context.limits.response_bytes,
            },
            context.cancelled,
        ) {
            Ok(body) => parse(&body).map(Some),
            Err(Error::Status(401)) => Ok(None),
            Err(error) => Err(Failure::external(format!("Anthropic {error}"), error)),
        }
    }
}

impl CredentialVerifier for Catalog {
    fn verify(&self, context: ObservationContext<'_>) -> Result<CredentialVerification, Failure> {
        Ok(match self.observe(context)? {
            Some(_) => CredentialVerification::Accepted,
            None => CredentialVerification::Rejected,
        })
    }
}

impl ModelDiscovery for Catalog {
    fn discover(&self, context: ObservationContext<'_>) -> Result<Vec<String>, Failure> {
        let models = self.listings(context)?;
        Ok(models.into_iter().map(|model| model.id).collect())
    }

    fn listings(&self, context: ObservationContext<'_>) -> Result<Vec<ModelListing>, Failure> {
        self.observe(context)?
            .ok_or_else(|| fail("Anthropic authentication required"))
    }
}

/// Keeps Anthropic's order: the newest model first. Reads only the fields that
/// Phenix uses, because the SDK's type refuses a model with an unknown shape.
fn parse(body: &[u8]) -> Result<Vec<ModelListing>, Failure> {
    let invalid = || fail("invalid Anthropic model catalog");
    let value: Value = serde_json::from_slice(body).map_err(|_| invalid())?;
    value["data"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .filter(|model| model["lifecycle"] != "retired")
        .map(|model| {
            Ok(ModelListing {
                id: model["id"].as_str().ok_or_else(invalid)?.into(),
                label: model["display_name"].as_str().map(Into::into),
                images: model["capabilities"]["image_input"]["supported"].as_bool(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_names_usable_models_and_their_inputs() {
        let model = |id: &str, lifecycle: &str, capabilities: Value| {
            serde_json::json!({
                "type": "model", "id": id, "display_name": id.to_uppercase(),
                "lifecycle": lifecycle, "capabilities": capabilities
            })
        };
        let sees = serde_json::json!({"image_input": {"supported": true}});
        let body = serde_json::json!({"has_more": false, "data": [
            model("new", "active", sees),
            model("old", "deprecated", Value::Null),
            model("gone", "retired", Value::Null),
        ]});
        let models = parse(body.to_string().as_bytes()).unwrap();
        let shown: Vec<_> = models
            .iter()
            .map(|m| (m.id.as_str(), m.label.as_deref(), m.images))
            .collect();
        assert_eq!(
            shown,
            [("new", Some("NEW"), Some(true)), ("old", Some("OLD"), None)]
        );
        assert!(parse(br#"{"error":{"message":"secret"}}"#).is_err());
    }
}
