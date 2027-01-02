//! Hides secrets and the files that the user protects from commands. Nothing else
//! is limited: a command still has the network, Nix and every other file.
//!
//! This stops accidents and simple attempts. It does not contain a program that
//! is made to break out: that could, for example, change a file that the user
//! runs later.
use crate::git;
use phenix_sessions::Service;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Below the home directory: keys, sign-ins and the histories that contain them.
const HOME: [&str; 43] = [
    ".aws",
    ".azure",
    ".bash_history",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".claude.json",
    ".claude/.credentials.json",
    ".codex/auth.json",
    ".config/Bitwarden",
    ".config/BraveSoftware",
    ".config/chromium",
    ".config/gcloud",
    ".config/gh",
    ".config/git/credentials",
    ".config/github-copilot",
    ".config/google-chrome",
    ".config/op",
    ".config/rclone",
    ".config/sops",
    ".config/zen",
    ".docker/config.json",
    ".git-credentials",
    ".gnupg",
    ".kube",
    ".local/share/atuin",
    ".local/share/containers/auth.json",
    ".local/share/fish/fish_history",
    ".local/share/gopass",
    ".local/share/keyrings",
    ".local/share/opencode/auth.json",
    ".local/share/password-store",
    ".local/share/phenix",
    ".local/state/phenix",
    ".mozilla",
    ".netrc",
    ".npmrc",
    ".password-store",
    ".pgpass",
    ".pypirc",
    ".ssh",
    ".thunderbird",
    ".zen",
    ".zsh_history",
];

/// Decrypted secrets of the system, and services that act as the user or as root.
const SYSTEM: [&str; 7] = [
    "/run/agenix",
    "/run/agenix.d",
    "/run/docker.sock",
    "/run/podman/podman.sock",
    "/run/secrets",
    "/run/secrets.d",
    "/tmp/.X11-unix",
];

/// What no command of this program may open. Paths that do not exist are left out.
fn hidden(service: &Service, projects: &[&Path]) -> Result<BTreeSet<PathBuf>, String> {
    let home = std::env::home_dir().unwrap_or_default();
    let mut paths: Vec<PathBuf> = HOME.iter().map(|name| home.join(name)).collect();
    paths.extend(SYSTEM.map(PathBuf::from));
    // The keyring, the session bus, the compositor and the agents for keys.
    for name in ["XDG_RUNTIME_DIR", "SSH_AUTH_SOCK", "GNUPGHOME"] {
        paths.extend(std::env::var_os(name).map(PathBuf::from));
    }
    // Terminals and keys of the user have sockets there.
    for entry in fs::read_dir("/tmp").into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("tmux-") || name.starts_with("ssh-") {
            paths.push(entry.path());
        }
    }
    for project in projects {
        paths.extend(git::untracked_secrets(project)?);
    }
    paths.extend(service.directory().cloned());
    paths.extend(service.protected().iter().cloned());
    let found = paths.iter().filter(|path| !path.as_os_str().is_empty());
    let found: BTreeSet<_> = found.filter_map(|path| path.canonicalize().ok()).collect();
    Ok(found)
}

/// The start of a command in `directory`. The caller adds the program.
pub fn command(service: &Service, directory: &Path) -> Result<Command, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", directory.display());
    let directory = directory.canonicalize().map_err(failed)?;
    let project = service.project().map(|project| project.path.as_path());
    let projects: BTreeSet<&Path> = project.into_iter().chain([directory.as_path()]).collect();
    let projects = Vec::from_iter(projects);
    let hidden = hidden(service, &projects)?;
    let mut command = Command::new("bwrap");
    command
        // Without a view of its own, `/proc` leads to every file of other processes.
        .args(["--unshare-pid", "--new-session", "--die-with-parent"])
        .args(["--dev-bind", "/", "/", "--proc", "/proc"]);
    // Worktrees are next to the chats and sign-ins of this program. So hide that
    // directory, or a hidden one above it, and then show the worktree again.
    let private = service
        .directory()
        .and_then(|path| path.canonicalize().ok());
    let private = private.unwrap_or_default();
    let (above, hidden): (Vec<_>, Vec<_>) =
        hidden.iter().partition(|path| private.starts_with(path));
    for path in above {
        command.arg("--tmpfs").arg(path);
    }
    for path in projects {
        if path == private || hidden.iter().any(|above| path.starts_with(above)) {
            return Err(format!("{} is protected", path.display()));
        }
        if path.starts_with(&private) {
            command.arg("--bind").args([path, path]);
        }
    }
    for path in hidden {
        if path.is_dir() {
            command.arg("--tmpfs").arg(path);
        } else {
            command.args(["--ro-bind", "/dev/null"]).arg(path);
        }
    }
    command.arg("--chdir").arg(&directory).arg("--");
    command.current_dir(&directory);
    Ok(command)
}
