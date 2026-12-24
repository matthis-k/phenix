use crate::editor::{running, Condition, Editor, Launch};
use crate::picture::Painter;
use base64::Engine;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::{sleep, Instant};

const SIZE: (u32, u32) = (120, 36);
/// Neovim stops handling input for longer than this only when it hangs.
const HANDLED: Duration = Duration::from_secs(10);
const LONGEST_WAIT: f64 = 300.0;

#[derive(Clone)]
pub struct Nvim {
    editor: PathBuf,
    fonts: Arc<Vec<PathBuf>>,
    session: Arc<Mutex<Option<Editor>>>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Open {
    /// Arguments for Neovim: files, or options such as `-c`.
    #[serde(default)]
    arguments: Vec<String>,
    /// Directory to start in. The editor and its agent work on the real files
    /// there. Default: an empty temporary one.
    directory: Option<PathBuf>,
    /// Columns and rows. Default: [120, 36].
    size: Option<(u32, u32)>,
    /// Use the person's own settings, sign-ins and sessions. Default: a fresh,
    /// temporary home without any.
    #[serde(default)]
    personal: bool,
    /// Extra environment variables.
    #[serde(default)]
    environment: BTreeMap<String, String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Attach {
    /// Its `v:servername`. Leave out to list the editors that are running.
    socket: Option<PathBuf>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Press keys in Neovim's notation: `:Phenix auth<CR>`, `<Esc>`, `<C-w>j`, `<Space>e`.
    /// A literal `<` is `<lt>`.
    Keys { keys: String },
    /// Type text exactly as written. A line break presses Enter.
    Type { text: String },
    /// Click a screen position, or text that is on the screen once.
    Click {
        /// [column, row], counted from 0.
        at: Option<(usize, usize)>,
        text: Option<String>,
        button: Option<Button>,
    },
    /// Turn the mouse wheel at a position: [column, row].
    Scroll {
        at: (usize, usize),
        direction: Direction,
        /// Wheel notches. Default: 1.
        times: Option<u8>,
    },
    /// Change the screen size: [columns, rows]. Not in an attached editor.
    Resize { size: (u32, u32) },
    /// Wait until text is on the screen, or until it is gone. Fails if that takes too long.
    WaitFor {
        shown: Option<String>,
        gone: Option<String>,
        /// Default: 10.
        seconds: Option<f64>,
    },
    /// Let time pass. Prefer `wait_for`.
    Wait { ms: u64 },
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

fn failed(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}

/// Text as keys: nothing in it is notation.
fn literal(text: &str) -> String {
    text.replace('<', "<lt>").replace("\r\n", "<CR>").replace('\n', "<CR>")
}

async fn step(editor: &Editor, step: &Step) -> Result<(), String> {
    match step {
        Step::Keys { keys } => editor.keys(keys).await,
        Step::Type { text } => editor.keys(&literal(text)).await,
        Step::Click { at, text, button } => {
            let at = match (at, text) {
                (Some(at), None) => on_screen(editor, *at)?,
                (None, Some(text)) => find(editor, text)?,
                _ => return Err("name either `at` or `text`".into()),
            };
            let button = match button.unwrap_or(Button::Left) {
                Button::Left => "left",
                Button::Middle => "middle",
                Button::Right => "right",
            };
            editor.mouse(button, "press", at).await?;
            editor.mouse(button, "release", at).await
        }
        Step::Scroll { at, direction, times } => {
            let at = on_screen(editor, *at)?;
            let direction = match direction {
                Direction::Up => "up",
                Direction::Down => "down",
                Direction::Left => "left",
                Direction::Right => "right",
            };
            for _ in 0..times.unwrap_or(1) {
                editor.mouse("wheel", direction, at).await?;
            }
            Ok(())
        }
        Step::Resize { size } => {
            if !editor.is_owned() {
                return Err("an attached editor keeps the size its person gave it".into());
            }
            check_size(*size)?;
            editor.resize(*size).await
        }
        Step::WaitFor { shown, gone, seconds } => {
            let (text, wanted) = match (shown, gone) {
                (Some(text), None) => (text, true),
                (None, Some(text)) => (text, false),
                _ => return Err("name either `shown` or `gone`".into()),
            };
            if text.is_empty() {
                return Err("name the text to wait for".into());
            }
            let seconds = seconds.unwrap_or(10.0);
            if !(0.0..=LONGEST_WAIT).contains(&seconds) {
                return Err(format!("wait between 0 and {LONGEST_WAIT} seconds"));
            }
            let deadline = Instant::now() + Duration::from_secs_f64(seconds);
            while editor.screen().find(text).is_empty() == wanted {
                if editor.has_exited() {
                    return Err("Neovim exited".into());
                }
                if Instant::now() >= deadline {
                    let what = if wanted { "did not appear" } else { "is still there" };
                    return Err(format!("`{text}` {what} after {seconds} seconds"));
                }
                sleep(Duration::from_millis(30)).await;
            }
            Ok(())
        }
        Step::Wait { ms } => {
            let time = Duration::from_millis(*ms);
            if time.as_secs_f64() > LONGEST_WAIT {
                return Err(format!("wait at most {LONGEST_WAIT} seconds"));
            }
            sleep(time).await;
            Ok(())
        }
    }
}

fn check_size((width, height): (u32, u32)) -> Result<(), String> {
    if (20..=400).contains(&width) && (5..=200).contains(&height) {
        Ok(())
    } else {
        Err("the size is [columns, rows], from [20, 5] to [400, 200]".into())
    }
}

fn on_screen(editor: &Editor, at: (usize, usize)) -> Result<(usize, usize), String> {
    let screen = editor.screen();
    if at.0 < screen.width && at.1 < screen.height {
        Ok(at)
    } else {
        Err(format!(
            "[{}, {}] is outside the {}x{} screen",
            at.0, at.1, screen.width, screen.height
        ))
    }
}

fn find(editor: &Editor, text: &str) -> Result<(usize, usize), String> {
    match editor.screen().find(text)[..] {
        [at] => Ok(at),
        [] => Err(format!("`{text}` is not on the screen")),
        ref many => Err(format!("`{text}` is on the screen {} times: {many:?}", many.len())),
    }
}

#[tool_router]
impl Nvim {
    pub fn new(editor: PathBuf, fonts: Vec<PathBuf>) -> Self {
        Self {
            editor,
            fonts: Arc::new(fonts),
            session: Arc::default(),
        }
    }

    async fn begin(&self, open: Open) -> Result<Editor, String> {
        let size = open.size.unwrap_or(SIZE);
        check_size(size)?;
        Editor::start(&Launch {
            editor: self.editor.clone(),
            arguments: open.arguments,
            directory: open.directory,
            personal: open.personal,
            environment: open.environment,
            size,
        })
        .await
    }

    /// The screen, and what Neovim is doing. Text first, so that it reads like a terminal.
    async fn view(&self, editor: &Editor, picture: bool) -> Result<Vec<ContentBlock>, String> {
        let condition = editor.settle(HANDLED).await;
        let screen = editor.screen();
        let state = json!({
            "mode": screen.mode,
            "cursor": screen.cursor,
            "size": (screen.width, screen.height),
            "doing": match condition {
                Condition::Idle => "idle",
                Condition::AwaitsKey => "waiting for a key",
                Condition::Busy => "busy",
            },
        });
        let mut content = vec![ContentBlock::text(screen.text()), ContentBlock::text(state.to_string())];
        if picture {
            let png = Painter::new(&self.fonts)?.paint(&screen)?;
            let data = base64::engine::general_purpose::STANDARD.encode(png);
            content.push(ContentBlock::image(data, "image/png"));
        }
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
        match self.begin(open).await {
            Ok(editor) => self.answer(slot.insert(editor), None, false).await,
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
            Ok(editor) => self.answer(slot.insert(editor), None, false).await,
            Err(e) => failed(e),
        }
    }

    #[tool(
        description = "Use Neovim like a person: press keys, type, click, scroll, wait. After each step it waits until Neovim handled the input and stopped drawing. Returns the screen as text and the state. Starts an isolated editor if none is open."
    )]
    pub async fn act(&self, Parameters(act): Parameters<Act>) -> CallToolResult {
        let mut slot = self.session.lock().await;
        if slot.is_none() {
            match self.begin(Open::default()).await {
                Ok(editor) => *slot = Some(editor),
                Err(e) => return failed(e),
            }
        }
        let Some(editor) = slot.as_ref() else {
            return failed("no session");
        };
        let mut problem = None;
        for (index, wanted) in act.steps.iter().enumerate() {
            let result = step(editor, wanted).await;
            if editor.has_exited() {
                break;
            }
            if let Err(e) = result {
                problem = Some(format!("step {}: {e}", index + 1));
                break;
            }
            editor.settle(HANDLED).await;
        }
        let gone = editor.has_exited();
        let answer = self.answer(editor, problem, act.picture).await;
        if gone {
            if let Some(editor) = slot.take() {
                editor.close().await;
            }
            return CallToolResult::success(vec![ContentBlock::text("Neovim exited. The session is over.")]);
        }
        answer
    }

    async fn answer(&self, editor: &Editor, problem: Option<String>, picture: bool) -> CallToolResult {
        let content = match self.view(editor, picture).await {
            Ok(content) => content,
            Err(e) => return failed(e),
        };
        match problem {
            None => CallToolResult::success(content),
            Some(problem) => CallToolResult::error([vec![ContentBlock::text(problem)], content].concat()),
        }
    }

    #[tool(
        description = "A picture of the screen with colors, borders and icons, and its text. Colors are the only sign of what is selected in most lists."
    )]
    pub async fn look(&self) -> CallToolResult {
        let slot = self.session.lock().await;
        match slot.as_ref() {
            Some(editor) => self.answer(editor, None, true).await,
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
        match editor.lua(code).await {
            Ok(answer) => CallToolResult::success(vec![ContentBlock::text(answer)]),
            Err(e) => failed(e),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_is_never_notation() {
        assert_eq!(literal("a <CR> b\r\nc\n"), "a <lt>CR> b<CR>c<CR>");
    }
}
