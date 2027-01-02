//! Runs the commands that the user allowed for checking a worktree. They run
//! code that a model wrote, with the user's permissions.
use crate::{
    command,
    git::Worktree,
    sandbox,
    tools::{self, offer},
};
use phenix_graph::ContractValue;
use phenix_kernel::CallbackError;
use phenix_sessions::{Context, Files, Parts, Project, Service};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(30 * 60);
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

pub struct Busy(PathBuf);

impl Busy {
    /// `None` if it was cancelled first.
    pub fn wait(path: &Path, cancelled: &dyn Fn() -> bool) -> Option<Self> {
        while !cancelled() {
            let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
            if busy.insert(path.to_owned()) {
                return Some(Self(path.to_owned()));
            }
            drop(busy);
            thread::sleep(command::INTERVAL);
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

/// Wait until no check runs in a worktree, and let none start while the result
/// lives. Whoever writes or commits there would mix with what the check does.
pub fn quiet(tree: &Worktree) -> Busy {
    Busy::wait(&tree.path, &|| false).expect("nothing cancels this")
}

/// Ignored files that checks made, by worktree.
static CACHES: Mutex<BTreeMap<PathBuf, BTreeSet<String>>> = Mutex::new(BTreeMap::new());

/// Say which files somebody wrote that no commit has, because Git ignores them.
/// The caches of checks do not count.
pub fn left_out(tree: &Worktree) -> Option<String> {
    const SHOWN: usize = 10;
    let mut files = tree.ignored().ok()?;
    let caches = CACHES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(caches) = caches.get(&tree.path) {
        files.retain(|file| !caches.contains(file));
    }
    let more = files.len().saturating_sub(SHOWN);
    files.truncate(SHOWN);
    (!files.is_empty()).then(|| {
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        format!(
            "Not in the commit, because Git ignores them: {}{more}. Checks may have used them.",
            files.join(", ")
        )
    })
}

fn execute(
    service: &Service,
    argv: &[String],
    tree: &Worktree,
    cancelled: &dyn Fn() -> bool,
) -> Result<(bool, String), String> {
    let mut command = if service.is_confined() {
        // Otherwise an agent could use a check to read what its shell cannot.
        let (mut command, _) = {
            let rules = service.permissions();
            let rules = [&rules.checks, &rules.agents, &rules.chats];
            sandbox::command(service, &rules, &tree.path)?
        };
        command.arg(&argv[0]);
        command
    } else {
        Command::new(&argv[0])
    };
    command.args(&argv[1..]).current_dir(&tree.path).env_clear();
    for name in ENVIRONMENT {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let log = tree.path.with_extension("check.log");
    let output = command::execute(&log, command, (0, SHOWN), TIMEOUT, cancelled);
    let _ = std::fs::remove_file(&log);
    let output = output?;
    let status = output.status?;
    Ok((status.success(), format!("{status}\n{}", output.text)))
}

/// Run some checks, one after the other. They cannot change the files, except
/// ignored ones such as build caches.
pub fn run(
    service: &Service,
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
        let result = tree.stage().and_then(|()| {
            let before = tree.ignored()?;
            let result = execute(service, argv, tree, cancelled);
            // Also after a stop, or its leftovers would count as a model's work.
            tree.restore()?;
            let made = tree
                .ignored()?
                .into_iter()
                .filter(|file| !before.contains(file));
            let mut caches = CACHES.lock().unwrap_or_else(PoisonError::into_inner);
            caches.entry(tree.path.clone()).or_default().extend(made);
            result
        });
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
    let (service, own) = (context.service.clone(), context.session.clone());
    let confined = service.clone();
    // A check puts the files back as they were, also what somebody writes now.
    let other_writes = move || {
        let parent = own.parent.as_deref().unwrap_or_default();
        let others = service.children(parent).into_iter();
        let mut others = others.filter(|info| info.id != own.id && info.files == own.files);
        others.any(|info| service.is_writer(&info.id))
    };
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
            if other_writes() {
                return Err("somebody else writes in this worktree now; try again later".into());
            }
            let ends = || cancelled() || other_writes();
            let checks = run(&confined, &project, &tree, &[arguments.name], &ends);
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
    use std::{collections::BTreeMap, fs};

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
        let results = run(&Service::new(), &project, &tree, &names, &|| false);
        assert!(!results[0].passed && results[0].output.contains("reason"));
        assert!(results[1].passed, "{}", results[1].output);
        let began = Instant::now();
        let stop = || began.elapsed() > Duration::from_millis(200);
        let results = run(&Service::new(), &project, &tree, &["slow".into()], &stop);
        assert!(!results[0].passed);
        assert!(began.elapsed() < Duration::from_secs(10));
        fs::remove_dir_all(project.path.parent().unwrap()).unwrap();
    }

    #[test]
    fn nothing_of_a_check_stays() {
        let (path, trees) = git::tests::project("leftovers");
        let tree = Worktree::create(&path, &trees, "work", "HEAD").unwrap();
        fs::write(tree.path.join(".gitignore"), "cache\nsecret\n").unwrap();
        fs::write(tree.path.join("secret"), "x").unwrap();
        let shell = |script: &str| vec!["sh".into(), "-c".into(), script.into()];
        let checks = BTreeMap::from([
            (
                "stopped".into(),
                shell("echo x > junk; echo x > file; sleep 60"),
            ),
            (
                "server".into(),
                shell("echo x > cache; (sleep 0.4; echo x > late) & exit 0"),
            ),
        ]);
        let project = Project { path, checks };
        let junk = tree.path.join("junk");
        run(
            &Service::new(),
            &project,
            &tree,
            &["stopped".into()],
            &|| junk.exists(),
        );
        assert!(!junk.exists());
        let text = fs::read_to_string(tree.path.join("file")).unwrap();
        assert!(text.starts_with("one"), "{text}");
        assert!(!tree.path.with_extension("check.log").exists());

        assert!(
            run(
                &Service::new(),
                &project,
                &tree,
                &["server".into()],
                &|| false
            )[0]
            .passed
        );
        thread::sleep(Duration::from_millis(700));
        assert!(!tree.path.join("late").exists());
        // The cache is the check's, the other file is not.
        let left = left_out(&tree).unwrap();
        assert!(left.contains("them: secret. "), "{left}");
        fs::remove_dir_all(project.path.parent().unwrap()).unwrap();
    }
}
