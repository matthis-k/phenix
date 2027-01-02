//! Independent stdio client fixture. The production server uses the ACP SDK.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

struct Client {
    child: Child,
    incoming: Receiver<Value>,
}

impl Client {
    fn new() -> Self {
        Self::with_args(&[
            "run",
            "--frontend",
            "acp",
            "--provider",
            "fake",
            "--ephemeral",
        ])
    }

    fn with_args(args: &[&str]) -> Self {
        Self::in_dir(args, &std::env::current_dir().unwrap())
    }

    fn in_dir(args: &[&str], cwd: &std::path::Path) -> Self {
        Self::start(
            Command::new(env!("CARGO_BIN_EXE_phenix-agent"))
                .current_dir(cwd)
                .args(args),
        )
    }

    fn start(command: &mut Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, incoming) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let value = serde_json::from_str(&line.unwrap()).unwrap();
                if sender.send(value).is_err() {
                    break;
                }
            }
        });
        Self { child, incoming }
    }

    fn request(&mut self, id: u64, method: &str, params: Value) -> (Value, Vec<Value>) {
        self.respond(id, method, params, |_| {
            panic!("unexpected permission request")
        })
    }

    fn respond(
        &mut self,
        id: u64,
        method: &str,
        params: Value,
        mut decide: impl FnMut(&Value) -> Value,
    ) -> (Value, Vec<Value>) {
        let input = self.child.stdin.as_mut().unwrap();
        writeln!(
            input,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
        )
        .unwrap();
        input.flush().unwrap();
        let mut notifications = Vec::new();
        for _ in 0..64 {
            let message = self.incoming.recv_timeout(Duration::from_secs(10)).unwrap();
            if message["method"] == "session/request_permission" {
                let result = decide(&message["params"]);
                let response = if result.is_null() {
                    json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":message["params"]["sessionId"]}})
                } else {
                    json!({"jsonrpc":"2.0","id": message["id"], "result": result})
                };
                writeln!(input, "{response}").unwrap();
                input.flush().unwrap();
                continue;
            }
            if message["id"] == id {
                return (message, notifications);
            }
            if message["method"] == "$/cancel_request" {
                continue;
            }
            let method = message["method"].as_str().unwrap();
            assert!(
                ["session/update", "_phenix/session/changed"].contains(&method),
                "{message}"
            );
            notifications.push(message["params"].clone());
        }
        panic!("ACP response exceeded notification bound");
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn official_sdk_server_streams_correlated_tools() {
    let mut client = Client::new();
    let (init, _) = client.request(
        1,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": {}}),
    );
    assert_eq!(init["result"]["protocolVersion"], 1);
    let (new, _) = client.request(2, "session/new", json!({"cwd": "/", "mcpServers": []}));
    let session = new["result"]["sessionId"].as_str().unwrap().to_owned();
    let mut previous = None;
    for (id, text) in [(3, "ab"), (4, "cd")] {
        let (response, notices) = client.request(
            id,
            "session/prompt",
            json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]}),
        );
        assert_eq!(response["result"]["stopReason"], "end_turn");
        assert!(notices.iter().all(|notice| notice["sessionId"] == session));
        let updates: Vec<_> = notices.iter().map(|notice| &notice["update"]).collect();
        let started = updates
            .iter()
            .find(|update| update["sessionUpdate"] == "tool_call")
            .unwrap();
        let finished = updates
            .iter()
            .find(|update| update["sessionUpdate"] == "tool_call_update")
            .unwrap();
        assert_eq!(started["toolCallId"], finished["toolCallId"]);
        assert_eq!(finished["status"], "completed");
        assert_ne!(previous.as_ref(), Some(&started["toolCallId"]));
        previous = Some(started["toolCallId"].clone());
        assert!(
            updates
                .iter()
                .all(|update| update["sessionUpdate"] != "user_message_chunk")
        );
        let output = updates
            .iter()
            .filter(|update| update["sessionUpdate"] == "agent_message_chunk")
            .map(|update| update["content"]["text"].as_str().unwrap())
            .collect::<String>();
        assert_eq!(output, format!("fake: {text}{text}"));
    }
}

