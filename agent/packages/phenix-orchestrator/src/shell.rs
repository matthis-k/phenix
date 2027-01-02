//! A shell for the user's chats and for agents that write in a worktree. Every
//! command runs with the user's permissions, and nobody is asked. Secrets are hidden.
use crate::{
    checks::Busy,
    command::{self, Output},
    git::Worktree,
    sandbox,
};
use phenix_agent::tools::Tool;
use phenix_graph::{ResourceGrant, ValidatedResourceSet};
use phenix_kernel::CallbackError;
use phenix_sessions::{
    Access, Context, Files, Parts, Permissions, Project, Service, SessionPlugin,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

pub const SHELL: &str = "shell";
const NIX_SHELL: &str = "phenix-agent-shell";
const TIMEOUT: Duration = Duration::from_secs(10 * 60);
const KEEP: (usize, usize) = (8 * 1024, 16 * 1024);
const MAX_KEPT: u64 = 32 * 1024 * 1024;
const SHOWN_RULES: usize = 12;
/// A variable with such a name probably holds a secret. The sandbox
/// hides files only.
const SECRET: [&str; 6] = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL"];

pub struct Shell;

/// The shell of one session.
struct Terminal {
    service: Service,
    session: String,
    program: &'static str,
    /// Logs of running commands.
    logs: PathBuf,
    /// The last long output, where commands can read it.
    outputs: PathBuf,
    place: Place,
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.outputs);
    }
}

enum Place {
    /// Where the user started the program.
    Chat(PathBuf),
    Worktree(Project, PathBuf),
}

fn is_secret(name: &str) -> bool {
    let name = name.to_uppercase();
    // Git fails if one of these is missing. It holds the name of a setting.
    !name.starts_with("GIT_CONFIG_KEY_") && SECRET.iter().any(|part| name.contains(part))
}

/// Tells files of this process apart.
fn number() -> u64 {
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    NUMBER.fetch_add(1, Ordering::Relaxed)
}

/// The first of these that is installed. `phenix-agent-shell` is bash with the
/// project's development shell, in which Nix fetches missing programs. Models
/// write for bash, but other systems than NixOS may have only `sh`.
fn program() -> &'static str {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let installed =
        |name: &&str| std::env::split_paths(&path).any(|directory| directory.join(name).is_file());
    [NIX_SHELL, "bash"]
        .into_iter()
        .find(installed)
        .unwrap_or("sh")
}

/// Programs that something inside a command did not find. What the shell itself
/// misses is fetched at once and does not appear here.
fn missing(output: &str) -> BTreeSet<&str> {
    const STARTERS: [&str; 7] = ["env", "make", "nice", "nohup", "time", "timeout", "xargs"];
    let quotes = ['\'', '"', '`', '\u{2018}', '\u{2019}'];
    let python = output.contains("subprocess.py");
    let found = output.lines().filter_map(|line| {
        if let Some(before) = line
            .strip_suffix(": not found")
            .or_else(|| line.strip_suffix(": command not found"))
        {
            // `sh: 1: jq`, `bash: line 1: jq` or `/bin/sh: jq`.
            let (shell, name) = before.rsplit_once(": ")?;
            let place = shell.rsplit(": ").next()?;
            let line = place.strip_prefix("line ").unwrap_or(place);
            let shell = place.ends_with("sh") || line.parse::<u32>().is_ok();
            return shell.then_some(name);
        }
        if let Some(before) = line.strip_suffix(": No such file or directory") {
            let starter = before.split([':', '[']).next()?;
            let starter = starter.rsplit('/').next()?;
            let name = before.rsplit([' ', ':']).next()?;
            return STARTERS.contains(&starter).then_some(name);
        }
        let after = line.split_once("No such file or directory: ")?.1;
        python.then_some(after)
    });
    found
        .map(|name| name.trim_matches(quotes))
        .filter(|name| {
            let plain = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
            !name.is_empty() && !name.starts_with(['-', '.']) && name.chars().all(plain)
        })
        .take(4)
        .collect()
}

/// Without what Nix says about a flake's settings on every call. A command cannot
/// change that, and the lines hide what matters.
fn without_settings(output: &str) -> String {
    const NOISE: [&str; 4] = [
        "Using saved setting for '",
        "warning: ignoring untrusted flake configuration setting '",
        "warning: ignoring the client-specified setting '",
        "Pass '--accept-flake-config' to trust it",
    ];
    let lines = output.split_inclusive('\n');
    lines
        .filter(|line| !NOISE.iter().any(|start| line.starts_with(start)))
        .collect()
}

