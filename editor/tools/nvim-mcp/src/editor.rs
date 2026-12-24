//! One Neovim, driven over its RPC channel as a user interface would.

use crate::screen::Screen;
use nvim_rs::{Handler, Neovim, UiAttachOptions, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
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

/// No drawing for this long counts as finished.
const QUIET: Duration = Duration::from_millis(100);
/// A spinner never stops drawing, so do not wait for it longer than this.
const RESTLESS: Duration = Duration::from_millis(1500);
/// Neovim answers within this time unless it is busy.
const ANSWER: Duration = Duration::from_secs(5);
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

pub struct Launch {
    pub editor: PathBuf,
    pub arguments: Vec<String>,
    pub directory: Option<PathBuf>,
    /// Use the person's settings, sign-ins and sessions.
    pub personal: bool,
    pub environment: BTreeMap<String, String>,
    pub size: (u32, u32),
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
pub enum Condition {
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
    pub async fn start(launch: &Launch) -> Result<Self, String> {
        let home = tempfile::Builder::new()
            .prefix("nvim-mcp-")
            .tempdir()
            .map_err(|e| format!("temporary directory: {e}"))?;
        let mut command = command(launch, home.path()).map_err(|e| format!("temporary directory: {e}"))?;
        let mut child = command
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", launch.editor.display()))?;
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
        editor.show(launch.size, START).await?;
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

    /// Run a Lua chunk that returns JSON.
    pub async fn lua(&self, code: &str) -> Result<String, String> {
        if self.settle(ANSWER).await == Condition::AwaitsKey {
            return Err("Neovim waits for a key and runs nothing until it gets one; see `look`".into());
        }
        let answer = self
            .call("nvim_exec_lua", vec![code.into(), Value::Array(vec![])], ANSWER)
            .await?;
        answer
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "unreadable answer".into())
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
    pub async fn settle(&self, limit: Duration) -> Condition {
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
    async fn handled(&self, limit: Duration) -> Condition {
        let ordinary = self.neovim.call("nvim_eval", vec!["1".into()]);
        tokio::pin!(ordinary);
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if let Ok(_answer) = timeout(Duration::from_millis(50), &mut ordinary).await {
                return Condition::Idle;
            }
            let mode = self.call("nvim_get_mode", vec![], Duration::from_millis(500)).await;
            let blocking = mode.ok().is_some_and(|mode| {
                let mut entries = mode.as_map().into_iter().flatten();
                entries.any(|(key, value)| key.as_str() == Some("blocking") && value.as_bool() == Some(true))
            });
            if blocking {
                return Condition::AwaitsKey;
            }
        }
        Condition::Busy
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

fn command(launch: &Launch, home: &Path) -> std::io::Result<Command> {
    let mut command = Command::new(&launch.editor);
    let project = home.join("project");
    std::fs::create_dir(&project)?;
    if launch.personal {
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
        .envs(&launch.environment)
        .current_dir(launch.directory.as_ref().unwrap_or(&project))
        .arg("--embed")
        .args(&launch.arguments)
        .stdin(Stdio::piped())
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
