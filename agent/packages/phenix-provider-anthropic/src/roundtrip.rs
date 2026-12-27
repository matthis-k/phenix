//! Real HTTP requests and SSE responses.
use super::*;
use phenix_agent::{
    ToolCall, ToolInvocation, ToolOutcome, ToolValue, TurnPrompt,
    conversation::{ToolExchange, TurnRecord},
    model::{ModelOutput, ModelProblem, context::ModelContext, status::Usage},
    tools::ToolDescriptor,
};
use phenix_credentials::MemorySecret;
use phenix_graph::ContractValue;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread::{self, JoinHandle},
    time::Duration,
};
use zeroize::Zeroizing;

/// Answers one request per reply and returns the request bodies.
fn serve(replies: Vec<(u32, String)>) -> (String, JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1/messages", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let answer = |(status, body): (u32, String)| {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut headers = BTreeMap::new();
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(": ") {
                    headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
                }
            }
            assert_eq!(headers["x-api-key"], "fixture-key");
            assert_eq!(headers["anthropic-version"], anthropic::Client::API_VERSION);
            assert!(!headers.contains_key("authorization"));
            let mut request = vec![0; headers["content-length"].parse().unwrap()];
            reader.read_exact(&mut request).unwrap();
            let kind = if status == 200 {
                "text/event-stream"
            } else {
                "application/json"
            };
            write!(
                socket,
                "HTTP/1.1 {status} Fixture\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            serde_json::from_slice(&request).unwrap()
        };
        replies.into_iter().map(answer).collect()
    });
    (endpoint, server)
}

fn events(events: &[Value]) -> (u32, String) {
    let frame = |event: &Value| {
        format!(
            "event: {}\ndata: {event}\n\n",
            event["type"].as_str().unwrap()
        )
    };
    (200, events.iter().map(frame).collect())
}

/// A message with `blocks` as (start, deltas).
fn message(blocks: &[(Value, &[Value])], stop: &str) -> (u32, String) {
    let mut stream = vec![
        json!({"type": "message_start", "message": {
            "id": "msg", "type": "message", "role": "assistant", "model": "fixture",
            "content": [], "stop_reason": null, "stop_sequence": null,
            "usage": {"input_tokens": 10, "output_tokens": 1,
                "cache_read_input_tokens": 200, "cache_creation_input_tokens": 30}}}),
        json!({"type": "ping"}),
    ];
    for (index, (block, deltas)) in blocks.iter().enumerate() {
        stream.push(json!({"type": "content_block_start", "index": index, "content_block": block}));
        for delta in *deltas {
            stream.push(json!({"type": "content_block_delta", "index": index, "delta": delta}));
        }
        stream.push(json!({"type": "content_block_stop", "index": index}));
    }
    stream.push(
        json!({"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": null},
        "usage": {"output_tokens": 7, "output_tokens_details": {"thinking_tokens": 4}}}),
    );
    stream.push(json!({"type": "message_stop"}));
    events(&stream)
}

fn text(text: &str) -> (Value, Vec<Value>) {
    (
        json!({"type": "text", "text": ""}),
        vec![json!({"type": "text_delta", "text": text})],
    )
}

fn backend(endpoint: String) -> Backend {
    let mut codecs = Codecs::new();
    codecs.register(phenix_provider_json::text()).unwrap();
    let key = MemorySecret::new(Zeroizing::new("fixture-key".into()));
    Backend {
        effort: None,
        endpoint,
        authorize: Arc::new(move || {
            let key = phenix_credentials::SecretSource::load(&key)
                .map_err(|error| fail(error.to_string()))?;
            Authorization::header("x-api-key", key)
        }),
        limits: Limits {
            timeout: Some(Duration::from_secs(5)),
            ..Default::default()
        },
        codecs,
        carried: Default::default(),
        turn: None,
    }
}

fn respond(backend: &mut Backend, input: ModelInput) -> Vec<Result<ModelOutput, Failure>> {
    let profile = ModelProfile::new("anthropic", "claude-opus-5-6");
    backend.respond(input, &profile, None).unwrap().collect()
}

