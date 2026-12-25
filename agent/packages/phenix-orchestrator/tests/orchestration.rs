//! Real sessions, journals, tools and Git, with scripted models.
#![cfg(target_os = "linux")]
use phenix_agent::{
    ImagesCodec, ModelInput, ToolCall, ToolOutcome,
    conversation::{Conversation, ConversationCodec, PartsCodec},
    harness::{Composition, Environment, Models, compose_selected},
    local::workspace::edit::{CREATE, EditableWorkspace, REMOVE, WRITABLE, remove_tool},
    model::{
        Model, ModelBackend, ModelOutput, ModelProblem, ModelProfile, ModelStream,
        selection::ModelSelection,
    },
};
use phenix_graph::{Failure, ResourceGrant, ValidatedResourceSet};
use phenix_plugin::PluginInstance;
use phenix_provider_json::{Codecs, text, workspace};
use phenix_sessions::{
    Agent, Block, Event, Factory, Files, Info, Last, Limits, Listener, Message, ModelInfo,
    NewSession, Origin, Outcome, Parts, Project, Service, Setup, State,
};
use phenix_storage::{Address, Codec, Grant, Operation, Registry, Scope};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

enum Act {
    Say(String),
    Call(&'static str, Value),
    /// Think until somebody stops the turn.
    Hang,
    Fail(ModelProblem),
}

fn say(text: &str) -> Act {
    Act::Say(text.into())
}

/// Answers a prompt or a tool result of the named session.
type Script = Arc<dyn Fn(&str, &str) -> Act + Send + Sync>;

#[derive(Clone)]
struct Scripted {
    session: String,
    script: Script,
    codecs: Arc<Codecs>,
}

impl ModelBackend for Scripted {
    fn respond(
        &mut self,
        input: ModelInput,
        _: &ModelProfile,
        cancellation: Option<phenix_graph::process::Cancellation>,
    ) -> Result<ModelStream, Failure> {
        let (text, prompt) = match input {
            ModelInput::Prompt(prompt) => (prompt.text.clone(), Some(prompt)),
            ModelInput::ToolResult(result) => match result.outcome() {
                ToolOutcome::Succeeded { output } => (output.decode::<String>()?, None),
                ToolOutcome::Failed { reason, .. } => (format!("error: {reason}"), None),
            },
        };
        if let Some(prompt) = prompt {
            for (name, tool) in &prompt.context.tools["local"] {
                let mut known = TOOLS.lock().unwrap();
                known.insert(name.clone(), tool.arguments.clone());
            }
        }
        let outputs = match (self.script)(&self.session, &text) {
            Act::Say(text) => vec![ModelOutput::Delta(text), ModelOutput::Complete],
            Act::Call(name, arguments) => {
                let schema = TOOLS.lock().unwrap()[name].clone();
                let codec = self.codecs.for_tool("local", name, &schema).unwrap();
                vec![ModelOutput::Tool(ToolCall {
                    name: name.into(),
                    environment: "local".into(),
                    arguments: codec.decode(arguments)?,
                })]
            }
            Act::Hang => {
                while !cancellation.as_ref().is_some_and(|c| c.is_cancelled()) {
                    thread::sleep(Duration::from_millis(5));
                }
                return Err(Failure::application_message("stopped"));
            }
            Act::Fail(problem) => return Err(problem.into()),
        };
        Ok(Box::new(outputs.into_iter().map(Ok)))
    }
}

/// A tool result carries no context, so remember the schemas.
static TOOLS: Mutex<BTreeMap<String, phenix_graph::Schema>> = Mutex::new(BTreeMap::new());

struct Host {
    service: Mutex<Option<Service>>,
    script: Script,
}

impl Host {
    fn compose(&self, info: &Info) -> Agent {
        let service = self.service.lock().unwrap().clone().unwrap();
        let registry = Registry::new();
        registry.mount_memory("conversation").unwrap();
        let turns = Address::parse("store://conversation/turns").unwrap();
        let images = Address::parse("store://conversation/images").unwrap();
        registry
            .register(&turns, ConversationCodec.schema())
            .unwrap();
        let parts = Address::parse("store://conversation/parts").unwrap();
        registry.register(&images, ImagesCodec.schema()).unwrap();
        registry.register(&parts, PartsCodec.schema()).unwrap();
        let session = registry.session([&turns, &images, &parts].map(|address| {
            Grant::new(
                Scope::Dataset(address.clone()),
                [Operation::Read, Operation::Write],
            )
        }));
        let conversation = Conversation::new(session, turns, None, None)
            .with_images(images)
            .with_parts(parts);
        let mut tools = Environment::new();
        if let Files::Worktree(path) = &info.files {
            let (service, id) = (service.clone(), info.id.clone());
            let files = EditableWorkspace::new(File::open(path).unwrap())
                .unwrap()
                .while_permitted(move || service.is_writer(&id));
            let grant = ResourceGrant::new(WRITABLE, files);
            let resources = ValidatedResourceSet::try_new(vec![grant]).unwrap();
            let selected = BTreeMap::from([(CREATE.into(), resources.clone())]);
            let removes = BTreeMap::from([(REMOVE.into(), resources)]);
            tools = tools
                .with_plugin("create", workspace::create(), selected)
                .with_plugin("remove", remove_tool(), removes);
        }
        let parts = Parts {
            tools,
            ..Default::default()
        };
        let parts = service.extend(info, parts).unwrap();
        let mut composition = Composition {
            extensions: vec![conversation.extension()],
            ..Default::default()
        };
        let tools = parts.compose(&mut composition);
        let (session, script) = (info.display_name().to_owned(), self.script.clone());
        let models = Models::new().try_with_tool_contributions("scripted", |_, tools| {
            let mut codecs = Codecs::new();
            codecs.register(text())?;
            let codecs = Arc::new(codecs.with_selected(tools)?);
            let backend = Scripted {
                session,
                script,
                codecs,
            };
            let profile = ModelProfile::new("scripted", "scripted");
            Ok(Model::new("scripted", profile, move || backend.clone()))
        });
        let selection = ModelSelection::default();
        let host = compose_selected(models, selection, tools, BTreeMap::new(), composition);
        Agent::new(host.unwrap(), conversation, Default::default()).with_confined_effects()
    }
}

struct Shared(Arc<Host>);

impl Factory for Shared {
    fn models(&self) -> Result<Vec<ModelInfo>, String> {
        let model = |id: &str| ModelInfo {
            id: id.into(),
            label: id.into(),
        };
        Ok(vec![model("test/one"), model("test/two")])
    }

