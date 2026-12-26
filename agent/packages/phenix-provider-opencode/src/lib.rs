//! OpenCode Go: a subscription with its own endpoint, key check and limits.
//! OpenCode's pay-as-you-go endpoint is a different provider, so that Phenix
//! never sends a subscription's request there.
//! <https://opencode.ai/docs/go/>
use phenix_agent::model::status::QuotaWindow;
use phenix_graph::Failure;
use phenix_provider::{
    ApiKey, ConnectionDefinition, CredentialVerification, CredentialVerifier, Endpoint,
    ObservationContext, ProtocolDefinition, ProviderDefinition, UsageReporter, units_left,
    unix_time,
};
use phenix_provider_sse::{Error, Request, get_json};
use serde_json::{Value, json};
use std::convert::Infallible;

pub fn go() -> Result<ProviderDefinition, Failure> {
    let connection = ConnectionDefinition::new(
        "api",
        Endpoint::new("https://opencode.ai/inference/go")?,
        ApiKey::bearer(),
        // The list says which of them each model speaks.
        [
            ("chat-completions", "openai/v1/chat/completions"),
            ("messages", "anthropic/v1/messages"),
            ("responses", "openai/v1/responses"),
        ]
        .map(|(id, route)| {
            ProtocolDefinition::named(id, json!({ "route": route, "catalog": "v1/models" }))
        })
        .into_iter()
        .collect::<Result<_, _>>()?,
    )?
    .with_label("OpenCode Go")
    .with_verifier(Subscription)
    .with_usage(Subscription)
    .with_conversation_header("x-opencode-session", "ses_")?;
    ProviderDefinition::new("opencode-go", vec![connection])
}

/// Observations of the subscription behind a key. The model catalog is public,
/// so it cannot check a key.
struct Subscription;

impl CredentialVerifier for Subscription {
    fn verify(&self, context: ObservationContext<'_>) -> Result<CredentialVerification, Failure> {
        verification(fetch(context)?)
    }
}

impl UsageReporter for Subscription {
    fn report(&self, context: ObservationContext<'_>) -> Result<Vec<QuotaWindow>, Failure> {
        meters(&fetch(context)?.map_err(refused)?)
    }
}

type Response = Result<Vec<u8>, Error<Infallible>>;

fn fetch(context: ObservationContext<'_>) -> Result<Response, Failure> {
    let target = context.authority.target("v1/usage")?;
    let authorization = target.authorize()?.into_headers();
    let headers: Vec<_> = authorization.iter().map(|header| header.as_str()).collect();
    Ok(get_json(
        Request {
            endpoint: target.url(),
            body: b"",
            headers: &headers,
            timeout: context.limits.timeout,
            response_bytes: context.limits.response_bytes,
        },
        context.cancelled,
    ))
}

fn refused(error: Error<Infallible>) -> Failure {
    Failure::external(format!("OpenCode Go {error}"), error)
}

/// HTTP 403 is a valid key without a subscription, so it stays an error that
/// callers can explain instead of a rejected key.
fn verification(response: Response) -> Result<CredentialVerification, Failure> {
    match response {
        Ok(body) => meters(&body).map(|_| CredentialVerification::Accepted),
        Err(Error::Status(401)) => Ok(CredentialVerification::Rejected),
        Err(error) => Err(refused(error)),
    }
}

fn meters(body: &[u8]) -> Result<Vec<QuotaWindow>, Failure> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|error| Failure::external("invalid OpenCode Go usage response", error))?;
    let windows: Vec<_> = [("rolling", "5h"), ("weekly", "week"), ("monthly", "month")]
        .into_iter()
        .filter_map(|(id, label)| {
            let meter = &value["usage"][id];
            let used = meter["percent"].as_f64()?;
            Some(QuotaWindow {
                id: id.into(),
                label: label.into(),
                scope: "subscription".into(),
                model: None,
                unit: "percent".into(),
                limit: Some(100),
                remaining: Some(if meter["status"] == "rate-limited" {
                    0
                } else {
                    units_left(100.0 - used)
                }),
                resets_at: meter["resetsAt"].as_str().and_then(unix_time),
            })
        })
        .collect();
    if windows.is_empty() {
        return Err(Failure::application_message(
            "OpenCode Go reported no usage",
        ));
    }
    Ok(windows)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USAGE: &[u8] = br#"{"usage":{
        "rolling":{"status":"ok","percent":12,"resetsAt":"2026-12-26T05:00:00.000Z"},
        "weekly":{"status":"rate-limited","percent":99,"resetsAt":"2026-12-28T00:00:00.000Z"},
        "monthly":{"status":"ok"}}}"#;

    #[test]
    fn meters_report_what_is_left_and_omit_unknown_amounts() {
        let windows = meters(USAGE).unwrap();
        let shown: Vec<_> = windows
            .iter()
            .map(|w| (w.label.as_str(), w.remaining, w.resets_at))
            .collect();
        assert_eq!(
            shown,
            [
                ("5h", Some(88), Some(1_798_261_200)),
                ("week", Some(0), Some(1_798_416_000)),
            ]
        );
    }

    #[test]
    fn a_missing_subscription_is_not_a_rejected_key() {
        assert_eq!(
            verification(Ok(USAGE.to_vec())).unwrap(),
            CredentialVerification::Accepted
        );
        assert_eq!(
            verification(Err(Error::Status(401))).unwrap(),
            CredentialVerification::Rejected
        );
        for response in [
            Err(Error::Status(403)),
            Err(Error::Status(429)),
            Err(Error::Cancelled),
            Ok(b"{}".to_vec()),
            Ok(b"<html>".to_vec()),
        ] {
            assert!(verification(response).is_err());
        }
    }
}
