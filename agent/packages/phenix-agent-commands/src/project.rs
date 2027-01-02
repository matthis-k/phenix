//! Files of the launcher's project in chats whose model the user chooses.
//! Starting in a Git project is the consent to read it. Elsewhere, and for
//! files that probably hold secrets, the user is asked.
use phenix_agent::harness::Environment;
use phenix_plugin::PluginSet;
use phenix_sessions::{Consent, FileAccess, FileTools, Grants, Permissions, ToolApproval};
use std::{
    error::Error,
    fs::File,
    io,
    path::{Component, Path},
};

/// The environment of the tools that read it.
pub const PROJECT: &str = "project";

/// The directory in which the program started.
pub struct ProjectDirectory {
    root: File,
    /// Consent for files that do not look like secrets.
    pub reads: Consent,
    /// Always ask before what these hide, as for files that look like secrets.
    pub permissions: Permissions,
}

/// The project directory that the options grant. `ask_every_read` asks also in
/// a Git project.
pub fn directory(grants: &Grants, ask_every_read: bool) -> io::Result<ProjectDirectory> {
    let root = granted_root(grants)?;
    let home = std::env::home_dir().and_then(|home| home.canonicalize().ok());
    let reads = if ask_every_read {
        Consent::EachCall
    } else if in_git_project(&std::env::current_dir()?, home.as_deref()) {
        Consent::Given
    } else {
        Consent::Chat
    };
    Ok(ProjectDirectory {
        root,
        reads,
        permissions: Permissions::OPEN,
    })
}

/// A repository at the home directory or above it, such as one for dotfiles,
/// does not make everything below it a project.
fn in_git_project(directory: &Path, home: Option<&Path>) -> bool {
    directory
        .ancestors()
        .take_while(|path| !home.is_some_and(|home| home.starts_with(path)))
        .any(|path| path.join(".git").exists())
}

/// Whether the argument of a read leads to a protected file below `root`, or to one
/// that looks like a secret.
pub fn is_protected(root: &Path, argument: &str, permissions: &Permissions) -> bool {
    if looks_secret(argument) {
        return true;
    }
    // A name without its lines, such as `a.rs:1-20`. Links lead to the real file.
    let without = argument.rsplit_once(':').map(|(path, _)| path);
    let mut paths = [Some(argument), without].into_iter().flatten();
    let Some(path) = paths.find_map(|path| root.join(path).canonicalize().ok()) else {
        return false;
    };
    let root = root.canonicalize().unwrap_or_else(|_| root.into());
    let below = path.strip_prefix(&root).unwrap_or(&path);
    below.to_str().is_none_or(looks_secret) || permissions.hides(&path)
}

/// Whether the name of a file or of a directory above it suggests a secret.
/// Secrets in ordinary files are not recognized.
fn looks_secret(path: &str) -> bool {
    // What follows a colon, such as the lines to read, does not hide a name.
    if path
        .rsplit_once(':')
        .is_some_and(|(path, _)| looks_secret(path))
    {
        return true;
    }
    const DIRECTORIES: [&str; 9] = [
        ".aws",
        ".azure",
        ".credentials",
        ".docker",
        ".gnupg",
        ".kube",
        ".password-store",
        ".ssh",
        "keyrings",
    ];
    const FILES: [&str; 6] = [
        ".envrc",
        ".git-credentials",
        ".netrc",
        ".npmrc",
        ".pgpass",
        ".pypirc",
    ];
    const EXTENSIONS: [&str; 7] = ["jks", "kdbx", "key", "keystore", "p12", "pem", "pfx"];
    const DATA: [&str; 7] = ["", "env", "ini", "json", "toml", "yaml", "yml"];
    let path = path.to_lowercase();
    let names: Vec<&str> = Path::new(&path)
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    let Some(name) = names.last() else {
        return false;
    };
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let env = name.strip_prefix(".env").is_some_and(|rest| {
        rest.is_empty()
            || rest.starts_with('.')
                && !matches!(rest, ".example" | ".sample" | ".template" | ".dist")
    });
    env || names.iter().any(|name| DIRECTORIES.contains(name))
        || FILES.contains(name)
        || EXTENSIONS.contains(&extension)
        // The address of a remote can contain a token.
        || names.contains(&".git") && *name == "config"
        || name.starts_with("id_") && extension != "pub" && {
            let kind = &name[3..];
            ["rsa", "dsa", "ecdsa", "ed25519"].iter().any(|key| kind.starts_with(key))
        }
        || DATA.contains(&extension)
            && matches!(stem.trim_start_matches('.'), "credentials" | "secret" | "secrets")
}

