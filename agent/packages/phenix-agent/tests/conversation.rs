//! Real SQLite restoration and provider-visible history. No fake storage.

use phenix_agent::{
    AgentEvent, ImagesCodec, PromptImage, ToolCall, ToolOutcome, UserPrompt,
    conversation::{
        Conversation, ConversationCodec, PartsCodec, PromptPart, PromptParts, PromptSender,
        ToolExchange, TurnRecord,
    },
    harness::{self, Composition, Environment},
    model::{context::ModelContext, fake::provider},
    tools::ToolValue,
};
use phenix_storage::{Address, Codec, Grant, Operation, Registry, Scope};
use std::{
    collections::BTreeMap,
    num::NonZeroUsize,
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

fn provision(path: &Path) -> Conversation {
    let registry = Registry::new();
    registry.mount_sqlite("conversation", path).unwrap();
    let address = Address::parse("store://conversation/turns").unwrap();
    registry
        .register(&address, ConversationCodec.schema())
        .unwrap();
    let session = registry.session([Grant::new(
        Scope::Dataset(address.clone()),
        [Operation::Read, Operation::Write],
    )]);
    Conversation::new(session, address, Some(8), Some(128 * 1024))
}

#[test]
fn reopen_storage_and_observe_previous_turn_in_actual_model_context() {
    let path = std::env::temp_dir().join(format!(
        "phenix-history-{}-{}.sqlite",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let first = TurnRecord {
        prompt: "previous question".into(),
        images: Vec::new(),
        assistant: "previous answer".into(),
        tools: Vec::new(),
    };
    {
        let history = provision(&path);
        assert!(history.append(1, &first).is_err());
        history.append(0, &first).unwrap();
        assert!(history.append(0, &first).is_err());
    }
    {
        let history = provision(&path);
        assert_eq!(history.load().unwrap(), vec![first.clone()]);
        assert_eq!(history.first_prompt().unwrap(), Some(first.prompt.clone()));
        let kernel = harness::compose(
            |_| provider(),
            Environment::new(),
            BTreeMap::new(),
            Composition {
                extensions: vec![history.extension()],
                ..Default::default()
            },
        )
        .unwrap();
        let expected = ModelContext {
            tools: BTreeMap::from([("local".into(), BTreeMap::new())]),
            history: vec![first.clone()],
            ..Default::default()
        };
        let mut response = String::new();
        history
            .run_turn(
                &kernel,
                "inspect restored history".into(),
                Default::default(),
                |event| {
                    if let AgentEvent::Delta(text) = event {
                        response.push_str(text);
                    }
                },
            )
            .unwrap();
        assert_eq!(response, format!("{expected:#?}"));
        println!("[restored-model-context] {response}");
        let turns = history.load().unwrap();
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[1].assistant, response);
        assert!(
            history
                .run_turn(
                    &kernel,
                    "cancel before execution".into(),
                    phenix_agent::frontend::TurnLimits {
                        max_jobs: Some(0),
                        ..Default::default()
                    },
                    |_| {}
                )
                .is_err()
        );
        assert_eq!(history.load().unwrap(), turns);
        let mut next_response = String::new();
        history
            .run_turn(
                &kernel,
                "inspect latest history".into(),
                Default::default(),
                |event| {
                    if let AgentEvent::Delta(text) = event {
                        next_response.push_str(text);
                    }
                },
            )
            .unwrap();
        let latest = ModelContext {
            history: turns,
            ..expected
        };
        assert_eq!(next_response, format!("{latest:#?}"));
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn recent_turns_trim_the_model_context_but_not_the_stored_history() {
    let path = std::env::temp_dir().join(format!("phenix-recent-{}.sqlite", std::process::id()));
    let registry = Registry::new();
    registry.mount_sqlite("conversation", &path).unwrap();
    let address = Address::parse("store://conversation/turns").unwrap();
    let parts = Address::parse("store://conversation/parts").unwrap();
    registry
        .register(&address, ConversationCodec.schema())
        .unwrap();
    registry.register(&parts, PartsCodec.schema()).unwrap();
    let grant = |address: &Address| {
        let operations = [Operation::Read, Operation::Write];
        Grant::new(Scope::Dataset(address.clone()), operations)
    };
    let session = registry.session([grant(&address), grant(&parts)]);
    let history = Conversation::new(session.clone(), address, None, None).with_parts(parts.clone());
    let turns: Vec<_> = (0..5)
        .map(|index| TurnRecord {
            prompt: index.to_string(),
            images: Vec::new(),
            assistant: String::new(),
            tools: Vec::new(),
        })
        .collect();
    for (index, turn) in turns.iter().enumerate() {
        history.append(index, turn).unwrap();
    }
    // An agent caused turns 2 and 4.
    for index in ["2", "4"] {
        let sender = PromptSender {
            id: "s-2".into(),
            name: "agent".into(),
        };
        let part = PromptPart {
            sender: Some(sender),
            text_bytes: 1,
            images: 0,
        };
        let written = PromptParts { parts: vec![part] };
        session.put(&parts, index, &written, &PartsCodec).unwrap();
    }
    let compose = |extensions| {
        harness::compose(
            |_| provider(),
            Environment::new(),
            BTreeMap::new(),
            Composition {
                extensions,
                ..Default::default()
            },
        )
    };
    let recent = |keep| history.recent_turns(NonZeroUsize::new(keep).unwrap(), Arc::new(|| None));
    // The trimming step needs the conversation step it follows.
    assert!(compose(vec![recent(2)]).is_err());
    let kernel = compose(vec![recent(2), history.extension()]).unwrap();
    // Three turns of the user are one too many, which is no reason to change the
    // start yet. With the fourth, two leave.
    for start in [0, 3] {
        let expected = ModelContext {
            tools: BTreeMap::from([("local".into(), BTreeMap::new())]),
            history: history.load().unwrap()[start..].to_vec(),
            ..Default::default()
        };
        let mut response = String::new();
        history
            .run_turn(&kernel, "inspect".into(), Default::default(), |event| {
                if let AgentEvent::Delta(text) = event {
                    response.push_str(text);
                }
            })
            .unwrap();
        assert_eq!(response, format!("{expected:#?}"));
    }
    assert_eq!(history.load().unwrap()[..5], turns);

    // Notes count from the first stored turn, also when older turns are gone.
    let long = "x".repeat(2000);
    let exchange = ToolExchange {
        position: 0,
        call: ToolCall {
            name: "read".into(),
            arguments: ToolValue::new(&"file".to_owned()),
            environment: "local".into(),
        },
        outcome: ToolOutcome::Succeeded {
            output: ToolValue::new(&long),
        },
    };
    let with_tool = TurnRecord {
        tools: vec![exchange],
        ..turns[0].clone()
    };
    history.append(7, &with_tool).unwrap();
    history.append(8, &turns[0]).unwrap();
    let mut expected = ModelContext {
        tools: BTreeMap::from([("local".into(), BTreeMap::new())]),
        history: history.load().unwrap()[6..].to_vec(),
        ..Default::default()
    };
    let note = "[Phenix left out this old result of 2000 bytes. Its ID is 8.1.]";
    expected.history[1].tools[0].outcome = ToolOutcome::Succeeded {
        output: ToolValue::new(&note.to_owned()),
    };
    let keep = NonZeroUsize::new(2).unwrap();
    let extension = history.recent_turns(keep, Arc::new(|| Some(1000)));
    let kernel = compose(vec![extension, history.extension()]).unwrap();
    let mut response = String::new();
    history
        .run_turn(&kernel, "inspect".into(), Default::default(), |event| {
            if let AgentEvent::Delta(text) = event {
                response.push_str(text);
            }
        })
        .unwrap();
    assert_eq!(response, format!("{expected:#?}"));
    assert_eq!(history.load().unwrap()[7], with_tool);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn read_only_grant_does_not_allow_appending_history() {
    let registry = Registry::new();
    registry.mount_memory("conversation").unwrap();
    let address = Address::parse("store://conversation/turns").unwrap();
    registry
        .register(&address, ConversationCodec.schema())
        .unwrap();
    let session = registry.session([Grant::new(
        Scope::Dataset(address.clone()),
        [Operation::Read],
    )]);
    let history = Conversation::new(session, address, Some(8), Some(1024));
    assert!(history.load().unwrap().is_empty());
    assert_eq!(history.first_prompt().unwrap(), None);
    let record = TurnRecord {
        prompt: "question".into(),
        images: Vec::new(),
        assistant: "answer".into(),
        tools: Vec::new(),
    };
    assert!(matches!(
        history.append(0, &record),
        Err(phenix_storage::Error::Denied)
    ));
}

#[test]
fn typed_tool_failure_without_output_persists_in_both_compositions() {
    use phenix_agent::{ToolOutcome, ToolValue, mock::MockModel, tools::Tool};
    for environment in ["local", "reference"] {
        let registry = Registry::new();
        registry.mount_memory("conversation").unwrap();
        let address = Address::parse("store://conversation/turns").unwrap();
        registry
            .register(&address, ConversationCodec.schema())
            .unwrap();
        let history = Conversation::new(
            registry.session([Grant::new(
                Scope::Dataset(address.clone()),
                [Operation::Read, Operation::Write],
            )]),
            address,
            Some(8),
            Some(128 * 1024),
        );
        let tools = || {
            Environment::new().with_tool(Tool::new("number", |_: i64| {
                Err::<i64, String>("denied".into())
            }))
        };
        let additional = if environment == "reference" {
            BTreeMap::from([("reference".into(), tools())])
        } else {
            BTreeMap::new()
        };
        let kernel = harness::compose(
            |_| MockModel {
                environment: environment.into(),
                tool_by_prompt: [("fail".into(), "number".into())].into(),
                arguments_by_prompt: [("fail".into(), ToolValue::new(&1_i64))].into(),
                ..Default::default()
            },
            tools(),
            additional,
            Composition {
                extensions: vec![history.extension()],
                ..Default::default()
            },
        )
        .unwrap();
        history
            .run_turn(&kernel, "fail".into(), Default::default(), |_| {})
            .unwrap();
        let records = history.load().unwrap();
        assert_eq!(
            records[0].tools[0].outcome,
            ToolOutcome::Failed {
                output: None,
                reason: "denied".into()
            }
        );
        assert_eq!(records[0].assistant, "mock: tool failed: denied: ");
    }
}

#[test]
fn persist_structured_arguments_and_outcome_through_correlated_feedback() {
    use phenix_agent::{
        model::fake::{FakeArguments, tool_roundtrip},
        tools::Tool,
    };

    let registry = Registry::new();
    registry.mount_memory("conversation").unwrap();
    let address = Address::parse("store://conversation/turns").unwrap();
    registry
        .register(&address, ConversationCodec.schema())
        .unwrap();
    let session = registry.session([Grant::new(
        Scope::Dataset(address.clone()),
        [Operation::Read, Operation::Write],
    )]);
    let history = Conversation::new(session, address, Some(8), Some(128 * 1024));
    for advanced in [false, true] {
        let environment = if advanced { "reference" } else { "local" };
        let tools = || {
            Environment::new().with_tool(Tool::new("repeat", |args: FakeArguments| {
                Ok(args.text.repeat(args.count as usize))
            }))
        };
        let additional = if advanced {
            BTreeMap::from([("reference".into(), tools())])
        } else {
            BTreeMap::new()
        };
        let kernel = harness::compose(
            |_| tool_roundtrip(environment),
            tools(),
            additional,
            Composition {
                extensions: vec![history.extension()],
                ..Default::default()
            },
        )
        .unwrap();
        history
            .run_turn(&kernel, "ab".into(), Default::default(), |_| {})
            .unwrap();
        let records = history.load().unwrap();
        let record = records.last().unwrap();
        assert_eq!(record.assistant, "fake: abab");
        assert_eq!(record.tools.len(), 1);
        let exchange = &record.tools[0];
        assert_eq!(exchange.position, 6);
        assert_eq!(exchange.call.name, "repeat");
        assert_eq!(exchange.call.environment, environment);
        let args = exchange.call.arguments.decode::<FakeArguments>().unwrap();
        assert_eq!(args.text, "ab");
        assert_eq!(args.count, 2);
        assert_eq!(
            exchange
                .outcome
                .output()
                .unwrap()
                .decode::<String>()
                .unwrap(),
            "abab"
        );
        assert_eq!(exchange.outcome.failure(), None);
    }
}

#[test]
fn incremental_conversation_completes_only_on_settlement_and_retains_cancelled_attempt() {
    use phenix_agent::{
        conversation::ConversationPoll,
        mock::acp,
        model::fake::{FakeArguments, tool_roundtrip},
        tools::Tool,
    };

    use phenix_graph::{InputKey, OutputKey};

    let registry = Registry::new();
    registry.mount_memory("conversation").unwrap();
    let address = Address::parse("store://conversation/turns").unwrap();
    registry
        .register(&address, ConversationCodec.schema())
        .unwrap();
    let session = registry.session([Grant::new(
        Scope::Dataset(address.clone()),
        [Operation::Read, Operation::Write],
    )]);
    let history = Conversation::new(session, address, Some(8), Some(128 * 1024));
    for advanced in [false, true] {
        let environment = if advanced { "reference" } else { "local" };
        let tools = || {
            Environment::new().with_tool(Tool::new("repeat", |args: FakeArguments| {
                Ok(args.text.repeat(args.count as usize))
            }))
        };
        let additional = if advanced {
            BTreeMap::from([("reference".into(), tools())])
        } else {
            BTreeMap::new()
        };
        let kernel = harness::compose(
            |_| tool_roundtrip(environment),
            tools(),
            additional,
            Composition {
                extensions: vec![history.extension(), acp::extension()],
                ..Default::default()
            },
        )
        .unwrap();
        let before = history.load().unwrap();
        let mut cancelled = history
            .begin(&kernel, "cancel".into(), Default::default())
            .unwrap();
        let ConversationPoll::Job(job) = cancelled.poll().unwrap() else {
            panic!("expected an owned job");
        };
        cancelled.cancel().unwrap();
        assert!(cancelled.complete_job(job.run()).is_err());
        assert_eq!(history.load().unwrap(), before);
        drop(cancelled);
        let recovery = history.recoveries().unwrap().pop().unwrap();
        assert_eq!(recovery.attempt.prompt, "cancel");
        assert!(recovery.attempt.tools.is_empty());
        assert!(recovery.attempt.review.is_some());

        let ingress = kernel
            .compiled()
            .bind_ingress(acp::INPUT, InputKey::<acp::PromptRequest>::new(acp::INPUT))
            .unwrap();
        let capture = kernel
            .compiled()
            .bind_capture(acp::OUTPUT, OutputKey::<acp::Message>::new(acp::OUTPUT))
            .unwrap();
        let mut turn = history
            .begin_with(
                &kernel,
                &ingress,
                acp::PromptRequest { text: "ab".into() },
                "ab".into(),
                Default::default(),
            )
            .unwrap();
        turn.observe(capture);
        let mut messages = Vec::new();
        let mut settled = false;
        let mut finished = 0;
        for _ in 0..256 {
            match turn.poll().unwrap() {
                ConversationPoll::Events(_) => assert_eq!(history.load().unwrap(), before),
                ConversationPoll::Job(job) => {
                    let completion =
                        std::thread::scope(|scope| scope.spawn(move || job.run()).join().unwrap());
                    assert!(turn.complete_job(completion).is_ok());
                    assert_eq!(history.load().unwrap(), before);
                }
                ConversationPoll::ToolFinished(result) => {
                    assert_eq!(result.invocation().call().environment, environment);
                    assert_eq!(history.load().unwrap(), before);
                    finished += 1;
                }
                ConversationPoll::Observation { index, packet } => {
                    assert_eq!(index, 0);
                    messages.push(packet.value().borrow::<acp::Message>().unwrap().clone());
                    assert_eq!(history.load().unwrap(), before);
                }
                ConversationPoll::Complete => {
                    settled = true;
                    break;
                }
                _ => panic!("unexpected poll result"),
            }
        }
        assert!(settled);
        assert_eq!(finished, 1);
        assert_eq!(
            messages,
            [
                acp::Message::AgentMessageChunk("fake: ".into()),
                acp::Message::ToolCall {
                    title: "repeat".into(),
                    environment: environment.into(),
                },
                acp::Message::AgentMessageChunk("abab".into()),
                acp::Message::EndTurn,
            ]
        );
        let records = history.load().unwrap();
        assert_eq!(records.len(), before.len() + 1);
        let record = records.last().unwrap();
        assert_eq!(record.assistant, "fake: abab");
        assert_eq!(record.tools[0].call.environment, environment);
        assert_eq!(
            record.tools[0]
                .outcome
                .output()
                .unwrap()
                .decode::<String>()
                .unwrap(),
            "abab"
        );
    }
}

#[test]
fn images_stay_beside_a_journal_that_was_written_before_them() {
    let path = std::env::temp_dir().join(format!("phenix-images-{}.sqlite", std::process::id()));
    let old = TurnRecord {
        prompt: "old".into(),
        images: Vec::new(),
        assistant: "answer".into(),
        tools: Vec::new(),
    };
    let image = PromptImage::new("image/png", vec![1, 2, 3]).unwrap();
    let with_image = TurnRecord {
        prompt: "look".into(),
        images: vec![image.clone()],
        ..old.clone()
    };
    let plain = provision(&path);
    plain.append(0, &old).unwrap();
    assert!(plain.append(1, &with_image).is_err(), "no place for images");
    drop(plain);

    let open = || {
        let registry = Registry::new();
        registry.mount_sqlite("conversation", &path).unwrap();
        let turns = Address::parse("store://conversation/turns").unwrap();
        let images = Address::parse("store://conversation/images").unwrap();
        registry
            .register(&turns, ConversationCodec.schema())
            .unwrap();
        registry.register(&images, ImagesCodec.schema()).unwrap();
        let session = registry.session([&turns, &images].map(|address| {
            Grant::new(
                Scope::Dataset(address.clone()),
                [Operation::Read, Operation::Write],
            )
        }));
        Conversation::new(session, turns, None, None).with_images(images)
    };
    let history = open();
    let kernel = harness::compose(
        |_| provider(),
        Environment::new(),
        BTreeMap::new(),
        Composition {
            extensions: vec![history.extension()],
            ..Default::default()
        },
    )
    .unwrap();
    let prompt = UserPrompt {
        text: "look".into(),
        images: vec![image],
    };
    history
        .run_turn(&kernel, prompt, Default::default(), |_| {})
        .unwrap();
    drop((kernel, history));
    let turns = open().load().unwrap();
    assert_eq!(turns[0], old);
    assert_eq!(
        (turns[1].prompt.as_str(), &turns[1].images),
        ("look", &with_image.images)
    );
    std::fs::remove_file(path).unwrap();
}
