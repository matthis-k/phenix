//! Stateless streaming Responses, for ChatGPT accounts and other providers. Reuse the host-selected
//! bindings, typed feedback and bounded SSE transport from Chat Completions.
//! <https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference>
use super::{
    fail, problem,
    tools::{Turn, WireCall},
};
use phenix_agent::model::status::Usage;
use phenix_graph::Failure;
use phenix_provider::Limits;
use serde_json::{Value, json};
use uuid::Uuid;

const NAMESPACE: &str = "phenix";

pub(super) fn request(
    model: &str,
    effort: Option<&str>,
    turn: &Turn,
    limits: Limits,
    // The conversation, for ChatGPT accounts.
    plan: Option<Uuid>,
) -> Result<Vec<u8>, Failure> {
    let mut input = Vec::new();
    for message in &turn.messages {
        let content = &message["content"];
        match message["role"].as_str() {
            Some("system") => input.push(json!({"role":"developer","content":content})),
            Some("tool") => input.push(json!({"type":"function_call_output","call_id":message["tool_call_id"],"output":content})),
            Some("assistant") => {
                if content.as_str().is_some_and(|text| !text.is_empty()) {
                    input.push(json!({"role":"assistant","content":content}));
                }
                if let Some(calls) = message["tool_calls"].as_array() {
                    for call in calls {
                        let function = &call["function"];
                        let mut item = json!({"type":"function_call","call_id":call["id"],
                            "name":function["name"],"arguments":function["arguments"]});
                        if plan.is_some() {
                            item["namespace"] = json!(NAMESPACE);
                        }
                        input.push(item);
                    }
                }
            }
            Some("user") => input.push(user(content)?),
            None if message["type"]=="reasoning" => input.push(message.clone()),
            _ => return Err(fail("invalid Responses input")),
        }
    }
    let mut body = json!({"model":model,"store":false,"stream":true,"input":input});
    if let Some(conversation) = plan {
        // Requests with one key go where the start of the conversation is cached.
        // <https://developers.openai.com/api/docs/guides/prompt-caching>
        body["prompt_cache_key"] = json!(conversation.as_simple().to_string());
    }
    if let Some(level) = effort {
        body["reasoning"] = json!({"effort": level});
    }
    if let Some(tokens) = limits.completion_tokens {
        body["max_output_tokens"] = json!(tokens);
    }
    let declarations: Vec<_> = turn
        .declarations()
        .into_iter()
        .map(|mut entry| {
            let mut function = entry["function"].take();
            function["type"] = json!("function");
            function["strict"] = json!(false);
            function
        })
        .collect();
    if !declarations.is_empty() {
        // Only OpenAI's own models know namespaces.
        body["tools"] = if plan.is_some() {
            json!([{"type":"namespace","name":NAMESPACE,
                "description":"Tools selected by the Phenix host","tools":declarations}])
        } else {
            json!(declarations)
        };
        body["parallel_tool_calls"] = json!(false);
        body["include"] = json!(["reasoning.encrypted_content"]);
    }
    let bytes = serde_json::to_vec(&body).map_err(|_| fail("Responses serialization failed"))?;
    if limits.request_bytes.is_some_and(|max| bytes.len() > max) {
        return Err(fail("Responses request exceeds byte limit"));
    }
    Ok(bytes)
}

/// Responses names the parts of a user message differently.
fn user(content: &Value) -> Result<Value, Failure> {
    let Value::Array(parts) = content else {
        return Ok(json!({"role":"user","content":content}));
    };
    let parts = parts
        .iter()
        .map(|part| match part["type"].as_str() {
            Some("text") => Ok(json!({"type":"input_text","text":part["text"]})),
            Some("image_url") => {
                Ok(json!({"type":"input_image","image_url":part["image_url"]["url"]}))
            }
            _ => Err(fail("invalid Responses input")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"role":"user","content":parts}))
}

pub(super) enum Event {
    Ignore,
    Delta(String),
    /// One finished output item.
    Item(Value),
    Complete {
        calls: Vec<WireCall>,
        reasoning: Vec<Value>,
        usage: Option<Usage>,
    },
}

