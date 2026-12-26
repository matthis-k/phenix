//! Plan limits, as Claude Code's own `/usage` shows them. No model is asked.
//!
//! `get_usage` is the control request behind the Agent SDK's experimental usage
//! method, so its answer may change. A limit that this code cannot read is
//! left out.
//! <https://code.claude.com/docs/en/agent-sdk/typescript>
use crate::{control, fail};
use phenix_agent::model::status::QuotaWindow;
use phenix_graph::Failure;
use phenix_provider::{ObservationContext, UsageReporter, units_left, unix_time};
use serde_json::{Value, json};
use std::path::PathBuf;

fn request() -> Value {
    // Without `skip_behaviors`, Claude Code first reads its recent transcripts.
    json!({"subtype": "get_usage", "skip_behaviors": true})
}

pub(crate) struct PlanUsage(pub PathBuf);

impl UsageReporter for PlanUsage {
    fn report(&self, context: ObservationContext<'_>) -> Result<Vec<QuotaWindow>, Failure> {
        windows(&control::ask(&self.0, request(), &context)?)
    }
}

fn windows(usage: &Value) -> Result<Vec<QuotaWindow>, Failure> {
    let limits = &usage["rate_limits"];
    if usage["rate_limits_available"] == false {
        // Billed by API key or cloud provider: no plan limit applies.
        return Ok(vec![]);
    }
    if !limits.is_object() {
        return Err(fail("Claude Code could not read the plan's usage"));
    }
    let mut windows: Vec<QuotaWindow> = Vec::new();
    let mut add = |id: String, label: String, model: Option<&str>, limit: &Value| {
        let Some(used) = limit["utilization"].as_f64() else {
            return;
        };
        // The same model can appear under its own key and in the list.
        if windows.iter().any(|window| window.label == label) {
            return;
        }
        windows.push(QuotaWindow {
            id,
            label,
            scope: "subscription".into(),
            model: model.map(str::to_owned),
            unit: "percent".into(),
            limit: Some(100),
            remaining: Some(units_left(100.0 - used)),
            resets_at: limit["resets_at"].as_str().and_then(unix_time),
        });
    };
    add("five_hour".into(), "5h".into(), None, &limits["five_hour"]);
    add(
        "seven_day".into(),
        "week".into(),
        None,
        &limits["seven_day"],
    );
    for (id, model) in [("seven_day_opus", "Opus"), ("seven_day_sonnet", "Sonnet")] {
        add(id.into(), format!("{model} week"), Some(model), &limits[id]);
    }
    for limit in limits["model_scoped"].as_array().into_iter().flatten() {
        if let Some(model) = limit["display_name"].as_str()
            && (1..=32).contains(&model.len())
            && !model.chars().any(char::is_control)
        {
            let id = format!("seven_day_model:{model}");
            add(id, format!("{model} week"), Some(model), limit);
        }
    }
    Ok(windows)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{control::TIMEOUT, session::tests::Fake};
    use std::time::Duration;

    fn report(name: &str, script: &str, timeout: Duration) -> Result<Vec<QuotaWindow>, Failure> {
        let fake = Fake::new(name, script);
        let executable = fake.0.join("claude");
        windows(&control::answer_from(
            &executable,
            request(),
            timeout,
            &|| false,
        )?)
    }

    #[test]
    fn reads_plan_limits_without_a_prompt() {
        let windows = report(
            "usage",
            r#"read -r request
case "$request" in *get_usage*) ;; *) exit 1 ;; esac
echo '{"type":"autocompact_state"}'
echo '{"type":"control_response","response":{"subtype":"success","request_id":"phenix","response":{"rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":34,"resets_at":"2026-12-24T13:20:00+00:00"},"seven_day":{"utilization":100,"resets_at":null},"seven_day_opus":{"utilization":99.6,"resets_at":null},"seven_day_sonnet":null,"model_scoped":[{"display_name":"Opus","utilization":99,"resets_at":null},{"display_name":"Fable","utilization":null,"resets_at":null}]}}}}'
cat >/dev/null"#,
            TIMEOUT,
        )
        .unwrap();
        let shown: Vec<_> = windows
            .iter()
            .map(|w| {
                let model = w.model.as_deref();
                (w.label.as_str(), model, w.remaining, w.resets_at)
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("5h", None, Some(66), Some(1_798_118_400)),
                ("week", None, Some(0), None),
                ("Opus week", Some("Opus"), Some(1), None),
            ]
        );
    }

    #[test]
    fn a_missing_answer_is_unknown_usage() {
        let response = |body: &str| {
            format!(
                "read -r request\necho '{{\"type\":\"control_response\",\"response\":{body}}}'\ncat >/dev/null"
            )
        };
        let old = response(r#"{"subtype":"error","request_id":"phenix","error":"unknown"}"#);
        assert!(report("usage-old", &old, TIMEOUT).is_err());
        let failed = response(
            r#"{"subtype":"success","request_id":"phenix","response":{"rate_limits_available":true,"rate_limits":null}}"#,
        );
        assert!(report("usage-failed", &failed, TIMEOUT).is_err());
        assert!(report("usage-exit", "exit 1", TIMEOUT).is_err());
        let silent = Duration::from_millis(200);
        assert!(report("usage-silent", "exec sleep 60", silent).is_err());
        // An API key has no plan limits.
        let key = response(
            r#"{"subtype":"success","request_id":"phenix","response":{"rate_limits_available":false,"rate_limits":null}}"#,
        );
        assert!(report("usage-key", &key, TIMEOUT).unwrap().is_empty());
    }
}
