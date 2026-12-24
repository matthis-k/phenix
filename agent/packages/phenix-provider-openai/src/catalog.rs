//! Provider-owned model catalog observation. A listing is not proof of
//! inference entitlement, quota, or compatibility with the native Model.
use super::{Limits, fail};
use phenix_graph::Failure;
use phenix_provider::{Authorization, ModelDiscovery, ModelListing, ObservationContext};
use serde_json::Value;
use std::{borrow::Cow, collections::BTreeMap};

/// Catalog format shared by compatible providers. Its route can differ from
/// the inference route; credentials and provider identity are not embedded.
pub struct OpenAiCatalog {
    route: Cow<'static, str>,
}

impl OpenAiCatalog {
    pub fn new(route: impl Into<Cow<'static, str>>) -> Self {
        Self {
            route: route.into(),
        }
    }
}

impl ModelDiscovery for OpenAiCatalog {
    fn discover(&self, context: ObservationContext<'_>) -> Result<Vec<String>, Failure> {
        Ok(ids(self.listings(context)?))
    }

    fn listings(&self, context: ObservationContext<'_>) -> Result<Vec<ModelListing>, Failure> {
        let target = context.authority.target(&self.route)?;
        fetch_models(
            target.url(),
            || target.authorize(),
            context.limits,
            context.cancelled,
        )
    }
}

