//! Runs the commands that the user allowed for checking a worktree. They run
//! code that a model wrote, with the user's permissions.
use crate::{
    git::Worktree,
    tools::{self, offer},
};
use phenix_graph::ContractValue;
use phenix_kernel::CallbackError;
use phenix_sessions::{Context, Files, Parts, Project};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(30 * 60);
const INTERVAL: Duration = Duration::from_millis(50);
/// No other variable is passed on, because one may hold a key.
const ENVIRONMENT: [&str; 8] = [
    "PATH",
    "HOME",
    "USER",
    "LANG",
    "TMPDIR",
    "XDG_CACHE_HOME",
    "XDG_RUNTIME_DIR",
    "SSL_CERT_FILE",
];
const SHOWN: usize = 6000;

#[derive(Clone, Debug)]
pub struct Check {
    pub name: String,
    pub passed: bool,
    pub elapsed: Duration,
    /// The end of what the command printed, or why it did not run.
    pub output: String,
}

impl Check {
    pub fn describe(&self) -> String {
        let seconds = self.elapsed.as_secs();
        if self.passed {
            return format!("Check {} passed ({seconds} s).", self.name);
        }
        format!("Check {} failed ({seconds} s):\n{}", self.name, self.output)
    }

    pub fn record(&self) -> Value {
        json!({
            "name": self.name, "passed": self.passed, "ms": self.elapsed.as_millis() as u64,
        })
    }
}

/// Worktrees in which a check runs.
static BUSY: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

struct Busy(PathBuf);

impl Busy {
    fn wait(path: &Path, cancelled: &dyn Fn() -> bool) -> Option<Self> {
        while !cancelled() {
            let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
            if busy.insert(path.to_owned()) {
                return Some(Self(path.to_owned()));
            }
            drop(busy);
            thread::sleep(INTERVAL);
        }
        None
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        busy.remove(&self.0);
    }
}

fn stop(child: &mut Child) {
    #[cfg(unix)]
    if let Some(group) = rustix::process::Pid::from_raw(child.id() as i32) {
        // The child is not reaped yet, so its ID still belongs to it.
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn execute(
    argv: &[String],
    tree: &Worktree,
    cancelled: &dyn Fn() -> bool,
) -> Result<(bool, String), String> {
    let failed = |error: std::io::Error| error.to_string();
    let log = tree.path.with_extension("check.log");
    let output = File::create(&log).map_err(failed)?;
    let mut command = Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .current_dir(&tree.path)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(failed)?)
        .stderr(output);
    for name in ENVIRONMENT {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("{}: {error}", argv[0]))?;
    let deadline = Instant::now() + TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            break status;
        }
        if cancelled() || Instant::now() > deadline {
            stop(&mut child);
            return Err("stopped before it finished".into());
        }
        thread::sleep(INTERVAL);
    };
    let output = fs::read(&log).map_err(failed)?;
    let _ = fs::remove_file(&log);
    let output = String::from_utf8_lossy(&output);
    let start = output.ceil_char_boundary(output.len().saturating_sub(SHOWN));
    let output = format!("{status}\n{}", output[start..].trim());
    Ok((status.success(), output))
}

/// Run some checks, one after the other. They cannot change the files, except
/// ignored ones such as build caches.
pub fn run(
    project: &Project,
    tree: &Worktree,
    names: &[String],
    cancelled: &dyn Fn() -> bool,
) -> Vec<Check> {
    let mut checks = Vec::new();
    let Some(_busy) = Busy::wait(&tree.path, cancelled) else {
        return checks;
    };
    for name in names {
        let Some(argv) = project.checks.get(name) else {
            continue;
        };
        let began = Instant::now();
        let result = tree
            .stage()
            .and_then(|()| execute(argv, tree, cancelled))
            .and_then(|result| tree.restore().map(|()| result));
        let (passed, output) = result.unwrap_or_else(|error| (false, error));
        checks.push(Check {
            name: name.clone(),
            passed,
            elapsed: began.elapsed(),
            output,
        });
    }
    checks
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.check")]
struct RunCheck {
    #[serde(default)]
    name: String,
}

/// Let a session that works in a worktree run the checks itself.
pub fn offer_checks(context: &Context, parts: Parts) -> Result<Parts, CallbackError> {
    let (Some(project), Files::Worktree(path)) =
        (context.service.project(), &context.session.files)
    else {
        return Ok(parts);
    };
    if project.checks.is_empty() {
        return Ok(parts);
    }
    let names: Vec<_> = project.checks.keys().cloned().collect();
    let description = format!(
        "Run one of the project's checks on the current files and return its output. \
         Checks: {}",
        names.join(", ")
    );
    let (project, path) = (project.clone(), path.clone());
    offer(
        parts,
        "run-check",
        &description,
        &[("name", tools::text("Name of the check"), true)],
        move |arguments: RunCheck, cancelled| {
            if !project.checks.contains_key(&arguments.name) {
                return Err(format!("unknown check; use one of: {}", names.join(", ")));
            }
            let tree = Worktree::open(&project.path, &path)?;
            let checks = run(&project, &tree, &[arguments.name], cancelled);
            let check = checks.first().ok_or("stopped")?;
            let mut text = check.describe();
            // Reports leave this out, but whoever ran the check wants to read it.
            if check.passed {
                text = format!("{text}\n{}", check.output);
            }
            Ok(text.into())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git;
    use std::collections::BTreeMap;

    #[test]
    fn a_check_reports_its_result_and_cannot_change_files_or_outlive_a_stop() {
        let (path, trees) = git::tests::project("checks");
        let tree = Worktree::create(&path, &trees, "work", "HEAD").unwrap();
        let shell = |script: &str| vec!["sh".into(), "-c".into(), script.into()];
        let checks = BTreeMap::from([
            ("bad".into(), shell("echo reason; echo x > file; exit 3")),
            ("good".into(), shell("grep -q one file")),
            ("slow".into(), shell("sleep 60 & wait")),
        ]);
        let project = Project { path, checks };
        let names = ["bad".into(), "good".into()];
        let results = run(&project, &tree, &names, &|| false);
        assert!(!results[0].passed && results[0].output.contains("reason"));
        assert!(results[1].passed, "{}", results[1].output);
        let began = Instant::now();
        let stop = || began.elapsed() > Duration::from_millis(200);
        let results = run(&project, &tree, &["slow".into()], &stop);
        assert!(!results[0].passed);
        assert!(began.elapsed() < Duration::from_secs(10));
        fs::remove_dir_all(project.path.parent().unwrap()).unwrap();
    }
}