/// Whether a text names a path, and not only the start of a longer name.
fn names(text: &str, path: &str) -> bool {
    text.match_indices(path).any(|(start, _)| {
        let word = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
        // `.env.example` is another file, but a sentence may end with `.env.`
        let after = &text[start + path.len()..];
        let after = after.strip_prefix('.').unwrap_or(after).chars().next();
        let before = text[..start].chars().next_back();
        !after.is_some_and(word) && !before.is_some_and(|c| word(c) || c == '.')
    })
}

/// Why a command could not open something. Without this, a hidden file looks like
/// one that does not exist.
fn explain(rules: &Permissions, directory: &Path, text: &str) -> Option<String> {
    let home = std::env::home_dir().unwrap_or_default();
    let read_only = text.contains("Read-only file system");
    let mut hidden = Vec::new();
    let mut readable = Vec::new();
    // A worktree is in a hidden directory, which is no news.
    let others = rules.files.iter();
    for (path, access) in others.filter(|(path, _)| !directory.starts_with(path)) {
        let short = [directory, &home].into_iter().find_map(|above| {
            let below = path.strip_prefix(above).ok()?.to_str()?;
            (!below.is_empty()).then_some(below)
        });
        let named = [path.to_str(), short];
        match access {
            Access::None if named.iter().flatten().any(|path| names(text, path)) => {
                hidden.push(path.display().to_string());
            }
            Access::Read if read_only => readable.push(path.display().to_string()),
            _ => {}
        }
    }
    let mut parts = Vec::new();
    if !hidden.is_empty() {
        parts.push(format!("Hidden from commands: {}.", hidden.join(", ")));
    }
    if !readable.is_empty() {
        parts.push(format!("Commands can only read: {}.", readable.join(", ")));
    }
    (!parts.is_empty()).then(|| {
        let parts = parts.join(" ");
        format!("\n[{parts} The user decided that. Tell them if you need it.]")
    })
}

/// The user's rules, for the description of the tool.
fn summary(rules: &Permissions) -> String {
    let list = |wanted: Access| {
        let paths = rules.files.iter().filter(|(_, access)| **access == wanted);
        let paths: Vec<_> = paths.map(|(path, _)| path.display().to_string()).collect();
        let more = paths.len().saturating_sub(SHOWN_RULES);
        let paths = paths[..paths.len() - more].join(", ");
        (!paths.is_empty()).then(|| match more {
            0 => paths,
            _ => format!("{paths} and {more} more"),
        })
    };
    let mut text = String::new();
    if let Some(paths) = list(Access::None) {
        text += &format!("The user also hides {paths}. ");
    }
    if let Some(paths) = list(Access::Read) {
        text += &format!("You can only read {paths}");
        if let Some(paths) = list(Access::Write) {
            text += &format!(", but write {paths}");
        }
        text += ". ";
    }
    if !rules.network {
        text += "There is no network. ";
    }
    text
}

impl Terminal {
    /// Start a program in the sandbox, with arguments for the agent's shell.
    fn start(
        &self,
        arguments: &[&str],
        directory: &Path,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Output, Permissions, PathBuf), String> {
        let number = number();
        let log = self
            .logs
            .join(format!("shell-{}-{number}.log", self.session));
        let permissions = self.service.permissions();
        let permissions = match &self.place {
            Place::Chat(_) => vec![&permissions.chats],
            Place::Worktree(..) => vec![&permissions.agents, &permissions.chats],
        };
        let (mut command, rules) = sandbox::command(&self.service, &permissions, directory)?;
        command
            .arg("sh")
            // Phenix keeps its own files private. Files of the project are not.
            .args(["-c", "umask 022; exec \"$0\" \"$@\"", self.program])
            .args(arguments)
            // Nobody can answer a pager or a prompt.
            .envs([("TERM", "dumb"), ("PAGER", "cat"), ("GIT_PAGER", "cat")])
            .env("GIT_TERMINAL_PROMPT", "0");
        for (name, _) in std::env::vars_os() {
            if is_secret(&name.to_string_lossy()) {
                command.env_remove(name);
            }
        }
        command.env("PHENIX_SESSION", &self.session);
        let output = command::execute(&log, command, KEEP, TIMEOUT, cancelled);
        if output.is_err() {
            let _ = fs::remove_file(&log);
        }
        Ok((output?, rules, log))
    }