/// Stream text immediately. Only a completed response can trigger a tool.
/// Plan inference may complete without repeating its output, so `items` holds
/// what the stream finished before. Partial arguments, failures and
/// unsupported tools cannot.
pub(super) fn event(data: &str, text: &str, items: &[Value], plan: bool) -> Result<Event, Failure> {
    let unreadable = |what: &str| Failure::from(problem::unreadable(what));
    let frame: Value = serde_json::from_str(data).map_err(|_| unreadable("event"))?;
    let kind = frame["type"]
        .as_str()
        .ok_or_else(|| unreadable("event type"))?;
    match kind {
        "response.output_text.delta" | "response.refusal.delta" => {
            return Ok(Event::Delta(
                frame["delta"]
                    .as_str()
                    .ok_or_else(|| unreadable(kind))?
                    .into(),
            ));
        }
        "response.output_item.done" => return Ok(Event::Item(frame["item"].clone())),
        "response.completed" => {}
        "response.failed" | "response.incomplete" | "response.cancelled" | "error" => {
            // Failed responses nest the error; `error` events carry it directly.
            let error = [
                &frame["response"]["error"],
                &frame["response"]["incomplete_details"],
                &frame["error"],
                &frame,
            ]
            .into_iter()
            .find(|error| error.is_object())
            .unwrap_or(&Value::Null);
            return Err(problem::failed(kind, error).into());
        }
        // Only `response.completed` ends a turn, so other events are harmless.
        _ => return Ok(Event::Ignore),
    }
    let response = &frame["response"];
    if response["status"] != "completed" || !response["error"].is_null() {
        return Err(unreadable("response status"));
    }
    let namespace = if plan { NAMESPACE } else { "" };
    let mut calls = vec![];
    let mut reasoning = vec![];
    let mut final_text = String::new();
    let output = match &response["output"] {
        Value::Array(output) if !output.is_empty() => output,
        Value::Array(_) | Value::Null => items,
        _ => return Err(unreadable("output")),
    };
    for item in output {
        match item["type"].as_str() {
            Some("function_call")
                if item["namespace"].as_str().unwrap_or_default() == namespace =>
            {
                let field = |key: &str| {
                    item[key]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .ok_or_else(|| unreadable("function_call"))
                };
                if item["status"]
                    .as_str()
                    .is_some_and(|status| status != "completed")
                {
                    return Err(unreadable("function_call"));
                }
                calls.push(WireCall {
                    id: field("call_id")?,
                    name: field("name")?,
                    arguments: item["arguments"].as_str().unwrap_or_default().into(),
                });
            }
            Some("reasoning") => {
                if let Some(content) = item["encrypted_content"].as_str() {
                    reasoning
                        .push(json!({"type":"reasoning","summary":[],"encrypted_content":content}));
                }
            }
            Some("message") if item["role"] == "assistant" => {
                for part in item["content"]
                    .as_array()
                    .ok_or_else(|| unreadable("message"))?
                {
                    let field = match part["type"].as_str() {
                        Some("output_text") => "text",
                        Some("refusal") => "refusal",
                        other => return Err(unreadable(other.unwrap_or("message"))),
                    };
                    final_text.push_str(part[field].as_str().ok_or_else(|| unreadable(field))?);
                }
            }
            other => return Err(unreadable(other.unwrap_or("output item"))),
        }
    }
    if final_text != text {
        return Err(unreadable("text differs from stream"));
    }
    if calls.is_empty() && text.is_empty() {
        return Err(unreadable("no text"));
    }
    let usage = &response["usage"];
    Ok(Event::Complete {
        calls,
        reasoning,
        usage: usage.is_object().then(|| Usage {
            input_tokens: usage["input_tokens"].as_u64(),
            output_tokens: usage["output_tokens"].as_u64(),
            cached_input_tokens: usage["input_tokens_details"]["cached_tokens"].as_u64(),
            cache_write_tokens: usage["input_tokens_details"]["cache_write_tokens"].as_u64(),
            reasoning_tokens: usage["output_tokens_details"]["reasoning_tokens"].as_u64(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_completed_selected_namespace_calls_can_run() {
        let call = json!({"type":"function_call","namespace":"phenix","name":"tool_0","call_id":"c","arguments":"{}"});
        let terminal = |items: Value| {
            json!({"type":"response.completed","response":{"status":"completed","output":items}})
                .to_string()
        };
        assert!(matches!(
            event(&terminal(json!([call])), "", &[], true).unwrap(),
            Event::Complete { calls, .. } if calls.len() == 1
        ));
        assert!(matches!(
            event(&terminal(json!([call, call])), "", &[], true).unwrap(),
            Event::Complete { calls, .. } if calls.len() == 2
        ));
        assert!(event(&terminal(json!([call])), "omitted text", &[], true).is_err());
        // Other providers get plain tools, and must answer with them.
        let mut plain = call.clone();
        plain.as_object_mut().unwrap().remove("namespace");
        assert!(event(&terminal(json!([plain])), "", &[], false).is_ok());
        assert!(event(&terminal(json!([call])), "", &[], false).is_err());
        let mut forged = call;
        forged["namespace"] = json!("other");
        assert!(event(&terminal(json!([forged])), "", &[], true).is_err());
        for kind in ["response.failed", "response.incomplete", "error"] {
            assert!(event(&json!({"type":kind}).to_string(), "", &[], true).is_err());
        }
        assert!(matches!(
            event(r#"{"type":"keepalive"}"#, "", &[], true),
            Ok(Event::Ignore)
        ));
    }

    #[test]
    fn known_failures_tell_the_user_what_to_do() {
        use phenix_agent::model::ModelProblem;
        let limit = json!({"code":"subscription_sharing_usage_limit_exceeded","message":"secret"});
        for frame in [
            json!({"type":"response.failed","response":{"status":"failed","error":limit}}),
            json!({"type":"error","error":limit}),
            json!({"type":"error","code":limit["code"]}),
        ] {
            let error = event(&frame.to_string(), "", &[], true).err().unwrap();
            assert_eq!(ModelProblem::from_error(&error), Some(&problem::PLAN_LIMIT));
        }
        let unknown = json!({"type":"response.failed","response":{"error":{"code":"odd_code","message":"secret prose"}}});
        let error = event(&unknown.to_string(), "", &[], true).err().unwrap();
        let shown = ModelProblem::from_error(&error).unwrap().message();
        assert!(shown.contains("response.failed, odd_code"), "{shown}");
        assert!(!shown.contains("secret"));
    }

    #[test]
    fn a_completed_response_may_rely_on_its_streamed_items() {
        let message = json!({"type":"message","role":"assistant",
            "content":[{"type":"output_text","text":"ok"}]});
        let done = json!({"type":"response.output_item.done","item":message}).to_string();
        let Ok(Event::Item(item)) = event(&done, "ok", &[], true) else {
            panic!("missing item")
        };
        for response in [
            json!({"status":"completed","output":[]}),
            json!({"status":"completed"}),
        ] {
            let end = json!({"type":"response.completed","response":response}).to_string();
            assert!(matches!(
                event(&end, "ok", std::slice::from_ref(&item), true),
                Ok(Event::Complete { calls, .. }) if calls.is_empty()
            ));
            assert!(event(&end, "other", std::slice::from_ref(&item), true).is_err());
            assert!(event(&end, "ok", &[], true).is_err());
        }
    }
}
