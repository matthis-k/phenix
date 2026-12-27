//! OpenAI function-name, argument-envelope and feedback adaptation.
use crate::fail;
use base64::prelude::{BASE64_STANDARD, Engine};
use phenix_agent::{PromptImage, ToolCall, ToolResult, TurnPrompt, model::context::ModelContext};
use phenix_graph::Failure;
use phenix_provider_json::{Calls, Codecs, Rejection, ToolRequest, failure, tool_name};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
pub(crate) struct WireCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// One finished answer that requests tools.
#[derive(Default)]
pub(crate) struct Answer {
    pub calls: Vec<WireCall>,
    pub text: String,
    /// Chat Completions reasoning.
    pub reasoning_text: String,
    /// Encrypted Responses reasoning items.
    pub reasoning_items: Vec<Value>,
}

/// A Chat Completions user message. Plain text stays a string, which every
/// compatible endpoint accepts.
fn user(text: &str, images: &[PromptImage]) -> Value {
    if images.is_empty() {
        return json!({"role": "user", "content": text});
    }
    let mut parts = Vec::new();
    if !text.is_empty() {
        parts.push(json!({"type": "text", "text": text}));
    }
    parts.extend(images.iter().map(|image| {
        let data = BASE64_STANDARD.encode(image.data());
        let url = format!("data:{};base64,{data}", image.mime_type());
        json!({"type": "image_url", "image_url": {"url": url}})
    }));
    json!({"role": "user", "content": parts})
}

#[derive(Default)]
pub(crate) struct Turn {
    pub messages: Vec<Value>,
    calls: Calls,
    /// The model gave its final answer.
    pub finished: bool,
}

impl Turn {
    pub(crate) fn new(
        prompt: &str,
        images: &[PromptImage],
        context: &ModelContext,
        codecs: &Codecs,
    ) -> Result<Self, Failure> {
        let calls = Calls::new(codecs.bind(&context.tools)?);
        let mut messages = Vec::new();
        let mut historical_names = BTreeMap::new();
        for skill in context.skills.values() {
            messages.push(json!({"role": "system", "content": skill.instructions}));
        }
        for recovery in &context.recovery {
            messages.push(json!({"role": "user", "content": recovery}));
        }
        for (turn_index, turn) in context.history.iter().enumerate() {
            messages.push(user(&turn.prompt, &turn.images));
            let mut position = 0;
            for (index, tool) in turn.tools.iter().enumerate() {
                let next = usize::try_from(tool.position)
                    .map_err(|_| fail("invalid historical tool position"))?;
                let text = turn
                    .assistant
                    .get(position..next)
                    .ok_or_else(|| fail("invalid historical tool text boundary"))?;
                // History is data, not a request to restore execution authority.
                // A tool-scoped codec wins; otherwise its native schema selects one.
                let selected = calls.bindings().iter().position(|binding| {
                    binding.environment() == tool.call.environment
                        && binding.descriptor().name == tool.call.name
                });
                let name = if let Some(index) = selected {
                    tool_name(index)
                } else {
                    let next = historical_names.len();
                    historical_names
                        .entry((tool.call.environment.clone(), tool.call.name.clone()))
                        .or_insert_with(|| format!("history_tool_{next}"))
                        .clone()
                };
                let arguments = codecs
                    .for_tool(
                        &tool.call.environment,
                        &tool.call.name,
                        tool.call.arguments.schema(),
                    )
                    .ok_or_else(|| fail("missing JSON codec for historical tool arguments"))?
                    .encode(&tool.call.arguments)?;
                let wire = WireCall {
                    id: format!("history_{turn_index}_{index}"),
                    name,
                    arguments: json!({"value": arguments}).to_string(),
                };
                messages.push(request(text, std::slice::from_ref(&wire)));
                messages.push(answer(&wire.id, codecs.answer(&tool.call, &tool.outcome)?));
                position = next;
            }
            messages.push(json!({"role": "assistant", "content": &turn.assistant[position..]}));
        }
        messages.push(user(prompt, images));
        Ok(Self {
            messages,
            calls,
            finished: false,
        })
    }

    /// Append the next turn. Everything before it stays as it was sent, so the
    /// provider can still have it cached.
    pub(crate) fn follow(&mut self, prompt: &TurnPrompt, codecs: &Codecs) -> Result<(), Failure> {
        self.calls = Calls::new(codecs.bind(&prompt.context.tools)?);
        self.messages.push(user(&prompt.text, &prompt.images));
        self.finished = false;
        Ok(())
    }

    /// Record the final answer.
    pub(crate) fn finish(&mut self, answer: Answer) {
        self.messages.extend(answer.reasoning_items);
        let mut message = json!({"role": "assistant", "content": answer.text});
        if !answer.reasoning_text.is_empty() {
            message[REASONING] = answer.reasoning_text.into();
        }
        self.messages.push(message);
        self.finished = true;
    }

