use crate::app::{replay, App, Launch, Step};
use base64::Engine;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

/// Commands that change nothing. They are left out of a saved scenario.
const OBSERVE: [&str; 4] = ["state", "tools", "controls", "screenshot"];
/// Enough to see a gesture develop without flooding the conversation.
const MAX_IMAGES: usize = 6;

struct Session {
    app: App,
    /// Everything that worked since the application started, in order.
    steps: Vec<Step>,
    window: Option<(u32, u32)>,
}

#[derive(Clone)]
pub struct Canvas {
    launch: Launch,
    scenarios: PathBuf,
    session: Arc<Mutex<Option<Session>>>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Open {
    /// Notebook to start from. It is copied, never changed. Default: an empty one.
    copy_of: Option<PathBuf>,
    /// Logical window size, such as [1280, 800].
    window: Option<(u32, u32)>,
    /// Show the window on this computer so the person can watch.
    #[serde(default)]
    visible: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct Act {
    /// Commands to run in order. Stops at the first one that fails.
    steps: Vec<Step>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    /// Active tool, objects, history, view, page and interaction.
    State,
    /// Tool ids for the `tool` command.
    Tools,
    /// Named, visible interface controls with their area, for `click`.
    Controls,
}

#[derive(Deserialize, JsonSchema)]
pub struct Inspect {
    topic: Topic,
}

#[derive(Deserialize, JsonSchema)]
pub struct Save {
    /// Lowercase words joined by hyphens. Becomes the file name.
    name: String,
    /// What a person would notice if this broke.
    description: String,
    /// What must hold at the end, in `expect` form: {"objects.count": 1}.
    /// Optional when the session already contains `expect` steps.
    expect: Option<Step>,
    /// Replace an existing scenario of this name.
    #[serde(default)]
    replace: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct Replay {
    /// Scenario name, without `.json`.
    name: String,
}

fn failed(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}
fn text(value: &Value) -> ContentBlock {
    ContentBlock::text(value.to_string())
}

pub fn scenario_name(name: &str) -> Result<&str, String> {
    let ok = !name.is_empty()
        && name.len() <= 80
        && name
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()));
    if ok {
        Ok(name)
    } else {
        Err(format!("`{name}` is not a scenario name; use for example pen-hover"))
    }
}

/// The scenario a session amounts to.
pub fn scenario(
    name: &str,
    description: &str,
    window: Option<(u32, u32)>,
    steps: &[Step],
    expect: Option<Step>,
    directory: &Path,
) -> Result<Value, String> {
    let mut steps = steps.to_vec();
    for step in &mut steps {
        // A path on this computer would break the scenario everywhere else.
        if let Some(source) = step.get("copy_of").and_then(Value::as_str) {
            let relative = Path::new(source).strip_prefix(directory).map_err(|_| {
                format!(
                    "the session starts from {source}; put that notebook into {} first",
                    directory.display()
                )
            })?;
            step.insert("copy_of".into(), json!(relative));
        }
        step.remove("frames");
    }
    if let Some(state) = expect {
        steps.push(
            json!({"do": "expect", "state": state})
                .as_object()
                .cloned()
                .unwrap_or_default(),
        );
    }
    if !steps.iter().any(|step| step.get("do") == Some(&json!("expect"))) {
        return Err("a scenario needs an expectation, or it cannot fail; pass `expect`".into());
    }
    let mut result = json!({"version": 1, "name": name, "description": description, "steps": steps});
    if let Some((width, height)) = window {
        result["window"] = json!([width, height]);
    }
    Ok(result)
}

/// One step per line, so that a review shows which step changed.
pub fn pretty(scenario: &Value) -> String {
    let mut lines = vec![];
    for key in ["version", "name", "description", "window"] {
        if let Some(value) = scenario.get(key) {
            lines.push(format!("  \"{key}\": {value},"));
        }
    }
    let steps: Vec<String> = scenario["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|step| format!("    {step}"))
        .collect();
    format!(
        "{{\n{}\n  \"steps\": [\n{}\n  ]\n}}\n",
        lines.join("\n"),
        steps.join(",\n")
    )
}

#[tool_router]
impl Canvas {
    pub fn new(launch: Launch, scenarios: PathBuf) -> Self {
        Self {
            launch,
            scenarios,
            session: Arc::default(),
        }
    }

    async fn begin(&self, visible: bool, window: Option<(u32, u32)>) -> Result<Session, String> {
        let launch = Launch {
            visible,
            window,
            ..self.launch.clone()
        };
        Ok(Session {
            app: App::start(&launch).await?,
            steps: vec![],
            window,
        })
    }

    #[tool(
        description = "Start Canvas with an empty or copied notebook, ending any earlier session. Other tools start an empty offscreen session by themselves."
    )]
    async fn open(&self, Parameters(open): Parameters<Open>) -> CallToolResult {
        let mut slot = self.session.lock().await;
        *slot = None;
        let mut session = match self.begin(open.visible, open.window).await {
            Ok(session) => session,
            Err(e) => return failed(e),
        };
        if let Some(source) = open.copy_of {
            let source = match source.canonicalize() {
                Ok(source) => source,
                Err(e) => return failed(format!("{}: {e}", source.display())),
            };
            let step = json!({"do": "open", "copy_of": source})
                .as_object()
                .cloned()
                .unwrap_or_default();
            match session.app.run(&step).await {
                Ok(Ok(_)) => session.steps.push(step),
                Ok(Err(e)) | Err(e) => return failed(e),
            }
        }
        *slot = Some(session);
        CallToolResult::success(vec![ContentBlock::text("Canvas is running.")])
    }