    fn create(&self, id: &str, session: &NewSession) -> Result<(Agent, String), String> {
        let mut info = Info::new(id);
        info.parent = Some(session.parent.clone());
        info.name = Some(session.name.clone());
        info.kind = session.kind.clone();
        info.files = session.files.clone();
        let model = session.model.clone().unwrap_or("test/parent".into());
        Ok((self.0.compose(&info), model))
    }
}

/// Sends every turn start and end of the orchestrator to the test.
struct Watch(
    Mutex<mpsc::Sender<(Vec<Message>, String)>>,
    Mutex<Vec<Message>>,
);

impl Listener for Watch {
    fn event(&self, session: &str, event: &Event) {
        if session != MAIN {
            return;
        }
        match event {
            Event::Started(messages) => *self.1.lock().unwrap() = messages.clone(),
            Event::Ended(result) => {
                let messages = std::mem::take(&mut *self.1.lock().unwrap());
                let _ = self
                    .0
                    .lock()
                    .unwrap()
                    .send((messages, result.answer.clone()));
            }
            _ => {}
        }
    }
}

const MAIN: &str = "s-1-1-0";

struct Test {
    host: Arc<Host>,
    service: Service,
    root: PathBuf,
    turns: mpsc::Receiver<(Vec<Message>, String)>,
}

fn git(directory: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(directory)
        .args(["-c", "user.name=user", "-c", "user.email=user@localhost"])
        .args(["-c", "commit.gpgsign=false"])
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Load the plugins, as every start of the program does.
fn configure(service: &Service, host: &Arc<Host>, root: &Path) {
    let mut catalog = phenix_plugin::PluginCatalog::new();
    let mut load = |name: &str, plugin: Box<dyn PluginInstance>| {
        (
            catalog
                .register(name, Ok::<Loaded, phenix_plugin::Failure>)
                .unwrap(),
            Loaded(plugin),
        )
    };
    let limits = r#"{"sessions": 4, "running": 2, "turns": 20, "tokens": 1000000}"#;
    let agents = phenix_orchestrator::agents(limits).unwrap();
    let review = phenix_orchestrator::review(r#"{"rounds": 3}"#).unwrap();
    let loaded = [
        load("agents", Box::new(agents)),
        load("review", Box::new(review)),
        load("log", Box::new(phenix_orchestrator::log().unwrap())),
    ];
    let mut plugins = catalog.instance();
    for (key, plugin) in loaded {
        plugins.load(&key, plugin).unwrap();
    }
    let check = ["sh", "-c", "grep -q good result"].map(Into::into).to_vec();
    service
        .configure(Setup {
            factory: Box::new(Shared(host.clone())),
            plugins: phenix_sessions::plugins(&plugins),
            project: Some(Project {
                path: root.join("project"),
                checks: BTreeMap::from([("good".into(), check)]),
            }),
            directory: root.into(),
        })
        .unwrap();
}

impl Test {
    fn new(name: &str, script: impl Fn(&str, &str) -> Act + Send + Sync + 'static) -> Self {
        let root = std::env::temp_dir().join(format!("phenix-orch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let project = root.join("project");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("readme"), "hello\n").unwrap();
        git(&project, &["init", "--quiet"]);
        git(&project, &["add", "."]);
        git(&project, &["commit", "--quiet", "-m", "start"]);
        let service = Service::new();
        let host = Arc::new(Host {
            service: Mutex::new(Some(service.clone())),
            script: Arc::new(script),
        });
        let (sender, turns) = mpsc::channel();
        service.listen(Arc::new(Watch(Mutex::new(sender), Mutex::default())));
        configure(&service, &host, &root);
        let info = Info::new(MAIN);
        let agent = host.compose(&info);
        service.open(info, agent).unwrap();
        Self {
            host,
            service,
            root,
            turns,
        }
    }

    fn write(&self, text: &str) {
        self.service
            .send(MAIN, Message::user(text), |_| {})
            .unwrap();
    }

    /// The messages and the answer of the orchestrator's next turn.
    fn turn(&self) -> (Vec<Message>, String) {
        self.turns.recv_timeout(Duration::from_secs(30)).unwrap()
    }

    fn child(&self, name: &str) -> Info {
        let children = self.service.children(MAIN);
        let named = |info: &Info| info.name.as_deref() == Some(name);
        children.into_iter().find(named).unwrap()
    }

    fn wait(&self, what: impl Fn() -> bool) {
        let began = Instant::now();
        while !what() {
            assert!(began.elapsed() < Duration::from_secs(20), "timed out");
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        let closed = self.service.close();
        let _ = fs::remove_dir_all(&self.root);
        if !thread::panicking() {
            closed.unwrap();
        }
    }
}

struct Loaded(Box<dyn PluginInstance>);

impl PluginInstance for Loaded {
    fn contribute(
        &self,
        registrar: &mut phenix_plugin::Registrar,
    ) -> Result<(), phenix_plugin::Failure> {
        self.0.contribute(registrar)
    }
}

#[test]
fn an_agent_reports_to_the_session_that_started_it_and_the_user_can_join() {
    let test = Test::new("agents", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call(
            "agent-start",
            json!({"name": "helper", "task": "look", "model": "two", "files": "write"}),
        ),
        (MAIN, input) => Act::Say(format!("main: {input}")),
        ("helper", "look") => Act::Call(CREATE, json!({"path": "a/result", "text": "good\n"})),
        (_, input) => Act::Say(format!("helper: {input}")),
    });
    test.write("go");
    let (_, answer) = test.turn();
    assert!(answer.contains("test/two"), "{answer}");
    let (messages, answer) = test.turn();
    assert!(matches!(&messages[0].origin, Origin::Session { name, .. } if name == "helper"));
    assert!(answer.contains("Report from agent helper"), "{answer}");
    assert!(answer.contains("helper: Created new file"), "{answer}");
    assert!(answer.contains("a/result | 1 +"), "{answer}");
    assert!(answer.contains("Check good failed"), "{answer}");
    let branches = git(
        &test.root.join("project"),
        &["branch", "--list", "phenix/helper-*"],
    );
    assert_eq!(branches.lines().count(), 1);
    let helper = test.child("helper");
    let change = &helper.published["change"];
    assert_eq!(change["outcome"], "finished");
    assert_eq!(change["reply"]["session"], helper.id);
    assert_eq!(change["checks"], json!([{"name": "good", "passed": false}]));

    let helper = test.child("helper").id;
    let (sender, done) = mpsc::channel();
    let send = move |_| sender.send(()).unwrap();
    test.service
        .send(&helper, Message::user("hi"), send)
        .unwrap();
    done.recv_timeout(Duration::from_secs(20)).unwrap();
    // The note waits, so it does not start a turn of its own.
    assert!(test.turns.recv_timeout(Duration::from_millis(200)).is_err());
    test.write("and?");
    let (messages, answer) = test.turn();
    assert_eq!(messages.len(), 2);
    assert!(
        answer.contains("The user wrote to agent helper directly"),
        "{answer}"
    );
    assert!(answer.contains("helper: hi"), "{answer}");

    // A stored session still knows who wrote what.
    let stored = |id: &str| {
        let read = |history: &Conversation, _: Option<&[Event]>| history.read_history().unwrap();
        let history = test.service.replay(id, read).unwrap();
        let turns = history.turns.into_iter().zip(history.parts);
        turns
            .map(|(turn, parts)| Message::split(turn.prompt.into(), &parts))
            .collect::<Vec<_>>()
    };
    let last = stored(MAIN).pop().unwrap();
    let written = |messages: &[Message]| {
        let parts = messages.iter();
        parts
            .map(|m| (m.origin.clone(), m.prompt.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(written(&last), written(&messages));
    let own = stored(&helper);
    assert!(matches!(&own[0][0].origin, Origin::Session { id, .. } if id == MAIN));
    assert_eq!(own[1], [Message::user("hi")]);
}

#[test]
fn stopping_the_orchestrator_stops_its_agents_without_a_new_turn() {
    let test = Test::new("stop", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call("agent-start", json!({"name": "slow", "task": "wait"})),
        ("slow", "wait") => Act::Hang,
        (_, input) => Act::Say(format!("answer: {input}")),
    });
    test.write("go");
    test.turn();
    test.wait(|| test.child("slow").state == State::Running);
    // Whoever opens the session now sees the unfinished turn once.
    test.wait(|| {
        let show = |history: &Conversation, live: Option<&[Event]>| {
            assert!(history.read_history().unwrap().turns.is_empty());
            matches!(live, Some([Event::Started(messages)]) if messages.len() == 1)
        };
        test.service.replay(&test.child("slow").id, show).unwrap()
    });
    test.service.stop(MAIN);
    test.wait(|| test.service.info(MAIN).unwrap().queued == 0);
    test.wait(|| test.child("slow").state == State::Idle);
    assert_eq!(test.child("slow").last, Some(Last::Stopped));
    assert!(test.turns.recv_timeout(Duration::from_millis(300)).is_err());
    // The name stays usable.
    let (sender, done) = mpsc::channel();
    let send = move |result: phenix_sessions::TurnResult| sender.send(result).unwrap();
    test.service
        .send(&test.child("slow").id, Message::user("go on"), send)
        .unwrap();
    let result = done.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(result.outcome, Outcome::Complete);
    assert_eq!(result.answer, "answer: go on");
}

#[test]
fn limits_apply_to_agents_and_not_to_the_user() {
    let test = Test::new("limits", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call("agent-start", json!({"name": "one", "task": "x"})),
        (_, input) => Act::Say(format!("answer: {input}")),
    });
    let limits = Limits {
        sessions: 1,
        running: 1,
        turns: 1,
        tokens: 100,
    };
    test.service.set_limits(limits);
    test.write("go");
    test.turn();
    test.turn();
    let id = test.child("one").id;
    let from = Message::from_session(MAIN, "main", "more");
    let refused = test.service.send(&id, from, |_| {}).unwrap_err();
    assert!(refused.contains("limit of 1 turns"), "{refused}");
    test.service
        .send(&id, Message::user("more"), |_| {})
        .unwrap();
    let session = NewSession {
        parent: MAIN.into(),
        name: "two".into(),
        kind: None,
        model: None,
        files: Files::None,
    };
    let refused = test.service.start(&session).unwrap_err();
    assert!(refused.contains("limit of 1 agents"), "{refused}");
}

fn review(name: &str) -> Act {
    Act::Call(
        "review-start",
        json!({"name": name, "task": "make it good", "models": ["one", "two"]}),
    )
}

#[test]
fn two_models_swap_until_both_approve_the_same_commit() {
    let verdict = |arguments: Value| Act::Call("review-verdict", arguments);
    let test = Test::new("review", move |session, input| match (session, input) {
        (MAIN, "go") => review("fix"),
        ("fix-1-one", text) if text.starts_with("Round 1: you write") => {
            Act::Call(CREATE, json!({"path": "result", "text": "bad\n"}))
        }
        ("fix-1-one", "Created new file") => verdict(json!({"approve": true})),
        ("fix-2-two", text) if text.starts_with("Round 1: you review") => {
            assert!(text.contains("+bad"), "{text}");
            assert!(text.contains("Check good failed"), "{text}");
            // The reviewer may only read.
            Act::Call(CREATE, json!({"path": "mine", "text": "x"}))
        }
        ("fix-2-two", text) if text.contains("not the writer") => {
            verdict(json!({"approve": false, "findings": ["result is bad"]}))
        }
        ("fix-2-two", text) if text.starts_with("Round 2: you write") => {
            assert!(text.contains("F1 by fix-2-two: result is bad"), "{text}");
            Act::Call("workspace-remove", json!("result"))
        }
        ("fix-2-two", "Deleted") => Act::Call(CREATE, json!({"path": "result", "text": "good\n"})),
        ("fix-2-two", "Created new file") => verdict(json!({"approve": true, "closed": ["F1"]})),
        ("fix-1-one", text) if text.starts_with("Round 2: you review") => {
            assert!(text.contains("Check good passed"), "{text}");
            verdict(json!({"approve": true}))
        }
        ("fix-1-one", text) if text.starts_with("Prepare this change") => {
            Act::Call("change-explain", json!({}))
        }
        ("fix-1-one", text) if text.starts_with("1 hunks:") => {
            assert!(text.contains("[1] result (-0,0 +1,1)"), "{text}");
            let segments = json!([{"title": "Result", "text": "Needed", "hunks": [2]}]);
            Act::Call("change-explain", json!({"segments": segments}))
        }
        ("fix-1-one", text) if text.contains("there is no hunk 2") => {
            let segments = json!([{"title": "Result", "text": "Needed", "hunks": [1]}]);
            let explained = json!({"overview": "One file", "segments": segments});
            Act::Call("change-explain", explained)
        }
        (_, input) => Act::Say(format!(
            "noted: {}",
            input.lines().next().unwrap_or_default()
        )),
    });
    test.write("go");
    let (_, answer) = test.turn();
    assert!(answer.contains("started"), "{answer}");
    let (messages, _) = test.turn();
    let report = &messages[0].prompt.text;
    assert!(report.contains("both approve commit"), "{report}");
    assert!(report.contains("after 2 rounds"), "{report}");
    let branch = git(
        &test.root.join("project"),
        &["branch", "--list", "phenix/fix-*"],
    );
    let file = format!("{}:result", branch.trim());
    assert_eq!(git(&test.root.join("project"), &["show", &file]), "good\n");

    let session = test.child("fix-1-one");
    let change = &session.published["change"];
    let head = git(&test.root.join("project"), &["rev-parse", branch.trim()]);
    assert_eq!(change["commit"], head.trim());
    assert_eq!(change["branch"], branch.trim());
    assert_eq!(change["outcome"], "agreed");
    assert_eq!(change["running"], false);
    assert_eq!(change["reply"]["session"], MAIN);
    let finding = &change["findings"][0];
    assert_eq!(
        (&finding["id"], &finding["open"]),
        (&json!("F1"), &json!(false))
    );
    assert_ne!(finding["commit"], change["commit"]);
    let guide = &change["guide"];
    assert_eq!(guide["commit"], change["commit"]);
    let hunk = json!({"path": "result", "old": [0, 0], "new": [1, 1]});
    assert_eq!(guide["segments"][0]["hunks"], json!([hunk]));

    // The next start of the program finds it again, until the user merges it.
    let again = || {
        let service = Service::new();
        configure(&service, &test.host, &test.root);
        service.published(&session.id)
    };
    assert_eq!(again(), session.published);
    git(
        &test.root.join("project"),
        &["merge", "--quiet", branch.trim()],
    );
    assert!(again().is_empty());

    let logs = fs::read_dir(test.root.join("log")).unwrap();
    let log = fs::read_to_string(logs.map(|e| e.unwrap().path()).next().unwrap()).unwrap();
    let records: Vec<Value> = log
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let round = records
        .iter()
        .rfind(|record| record["event"] == "round")
        .unwrap();
    assert_eq!(round["rewrote_other"], 1);
    assert_eq!(round["closed"], json!(["F1"]));
    assert_eq!(round["approved_by"], json!(["test/one", "test/two"]));
}

#[test]
fn a_dispute_ends_at_the_round_limit_and_continues_with_a_decision() {
    let test = Test::new("dispute", |session, input| match (session, input) {
        (MAIN, "go") => review("argue"),
        (MAIN, "decide") => Act::Call(
            "review-continue",
            json!({"name": "argue", "decision": "keep it", "rounds": 1}),
        ),
        (MAIN, _) => say("ok"),
        (_, text) if text.contains("The user decided: keep it") => {
            Act::Call("review-verdict", json!({"approve": false}))
        }
        (_, text) if text.starts_with("Round 1: you review") => Act::Call(
            "review-verdict",
            json!({"approve": false, "findings": ["no"]}),
        ),
        (_, text) if text.starts_with("Round") => {
            Act::Call("review-verdict", json!({"approve": false}))
        }
        _ => say("noted"),
    });
    test.write("go");
    test.turn();
    let (messages, _) = test.turn();
    let report = &messages[0].prompt.text;
    assert!(report.contains("no agreement after 3 rounds"), "{report}");
    assert!(report.contains("F1 by argue-2-two: no"), "{report}");
    test.write("decide");
    test.turn();
    let (messages, _) = test.turn();
    assert!(messages[0].prompt.text.contains("after 4 rounds"));
}

#[test]
fn stopping_one_reviewer_ends_the_review() {
    let test = Test::new("halt", |session, input| match (session, input) {
        (MAIN, "go") => review("halt"),
        (MAIN, _) => say("ok"),
        (_, text) if text.starts_with("Round 1: you write") => Act::Hang,
        _ => say("noted"),
    });
    test.write("go");
    test.turn();
    test.wait(|| {
        let info = test.child("halt-1-one");
        info.state == State::Running && test.service.is_writer(&info.id)
    });
    // Let the turn begin, so that the stop is not taken for one before it.
    thread::sleep(Duration::from_millis(100));
    test.service.stop(&test.child("halt-1-one").id);
    // The note about it waits for the user's next message. It is quiet, so
    // nothing tells when it is there.
    assert!(test.turns.recv_timeout(Duration::from_millis(300)).is_err());
    test.wait(|| {
        test.write("what happened");
        let (messages, _) = test.turn();
        messages.len() == 2 && messages[0].prompt.text.contains("was stopped in round")
    });
    assert!(!test.service.is_writer(&test.child("halt-1-one").id));
}

const LIMIT: ModelProblem = ModelProblem::usage_limit("no allowance is left");

#[test]
fn a_blocked_session_keeps_its_messages_until_the_user_acts() {
    let limited = Arc::new(AtomicBool::new(true));
    let limit = limited.clone();
    let test = Test::new("blocked", move |_, input| {
        if limit.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(100));
            Act::Fail(LIMIT)
        } else {
            Act::Say(format!("answer: {input}"))
        }
    });
    let state = || test.service.info(MAIN).unwrap().state;
    let blocked = State::Blocked(Block::UsageLimit);
    test.write("one");
    test.wait(|| state() == State::Running);
    test.write("two");
    test.turn();
    test.wait(|| state() == blocked);
    let info = test.service.info(MAIN).unwrap();
    assert_eq!((info.queued, info.last), (1, Some(Last::Failed)));
    assert_eq!(info.problem.as_deref(), Some("no allowance is left"));
    // Reports of agents wait too.
    let report = Message::from_session("other", "other", "report");
    test.service.send(MAIN, report, |_| {}).unwrap();
    assert_eq!(state(), blocked);

    // The same model does not lift a usage limit.
    test.service.reserve(MAIN).unwrap();
    assert_eq!(state(), blocked);
    assert!(test.turns.recv_timeout(Duration::from_millis(200)).is_err());

    limited.store(false, Ordering::Release);
    test.write("three");
    let mut texts = Vec::new();
    while texts.last().map(String::as_str) != Some("three") {
        texts.extend(test.turn().0.into_iter().map(|m| m.prompt.text));
    }
    assert_eq!(texts, ["two", "report", "three"]);
    test.wait(|| state() == State::Idle);
    let info = test.service.info(MAIN).unwrap();
    assert_eq!((info.queued, info.last), (0, Some(Last::Complete)));
    assert_eq!(info.problem, None);
}

#[test]
fn a_stop_drops_the_messages_of_a_blocked_session_but_not_the_block() {
    let test = Test::new("blocked-stop", |_, _| {
        thread::sleep(Duration::from_millis(100));
        Act::Fail(LIMIT)
    });
    let info = || test.service.info(MAIN).unwrap();
    test.write("one");
    test.wait(|| info().state == State::Running);
    test.write("two");
    test.wait(|| info().state.block().is_some() && info().queued == 1);
    test.service.stop(MAIN);
    assert_eq!(info().state, State::Blocked(Block::UsageLimit));
    assert_eq!(info().queued, 0);
}

#[test]
fn a_sign_out_ends_the_turn_and_another_model_continues() {
    let signed_in = Arc::new(AtomicBool::new(false));
    let account = signed_in.clone();
    let test = Test::new("sign-out", move |_, input| {
        if account.load(Ordering::Acquire) {
            Act::Say(format!("answer: {input}"))
        } else {
            Act::Hang
        }
    });
    let info = || test.service.info(MAIN).unwrap();
    test.write("one");
    test.wait(|| info().state == State::Running);
    test.write("two");
    test.service.sign_out(MAIN, "signed out");
    test.turn();
    test.wait(|| info().state == State::Blocked(Block::SignIn));
    assert_eq!((info().queued, info().last), (1, Some(Last::Failed)));

    signed_in.store(true, Ordering::Release);
    let reservation = test.service.reserve(MAIN).unwrap();
    assert_eq!(info().state, State::Switching);
    let agent = test.host.compose(&info());
    reservation.replace(agent, Some("test/two".into()), true);
    drop(reservation);
    let (messages, answer) = test.turn();
    assert_eq!(messages, [Message::user("two")]);
    assert_eq!(answer, "answer: two");
}

#[test]
fn a_blocked_reviewer_ends_the_review_until_the_user_acts() {
    let limited = Arc::new(AtomicBool::new(true));
    let limit = limited.clone();
    let test = Test::new("blocked-review", move |session, input| {
        match (session, input) {
            (MAIN, "go") => review("fix"),
            // A note about the user's own message to the agent may come first.
            (MAIN, text) if text.ends_with("once more") => Act::Call(
                "review-continue",
                json!({"name": "fix", "decision": "go on", "rounds": 1}),
            ),
            (MAIN, _) => say("ok"),
            ("fix-1-one", text)
                if text.starts_with("Round 1: you write") && limit.load(Ordering::Acquire) =>
            {
                Act::Fail(LIMIT)
            }
            (_, text) if text.starts_with("Round") => {
                Act::Call("review-verdict", json!({"approve": false}))
            }
            _ => say("noted"),
        }
    });
    test.write("go");
    test.turn();
    let (messages, _) = test.turn();
    let report = &messages[0].prompt.text;
    assert!(report.contains("no allowance is left"), "{report}");
    let writer = || test.child("fix-1-one");
    test.wait(|| writer().state == State::Blocked(Block::UsageLimit));

    // Nobody but the user can go on, and the review says why.
    test.write("once more");
    test.turn();
    let (messages, _) = test.turn();
    let report = &messages[0].prompt.text;
    assert!(
        report.contains("blocked until the user acts: no allowance is left"),
        "{report}"
    );

    limited.store(false, Ordering::Release);
    let (sender, done) = mpsc::channel();
    let send = move |_| sender.send(()).unwrap();
    test.service
        .send(&writer().id, Message::user("try again"), send)
        .unwrap();
    done.recv_timeout(Duration::from_secs(20)).unwrap();
    test.write("once more");
    test.wait(|| {
        let (messages, _) = test.turn();
        messages
            .iter()
            .any(|m| m.prompt.text.contains("no agreement after"))
    });
}