    pub(crate) fn declarations(&self) -> Vec<Value> {
        self.calls
            .bindings()
            .iter()
            .enumerate()
            .map(|(index, binding)| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool_name(index),
                        "description": binding.description(),
                        "parameters": binding.parameters()
                    }
                })
            })
            .collect()
    }

    /// Record an answer that requests tools. Returns the first call to run.
    /// Without one, the model must see its rejected requests.
    pub(crate) fn accept(&mut self, answer: Answer) -> Result<Option<ToolCall>, Failure> {
        let Answer {
            mut calls,
            text,
            reasoning_text,
            reasoning_items,
        } = answer;
        let mut requests = Vec::new();
        let mut ids = BTreeSet::new();
        for (index, wire) in calls.iter_mut().enumerate() {
            if wire.id.is_empty() || !ids.insert(wire.id.clone()) {
                wire.id = format!("call_{}_{index}", self.messages.len());
            }
            let arguments = serde_json::from_str(&wire.arguments).ok();
            requests.push(ToolRequest {
                id: wire.id.clone(),
                name: wire.name.clone(),
                arguments: arguments.clone(),
            });
            // Endpoints refuse conversations that contain what they cannot
            // parse, even if one of their models wrote it.
            if !arguments.is_some_and(|value| value.is_object()) {
                wire.arguments = "{}".into();
            }
            if !valid_name(&wire.name) {
                wire.name = "unknown".into();
            }
        }
        let rejections = self.calls.accept(requests)?;
        // Reasoning is valid only for this model. Never persist it in the
        // provider-neutral journal.
        self.messages.extend(reasoning_items);
        let mut message = request(&text, &calls);
        if !reasoning_text.is_empty() {
            message[REASONING] = reasoning_text.into();
        }
        self.messages.push(message);
        self.messages.extend(
            rejections
                .into_iter()
                .map(|Rejection { id, reason }| self::answer(&id, failure(&reason))),
        );
        Ok(self.calls.start_next())
    }

    /// Record a result. Returns the next call of the same answer, if any.
    pub(crate) fn feedback(
        &mut self,
        result: &ToolResult,
        codecs: &Codecs,
    ) -> Result<Option<ToolCall>, Failure> {
        let (id, call) = self.calls.finish(result)?;
        self.messages
            .push(answer(&id, codecs.answer(&call, result.outcome())?));
        Ok(self.calls.start_next())
    }
}

/// Where compatible endpoints put the reasoning of an assistant message.
pub(crate) const REASONING: &str = "reasoning_content";

/// The names that Chat Completions accepts.
fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
}

fn request(text: &str, calls: &[WireCall]) -> Value {
    let calls = calls.iter().map(|wire| {
        json!({
            "id": wire.id,
            "type": "function",
            "function": {"name": wire.name, "arguments": wire.arguments}
        })
    });
    json!({"role": "assistant", "content": text, "tool_calls": calls.collect::<Vec<_>>()})
}

