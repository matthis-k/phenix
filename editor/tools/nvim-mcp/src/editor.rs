//! One Neovim, driven over its RPC channel as a user interface would.

use crate::screen::Screen;
use nvim_rs::{Handler, Neovim, UiAttachOptions, Value};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::UnixStream;
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout, Instant};
use tokio_util::compat::{Compat, TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

/// Columns and rows, unless asked otherwise.
const SIZE: (u32, u32) = (120, 36);
/// No drawing for this long counts as finished.
const QUIET: Duration = Duration::from_millis(100);
/// A spinner never stops drawing, so do not wait for it longer than this.
const RESTLESS: Duration = Duration::from_millis(1500);
/// Neovim answers within this time unless it is busy.
const ANSWER: Duration = Duration::from_secs(5);
/// It handles input for longer than this only when it hangs.
pub const HANDLED: Duration = Duration::from_secs(10);
/// The first start may compile caches.
const START: Duration = Duration::from_secs(60);

/// What an isolated editor still learns about this computer. Everything else,
/// API keys and the clipboard's display included, stays out.
const KEPT: [&str; 14] = [
    "PATH",
    "LANG",
    "LC_ALL",
    "LOCALE_ARCHIVE",
    "TZ",
    "TMPDIR",
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "NO_PROXY",
    "no_proxy",
    "SSL_CERT_FILE",
    "NIX_SSL_CERT_FILE",
];

type Writer = Compat<Box<dyn AsyncWrite + Send + Unpin>>;

#[derive(Clone, Default)]
struct Display(Arc<Mutex<Screen>>);

impl Display {
    fn lock(&self) -> MutexGuard<'_, Screen> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Handler for Display {
    type Writer = Writer;

    async fn handle_notify(&self, name: String, args: Vec<Value>, _: Neovim<Writer>) {
        if name == "redraw" {
            self.lock().redraw(&args);
        }
    }
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Open {
    /// Arguments for Neovim: files, or options such as `-c`.
    #[serde(default)]
    pub arguments: Vec<String>,
    /// Directory to start in. The editor and its agent work on the real files
    /// there. Default: an empty temporary one.
    pub directory: Option<PathBuf>,
    /// Files to create in the temporary directory: relative path and content.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    /// Columns and rows. Default: [120, 36].
    pub size: Option<(u32, u32)>,
    /// Use the person's own settings, sign-ins and sessions. Default: a fresh,
    /// temporary home without any.
    #[serde(default)]
    pub personal: bool,
    /// Extra environment variables.
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
}

/// A process this server started, with the directories made for it.
struct Owned {
    child: Child,
    _home: TempDir,
}

pub struct Editor {
    neovim: Neovim<Writer>,
    display: Display,
    connection: JoinHandle<()>,
    owned: Option<Owned>,
}

/// What Neovim is doing after the input was handled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// It has nothing left to do. A plugin may still be asking for a key.
    Idle,
    /// It needs a key to go on, as after `r` or at "Press ENTER", and runs nothing until then.
    AwaitsKey,
    /// It did not answer in time.
    Busy,
}

fn connect<R, W>(reader: R, writer: W, display: Display) -> (Neovim<Writer>, JoinHandle<()>)
where
    R: AsyncRead + Send + Unpin + 'static,
    W: AsyncWrite + Send + Unpin + 'static,
{
    let writer: Box<dyn AsyncWrite + Send + Unpin> = Box::new(writer);
    let (neovim, traffic) = Neovim::<Writer>::new(reader.compat(), writer.compat_write(), display);
    let connection = tokio::spawn(async move {
        // The loop ends with an error whenever Neovim exits. Calls report it.
        let _ = traffic.await;
    });
    (neovim, connection)
}

impl Editor {
    pub async fn start(program: &Path, open: &Open) -> Result<Self, String> {
        let size = open.size.unwrap_or(SIZE);
        check_size(size)?;
        let home = temporary_home()?;
        let project = home.path().join("project");
        write_files(&project, open)?;
        let mut command =
            command(program, home.path(), open.personal).map_err(|e| format!("temporary directory: {e}"))?;
        command
            .envs(&open.environment)
            .current_dir(open.directory.as_ref().unwrap_or(&project))
            .arg("--embed")
            .args(&open.arguments)
            .stdin(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
        let output = child.stdout.take().ok_or("no stdout")?;
        let input = child.stdin.take().ok_or("no stdin")?;
        let display = Display::default();
        let (neovim, connection) = connect(output, input, display.clone());
        let editor = Self {
            neovim,
            display,
            connection,
            owned: Some(Owned { child, _home: home }),
        };
        // Neovim waits for this before it reads its configuration.
        editor.show(size, START).await?;
        editor.settle(START).await;
        Ok(editor)
    }

    /// Join an editor that somebody is using, as a second screen of the same size.
    pub async fn attach(socket: &Path) -> Result<Self, String> {
        let stream = UnixStream::connect(socket)
            .await
            .map_err(|e| format!("{}: {e}", socket.display()))?;
        let (reader, writer) = stream.into_split();
        let display = Display::default();
        let (neovim, connection) = connect(reader, writer, display.clone());
        let editor = Self {
            neovim,
            display,
            connection,
            owned: None,
        };
        let screens = editor.call("nvim_list_uis", vec![], ANSWER).await?;
        let size = |key: &str| {
            let sizes = screens.as_array().into_iter().flatten().filter_map(|screen| {
                let (_, value) = screen.as_map()?.iter().find(|(name, _)| name.as_str() == Some(key))?;
                value.as_u64()?.try_into().ok()
            });
            sizes.min()
        };
        let size = (size("width").unwrap_or(120), size("height").unwrap_or(36));
        editor.show(size, ANSWER).await?;
        editor.settle(ANSWER).await;
        Ok(editor)
    }

    async fn show(&self, (width, height): (u32, u32), limit: Duration) -> Result<(), String> {
        let mut options = UiAttachOptions::new();
        options.set_rgb(true).set_linegrid_external(true);
        timeout(limit, self.neovim.ui_attach(width.into(), height.into(), &options))
            .await
            .map_err(|_| "Neovim did not start drawing".to_owned())?
            .map_err(|e| format!("Neovim did not start drawing: {e}"))
    }

    pub fn screen(&self) -> MutexGuard<'_, Screen> {
        self.display.lock()
    }

    pub fn is_owned(&self) -> bool {
        self.owned.is_some()
    }

    pub fn has_exited(&self) -> bool {
        self.connection.is_finished()
    }

    async fn call(&self, method: &str, args: Vec<Value>, limit: Duration) -> Result<Value, String> {
        match timeout(limit, self.neovim.call(method, args)).await {
            Err(_) => Err("Neovim is busy and does not answer".into()),
            Ok(Err(_)) => Err("Neovim is gone".into()),
            Ok(Ok(Err(e))) => Err(e.to_string()),
            Ok(Ok(Ok(value))) => Ok(value),
        }
    }

    /// Run a Lua chunk that returns text. It gets `args` as `...`.
    pub async fn lua(&self, code: &str, args: Vec<Value>) -> Result<String, String> {
        if self.handled(ANSWER).await == Activity::AwaitsKey {
            return Err("Neovim waits for a key and runs nothing until it gets one; see `look`".into());
        }
        let answer = self
            .call("nvim_exec_lua", vec![code.into(), Value::Array(args)], ANSWER)
            .await?;
        answer
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "unreadable answer".into())
    }

    /// Run somebody's Lua and describe what it returns, one value per line.
    pub async fn run(&self, code: &str) -> Result<String, String> {
        self.lua(include_str!("lua/run.lua"), vec![code.into()]).await
    }

    /// The part of the screen that a window takes, with its border; 0 is the
    /// current one. `None` if neither a window nor a buffer is named.
    pub async fn part(&self, window: Option<u64>, buffer: Option<u64>) -> Result<Option<Screen>, String> {
        let wanted = match (window, buffer) {
            (None, None) => return Ok(None),
            (Some(window), None) => json!({"window": window}),
            (None, Some(buffer)) => json!({"buffer": buffer}),
            (Some(_), Some(_)) => return Err("name either `window` or `buffer`".into()),
        };
        let answer = self
            .lua(include_str!("lua/area.lua"), vec![wanted.to_string().into()])
            .await?;
        let area = serde_json::from_str(&answer).map_err(|e| format!("unreadable answer: {e}"))?;
        Ok(Some(self.screen().part(area)))
    }

    /// Type keys in Neovim's notation, such as `:help<CR>`.
    pub async fn keys(&self, keys: &str) -> Result<(), String> {
        let mut rest = keys;
        while !rest.is_empty() {
            let taken = self.call("nvim_input", vec![rest.into()], ANSWER).await?;
            // Neovim takes less than everything when its input buffer is full.
            rest = taken
                .as_u64()
                .and_then(|taken| rest.get(taken as usize..))
                .ok_or("unreadable answer")?;
            if !rest.is_empty() {
                sleep(Duration::from_millis(10)).await;
            }
        }
        Ok(())
    }

    pub async fn mouse(&self, button: &str, action: &str, (column, row): (usize, usize)) -> Result<(), String> {
        let args = vec![
            button.into(),
            action.into(),
            "".into(),
            0.into(),
            (row as u64).into(),
            (column as u64).into(),
        ];
        self.call("nvim_input_mouse", args, ANSWER).await.map(|_| ())
    }

    pub async fn resize(&self, (width, height): (u32, u32)) -> Result<(), String> {
        let args = vec![width.into(), height.into()];
        self.call("nvim_ui_try_resize", args, ANSWER).await.map(|_| ())
    }

    /// Wait until the input so far was handled and the screen stopped changing.
    pub async fn settle(&self, limit: Duration) -> Activity {
        let condition = self.handled(limit).await;
        let start = Instant::now();
        while start.elapsed() < RESTLESS && !self.has_exited() {
            let drawn = self.screen().drawn.map_or(QUIET, |drawn| drawn.elapsed());
            let rest = QUIET.saturating_sub(drawn.min(start.elapsed()));
            if rest.is_zero() {
                break;
            }
            sleep(rest).await;
        }
        condition
    }

    /// Neovim runs an ordinary request only once it has no input left. While it
    /// needs a key to go on it runs none, but still tells that it does.
    async fn handled(&self, limit: Duration) -> Activity {
        let ordinary = self.neovim.call("nvim_eval", vec!["1".into()]);
        tokio::pin!(ordinary);
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if let Ok(_answer) = timeout(Duration::from_millis(50), &mut ordinary).await {
                return Activity::Idle;
            }
            let mode = self.call("nvim_get_mode", vec![], Duration::from_millis(500)).await;
            let blocking = mode.ok().is_some_and(|mode| {
                let mut entries = mode.as_map().into_iter().flatten();
                entries.any(|(key, value)| key.as_str() == Some("blocking") && value.as_bool() == Some(true))
            });
            if blocking {
                return Activity::AwaitsKey;
            }
        }
        Activity::Busy
    }

    /// Quit an editor this server started. Leave one that it joined.
    pub async fn close(mut self) {
        if let Some(mut owned) = self.owned.take() {
            let quit = self.neovim.call("nvim_command", vec!["qa!".into()]);
            let _ = timeout(Duration::from_secs(2), quit).await;
            if timeout(Duration::from_secs(2), owned.child.wait()).await.is_err() {
                let _ = owned.child.kill().await;
            }
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // Closes the channel, so a joined editor no longer draws for this screen.
        self.connection.abort();
    }
}

