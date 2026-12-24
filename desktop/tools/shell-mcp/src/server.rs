use crate::input::{chords, text, Button};
use crate::saved::Saved;
use crate::session::{last_lines, Launch, Programs, Session};
use crate::tree::{find, outline, shows, Area, Element};
use base64::Engine;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::{sleep, Instant};
use wayland_client::protocol::wl_pointer::Axis;

const SIZE: (u32, u32) = (1920, 1080);
const LONGEST_WAIT: f64 = 300.0;
const LOG_LINES: usize = 100;

#[derive(Clone)]
pub struct Desktop {
    programs: Programs,
    session: Arc<Mutex<Option<Session>>>,
    saved: Arc<Mutex<Saved>>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Open {
    /// Width and height in pixels. Default: [1920, 1080].
    size: Option<(u32, u32)>,
    /// The `desktop` directory of a checkout, to run its shell instead of the
    /// packaged one. The shell reloads when a file in it changes.
    source: Option<PathBuf>,
    /// Other files the shell may read. Homes and /tmp are hidden otherwise.
    #[serde(default)]
    readable: Vec<PathBuf>,
    /// Extra environment variables.
    #[serde(default)]
    environment: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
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

impl From<MouseButton> for Button {
    fn from(button: MouseButton) -> Self {
        match button {
            MouseButton::Left => Self::Left,
            MouseButton::Middle => Self::Middle,
            MouseButton::Right => Self::Right,
        }
    }
}

pub fn wheel(direction: Direction, times: Option<u8>) -> (Axis, i32) {
    let times = i32::from(times.unwrap_or(1));
    match direction {
        Direction::Up => (Axis::VerticalScroll, -times),
        Direction::Down => (Axis::VerticalScroll, times),
        Direction::Left => (Axis::HorizontalScroll, -times),
        Direction::Right => (Axis::HorizontalScroll, times),
    }
}

/// A place on the screen: `at`, or the middle of the element called `name`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// [x, y] in pixels.
    at: Option<(i32, i32)>,
    /// The name of an element, or a part of it if none has the whole name.
    name: Option<String>,
    /// With `name`: only elements of this role, such as `push button`.
    role: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Press keys: `Escape`, `ctrl+a`, `Down Down Enter`. They go to the window
    /// that has the keyboard, often none until you click one.
    Keys { keys: String },
    /// Type text exactly as written. A line break presses Enter.
    Type { text: String },
    /// Click a place.
    Click { on: Place, button: Option<MouseButton> },
    /// Rest the mouse on a place, for example for its tooltip.
    Hover { on: Place },
    /// Hold the left button from one place to another.
    Drag { from: Place, to: Place },
    /// Turn the mouse wheel on a place.
    Scroll {
        on: Place,
        direction: Direction,
        /// Wheel notches. Default: 1.
        times: Option<u8>,
    },
    /// Wait until text is in an element, or until it is gone. Fails if that takes too long.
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

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// Save the picture to a file and return only its path and size. For when the
    /// person wants to see it and you do not need to.
    #[serde(default)]
    pub save: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Run {
    /// A command line for `sh`.
    command: String,
    /// Return after this time even if the command still runs, which it keeps
    /// doing. Default: 10.
    seconds: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Log {
    /// Only lines that contain this.
    containing: Option<String>,
    /// How many of the last lines. Default: 100.
    lines: Option<usize>,
}

pub fn image(png: &[u8]) -> ContentBlock {
    let data = base64::engine::general_purpose::STANDARD.encode(png);
    ContentBlock::image(data, "image/png")
}

pub fn failed(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}

fn duration(seconds: Option<f64>) -> Result<Duration, String> {
    let seconds = seconds.unwrap_or(10.0);
    if (0.0..=LONGEST_WAIT).contains(&seconds) {
        Ok(Duration::from_secs_f64(seconds))
    } else {
        Err(format!("wait between 0 and {LONGEST_WAIT} seconds"))
    }
}

fn on_screen((x, y): (i32, i32), size: (u32, u32)) -> Result<(u32, u32), String> {
    match (u32::try_from(x), u32::try_from(y)) {
        (Ok(x), Ok(y)) if x < size.0 && y < size.1 => Ok((x, y)),
        _ => Err(format!("[{x}, {y}] is outside the {}x{} screen", size.0, size.1)),
    }
}

/// The one element with this name, as a place on the screen.
fn locate(windows: &[Element], name: &str, role: Option<&str>, size: (u32, u32)) -> Result<(u32, u32), String> {
    let found = find(windows, name, role);
    let area = match found[..] {
        [] => return Err(format!("nothing on the screen is called `{name}`")),
        [element] => element.area,
        ref many => {
            return Err(format!(
                "{} elements are called `{name}`; use `role` or `at`:\n{}",
                many.len(),
                many.iter().map(|element| element.line()).collect::<Vec<_>>().join("\n")
            ))
        }
    };
    let area: Area = area.ok_or_else(|| format!("the position of `{name}` is unknown; use `at`"))?;
    on_screen(area.center(), size).map_err(|e| format!("`{name}` is not visible: {e}"))
}

async fn place(session: &Session, place: &Place) -> Result<(u32, u32), String> {
    match (place.at, &place.name) {
        (Some(at), None) => on_screen(at, session.size),
        (None, Some(name)) => {
            let windows = session.windows().await?;
            locate(&windows, name, place.role.as_deref(), session.size)
        }
        _ => Err("name either `at` or `name`".into()),
    }
}

async fn step(session: &mut Session, step: &Step) -> Result<(), String> {
    match step {
        Step::Keys { keys } => session.input().await.press(&chords(keys)?),
        Step::Type { text: typed } => session.input().await.press(&text(typed)?),
        Step::Click { on, button } => {
            let at = place(session, on).await?;
            let button = button.map_or(Button::Left, Button::from);
            session.input().await.click(at, button)
        }
        Step::Hover { on } => {
            let at = place(session, on).await?;
            session.input().await.move_to(at)
        }
        Step::Drag { from, to } => {
            let (from, to) = (place(session, from).await?, place(session, to).await?);
            session.input().await.drag(from, to)
        }
        Step::Scroll { on, direction, times } => {
            let at = place(session, on).await?;
            let (axis, notches) = wheel(*direction, *times);
            session.input().await.scroll(at, axis, notches)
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
            let limit = duration(*seconds)?;
            let deadline = Instant::now() + limit;
            while shows(&session.windows().await?, text) != wanted {
                if let Some(ending) = session.ended() {
                    return Err(ending);
                }
                if Instant::now() >= deadline {
                    let what = if wanted { "did not appear" } else { "is still there" };
                    return Err(format!("`{text}` {what} after {} seconds", limit.as_secs_f64()));
                }
                sleep(Duration::from_millis(50)).await;
            }
            Ok(())
        }
        Step::Wait { ms } => {
            sleep(duration(Some(*ms as f64 / 1000.0))?).await;
            Ok(())
        }
    }
}

#[tool_router]
impl Desktop {
    pub fn new(programs: Programs) -> Self {
        Self {
            programs,
            session: Arc::default(),
            saved: Arc::default(),
        }
    }

    async fn begin(&self, open: Open) -> Result<Session, String> {
        let size = open.size.unwrap_or(SIZE);
        if !(320..=7680).contains(&size.0) || !(240..=4320).contains(&size.1) {
            return Err("the size is [width, height], from [320, 240] to [7680, 4320]".into());
        }
        let launch = Launch {
            size,
            source: open.source,
            readable: open.readable,
            environment: open.environment,
        };
        Session::start(&self.programs, &launch).await
    }

    async fn answer(session: &Session, problem: Option<String>, picture: bool) -> CallToolResult {
        let mut content: Vec<ContentBlock> = problem.iter().map(ContentBlock::text).collect();
        match session.windows().await {
            Ok(windows) => content.push(ContentBlock::text(outline(&windows))),
            Err(e) => return failed(e),
        }
        if picture {
            match session.picture().await {
                Ok(png) => content.push(image(&png)),
                Err(e) => return failed(e),
            }
        }
        match problem {
            None => CallToolResult::success(content),
            Some(_) => CallToolResult::error(content),
        }
    }

    #[tool(
        description = "Start a fresh desktop shell on a screen nobody sees, ending any earlier session. It runs in a sandbox with an empty home and without network, sound, power or Bluetooth services, so nothing you click changes this computer. Returns what is on the screen."
    )]
    pub async fn open(&self, Parameters(open): Parameters<Open>) -> CallToolResult {
        let mut slot = self.session.lock().await;
        if let Some(session) = slot.take() {
            session.close().await;
        }
        match self.begin(open).await {
            Ok(session) => Self::answer(slot.insert(session), None, false).await,
            Err(e) => failed(e),
        }
    }

    #[tool(
        description = "Use the shell like a person: click, hover, drag, scroll, press keys, type, wait. After each step it waits until the screen stops moving. Returns what is on the screen: one line for each element with its role, name, state and [x,y widthxheight]. Starts a session if none is open."
    )]
    pub async fn act(&self, Parameters(act): Parameters<Act>) -> CallToolResult {
        let mut slot = self.session.lock().await;
        if slot.is_none() {
            match self.begin(Open::default()).await {
                Ok(session) => *slot = Some(session),
                Err(e) => return failed(e),
            }
        }
        let Some(session) = slot.as_mut() else {
            return failed("no session");
        };
        let mut problem = None;
        for (index, wanted) in act.steps.into_iter().enumerate() {
            let result = step(session, &wanted).await;
            session.settle().await;
            if let Some(ending) = session.ended() {
                let log = last_lines(&session.log(), LOG_LINES);
                if let Some(session) = slot.take() {
                    session.close().await;
                }
                return failed(format!("step {}: {ending}. The session is over.\n{log}", index + 1));
            }
            if let Err(e) = result {
                problem = Some(format!("step {}: {e}", index + 1));
                break;
            }
        }
        Self::answer(session, problem, act.picture).await
    }

    #[tool(
        description = "A picture of the screen, and its elements as text. Look at it to judge layout, colors and icons, or when an element has no name. If the person wants to see it and you do not need to, set `save`: it saves the picture and returns only its path and size, so that you can attach or publish the file without reading it. The file is deleted when this server ends."
    )]
    pub async fn look(&self, Parameters(look): Parameters<Look>) -> CallToolResult {
        let slot = self.session.lock().await;
        let Some(session) = slot.as_ref() else {
            return failed("the shell is not running; use `open` or `act`");
        };
        if !look.save {
            return Self::answer(session, None, true).await;
        }
        let saved = match session.picture().await {
            Ok(png) => self.saved.lock().await.add(&png),
            Err(e) => Err(e),
        };
        match saved {
            Ok(saved) => CallToolResult::success(vec![ContentBlock::text(saved)]),
            Err(e) => failed(e),
        }
    }

    #[tool(
        description = "Run a command inside the session. `phenix-shell ipc show` lists what the shell can be told to do, as key bindings would, and `phenix-shell ipc call TARGET FUNCTION [ARGUMENT...]` does it. `notify-send TITLE TEXT` sends it a notification."
    )]
    pub async fn run(&self, Parameters(run): Parameters<Run>) -> CallToolResult {
        let slot = self.session.lock().await;
        let Some(session) = slot.as_ref() else {
            return failed("the shell is not running; use `open` or `act`");
        };
        let limit = match duration(run.seconds) {
            Ok(limit) => limit,
            Err(e) => return failed(e),
        };
        let output = match session.run(&run.command, limit).await {
            Ok(output) => output,
            Err(e) => return failed(e),
        };
        let status = match output.status {
            Some(status) => format!("exit status {status}"),
            None => "still running".into(),
        };
        let text = format!("{}{}{status}", output.stdout, output.stderr);
        match output.status {
            None | Some(0) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Some(_) => failed(text),
        }
    }

    #[tool(description = "What the shell printed since it started, with QML errors and reloads.")]
    pub async fn log(&self, Parameters(wanted): Parameters<Log>) -> CallToolResult {
        let slot = self.session.lock().await;
        let Some(session) = slot.as_ref() else {
            return failed("the shell is not running; use `open` or `act`");
        };
        let log = session.log();
        let lines = log
            .lines()
            .filter(|line| wanted.containing.as_ref().is_none_or(|text| line.contains(text)));
        let lines = lines.collect::<Vec<_>>().join("\n");
        let count = wanted.lines.unwrap_or(LOG_LINES);
        CallToolResult::success(vec![ContentBlock::text(last_lines(&lines, count))])
    }

    #[tool(description = "End the session.")]
    pub async fn close(&self) -> CallToolResult {
        self.end().await;
        CallToolResult::success(vec![ContentBlock::text("Closed.")])
    }

    pub async fn end(&self) {
        if let Some(session) = self.session.lock().await.take() {
            session.close().await;
        }
    }
}

#[tool_handler(
    name = "phenix-shell",
    instructions = "Use the Phenix desktop shell like a person and see what they would see. Work with `act` and `look`; open what has no button with `run`. The shell runs under Sway with its services absent, so workspaces, Wi-Fi, Bluetooth, sound and battery look unavailable. The lock screen and the login screen are not covered."
)]
impl ServerHandler for Desktop {}