#[cfg(target_os = "linux")]
fn granted_root(grants: &Grants) -> io::Result<File> {
    use std::os::unix::fs::MetadataExt;
    let root = grants
        .only_directory()
        .ok_or_else(|| {
            io::Error::other(
                "without --provider, the only tool option is --workspace: each chat chooses its provider, and nothing else can ask first",
            )
        })?
        .try_clone()?;
    let granted = root.metadata()?;
    let cwd = std::fs::metadata(".")?;
    if (granted.dev(), granted.ino()) != (cwd.dev(), cwd.ino()) {
        return Err(io::Error::other(
            "--workspace differs from the directory in which the program started",
        ));
    }
    Ok(root)
}

#[cfg(not(target_os = "linux"))]
fn granted_root(_: &Grants) -> io::Result<File> {
    Err(io::Error::other("project reads require Linux openat2"))
}

/// Tools that read the project. `destination` tells the user who gets the text.
pub fn tools(
    plugins: &PluginSet,
    project: &ProjectDirectory,
    destination: &str,
) -> Result<(Environment, ToolApproval), Box<dyn Error + Send + Sync>> {
    let path = std::env::current_dir()?;
    let (reads, root, permissions) = (project.reads, path.clone(), project.permissions.clone());
    let approval = ToolApproval::new(
        PROJECT,
        format!("{destination} · root {path:?}"),
        move |path| {
            if is_protected(&root, path, &permissions) {
                Consent::EachCall
            } else {
                reads
            }
        },
    );
    let access = FileAccess::ApprovedRead(approval.clone());
    let tools = FileTools::find(plugins)?.add(Environment::new(), &project.root, access)?;
    Ok((tools, approval))
}

#[test]
#[cfg(target_os = "linux")]
fn only_reads_in_the_launch_directory_are_accepted() {
    let path = std::env::current_dir().unwrap();
    let here = path.to_str().unwrap();
    let parent = path.parent().unwrap().to_str().unwrap();
    let file = format!("other={here}/Cargo.toml");
    let accepts = |options: &[&str]| directory(&crate::fixture_grants(options), false).is_ok();
    assert!(!accepts(&[]));
    assert!(!accepts(&["--workspace-write", here]));
    assert!(!accepts(&["--workspace", parent]));
    assert!(!accepts(&["--workspace", here, "--file", &file]));
    assert!(!accepts(&[
        "--workspace",
        here,
        "--command",
        r#"check=["true"]"#
    ]));
    assert!(accepts(&["--workspace", here]));
}

#[test]
fn a_git_project_is_recognized_below_the_home_directory_only() {
    let base = std::env::temp_dir().join(format!("phenix-git-project-{}", std::process::id()));
    let project = base.join("home/project");
    let nested = project.join("src");
    let plain = base.join("home/plain");
    for path in [
        &nested,
        &plain,
        &project.join(".git"),
        &base.join("home/.git"),
    ] {
        std::fs::create_dir_all(path).unwrap();
    }
    let home = base.join("home");
    let recognized = |path: &Path| in_git_project(path, Some(&home));
    assert!(recognized(&project) && recognized(&nested));
    assert!(!recognized(&plain) && !recognized(&home) && !recognized(&base));
    // A linked worktree has a file instead of a directory.
    std::fs::write(plain.join(".git"), "gitdir: elsewhere").unwrap();
    assert!(recognized(&plain));
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn names_of_likely_secrets_are_recognized() {
    for path in [
        ".env",
        "app/.env.local",
        ".ENV",
        ".envrc",
        ".ssh/config",
        "keys/id_ed25519",
        "tls/server.key",
        "cert.pem",
        "secrets.yaml",
        "config/credentials",
        ".credentials.json",
        ".git/config",
        ".npmrc",
        ".env:1-20",
        "tls/server.key:1-5",
    ] {
        assert!(looks_secret(path), "{path}");
    }
    for path in [
        ".",
        "README.md",
        ".env.example",
        "src/environment.rs",
        "src/secrets.rs",
        "id_ed25519.pub",
        "src/id_map.rs",
        "src/key.rs",
        ".git/HEAD",
        "config/app.toml",
        "src/lib.rs:1-20",
    ] {
        assert!(!looks_secret(path), "{path}");
    }
}

#[test]
fn links_lead_to_the_file_that_is_protected() {
    let root = std::env::temp_dir().join(format!("phenix-protected-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for name in [".env", "notes", "plain"] {
        std::fs::write(root.join(name), name).unwrap();
    }
    for (name, target) in [("a", ".env"), ("b", "notes")] {
        let _ = std::os::unix::fs::symlink(target, root.join(name));
    }
    let mut protected = Permissions::OPEN;
    let notes = root.join("notes").canonicalize().unwrap();
    protected.files.insert(notes, phenix_sessions::Access::None);
    for name in [".env", "notes", "notes:1-2", "a", "b", "b:1"] {
        assert!(is_protected(&root, name, &protected), "{name}");
    }
    for name in ["plain", "plain:1", ".", "missing"] {
        assert!(!is_protected(&root, name, &protected), "{name}");
    }
    std::fs::remove_dir_all(root).unwrap();
}