fn fetch_models(
    url: &str,
    authorize: impl FnOnce() -> Result<Authorization, Failure>,
    limits: Limits,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<ModelListing>, Failure> {
    if cancelled() {
        return Err(fail("model catalog request cancelled"));
    }
    let authorization = authorize()?.into_headers();
    let headers: Vec<_> = authorization.iter().map(|value| value.as_str()).collect();
    let body = phenix_provider_sse::get_json(
        phenix_provider_sse::Request {
            endpoint: url,
            body: b"",
            headers: &headers,
            timeout: limits.timeout,
            response_bytes: limits.response_bytes,
        },
        &cancelled,
    )
    .map_err(|error| fail(error.to_string()))?;
    let models = parse(&body)?;
    if cancelled() {
        return Err(fail("model catalog request cancelled"));
    }
    Ok(models)
}

fn ids(models: Vec<ModelListing>) -> Vec<String> {
    models.into_iter().map(|model| model.id).collect()
}

/// `name`, `type` and the input types are extensions of compatible providers.
/// OpenRouter: <https://openrouter.ai/docs/api/api-reference/models/get-models>
/// OpenCode: <https://opencode.ai/docs/console/api/models>
fn parse(body: &[u8]) -> Result<Vec<ModelListing>, Failure> {
    let invalid = || fail("invalid model catalog response");
    let value: Value = serde_json::from_slice(body).map_err(|_| invalid())?;
    let data = value["data"].as_array().ok_or_else(invalid)?;
    let mut models = BTreeMap::new();
    for entry in data {
        let id = entry["id"]
            .as_str()
            .filter(|id| !id.is_empty() && !id.chars().any(|c| c.is_control() || c.is_whitespace()))
            .ok_or_else(invalid)?;
        // Such catalogs also list models for embeddings and decisions.
        let chat = entry["type"].as_str().is_none_or(|kind| kind == "chat");
        let label = entry["name"]
            .as_str()
            .filter(|name| !name.trim().is_empty() && !name.chars().any(char::is_control));
        let inputs = [
            &entry["modalities"]["input"],
            &entry["architecture"]["input_modalities"],
        ];
        let listing = ModelListing {
            id: id.to_owned(),
            label: label.map(str::to_owned),
            images: inputs
                .into_iter()
                .find_map(Value::as_array)
                .map(|inputs| inputs.iter().any(is_image)),
        };
        if models.insert(listing.id.clone(), (chat, listing)).is_some() {
            return Err(invalid());
        }
    }
    Ok(models
        .into_values()
        .filter_map(|(chat, listing)| chat.then_some(listing))
        .collect())
}

/// A general type, or a media type such as `image/png`.
fn is_image(input: &Value) -> bool {
    input
        .as_str()
        .is_some_and(|input| input.split('/').next() == Some("image"))
}

/// Only the official OpenAI declaration may use this authenticated catalog
/// for enrollment. Compatible public catalogs cannot verify an API key.
pub(super) enum AccountCatalog {
    Api,
    Plan,
}

impl AccountCatalog {
    fn observe(
        &self,
        context: ObservationContext<'_>,
    ) -> Result<Option<Vec<ModelListing>>, Failure> {
        use phenix_provider_sse::{Error, Request, get_json};
        let target = context.authority.target("models")?;
        let headers = target.authorize()?.into_headers();
        let headers: Vec<_> = headers.iter().map(|value| value.as_str()).collect();
        let body = match get_json(
            Request {
                endpoint: target.url(),
                body: b"",
                headers: &headers,
                timeout: context.limits.timeout,
                response_bytes: context.limits.response_bytes,
            },
            context.cancelled,
        ) {
            Ok(body) => body,
            Err(Error::Status(401)) => return Ok(None),
            Err(error) => return Err(Failure::external(format!("OpenAI {error}"), error)),
        };
        self.parse_listings(&body).map(Some)
    }

    fn parse_listings(&self, body: &[u8]) -> Result<Vec<ModelListing>, Failure> {
        match self {
            Self::Api => parse(body),
            Self::Plan => super::chatgpt::siwc_models::parse_chatgpt_models(body)
                .map(|entries| {
                    entries
                        .into_iter()
                        .map(|model| ModelListing {
                            id: model.slug,
                            label: Some(model.display_name),
                            images: None,
                        })
                        .collect()
                })
                .map_err(|_| fail("invalid ChatGPT model catalog")),
        }
    }
}

impl phenix_provider::CredentialVerifier for AccountCatalog {
    fn verify(
        &self,
        context: ObservationContext<'_>,
    ) -> Result<phenix_provider::CredentialVerification, Failure> {
        use phenix_provider::CredentialVerification::{Accepted, Rejected};
        Ok(if self.observe(context)?.is_some() {
            Accepted
        } else {
            Rejected
        })
    }
}

impl ModelDiscovery for AccountCatalog {
    fn discover(&self, context: ObservationContext<'_>) -> Result<Vec<String>, Failure> {
        Ok(ids(self.listings(context)?))
    }

    fn listings(&self, context: ObservationContext<'_>) -> Result<Vec<ModelListing>, Failure> {
        self.observe(context)?
            .ok_or_else(|| fail("OpenAI authentication required"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_credentials::{MemorySecret, SecretSource};
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
        time::Duration,
    };
    use zeroize::Zeroizing;

    #[test]
    fn chatgpt_names_cannot_replace_model_ids_or_cross_into_api_billing() {
        let body=br#"{"models":[{"slug":"abc","display_name":"Assistant","visibility":"list"},{"slug":"internal","display_name":"Hidden","visibility":"hide"}]}"#;
        let entries = AccountCatalog::Plan.parse_listings(body).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "abc");
        assert_eq!(entries[0].label.as_deref(), Some("Assistant"));
        assert!(AccountCatalog::Api.parse_listings(body).is_err());
        assert!(
            AccountCatalog::Plan
                .parse_listings(br#"{"data":[{"id":"abc"}]}"#)
                .is_err()
        );
    }

    fn fixture_authorization(credential: &dyn SecretSource) -> Result<Authorization, Failure> {
        let key = credential.load().map_err(|error| fail(error.to_string()))?;
        Authorization::header(
            "authorization",
            Zeroizing::new(format!("Bearer {}", key.as_str())),
        )
    }

    #[test]
    fn catalog_is_deterministic_and_rejects_malformed_entries() {
        assert_eq!(
            ids(parse(br#"{"data":[{"id":"z","extra":1},{"id":"a"}]}"#).unwrap()),
            vec!["a".to_owned(), "z".to_owned()]
        );
        assert!(parse(br#"{"data":[]}"#).unwrap().is_empty());
        for body in [
            r#"{"data":[{"id":"valid"},{}]}"#,
            r#"{"data":[{"id":"a"},{"id":"a"}]}"#,
            r#"{"data":[{"id":"bad\nname"}]}"#,
            r#"{"error":{"message":"secret"}}"#,
        ] {
            assert!(parse(body.as_bytes()).is_err());
        }
    }

    #[test]
    fn catalog_extensions_name_models_and_their_inputs() {
        let models = parse(
            br#"{"data":[
            {"id":"a","name":"Model A","type":"chat","modalities":{"input":["text","image/png"]}},
            {"id":"b","name":"Model B","architecture":{"input_modalities":["text"]}},
            {"id":"c","name":" "},
            {"id":"d","type":"embedding"}]}"#,
        )
        .unwrap();
        let shown: Vec<_> = models
            .iter()
            .map(|m| (m.id.as_str(), m.label.as_deref(), m.images))
            .collect();
        assert_eq!(
            shown,
            [
                ("a", Some("Model A"), Some(true)),
                ("b", Some("Model B"), Some(false)),
                ("c", None, None),
            ]
        );
    }

    #[test]
    fn catalog_uses_explicit_credential_and_rejects_non_success() {
        for (status, media, budget, succeeds) in [
            ("200 OK", "application/json; charset=utf-8", 1024, true),
            ("401 Unauthorized", "application/json", 1024, false),
            ("302 Found", "application/json", 1024, false),
            ("200 OK", "text/html", 1024, false),
            ("200 OK", "application/json", 1, false),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/v1/models", listener.local_addr().unwrap());
            listener.set_nonblocking(true).unwrap();
            let server = thread::spawn(move || {
                let deadline = std::time::Instant::now() + Duration::from_secs(5);
                let mut socket = loop {
                    match listener.accept() {
                        Ok((socket, _)) => break socket,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(std::time::Instant::now() < deadline);
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(error) => panic!("fixture accept: {error}"),
                    }
                };
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                socket
                    .set_write_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(&mut socket);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert_eq!(line.trim_end(), "GET /v1/models HTTP/1.1");
                let mut authorized = false;
                loop {
                    line.clear();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("authorization")
                    {
                        authorized = value.trim() == "Bearer fixture-key";
                    }
                }
                assert!(authorized);
                let body = r#"{"data":[{"id":"fixture"}]}"#;
                write!(
                    socket,
                    "HTTP/1.1 {status}\r\nContent-Type: {media}\r\nContent-Length: {}\r\nLocation: http://127.0.0.1:1/\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
            let credential = MemorySecret::new(Zeroizing::new("fixture-key".into()));
            let result = fetch_models(
                &url,
                || fixture_authorization(&credential),
                Limits {
                    timeout: Some(Duration::from_secs(5)),
                    response_bytes: Some(budget),
                    ..Default::default()
                },
                || false,
            );
            server.join().unwrap();
            if succeeds {
                assert_eq!(ids(result.unwrap()), vec!["fixture".to_owned()]);
            } else {
                assert!(result.is_err());
            }
        }
    }

    #[test]
    fn cancellation_fails_before_network() {
        let credential = MemorySecret::new(Zeroizing::new("fixture-key".into()));
        assert!(
            fetch_models(
                "https://example.invalid/models",
                || fixture_authorization(&credential),
                Limits::default(),
                || true,
            )
            .is_err()
        );
    }
}