fn answer(id: &str, outcome: String) -> Value {
    json!({"role": "tool", "tool_call_id": id, "content": outcome})
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_agent::{
        ToolInvocation, ToolOutcome, ToolValue,
        conversation::{ToolExchange, TurnRecord},
        tools::ToolDescriptor,
    };
    use phenix_graph::ContractValue;
    use phenix_provider_json::{Codec, text};
    use std::collections::BTreeMap;

    fn accept(turn: &mut Turn, name: &str, arguments: &str) -> Option<ToolCall> {
        let call = WireCall {
            id: "call_1".into(),
            name: name.into(),
            arguments: arguments.into(),
        };
        let answer = Answer {
            calls: vec![call],
            text: "thinking".into(),
            ..Default::default()
        };
        turn.accept(answer).unwrap()
    }

    fn content(message: &Value) -> Value {
        serde_json::from_str(message["content"].as_str().unwrap()).unwrap()
    }

    fn done(call: ToolCall) -> ToolResult {
        ToolInvocation::new(call).complete(ToolOutcome::Succeeded {
            output: ToolValue::new(&42_i64),
        })
    }

    fn fixture() -> (Codecs, ModelContext) {
        let mut codecs = Codecs::new();
        codecs.register(text()).unwrap();
        codecs
            .register(Codec::serde::<i64>(json!({"type": "integer"})))
            .unwrap();
        let descriptor = ToolDescriptor {
            name: "lookup".into(),
            description: "Lookup".into(),
            arguments: String::schema(),
            result: i64::schema(),
        };
        let context = ModelContext {
            tools: BTreeMap::from([
                (
                    "local".into(),
                    BTreeMap::from([("lookup".into(), descriptor.clone())]),
                ),
                (
                    "remote".into(),
                    BTreeMap::from([("lookup".into(), descriptor)]),
                ),
            ]),
            ..Default::default()
        };
        (codecs, context)
    }

    #[test]
    fn reviewed_recovery_is_context_without_executable_tool_authority() {
        let context = ModelContext {
            recovery: vec![
                "Interrupted turn 0; local/removed: UNKNOWN; review: inspected, retain the effect"
                    .into(),
            ],
            ..Default::default()
        };
        let mut turn = Turn::new("continue", &[], &context, &Codecs::new()).unwrap();
        assert_eq!(turn.messages[0]["role"], "user");
        assert_eq!(turn.messages[0]["content"], context.recovery[0]);
        assert!(turn.declarations().is_empty());
        assert_eq!(accept(&mut turn, "removed", "{}"), None);
    }

    #[test]
    fn selected_tool_and_correlated_feedback_roundtrip() {
        let (codecs, context) = fixture();
        let mut turn = Turn::new("prompt", &[], &context, &codecs).unwrap();
        assert_eq!(turn.declarations().len(), 2);
        let call = accept(&mut turn, "tool_1", r#"{"value":"query"}"#).unwrap();
        assert_eq!(call.environment, "remote");
        assert_eq!(call.name, "lookup");
        assert_eq!(call.arguments.as_text(), Some("query"));
        let result = done(call);
        assert_eq!(turn.feedback(&result, &codecs).unwrap(), None);
        assert_eq!(turn.messages[1]["tool_calls"][0]["id"], "call_1");
        assert_eq!(turn.messages[2]["tool_call_id"], "call_1");
        assert_eq!(content(&turn.messages[2]), 42);
        assert!(turn.feedback(&result, &codecs).is_err());
    }

    #[test]
    fn arguments_that_a_model_wrapped_twice_still_work() {
        let (codecs, context) = fixture();
        for (written, meant) in [
            (json!({"value": "query"}).to_string(), "query"),
            // Any other JSON may be what the tool needs.
            (json!({"query": "a"}).to_string(), r#"{"query":"a"}"#),
            (json!({"value": 1}).to_string(), r#"{"value":1}"#),
        ] {
            let mut turn = Turn::new("prompt", &[], &context, &codecs).unwrap();
            let arguments = json!({"value": written}).to_string();
            let call = accept(&mut turn, "tool_0", &arguments).unwrap();
            assert_eq!(call.arguments.as_text(), Some(meant));
        }
    }

    #[test]
    fn malformed_calls_do_not_run_and_the_model_learns_why() {
        let (codecs, context) = fixture();
        for (name, arguments, reason) in [
            ("tool_99", r#"{"value":"query"}"#, "tool_1 (remote/lookup)"),
            ("local/lookup", r#"{"value":"query"}"#, "Unknown tool"),
            ("tool_0", r#"{"value":1}"#, "expected a string"),
            (
                "tool_0",
                r#"{"value":"query","other":1}"#,
                "only `value`. Its arguments must match this JSON schema: {",
            ),
            ("tool_0", r#"{"value":"#, "not valid JSON"),
        ] {
            let mut turn = Turn::new("prompt", &[], &context, &codecs).unwrap();
            assert_eq!(accept(&mut turn, name, arguments), None);
            let [_, request, answer] = &turn.messages[..] else {
                panic!("{:?}", turn.messages);
            };
            // What the next request repeats must be acceptable to endpoints.
            let function = &request["tool_calls"][0]["function"];
            assert!(valid_name(function["name"].as_str().unwrap()));
            serde_json::from_str::<Value>(function["arguments"].as_str().unwrap()).unwrap();
            assert_eq!(answer["tool_call_id"], "call_1");
            let failure = content(answer)["failure"].as_str().unwrap().to_owned();
            assert!(failure.contains(reason), "{failure}");
            // The model can correct it, but not try forever.
            assert!(accept(&mut turn, "tool_0", r#"{"value":"query"}"#).is_some());
        }
        let mut turn = Turn::new("prompt", &[], &context, &codecs).unwrap();
        for _ in 0..2 {
            assert_eq!(accept(&mut turn, "tool_99", "{}"), None);
        }
        let answer = Answer {
            calls: vec![WireCall::default()],
            ..Default::default()
        };
        assert!(turn.accept(answer).is_err());
    }

    #[test]
    fn calls_of_one_answer_run_one_after_the_other() {
        let (codecs, context) = fixture();
        let mut turn = Turn::new("prompt", &[], &context, &codecs).unwrap();
        let call = |id: &str, name: &str| WireCall {
            id: id.into(),
            name: name.into(),
            arguments: r#"{"value":"query"}"#.into(),
        };
        let answer = Answer {
            calls: vec![call("a", "tool_1"), call("a", "tool_9"), call("", "tool_0")],
            reasoning_text: "because".into(),
            ..Default::default()
        };
        let first = turn.accept(answer).unwrap().unwrap();
        assert_eq!(first.environment, "remote");
        let second = turn.feedback(&done(first), &codecs).unwrap().unwrap();
        assert_eq!(second.environment, "local");
        assert_eq!(turn.feedback(&done(second), &codecs).unwrap(), None);
        assert_eq!(turn.messages[1]["reasoning_content"], "because");
        let requested: BTreeSet<_> = turn.messages[1]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|call| call["id"].as_str().unwrap())
            .collect();
        let answered: BTreeSet<_> = turn.messages[2..]
            .iter()
            .map(|message| message["tool_call_id"].as_str().unwrap())
            .collect();
        assert_eq!(requested.len(), 3);
        assert_eq!(requested, answered);
    }

    #[test]
    fn durable_history_preserves_order_and_native_types() {
        let (codecs, mut context) = fixture();
        context.history.push(TurnRecord {
            prompt: "first".into(),
            images: Vec::new(),
            assistant: "héllo".into(),
            tools: vec![ToolExchange {
                position: 3,
                call: ToolCall {
                    name: "lookup".into(),
                    environment: "local".into(),
                    arguments: "query".into(),
                },
                outcome: ToolOutcome::Succeeded {
                    output: ToolValue::new(&42_i64),
                },
            }],
        });
        let turn = Turn::new("next", &[], &context, &codecs).unwrap();
        assert_eq!(turn.messages[1]["content"], "hé");
        assert_eq!(turn.messages[1]["tool_calls"][0]["id"], "history_0_0");
        assert_eq!(turn.messages[2]["tool_call_id"], "history_0_0");
        assert_eq!(turn.messages[3]["content"], "llo");
        assert_eq!(turn.messages[4]["content"], "next");
        context.history[0].tools[0].position = 2;
        assert!(Turn::new("next", &[], &context, &codecs).is_err());
    }

    #[test]
    fn failed_integer_tool_needs_no_unrelated_text_codec() {
        let mut codecs = Codecs::new();
        codecs
            .register(Codec::serde::<i64>(json!({"type": "integer"})))
            .unwrap();
        let context = ModelContext {
            tools: BTreeMap::from([(
                "local".into(),
                BTreeMap::from([(
                    "increment".into(),
                    ToolDescriptor {
                        name: "increment".into(),
                        description: String::new(),
                        arguments: i64::schema(),
                        result: i64::schema(),
                    },
                )]),
            )]),
            ..Default::default()
        };
        let mut turn = Turn::new("next", &[], &context, &codecs).unwrap();
        let call = accept(&mut turn, "tool_0", r#"{"value":1}"#).unwrap();
        let result = ToolInvocation::new(call).complete(ToolOutcome::Failed {
            output: None,
            reason: "denied".into(),
        });
        turn.feedback(&result, &codecs).unwrap();
        let content: Value =
            serde_json::from_str(turn.messages[2]["content"].as_str().unwrap()).unwrap();
        assert_eq!(content["failure"], "denied");
        assert!(content["output"].is_null());
    }

    #[test]
    fn history_replays_without_restoring_removed_tool_authority() {
        let (mut codecs, mut context) = fixture();
        codecs
            .register_for(
                "local",
                "lookup",
                Codec::new::<String>(
                    json!({"type": "object"}),
                    |_| Err(fail("archived mapping is encode-only")),
                    |query| Ok(json!({"archived_query": query})),
                ),
            )
            .unwrap();
        codecs
            .register_for(
                "local",
                "lookup",
                Codec::new::<i64>(
                    json!({"type": "string"}),
                    |_| Err(fail("archived mapping is encode-only")),
                    |count| Ok(json!(format!("archived-{count}"))),
                ),
            )
            .unwrap();
        context.history.push(TurnRecord {
            prompt: "first".into(),
            images: Vec::new(),
            assistant: "answer".into(),
            tools: vec![ToolExchange {
                position: 0,
                call: ToolCall {
                    name: "lookup".into(),
                    environment: "local".into(),
                    arguments: "query".into(),
                },
                outcome: ToolOutcome::Succeeded {
                    output: ToolValue::new(&42_i64),
                },
            }],
        });
        context.tools.clear();
        let mut turn = Turn::new("next", &[], &context, &codecs).unwrap();
        assert!(turn.declarations().is_empty());
        assert_eq!(turn.messages[2]["tool_call_id"], "history_0_0");
        let function = &turn.messages[1]["tool_calls"][0]["function"];
        let args: Value = serde_json::from_str(function["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(args, json!({"value": {"archived_query": "query"}}));
        assert_eq!(turn.messages[2]["content"], "archived-42");
        let historical_name = &function["name"].as_str().unwrap().to_owned();
        assert_eq!(
            accept(&mut turn, historical_name, r#"{"value":"query"}"#),
            None
        );
    }
}
