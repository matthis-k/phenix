//! Real HTTP requests and SSE responses through the ordinary host composition.
use super::*;
use phenix_agent::{
    AgentEvent,
    frontend::run_turn,
    harness::{self, Composition, Environment},
    tools::Tool,
};
use phenix_credentials::{MemorySecret, SecretSource, SecretStore};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};
use zeroize::Zeroizing;

fn fixture_authorize(credentials: Arc<MemorySecret>) -> Authorize {
    Arc::new(move || {
        let key = credentials
            .load()
            .map_err(|error| fail(error.to_string()))?;
        Authorization::header(
            "authorization",
            Zeroizing::new(format!("Bearer {}", key.as_str())),
        )
    })
}

fn read_request(socket: &mut TcpStream, expected_key: &str) -> Value {
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    socket
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(socket);
    let mut length = None;
    let mut authorized = false;
    loop {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).unwrap() > 0);
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = Some(value.trim().parse::<usize>().unwrap());
            }
            if name.eq_ignore_ascii_case("authorization") {
                authorized = value.trim() == format!("Bearer {expected_key}");
            }
        }
    }
    assert!(authorized);
    let mut body = vec![0; length.unwrap()];
    reader.read_exact(&mut body).unwrap();
    serde_json::from_slice(&body).unwrap()
}

fn reply(socket: &mut TcpStream, frames: &[Value]) {
    let mut body = String::new();
    for frame in frames {
        body.push_str(&format!("data: {frame}\n\n"));
    }
    if !frames
        .iter()
        .any(|frame| frame["type"] == "response.completed")
    {
        body.push_str("data: [DONE]\n\n");
    }
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}

fn delta(value: Value, finish: Value) -> Value {
    json!({"choices": [{"index": 0, "delta": value, "finish_reason": finish}]})
}

