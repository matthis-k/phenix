//! A desktop of its own for one shell: a compositor without a screen, private
//! D-Bus buses and an empty home, inside a sandbox.

use crate::input::Input;
use crate::tree::{Area, Element, Reader};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::{sleep, timeout, Instant};

/// Loading every page of the shell takes long on a busy computer.
const START: Duration = Duration::from_secs(60);
const ANSWER: Duration = Duration::from_secs(10);
/// Two equal pictures this far apart count as a finished animation.
const QUIET: Duration = Duration::from_millis(120);
/// A clock or graph never stops drawing, so do not wait for it longer than this.
const RESTLESS: Duration = Duration::from_millis(2000);

/// What the session still learns about this computer. Everything else, such as
/// API keys and the real display and buses, stays out.
const KEPT: [&str; 7] = [
    "PATH",
    "LANG",
    "LC_ALL",
    "LOCALE_ARCHIVE",
    "TZ",
    "FONTCONFIG_FILE",
    "QT_PLUGIN_PATH",
];

/// The programs a session consists of. Others come from `PATH`: `bwrap`,
/// `dbus-run-session`, `grim`, `sh` and the patched `sway`.
#[derive(Clone)]
pub struct Programs {
    pub shell: PathBuf,
    /// D-Bus service files of at-spi2-core.
    pub accessibility: PathBuf,
    /// Off only where something else already isolates the server, as in a Nix build.
    pub sandbox: bool,
}

pub struct Launch {
    pub size: (u32, u32),
    /// A checkout's `desktop` directory whose shell to run.
    pub source: Option<PathBuf>,
    pub readable: Vec<PathBuf>,
    pub environment: BTreeMap<String, String>,
}

pub struct Session {
    pub size: (u32, u32),
    process: Child,
    input: Mutex<Input>,
    reader: Reader,
    display: PathBuf,
    base: TempDir,
}