fn prompt(context: ModelContext) -> ModelInput {
    ModelInput::Prompt(TurnPrompt {
        text: "next".into(),
        images: Vec::new(),
        context: context.into(),
    })
}

fn lookup(output: &str) -> ToolExchange {
    ToolExchange {
        position: 0,
        call: ToolCall {
            name: "lookup".into(),
            environment: "local".into(),
            arguments: "earlier".into(),
        },
        outcome: ToolOutcome::Succeeded {
            output: ToolValue::new(&output.to_owned()),
        },
    }
}

#[test]
fn a_tool_call_returns_the_signed_answer_unchanged() {
    let (opening, words) = text("looking");
    let (last, done) = text("done");
    let (endpoint, server) = serve(vec![
        message(
            &[
                (
                    json!({"type": "thinking", "thinking": "", "signature": ""}),
                    &[json!({"type": "signature_delta", "signature": "opaque"})],
                ),
                (opening, &words),
                (
                    json!({"type": "tool_use", "id": "toolu_1", "name": "tool_0", "input": {}}),
                    &[
                        json!({"type": "input_json_delta", "partial_json": "{\"value\":"}),
                        json!({"type": "input_json_delta", "partial_json": "\"query\"}"}),
                    ],
                ),
            ],
            "tool_use",
        ),
        message(&[(last.clone(), &done)], "end_turn"),
        message(&[(last, &done)], "end_turn"),
    ]);
    let mut backend = backend(endpoint);
    let descriptor = ToolDescriptor {
        name: "lookup".into(),
        description: "Lookup".into(),
        arguments: String::schema(),
        result: String::schema(),
    };
    let context = ModelContext {
        tools: [("local".into(), [("lookup".into(), descriptor)].into())].into(),
        history: vec![TurnRecord {
            prompt: "first".into(),
            images: Vec::new(),
            assistant: String::new(),
            tools: vec![lookup("found")],
        }],
        ..Default::default()
    };
    let mut later = context.clone();
    later.history.push(TurnRecord {
        prompt: "next".into(),
        images: Vec::new(),
        assistant: "lookingdone".into(),
        tools: Vec::new(),
    });
    let output = respond(&mut backend, prompt(context));
    let [
        Ok(ModelOutput::Info),
        Ok(ModelOutput::Delta(shown)),
        Ok(ModelOutput::Status(status)),
        Ok(ModelOutput::Tool(call)),
    ] = output.as_slice()
    else {
        panic!("unexpected output");
    };
    assert_eq!(shown, "looking");
    assert_eq!(call.arguments.as_text(), Some("query"));
    assert_eq!(
        status.usage,
        Some(Usage {
            input_tokens: Some(240),
            output_tokens: Some(7),
            cached_input_tokens: Some(200),
            cache_write_tokens: Some(30),
            reasoning_tokens: Some(4),
        })
    );
    let result = ToolInvocation::new(call.clone()).complete(ToolOutcome::Failed {
        output: None,
        reason: "denied".into(),
    });
    let output = respond(&mut backend, ModelInput::ToolResult(result));
    assert!(matches!(output.last(), Some(Ok(ModelOutput::Complete))));
    let output = respond(&mut backend, prompt(later));
    assert!(matches!(output.last(), Some(Ok(ModelOutput::Complete))));

    let requests = server.join().unwrap();
    let outcome = |value: Value| value.to_string();
    assert_eq!(
        requests[0]["tool_choice"],
        json!({"type": "auto", "disable_parallel_tool_use": true})
    );
    assert_eq!(requests[0]["tools"][0]["name"], "tool_0");
    assert_eq!(
        requests[0]["tools"][0]["input_schema"]["required"],
        json!(["value"])
    );
    // History has no blank text, which the API rejects.
    assert_eq!(
        requests[0]["messages"],
        json!([
            {"role": "user", "content": "first"},
            {"role": "assistant", "content": [{"type": "tool_use", "id": "history_0_0",
                "name": "tool_0", "input": {"value": "earlier"}}]},
            {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "history_0_0",
                "content": outcome(json!({"output": "found", "failure": null})), "is_error": false}]},
            {"role": "user", "content": "next"},
        ])
    );
    let sent = requests[1]["messages"].as_array().unwrap();
    assert_eq!(sent[..4], requests[0]["messages"].as_array().unwrap()[..]);
    let answer = &sent[4]["content"];
    assert_eq!(
        answer[0],
        json!({"type": "thinking", "thinking": "", "signature": "opaque"})
    );
    assert_eq!(answer[1]["text"], "looking");
    assert_eq!(answer[2]["id"], "toolu_1");
    assert_eq!(answer[2]["input"], json!({"value": "query"}));
    assert_eq!(
        sent[5]["content"],
        json!([{"type": "tool_result", "tool_use_id": "toolu_1",
            "content": outcome(json!({"output": null, "failure": "denied"})), "is_error": true}])
    );
    // The next turn only appends, so the API still has the rest cached.
    let next = requests[2]["messages"].as_array().unwrap();
    assert_eq!(next[..6], sent[..]);
    assert_eq!(next[6]["content"][0]["text"], "done");
    assert_eq!(next[7], json!({"role": "user", "content": "next"}));
}