#[test]
fn streamed_tool_roundtrip_runs_native_tool_in_basic_and_extended_harnesses() {
    // `responses` says whether that format is used, and then for a plan.
    for (advanced, omit_parallel, responses) in [
        (false, false, None),
        (true, false, None),
        (true, true, None),
        (false, false, Some(true)),
        (true, false, Some(true)),
        (true, false, Some(false)),
    ] {
        let protocol = if omit_parallel {
            super::ChatCompletions::default().without_parallel_tool_calls_parameter()
        } else {
            super::ChatCompletions::default()
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let route = if responses.is_some() {
            "responses"
        } else {
            "chat/completions"
        };
        let endpoint = format!("http://{}/v1/{route}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let accept = || {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                loop {
                    match listener.accept() {
                        Ok((socket, _)) => return socket,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(std::time::Instant::now() < deadline);
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(error) => panic!("fixture accept: {error}"),
                    }
                }
            };
            let mut first = accept();
            let body = read_request(&mut first, "fixture-key");
            let expected = (!omit_parallel).then_some(json!(false));
            assert_eq!(body.get("parallel_tool_calls"), expected.as_ref());
            let name = if advanced { "tool_1" } else { "tool_0" };
            let expected_output = if advanced {
                json!({"count": 42})
            } else {
                json!(21)
            };
            if let Some(plan) = responses {
                assert_eq!(body["input"][0]["content"], "look up the value");
                assert_eq!(body["store"], false);
                assert_eq!(body["stream"], true);
                assert!(body.get("messages").is_none());
                let tools = if plan {
                    assert_eq!(body["tools"][0]["type"], "namespace");
                    &body["tools"][0]["tools"]
                } else {
                    &body["tools"]
                };
                assert_eq!(tools[0]["type"], "function");
                assert_eq!(
                    tools.as_array().unwrap().len(),
                    if advanced { 2 } else { 1 }
                );
                let mut call = json!({"type":"function_call","name":name,
                    "call_id":"call_fixture","arguments":"{\"value\":\"query\"}"});
                if plan {
                    call["namespace"] = json!("phenix");
                }
                let message = |text: &str| json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]});
                reply(
                    &mut first,
                    &[
                        json!({"type":"response.output_text.delta","delta":"looking"}),
                        json!({"type":"response.completed","response":{"status":"completed","output":[
                            {"type":"reasoning","encrypted_content":"opaque"},
                            message("looking"),
                            call
                        ]}}),
                    ],
                );
                drop(first);
                let mut second = accept();
                let body = read_request(&mut second, "rotated-key");
                let input = &body["input"];
                assert_eq!(input[1]["encrypted_content"], "opaque");
                assert_eq!(input[2]["content"], "looking");
                assert_eq!(input[3]["call_id"], "call_fixture");
                assert_eq!(input[3]["namespace"].as_str(), plan.then_some("phenix"));
                assert_eq!(input[4]["type"], "function_call_output");
                assert_eq!(input[4]["call_id"], "call_fixture");
                let result: Value =
                    serde_json::from_str(input[4]["output"].as_str().unwrap()).unwrap();
                assert_eq!(result["output"], expected_output);
                reply(
                    &mut second,
                    &[
                        json!({"type":"response.output_text.delta","delta":"done"}),
                        json!({"type":"response.completed","response":{"status":"completed",
                        "output":[message("done")],"usage":{"input_tokens":22,"output_tokens":5}}}),
                    ],
                );
                return;
            }
            assert_eq!(
                body["tools"].as_array().unwrap().len(),
                if advanced { 2 } else { 1 }
            );
            assert_eq!(body["messages"][0]["content"], "look up the value");
            reply(
                &mut first,
                &[
                    delta(json!({"content": "looking"}), Value::Null),
                    delta(
                        json!({"tool_calls": [{
                            "index": 0,
                            "id": "call_fixture",
                            "type": "function",
                            "function": {"name": name, "arguments": "{\"value\":"}
                        }]}),
                        Value::Null,
                    ),
                    delta(
                        json!({"tool_calls": [{
                            "index": 0,
                            "function": {"arguments": "\"query\"}"}
                        }]}),
                        Value::Null,
                    ),
                    delta(json!({}), json!("tool_calls")),
                ],
            );
            drop(first);

            let mut second = accept();
            let body = read_request(&mut second, "rotated-key");
            assert_eq!(body.get("parallel_tool_calls"), expected.as_ref());
            let messages = body["messages"].as_array().unwrap();
            assert_eq!(messages.len(), 3);
            assert_eq!(messages[1]["content"], "looking");
            assert_eq!(messages[1]["tool_calls"][0]["id"], "call_fixture");
            assert_eq!(messages[2]["tool_call_id"], "call_fixture");
            let result: Value =
                serde_json::from_str(messages[2]["content"].as_str().unwrap()).unwrap();
            assert_eq!(result["output"], expected_output);
            assert!(result["failure"].is_null());
            reply(
                &mut second,
                &[
                    delta(json!({"content": "done"}), Value::Null),
                    delta(json!({}), json!("stop")),
                ],
            );
        });

        #[derive(phenix_graph::ContractValue)]
        #[contract(schema = "fixture.lookup-answer")]
        struct LookupAnswer {
            number: i64,
        }

        let credentials = Arc::new(MemorySecret::new(Zeroizing::new("fixture-key".into())));
        let environment = |owner: &str, value, remote: bool| {
            let credentials = credentials.clone();
            let tool = Tool::new("lookup", move |query: String| {
                assert_eq!(query, "query");
                credentials
                    .save(Zeroizing::new("rotated-key".into()))
                    .unwrap();
                Ok::<_, String>(LookupAnswer { number: value })
            });
            let schema = if remote {
                json!({"type":"object","properties":{"count":{"type":"integer"}},"required":["count"],"additionalProperties":false})
            } else {
                json!({"type":"integer"})
            };
            let codec = phenix_provider_json::Codec::new::<LookupAnswer>(
                schema,
                move |value| {
                    let number = if remote {
                        value["count"].as_i64()
                    } else {
                        value.as_i64()
                    };
                    number.map(|number| LookupAnswer { number }).ok_or_else(|| {
                        phenix_graph::Failure::application_message("invalid lookup result")
                    })
                },
                move |answer| {
                    Ok(if remote {
                        json!({"count":answer.number})
                    } else {
                        json!(answer.number)
                    })
                },
            );
            Environment::new().with_plugin(
                owner,
                phenix_provider_json::with_codecs(tool, [codec]),
                [("lookup".into(), Default::default())].into(),
            )
        };
        let local = environment("local-tools", 21, false);
        let additional = if advanced {
            BTreeMap::from([("remote".into(), environment("remote-tools", 42, true))])
        } else {
            BTreeMap::new()
        };
        let models = harness::Models::new().try_with_tool_contributions(
            harness::DEFAULT_MODEL_PLUGIN,
            move |_, selected| {
                let mut codecs = Codecs::new();
                codecs.register(phenix_provider_json::text())?;
                let codecs = codecs.with_selected(selected)?;
                Ok(Model::new(
                    "openai-model",
                    ModelProfile::new("openai", "fixture").capability("tools"),
                    move || Backend {
                        effort: None,
                        protocol: match responses {
                            Some(plan) => super::Wire::Responses { plan },
                            None => super::Wire::Chat(protocol.clone()),
                        },
                        endpoint: endpoint.clone(),
                        authorize: fixture_authorize(credentials.clone()),
                        limits: Limits {
                            timeout: Some(Duration::from_secs(5)),
                            ..Default::default()
                        },
                        codecs: codecs.clone(),
                        mark_reasoning: Default::default(),
                        conversation: Default::default(),
                        carried: Default::default(),
                        turn: None,
                    },
                ))
            },
        );
        let kernel = harness::compose_selected(
            models,
            Default::default(),
            local,
            additional,
            Composition::default(),
        )
        .unwrap();
        let mut events = Vec::new();
        run_turn(
            &kernel,
            "look up the value".into(),
            Default::default(),
            |event| {
                events.push(event.clone());
            },
        )
        .unwrap();
        server.join().unwrap();
        assert!(events.contains(&AgentEvent::Delta("looking".into())));
        assert!(events.contains(&AgentEvent::Delta("done".into())));
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::ToolRequested(call)
                if call.environment == if advanced { "remote" } else { "local" }
        )));
        assert_eq!(events.last(), Some(&AgentEvent::Completed));
    }
}

