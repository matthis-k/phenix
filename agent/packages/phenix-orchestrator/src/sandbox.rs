//! Hides secrets from commands and applies the user's rules. Without rules nothing
//! else is limited: a command has the network, Nix and every other file.
//!
//! This stops accidents and simple attempts. It does not contain a program that
//! is made to break out: that could, for example, change a file that the user
//! runs later.
use crate::git;
use phenix_sessions::{Access, Permissions, Service};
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

/// What no command may open, unless the user has a rule for that path. Paths that do not exist are left out.
fn hidden(projects: &[&Path]) -> Result<Vec<PathBuf>, String> {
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
    let found = paths.iter().filter(|path| !path.as_os_str().is_empty());
    Ok(found.filter_map(|path| path.canonicalize().ok()).collect())
}

/// A command could rename a directory above a hidden file, and the next command would
/// find the file under a path without a rule. The kernel refuses to rename what
/// is mounted, so mount these directories too.
fn pin(rules: &mut Permissions) {
    let limited = rules.files.iter();
    let limited = limited.filter(|(path, access)| **access != Access::Write && path.exists());
    let above: BTreeSet<PathBuf> = limited
        .flat_map(|(path, _)| path.ancestors().skip(1))
        .filter(|path| !matches!(rules.rule(path), Some((_, Access::None | Access::Read))))
        .filter(|path| path.parent().is_some_and(can_change))
        .map(Into::into)
        .collect();
    for path in above {
        rules.files.entry(path).or_insert(Access::Write);
    }
}

/// Whether this user may rename what is in a directory. In doubt, yes.
fn can_change(directory: &Path) -> bool {
    use rustix::fs::{Access, access};
    !matches!(
        access(directory, Access::WRITE_OK),
        Err(rustix::io::Errno::ACCESS)
    )
}

/// The start of a command in `directory`. It may do what all `permissions` allow: its
/// own, and those of the sessions that can start it. Also returns the resulting rules. The caller adds the program.
pub fn command(
    service: &Service,
    permissions: &[&Permissions],
    directory: &Path,
) -> Result<(Command, Permissions), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", directory.display());
    let directory = directory.canonicalize().map_err(failed)?;
    let project = service.project().map(|project| project.path.as_path());
    let mut projects = vec![directory.as_path()];
    projects.extend(project.filter(|path| *path != directory));
    let hidden = hidden(&projects)?;

    // Only who may open a secret can pass that on.
    let with_secrets = permissions.iter().map(|permissions| {
        let mut rules = (*permissions).clone();
        for path in &hidden {
            rules.files.entry(path.clone()).or_insert(Access::None);
        }
        rules
    });
    let rules = with_secrets.reduce(|rules, limit| rules.within(&limit));
    let mut rules = rules.ok_or("no permissions")?;
    // Chats and sign-ins of this program are next to the worktrees.
    let private = service.directory().ok_or("no private directory")?;
    let private = private.canonicalize().map_err(failed)?;
    rules.files.insert(private.clone(), Access::None);
    let below_private = |path: &Path| path.starts_with(&private) && path != private;
    // Git in a worktree also writes to the project.
    let git = project.map(|path| path.join(".git"));
    let git = git.filter(|path| path.exists() && !directory.starts_with(path.parent().unwrap()));
    for path in [Some(directory.clone()), git].into_iter().flatten() {
        // A rule for the directory itself, or for the project, is the user's choice.
        match rules.rule(&path) {
            None | Some((_, Access::Write)) => continue,
            Some((above, Access::Read)) if above == path || Some(above) == project => continue,
            Some((above, Access::None))
                if !(private.starts_with(above) && below_private(&path)) =>
            {
                return Err(format!("{} is hidden from commands", path.display()));
            }
            Some(_) => {}
        }
        rules.files.insert(path, Access::Write);
    }

    pin(&mut rules);
    let mut command = Command::new("bwrap");
    command
        // Without a view of its own, `/proc` leads to every file of other processes.
        .args(["--unshare-pid", "--new-session", "--die-with-parent"])
        // Root could otherwise undo the mounts.
        .args(["--cap-drop", "ALL"]);
    if !rules.network {
        command.arg("--unshare-net");
    }
    if rules.files.remove(Path::new("/")) == Some(Access::Read) {
        command.args(["--ro-bind", "/", "/", "--dev-bind", "/dev", "/dev"]);
    } else {
        command.args(["--dev-bind", "/", "/"]);
    }
    command.args(["--proc", "/proc"]);
    // In the order of the paths, so a directory comes before what is in it.
    // bubblewrap would create a file that is gone by now.
    for (path, access) in rules.files.iter().filter(|(path, _)| path.exists()) {
        match access {
            Access::None if path.is_dir() => command.arg("--tmpfs").arg(path),
            Access::None => command.args(["--ro-bind", "/dev/null"]).arg(path),
            Access::Read => command.arg("--ro-bind").args([path, path]),
            Access::Write => command.arg("--bind").args([path, path]),
        };
    }
    command.arg("--chdir").arg(&directory).arg("--");
    command.current_dir(&directory);
    Ok((command, rules))
}