    #[tool(
        description = "Use Canvas like a person: input goes through the real window. Coordinates are window pixels, as in `look`. Each step is an object with `do`:
- tool {tool}; parameter {tool, key, value}
- pen {points: [[x,y] or [x,y,pressure], ...], pressure, tilt: [x,y], button: \"barrel\", hover: true}
- mouse {points, button: left|middle|right, hover, modifiers: [\"Ctrl\"]}
- touch {fingers: [[[x,y], ...], ...]}; one point per finger is a tap
- key {key: \"Ctrl+Z\", press: tap|down|up}; type {text}
- click {control: \"undoButton\"} or {at: [x,y]}, with: mouse|pen|touch
- expect {state: {\"objects.count\": 1, \"view.scale\": {\"at_least\": 1.5}}}; also at_most, near with within, not, contains
- wait {ms}
Gestures also take duration_ms, hold_ms, samples and frames: N, which returns N images of the gesture developing. Any step may have a `note`. The app waits until it is idle after each step."
    )]
    async fn act(&self, Parameters(act): Parameters<Act>) -> CallToolResult {
        let mut slot = self.session.lock().await;
        if slot.is_none() {
            match self.begin(false, None).await {
                Ok(session) => *slot = Some(session),
                Err(e) => return failed(e),
            }
        }
        let Some(session) = slot.as_mut() else {
            return failed("no session");
        };
        let mut content = vec![];
        let mut problem = None;
        for (index, step) in act.steps.iter().enumerate() {
            let command = step.get("do").and_then(Value::as_str).unwrap_or_default();
            if command == "open" {
                problem = Some(format!("step {}: use the `open` tool", index + 1));
                break;
            }
            match session.app.run(step).await {
                Err(e) => {
                    *slot = None;
                    return failed(format!("step {}: {e}. The session is over.", index + 1));
                }
                Ok(Err(e)) => {
                    problem = Some(format!("step {} ({command}) failed: {e}", index + 1));
                    break;
                }
                Ok(Ok(answer)) => {
                    let shots = answer
                        .get("frames")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    for shot in shots
                        .iter()
                        .chain(answer.contains_key("file").then_some(&Value::Object(answer.clone())))
                    {
                        if content.len() < MAX_IMAGES {
                            match session.app.image(shot) {
                                Ok(bytes) => content.push(png(&bytes)),
                                Err(e) => return failed(e),
                            }
                        }
                    }
                    if !OBSERVE.contains(&command) {
                        session.steps.push(step.clone());
                    }
                }
            }
        }
        let state = session.app.run(&command("state")).await;
        let state = match state {
            Ok(Ok(mut answer)) => answer.remove("state").unwrap_or_default(),
            Ok(Err(e)) => return failed(e),
            Err(e) => {
                *slot = None;
                return failed(format!("{e}. The session is over."));
            }
        };
        content.insert(0, text(&json!({"problem": problem, "state": state})));
        if problem.is_some() {
            CallToolResult::error(content)
        } else {
            CallToolResult::success(content)
        }
    }

    #[tool(description = "A picture of the Canvas window as it is now.")]
    async fn look(&self) -> CallToolResult {
        let mut slot = self.session.lock().await;
        let Some(session) = slot.as_mut() else {
            return failed("Canvas is not running; use `open` or `act`");
        };
        match session.app.run(&command("screenshot")).await {
            Ok(Ok(shot)) => match session.app.image(&Value::Object(shot)) {
                Ok(bytes) => CallToolResult::success(vec![png(&bytes)]),
                Err(e) => failed(e),
            },
            Ok(Err(e)) => failed(e),
            Err(e) => {
                *slot = None;
                failed(e)
            }
        }
    }

    #[tool(description = "Read the document state, the available tools, or the visible interface controls.")]
    async fn inspect(&self, Parameters(inspect): Parameters<Inspect>) -> CallToolResult {
        let mut slot = self.session.lock().await;
        let Some(session) = slot.as_mut() else {
            return failed("Canvas is not running; use `open` or `act`");
        };
        let topic = match inspect.topic {
            Topic::State => "state",
            Topic::Tools => "tools",
            Topic::Controls => "controls",
        };
        match session.app.run(&command(topic)).await {
            Ok(Ok(answer)) => CallToolResult::success(vec![text(&Value::Object(answer))]),
            Ok(Err(e)) => failed(e),
            Err(e) => {
                *slot = None;
                failed(e)
            }
        }
    }

    #[tool(
        description = "Turn this session into a test: write its successful steps and what must hold to a scenario file. It is saved only after two fresh runs reproduce it. Tell the person what it checks; they decide whether that is right."
    )]
    async fn save_scenario(&self, Parameters(save): Parameters<Save>) -> CallToolResult {
        let slot = self.session.lock().await;
        let Some(session) = slot.as_ref() else {
            return failed("there is no session to save");
        };
        match self.save(session, save).await {
            Ok(message) => CallToolResult::success(vec![ContentBlock::text(message)]),
            Err(e) => failed(e),
        }
    }

    async fn save(&self, session: &Session, save: Save) -> Result<String, String> {
        let name = scenario_name(&save.name)?;
        let directory = self
            .scenarios
            .canonicalize()
            .map_err(|e| format!("{}: {e}", self.scenarios.display()))?;
        let target = directory.join(format!("{name}.json"));
        if target.exists() && !save.replace {
            return Err(format!("{} exists; pass `replace` to change it", target.display()));
        }
        let content = pretty(&scenario(
            name,
            &save.description,
            session.window,
            &session.steps,
            save.expect,
            &directory,
        )?);
        // Next to the target, so that relative notebooks resolve while it is checked.
        let draft = tempfile::Builder::new()
            .prefix(".draft-")
            .suffix(".json")
            .tempfile_in(&directory)
            .map_err(|e| format!("{}: {e}", directory.display()))?;
        std::fs::write(draft.path(), &content).map_err(|e| e.to_string())?;
        let mut log = String::new();
        for _ in 0..2 {
            log = replay(&self.launch, draft.path())
                .await?
                .map_err(|log| format!("not saved, a fresh run did not reproduce it:\n{log}"))?;
        }
        draft.persist(&target).map_err(|e| e.to_string())?;
        Ok(format!("Saved {}\n{log}", target.display()))
    }

    #[tool(description = "Run a saved scenario in a fresh Canvas, the way CI does.")]
    async fn replay_scenario(&self, Parameters(which): Parameters<Replay>) -> CallToolResult {
        let name = match scenario_name(&which.name) {
            Ok(name) => name,
            Err(e) => return failed(e),
        };
        match replay(&self.launch, &self.scenarios.join(format!("{name}.json"))).await {
            Ok(Ok(log)) => CallToolResult::success(vec![ContentBlock::text(log)]),
            Ok(Err(log)) | Err(log) => failed(log),
        }
    }
}

fn png(bytes: &[u8]) -> ContentBlock {
    ContentBlock::image(base64::engine::general_purpose::STANDARD.encode(bytes), "image/png")
}
fn command(name: &str) -> Step {
    Step::from_iter([("do".to_owned(), json!(name))])
}

#[tool_handler(
    name = "phenix-canvas",
    instructions = "Use, inspect and test a disposable Phenix Canvas. Work with `act` and `look`, check with `expect` steps, and keep a finding with `save_scenario`. Offscreen rendering cannot judge pen feel, latency or GPU output."
)]
impl ServerHandler for Canvas {}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(value: Value) -> Vec<Step> {
        serde_json::from_value(value).unwrap()
    }