/// The model asks for a tool wrongly, corrects itself with two calls at once,
/// and its provider insists on the reasoning of an earlier turn.
#[test]
fn a_turn_survives_wrong_and_simultaneous_tool_calls() {
    use phenix_agent::{
        ToolCall, ToolInvocation, ToolOutcome, ToolValue, TurnPrompt,
        conversation::TurnRecord,
        model::{ModelOutput, context::ModelContext},
        tools::ToolDescriptor,
    };
    use phenix_graph::ContractValue;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1/x", listener.local_addr().unwrap());
    let call = |index: u64, name: &str, arguments: &str| json!({"index":index,"id":format!("call_{index}"),"type":"function","function":{"name":name,"arguments":arguments}});
    let answers = [
        vec![
            delta(
                json!({"reasoning_content":"hm","tool_calls":[call(0, "lookup", "{")]}),
                Value::Null,
            ),
            delta(json!({}), json!("tool_calls")),
        ],
        vec![
            delta(
                json!({"tool_calls":[call(0, "tool_0", r#"{"value":"a"}"#), call(1, "tool_0", r#"{"value":"b"}"#)]}),
                Value::Null,
            ),
            delta(json!({}), json!("tool_calls")),
        ],
        vec![delta(
            json!({"reasoning_content":"ah","content":"done"}),
            json!("stop"),
        )],
        vec![delta(json!({"content":"bye"}), json!("stop"))],
    ];
    let server = thread::spawn(move || {
        let (mut refused, _) = listener.accept().unwrap();
        let mut requests = vec![read_request(&mut refused, "fixture-key")];
        let error =
            json!({"error":{"message":"The `reasoning_content` must be passed back"}}).to_string();
        write!(refused, "HTTP/1.1 400 Bad\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{error}", error.len()).unwrap();
        for answer in answers {
            let (mut socket, _) = listener.accept().unwrap();
            requests.push(read_request(&mut socket, "fixture-key"));
            reply(&mut socket, &answer);
        }
        requests
    });
    let mut codecs = Codecs::new();
    codecs.register(phenix_provider_json::text()).unwrap();
    let mut backend = Backend {
        effort: None,
        protocol: Wire::Chat(ChatCompletions::default()),
        endpoint,
        authorize: fixture_authorize(Arc::new(MemorySecret::new(Zeroizing::new(
            "fixture-key".into(),
        )))),
        limits: Limits {
            timeout: Some(Duration::from_secs(5)),
            ..Default::default()
        },
        codecs,
        mark_reasoning: Default::default(),
        conversation: Default::default(),
        carried: Default::default(),
        turn: None,
    };
    let descriptor = ToolDescriptor {
        name: "lookup".into(),
        description: "Lookup".into(),
        arguments: String::schema(),
        result: String::schema(),
    };
    let context = ModelContext {
        tools: [("local".into(), [("lookup".into(), descriptor)].into())].into(),
        history: vec![TurnRecord {
            prompt: "hi".into(),
            images: vec![],
            assistant: "hello".into(),
            tools: vec![],
        }],
        ..Default::default()
    };
    let mut later = context.clone();
    later.history.push(TurnRecord {
        prompt: "go".into(),
        images: vec![],
        assistant: "done".into(),
        tools: vec![],
    });
    let prompt = |text: &str, context: ModelContext| {
        ModelInput::Prompt(TurnPrompt {
            text: text.into(),
            images: vec![],
            context: context.into(),
        })
    };
    let mut input = prompt("go", context);
    let mut ran = vec![];
    loop {
        let profile = ModelProfile::new("fixture", "fixture");
        let output = backend
            .respond(input, &profile, None)
            .unwrap()
            .last()
            .unwrap()
            .unwrap();
        let ModelOutput::Tool(call) = output else {
            break;
        };
        let call: ToolCall = call;
        let query = call.arguments.as_text().unwrap().to_owned();
        input =
            ModelInput::ToolResult(ToolInvocation::new(call).complete(ToolOutcome::Succeeded {
                output: ToolValue::new(&format!("found {query}")),
            }));
        ran.push(query);
    }
    assert_eq!(ran, ["a", "b"]);
    let profile = ModelProfile::new("fixture", "fixture");
    let next = backend.respond(prompt("more", later), &profile, None);
    assert!(next.unwrap().all(|output| output.is_ok()));
    let mut requests = server.join().unwrap();
    // The next turn only appends, so the provider still has the rest cached.
    let next = requests.pop().unwrap();
    let before = requests.last().unwrap();
    assert_eq!(next["tools"], before["tools"]);
    let sent = before["messages"].as_array().unwrap();
    let (repeated, new) = next["messages"].as_array().unwrap().split_at(sent.len());
    assert_eq!(repeated, sent);
    assert_eq!(
        new,
        [
            json!({"role":"assistant","content":"done","reasoning_content":"ah"}),
            json!({"role":"user","content":"more"}),
        ]
    );
    assert!(
        requests[0]["messages"][1]
            .get("reasoning_content")
            .is_none()
    );
    let last = requests[3]["messages"].as_array().unwrap();
    assert_eq!(last[1]["reasoning_content"], "(not stored)");
    assert_eq!(last[3]["reasoning_content"], "hm");
    assert_eq!(last[3]["tool_calls"][0]["function"]["arguments"], "{}");
    assert!(
        last[4]["content"]
            .as_str()
            .unwrap()
            .contains("tool_0 (local/lookup)")
    );
    assert_eq!(last[5]["tool_calls"].as_array().unwrap().len(), 2);
    assert_eq!(last[6]["tool_call_id"], "call_0");
    assert!(last[7]["content"].as_str().unwrap().contains("found b"));
}

#[test]
fn cancelling_a_stalled_provider_retires_its_owned_stream() {
    use phenix_agent::frontend::{Turn, TurnPoll, worker::JobWorker};
    use std::{sync::mpsc::sync_channel, time::Instant};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let (started, observed) = sync_channel(1);
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline);
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("fixture accept: {error}"),
            }
        };
        read_request(&mut socket, "fixture-key");
        started.send(()).unwrap();
        // Do not send any HTTP response. A cancelled transfer must close
        // its socket before the provider's ordinary deadline.
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut byte = [0_u8; 1];
        assert_eq!(socket.read(&mut byte).unwrap(), 0);
    });
    let kernel = harness::compose(
        move |_| {
            let credentials = Arc::new(MemorySecret::new(Zeroizing::new("fixture-key".into())));
            Model::new(
                "openai-model",
                ModelProfile::new("openai", "fixture"),
                move || Backend {
                    effort: None,
                    protocol: super::Wire::Chat(super::ChatCompletions::default()),
                    endpoint: endpoint.clone(),
                    authorize: fixture_authorize(credentials.clone()),
                    limits: Limits {
                        timeout: Some(Duration::from_secs(30)),
                        ..Default::default()
                    },
                    codecs: Codecs::new(),
                    mark_reasoning: Default::default(),
                    conversation: Default::default(),
                    carried: Default::default(),
                    turn: None,
                },
            )
        },
        Environment::new(),
        BTreeMap::new(),
        Composition::default(),
    )
    .unwrap();
    let mut worker = JobWorker::new().unwrap();
    let mut turn = Turn::begin(&kernel, "stall".into(), Default::default()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut saw_request = false;
    loop {
        match turn.poll().unwrap() {
            TurnPoll::Job(job) => {
                let result = worker
                    .execute(job, || {
                        saw_request |= observed.try_recv().is_ok();
                        saw_request || Instant::now() >= deadline
                    })
                    .unwrap();
                match result {
                    Some(completion) => turn.complete_job(completion).unwrap(),
                    None => {
                        turn.cancel().unwrap();
                        break;
                    }
                }
            }
            TurnPoll::Events(_) => {}
            _ => panic!("unexpected stalled-provider state"),
        }
        assert!(Instant::now() < deadline);
    }
    assert!(saw_request);
    server.join().unwrap();
}