#[test]
fn answers_that_end_early_are_explained() {
    let (block, words) = text("partial");
    let stopped = |reason| message(&[(block.clone(), &words)], reason);
    let mut cut = stopped("end_turn");
    cut.1.truncate(cut.1.rfind("event: message_stop").unwrap());
    let overloaded = json!({"type": "error", "error": {"type": "overloaded_error"}});
    for (reply, shown) in [
        (
            stopped("max_tokens"),
            "The answer reached the output limit. Ask for a shorter one.",
        ),
        (
            stopped("schema_enforcement_failed"),
            "The provider sent an answer that Phenix cannot read (schema_enforcement_failed).",
        ),
        (
            cut,
            "The provider sent an answer that Phenix cannot read (incomplete answer).",
        ),
        (
            events(&[overloaded]),
            "The provider could not answer right now. Send again in a moment.",
        ),
        (
            (
                400,
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"secret"}}"#
                    .into(),
            ),
            "The provider refused the request (HTTP 400, invalid_request_error).",
        ),
    ] {
        let (endpoint, server) = serve(vec![reply]);
        let output = respond(&mut backend(endpoint), prompt(Default::default()));
        let error = output.last().unwrap().as_ref().err().unwrap();
        assert_eq!(ModelProblem::from_error(error).unwrap().message(), shown);
        server.join().unwrap();
    }
}

#[test]
fn an_unselected_tool_does_not_run_and_the_model_learns_why() {
    let (block, words) = text("done");
    let request = || {
        message(
            &[(
                json!({"type": "tool_use", "id": "toolu_1", "name": "tool_0", "input": {}}),
                &[json!({"type": "input_json_delta", "partial_json": "{\"value\":\"query\"}"})],
            )],
            "tool_use",
        )
    };
    let (endpoint, server) = serve(vec![request(), message(&[(block, &words)], "end_turn")]);
    let output = respond(&mut backend(endpoint), prompt(Default::default()));
    assert!(matches!(output.last(), Some(Ok(ModelOutput::Complete))));
    let is_tool =
        |output: &Result<ModelOutput, Failure>| matches!(output, Ok(ModelOutput::Tool(_)));
    assert!(!output.iter().any(is_tool));
    let requests = server.join().unwrap();
    assert!(requests[0].get("tools").is_none());
    let result = &requests[1]["messages"][2]["content"][0];
    assert_eq!(result["tool_use_id"], "toolu_1");
    assert_eq!(result["is_error"], true);

    let (endpoint, server) = serve(vec![request(), request(), request()]);
    let output = respond(&mut backend(endpoint), prompt(Default::default()));
    let error = output.last().unwrap().as_ref().err().unwrap();
    assert!(ModelProblem::from_error(error).is_some());
    server.join().unwrap();
}