    /// A late answer must never be taken for the answer to the next command.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_application_lost_after_the_last_step_ends_the_session() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let app = directory.path().join("app");
        let script = r#"#!/bin/sh
echo '{"ready":true,"protocol":1}'
read -r step && echo '{"ok":true}'
read -r state
"#;
        std::fs::write(&app, script).unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        let launch = Launch {
            app,
            visible: false,
            window: None,
        };
        let canvas = Canvas::new(launch, directory.path().into());
        let steps = steps(json!([{"do": "wait"}]));
        let result = canvas.act(Parameters(Act { steps })).await;
        assert_eq!(result.is_error, Some(true));
        assert!(canvas.session.lock().await.is_none());
    }

    #[test]
    fn a_scenario_needs_something_that_can_fail() {
        let drawn = steps(json!([{"do": "pen", "points": [[1, 1]]}]));
        assert!(scenario("a", "", None, &drawn, None, Path::new("/s")).is_err());
        let checked = steps(json!([{"do": "expect", "state": {"error": ""}}]));
        assert!(scenario("a", "", None, &checked, None, Path::new("/s")).is_ok());
    }

    #[test]
    fn a_scenario_names_only_notebooks_beside_it() {
        let expect = steps(json!([{"error": ""}])).pop();
        let from = |path: &str| {
            let opened = steps(json!([{"do": "open", "copy_of": path}]));
            scenario("a", "", None, &opened, expect.clone(), Path::new("/s"))
        };
        assert_eq!(
            from("/s/books/a.canvas").unwrap()["steps"][0]["copy_of"],
            "books/a.canvas"
        );
        assert!(from("/home/me/a.canvas").is_err());
    }

    #[test]
    fn a_written_scenario_reads_back_unchanged() {
        let checked =
            steps(json!([{"do": "wait", "note": "a \"quoted\" note\n"}, {"do": "expect", "state": {"error": ""}}]));
        let value = scenario("a", "Ünicode", Some((900, 700)), &checked, None, Path::new("/s")).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&pretty(&value)).unwrap(), value);
    }

    #[test]
    fn scenario_names_are_file_names() {
        for good in ["pen", "pen-hover-2"] {
            assert!(scenario_name(good).is_ok());
        }
        for bad in ["", "..", "../a", "a/b", "A", "a--b", "-a", "a.json"] {
            assert!(scenario_name(bad).is_err(), "{bad}");
        }
    }
}
