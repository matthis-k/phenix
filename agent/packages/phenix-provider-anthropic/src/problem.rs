//! Failures that the user can fix or report. Provider prose never reaches them.
//! Other providers use this protocol too, so they do not name Anthropic.
//! <https://platform.claude.com/docs/en/api/errors>
use phenix_agent::model::ModelProblem;
use serde_json::Value;

const KEY: ModelProblem = ModelProblem::sign_in(
    "The provider did not accept this API key. Enter a new key, then send again.",
);
const NO_MODEL: ModelProblem =
    ModelProblem::no_model("This key cannot use this model. Choose another model.");
const BILLING: ModelProblem = ModelProblem::usage_limit(
    "The provider reports a billing problem. Check the billing settings of your account there.",
);
const SPEND_LIMIT: ModelProblem = ModelProblem::usage_limit(
    "This organization reached its spend limit. See https://platform.claude.com/settings/limits",
);
const TOO_LARGE: ModelProblem =
    ModelProblem::new("The conversation is too large for one request. Start a new one.");
const RETRY: ModelProblem =
    ModelProblem::new("The provider could not answer right now. Send again in a moment.");
pub(crate) const TOO_LONG: ModelProblem =
    ModelProblem::new("The conversation is too long for this model. Start a new one.");
pub(crate) const CUT_OFF: ModelProblem =
    ModelProblem::new("The answer reached the output limit. Ask for a shorter one.");
pub(crate) const REFUSED: ModelProblem = ModelProblem::new(
    "The provider's safety checks stopped this answer. Rephrase the message, or choose another model.",
);

fn known(error: &Value) -> Option<ModelProblem> {
    if error["details"]["error_code"] == "enforced_spend_limit_reached" {
        return Some(SPEND_LIMIT);
    }
    Some(match error["type"].as_str()? {
        "authentication_error" => KEY,
        "billing_error" => BILLING,
        "not_found_error" => NO_MODEL,
        "request_too_large" => TOO_LARGE,
        _ => return None,
    })
}

/// Explain a refused HTTP request. `None` keeps the upstream observation, so
/// that callers can still tell a temporary outage from a wrong request.
pub(crate) fn refused(status: u32, body: &[u8]) -> Option<ModelProblem> {
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    let error = &body["error"];
    known(error).or_else(|| match status {
        401 => Some(KEY),
        402 => Some(BILLING),
        404 => Some(NO_MODEL),
        413 => Some(TOO_LARGE),
        429 | 500.. => None,
        _ => Some(ModelProblem::detailed(
            "The provider refused the request",
            [format!("HTTP {status}").as_str()]
                .into_iter()
                .chain(error["type"].as_str()),
        )),
    })
}

/// Explain an `error` event in a stream that had opened.
pub(crate) fn failed(error: &Value) -> ModelProblem {
    known(error).unwrap_or_else(|| match error["type"].as_str() {
        Some("api_error" | "overloaded_error" | "rate_limit_error" | "timeout_error") => RETRY,
        kind => ModelProblem::detailed("The provider ended the answer", kind),
    })
}

/// `cause` must be fixed text, not provider text.
pub(crate) fn broken(cause: &str) -> ModelProblem {
    ModelProblem::detailed("The connection to the provider broke. Send again", [cause])
}

pub(crate) fn unreadable(what: &str) -> ModelProblem {
    ModelProblem::detailed(
        "The provider sent an answer that Phenix cannot read",
        [what],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_name_the_cause_without_provider_prose() {
        let error = |fields: &str| {
            format!(r#"{{"type":"error","error":{{{fields},"message":"secret prose"}}}}"#)
        };
        for (status, body, expected) in [
            (401, error(r#""type":"authentication_error""#), Some(KEY)),
            (401, String::new(), Some(KEY)),
            (402, error(r#""type":"billing_error""#), Some(BILLING)),
            (404, error(r#""type":"not_found_error""#), Some(NO_MODEL)),
            (
                429,
                error(
                    r#""type":"rate_limit_error","details":{"error_code":"enforced_spend_limit_reached"}"#,
                ),
                Some(SPEND_LIMIT),
            ),
            // Temporary failures stay upstream observations.
            (429, error(r#""type":"rate_limit_error""#), None),
            (529, error(r#""type":"overloaded_error""#), None),
        ] {
            assert_eq!(refused(status, body.as_bytes()), expected, "{status}");
        }
        let invalid = error(r#""type":"invalid_request_error""#);
        assert_eq!(
            refused(400, invalid.as_bytes()).unwrap().message(),
            "The provider refused the request (HTTP 400, invalid_request_error)."
        );
    }

    #[test]
    fn stream_errors_ask_to_retry_only_when_that_can_help() {
        let failed = |kind: &str| failed(&serde_json::json!({ "type": kind }));
        assert_eq!(failed("overloaded_error"), RETRY);
        assert_eq!(failed("billing_error"), BILLING);
        assert_eq!(
            failed("invalid_request_error").message(),
            "The provider ended the answer (invalid_request_error)."
        );
    }
}