pub struct Output {
    /// None if the command was still running when the time was up.
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

fn write(path: PathBuf, text: String) -> Result<(), String> {
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Everything readable except homes and running services, and nothing writable
/// except the session's own directory. Without the services, a click cannot
/// reach the real network, power, Bluetooth or VPN.
fn sandboxed(base: &Path, visible: &[&Path]) -> Command {
    let mut command = Command::new("bwrap");
    command.args(["--unshare-all", "--die-with-parent", "--ro-bind", "/", "/"]);
    command.args(["--dev", "/dev", "--proc", "/proc"]);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let hidden = ["/tmp", "/run", "/home", "/root"].map(PathBuf::from);
    for directory in hidden.iter().chain(&home) {
        if directory.is_dir() && directory != Path::new("/") {
            command.arg("--tmpfs").arg(directory);
        }
    }
    // NixOS keeps its programs and graphics drivers here.
    for system in ["/run/current-system", "/run/opengl-driver"] {
        command.args(["--ro-bind-try", system, system]);
    }
    for path in visible {
        command.arg("--ro-bind").arg(path).arg(path);
    }
    command.arg("--bind").arg(base).arg(base).arg("--");
    command
}

impl Session {
    pub async fn start(programs: &Programs, launch: &Launch) -> Result<Self, String> {
        let base = tempfile::Builder::new()
            .prefix("shell-mcp-")
            .tempdir()
            .map_err(|e| format!("temporary directory: {e}"))?;
        let process = spawn(programs, launch, base.path())?;
        let run = base.path().join("run");
        let deadline = Instant::now() + START;
        let mut starting = Starting { process, run, deadline };
        let display = loop {
            match socket(&starting.run) {
                Some(display) => break display,
                None => starting.pause("the compositor").await?,
            }
        };
        let mut input = Input::connect(&display, launch.size)?;
        // Away from everything that reacts to the mouse.
        input.move_to((launch.size.0 / 2, launch.size.1 - 1))?;
        let bus = format!("unix:path={}", starting.run.join("bus").display());
        let reader = Reader::connect(&bus)
            .await
            .map_err(|e| format!("the accessibility bus did not start: {e}"))?;
        loop {
            let surfaces = surfaces(&starting.run).await?;
            if !surfaces.is_empty() && !reader.windows(&surfaces).await?.is_empty() {
                break;
            }
            starting.pause("the shell").await?;
        }
        let session = Self {
            size: launch.size,
            process: starting.process,
            input: Mutex::new(input),
            reader,
            display,
            base,
        };
        session.settle().await;
        Ok(session)
    }

    fn run_directory(&self) -> PathBuf {
        self.base.path().join("run")
    }

    pub async fn input(&self) -> MutexGuard<'_, Input> {
        self.input.lock().await
    }

    /// Why the session is over, if it is.
    pub fn ended(&mut self) -> Option<String> {
        let run = self.run_directory();
        ending(&mut self.process, &run)
    }

    /// Everything the shell printed.
    pub fn log(&self) -> String {
        log(&self.run_directory())
    }

    pub async fn windows(&self) -> Result<Vec<Element>, String> {
        let surfaces = surfaces(&self.run_directory()).await?;
        self.reader.windows(&surfaces).await
    }

    async fn capture(&self, format: &str) -> Result<Vec<u8>, String> {
        let capture = Command::new("grim")
            .args(["-t", format, "-"])
            .env("WAYLAND_DISPLAY", &self.display)
            .env("XDG_RUNTIME_DIR", self.run_directory())
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = timeout(ANSWER, capture)
            .await
            .map_err(|_| "the compositor did not answer".to_owned())?
            .map_err(|e| format!("cannot start grim: {e}"))?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(format!(
                "no picture: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }

    pub async fn picture(&self) -> Result<Vec<u8>, String> {
        self.capture("png").await
    }

    /// Wait until the screen stops changing.
    pub async fn settle(&self) {
        let start = Instant::now();
        let mut last = self.capture("ppm").await;
        while start.elapsed() < RESTLESS && last.is_ok() {
            sleep(QUIET).await;
            let next = self.capture("ppm").await;
            if next == last {
                return;
            }
            last = next;
        }
    }

    /// Run a shell command inside the session, as its compositor would.
    pub async fn run(&self, command: &str, limit: Duration) -> Result<Output, String> {
        let directory = tempfile::Builder::new()
            .prefix("command-")
            .tempdir_in(self.run_directory())
            .map_err(|e| format!("temporary directory: {e}"))?
            .keep();
        let file = |name: &str| directory.join(name);
        write(file("command"), command.to_owned())?;
        // The status is moved into place so that it is never read half-written.
        let script = format!(
            "cd {}\nsh ./command >stdout 2>stderr </dev/null\necho $? >unfinished\nmv unfinished status\n",
            quoted(&directory)
        );
        write(file("script"), script)?;
        let request = format!("exec sh {}", quoted(&file("script")));
        sway(&self.run_directory(), 0, &request).await?;
        let deadline = Instant::now() + limit;
        while !file("status").exists() && Instant::now() < deadline {
            sleep(Duration::from_millis(20)).await;
        }
        let read = |name: &str| {
            let bytes = std::fs::read(file(name)).unwrap_or_default();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        Ok(Output {
            status: read("status").trim().parse().ok(),
            stdout: read("stdout"),
            stderr: read("stderr"),
        })
    }

    pub async fn close(mut self) {
        // The compositor takes its clients along, also without a sandbox.
        let _ = timeout(ANSWER, sway(&self.run_directory(), 0, "exit")).await;
        if timeout(Duration::from_secs(1), self.process.wait()).await.is_err() {
            let _ = self.process.kill().await;
        }
    }
}

/// A session that is not ready yet.
struct Starting {
    process: Child,
    run: PathBuf,
    deadline: Instant,
}

impl Starting {
    /// Wait a moment, unless the start failed or takes too long.
    async fn pause(&mut self, what: &str) -> Result<(), String> {
        let problem = match ending(&mut self.process, &self.run) {
            Some(problem) => problem,
            None if Instant::now() >= self.deadline => format!("{what} did not start in {START:?}"),
            None => {
                sleep(Duration::from_millis(50)).await;
                return Ok(());
            }
        };
        let compositor = std::fs::read_to_string(self.run.join("session.log")).unwrap_or_default();
        let logs = format!("{}\n{}", last_lines(&compositor, 15), last_lines(&log(&self.run), 30));
        Err(format!("{problem}\n{}", logs.trim()))
    }
}

pub fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

fn log(run: &Path) -> String {
    let bytes = std::fs::read(run.join("shell.log")).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn ending(process: &mut Child, run: &Path) -> Option<String> {
    if let Ok(status) = std::fs::read_to_string(run.join("shell.status")) {
        return Some(format!("the shell exited with status {}", status.trim()));
    }
    match process.try_wait() {
        Ok(Some(status)) => Some(format!("the session ended with {status}")),
        _ => None,
    }
}

fn socket(run: &Path) -> Option<PathBuf> {
    // The control socket comes last; the compositor is ready once it is there.
    if !run.join("sway.sock").exists() {
        return None;
    }
    let entries = std::fs::read_dir(run).ok()?.flatten().map(|entry| entry.path());
    let mut sockets = entries.filter(|path| {
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        name.starts_with("wayland-") && path.extension().is_none()
    });
    sockets.next()
}

fn spawn(programs: &Programs, launch: &Launch, base: &Path) -> Result<Child, String> {
    let run = base.join("run");
    for directory in ["run", "home"] {
        std::fs::create_dir(base.join(directory)).map_err(|e| format!("temporary directory: {e}"))?;
    }
    let mut visible = vec![];
    for path in launch.source.iter().chain(&launch.readable).chain([&programs.shell]) {
        visible.push(path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?);
    }
    write(
        run.join("bus.conf"),
        format!(
            "<busconfig><type>session</type>\
             <listen>unix:path={}</listen><auth>EXTERNAL</auth>\
             <servicedir>{}</servicedir>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            run.join("bus").display(),
            programs.accessibility.display()
        ),
    )?;
    write(
        run.join("shell.sh"),
        format!(
            "{} >{} 2>&1 </dev/null\necho $? >{}\n",
            quoted(&programs.shell),
            quoted(&run.join("shell.log")),
            quoted(&run.join("shell.status"))
        ),
    )?;
    write(
        run.join("sway.conf"),
        format!(
            "output * mode --custom {}x{}\noutput * background #303030 solid_color\nswaybg_command -\nxwayland disable\nexec sh {}\n",
            launch.size.0,
            launch.size.1,
            quoted(&run.join("shell.sh"))
        ),
    )?;
    let log = std::fs::File::create(run.join("session.log")).map_err(|e| format!("log: {e}"))?;

    let mut command = if programs.sandbox {
        sandboxed(base, &visible.iter().map(PathBuf::as_path).collect::<Vec<_>>())
    } else {
        Command::new("env")
    };
    // The bus ends with the compositor, and the compositor's clients with it.
    command.arg("dbus-run-session");
    command.arg("--config-file").arg(run.join("bus.conf"));
    command.args(["--", "sway", "-c"]).arg(run.join("sway.conf"));
    command.env_clear();
    command.envs(KEPT.iter().filter_map(|name| Some((*name, std::env::var_os(name)?))));
    let home = base.join("home");
    for (name, directory) in [
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_CACHE_HOME", ".cache"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_STATE_HOME", ".local/state"),
    ] {
        command.env(name, home.join(directory));
    }
    // `phenix-shell ipc` talks to the shell that is running.
    let own = programs.shell.parent().map(Path::to_owned);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(own.into_iter().chain(std::env::split_paths(&path)));
    command.env("PATH", path.map_err(|e| format!("PATH: {e}"))?);
    if std::env::var_os("LANG").is_none() {
        command.env("LANG", "C.UTF-8");
    }
    command
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", &run)
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}", run.join("bus").display()),
        )
        .env("SWAYSOCK", run.join("sway.sock"))
        .env("XDG_CURRENT_DESKTOP", "sway")
        // Draw without a graphics card or an input device.
        .env("WLR_BACKENDS", "headless")
        .env("WLR_LIBINPUT_NO_DEVICES", "1")
        .env("WLR_RENDERER", "pixman")
        .env("NO_COLOR", "1")
        .env("QT_QPA_PLATFORM", "wayland")
        .env("QT_QUICK_BACKEND", "software")
        .env("QT_LINUX_ACCESSIBILITY_ALWAYS_ON", "1")
        // Without Hyprland, the shell finds its screen only in test mode.
        .env("PHENIX_SHELL_TEST_MODE", "1");
    if let Some(source) = visible.first().filter(|_| launch.source.is_some()) {
        command.env("PHENIX_DEV", "1").env("PHENIX_DE_ROOT", source);
    }
    command
        .envs(&launch.environment)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| format!("log: {e}"))?)
        .stderr(log)
        .kill_on_drop(true);
    command.spawn().map_err(|e| format!("cannot start the session: {e}"))
}

/// Ask the compositor over its control socket. Type 0 runs a command.
async fn sway(run: &Path, kind: u32, request: &str) -> Result<Value, String> {
    const MAGIC: &[u8] = b"i3-ipc";
    let exchange = async {
        let mut stream = UnixStream::connect(run.join("sway.sock")).await?;
        let mut message = MAGIC.to_vec();
        message.extend((request.len() as u32).to_ne_bytes());
        message.extend(kind.to_ne_bytes());
        message.extend(request.as_bytes());
        stream.write_all(&message).await?;
        let mut header = [0; MAGIC.len() + 8];
        stream.read_exact(&mut header).await?;
        let mut length = [0; 4];
        length.copy_from_slice(&header[MAGIC.len()..MAGIC.len() + 4]);
        let mut answer = vec![0; u32::from_ne_bytes(length) as usize];
        stream.read_exact(&mut answer).await?;
        std::io::Result::Ok(answer)
    };
    let answer = timeout(ANSWER, exchange)
        .await
        .map_err(|_| "the compositor did not answer".to_owned())?
        .map_err(|e| format!("the compositor is gone: {e}"))?;
    serde_json::from_slice(&answer).map_err(|e| format!("unreadable answer from the compositor: {e}"))
}

/// Every window that shows, menus included. Upstream Sway does not tell where
/// a shell's windows are, so this request exists only in the patched one.
async fn surfaces(run: &Path) -> Result<Vec<Area>, String> {
    let surfaces = sway(run, 1000, "").await?;
    serde_json::from_value(surfaces).map_err(|e| format!("unreadable answer from the compositor: {e}"))
}
