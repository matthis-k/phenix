use crate::chain::{run, see, Shot, Step, View, TEXT};
use crate::editor::{running, Activity, Editor, Open, HANDLED};
use crate::saved::Saved;
use crate::scenario::play;
use base64::Engine;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct Nvim {
    editor: PathBuf,
    fonts: Arc<Vec<PathBuf>>,
    session: Arc<Mutex<Option<Editor>>>,
    saved: Arc<Mutex<Saved>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Attach {
    /// Its `v:servername`. Leave out to list the editors that are running.
    socket: Option<PathBuf>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Act {
    /// Run in order. Stops at the first one that fails.
    steps: Vec<Step>,
    /// Also return a picture of the result.
    #[serde(default)]
    picture: bool,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    /// Windows and floats: title, position, buffer, file type, size.
    Windows,
    /// Notifications, including those no longer shown, and `:messages`.
    Messages,
    /// Described mappings that work in the current buffer and mode.
    Keys,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Inspect {
    topic: Topic,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lua {
    /// A chunk with the whole `vim` API. Use `return` to get values back.
    code: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Play {
    /// The scenario file.
    file: PathBuf,
}

fn failed(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}

#[tool_router]
impl Nvim {
    pub fn new(editor: PathBuf, fonts: Vec<PathBuf>) -> Self {
        Self {
            editor,
            fonts: Arc::new(fonts),
            session: Arc::default(),
            saved: Arc::default(),
        }
    }

    /// What the agent gets of a shot.
    async fn blocks(&self, shot: Shot) -> Result<Vec<ContentBlock>, String> {
        if let (true, Some(png)) = (shot.save, &shot.png) {
            return Ok(vec![ContentBlock::text(self.saved.lock().await.add(png)?)]);
        }
        let picture = shot.png.map(|png| {
            let data = base64::engine::general_purpose::STANDARD.encode(png);
            ContentBlock::image(data, "image/png")
        });
        Ok([ContentBlock::text(shot.text)].into_iter().chain(picture).collect())
    }

    /// The screen, and what Neovim is doing. Text first, so that it reads like a terminal.
    async fn view(&self, editor: &Editor, view: &View) -> Result<Vec<ContentBlock>, String> {
        let activity = editor.settle(HANDLED).await;
        let mut content = self.blocks(see(editor, view, &self.fonts).await?).await?;
        if view.save {
            return Ok(content);
        }
        let screen = editor.screen();
        let state = json!({
            "mode": screen.mode,
            "cursor": screen.cursor,
            "size": (screen.width, screen.height),
            "doing": match activity {
                Activity::Idle => "idle",
                Activity::AwaitsKey => "waiting for a key",
                Activity::Busy => "busy",
            },
        });
        content.insert(1, ContentBlock::text(state.to_string()));
        Ok(content)
    }

    #[tool(
        description = "Start a fresh Neovim, ending any earlier session. It runs isolated with a temporary home, so no sign-in or setting of the person is there unless `personal` is set. Returns the screen."
    )]
    pub async fn open(&self, Parameters(open): Parameters<Open>) -> CallToolResult {
        let mut slot = self.session.lock().await;
        if let Some(editor) = slot.take() {
            editor.close().await;
        }
        match Editor::start(&self.editor, &open).await {
            Ok(editor) => self.answer(slot.insert(editor), None, &TEXT).await,
            Err(e) => failed(e),
        }
    }

    #[tool(
        description = "Join a Neovim the person has open. They see everything you do, and it changes their real files and sessions: do it only when they asked for it. Without `socket`, lists the running editors. Closing leaves their editor running."
    )]
    pub async fn attach(&self, Parameters(attach): Parameters<Attach>) -> CallToolResult {
        let Some(socket) = attach.socket else {
            return CallToolResult::success(vec![ContentBlock::text(
                json!({"running": running().await}).to_string(),
            )]);
        };
        let mut slot = self.session.lock().await;
        if let Some(editor) = slot.take() {
            editor.close().await;
        }
        match Editor::attach(&socket).await {
            Ok(editor) => self.answer(slot.insert(editor), None, &TEXT).await,
            Err(e) => failed(e),
        }
    }

    #[tool(
        description = "Use Neovim like a person: press keys, type, click, scroll, wait for or expect something. Put the whole chain into one call, with `look` steps where the screen in between matters. After each step it waits until Neovim handled the input and stopped drawing. Returns the final screen as text and the state, then the looks. Starts an isolated editor if none is open."
    )]
    pub async fn act(&self, Parameters(act): Parameters<Act>) -> CallToolResult {
        let mut slot = self.session.lock().await;
        if slot.is_none() {
            match Editor::start(&self.editor, &Open::default()).await {
                Ok(editor) => *slot = Some(editor),
                Err(e) => return failed(e),
            }
        }
        let Some(editor) = slot.as_ref() else {
            return failed("no session");
        };
        let outcome = run(editor, &act.steps, &self.fonts).await;
        let step = outcome.done + 1;
        let problem = outcome.problem.map(|e| format!("step {step}: {e}"));
        let mut looks = vec![];
        for (index, shot) in outcome.looks {
            looks.push(ContentBlock::text(format!("Step {}:", index + 1)));
            match self.blocks(shot).await {
                Ok(content) => looks.extend(content),
                Err(e) => looks.push(ContentBlock::text(e)),
            }
        }
        if editor.has_exited() {
            if let Some(editor) = slot.take() {
                editor.close().await;
            }
            looks.insert(0, ContentBlock::text("The session is over."));
            return match problem {
                None => CallToolResult::success(looks),
                Some(problem) => CallToolResult::error([vec![ContentBlock::text(problem)], looks].concat()),
            };
        }
        let view = View {
            text_only: !act.picture,
            ..TEXT
        };
        let mut answer = self.answer(editor, problem, &view).await;
        answer.content.extend(looks);
        answer
    }

    async fn answer(&self, editor: &Editor, problem: Option<String>, view: &View) -> CallToolResult {
        let content = match self.view(editor, view).await {
            Ok(content) => content,
            Err(e) => return failed(e),
        };
        match problem {
            None => CallToolResult::success(content),
            Some(problem) => CallToolResult::error([vec![ContentBlock::text(problem)], content].concat()),
        }
    }

    #[tool(
        description = "A picture of the screen, or of one window, with colors, borders and icons, and its text. Colors are the only sign of what is selected in most lists. If the person wants to see it and you do not need to, set `save`: it saves the picture and returns only its path and size, so that you can attach or publish the file without reading it. The file is deleted when this server ends."
    )]
    pub async fn look(&self, Parameters(view): Parameters<View>) -> CallToolResult {
        let slot = self.session.lock().await;
        match slot.as_ref() {
            Some(editor) => self.answer(editor, None, &view).await,
            None => failed("Neovim is not running; use `open` or `act`"),
        }
    }

    #[tool(description = "Read what the screen does not tell: windows, past notifications, or available keys.")]
    pub async fn inspect(&self, Parameters(inspect): Parameters<Inspect>) -> CallToolResult {
        let slot = self.session.lock().await;
        let Some(editor) = slot.as_ref() else {
            return failed("Neovim is not running; use `open` or `act`");
        };
        let code = match inspect.topic {
            Topic::Windows => include_str!("lua/windows.lua"),
            Topic::Messages => include_str!("lua/messages.lua"),
            Topic::Keys => include_str!("lua/keys.lua"),
        };
        match editor.lua(code, vec![]).await {
            Ok(answer) => CallToolResult::success(vec![ContentBlock::text(answer)]),
            Err(e) => failed(e),
        }
    }

    #[tool(
        description = "Run Lua inside Neovim and get back what it returns, as JSON where possible, one value per line. Use it to set something up or to read state; use `act` to test what a person experiences. It has five seconds; `look` shows its effect."
    )]
    pub async fn lua(&self, Parameters(lua): Parameters<Lua>) -> CallToolResult {
        let slot = self.session.lock().await;
        let Some(editor) = slot.as_ref() else {
            return failed("Neovim is not running; use `open` or `act`");
        };
        match editor.run(&lua.code).await {
            Ok(answer) => CallToolResult::success(vec![ContentBlock::text(answer)]),
            Err(e) => failed(e),
        }
    }

    #[tool(
        description = "Play a scenario file in an editor of its own, as CI does. The session stays as it is. Returns what its `look` steps saw, and the last screen if it fails. To keep a finding as a test, write such a file; docs/mcp.md of the editor explains the format."
    )]
    pub async fn play(&self, Parameters(which): Parameters<Play>) -> CallToolResult {
        let report = match play(&self.editor, &which.file, &self.fonts, true).await {
            Ok(report) => report,
            Err(e) => return failed(e),
        };
        let mut content = vec![ContentBlock::text(report.summary())];
        for (line, shot) in report.looks {
            content.push(ContentBlock::text(format!("Line {line}:")));
            match self.blocks(shot).await {
                Ok(blocks) => content.extend(blocks),
                Err(e) => content.push(ContentBlock::text(e)),
            }
        }
        let Some(failure) = report.failure else {
            return CallToolResult::success(content);
        };
        if let Some(screen) = failure.screen {
            content.extend(self.blocks(screen).await.unwrap_or_default());
        }
        CallToolResult::error(content)
    }

    #[tool(description = "End the session: quit an editor started here without saving, or leave an attached one.")]
    pub async fn close(&self) -> CallToolResult {
        self.end().await;
        CallToolResult::success(vec![ContentBlock::text("Closed.")])
    }

    pub async fn end(&self) {
        if let Some(editor) = self.session.lock().await.take() {
            editor.close().await;
        }
    }
}

#[tool_handler(
    name = "phenix-nvim",
    instructions = "Use Phenix Neovim like a person and see what they would see. Work with `act` and `look`; `inspect` tells what the screen does not. Input and drawing go through Neovim's UI protocol, so a terminal's own key handling, fonts and inline images are not covered."
)]
impl ServerHandler for Nvim {}