fn temporary_home() -> Result<TempDir, String> {
    let home = tempfile::Builder::new().prefix("nvim-mcp-").tempdir();
    home.map_err(|e| format!("temporary directory: {e}"))
}

fn write_files(project: &Path, open: &Open) -> Result<(), String> {
    if open.directory.is_some() && !open.files.is_empty() {
        return Err("`files` are for the temporary directory; leave out `directory`".into());
    }
    std::fs::create_dir(project).map_err(|e| format!("{}: {e}", project.display()))?;
    for (name, content) in &open.files {
        let path = Path::new(name);
        if !path.components().all(|part| matches!(part, Component::Normal(_))) {
            return Err(format!("`{name}` is not a relative path below the directory"));
        }
        let path = project.join(path);
        let directory = path.parent().unwrap_or(project);
        std::fs::create_dir_all(directory)
            .and_then(|()| std::fs::write(&path, content))
            .map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

pub fn check_size((width, height): (u32, u32)) -> Result<(), String> {
    if (20..=400).contains(&width) && (5..=200).contains(&height) {
        Ok(())
    } else {
        Err("the size is [columns, rows], from [20, 5] to [400, 200]".into())
    }
}

/// Run a Lua script with Neovim's `-l` and return what it writes. No editor
/// opens and no personal setting applies.
pub async fn script(program: &Path, code: &str, argument: &Path) -> Result<String, String> {
    let home = temporary_home()?;
    let script = home.path().join("script.lua");
    std::fs::write(&script, code).map_err(|e| format!("{}: {e}", script.display()))?;
    let mut command = command(program, home.path(), false).map_err(|e| format!("temporary directory: {e}"))?;
    let run = command
        .arg("-l")
        .arg(script)
        .arg(argument)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    let output = timeout(START, run)
        .await
        .map_err(|_| "it did not finish".to_owned())?
        .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn command(program: &Path, home: &Path, personal: bool) -> std::io::Result<Command> {
    let mut command = Command::new(program);
    if personal {
        for name in ["NVIM", "NVIM_LISTEN_ADDRESS", "VIMRUNTIME"] {
            command.env_remove(name);
        }
    } else {
        command.env_clear();
        for name in KEPT {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command.env("HOME", home).env("TERM", "xterm-256color");
        for (name, directory) in [
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_CACHE_HOME", "cache"),
            ("XDG_STATE_HOME", "state"),
            // The temporary directory above it is already private.
            ("XDG_RUNTIME_DIR", "run"),
        ] {
            let directory = home.join(directory);
            std::fs::create_dir(&directory)?;
            command.env(name, directory);
        }
    }
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true);
    Ok(command)
}

/// Sockets of the editors running for this person.
pub async fn running() -> Vec<PathBuf> {
    let user = std::env::var("USER").unwrap_or_default();
    let mut directories: Vec<PathBuf> = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    // Without a runtime directory every Neovim makes one of its own, below
    // APPNAME.USER.
    let suffix = format!(".{user}");
    let private = entries(&std::env::temp_dir()).into_iter().filter(|directory| {
        let name = directory.file_name().unwrap_or_default().to_string_lossy();
        !user.is_empty() && name.ends_with(&suffix)
    });
    directories.extend(private.flat_map(|directory| entries(&directory)));
    let mut sockets = vec![];
    for socket in directories.iter().flat_map(|directory| entries(directory)) {
        let name = socket.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // A crashed Neovim leaves its socket behind.
        if is_server_name(&name) && UnixStream::connect(&socket).await.is_ok() {
            sockets.push(socket);
        }
    }
    sockets
}

/// APPNAME.PROCESS.COUNTER
fn is_server_name(name: &str) -> bool {
    let mut parts = name.rsplitn(3, '.');
    let mut numeric = || {
        parts
            .next()
            .is_some_and(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    };
    numeric() && numeric() && parts.next().is_some_and(|app| !app.is_empty())
}

fn entries(directory: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(directory).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

#[cfg(test)]
mod tests {
    use super::is_server_name;

    #[test]
    fn an_editor_is_known_by_any_application_name() {
        for name in ["nvim.12.0", "phenix-nvim-fbp-advanced.11951.0", "my.nvim.3.1"] {
            assert!(is_server_name(name), "{name}");
        }
        for name in ["wayland-0", "bus", ".12.0", "nvim.12", "pipewire-0.lock"] {
            assert!(!is_server_name(name), "{name}");
        }
    }
}
