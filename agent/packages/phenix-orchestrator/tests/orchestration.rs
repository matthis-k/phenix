//! Real sessions, journals, tools and Git, with scripted models.
#![cfg(target_os = "linux")]
use phenix_agent::{
    ImagesCodec, ModelInput, ToolCall, ToolOutcome,
    conversation::{Conversation, ConversationCodec, PartsCodec, TimesCodec, TurnRecord},
    harness::{Composition, Environment, Models, compose_selected},
    local::workspace::edit::{CREATE, EditableWorkspace, REMOVE, WRITABLE, remove_tool},
    model::{
        Model, ModelBackend, ModelOutput, ModelProblem, ModelProfile, ModelStream,
        context::ModelContext, selection::ModelSelection,
    },
};
use phenix_graph::{Failure, ResourceGrant, ValidatedResourceSet};
use phenix_plugin::PluginInstance;
use phenix_provider_json::{Codecs, text, workspace};
use phenix_sessions::{
    Access, Agent, Block, Event, Factory, Files, Info, Last, Limits, Listener, Message, ModelInfo,
    NewSession, Origin, Outcome, Parts, Project, Route, Sandboxes, Service, Setup, State, Timed,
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

/// One request to a model and its response.
#[derive(Clone, Debug)]
struct Exchange {
    session: String,
    model: String,
    /// What came with a prompt. A tool result carries only itself.
    context: Option<Seen>,
    received: String,
    sent: String,
}

#[derive(Clone, Debug)]
struct Seen {
    instructions: String,
    tools: Vec<String>,
    /// Prompt, called tools and answer of each earlier turn.
    history: Vec<(String, Vec<String>, String)>,
}

impl Seen {
    fn new(context: &ModelContext) -> Self {
        let skills = context.skills.values();
        let turn = |turn: &TurnRecord| {
            let calls = turn.tools.iter().map(|tool| tool.call.name.clone());
            (turn.prompt.clone(), calls.collect(), turn.assistant.clone())
        };
        Self {
            instructions: skills.map(|skill| skill.instructions.as_str()).collect(),
            tools: context.tools["local"].keys().cloned().collect(),
            history: context.history.iter().map(turn).collect(),
        }
    }
}

#[derive(Clone)]
struct Scripted {
    session: String,
    model: String,
    exchanges: Arc<Mutex<Vec<Exchange>>>,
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
        if let Some(prompt) = &prompt {
            for (name, tool) in &prompt.context.tools["local"] {
                let mut known = TOOLS.lock().unwrap();
                known.insert(name.clone(), tool.arguments.clone());
            }
        }
        let context = prompt.map(|prompt| Seen::new(&prompt.context));
        let act = (self.script)(&self.session, &text);
        self.exchanges.lock().unwrap().push(Exchange {
            session: self.session.clone(),
            model: self.model.clone(),
            context,
            received: text,
            sent: match &act {
                Act::Say(text) => text.clone(),
                Act::Call(name, arguments) => format!("{name} {arguments}"),
                Act::Hang => "nothing".into(),
                Act::Fail(problem) => problem.message().into(),
            },
        });
        let outputs = match act {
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
    exchanges: Arc<Mutex<Vec<Exchange>>>,
    /// Without one, a usage limit ends the turn.
    route: Mutex<Option<Router>>,
    summaries: Mutex<Vec<String>>,
}

impl Host {
    fn compose(&self, info: &Info, model: &str) -> Agent {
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
        let times = Address::parse("store://conversation/times").unwrap();
        registry.register(&times, TimesCodec.schema()).unwrap();
        let session = registry.session([&turns, &images, &parts, &times].map(|address| {
            Grant::new(
                Scope::Dataset(address.clone()),
                [Operation::Read, Operation::Write],
            )
        }));
        let conversation = Conversation::new(session, turns, None, None)
            .with_images(images)
            .with_parts(parts)
            .with_times(times);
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
        let parts = service.extend(info, &conversation, parts).unwrap();
        let mut composition = Composition {
            extensions: vec![conversation.extension()],
            ..Default::default()
        };
        let tools = parts.compose(&mut composition);
        let (session, script) = (info.display_name().to_owned(), self.script.clone());
        let (model, exchanges) = (model.to_owned(), self.exchanges.clone());
        let models = Models::new().try_with_tool_contributions("scripted", |_, tools| {
            let mut codecs = Codecs::new();
            codecs.register(text())?;
            let codecs = Arc::new(codecs.with_selected(tools)?);
            let backend = Scripted {
                session,
                model,
                exchanges,
                script,
                codecs,
            };
            let profile = ModelProfile::new("scripted", "scripted");
            Ok(Model::new("scripted", profile, move || backend.clone()))
        });
        let selection = ModelSelection::default();
        let kernel = compose_selected(models, selection, tools, BTreeMap::new(), composition);
        Agent::new(kernel.unwrap(), conversation, Default::default()).with_confined_effects()
    }
}

struct Shared(Arc<Host>);

impl Factory for Shared {
    fn models(&self) -> Result<Vec<ModelInfo>, String> {
        let model = |id: &str| ModelInfo {
            id: id.into(),
            label: id.into(),
            efforts: match id {
                "test/two" => vec!["low".into(), "high".into()],
                _ => Vec::new(),
            },
        };
        Ok(vec![model("test/one"), model("test/two")])
    }

    fn create(&self, id: &str, session: &NewSession) -> Result<(Agent, Info), String> {
        let mut info = Info::new(id);
        info.parent = Some(session.parent.clone());
        info.name = Some(session.name.clone());
        info.kind = session.kind.clone();
        info.files = session.files.clone();
        let model = session.model.clone().unwrap_or("test/parent".into());
        let agent = self.0.compose(&info, &model);
        info.model = Some(match &session.effort {
            Some(level) => format!("{model} ({level})"),
            None => model,
        });
        Ok((agent, info))
    }

    fn route(&self, session: &Info, refused: &[Value]) -> Option<Route> {
        let next = (self.0.route.lock().unwrap().as_ref()?)(session, refused);
        Some(match next {
            Go::Same => Route::Same,
            Go::To(model) => {
                let mut info = session.clone();
                info.model = Some(model.into());
                info.selection = Some(json!(model));
                Route::Other(Box::new((self.0.compose(&info, model), info)))
            }
            Go::WaitFor(ms) => Route::Wait {
                until: Some(phenix_sessions::now() + ms),
                maybe_sooner: false,
            },
        })
    }

    fn summarize(&self, request: &str, _: &dyn Fn() -> bool) -> Result<(String, String), String> {
        self.0.summaries.lock().unwrap().push(request.into());
        Ok(("test/short".into(), "half done".into()))
    }
}

enum Go {
    Same,
    To(&'static str),
    WaitFor(u64),
}

type Router = Box<dyn Fn(&Info, &[Value]) -> Go + Send>;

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
    exchanges: Arc<Mutex<Vec<Exchange>>>,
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

/// Commands cannot open one file, and checks cannot change the project.
fn permissions(root: &Path) -> Sandboxes {
    let project = root.canonicalize().unwrap().join("project");
    let mut sandboxes = Sandboxes::OPEN;
    let Sandboxes {
        chats,
        agents,
        checks,
    } = &mut sandboxes;
    for permissions in [chats, agents, &mut *checks] {
        permissions
            .files
            .insert(project.join("notes"), Access::None);
        permissions
            .files
            .insert(project.join("sub/deep"), Access::None);
    }
    // Only the chat could pass this on.
    checks.files.insert(project.join(".env"), Access::Read);
    checks.files.insert(project, Access::Read);
    checks.network = false;
    sandboxes
}

fn test_skills() -> phenix_skills::Collection {
    const PLAN: &str = "---\nname: plan\ndescription: Plan it\ndisable-model-invocation: true\n\
                        ---\nCall the Skill tool with \"ask\".";
    const ASK: &str = "---\nname: ask\ndescription: Use when unsure\n---\nAsk one question.";
    let skills = &[
        ("plan", &[("SKILL.md", PLAN)][..]),
        ("ask", &[("SKILL.md", ASK)]),
    ];
    const ALL: &[(&str, phenix_skills::Files)] = &[
        ("plan", &[("SKILL.md", PLAN)]),
        ("ask", &[("SKILL.md", ASK)]),
    ];
    phenix_skills::Collection::embedded("test", ALL)
}

/// Load the plugins, as every start of the program does.
fn configure(service: &Service, host: &Arc<Host>, root: &Path, (check, command): (&str, &str)) {
    let mut catalog = phenix_plugin::PluginCatalog::new();
    let mut load = |name: &str, plugin: Box<dyn PluginInstance>| {
        (
            catalog
                .register(name, Ok::<Loaded, phenix_plugin::Failure>)
                .unwrap(),
            Loaded(plugin),
        )
    };
    let limits = r#"{"running": 2}"#;
    let agents = phenix_orchestrator::agents(limits).unwrap();
    let review = phenix_orchestrator::review(r#"{"rounds": 3}"#).unwrap();
    let skills = phenix_skills::skills(r#"{"user": [], "kinds": ["agent"]}"#).unwrap();
    let loaded = [
        load("skills", Box::new(skills)),
        load("test-skills", Box::new(test_skills())),
        load("agents", Box::new(agents)),
        load("review", Box::new(review)),
        load("shell", Box::new(phenix_orchestrator::shell().unwrap())),
        load("log", Box::new(phenix_orchestrator::log().unwrap())),
        load(
            "chat-search",
            Box::new(phenix_orchestrator::chat_search().unwrap()),
        ),
    ];
    let mut plugins = catalog.instance();
    for (key, plugin) in loaded {
        plugins.load(&key, plugin).unwrap();
    }
    let command = ["sh", "-c", command].map(Into::into).to_vec();
    service
        .configure(Setup {
            factory: Box::new(Shared(host.clone())),
            plugins: phenix_sessions::plugins(&plugins),
            project: Some(Project {
                path: root.join("project"),
                checks: BTreeMap::from([(check.into(), command)]),
            }),
            shell: Some(root.join("project")),
            permissions: Some(permissions(root)),
            directory: root.into(),
        })
        .unwrap();
}

impl Test {
    fn new(name: &str, script: impl Fn(&str, &str) -> Act + Send + Sync + 'static) -> Self {
        Self::with_check(name, ("good", "grep -q good result"), script)
    }

    fn with_check(
        name: &str,
        (check, command): (&str, &str),
        script: impl Fn(&str, &str) -> Act + Send + Sync + 'static,
    ) -> Self {
        let root = std::env::temp_dir().join(format!("phenix-orch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let project = root.join("project");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("readme"), "hello\n").unwrap();
        git(&project, &["init", "--quiet"]);
        git(&project, &["add", "."]);
        git(&project, &["commit", "--quiet", "-m", "start"]);
        let service = Service::new();
        let exchanges = Arc::new(Mutex::new(Vec::new()));
        let host = Arc::new(Host {
            service: Mutex::new(Some(service.clone())),
            script: Arc::new(script),
            exchanges: exchanges.clone(),
            route: Mutex::default(),
            summaries: Mutex::default(),
        });
        let (sender, turns) = mpsc::channel();
        service.listen(Arc::new(Watch(Mutex::new(sender), Mutex::default())));
        configure(&service, &host, &root, (check, command));
        let info = Info::new(MAIN);
        let agent = host.compose(&info, "test/parent");
        service.open(info, agent).unwrap();
        Self {
            host,
            service,
            root,
            turns,
            exchanges,
        }
    }

    fn write(&self, text: &str) {
        self.service
            .send(MAIN, Message::user(text), |_| {})
            .unwrap();
    }

    fn route(&self, route: impl Fn(&Info, &[Value]) -> Go + Send + 'static) {
        *self.host.route.lock().unwrap() = Some(Box::new(route));
    }

    /// The messages and the answer of the orchestrator's next turn.
    fn turn(&self) -> (Vec<Message>, String) {
        self.turns.recv_timeout(Duration::from_secs(30)).unwrap()
    }

    /// Everything that the model of a session received and sent.
    fn exchanges(&self, session: &str) -> Vec<Exchange> {
        let all = self.exchanges.lock().unwrap();
        let own = all.iter().filter(|exchange| exchange.session == session);
        own.cloned().collect()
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
    assert!(!change["files"].as_array().unwrap().is_empty(), "{change}");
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
        answer.contains("The user wrote to agent helper directly:\n\nhi\n\nIts answer:"),
        "{answer}"
    );
    assert!(answer.contains("helper: hi"), "{answer}");

    // The journal knows when the prompt, the call, its outcome and the answer were.
    let read = |history: &Conversation, _: Option<&[Timed]>| history.read_history().unwrap();
    let times = test.service.replay(MAIN, read).unwrap().times;
    assert_eq!(times[0].len(), 4, "{times:?}");
    assert!(times.concat().is_sorted() && times[0][0] > 0, "{times:?}");

    // A stored session still knows who wrote what.
    let stored = |id: &str| {
        let read = |history: &Conversation, _: Option<&[Timed]>| history.read_history().unwrap();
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
fn the_chat_searches_the_project_but_an_agent_without_files_does_not() {
    let test = Test::new("chat-search", |session, input| match (session, input) {
        (MAIN, "find") => Act::Call("code-search", json!({"pattern": "."})),
        (MAIN, "go") => Act::Call("agent-start", json!({"name": "none", "task": "look"})),
        _ => say("ok"),
    });
    test.write("find");
    test.turn();
    test.write("go");
    test.turn();
    test.turn();
    let main = test.exchanges(MAIN);
    assert!(main[1].received.contains("readme:1:"), "{main:?}");
    let none = test.exchanges("none").remove(0).context.unwrap();
    assert!(!none.tools.contains(&"code-search".into()), "{none:?}");
}

#[test]
fn an_agent_gets_the_report_of_another_one_word_for_word() {
    const REPORT: &str = "  1. ünsafe `x`\n\n\t- why: \\ \"quoted\"\n---\nend";
    let test = Test::new("attach", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call("agent-start", json!({"name": "a", "task": "look"})),
        (MAIN, "pass on") => Act::Call(
            "agent-start",
            json!({"name": "b", "task": "judge", "model": "one", "attach": ["a"]}),
        ),
        (MAIN, "more") => Act::Call(
            "agent-message",
            json!({"name": "b", "text": "again", "attach": ["a", "a"]}),
        ),
        (MAIN, "old") => Act::Call(
            "agent-message",
            json!({"name": "b", "text": "x", "attach": ["old"]}),
        ),
        (MAIN, "bare") => Act::Call(
            "agent-message",
            json!({"name": "b", "text": "see the attached report"}),
        ),
        (MAIN, "unknown") => Act::Call(
            "agent-message",
            json!({"name": "b", "text": "x", "attach": ["nobody"]}),
        ),
        (MAIN, "early") => Act::Call("agent-start", json!({"name": "slow", "task": "hang"})),
        (MAIN, "too early") => Act::Call(
            "agent-message",
            json!({"name": "b", "text": "x", "attach": ["slow"]}),
        ),
        ("a", _) => say(REPORT),
        ("slow", _) => Act::Hang,
        (_, input) => Act::Say(format!("{session}: {input}")),
    });
    let ask = |text: &str| {
        test.write(text);
        test.turn().1
    };
    let last = |session: &str| test.exchanges(session).pop().unwrap().received;
    ask("go");
    test.turn();
    // The journal keeps the text as the model wrote it; a report has no margin.
    let report = REPORT.trim();
    let attached = format!(
        "\n\n---\nAttached by Phenix, word for word: the last report of agent a \
         (test/parent)\n\n{report}"
    );
    let answer = ask("pass on");
    assert!(answer.contains("\"reads_the_task\":\"now\""), "{answer}");
    let told = json!({"report_of": "a", "model": "test/parent", "bytes": report.len()});
    let told = format!("\"attached\":[{told}]");
    assert!(answer.contains(&told), "{answer}");
    test.turn();
    assert_eq!(last("b"), format!("judge{attached}"));
    let answer = ask("more");
    assert!(answer.contains(&told), "{answer}");
    test.turn();
    assert_eq!(last("b"), format!("again{attached}"));

    // Only Phenix can say that something is attached.
    let answer = ask("bare");
    assert!(answer.contains("\"attached\":[]"), "{answer}");
    test.turn();
    assert_eq!(last("b"), "see the attached report");

    let before = test.exchanges("b").len();
    assert!(ask("unknown").contains("no agent \"nobody\""));
    ask("early");
    let answer = ask("too early");
    assert!(answer.contains("nothing was sent"), "{answer}");
    assert_eq!(test.exchanges("b").len(), before);

    // After a restart only the journal has the report. What the agent told the
    // user is none.
    let mut old = Info::new("s-old");
    (old.parent, old.kind) = (Some(MAIN.into()), Some("agent".into()));
    old.name = Some("old".into());
    let agent = test.host.compose(&old, "test/one");
    let turns = [
        (Message::from_session(MAIN, "main", "look"), "old report"),
        (Message::user("hi"), "hello"),
    ];
    for (message, answer) in turns {
        let parts = Message::parts(std::slice::from_ref(&message));
        let history = agent.history();
        history
            .answer(message.prompt, parts, answer.into())
            .unwrap();
    }
    test.service.open(old, agent).unwrap();
    ask("old");
    test.turn();
    assert!(last("b").ends_with("agent old (unknown model)\n\nold report"));

    let main = &test.exchanges(MAIN)[0];
    let instructions = &main.context.as_ref().unwrap().instructions;
    assert!(
        instructions.contains("run these checks: good"),
        "{instructions}"
    );
}

fn joint(models: &[&str]) -> Act {
    Act::Call(
        "joint-review",
        json!({"name": "r", "goal": "is it sound?", "areas": ["errors", "speed"], "models": models}),
    )
}

fn judged(finding: &str, verdict: &str, evidence: &str) -> Act {
    let judgement = json!({"finding": finding, "verdict": verdict, "evidence": evidence});
    Act::Call("judge-findings", json!({"judgements": [judgement]}))
}

#[test]
fn reviewers_work_alone_and_then_check_each_other() {
    let test = Test::new("joint", |session, input| match (session, input) {
        (MAIN, "go") => joint(&["one", "two"]),
        (MAIN, input) => Act::Say(format!("main: {input}")),
        ("r-A", input) if input.starts_with("Goal of the review:") => Act::Call(
            "report-findings",
            json!({
                "findings": [
                    {"area": "errors", "severity": "low", "title": "ignored", "text": "readme:1 is ignored"},
                    {"area": "errors", "severity": "low", "title": "wrong", "text": "readme:1 is wrong"},
                ],
                "areas": [{"area": "errors", "examined": "fully", "note": "read readme"}],
            }),
        ),
        ("r-A", input) if input.starts_with("You did not say") => Act::Call(
            "report-findings",
            json!({"findings": [], "areas":
                [{"area": "speed", "examined": "no", "note": "nothing to run"}]}),
        ),
        ("r-B", input) if input.starts_with("Goal of the review:") => Act::Call(
            "report-findings",
            json!({"findings": [], "areas": [
                {"area": "errors", "examined": "fully", "note": "searched"},
                {"area": "speed", "examined": "no", "note": "no benchmark"}]}),
        ),
        ("r-B", input) if input.starts_with("Now check") => judged("A1", "confirmed", "saw it"),
        // It forgot the second one.
        ("r-B", input) if input.starts_with("You did not judge A2") => {
            judged("A2", "refuted", "it says hello")
        }
        ("r-A", input) if input.starts_with("These findings") => {
            judged("A2", "confirmed", "hello is wrong")
        }
        ("r-B", input) if input.starts_with("These findings") => {
            judged("A2", "refuted", "still fine")
        }
        (name, _) => Act::Say(format!("  words of {name}\n\tend")),
    });
    test.write("go");
    let (_, answer) = test.turn();
    assert!(answer.contains("\"name\":\"r-B\""), "{answer}");
    let (messages, _) = test.turn();
    let result = &messages[0].prompt.text;
    let part = |from: &str, to: &str| {
        let rest = result
            .split_once(from)
            .unwrap_or_else(|| panic!("{result}"))
            .1;
        rest.split_once(to)
            .unwrap_or_else(|| panic!("{result}"))
            .0
            .to_owned()
    };
    let agreed = part("## Agreed", "## Disputed");
    assert!(
        agreed.contains(": 1\n\nA1 [errors, low] ignored"),
        "{result}"
    );
    assert!(
        agreed.contains("B (test/two): confirmed. saw it"),
        "{result}"
    );
    let disputed = part("## Disputed", "## Coverage");
    assert!(disputed.contains("A2 [errors, low] wrong"), "{result}");
    assert!(
        disputed.contains("A (test/one): confirmed. hello is wrong"),
        "{result}"
    );
    assert!(
        disputed.contains("B (test/two): refuted. still fine"),
        "{result}"
    );
    assert!(result.contains("speed: NOT COVERED"), "{result}");
    assert!(result.contains("errors: covered by all"), "{result}");

    // Nobody sees the other report before the own one is done.
    let prompts = |name: &str| {
        let all = test.exchanges(name).into_iter();
        let own = all.filter(|exchange| exchange.context.is_some());
        own.map(|exchange| exchange.received).collect::<Vec<_>>()
    };
    let [first, check, reminder, dispute] = <[_; 4]>::try_from(prompts("r-B")).unwrap();
    assert!(!first.contains("words of"));
    assert!(
        check.contains("A1 [errors, low] ignored\nreadme:1 is ignored"),
        "{check}"
    );
    assert!(check.ends_with("words of r-A\n\tend"), "{check}");
    assert!(reminder.contains("A2"));
    assert!(
        dispute.contains("A (test/one)") && !dispute.contains("A1"),
        "{dispute}"
    );
    // The first model had nothing to check, only its own finding to defend.
    assert_eq!(prompts("r-A").len(), 3);
    let first = test.exchanges("r-A").remove(0);
    let tools = &first.context.as_ref().unwrap().tools;
    assert!(tools.contains(&"code-search".into()) && tools.contains(&"code-size".into()));
}

#[test]
fn a_joint_review_goes_on_without_a_reviewer_that_fails() {
    let test = Test::new("joint-fail", |session, input| match (session, input) {
        (MAIN, "go") => joint(&["one", "two"]),
        (MAIN, "again") => joint(&["one"]),
        ("r-A", input) if input.starts_with("Goal of the review:") => Act::Call(
            "report-findings",
            json!({
                "findings": [{"area": "errors", "severity": "low", "title": "ignored", "text": "readme:1"}],
                "areas": [
                    {"area": "errors", "examined": "fully", "note": "read"},
                    {"area": "speed", "examined": "fully", "note": "read"}],
            }),
        ),
        ("r-B", _) => Act::Fail(ModelProblem::no_model("no such model")),
        (_, input) => Act::Say(input.into()),
    });
    test.write("go");
    test.turn();
    let (messages, _) = test.turn();
    let result = &messages[0].prompt.text;
    assert!(result.contains("- B (test/two): failed: "), "{result}");
    assert!(
        result.contains("Not checked by anybody else: 1"),
        "{result}"
    );
    test.write("again");
    assert!(test.turn().1.contains("2 to 4 models"));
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
        let show = |history: &Conversation, live: Option<&[Timed]>| {
            assert!(history.read_history().unwrap().turns.is_empty());
            matches!(live, Some([Timed { event: Event::Started(messages), .. }]) if messages.len() == 1)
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
        sessions: Some(1),
        running: Some(1),
        turns: Some(1),
        tokens: Some(100),
    };
    test.service.set_limits(limits);
    test.write("go");
    test.turn();
    test.turn();
    let id = test.child("one").id;
    let from = || Message::from_session(MAIN, "main", "more");
    let refused = test.service.send(&id, from(), |_| {}).unwrap_err();
    assert!(refused.contains("limit of 1 turns"), "{refused}");
    // Nothing is limited unless someone asks for it.
    test.service.set_limits(Limits::default());
    test.service.send(&id, from(), |_| {}).unwrap();
    test.service.set_limits(limits);
    test.service
        .send(&id, Message::user("more"), |_| {})
        .unwrap();
    let session = NewSession {
        parent: MAIN.into(),
        name: "two".into(),
        kind: None,
        model: None,
        effort: None,
        files: Files::None,
    };
    let refused = test.service.start(&session).unwrap_err();
    assert!(refused.contains("limit of 1 agents"), "{refused}");
    test.service.set_limits(Limits::default());
    test.service.start(&session).unwrap();
}

/// Two models build a term through a third, two turns each. Both evaluate it
/// with the same tool and compare the results. Each one only answers what
/// arrives, so the term proves that every message reached the other.
#[test]
fn models_receive_exactly_what_the_other_one_sent() {
    const TERM: &str = "((5 * 3) + 7) - 2";
    let evaluate = r#"echo "$(cat term) = $(($(cat term)))""#;
    let start = |name: &str, model: &str, task: &str| {
        Act::Call(
            "agent-start",
            json!({"name": name, "model": model, "task": task, "files": "write"}),
        )
    };
    let pass_on =
        |name: &str, text: &str| Act::Call("agent-message", json!({"name": name, "text": text}));
    let script = move |session: &str, input: &str| {
        // The orchestrator knows no number. It passes on what it gets.
        let report = |name: &str| {
            let text = input.strip_prefix(&format!("Report from agent {name}:\n\n"))?;
            text.split("\n\n").next()
        };
        match (session, input) {
            (MAIN, "private goal") => Act::Call("agent-models", json!({"search": ""})),
            (MAIN, text) if text.contains("\"models\"") => start("ada", "test/one", "Pick one."),
            (MAIN, _) if report("ada") == Some("5") => start("bo", "test/two", "5"),
            (MAIN, _) if report("bo") == Some("Agreed: 20") => say("They agree on 20."),
            (MAIN, _) if report("ada").is_some() => pass_on("bo", report("ada").unwrap()),
            (MAIN, _) if report("bo").is_some() => pass_on("ada", report("bo").unwrap()),
            (MAIN, _) => say("waiting"),
            ("ada", "Pick one.") => say("5"),
            ("bo", "5") => say("5 * 3"),
            ("ada", "5 * 3") => say("(5 * 3) + 7"),
            ("bo", "(5 * 3) + 7") => say(TERM),
            ("ada", TERM) | ("bo", "Agreed: 20") => {
                Act::Call(CREATE, json!({"path": "term", "text": TERM}))
            }
            (_, "Created new file") => Act::Call("run-check", json!({"name": "evaluate"})),
            (_, text) if text.starts_with("Check evaluate passed") => {
                let result = text.rsplit(" = ").next().unwrap();
                Act::Say(format!("Agreed: {result}"))
            }
            (session, input) => panic!("{session} received {input:?}"),
        }
    };
    let test = Test::with_check("exchange", ("evaluate", evaluate), script);
    test.write("private goal");
    let answers: Vec<_> = (0..7).map(|_| test.turn().1).collect();
    assert_eq!(answers[..6], ["waiting"; 6]);
    assert_eq!(answers[6], "They agree on 20.");

    // What changes with every run is cut off: seconds, commits, branch names.
    let words = |session: &str| {
        let shorten = |text: String| match text.split_once(" s).\n") {
            Some((check, output)) => format!("{}: {output}", check.split(" (").next().unwrap()),
            None => text,
        };
        let exchanges = test.exchanges(session).into_iter();
        exchanges
            .map(|exchange| (shorten(exchange.received), exchange.sent))
            .collect::<Vec<_>>()
    };
    let pair = |(received, sent): (&str, &str)| (received.to_owned(), sent.to_owned());
    let create = format!("{CREATE} {}", json!({"path": "term", "text": TERM}));
    // Both used the same tool on the same term, and each saw its output.
    let calculation = [
        ("Created new file", r#"run-check {"name":"evaluate"}"#),
        (
            "Check evaluate passed: exit status: 0\n((5 * 3) + 7) - 2 = 20",
            "Agreed: 20",
        ),
    ];
    let ada = [
        ("Pick one.", "5"),
        ("5 * 3", "(5 * 3) + 7"),
        (TERM, &create),
        calculation[0],
        calculation[1],
    ];
    assert_eq!(words("ada"), ada.map(pair));
    let bo = [
        ("5", "5 * 3"),
        ("(5 * 3) + 7", TERM),
        ("Agreed: 20", &create),
        calculation[0],
        calculation[1],
    ];
    assert_eq!(words("bo"), bo.map(pair));
    let main = test.exchanges(MAIN);
    let mut reports = main.iter().filter_map(|exchange| {
        let report = exchange.received.strip_prefix("Report from agent ")?;
        report.split_once("\n\n")
    });
    for (from, text) in [
        ("ada:", "5"),
        ("bo:", "5 * 3"),
        ("ada:", "(5 * 3) + 7"),
        ("bo:", TERM),
    ] {
        let unchanged = format!("{text}\n\nIt changed no files in this turn.");
        assert_eq!(reports.next(), Some((from, unchanged.as_str())));
    }
    for from in ["ada:", "bo:"] {
        let (name, text) = reports.next().unwrap();
        assert_eq!(name, from);
        assert!(
            text.starts_with("Agreed: 20\n\nChanges of this turn"),
            "{text}"
        );
        assert!(text.contains("term | 1 +"), "{text}");
    }
    assert_eq!(reports.next(), None);
    let sent: Vec<_> = main.iter().map(|exchange| exchange.sent.as_str()).collect();
    let message = |name: &str, text: &str| {
        let arguments = json!({"name": name, "text": text});
        format!("agent-message {arguments}")
    };
    for expected in [
        message("ada", "5 * 3"),
        message("bo", "(5 * 3) + 7"),
        message("ada", TERM),
        message("bo", "Agreed: 20"),
    ] {
        assert!(sent.contains(&expected.as_str()), "{expected}: {sent:#?}");
    }

    // Each session has its own model, instructions, tools and history.
    let prompts = |session: &str| {
        let mut exchanges = test.exchanges(session);
        exchanges.retain(|exchange| exchange.context.is_some());
        exchanges
    };
    let [ada, bo, main] = ["ada", "bo", MAIN].map(prompts);
    for (exchanges, model) in [
        (&ada, "test/one"),
        (&bo, "test/two"),
        (&main, "test/parent"),
    ] {
        assert!(exchanges.iter().all(|exchange| exchange.model == model));
    }
    let context = |exchange: &Exchange| exchange.context.clone().unwrap();
    for exchange in ada.iter().chain(&bo) {
        let seen = context(exchange);
        assert!(seen.instructions.contains("the orchestrator, started you"));
        assert!(!seen.instructions.contains("You can start agents"));
        assert_eq!(
            seen.tools,
            [
                "code-search",
                "code-size",
                "run-check",
                "shell",
                CREATE,
                REMOVE
            ]
        );
        assert!(!format!("{exchange:?}").contains("private goal"));
    }
    let turn = |prompt: &str, answer: &str| (prompt.to_owned(), vec![], answer.to_owned());
    assert_eq!(context(&ada[0]).history, []);
    assert_eq!(
        context(&ada[2]).history,
        [turn("Pick one.", "5"), turn("5 * 3", "(5 * 3) + 7")]
    );
    assert_eq!(context(&bo[0]).history, []);
    assert_eq!(
        context(&bo[2]).history,
        [turn("5", "5 * 3"), turn("(5 * 3) + 7", TERM)]
    );
    let seen = context(main.last().unwrap());
    assert!(seen.instructions.contains("You can start agents"));
    for tool in ["agent-start", "agent-message", "review-start"] {
        assert!(seen.tools.iter().any(|name| name == tool), "{tool}");
    }
    let calls: Vec<_> = seen
        .history
        .iter()
        .map(|(_, calls, _)| &calls[..])
        .collect();
    assert_eq!(calls[0], ["agent-models", "agent-start"]);
    assert_eq!(calls[1], ["agent-start"]);
    assert!(calls[2..].iter().all(|calls| *calls == ["agent-message"]));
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
    assert!(report.contains("Open findings: none"), "{report}");
    let closed = "Closed findings:\n- F1 by fix-2-two: result is bad";
    assert!(report.contains(closed), "{report}");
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

    // The next start of the program finds it again, until the user merges it.
    let again = || {
        let service = Service::new();
        configure(
            &service,
            &test.host,
            &test.root,
            ("good", "grep -q good result"),
        );
        service.published(&session.id)
    };
    let (mut restored, mut published) = (again(), session.published);
    let reply =
        |state: &mut BTreeMap<String, Value>| state.get_mut("change").unwrap()["reply"].take();
    let intro = reply(&mut restored)["intro"].take();
    // It cannot continue then, so the user's points start a new one.
    let intro = intro.as_str().unwrap();
    assert!(intro.contains("cannot continue") && intro.contains("review-start"));
    assert!(intro.contains(branch.trim()), "{intro}");
    reply(&mut published);
    assert_eq!(restored, published);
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

/// Both models judge on their own first, and then see the other's words.
#[test]
fn reviewers_receive_each_others_words_only_when_it_is_their_turn() {
    let verdict = |arguments: Value| Act::Call("review-verdict", arguments);
    let test = Test::new("words", move |session, input| match (session, input) {
        (MAIN, "go") => review("talk"),
        (MAIN, _) => say("ok"),
        ("talk-1-one", text) if text.starts_with("Task:") => say("one assesses"),
        ("talk-2-two", text) if text.starts_with("Task:") => say("two assesses"),
        ("talk-1-one", text) if text.starts_with("The other model's assessment") => {
            say("one plans")
        }
        ("talk-2-two", text) if text.starts_with("The other model's assessment") => {
            say("two plans")
        }
        ("talk-1-one", text) if text.starts_with("Round 1: you write") => {
            Act::Call(CREATE, json!({"path": "result", "text": "bad\n"}))
        }
        ("talk-1-one", "Created new file") => verdict(json!({"approve": true})),
        ("talk-2-two", text) if text.starts_with("Round 1: you review") => {
            verdict(json!({"approve": false, "findings": ["result is bad"]}))
        }
        ("talk-2-two", text) if text.starts_with("Round 2: you write") => {
            Act::Call("workspace-remove", json!("result"))
        }
        ("talk-2-two", "Deleted") => Act::Call(CREATE, json!({"path": "result", "text": "good\n"})),
        ("talk-2-two", "Created new file") => verdict(json!({"approve": true, "closed": ["F1"]})),
        ("talk-1-one", text) if text.starts_with("Round 2: you review") => {
            verdict(json!({"approve": true}))
        }
        _ => say("noted"),
    });
    test.write("go");
    test.turn();
    let (messages, _) = test.turn();
    assert!(messages[0].prompt.text.contains("after 2 rounds"));

    let prompts = |session: &str| {
        let prompts = test.exchanges(session).into_iter();
        prompts
            .filter(|exchange| exchange.context.is_some())
            .collect::<Vec<_>>()
    };
    let (one, two) = (prompts("talk-1-one"), prompts("talk-2-two"));
    // What each prompt must contain and what it must not reveal yet.
    type Expected<'a> = (&'a [Exchange], &'a str, &'a [(&'a str, &'a str)]);
    let expected: [Expected; 2] = [
        (
            &one,
            "test/one",
            &[
                ("Task:\nmake it good", "two assesses"),
                ("assessment:\n\ntwo assesses\n", "two plans"),
                ("after seeing yours:\n\ntwo plans\n", "result is bad"),
                ("+good", "result is bad"),
            ],
        ),
        (
            &two,
            "test/two",
            &[
                ("Task:\nmake it good", "one assesses"),
                ("assessment:\n\none assesses\n", "one plans"),
                ("+bad", "+good"),
                ("- F1 by talk-2-two: result is bad", "+bad"),
            ],
        ),
    ];
    for (exchanges, model, prompts) in expected {
        assert_eq!(exchanges.len(), prompts.len(), "{exchanges:#?}");
        for (turn, (exchange, &(contains, lacks))) in exchanges.iter().zip(prompts).enumerate() {
            let received = &exchange.received;
            assert_eq!(exchange.model, model);
            assert!(received.contains(contains), "{contains:?}: {received}");
            assert!(!received.contains(lacks), "{lacks:?}: {received}");
            let seen = exchange.context.as_ref().unwrap();
            assert!(seen.instructions.contains("You and another model"));
            assert!(seen.tools.iter().any(|tool| tool == "review-verdict"));
            assert!(!seen.tools.iter().any(|tool| tool.starts_with("agent-")));
            // It remembers its own turns and nothing else.
            let own = exchanges[..turn].iter().map(|earlier| &earlier.received);
            assert!(own.eq(seen.history.iter().map(|(prompt, ..)| prompt)));
        }
    }
    let sent: Vec<_> = test
        .exchanges("talk-2-two")
        .into_iter()
        .map(|exchange| exchange.sent)
        .collect();
    assert_eq!(sent[..2], ["two assesses", "two plans"]);
    assert_eq!(
        sent[2],
        r#"review-verdict {"approve":false,"findings":["result is bad"]}"#
    );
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

/// The prompts of a session, without tool results.
fn prompts(test: &Test, session: &str) -> Vec<String> {
    let all = test.exchanges(session).into_iter();
    let own = all.filter(|exchange| exchange.context.is_some());
    own.map(|exchange| exchange.received).collect()
}

#[test]
fn work_of_an_interrupted_writer_is_checked_and_reviewed() {
    let test = Test::new("cut", |session, input| match (session, input) {
        (MAIN, "go") => review("cut"),
        (MAIN, text) if text.ends_with("again") => Act::Call(
            "review-continue",
            json!({"name": "cut", "decision": "keep it", "rounds": 1}),
        ),
        (MAIN, _) => say("ok"),
        (_, text) if text.contains("The user decided") => {
            Act::Call("review-verdict", json!({"approve": true}))
        }
        (_, text) if text.starts_with("Round 1: you write") => {
            Act::Call(CREATE, json!({"path": "result", "text": "good\n"}))
        }
        (_, text) if text.starts_with("Created") => Act::Fail(ModelProblem::no_model("gone")),
        _ => say("noted"),
    });
    test.write("go");
    test.turn();
    let (messages, _) = test.turn();
    let report = &messages[0].prompt.text;
    assert!(
        report.contains("failed after 0 complete rounds"),
        "{report}"
    );
    assert!(report.contains("result | 1 +"), "{report}");
    assert!(report.contains("The checks have not run"), "{report}");
    let writer = test.child("cut-1-one").id;
    // The block of a model that is gone ends with a message from the user.
    let (sender, done) = mpsc::channel();
    let send = move |_| sender.send(()).unwrap();
    test.service
        .send(&writer, Message::user("hi"), send)
        .unwrap();
    done.recv_timeout(Duration::from_secs(20)).unwrap();
    test.write("again");
    test.turn();
    let (messages, _) = test.turn();
    let report = &messages.last().unwrap().prompt.text;
    assert!(report.contains("both approve commit"), "{report}");
    assert!(report.contains("Check good passed"), "{report}");
    let prompt = prompts(&test, "cut-2-two").pop().unwrap();
    assert!(prompt.contains("The user decided: keep it"), "{prompt}");
    assert!(prompt.contains("+good"), "{prompt}");
}

#[test]
fn checks_that_a_stop_interrupted_run_again() {
    let shared = std::env::temp_dir().join(format!("phenix-recheck-{}", std::process::id()));
    fs::create_dir_all(&shared).unwrap();
    let check = format!(
        "cd {}; echo >> ran; if [ -e slow ]; then sleep 60; fi; true",
        shared.display()
    );
    let test = Test::with_check("recheck", ("good", &check), |session, input| {
        match (session, input) {
            (MAIN, "go") => review("again"),
            (MAIN, "again") => Act::Call("review-continue", json!({"name": "again", "rounds": 1})),
            (MAIN, _) => say("ok"),
            (_, text) if text.starts_with("Round 1: you write") => {
                Act::Call(CREATE, json!({"path": "result", "text": "good\n"}))
            }
            (_, text) if text.starts_with("Round") || text.starts_with("Created") => {
                Act::Call("review-verdict", json!({"approve": true}))
            }
            // The file exists already.
            (_, text) if text.starts_with("error: ") => {
                Act::Call("review-verdict", json!({"approve": true}))
            }
            _ => say("noted"),
        }
    });
    fs::write(shared.join("slow"), "").unwrap();
    let ran = || fs::read(shared.join("ran")).map_or(0, |ran| ran.len());
    test.write("go");
    test.turn();
    test.wait(|| ran() == 1);
    test.service.stop(&test.child("again-1-one").id);
    fs::remove_file(shared.join("slow")).unwrap();
    test.wait(|| {
        test.write("what happened");
        let (messages, _) = test.turn();
        messages.len() == 2 && messages[0].prompt.text.contains("was stopped after")
    });
    test.write("again");
    test.turn();
    let (messages, _) = test.turn();
    let report = &messages[0].prompt.text;
    assert!(report.contains("both approve commit"), "{report}");
    assert!(report.contains("Check good passed"), "{report}");
    assert_eq!(ran(), 2);
    fs::remove_dir_all(shared).unwrap();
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
        messages.len() == 2 && messages[0].prompt.text.contains("was stopped after")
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

/// Refuses until the flag is unset, and then answers with the input.
fn limited(flag: &Arc<AtomicBool>) -> impl Fn(&str, &str) -> Act + Send + Sync + 'static {
    let limited = flag.clone();
    move |_, input| match limited.load(Ordering::Acquire) {
        true => Act::Fail(LIMIT),
        false => Act::Say(format!("answer: {input}")),
    }
}

#[test]
fn a_turn_goes_on_with_another_model_at_a_usage_limit() {
    let test = Test::new("alternative", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call("agent-start", json!({"name": "helper", "task": "help"})),
        ("helper", "help") => Act::Fail(LIMIT),
        (_, input) => Act::Say(format!("answer: {input}")),
    });
    // The first alternative of the agent cannot answer either.
    test.route(
        |session, refused| match (session.name.as_deref(), refused.len()) {
            (Some("helper"), 0) => Go::To("test/one"),
            (Some("helper"), _) => Go::WaitFor(60_000),
            _ => Go::Same,
        },
    );
    test.write("go");
    test.turn();
    let helper = || test.child("helper");
    test.wait(|| helper().state == State::Blocked(Block::UsageLimit));
    let info = helper();
    assert!(info.retry_at.unwrap() > phenix_sessions::now());
    assert_eq!(info.model.as_deref(), Some("test/one"));
    assert_eq!(info.instead_of.as_deref(), Some("test/parent"));
    assert_eq!(info.problem.as_deref(), Some("no allowance is left"));
    // Its report did not reach the orchestrator, which can still write to it.
    assert!(test.turns.recv_timeout(Duration::from_millis(100)).is_err());
    let more = Message::from_session(MAIN, "orchestrator", "more");
    test.service.send(&info.id, more, |_| {}).unwrap();
    assert_eq!(helper().queued, 1);
    let models: Vec<_> = test
        .exchanges("helper")
        .into_iter()
        .map(|e| e.model)
        .collect();
    assert_eq!(models, ["test/parent", "test/one"]);
}

#[test]
fn a_turn_waits_for_usage_and_then_goes_on() {
    let flag = Arc::new(AtomicBool::new(true));
    let test = Test::new("wait", limited(&flag));
    let limit = flag.clone();
    test.route(
        move |_, refused| match (refused.is_empty(), limit.load(Ordering::Acquire)) {
            (true, false) => Go::Same,
            _ => Go::WaitFor(50),
        },
    );
    let state = || test.service.info(MAIN).unwrap().state;
    test.write("one");
    test.wait(|| state() == State::Blocked(Block::UsageLimit));
    test.write("two");
    // The message made it try again, and the limit is still there.
    test.wait(|| test.exchanges(MAIN).len() == 2);
    assert!(test.turns.recv_timeout(Duration::from_millis(200)).is_err());
    flag.store(false, Ordering::Release);
    assert_eq!(
        test.turn(),
        (vec![Message::user("one")], "answer: one".into())
    );
    assert_eq!(
        test.turn(),
        (vec![Message::user("two")], "answer: two".into())
    );
    test.wait(|| state() == State::Idle);
    let info = test.service.info(MAIN).unwrap();
    assert_eq!((info.problem, info.retry_at), (None, None));
    let history = test
        .service
        .replay(MAIN, |history, _| history.read_history().unwrap());
    let history = history.unwrap();
    // The refused tries left nothing behind.
    assert_eq!((history.turns.len(), history.recoveries.len()), (2, 0));
    assert_eq!(history.times[0].len(), 2);
}

#[test]
fn the_user_can_read_the_state_of_a_waiting_task_and_stop_it() {
    let flag = Arc::new(AtomicBool::new(true));
    let test = Test::new("summary", limited(&flag));
    test.route(|_, _| Go::WaitFor(60_000));
    let ask = |stop| {
        let (sender, written) = mpsc::channel();
        test.service
            .summarize(MAIN, stop, move |result| sender.send(result).unwrap());
        written.recv_timeout(Duration::from_secs(20)).unwrap()
    };
    assert!(ask(false).is_err());
    test.write("one");
    let state = || test.service.info(MAIN).unwrap().state;
    test.wait(|| state() == State::Blocked(Block::UsageLimit));
    let report = Message::from_session("other", "helper", "found it");
    test.service.send(MAIN, report, |_| {}).unwrap();

    ask(false).unwrap();
    assert_eq!(state(), State::Blocked(Block::UsageLimit));
    let request = test.host.summaries.lock().unwrap()[0].clone();
    assert!(request.contains("Message from the user, not answered yet\n\none"));
    assert!(request.contains("Message from helper, not read yet\n\nfound it"));
    let seen = |event: &Event| match event {
        Event::Limited(limited) => Some(format!("{:?}", limited.next)),
        Event::Summary { model, text } => Some(format!("{model}: {text}")),
        _ => None,
    };
    let live = test.service.replay(MAIN, |_, live| {
        let live = live.unwrap().iter();
        live.filter_map(|timed| seen(&timed.event))
            .collect::<Vec<_>>()
    });
    assert_eq!(live.unwrap(), ["Wait", "test/short: half done"]);

    ask(true).unwrap();
    test.turn();
    test.wait(|| state() == State::Idle);
    let info = test.service.info(MAIN).unwrap();
    assert_eq!((info.queued, info.last), (0, Some(Last::Stopped)));
    // The next turn, of any model, knows the state.
    flag.store(false, Ordering::Release);
    test.write("go on");
    test.turn();
    let context = test.exchanges(MAIN).pop().unwrap().context.unwrap();
    let state = "State until now, written by test/short:\n\nhalf done";
    assert_eq!(context.history, [("one".into(), Vec::new(), state.into())]);
}

#[test]
fn a_waiting_turn_ends_with_a_stop_and_goes_on_with_a_switched_model() {
    let flag = Arc::new(AtomicBool::new(true));
    let test = Test::new("wait-stop", limited(&flag));
    test.route(|_, _| Go::WaitFor(60_000));
    let info = || test.service.info(MAIN).unwrap();
    let waits = || info().state == State::Blocked(Block::UsageLimit);
    test.write("one");
    test.wait(waits);
    test.service.stop(MAIN);
    test.turn();
    test.wait(|| info().state == State::Idle);

    test.write("two");
    test.wait(waits);
    flag.store(false, Ordering::Release);
    let reservation = test.service.reserve(MAIN).unwrap();
    let two = Info {
        model: Some("test/two".into()),
        ..info()
    };
    let agent = test.host.compose(&two, "test/two");
    reservation.replace(agent, two, true);
    drop(reservation);
    assert_eq!(test.turn().1, "answer: two");
    assert_eq!(test.exchanges(MAIN).pop().unwrap().model, "test/two");

    flag.store(true, Ordering::Release);
    test.wait(|| info().state == State::Idle);
    test.write("three");
    test.wait(waits);
    test.service.close_session(MAIN).unwrap();
    test.wait(|| test.service.info(MAIN).is_none());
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
    let agent = test.host.compose(&info(), "test/parent");
    let two = Info {
        model: Some("test/two".into()),
        ..info()
    };
    reservation.replace(agent, two, true);
    drop(reservation);
    let (messages, answer) = test.turn();
    assert_eq!(messages, [Message::user("two")]);
    assert_eq!(answer, "answer: two");
}

#[test]
fn a_closed_session_can_be_opened_again() {
    let test = Test::new("close", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call("agent-start", json!({"name": "slow", "task": "wait"})),
        ("slow", _) | (_, "hang") => Act::Hang,
        (_, input) => Act::Say(format!("answer: {input}")),
    });
    test.write("go");
    test.turn();
    test.wait(|| test.child("slow").state == State::Running);
    let child = test.child("slow").id;
    // The parent would wait for a report that never comes.
    assert!(test.service.close_session(&child).is_err());
    // Otherwise the end of the first turn looks like the start of the next one.
    test.wait(|| test.service.info(MAIN).unwrap().state == State::Idle);
    test.write("hang");
    test.wait(|| test.service.info(MAIN).unwrap().state == State::Running);
    // Let the turn begin, so that the stop is not taken for one before it.
    thread::sleep(Duration::from_millis(100));

    assert_eq!(test.service.close_session(MAIN).unwrap().len(), 2);
    let more = test.service.send(MAIN, Message::user("more"), |_| {});
    assert!(more.is_err());
    test.wait(|| test.service.info(MAIN).is_none() && test.service.info(&child).is_none());
    assert!(!test.service.is_closing(MAIN));
    assert!(test.service.close_session(MAIN).is_err());

    // Without its parent, an agent closes alone.
    test.turn();
    let info = Info {
        parent: Some(MAIN.into()),
        ..Info::new(&child)
    };
    let agent = test.host.compose(&info, "test/parent");
    test.service.open(info, agent).unwrap();
    test.service.close_session(&child).unwrap();

    let info = Info::new(MAIN);
    let agent = test.host.compose(&info, "test/parent");
    test.service.open(info, agent).unwrap();
    test.write("again");
    assert_eq!(test.turn().1, "answer: again");
    // An idle session closes at once.
    test.wait(|| test.service.info(MAIN).unwrap().state == State::Idle);
    test.service.close_session(MAIN).unwrap();
    assert!(test.service.info(MAIN).is_none());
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

#[test]
fn a_chat_explains_a_diff_from_the_message() {
    let test = Test::new("diff", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call(
            "diff-explain",
            json!({"diff": "d1", "segments": [{"title": "One", "text": " "}]}),
        ),
        (MAIN, text) if text.contains("needs a title and a text") => {
            let parts = json!([{"hunk": 3, "from": 1, "to": 9}]);
            let segments =
                json!([{"title": "One", "text": "Needed", "hunks": [2, 1], "parts": parts}]);
            Act::Call("diff-explain", json!({"diff": "d1", "segments": segments}))
        }
        (_, input) => Act::Say(input.into()),
    });
    test.write("go");
    let (_, answer) = test.turn();
    assert_eq!(answer, "recorded");
    let explained = &test.service.published(MAIN)["explained"];
    assert_eq!(explained["diff"], "d1");
    assert_eq!(explained["segments"][0]["hunks"], json!([2, 1]));
    assert_eq!(explained["segments"][0]["parts"][0]["to"], 9);
}

#[test]
fn a_chat_reviews_a_diff_from_the_message() {
    let finding = |severity: &str| {
        json!([{"hunk": 1, "from": 2, "severity": severity, "title": "One", "text": "Breaks"},
            {"severity": "low", "title": "Two", "text": "No test"}])
    };
    let test = Test::new("diff-review", move |session, input| {
        match (session, input) {
            (MAIN, "go") => Act::Call(
                "diff-review",
                json!({"diff": "d1", "overview": "All", "findings": finding("awful")}),
            ),
            (MAIN, text) if text.contains("high, medium or low") => Act::Call(
                "diff-review",
                json!({"diff": "d1", "overview": "All", "findings": finding("high")}),
            ),
            (_, input) => Act::Say(input.into()),
        }
    });
    test.write("go");
    let (_, answer) = test.turn();
    assert_eq!(answer, "recorded");
    let reviewed = &test.service.published(MAIN)["reviewed"];
    assert_eq!(reviewed["diff"], "d1");
    let first = json!({"hunk": 1, "from": 2, "severity": "high", "title": "One", "text": "Breaks"});
    assert_eq!(reviewed["findings"][0], first);
    assert!(reviewed["findings"][1].get("hunk").is_none());
}

#[test]
fn agents_get_an_effort_that_their_model_has() {
    let start = |name: &str, model: &str, effort: &str| {
        let arguments = json!({"name": name, "task": "go", "model": model, "effort": effort});
        Act::Call("agent-start", arguments)
    };
    let test = Test::new("effort", move |session, input| match (session, input) {
        (MAIN, "go") => Act::Call("agent-models", json!({"search": ""})),
        (MAIN, text) if text.contains("\"efforts\"") => {
            assert!(text.contains("\"test/one\""), "{text}");
            start("a", "test/two", "max")
        }
        (MAIN, text) if text.contains("is one of low, high") => start("a", "test/one", "high"),
        (MAIN, text) if text.contains("test/one has no levels") => start("a", "test/two", "high"),
        (_, input) => Act::Say(input.into()),
    });
    test.write("go");
    test.turn();
    let model = test.child("a").model;
    assert_eq!(model.as_deref(), Some("test/two (high)"));
}

#[test]
fn a_review_that_cannot_start_leaves_no_session_open() {
    let test = Test::new("half", |session, input| match (session, input) {
        (MAIN, "both write") => review("x"),
        (MAIN, "both read") => joint(&["one", "two"]),
        (_, input) => Act::Say(input.into()),
    });
    test.service.set_limits(Limits {
        sessions: Some(1),
        running: Some(1),
        turns: Some(9),
        tokens: Some(100_000),
    });
    for words in ["both write", "both read"] {
        test.write(words);
        let (_, answer) = test.turn();
        assert!(answer.contains("limit of 1 agents"), "{answer}");
        assert_eq!(test.service.children(MAIN).len(), 0);
    }
    let trees = fs::read_dir(test.root.join("worktrees")).unwrap();
    assert_eq!(trees.count(), 0);
}

#[test]
fn chats_and_writing_agents_run_commands_where_they_work() {
    let test = Test::new("shell", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call("shell", json!("pwd; stat -c %a . ; exit 3")),
        (MAIN, text) if text.contains("status: 3") => Act::Call(
            "agent-start",
            json!({"name": "writer", "task": "write", "files": "write"}),
        ),
        ("writer", text) if text.starts_with("write") => Act::Call(
            "shell",
            json!(
                "echo hi > made && git add . && git switch -qc mine && \
                   git -c user.name=a -c user.email=a@b commit -qm mine; sleep 60 & exit 0"
            ),
        ),
        // Loses the work of the first command, and gets it back.
        ("writer", text) if text.contains("moved HEAD back") => Act::Call(
            "shell",
            json!("rm made; git reset -q; git log --format=%s -1 worktree/saved"),
        ),
        ("writer", text) if text.contains("Before: rm made") => Act::Call(
            "shell",
            json!("git restore --source=worktree/saved~1 made && echo restored"),
        ),
        (_, text) => Act::Say(text.into()),
    });
    let began = Instant::now();
    test.write("go");
    test.turn();
    let (_, report) = test.turn();
    // What runs in the background does not hold up the command.
    assert!(began.elapsed() < Duration::from_secs(30));
    let sent = |session: &str| -> String {
        let exchanges = test.exchanges.lock().unwrap();
        let own = exchanges.iter().filter(|one| one.session == session);
        own.map(|one| format!("{}\n", one.received)).collect()
    };
    let project = test.root.join("project");
    assert!(
        sent(MAIN).contains(project.to_str().unwrap()),
        "{}",
        sent(MAIN)
    );
    assert!(
        sent("writer").contains("moved HEAD back"),
        "{}",
        sent("writer")
    );
    // The agent's own commit does not keep its work from the branch.
    assert!(!project.join("made").exists());
    let branches = git(
        &project,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/phenix",
        ],
    );
    let branch = branches.trim();
    assert!(
        !branch.contains('\n') && report.contains(branch),
        "{report}"
    );
    assert_eq!(git(&project, &["show", &format!("{branch}:made")]), "hi\n");
    assert!(sent("writer").contains("restored"), "{}", sent("writer"));
    // Nothing of the output stays.
    let logs = fs::read_dir(&test.root).unwrap();
    let logs = logs.filter(|entry| entry.as_ref().unwrap().path().extension().is_some());
    assert_eq!(logs.count(), 0);
}

#[test]
fn commands_and_checks_cannot_open_secrets() {
    let look = "cd \"$(git rev-parse --path-format=absolute --git-common-dir)/..\"; \
                cat .env notes ../private /proc/$PPID/environ; echo; \
                cat plain; touch made 2>&-; echo touch=$?; mv sub moved 2>&-; echo move=$?; \
                cat */deep/key; readlink /proc/self/ns/net";
    let test = Test::with_check("secrets", ("look", look), move |session, input| {
        match (session, input) {
            (MAIN, "go") => Act::Call("shell", json!(look)),
            (MAIN, text) if text.contains("status: 0") => Act::Call(
                "agent-start",
                json!({"name": "writer", "task": "write", "files": "write"}),
            ),
            ("writer", text) if text.starts_with("write") => {
                Act::Call("run-check", json!({"name": "look"}))
            }
            (_, text) => Act::Say(text.into()),
        }
    });
    let project = test.root.join("project");
    fs::create_dir_all(project.join("sub/deep")).unwrap();
    for (name, text) in [
        ("project/sub/deep/key", "HIDDEN"),
        ("project/.env", "HIDDEN"),
        ("project/notes", "HIDDEN"),
        ("private", "HIDDEN"),
        ("project/plain", "readable"),
    ] {
        fs::write(test.root.join(name), text).unwrap();
    }
    test.write("go");
    test.turn();
    test.turn();
    let network = fs::read_link("/proc/self/ns/net").unwrap();
    let exchanges = test.exchanges.lock().unwrap();
    let told = |one: &&Exchange| one.received.contains("Hidden from commands");
    assert!(exchanges.iter().any(|one| told(&one)));
    for (session, open) in [(MAIN, true), ("writer", false)] {
        let own = exchanges.iter().filter(|one| one.session == session);
        let text: String = own.map(|one| one.received.as_str()).collect();
        assert!(!text.contains("HIDDEN"), "{text}");
        assert!(text.contains("readable"), "{text}");
        // Or the next command would find the key.
        assert!(!text.contains("move=0"), "{text}");
        assert_eq!(text.contains("touch=0"), open, "{text}");
        assert_eq!(text.contains(network.to_str().unwrap()), open, "{text}");
    }
    assert!(project.join("made").exists());
    assert_eq!(fs::read_to_string(project.join(".env")).unwrap(), "HIDDEN");
}

#[test]
fn a_command_can_read_the_long_output_of_the_last_one() {
    let test = Test::new("long", |_, input| match input {
        "go" => Act::Call("shell", json!("seq 9000")),
        text if text.contains("bytes left out") => {
            let path = text.rsplit_once("output is in ").unwrap().1;
            let path = path.trim_end_matches(']');
            Act::Call("shell", json!(format!("sed -n 5000p {path}")))
        }
        text => Act::Say(text.into()),
    });
    test.write("go");
    let (_, reply) = test.turn();
    assert!(reply.ends_with("\n5000"), "{reply}");
}

#[test]
fn an_agent_that_only_reads_has_no_shell() {
    let test = Test::new("no-shell", |session, input| match (session, input) {
        (MAIN, "go") => Act::Call(
            "agent-start",
            json!({"name": "reader", "task": "look", "files": "read"}),
        ),
        _ => Act::Say("done".into()),
    });
    test.write("go");
    test.turn();
    test.turn();
    let exchanges = test.exchanges.lock().unwrap();
    let tools = |session: &str| {
        let mut own = exchanges.iter().filter(|one| one.session == session);
        own.find_map(|one| one.context.clone()).unwrap().tools
    };
    assert!(tools(MAIN).contains(&"shell".into()));
    assert!(!tools("reader").contains(&"shell".into()));
}

#[test]
fn a_chat_loads_the_skill_that_the_user_started_and_the_ones_that_it_names() {
    let test = Test::new("skills", |session, text| match (session, text) {
        (MAIN, "/plan a shed") => Act::Call("skill", json!({"name": "plan"})),
        (MAIN, text) if text.starts_with("Call the Skill tool") => {
            Act::Call("skill", json!({"name": "ask"}))
        }
        (MAIN, "Ask one question.") => Act::Call(
            "agent-start",
            json!({"name": "helper", "task": "/plan alone"}),
        ),
        ("helper", "error: only the user can start \"plan\"") => say("refused"),
        ("helper", _) => Act::Call("skill", json!({"name": "plan"})),
        _ => say("done"),
    });
    test.write("/plan a shed");
    test.turn();
    let first = &test.exchanges(MAIN)[0];
    let seen = first.context.as_ref().unwrap();
    assert!(seen.instructions.contains("- ask: Use when unsure"));
    // The task of an agent is not a message of the user.
    test.wait(|| test.exchanges("helper").iter().any(|e| e.sent == "refused"));
    let agent = &test.exchanges("helper")[0];
    let seen = agent.context.as_ref().unwrap();
    assert!(seen.instructions.contains("- ask:") && !seen.instructions.contains("- plan:"));
    let log = fs::read_dir(test.root.join("log")).unwrap();
    let log: String = log
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .collect();
    let uses: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|record: &Value| record["type"] == "skill")
        .collect();
    let named = |index: usize| (&uses[index]["skill"], &uses[index]["named_by_user"]);
    assert_eq!(named(0), (&json!("plan"), &json!(true)));
    assert_eq!(named(1), (&json!("ask"), &json!(false)));
    assert!(
        uses[2]["problem"]
            .as_str()
            .unwrap()
            .contains("only the user")
    );
}
