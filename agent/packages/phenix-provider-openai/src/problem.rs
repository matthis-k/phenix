//! Failures that the user can fix or report. Provider prose never reaches them.
//! <https://developers.openai.com/siwc/token-sharing-open-source/errors-and-recovery>
use phenix_agent::model::ModelProblem;
use serde_json::Value;

pub(crate) const SIGN_IN: ModelProblem = ModelProblem::sign_in(
    "The provider did not accept this account. Sign in again, then send again.",
);
pub(crate) const NO_TOKEN: ModelProblem = ModelProblem::sign_in(
    "The saved sign-in could not be read or renewed. Send again, or sign in again.",
);
pub(crate) const BROKEN: ModelProblem =
    ModelProblem::new("The connection to the provider broke. Send again.");
pub(crate) const NOT_ELIGIBLE: ModelProblem = ModelProblem::new(
    "This account's plan or workspace does not allow use in Phenix. Choose another account.",
);
pub(crate) const NO_MODEL: ModelProblem =
    ModelProblem::no_model("This account cannot use this model. Choose another model.");
// An app-specific limit has the same code, so do not claim that the plan is
// empty or say when it resets.
pub(crate) const PLAN_LIMIT: ModelProblem = ModelProblem::usage_limit(
    "ChatGPT reports a usage limit. It can apply to Phenix alone. See https://chatgpt.com/settings/usage",
);
const NO_SUBSCRIPTION: ModelProblem = ModelProblem::new(
    "This key has no active subscription with the provider. Subscribe, or use another provider.",
);
const NO_CREDIT: ModelProblem = ModelProblem::usage_limit(
    "OpenAI reports that this account has no quota left (insufficient_quota).",
);
const TOO_FAST: ModelProblem = ModelProblem::new(
    "OpenAI reports too many requests (rate_limit_exceeded). Wait a minute, then send again.",
);
pub(crate) const RETRY: ModelProblem =
    ModelProblem::new("The provider could not answer right now. Send again in a moment.");
pub(crate) const TOO_LONG: ModelProblem =
    ModelProblem::new("The conversation is too long for this model. Start a new one.");

pub(crate) const CUT_OFF: ModelProblem =
    ModelProblem::new("The answer reached the output limit. Ask for a shorter one.");
pub(crate) const FILTERED: ModelProblem = ModelProblem::new(
    "The provider's content filter stopped this answer. Rephrase the message, or choose another model.",
);
/// Some reasoning models refuse a conversation without their earlier reasoning.
pub(crate) const REASONING: ModelProblem = ModelProblem::new(
    "The provider did not accept how this conversation reports the model's earlier reasoning. Start a new one.",
);

fn known(code: &str) -> Option<ModelProblem> {
    Some(match code {
        "subscription_sharing_usage_limit_exceeded" => PLAN_LIMIT,
        "insufficient_quota" => NO_CREDIT,
        "rate_limit_exceeded" => TOO_FAST,
        "subscription_sharing_usage_unavailable"
        | "subscription_sharing_user_unavailable"
        | "server_error" => RETRY,
        "subscription_sharing_user_not_eligible" => NOT_ELIGIBLE,
        "subscription_sharing_invalid_user" => SIGN_IN,
        "model_not_found" => NO_MODEL,
        "context_length_exceeded" => TOO_LONG,
        "EntitlementError" => NO_SUBSCRIPTION,
        _ => return None,
    })
}

fn details(error: &Value) -> impl Iterator<Item = &str> {
    ["code", "param", "reason"]
        .into_iter()
        .filter_map(|key| error[key].as_str())
}

/// Some compatible providers name the cause in `type` instead of `code`.
fn cause(error: &Value) -> Option<ModelProblem> {
    ["code", "type"]
        .into_iter()
        .find_map(|key| error[key].as_str().and_then(known))
}

/// Explain a refused HTTP request. `None` keeps the upstream observation, so
/// that callers can still tell a temporary outage from a wrong request.
pub(crate) fn refused(status: u32, body: &[u8], plan: bool) -> Option<ModelProblem> {
    let field = crate::tools::REASONING.as_bytes();
    if status == 400 && body.windows(field.len()).any(|part| part == field) {
        return Some(REASONING);
    }
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    let error = &body["error"];
    if let Some(problem) = cause(error)
        && (plan || !(status == 429 || status >= 500))
    {
        return Some(problem);
    }
    match status {
        401 => Some(SIGN_IN),
        404 => Some(NO_MODEL),
        429 if !plan => None,
        500.. => None,
        _ => Some(ModelProblem::detailed(
            "The provider refused the request",
            std::iter::once(format!("HTTP {status}").as_str()).chain(details(error)),
        )),
    }
}

/// Explain a response that failed after its stream opened.
pub(crate) fn failed(event: &str, error: &Value) -> ModelProblem {
    cause(error).unwrap_or_else(|| {
        ModelProblem::detailed(
            "The provider ended the answer",
            std::iter::once(event).chain(details(error)),
        )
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
        let shown = |status, body: &str, plan| {
            refused(status, body.as_bytes(), plan).map(|problem| problem.message().to_owned())
        };
        assert_eq!(
            shown(
                400,
                r#"{"error":{"code":"subscription_sharing_unsupported_capability","param":"tools[0].type","message":"secret prose"}}"#,
                true
            )
            .unwrap(),
            "The provider refused the request (HTTP 400, subscription_sharing_unsupported_capability, tools[0].type)."
        );
        assert_eq!(
            shown(403, r#"{"detail":"secret prose"}"#, true).unwrap(),
            "The provider refused the request (HTTP 403)."
        );
        assert_eq!(
            shown(400, r#"{"error":{"code":"sk-<key> & prose"}}"#, true).unwrap(),
            "The provider refused the request (HTTP 400)."
        );
        let unsubscribed = r#"{"error":{"type":"EntitlementError","message":"secret prose"}}"#;
        assert_eq!(
            refused(403, unsubscribed.as_bytes(), false),
            Some(NO_SUBSCRIPTION)
        );
        let limit = r#"{"error":{"code":"insufficient_quota"}}"#;
        assert_eq!(refused(429, limit.as_bytes(), true), Some(NO_CREDIT));
        assert_eq!(
            shown(429, "", true).unwrap(),
            "The provider refused the request (HTTP 429)."
        );
        // API-key outages stay upstream observations.
        assert_eq!(refused(429, limit.as_bytes(), false), None);
        assert_eq!(refused(503, b"", true), None);
        assert_eq!(refused(401, b"", true), Some(SIGN_IN));
    }
}
