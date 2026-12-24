//! One running application, spoken to over its own stdin and stdout.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::time::timeout;

pub type Step = Map<String, Value>;

/// A gesture may move for 30 seconds and hold for another 30 before the
/// application settles and takes pictures; anything beyond this is a hang.
const ANSWER: Duration = Duration::from_secs(120);

/// Where the application is and how it runs.
#[derive(Clone, Debug)]
pub struct Launch {
    pub app: PathBuf,
    /// Show the window on the person's display instead of rendering offscreen.
    pub visible: bool,
    pub window: Option<(u32, u32)>,
}

impl Launch {
    /// Personal settings and notebooks stay out of reach: every directory the
    /// application derives them from is temporary.
    fn command(&self, home: &Path) -> Command {
        let mut command = Command::new(&self.app);
        command
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("LC_ALL", "C.UTF-8")
            .kill_on_drop(true);
        if !self.visible {
            command
                .env("QT_QPA_PLATFORM", "offscreen")
                .env("QT_QUICK_BACKEND", "software");
        }
        command
    }
}

pub struct App {
    child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
    home: TempDir,
}

impl App {
    pub async fn start(launch: &Launch) -> Result<Self, String> {
        let home = tempfile::tempdir().map_err(|e| format!("temporary directory: {e}"))?;
        let mut command = launch.command(home.path());
        command
            .arg("--control")
            .arg("--artifacts")
            .arg(home.path().join("artifacts"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        if let Some((width, height)) = launch.window {
            command.arg("--window").arg(format!("{width}x{height}"));
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", launch.app.display()))?;
        let input = child.stdin.take().ok_or("no stdin")?;
        let output = BufReader::new(child.stdout.take().ok_or("no stdout")?).lines();
        let mut app = Self {
            child,
            input,
            output,
            home,
        };
        let hello = app.read().await?;
        if hello.get("ready") != Some(&json!(true)) || hello.get("protocol") != Some(&json!(1)) {
            return Err(format!(
                "unexpected greeting {}; is this a verification build?",
                Value::Object(hello)
            ));
        }
        Ok(app)
    }

    async fn read(&mut self) -> Result<Step, String> {
        let line = match timeout(ANSWER, self.output.next_line()).await {
            Err(_) => return Err("the application stopped answering".into()),
            Ok(Err(e)) => return Err(format!("reading from the application: {e}")),
            Ok(Ok(None)) => {
                let status = self
                    .child
                    .wait()
                    .await
                    .map_or_else(|e| e.to_string(), |s| s.to_string());
                return Err(format!("the application exited: {status}"));
            }
            Ok(Ok(Some(line))) => line,
        };
        serde_json::from_str(&line).map_err(|e| format!("unreadable answer: {e}"))
    }

    /// `Ok(Err)` is a refused command or an unmet expectation. `Err` means the
    /// application is gone.
    pub async fn run(&mut self, step: &Step) -> Result<Result<Step, String>, String> {
        let mut line = Value::Object(step.clone()).to_string();
        line.push('\n');
        self.input
            .write_all(line.as_bytes())
            .await
            .map_err(|e| format!("the application is gone: {e}"))?;
        let mut answer = self.read().await?;
        answer.remove("id");
        if answer.remove("ok") == Some(json!(true)) {
            return Ok(Ok(answer));
        }
        Ok(Err(answer
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("refused")
            .to_owned()))
    }

    /// Read an image the application reported, and nothing outside its own
    /// artifact directory.
    pub fn image(&self, shot: &Value) -> Result<Vec<u8>, String> {
        let file = shot.get("file").and_then(Value::as_str).ok_or("no image")?;
        let path = Path::new(file).canonicalize().map_err(|e| format!("{file}: {e}"))?;
        let own = self.home.path().canonicalize().map_err(|e| e.to_string())?;
        if !path.starts_with(own) {
            return Err(format!("{file} is not an artifact of this session"));
        }
        std::fs::read(path).map_err(|e| format!("{file}: {e}"))
    }
}

/// Play a scenario file in a fresh process. Returns what it printed.
pub async fn replay(launch: &Launch, scenario: &Path) -> Result<Result<String, String>, String> {
    let home = tempfile::tempdir().map_err(|e| format!("temporary directory: {e}"))?;
    let run = launch
        .command(home.path())
        .arg("--scenario")
        .arg(scenario)
        .arg("--artifacts")
        .arg(home.path().join("artifacts"))
        .stdin(Stdio::null())
        .output();
    let output = timeout(Duration::from_secs(300), run)
        .await
        .map_err(|_| "the scenario did not finish in five minutes".to_owned())?
        .map_err(|e| format!("cannot start {}: {e}", launch.app.display()))?;
    let log = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = log
        .lines()
        .filter(|line| line.starts_with("scenario/") || line.starts_with("canvas control:"))
        .collect();
    Ok(if output.status.success() {
        Ok(lines.join("\n"))
    } else {
        Err(lines.join("\n"))
    })
}