    /// Keep a long output where a command can read it, in place of the last one.
    fn keep(&self, log: &Path) -> Option<PathBuf> {
        let directory = &self.outputs;
        let _ = fs::remove_dir_all(directory);
        // Fails if somebody else made it meanwhile.
        fs::DirBuilder::new().mode(0o700).create(directory).ok()?;
        let path = directory.join("output.log");
        let mut whole = fs::File::open(log).ok()?.take(MAX_KEPT);
        std::io::copy(&mut whole, &mut fs::File::create(&path).ok()?).ok()?;
        Some(path)
    }

    fn execute(
        &self,
        script: &str,
        directory: &Path,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        let (output, rules, log) = self.start(&["-c", script], directory, cancelled)?;
        let whole = if output.cut { self.keep(&log) } else { None };
        let _ = fs::remove_file(&log);
        let printed = without_settings(&output.text);
        let failed = !matches!(&output.status, Ok(status) if status.success());
        let mut text = match output.status {
            Ok(status) => format!("{status}\n{printed}"),
            Err(reason) => format!("The command was ended: {reason}. It printed:\n{printed}"),
        };
        if let Some(path) = whole {
            text += &format!("\n[The whole output is in {}]", path.display());
        }
        // A pipe hides a failure, so the output counts as well.
        if failed || printed.contains("Permission denied") || printed.contains("No such file") {
            let seen = format!("{script}\n{printed}");
            text.extend(explain(&rules, directory, &seen));
        }
        let missing = missing(&printed);
        if self.program == NIX_SHELL && !missing.is_empty() {
            let arguments: Vec<_> = ["--fetch"].into_iter().chain(missing).collect();
            let (output, _, log) = self.start(&arguments, directory, cancelled)?;
            let _ = fs::remove_file(log);
            text += &format!("\n{}", output.text);
            if matches!(output.status, Ok(status) if status.success()) {
                text += "\n[Now it is available. Run your command again.]";
            }
        }
        Ok(text)
    }

    fn run(&self, script: &str, cancelled: &dyn Fn() -> bool) -> Result<String, String> {
        if script.trim().is_empty() || script.contains('\0') {
            return Err("expected a command".into());
        }
        let (project, path) = match &self.place {
            Place::Chat(directory) => return self.execute(script, directory, cancelled),
            Place::Worktree(project, path) => (project, path),
        };
        let ends = || cancelled() || !self.service.is_writer(&self.session);
        let tree = Worktree::open(&project.path, path)?;
        // A check would undo what the command writes.
        let busy = Busy::wait(&tree.path, &ends);
        let Some(_busy) = busy.filter(|_| !ends()) else {
            return Err("you only review now, so you cannot run commands".into());
        };
        let head = tree.head()?;
        let first = script.trim().lines().next().unwrap_or_default();
        let step: String = first.chars().take(100).collect();
        let saved = tree.save(&format!("Before: {step}"));
        let mut text = self.execute(script, &tree.path, &ends)?;
        // The host commits after the turn, and follows its own commits only.
        if tree.detach(&head)? {
            text.push_str(
                "\n\n[Phenix moved HEAD back and kept the files. It commits them after your turn to \
                 a branch of its own, so do not commit or switch branches. A branch that you made \
                 does not get your work: do not name it in your report.]",
            );
        }
        if let Err(error) = saved {
            text += &format!("\n\n[Phenix could not save the files before this command: {error}]");
        }
        Ok(text)
    }
}

