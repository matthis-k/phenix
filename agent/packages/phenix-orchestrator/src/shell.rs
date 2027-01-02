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
use phenix_sessions::{Context, Files, Parts, Project, Service, SessionPlugin};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

pub const SHELL: &str = "shell";
const NIX_SHELL: &str = "phenix-agent-shell";
const TIMEOUT: Duration = Duration::from_secs(10 * 60);
const KEEP: (usize, usize) = (8 * 1024, 16 * 1024);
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
    place: Place,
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

impl Terminal {
    fn execute(
        &self,
        script: &str,
        directory: &Path,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let log = self
            .logs
            .join(format!("shell-{}-{number}.log", self.session));
        let mut command = {
            let permissions = self.service.permissions();
            let permissions = match &self.place {
                Place::Chat(_) => vec![&permissions.chats],
                Place::Worktree(..) => vec![&permissions.agents, &permissions.chats],
            };
            sandbox::command(&self.service, &permissions, directory)?
        };
        command
            .arg("sh")
            // Phenix keeps its own files private. Files of the project are not.
            .args(["-c", "umask 022; exec \"$0\" -c \"$1\"", self.program])
            .arg(script)
            // Nobody can answer a pager or a prompt.
            .envs([("TERM", "dumb"), ("PAGER", "cat"), ("GIT_PAGER", "cat")])
            .env("GIT_TERMINAL_PROMPT", "0");
        for (name, _) in std::env::vars_os() {
            if is_secret(&name.to_string_lossy()) {
                command.env_remove(name);
            }
        }
        let Output { status, text } = command::execute(command, &log, KEEP, TIMEOUT, cancelled)?;
        Ok(match status {
            Ok(status) => format!("{status}\n{text}"),
            Err(reason) => format!("The command was ended: {reason}. It printed:\n{text}"),
        })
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
        let mut text = self.execute(script, &tree.path, &ends)?;
        // The host commits after the turn, and follows its own commits only.
        if tree.detach(&head)? {
            text.push_str(
                "\n\n[Phenix moved HEAD back and kept the files. It commits them after your turn, \
                 so do not commit or switch branches.]",
            );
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
                 writes."
                    .into(),
            ),
            // Agents that only read would work in the user's own files.
            _ => return Ok(parts),
        };
        let program = program();
        let (language, tools) = if program == NIX_SHELL {
            (
                "bash",
                "It has the project's default Nix development shell, if there is one. Use any \
                 program without installing it: Nix fetches a missing one from nixpkgs when you \
                 call it. If `make`, `xargs`, an `sh` script or a program does not find a command, \
                 call that command once yourself, such as `jq --version`; then they find it too. \
                 Get libraries with `nix-shell -p`, such as `nix-shell -p \
                 'python3.withPackages (p: [ p.numpy ])' --run 'python3 a.py'`. Never install \
                 globally. ",
            )
        } else {
            (program, "")
        };
        let description = format!(
            "Run a {language} command and get its exit status and output. {note} {tools}Each call is a new \
             shell without input: `cd` and variables do not last, and what still runs in the \
             background is ended. A command may take {} minutes. The middle of a long output is \
             left out. Commands have the permissions of the user and nobody checks them first. \
             Files with keys, passwords and sign-ins are hidden, also `.env` files that are not \
             in Git, and so are `sudo`, the desktop and the user's keys for SSH. Do not try to \
             get around that: say what you need. \
             Delete, publish or send something only if the user asked for that.",
            TIMEOUT.as_secs() / 60
        );
        let terminal = Terminal {
            service: service.clone(),
            session: session.id.clone(),
            program,
            logs: logs.clone(),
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
}