#[cfg(unix)]
#[test]
fn persistent_session_load_replays_after_process_restart() {
    use std::os::unix::fs::DirBuilderExt;
    let root = std::env::temp_dir().join(format!("phenix-acp-replay-{}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let args = [
        "run",
        "--frontend",
        "acp",
        "--provider",
        "fake",
        "--session-root",
        root.to_str().unwrap(),
    ];
    let initialize = |client: &mut Client| {
        let (init, _) = client.request(
            1,
            "initialize",
            json!({"protocolVersion": 1, "clientCapabilities": {}}),
        );
        assert_eq!(init["result"]["agentCapabilities"]["loadSession"], true);
    };
    let mut first = Client::with_args(&args);
    initialize(&mut first);
    let (new, _) = first.request(2, "session/new", json!({"cwd": "/", "mcpServers": []}));
    let session = new["result"]["sessionId"].as_str().unwrap().to_owned();
    let image = json!({"type": "image", "mimeType": "image/png", "data": "AQID"});
    let unsupported = json!({"type": "image", "mimeType": "image/svg+xml", "data": "AQID"});
    let (refused, _) = first.request(
        4,
        "session/prompt",
        json!({"sessionId": session, "prompt": [unsupported]}),
    );
    assert!(refused["error"].is_object(), "{refused}");
    let (answer, _) = first.request(
        3,
        "session/prompt",
        json!({"sessionId": session, "prompt": [{"type": "text", "text": "ab"}, image]}),
    );
    assert_eq!(answer["result"]["stopReason"], "end_turn");
    let other = root.join("other");
    std::fs::create_dir(&other).unwrap();
    let mismatched = json!({"sessionId": session, "cwd": other, "mcpServers": []});
    let assert_refused = |client: &mut Client, params| {
        let (reply, updates) = client.request(10, "session/load", params);
        assert!(reply["error"].is_object(), "{reply}");
        assert!(updates.is_empty(), "{updates:?}");
    };
    assert_refused(&mut first, mismatched.clone());
    assert_refused(
        &mut first,
        json!({"sessionId": session, "cwd": "/", "mcpServers": [],
            "_meta": {"io.github.matthis-k.phenix-ai/modelSelection": {"modelId": "other"}}}),
    );
    drop(first);

    let mut changed = Client::with_args(&[&args[..], &["--workspace-id", "other"]].concat());
    initialize(&mut changed);
    assert_refused(
        &mut changed,
        json!({"sessionId": session, "cwd": "/", "mcpServers": []}),
    );
    drop(changed);

    let mut second = Client::with_args(&args);
    initialize(&mut second);
    assert_refused(&mut second, mismatched);
    let (loaded, notices) = second.request(
        2,
        "session/load",
        json!({"sessionId": session, "cwd": "/", "mcpServers": []}),
    );
    assert!(loaded.get("result").is_some(), "{loaded}");
    let text = notices
        .iter()
        .filter(|notice| notice["update"]["sessionUpdate"] == "agent_message_chunk")
        .map(|notice| notice["update"]["content"]["text"].as_str().unwrap())
        .collect::<String>();
    assert_eq!(text, "fake: abab");
    let user: Vec<_> = notices
        .iter()
        .filter(|notice| notice["update"]["sessionUpdate"] == "user_message_chunk")
        .map(|notice| &notice["update"]["content"])
        .collect();
    assert_eq!(user, [&json!({"type": "text", "text": "ab"}), &image]);
    assert!(
        notices
            .iter()
            .any(|notice| notice["update"]["sessionUpdate"] == "tool_call_update")
    );
    let (next, _) = second.request(
        3,
        "session/prompt",
        json!({"sessionId": session, "prompt": [{"type": "text", "text": "cd"}]}),
    );
    assert_eq!(next["result"]["stopReason"], "end_turn");
    drop(second);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn acp_adoption_is_explicit_and_never_rebinds_existing_history() {
    use phenix_agent::conversation::{Conversation, ConversationCodec, TurnRecord};
    use phenix_storage::{Address, Codec, Grant, Operation, Registry, Scope};
    use std::{fs, os::unix::fs::DirBuilderExt};

    let root = std::env::temp_dir().join(format!("phenix-acp-adopt-{}", std::process::id()));
    let directory = root.join("s-1");
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&directory)
        .unwrap();
    {
        let registry = Registry::new();
        registry
            .mount_sqlite("conversation", directory.join("conversation.sqlite"))
            .unwrap();
        let turns = Address::parse("store://conversation/turns").unwrap();
        registry
            .register(&turns, ConversationCodec.schema())
            .unwrap();
        let access = registry.session([Grant::new(
            Scope::Dataset(turns.clone()),
            [Operation::Read, Operation::Write],
        )]);
        Conversation::new(access, turns, None, None)
            .append(
                0,
                &TurnRecord {
                    prompt: "old prompt".into(),
                    images: Vec::new(),
                    assistant: "old answer".into(),
                    tools: vec![],
                },
            )
            .unwrap();
    }
    let load = |workspace: &[&'static str], adopt| {
        let mut args = vec![
            "run",
            "--frontend",
            "acp",
            "--provider",
            "fake",
            "--session-root",
            root.to_str().unwrap(),
        ];
        args.extend(workspace);
        if adopt {
            args.push("--adopt-unbound-session");
        }
        let mut client = Client::with_args(&args);
        client.request(1, "initialize", json!({"protocolVersion":1}));
        client.request(
            2,
            "session/load",
            json!({"sessionId":"s-1", "cwd":root, "mcpServers":[]}),
        )
    };
    for (workspace, adopt, allowed) in [
        (&[][..], false, false),
        (&[], true, true),
        (&[], false, true),
        (&["--workspace-id", "other"], true, false),
    ] {
        let (reply, updates) = load(workspace, adopt);
        if allowed {
            assert!(reply["result"].is_object(), "{reply}");
            assert!(
                updates
                    .iter()
                    .any(|update| update["update"]["content"]["text"] == "old answer")
            );
        } else {
            assert!(reply["error"].is_object(), "{reply}");
            assert!(updates.is_empty(), "{updates:?}");
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn acp_read_fixture_uses_real_granted_file_and_denies_missing_alias() {
    let path = std::env::temp_dir().join(format!("phenix-acp-read-{}", std::process::id()));
    std::fs::write(&path, "actual file contents").unwrap();
    let grant = format!("notes={}", path.display());
    let mut client = Client::with_args(&[
        "run",
        "--frontend",
        "acp",
        "--provider",
        "fake",
        "--ephemeral",
        "--file",
        &grant,
    ]);
    let (init, _) = client.request(
        1,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": {}}),
    );
    assert_eq!(init["result"]["protocolVersion"], 1);
    let (new, _) = client.request(2, "session/new", json!({"cwd": "/", "mcpServers": []}));
    let session = new["result"]["sessionId"].as_str().unwrap().to_owned();
    for (id, alias, status) in [(3, "notes", "completed"), (4, "missing", "failed")] {
        let (answer, notices) = client.request(
            id,
            "session/prompt",
            json!({"sessionId": session, "prompt": [{"type": "text", "text": alias}]}),
        );
        assert_eq!(answer["result"]["stopReason"], "end_turn");
        let finished = notices
            .iter()
            .find(|notice| notice["update"]["sessionUpdate"] == "tool_call_update")
            .unwrap();
        assert_eq!(finished["update"]["status"], status);
        if alias == "notes" {
            assert!(finished.to_string().contains("actual file contents"));
        } else {
            assert!(finished.to_string().contains("file alias not granted"));
        }
    }
    drop(client);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn launcher_turn_limits_reach_ordinary_acp_sessions() {
    let mut client = Client::with_args(&[
        "run",
        "--frontend",
        "acp",
        "--provider",
        "fake",
        "--ephemeral",
        "--max-tool-calls=0",
    ]);
    let (init, _) = client.request(
        1,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": {}}),
    );
    assert_eq!(init["result"]["protocolVersion"], 1);
    let (new, _) = client.request(2, "session/new", json!({"cwd": "/", "mcpServers": []}));
    let (response, notices) = client.request(
        3,
        "session/prompt",
        json!({
            "sessionId": new["result"]["sessionId"], "prompt": [{"type":"text", "text":"ab"}]
        }),
    );
    assert!(
        response["error"]
            .to_string()
            .contains("turn tool call limit exceeded"),
        "{response}"
    );
    assert!(
        notices
            .iter()
            .all(|notice| notice["update"]["sessionUpdate"] != "tool_call")
    );
}

// This is explicitly negotiated on initialize, not an unconditional live
// message or an editor-specific duplicated conversation state.
#[test]
fn live_user_projection_is_negotiated_and_emitted_once_before_model_output() {
    const CAPABILITY: &str = "io.github.matthis-k.phenix-ai/liveUserMessage";
    let mut client = Client::new();
    let (init, _) = client.request(
        1,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": {"_meta": {(CAPABILITY): true}}}),
    );
    assert_eq!(
        init["result"]["agentCapabilities"]["_meta"][CAPABILITY],
        true
    );
    let (new, _) = client.request(2, "session/new", json!({"cwd": "/", "mcpServers": []}));
    let session = new["result"]["sessionId"].as_str().unwrap();
    let (response, notices) = client.request(
        3,
        "session/prompt",
        json!({"sessionId": session, "prompt": [{"type": "text", "text": "ab"}]}),
    );
    assert_eq!(response["result"]["stopReason"], "end_turn");
    assert_eq!(notices[0]["update"]["sessionUpdate"], "user_message_chunk");
    assert_eq!(notices[0]["update"]["content"]["text"], "ab");
    assert_eq!(
        notices
            .iter()
            .filter(|notice| notice["update"]["sessionUpdate"] == "user_message_chunk")
            .count(),
        1
    );
}

#[cfg(target_os = "linux")]
#[test]
fn managed_acp_starts_without_model_and_enforces_exact_account_grants() {
    const PROFILE: &str = "df1f6b8c-04d9-4c62-9d73-2cdafc3db6b2";
    let grant = format!("openrouter/api/{PROFILE}=Personal");
    let mut client = Client::with_args(&[
        "run",
        "--frontend",
        "acp",
        "--credential-store",
        "keyring",
        "--grant-account",
        &grant,
    ]);
    let (before, _) = client.request(1, "_phenix/credentials/capabilities", json!({}));
    assert!(before.get("error").is_some());
    let (init, _) = client.request(
        2,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": {}}),
    );
    assert_eq!(init["result"]["protocolVersion"], 1);
    let (catalog, _) = client.request(3, "_phenix/providers/list", json!({"scope": "user"}));
    let providers = catalog["result"]["providers"].as_array().unwrap();
    let openrouter = providers.iter().find(|p| p["id"] == "openrouter").unwrap();
    assert_eq!(
        openrouter["connections"][0]["auth_methods"][1]["kind"],
        "ApiKey"
    );
    let (capabilities, _) = client.request(4, "_phenix/credentials/capabilities", json!({}));
    let accounts = capabilities["result"]["profiles"].as_array().unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0]["profile_id"], PROFILE);
    assert_eq!(accounts[0]["bind_environment"], false);
    let (denied, _) = client.request(
        5,
        "_phenix/credentials/import",
        json!({
            "provider_id": "openai",
            "connection_id": "api",
            "profile_id": PROFILE,
            "secret": "fixture-secret-never-log",
        }),
    );
    assert!(denied.get("error").is_some());
    assert!(!denied.to_string().contains("fixture-secret-never-log"));
    let (denied, _) = client.request(
        6,
        "_phenix/credentials/revoke",
        json!({
            "provider_id": "openrouter",
            "connection_id": "api",
            "profile_id": "different-account",
        }),
    );
    assert!(denied.get("error").is_some());
    let (denied, _) = client.request(
        7,
        "_phenix/providers/models",
        json!({
            "scope": "user",
            "provider_id": "openrouter",
            "connection_id": "api",
            "profile_id": "different-account",
            "limit": 16,
        }),
    );
    assert!(denied.get("error").is_some());
    let (session, _) = client.request(8, "session/new", json!({"cwd": "/", "mcpServers": []}));
    assert!(session.get("error").is_some());
}

#[test]
fn ordinary_acp_never_grants_account_management() {
    let mut client = Client::new();
    let (init, _) = client.request(
        1,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": {}}),
    );
    assert_eq!(init["result"]["protocolVersion"], 1);
    let (denied, _) = client.request(2, "_phenix/credentials/capabilities", json!({}));
    assert_eq!(denied["error"]["code"], -32601);
}

#[cfg(unix)]
#[test]
fn a_managed_session_continues_with_another_granted_model() {
    use std::os::unix::fs::DirBuilderExt;
    const META: &str = "io.github.matthis-k.phenix-ai";
    let root = std::env::temp_dir().join(format!("phenix-switch-{}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let cwd = std::env::current_dir().unwrap();
    let start = |models: &[&str]| {
        let mut args: Vec<String> = [
            "run",
            "--frontend",
            "acp",
            "--session-root",
            root.to_str().unwrap(),
        ]
        .map(Into::into)
        .into();
        for model in models {
            args.push("--grant-anonymous-model".into());
            args.push(format!("ovhcloud-anonymous/api/chat-completions/{model}"));
        }
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        let mut client = Client::with_args(&args);
        let (init, _) = client.request(
            1,
            "initialize",
            json!({"protocolVersion": 1, "clientCapabilities": {}}),
        );
        let meta = init["result"]["agentCapabilities"]["_meta"].clone();
        assert_eq!(meta[format!("{META}/modelSwitch")], true);
        assert_eq!(meta[format!("{META}/usageReports")], true);
        (client, meta[format!("{META}/anonymousModels")].clone())
    };
    let titles = |client: &mut Client| {
        let (listed, _) = client.request(9, "session/list", json!({"cwd": cwd}));
        let sessions = listed["result"]["sessions"].as_array().unwrap().clone();
        sessions
            .iter()
            .map(|session| session["title"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let (mut client, offers) = start(&["one", "two"]);
    let with = |mut request: Value, selection: &Value| {
        request["_meta"] = json!({(format!("{META}/modelSelection")): selection});
        request
    };
    let new = json!({"cwd": cwd, "mcpServers": []});
    let (created, _) = client.request(2, "session/new", with(new, &offers[0]));
    let id = created["result"]["sessionId"].as_str().expect("session");
    let load = json!({"sessionId": id, "cwd": cwd, "mcpServers": []});

    let mut forged = offers[1].clone();
    forged["model_id"] = json!("three");
    let (denied, _) = client.request(3, "session/load", with(load.clone(), &forged));
    assert!(denied.get("error").is_some(), "{denied}");
    assert!(titles(&mut client)[0].contains("/ one"));

    let mut leveled = offers[1].clone();
    leveled["effort"] = json!("--high");
    let (denied, _) = client.request(12, "session/load", with(load.clone(), &leveled));
    assert!(denied.get("error").is_some(), "{denied}");
    leveled["effort"] = json!("high");
    let (switched, _) = client.request(4, "session/load", with(load.clone(), &leveled));
    assert!(switched.get("result").is_some(), "{switched}");
    assert!(titles(&mut client)[0].contains("/ two"));

    // This provider did not opt in, so its usage is unknown rather than zero.
    // The question names an account, not a session.
    let mut account = json!({"scope": "user", "provider_id": "ovhcloud-anonymous",
        "connection_id": "api", "profile_id": null});
    let (usage, _) = client.request(5, "_phenix/providers/usage", account.clone());
    let unknown = json!({"reported": false, "observed_at": null, "windows": []});
    assert_eq!(usage["result"], unknown, "{usage}");
    account["profile_id"] = json!("not-granted");
    let (denied, _) = client.request(6, "_phenix/providers/usage", account.clone());
    assert!(denied.get("error").is_some(), "{denied}");
    account["profile_id"] = json!(null);
    account["provider_id"] = json!("claude-code");
    let (denied, _) = client.request(7, "_phenix/providers/usage", account);
    assert!(denied.get("error").is_some(), "{denied}");
    let (listed, _) = client.request(8, "session/list", json!({"cwd": cwd}));
    let agent = &listed["result"]["sessions"][0]["_meta"][format!("{META}/agent")];
    let expected = json!({"provider_id": "ovhcloud-anonymous", "connection_id": "api",
        "profile_id": null});
    assert_eq!(agent["account"], expected, "{listed}");
    let chosen = json!("ovhcloud-anonymous / two (high)");
    assert_eq!(agent["model"], chosen, "{listed}");
    assert_eq!(agent["selection"], leveled, "{listed}");

    // A second launcher works at the same time, but not on the same session.
    let (mut second, _) = start(&["two"]);
    assert_eq!(titles(&mut second).len(), 1);
    let new = json!({"cwd": cwd, "mcpServers": []});
    let (own, _) = second.request(2, "session/new", with(new, &offers[1]));
    assert!(own["result"]["sessionId"].is_string(), "{own}");
    for selection in [None, Some(&offers[1])] {
        let load = match selection {
            Some(selection) => with(load.clone(), selection),
            None => load.clone(),
        };
        let (denied, _) = second.request(3, "session/load", load);
        assert_eq!(denied["error"]["data"]["code"], "InUse", "{denied}");
    }
    let (closed, _) = client.request(10, "session/close", json!({"sessionId": id}));
    assert!(closed.get("result").is_some(), "{closed}");
    let (loaded, _) = second.request(4, "session/load", load.clone());
    assert!(loaded.get("result").is_some(), "{loaded}");
    let (denied, _) = client.request(11, "session/load", load.clone());
    assert_eq!(denied["error"]["data"]["code"], "InUse", "{denied}");
    drop(second);
    drop(client);

    // The new binding is durable, and the old one no longer opens the session.
    let (mut old, _) = start(&["one"]);
    assert!(titles(&mut old).is_empty());
    let (denied, _) = old.request(2, "session/load", load.clone());
    assert!(denied.get("error").is_some(), "{denied}");
    drop(old);
    let (mut current, _) = start(&["two"]);
    let (loaded, _) = current.request(2, "session/load", load);
    assert!(loaded.get("result").is_some(), "{loaded}");
    let (listed, _) = current.request(3, "session/list", json!({"cwd": cwd}));
    let sessions = listed["result"]["sessions"].as_array().unwrap();
    let kept = |session: &Value| session["_meta"][format!("{META}/agent")]["model"] == chosen;
    assert!(sessions.iter().any(kept), "{listed}");
    drop(current);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn a_client_sees_why_a_session_is_blocked_until_the_user_solves_it() {
    use std::os::unix::fs::DirBuilderExt;
    const META: &str = "io.github.matthis-k.phenix-ai";
    // Stands in for `claude` and answers with the lines in the file `answer`.
    const CLAUDE: &str = r#"#!/bin/sh
[ "$1" = auth ] && echo '{"loggedIn":true,"authMethod":"claude.ai"}' && exit
while read -r line; do cat "$(dirname "$0")/answer"; done
"#;
    let root = std::env::temp_dir().join(format!("phenix-blocked-{}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let (program, answer) = (root.join("claude"), root.join("answer"));
    // Another process writes it, so that no process of a parallel test can
    // still have it open for writing.
    let written = Command::new("sh")
        .args(["-c", r#"printf %s "$1" > "$0" && chmod 700 "$0""#])
        .arg(&program)
        .arg(CLAUDE)
        .status();
    assert!(written.unwrap().success());
    let fails_with = |category: &str| {
        let problem = json!({"type": "assistant", "message": {}, "error": category});
        let end = json!({"type": "result", "subtype": "success", "is_error": true, "result": ""});
        std::fs::write(&answer, format!("{problem}\n{end}\n")).unwrap();
    };
    let cwd = std::env::current_dir().unwrap();
    let mut path = root.clone().into_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap());
    let sessions = root.join("sessions");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&sessions)
        .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_phenix-agent"));
    command.env("PATH", path).args([
        "run",
        "--frontend",
        "acp",
        "--session-root",
        sessions.to_str().unwrap(),
        "--grant-anonymous-model",
        "claude-code/local/claude-code/sonnet",
        "--grant-anonymous-model",
        "claude-code/local/claude-code/opus",
    ]);
    let mut client = Client::start(&mut command);
    let managed = json!({"_meta": {(format!("{META}/managedSessions")): true}});
    let (init, _) = client.request(
        1,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": managed}),
    );
    let offers = &init["result"]["agentCapabilities"]["_meta"][format!("{META}/anonymousModels")];
    let with = |mut request: Value, offer: usize| {
        request["_meta"] = json!({(format!("{META}/modelSelection")): offers[offer]});
        request
    };
    let new = json!({"cwd": cwd, "mcpServers": []});
    let (created, _) = client.request(2, "session/new", with(new, 0));
    let id = created["result"]["sessionId"].as_str().expect("session");
    let states = |events: &[Value]| {
        let changes = events.iter().filter(|event| event["state"].is_string());
        changes
            .map(|event| json!([event["state"], event["blocked"], event["last"]]))
            .collect::<Vec<_>>()
    };
    let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]});

    fails_with("authentication_failed");
    let (failed, events) = client.request(3, "session/prompt", prompt.clone());
    assert!(failed.get("error").is_some(), "{failed}");
    let states_seen = states(&events);
    assert!(states_seen.contains(&json!(["running", null, null])));
    let blocked = json!(["blocked", "sign-in", "failed"]);
    assert_eq!(states_seen.last(), Some(&blocked), "{events:?}");

    fails_with("model_not_found");
    let (_, events) = client.request(8, "session/prompt", prompt.clone());
    let blocked = json!(["blocked", "model", "failed"]);
    assert_eq!(states(&events).last(), Some(&blocked), "{events:?}");

    let load = json!({"sessionId": id, "cwd": cwd, "mcpServers": []});
    let (_, events) = client.request(5, "session/load", load.clone());
    assert_eq!(states(&events).last(), Some(&blocked), "{events:?}");
    let (_, events) = client.request(6, "session/load", with(load, 1));
    let idle = json!(["idle", null, "failed"]);
    assert_eq!(states(&events).last(), Some(&idle), "{events:?}");

    let done = json!({"type": "result", "subtype": "success", "is_error": false, "result": "ok"});
    std::fs::write(&answer, format!("{done}\n")).unwrap();
    let (answered, events) = client.request(7, "session/prompt", prompt);
    assert_eq!(answered["result"]["stopReason"], "end_turn", "{answered}");
    let idle = json!(["idle", null, "complete"]);
    assert_eq!(states(&events).last(), Some(&idle), "{events:?}");
    drop(client);
    std::fs::remove_dir_all(root).unwrap();
}

/// The journal, the accounts and the lists of the real host.
#[cfg(unix)]
#[test]
fn a_usage_limit_moves_a_chat_to_a_listed_model_or_lets_it_wait() {
    use std::os::unix::fs::DirBuilderExt;
    const META: &str = "io.github.matthis-k.phenix-ai";
    // Stands in for `claude`. Every model has a file with its answer.
    const CLAUDE: &str = r#"#!/bin/sh
[ "$1" = auth ] && echo '{"loggedIn":true,"authMethod":"claude.ai"}' && exit
for argument; do case "$argument" in --model=*) model=${argument#--model=};; esac; done
[ -z "$model" ] && exit 1
while read -r line; do
printf '%s\n' "$line" > "$(dirname "$0")/request-$model"
cat "$(dirname "$0")/answer-$model"
done
"#;
    let root = std::env::temp_dir().join(format!("phenix-limited-{}", std::process::id()));
    let sessions = root.join("sessions");
    let mut private = std::fs::DirBuilder::new();
    private.mode(0o700).recursive(true);
    private.create(&sessions).unwrap();
    let program = root.join("claude");
    let written = Command::new("sh")
        .args(["-c", r#"printf %s "$1" > "$0" && chmod 700 "$0""#])
        .arg(&program)
        .arg(CLAUDE)
        .status();
    assert!(written.unwrap().success());
    let answers = |model: &str, text: Option<&str>| {
        let failed = text.is_none();
        let end = json!({"type": "result", "subtype": "success", "is_error": failed,
            "result": text.unwrap_or_default()});
        let limit = json!({"type": "assistant", "message": {}, "error": "rate_limit"});
        let lines = match failed {
            true => format!("{limit}\n{end}\n"),
            false => format!("{end}\n"),
        };
        std::fs::write(root.join(format!("answer-{model}")), lines).unwrap();
    };
    let classes = root.join("model-classes.json");
    let lists = |lists: Value| std::fs::write(&classes, lists.to_string()).unwrap();
    let mut path = root.clone().into_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap());
    let mut command = Command::new(env!("CARGO_BIN_EXE_phenix-agent"));
    command
        .env("PATH", path)
        .args(["run", "--frontend", "acp", "--session-root"])
        .arg(&sessions)
        .arg("--model-classes")
        .arg(&classes);
    for model in ["sonnet", "opus", "haiku"] {
        let grant = format!("claude-code/local/claude-code/{model}");
        command.args(["--grant-anonymous-model", &grant]);
    }
    let mut client = Client::start(&mut command);
    let managed = json!({"_meta": {(format!("{META}/managedSessions")): true}});
    let (init, _) = client.request(
        1,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": managed}),
    );
    let offers = &init["result"]["agentCapabilities"]["_meta"][format!("{META}/anonymousModels")];
    let meta = json!({(format!("{META}/modelSelection")): offers[0]});
    let cwd = std::env::current_dir().unwrap();
    let new = json!({"cwd": cwd, "mcpServers": [], "_meta": meta});
    let (created, _) = client.request(2, "session/new", new);
    let id = created["result"]["sessionId"].as_str().expect("session");
    let prompt = |text: &str| json!({"sessionId": id, "prompt": [{"type": "text", "text": text}]});
    let shown = |events: &[Value]| {
        let texts = events
            .iter()
            .filter_map(|e| e["update"]["content"]["text"].as_str());
        texts.map(str::to_owned).collect::<Vec<_>>()
    };

    // The file is written after the start. Haiku comes first and has none left.
    lists(
        json!({"chat": ["claude-code/local/haiku", "claude-code/local/sonnet",
        "claude-code/local/claude-code/opus"], "summary": ["claude-code/local/haiku"]}),
    );
    answers("sonnet", None);
    answers("haiku", None);
    answers("opus", Some("from opus"));
    let (answered, events) = client.request(3, "session/prompt", prompt("hi"));
    assert_eq!(answered["result"]["stopReason"], "end_turn", "{answered}");
    let texts = shown(&events);
    assert!(
        texts[0].contains("claude-code / haiku goes on"),
        "{texts:?}"
    );
    assert!(texts[1].contains("claude-code / opus goes on"), "{texts:?}");
    assert_eq!(texts[2..], ["from opus"], "{texts:?}");
    let last = events.iter().rfind(|event| event["state"].is_string());
    let last = last.unwrap();
    assert_eq!(last["model"], "claude-code / opus");
    assert_eq!(last["instead_of"], "claude-code / sonnet");

    // No model is left, so the turn waits until the user wants the state.
    answers("opus", None);
    let input = client.child.stdin.as_mut().unwrap();
    let request = json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt",
        "params": prompt("more")});
    writeln!(input, "{request}").unwrap();
    let next = |wanted: &dyn Fn(&Value) -> bool| loop {
        let message = client
            .incoming
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        if wanted(&message) {
            break message;
        }
    };
    let waits = next(&|message| message["params"]["blocked"] == "usage-limit");
    assert!(waits["params"]["retry_at"].is_u64(), "{waits}");
    answers("haiku", Some("half done"));
    let ask = json!({"jsonrpc": "2.0", "id": 5, "method": "_phenix/sessions/summarize",
        "params": {"sessionId": id, "stop": true}});
    writeln!(input, "{ask}").unwrap();
    let state = "State until now, written by claude-code / haiku:\n\nhalf done";
    next(&|message| message["params"]["update"]["content"]["text"] == state);
    let ended = next(&|message| message["id"] == 4);
    assert_eq!(ended["result"]["stopReason"], "cancelled", "{ended}");
    let request = std::fs::read_to_string(root.join("request-haiku")).unwrap();
    assert!(request.contains("from opus"), "{request}");

    // The chat keeps the model and the state.
    drop(client);
    let mut client = Client::start(&mut command);
    client.request(1, "initialize", json!({"protocolVersion": 1}));
    let load = json!({"sessionId": id, "cwd": cwd, "mcpServers": []});
    let (loaded, events) = client.request(2, "session/load", load);
    assert!(loaded.get("error").is_none(), "{loaded}");
    assert_eq!(shown(&events), ["hi", "from opus", "more", state]);
    drop(client);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn managed_anonymous_sessions_require_an_exact_grant_on_create_and_every_load() {
    use std::os::unix::fs::DirBuilderExt;
    const SELECTION: &str = "io.github.matthis-k.phenix-ai/modelSelection";
    let root = std::env::temp_dir().join(format!("phenix-managed-{}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let cwd = std::env::current_dir().unwrap();
    let start = |model: &str, project: bool| {
        let grant = format!("ovhcloud-anonymous/api/chat-completions/{model}");
        let mut args = vec![
            "run",
            "--frontend",
            "acp",
            "--session-root",
            root.to_str().unwrap(),
            "--grant-anonymous-model",
            &grant,
        ];
        if project {
            // The test may run in a Git checkout.
            args.extend(["--workspace", cwd.to_str().unwrap(), "--ask-every-read"]);
        }
        let mut client = Client::with_args(&args);
        let (init, _) = client.request(
            1,
            "initialize",
            json!({"protocolVersion": 1, "clientCapabilities": {}}),
        );
        let caps = &init["result"]["agentCapabilities"];
        assert_eq!(caps["loadSession"], true);
        assert!(caps["sessionCapabilities"]["list"].is_object());
        let meta = &caps["_meta"];
        assert_eq!(meta[SELECTION], true);
        let reads = &meta["io.github.matthis-k.phenix-ai/projectReads"];
        assert_eq!(*reads, if project { json!("ask") } else { Value::Null });
        let offers = meta["io.github.matthis-k.phenix-ai/anonymousModels"]
            .as_array()
            .unwrap();
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0]["anonymous"], true);
        assert_eq!(offers[0]["model_id"], model);
        (client, offers[0].clone())
    };
    let (mut client, choice) = start("one/model", false);
    let new = |selection: &Value| json!({"cwd": cwd, "mcpServers": [], "_meta": {(SELECTION): selection}});
    let (grants, _) = client.request(2, "_phenix/credentials/capabilities", json!({}));
    assert_eq!(grants["result"]["profiles"], json!([]));
    for field in [
        "provider_id",
        "model_id",
        "protocol_id",
        "connection_id",
        "profile_id",
        "anonymous",
    ] {
        let mut forged = choice.clone();
        forged[field] = json!("foreign");
        let (reply, _) = client.request(3, "session/new", new(&forged));
        assert!(reply.get("error").is_some(), "{field} {reply}");
    }
    let (created, _) = client.request(4, "session/new", new(&choice));
    let id = created["result"]["sessionId"].as_str().expect("session");
    let load = json!({"sessionId": id, "cwd": cwd, "mcpServers": []});
    let mut different = load.clone();
    different["cwd"] = json!(root);
    let mut override_model = load.clone();
    let mut foreign = choice.clone();
    foreign["model_id"] = json!("foreign");
    override_model["_meta"] = new(&foreign)["_meta"].clone();
    for invalid in [different, override_model] {
        let (reply, events) = client.request(5, "session/load", invalid);
        assert!(reply.get("error").is_some() && events.is_empty(), "{reply}");
    }
    let (warm, _) = client.request(6, "session/load", load.clone());
    assert!(warm.get("result").is_some(), "{warm}");
    drop(client);
    #[cfg(target_os = "linux")]
    {
        let (mut project, _) = start("one/model", true);
        let (listed, _) = project.request(2, "session/list", json!({"cwd": cwd}));
        assert_eq!(listed["result"]["sessions"], json!([]));
        assert!(
            project
                .request(3, "session/load", load.clone())
                .0
                .get("error")
                .is_some()
        );
        let (created, _) = project.request(4, "session/new", new(&choice));
        let project_id = created["result"]["sessionId"]
            .as_str()
            .expect("project session");
        let project_load = json!({"sessionId": project_id, "cwd": cwd, "mcpServers": []});
        drop(project);
        let (mut fresh, _) = start("one/model", true);
        assert!(
            fresh
                .request(2, "session/load", project_load.clone())
                .0
                .get("result")
                .is_some()
        );
        drop(fresh);
        let (mut basic, _) = start("one/model", false);
        assert!(
            basic
                .request(2, "session/load", project_load)
                .0
                .get("error")
                .is_some()
        );
    }
    let (mut wrong, _) = start("other", false);
    let (hidden, _) = wrong.request(7, "session/list", json!({"cwd": cwd}));
    assert_eq!(hidden["result"]["sessions"], json!([]));
    let (reply, events) = wrong.request(2, "session/load", load.clone());
    assert!(reply.get("error").is_some() && events.is_empty());
    drop(wrong);
    let mut ordinary = Client::with_args(&[
        "run",
        "--frontend",
        "acp",
        "--provider",
        "fake",
        "--session-root",
        root.to_str().unwrap(),
    ]);
    ordinary.request(
        1,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": {}}),
    );
    let (reply, events) = ordinary.request(2, "session/load", load.clone());
    assert!(reply.get("error").is_some() && events.is_empty());
    let (old, _) = ordinary.request(3, "session/new", json!({"cwd": cwd, "mcpServers": []}));
    drop(ordinary);
    let (mut restarted, _) = start("one/model", false);
    let (listed, _) = restarted.request(7, "session/list", json!({"cwd": cwd}));
    let list = listed["result"]["sessions"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["sessionId"], id);
    assert!(list[0]["title"].as_str().unwrap().contains("one/model"));
    let (foreign, _) = restarted.request(8, "session/list", json!({"cwd": root}));
    assert_eq!(foreign["result"]["sessions"], json!([]));
    let (invalid, _) = restarted.request(9, "session/list", json!({"cursor": "../forged"}));
    assert!(invalid.get("error").is_some());
    let (loaded, _) = restarted.request(2, "session/load", load.clone());
    assert!(loaded.get("result").is_some(), "{loaded}");
    let mut unbound = load;
    unbound["sessionId"] = old["result"]["sessionId"].clone();
    let (reply, events) = restarted.request(3, "session/load", unbound);
    assert!(reply.get("error").is_some() && events.is_empty());
    // A new conversation can arrive between pages. The cursor must
    // retain the previous boundary and never duplicate an earlier entry.
    for index in 0..31 {
        let (created, _) = restarted.request(index + 10, "session/new", new(&choice));
        assert!(created.get("result").is_some());
    }
    drop(restarted);
    let (mut paged, _) = start("one/model", false);
    let (created, _) = paged.request(2, "session/new", new(&choice));
    assert!(created.get("result").is_some());
    let (first, _) = paged.request(3, "session/list", json!({}));
    assert_eq!(first["result"]["sessions"].as_array().unwrap().len(), 32);
    let cursor = first["result"]["nextCursor"].as_str().unwrap();
    let (created, _) = paged.request(4, "session/new", new(&choice));
    assert!(created.get("result").is_some());
    let (tail, _) = paged.request(5, "session/list", json!({"cursor": cursor}));
    assert_eq!(tail["result"]["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(tail["result"]["sessions"][0]["sessionId"], id);
    assert!(tail["result"].get("nextCursor").is_none());
    drop(paged);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
#[cfg(target_os = "linux")]
fn a_git_project_is_read_without_asking_except_for_secrets() {
    let dir = std::env::temp_dir().join(format!("phenix-git-reads-{}", std::process::id()));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("sample.txt"), "unique-project-bytes").unwrap();
    std::fs::write(dir.join(".env"), "unique-secret-bytes").unwrap();
    // The number of choices of each question that the prompts caused.
    let questions = |strict: bool, prompts: &[(&str, &str)]| -> Vec<usize> {
        let mut args = vec![
            "run",
            "--frontend",
            "acp",
            "--provider",
            "fake",
            "--ephemeral",
            "--workspace",
            dir.to_str().unwrap(),
        ];
        args.extend(strict.then_some("--ask-every-read"));
        let mut client = Client::in_dir(&args, &dir);
        client.request(
            1,
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{}}),
        );
        let (new, _) = client.request(2, "session/new", json!({"cwd":dir,"mcpServers":[]}));
        let session = &new["result"]["sessionId"];
        let mut asked = Vec::new();
        for (id, (text, expected)) in (3..).zip(prompts) {
            let (response, events) = client.respond(
                id,
                "session/prompt",
                json!({"sessionId":session,"prompt":[{"type":"text","text":text}]}),
                |params| {
                    asked.push(params["options"].as_array().unwrap().len());
                    json!({"outcome":{"outcome":"selected","optionId":"deny"}})
                },
            );
            assert_eq!(response["result"]["stopReason"], "end_turn", "{response}");
            let events = format!("{events:?}");
            assert!(events.contains(expected), "{text}: {events}");
            assert!(!events.contains("unique-secret-bytes"));
        }
        asked
    };
    let bytes = "unique-project-bytes";
    assert_eq!(
        questions(false, &[("read", bytes), ("list", "sample.txt")]),
        Vec::<usize>::new()
    );
    assert_eq!(
        questions(false, &[("secret", "denied"), ("read", bytes)]),
        [2]
    );
    assert_eq!(
        questions(true, &[("read", "denied"), ("read", "denied")]),
        [2, 2]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[cfg(target_os = "linux")]
fn a_directory_that_is_no_git_project_is_read_with_permission() {
    let dir = std::env::temp_dir().join(format!("phenix-project-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("sample.txt"), "unique-project-bytes").unwrap();
    std::os::unix::fs::symlink("sample.txt", dir.join("link.txt")).unwrap();
    let mut client = Client::in_dir(
        &[
            "run",
            "--frontend",
            "acp",
            "--provider",
            "fake",
            "--ephemeral",
            "--workspace",
            dir.to_str().unwrap(),
        ],
        &dir,
    );
    client.request(
        1,
        "initialize",
        json!({"protocolVersion":1,"clientCapabilities":{}}),
    );
    let (new, _) = client.request(2, "session/new", json!({"cwd":dir,"mcpServers":[]}));
    let session = &new["result"]["sessionId"];
    for (id, text, answer, expected, failed) in [
        (3, "read", "deny", "denied", 1),
        (4, "read", "allow", "unique-project-bytes", 0),
        (5, "read", "forged", "denied", 1),
        (6, "list", "allow", "sample.txt", 0),
        (7, "link", "allow", "workspace open failed", 1),
        (8, "recall", "", "excerpt", 0),
        (9, "read", "cancel", "", 0),
    ] {
        let mut requested = None;
        let (response, events) = client.respond(
            id,
            "session/prompt",
            json!({"sessionId":session,"prompt":[{"type":"text","text":text}]}),
            |params| {
                assert!(requested.is_none());
                assert_eq!(params["sessionId"], *session);
                assert_eq!(params["options"][0]["kind"], "reject_once");
                assert_eq!(params["options"][1]["kind"], "allow_once");
                assert_eq!(params["options"][2]["kind"], "allow_always");
                let title = params["toolCall"]["title"].as_str().unwrap();
                assert!(title.contains("offline fixture") && title.contains("workspace-"));
                requested = Some(params["toolCall"]["toolCallId"].clone());
                if answer == "cancel" {
                    return Value::Null;
                }
                json!({"outcome":{"outcome":"selected","optionId":answer}})
            },
        );
        let call = events
            .iter()
            .find(|e| e["update"]["sessionUpdate"] == "tool_call")
            .unwrap();
        if text == "recall" {
            assert!(requested.is_none())
        } else {
            assert_eq!(requested.as_ref(), Some(&call["update"]["toolCallId"]));
        }
        if answer == "cancel" {
            assert_eq!(response["result"]["stopReason"], "cancelled", "{response}");
            assert!(!format!("{events:?}").contains("unique-project-bytes"));
            continue;
        }
        assert_eq!(response["result"]["stopReason"], "end_turn", "{response}");
        let stats = &response["result"]["_meta"]["io.github.matthis-k.phenix-ai/turn"];
        assert_eq!(stats["toolCalls"], 1);
        assert_eq!(stats["failedTools"], failed, "{id} {events:?}");
        assert!(stats["lastInputTokens"].is_null());
        let output = events
            .iter()
            .filter(|e| e["update"]["sessionUpdate"] == "agent_message_chunk")
            .map(|e| e["update"]["content"]["text"].as_str().unwrap())
            .collect::<String>();
        assert!(output.contains(expected), "{id} {output}");
        if failed != 0 {
            assert!(!format!("{events:?}").contains("unique-project-bytes"))
        }
    }
    // One decision for the chat covers its later reads.
    for (id, may_ask) in [(20, true), (21, false)] {
        let (response, events) = client.respond(
            id,
            "session/prompt",
            json!({"sessionId":session,"prompt":[{"type":"text","text":"read"}]}),
            |_| {
                assert!(may_ask);
                json!({"outcome":{"outcome":"selected","optionId":"allow-chat"}})
            },
        );
        assert_eq!(response["result"]["stopReason"], "end_turn", "{response}");
        assert!(format!("{events:?}").contains("unique-project-bytes"));
    }
    // Cancellation before dispatch creates no interrupted tool to review.
    let (response, _) = client.request(
        10,
        "session/prompt",
        json!({"sessionId":session,"prompt":[{"type":"text","text":"recall"}]}),
    );
    assert_eq!(response["result"]["stopReason"], "end_turn");
    drop(client);
    std::fs::remove_dir_all(dir).unwrap();
}