impl SessionPlugin for Shell {
    fn extend(&self, context: &Context, mut parts: Parts) -> Result<Parts, CallbackError> {
        let (service, session) = (context.service, context.session);
        let (Some(directory), Some(logs)) = (service.shell(), service.directory()) else {
            return Ok(parts);
        };
        let (place, note) = match (&session.parent, &session.files, service.project()) {
            (None, ..) => (
                Place::Chat(directory.clone()),
                format!("It starts in {}.", directory.display()),
            ),
            (Some(_), Files::Worktree(path), Some(project)) => (
                Place::Worktree(project.clone(), path.clone()),
                "It starts in your copy of the project, and works only while you are the one who \
                 writes. After your turn Phenix commits all files to a branch of its own, so do \
                 not commit, stash or switch branches. Phenix also saves the files before each \
                 command, except ignored, secret and large ones. If one lost \
                 something, find the step with `git log --oneline -40 worktree/saved` and get a file back with `git restore --source=COMMIT FILE`. \
                 `git restore FILE` alone drops everything you did to it in this turn."
                    .into(),
            ),
            // Agents that only read would work in the user's own files.
            _ => return Ok(parts),
        };
        let rules = summary(&match place {
            Place::Chat(_) => service.permissions().chats.clone(),
            Place::Worktree(..) => service.permissions().of_agents(),
        });
        let program = program();
        let (language, tools) = if program == NIX_SHELL {
            (
                "bash",
                "It has the project's Nix development shell. Use any program without installing \
                 it: Nix fetches a missing one from nixpkgs when you call it. Get libraries with \
                 `nix-shell -p`, such as `nix-shell -p 'python3.withPackages (p: [ p.numpy ])' \
                 --run 'python3 a.py'`. Never install globally. ",
            )
        } else {
            (program, "")
        };
        let description = format!(
            "Run a {language} command and get its exit status and output. {note} {tools}Each call is a new \
             shell without input: `cd` and variables do not last, and what still runs in the \
             background is ended. A command may take {} minutes. The middle of a long output is \
             left out, and the result names a file with all of it. Commands have the permissions of the user and nobody checks them first. \
             Files with keys, passwords and sign-ins are hidden, also `.env` files that are not \
             in Git, and so are `sudo`, the desktop and the user's keys for SSH. {rules}Do not try to \
             get around that: say what you need. \
             Delete, publish or send something only if the user asked for that.",
            TIMEOUT.as_secs() / 60
        );
        let terminal = Terminal {
            service: service.clone(),
            session: session.id.clone(),
            program,
            logs: logs.clone(),
            outputs: std::env::temp_dir().join(format!(
                "phenix-output-{}-{}",
                std::process::id(),
                number()
            )),
            place,
        };
        // The argument is text, so a chat can be replayed without this plugin.
        let tool =
            Tool::with_resource_context(SHELL, SHELL, |shell: &Terminal, context, text: String| {
                shell.run(&text, &|| context.is_cancelled())
            })
            .description(description);
        let resources = ValidatedResourceSet::try_new(vec![ResourceGrant::new(SHELL, terminal)])?;
        parts.tools = parts.tools.with_plugin(
            "phenix-orchestrator.shell",
            tool,
            BTreeMap::from([(SHELL.into(), resources)]),
        );
        // `outside_effects` stays unset. It would block an agent after every
        // stop, while the model is told anyway to look before it repeats a call.
        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_with_secrets_are_recognized_by_name() {
        for name in ["OPENAI_API_KEY", "GITHUB_TOKEN", "db_password"] {
            assert!(is_secret(name), "{name}");
        }
        for name in ["PATH", "SSH_AUTH_SOCK", "GIT_CONFIG_KEY_0"] {
            assert!(!is_secret(name), "{name}");
        }
    }

    #[test]
    fn programs_that_something_did_not_find_are_recognized() {
        let output = "sh: 1: jq: not found\n\
                      /bin/sh: line 1: figlet: command not found\n\
                      make: cowsay: No such file or directory\n\
                      timeout: failed to run command \u{2018}rg\u{2019}: No such file or directory\n\
                      cat: notes: No such file or directory\n\
                      app: module: not found\n\
                      foo: command not found. nixpkgs has no package with it";
        assert_eq!(
            Vec::from_iter(missing(output)),
            ["cowsay", "figlet", "jq", "rg"]
        );
        let python = "FileNotFoundError: [Errno 2] No such file or directory: 'dot'";
        assert!(missing(python).is_empty());
        let python = format!("  File \"/lib/subprocess.py\", line 1\n{python}");
        assert_eq!(Vec::from_iter(missing(&python)), ["dot"]);
    }

    #[test]
    fn what_nix_says_about_settings_is_left_out() {
        let output = "warning: ignoring untrusted flake configuration setting 'extra-substituters'.\n\
                      Pass '--accept-flake-config' to trust it\n\
                      warning: Git tree is dirty\nbuilt";
        assert_eq!(
            without_settings(output),
            "warning: Git tree is dirty\nbuilt"
        );
    }

    #[test]
    fn a_hidden_path_is_explained_only_if_it_was_named() {
        let mut rules = Permissions::OPEN;
        for (path, access) in [("/p/.env", Access::None), ("/p/docs", Access::Read)] {
            rules.files.insert(path.into(), access);
        }
        let explain = |text| explain(&rules, Path::new("/p"), text);
        assert!(
            explain("cat .env")
                .unwrap()
                .contains("Hidden from commands: /p/.env.")
        );
        assert!(explain("cat .env.example x.env src/.environment").is_none());
        let text = explain("touch: docs/a: Read-only file system").unwrap();
        assert!(text.contains("only read: /p/docs."), "{text}");
        assert_eq!(
            summary(&rules),
            "The user also hides /p/.env. You can only read /p/docs. "
        );
    }
}
