//! Private Git worktrees. The user's checkout and branches never change: a
//! worktree has a detached HEAD, and its commits appear on a branch
//! `phenix/<name>` that the user can merge. If the user has that one checked out
//! or moved it, the next commits appear on `phenix/<name>-2`, and so on.
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const PREFIX: &str = "phenix/";
/// Only this worktree has it. Git also finds it as `worktree/saved`.
const SAVED: &str = "refs/worktree/saved";
/// Larger new files are not saved before each command.
const SAVED_SIZE: u64 = 10 * 1024 * 1024;
const KEEP: Duration = Duration::from_secs(14 * 24 * 60 * 60);

fn git(directory: &Path) -> Command {
    let mut command = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
        .current_dir(directory)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        // A model may have written the files. Nothing it wrote may run.
        .args(["-c", "core.hooksPath=/dev/null"])
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", "core.quotePath=false"]);
    command
}

fn run(command: &mut Command, input: Option<&str>) -> Result<String, String> {
    let failed = |error: io::Error| format!("git: {error}");
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin.write_all(input.as_bytes()).map_err(failed)?;
    }
    let output = child.wait_with_output().map_err(failed)?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git: {}", error.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Names that suggest a secret. A search leaves these files out, because nobody is
/// asked before it runs.
const SECRETS: [&str; 43] = [
    ".env",
    ".env.*",
    ".envrc",
    ".git-credentials",
    ".netrc",
    ".npmrc",
    ".pgpass",
    ".pypirc",
    ".aws/**",
    ".azure/**",
    ".docker/**",
    ".gnupg/**",
    ".kube/**",
    ".ssh/**",
    "*.jks",
    "*.kdbx",
    "*.key",
    "*.keystore",
    "*.p12",
    "*.pem",
    "*.pfx",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "id_rsa",
    "credentials",
    "credentials.ini",
    "credentials.json",
    "credentials.toml",
    "credentials.yaml",
    "credentials.yml",
    "secret",
    "secret.ini",
    "secret.json",
    "secret.toml",
    "secret.yaml",
    "secret.yml",
    "secrets",
    "secrets.ini",
    "secrets.json",
    "secrets.toml",
    "secrets.yaml",
    "secrets.yml",
];

/// Leaves out what looks like a secret, and these paths below the project.
fn without(hidden: &[&Path]) -> Vec<String> {
    let secrets = SECRETS.map(|name| format!(":(exclude,icase,glob)**/{name}"));
    let hidden = hidden
        .iter()
        .map(|path| format!(":(exclude,literal){}", path.display()));
    secrets.into_iter().chain(hidden).collect()
}

/// Files that suggest a secret and are not in Git, in a directory of a repository.
/// What Git has is in every clone anyway, and hiding it would look like a change.
pub fn untracked_secrets(directory: &Path) -> Result<Vec<PathBuf>, String> {
    if !directory.ancestors().any(|path| path.join(".git").exists()) {
        return Ok(Vec::new());
    }
    let top = run(git(directory).args(["rev-parse", "--show-toplevel"]), None)?;
    let top = Path::new(top.trim_end_matches('\n'));
    let names = run(
        git(top)
            .args(["ls-files", "--others", "-z", "--"])
            .args(SECRETS.map(|name| format!(":(icase,glob)**/{name}"))),
        None,
    )?;
    let names = names.split_terminator('\0');
    Ok(names.map(|name| top.join(name)).collect())
}

/// The files that Git knows or would add, in the project or in a worktree of it.
pub enum Files {
    Project(PathBuf),
    Worktree(Worktree),
}

impl Files {
    pub fn of(project: &Path, worktree: Option<&Path>) -> Result<Self, String> {
        Ok(match worktree {
            Some(path) => Self::Worktree(Worktree::open(project, path)?),
            None => Self::Project(project.into()),
        })
    }

    pub fn root(&self) -> &Path {
        match self {
            Self::Project(path) => path,
            Self::Worktree(tree) => &tree.path,
        }
    }

    fn project(&self) -> &Path {
        match self {
            Self::Project(path) => path,
            Self::Worktree(tree) => &tree.project,
        }
    }

    fn git(&self) -> Command {
        match self {
            Self::Project(path) => git(path),
            Self::Worktree(tree) => tree.git(),
        }
    }

    /// Arguments for a path, without secrets and what is below `hidden`. The path
    /// from a model is a path and no pattern.
    fn scope(&self, path: &str, hidden: &[PathBuf]) -> Vec<String> {
        let hidden: Vec<_> = hidden
            .iter()
            .filter_map(|path| path.strip_prefix(self.project()).ok())
            .collect();
        let mut scope = vec!["--".into(), format!(":(literal){path}")];
        scope.extend(without(&hidden));
        scope
    }

    /// The files outside of `hidden`.
    pub fn list(&self, path: &str, hidden: &[PathBuf]) -> Result<Vec<String>, String> {
        let options = ["--cached", "--others", "--exclude-standard", "-z"];
        let scope = self.scope(path, hidden);
        let names = run(self.git().arg("ls-files").args(options).args(scope), None)?;
        Ok(names.split_terminator('\0').map(Into::into).collect())
    }

    /// Matching lines outside of `hidden`, up to `limit` bytes, and whether there are more.
    pub fn search(
        &self,
        pattern: &str,
        path: &str,
        hidden: &[PathBuf],
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(String, bool), String> {
        let failed = |error: io::Error| format!("git: {error}");
        let options = ["-nIE", "--untracked", "--no-color", "--no-textconv"];
        let mut child = self
            .git()
            .arg("grep")
            .args(options)
            .args(["-e", pattern])
            .args(self.scope(path, hidden))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let mut found = Vec::new();
        let mut output = child.stdout.take().expect("piped");
        let mut buffer = [0; 8192];
        while found.len() <= limit && !cancelled() {
            match output.read(&mut buffer).map_err(failed)? {
                0 => break,
                read => found.extend_from_slice(&buffer[..read]),
            }
        }
        if found.len() > limit {
            // Only whole lines, unless the first one is too long already.
            let end = found[..limit].iter().rposition(|byte| *byte == b'\n');
            found.truncate(end.map_or(limit, |end| end + 1));
            let _ = child.kill();
            let _ = child.wait();
            return Ok((String::from_utf8_lossy(&found).into_owned(), true));
        }
        if cancelled() {
            let _ = child.kill();
        }
        drop(output);
        let output = child.wait_with_output().map_err(failed)?;
        // 1 means that nothing was found.
        if !matches!(output.status.code(), Some(0 | 1)) {
            let error = String::from_utf8_lossy(&output.stderr);
            return Err(format!("git: {}", error.trim()));
        }
        Ok((String::from_utf8_lossy(&found).into_owned(), false))
    }
}

/// What one commit changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub files: usize,
    pub added: usize,
    pub removed: usize,
    /// Removed lines that somebody else wrote since the base commit.
    pub rewrote_other: usize,
    /// Removed lines that the same author wrote since the base commit.
    pub rewrote_own: usize,
    /// Why the rewritten lines are not all counted.
    pub uncounted: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Worktree {
    pub path: PathBuf,
    /// Also names the branch.
    pub name: String,
    project: PathBuf,
    git_directory: PathBuf,
}

impl Worktree {
    /// Check `base` out into a new directory below `parent`.
    pub fn create(project: &Path, parent: &Path, name: &str, base: &str) -> Result<Self, String> {
        // A worktree has the whole repository, which is more than the user gave.
        if !run(git(project).args(["rev-parse", "--show-prefix"]), None)?
            .trim()
            .is_empty()
        {
            return Err(
                "the project is a folder inside a Git repository, so agents can only \
                        read it; to let them write, the user must give them the repository's \
                        top folder"
                    .into(),
            );
        }
        let base = format!("{base}^{{commit}}");
        let base = run(
            git(project).args([
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &base,
            ]),
            None,
        )
        .map_err(|_| "the project has no such commit")?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis());
        let name = format!("{name}-{stamp:x}");
        let path = parent.join(&name);
        run(
            git(project)
                .args(["worktree", "add", "--quiet", "--detach"])
                .arg(&path)
                .arg(base.trim()),
            None,
        )?;
        Self::open(project, &path)
    }

    /// Files in it may come from a model, so nothing in it says where Git's own
    /// data is.
    pub fn open(project: &Path, path: &Path) -> Result<Self, String> {
        let name = path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or("invalid worktree name")?;
        let common = run(
            git(project).args(["rev-parse", "--path-format=absolute", "--git-common-dir"]),
            None,
        )?;
        let git_directory = Path::new(common.trim_end_matches('\n'))
            .join("worktrees")
            .join(name);
        if !git_directory.is_dir() || !path.is_dir() {
            return Err("the worktree was removed".into());
        }
        Ok(Self {
            path: path.into(),
            name: name.into(),
            project: project.into(),
            git_directory,
        })
    }

    fn git(&self) -> Command {
        let mut command = git(&self.path);
        command
            .arg("--git-dir")
            .arg(&self.git_directory)
            .arg("--work-tree")
            .arg(&self.path);
        command
    }

    /// The first branch and those that take over when the user has one in use.
    fn branches(&self) -> impl Iterator<Item = String> {
        let first = format!("{PREFIX}{}", self.name);
        let more = (2..).map({
            let first = first.clone();
            move |number| format!("{first}-{number}")
        });
        std::iter::once(first).chain(more)
    }

    fn tip(&self, branch: &str) -> Option<String> {
        let name = format!("refs/heads/{branch}");
        let found = run(
            self.git().args(["rev-parse", "--verify", "--quiet", &name]),
            None,
        );
        found.ok().map(|commit| commit.trim().to_owned())
    }

    /// The branch that has the last commit.
    pub fn branch(&self) -> String {
        let head = self.head().ok();
        let mut existing = self
            .branches()
            .map_while(|branch| Some((self.tip(&branch)?, branch)));
        let current = existing.find(|(tip, _)| Some(tip) == head.as_ref());
        current.map_or_else(|| format!("{PREFIX}{}", self.name), |(_, branch)| branch)
    }

    /// Put a commit on a branch. One that the user moved or has checked out stays
    /// as it is, and another one takes over.
    fn advance(&self, before: &str, commit: &str) -> Result<(), String> {
        let trees = run(
            git(&self.project).args(["worktree", "list", "--porcelain"]),
            None,
        )?;
        let free = |branch: &str, tip: Option<&str>| match tip {
            None => true,
            Some(tip) => {
                let used = format!("branch refs/heads/{branch}");
                tip == before && !trees.lines().any(|line| line == used)
            }
        };
        for branch in self.branches() {
            let tip = self.tip(&branch);
            if free(&branch, tip.as_deref()) {
                // Git refuses if the user moved it in the meantime.
                let name = format!("refs/heads/{branch}");
                let old = tip.unwrap_or_else(|| "0".repeat(commit.len()));
                return run(self.git().args(["update-ref", &name, commit, &old]), None).map(drop);
            }
        }
        unreachable!("there is always a next name")
    }

    /// What Git ignores in the worktree. A directory of only such files is one entry.
    pub fn ignored(&self) -> Result<Vec<String>, String> {
        let options = [
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ];
        let names = run(self.git().arg("ls-files").args(options), None)?;
        Ok(names.split_terminator('\0').map(Into::into).collect())
    }

    /// Let `HEAD` name this commit again and no branch, without touching files.
    /// Whether it did not.
    pub fn detach(&self, commit: &str) -> Result<bool, String> {
        let attached = run(self.git().args(["symbolic-ref", "--quiet", "HEAD"]), None).is_ok();
        if !attached && self.head()? == commit {
            return Ok(false);
        }
        let options = ["update-ref", "--no-deref", "HEAD", commit];
        run(self.git().args(options), None).map(|_| true)
    }

    pub fn head(&self) -> Result<String, String> {
        Ok(run(self.git().args(["rev-parse", "HEAD"]), None)?
            .trim()
            .into())
    }

    /// Commit everything and move the branch. `None` if nothing changed.
    pub fn commit(&self, author: &str, message: &str) -> Result<Option<String>, String> {
        self.stage()?;
        if run(self.git().args(["diff", "--cached", "--name-only"]), None)?.is_empty() {
            return Ok(None);
        }
        let before = self.head()?;
        run(
            self.git()
                .env("GIT_AUTHOR_NAME", author)
                .env("GIT_AUTHOR_EMAIL", "phenix-ai@localhost")
                .env("GIT_COMMITTER_NAME", author)
                .env("GIT_COMMITTER_EMAIL", "phenix-ai@localhost")
                .args([
                    "commit",
                    "--quiet",
                    "--no-verify",
                    "--no-gpg-sign",
                    "-F",
                    "-",
                ]),
            Some(message),
        )?;
        let commit = self.head()?;
        self.advance(&before, &commit)?;
        Ok(Some(commit))
    }

    /// Remember the files as they are, without changing `HEAD`, a branch or what is
    /// staged. Each call adds a commit, so the log names every step. Leaves out new
    /// files that are large or look like a secret, and repositories in this one.
    /// The caller makes sure that nothing else writes here.
    pub fn save(&self, message: &str) -> Result<(), String> {
        let index = self.git_directory.join("saved-index");
        // A program that ended in the middle may have left them.
        let _ = fs::remove_file(self.git_directory.join("saved-index.lock"));
        let _ = fs::remove_file(&index);
        let real = self.git_directory.join("index");
        fs::copy(&real, &index)
            .and_then(|_| fs::metadata(&real)?.modified())
            // Git reads a file again if it changed when the index was written.
            .and_then(|time| {
                fs::File::options()
                    .write(true)
                    .open(&index)?
                    .set_modified(time)
            })
            .map_err(|error| error.to_string())?;
        let git = || {
            let mut command = self.git();
            command.env("GIT_INDEX_FILE", &index);
            command
        };
        let names = run(
            self.git()
                .args([
                    "ls-files",
                    "--others",
                    "--exclude-standard",
                    "-z",
                    "--",
                    ".",
                ])
                .args(without(&[])),
            None,
        )?;
        let small = |name: &&str| {
            let found = fs::symlink_metadata(self.path.join(name));
            // Git ends the name of a repository with a slash.
            !name.ends_with('/') && found.is_ok_and(|file| file.len() <= SAVED_SIZE)
        };
        let new: Vec<_> = names.split_terminator('\0').filter(small).collect();
        run(git().args(["add", "--update", "--", "."]), None)?;
        if !new.is_empty() {
            run(
                git()
                    .args(["--literal-pathspecs", "add"])
                    .args(["--pathspec-from-file=-", "--pathspec-file-nul"]),
                Some(&new.join("\0")),
            )?;
        }
        let tree = run(git().arg("write-tree"), None)?;
        let before = format!("{SAVED}^{{commit}}");
        let before = ["rev-parse", "--verify", "--quiet", &before];
        let before = run(self.git().args(before), None).or_else(|_| self.head())?;
        let commit = run(
            self.git()
                .envs([
                    ("GIT_AUTHOR_NAME", "Phenix"),
                    ("GIT_COMMITTER_NAME", "Phenix"),
                ])
                .env("GIT_AUTHOR_EMAIL", "phenix-ai@localhost")
                .env("GIT_COMMITTER_EMAIL", "phenix-ai@localhost")
                .args(["commit-tree", "--no-gpg-sign", tree.trim(), "-p"])
                .arg(before.trim()),
            Some(message),
        )?;
        // A garbage collection in the project sees the log of this ref, not the ref.
        let options = ["update-ref", "--no-deref", "--create-reflog", SAVED];
        run(self.git().args(options).arg(commit.trim()), None).map(drop)
    }

    pub fn stage(&self) -> Result<(), String> {
        run(self.git().args(["add", "--all", "--", "."]), None).map(drop)
    }

    /// Undo everything since [`Self::stage`], but keep ignored files such as
    /// build caches.
    pub fn restore(&self) -> Result<(), String> {
        run(
            self.git().args(["checkout-index", "--all", "--force"]),
            None,
        )?;
        run(self.git().args(["clean", "-ffdq"]), None).map(drop)
    }

    fn diff(&self, options: &[&str], from: &str, to: &str) -> Result<String, String> {
        run(
            self.git()
                .args(["diff", "--no-color", "--no-ext-diff", "--no-textconv"])
                .args(["--no-renames", "--ignore-submodules=all"])
                // The user's settings must not change what is parsed here.
                .args(["--src-prefix=a/", "--dst-prefix=b/"])
                .arg("--inter-hunk-context=0")
                .args(options)
                .args([from, to]),
            None,
        )
    }

    pub fn patch(&self, from: &str, to: &str) -> Result<String, String> {
        self.diff(&[], from, to)
    }

    /// Paths that differ, one per file.
    pub fn files(&self, from: &str, to: &str) -> Result<Vec<String>, String> {
        let names = self.diff(&["--name-only", "-z"], from, to)?;
        Ok(names.split_terminator('\0').map(Into::into).collect())
    }

    pub fn summary(&self, from: &str, to: &str) -> Result<String, String> {
        Ok(self.diff(&["--stat=100"], from, to)?.trim_end().into())
    }

    /// Measure the change from `from` to `to`, made by `author`. Lines count as
    /// rewritten if they were written after `base`.
    pub fn change(&self, base: &str, from: &str, to: &str, author: &str) -> Result<Change, String> {
        let mut change = Change::default();
        let range = format!("{base}..{from}");
        let log = run(
            self.git()
                .args(["log", "--no-show-signature", "--format=%H%x09%an", &range]),
            None,
        )?;
        let authors: BTreeMap<_, _> = log.lines().filter_map(|l| l.split_once('\t')).collect();
        let patch = self.diff(&["--unified=0"], from, to)?;
        let mut removed: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let mut file = None;
        // Lines of the current hunk still to come. They may look like headers.
        let mut body = 0;
        for line in patch.lines() {
            if body > 0 {
                if !line.starts_with('\\') {
                    body -= 1;
                }
                continue;
            }
            if line.starts_with("diff --git ") {
                change.files += 1;
                file = None;
            } else if let Some(name) = line.strip_prefix("--- a/") {
                // Git ends a name that contains a space with a tab.
                file = Some(name.trim_end_matches('\t'));
            } else if let Some((old, new)) = hunk(line) {
                change.removed += old.1;
                change.added += new.1;
                body = old.1 + new.1;
                if let (Some(file), 1..) = (file, old.1) {
                    let range = format!("-L{},+{}", old.0, old.1);
                    removed.entry(file).or_default().push(range);
                }
            }
        }
        if authors.is_empty() {
            return Ok(change);
        }
        for (file, ranges) in removed {
            // `blame.ignoreRevsFile` may name a file that this project does not have,
            // and then Git fails. It cannot be unset, only not read.
            let blame = run(
                self.git()
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .args(["blame", "--porcelain"])
                    .args(ranges)
                    .args([from, "--", file]),
                None,
            );
            let blame = match blame {
                Ok(blame) => blame,
                // The project's own settings can have it, too. The work matters more
                // than its statistics.
                Err(error) => {
                    change.uncounted = Some(error);
                    break;
                }
            };
            for line in blame.lines().filter(|line| !line.starts_with('\t')) {
                let commit = line.split(' ').next().unwrap_or_default();
                match authors.get(commit) {
                    Some(other) if *other == author => change.rewrote_own += 1,
                    Some(_) => change.rewrote_other += 1,
                    None => {}
                }
            }
        }
        Ok(change)
    }

    /// Whether the user's checkout contains this commit.
    pub fn is_merged(&self, commit: &str) -> bool {
        let mut command = git(&self.project);
        command.args(["merge-base", "--is-ancestor", commit, "HEAD"]);
        run(&mut command, None).is_ok()
    }

    pub fn project(&self) -> &Path {
        &self.project
    }

    /// Remove a worktree that was never used. It has no branch yet.
    pub fn discard(self) {
        let _ = run(
            git(&self.project)
                .args(["worktree", "remove", "--force"])
                .arg(&self.path),
            None,
        );
    }
}

/// Start and length of the old and the new side.
fn hunk(line: &str) -> Option<((usize, usize), (usize, usize))> {
    let (old, rest) = line.strip_prefix("@@ -")?.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let side = |text: &str| {
        let (start, length) = text.split_once(',').unwrap_or((text, "1"));
        Some((start.parse().ok()?, length.parse().ok()?))
    };
    Some((side(old)?, side(new)?))
}

/// Whether this branch exists and the checkout does not contain it.
pub fn is_open(project: &Path, branch: &str) -> bool {
    let branch = format!("refs/heads/{branch}");
    let mut exists = git(project);
    exists.args(["rev-parse", "--verify", "--quiet", &branch]);
    let mut merged = git(project);
    merged.args(["merge-base", "--is-ancestor", &branch, "HEAD"]);
    run(&mut exists, None).is_ok() && run(&mut merged, None).is_err()
}

/// Whether the checkout has changes that a new worktree will not contain.
pub fn has_changes(project: &Path) -> bool {
    run(git(project).args(["status", "--porcelain"]), None).is_ok_and(|text| !text.is_empty())
}

/// Remove worktrees that nobody used for two weeks. Git refuses if one has
/// uncommitted files, and the branches stay.
pub fn prune(project: &Path, parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        // Every commit in a worktree writes this file.
        let used = Worktree::open(project, &entry.path())
            .and_then(|tree| {
                fs::metadata(tree.git_directory.join("index")).map_err(|e| e.to_string())
            })
            .and_then(|index| index.modified().map_err(|error| error.to_string()));
        if used.is_ok_and(|used| used.elapsed().is_ok_and(|age| age > KEEP)) {
            let _ = run(
                git(project).args(["worktree", "remove"]).arg(entry.path()),
                None,
            );
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A repository with one commit, and a directory for worktrees.
    pub fn project(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("phenix-git-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let project = root.join("project");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("file"), "one\ntwo\nthree\n").unwrap();
        run(git(&project).args(["init", "--quiet"]), None).unwrap();
        run(git(&project).args(["add", "."]), None).unwrap();
        let identity = ["-c", "user.name=user", "-c", "user.email=user@localhost"];
        run(
            git(&project).args(identity).args([
                "commit",
                "--quiet",
                "--no-gpg-sign",
                "-m",
                "start",
            ]),
            None,
        )
        .unwrap();
        (project, root.join("trees"))
    }

    #[test]
    fn a_worktree_measures_who_rewrote_whom_and_leaves_the_checkout_alone() {
        let (project, trees) = project("churn");
        for setting in ["diff.noprefix=true", "diff.interHunkContext=9"] {
            let (name, value) = setting.split_once('=').unwrap();
            run(git(&project).args(["config", name, value]), None).unwrap();
        }
        let tree = Worktree::create(&project, &trees, "work", "HEAD").unwrap();
        let base = tree.head().unwrap();
        assert_eq!(tree.commit("a", "nothing").unwrap(), None);
        let write = |text: &str| fs::write(tree.path.join("file"), text).unwrap();
        write("one\nA\nB\nthree\n");
        fs::write(tree.path.join("-- odd"), "-- x\n++ y\n").unwrap();
        let first = tree.commit("a", "first").unwrap().unwrap();
        let change = tree.change(&base, &base, &first, "a").unwrap();
        assert_eq!((change.files, change.added, change.removed), (2, 4, 1));
        assert_eq!((change.rewrote_own, change.rewrote_other), (0, 0));
        write("one\nA\nC\nthree\n");
        fs::write(tree.path.join("-- odd"), "++ y\n").unwrap();
        let second = tree.commit("b", "second").unwrap().unwrap();
        let change = tree.change(&base, &first, &second, "b").unwrap();
        assert_eq!((change.rewrote_own, change.rewrote_other), (0, 2));
        write("A\nD\nthree\n");
        let third = tree.commit("b", "third").unwrap().unwrap();
        let change = tree.change(&base, &second, &third, "b").unwrap();
        // `one` was there before.
        assert_eq!((change.removed, change.rewrote_own), (2, 1));
        assert_eq!(change.uncounted, None);
        // Git's blame fails with this.
        let missing = ["config", "blame.ignoreRevsFile", ".git-blame-ignore-revs"];
        run(git(&project).args(missing), None).unwrap();
        let change = tree.change(&base, &second, &third, "b").unwrap();
        assert_eq!((change.removed, change.rewrote_own), (2, 0));
        assert!(change.uncounted.unwrap().contains(".git-blame-ignore-revs"));

        assert_eq!(
            fs::read_to_string(project.join("file")).unwrap(),
            "one\ntwo\nthree\n"
        );
        assert!(!has_changes(&project));
        let branch = run(git(&project).args(["rev-parse", &tree.branch()]), None).unwrap();
        assert_eq!(branch.trim(), third);
        // Works again from the path alone, whatever the files say.
        fs::write(tree.path.join(".git"), "gitdir: /nowhere\n").unwrap();
        let again = Worktree::open(&project, &tree.path).unwrap();
        assert_eq!(again.head().unwrap(), third);
        assert!(Worktree::create(&project, &trees, "x", "--help").is_err());
        let folder = project.join("folder");
        fs::create_dir(&folder).unwrap();
        let refused = Worktree::create(&folder, &trees, "x", "HEAD").unwrap_err();
        assert!(refused.contains("top folder"), "{refused}");
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_branch_that_the_user_has_in_use_stays_as_it_is() {
        let (project, trees) = project("branches");
        let tree = Worktree::create(&project, &trees, "work", "HEAD").unwrap();
        let commit = |text: &str| {
            fs::write(tree.path.join("file"), text).unwrap();
            let commit = tree.commit("a", text).unwrap().unwrap();
            assert_eq!(tree.tip(&tree.branch()), Some(commit.clone()));
            (tree.branch(), commit)
        };
        let (first, one) = commit("1");
        run(git(&project).args(["checkout", "--quiet", &first]), None).unwrap();
        let (second, _) = commit("2");
        assert_eq!(second, format!("{first}-2"));
        assert_eq!(tree.tip(&first), Some(one.clone()));
        assert!(!has_changes(&project));
        assert_eq!(commit("3").0, second);
        // The user goes back to an earlier state.
        run(
            git(&project).args(["branch", "--force", &second, &one]),
            None,
        )
        .unwrap();
        assert_eq!(commit("4").0, format!("{first}-3"));
        assert_eq!(tree.tip(&second), Some(one));
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn saved_files_come_back_and_nothing_else_changes() {
        let (project, trees) = project("save");
        let tree = Worktree::create(&project, &trees, "work", "HEAD").unwrap();
        let write = |name: &str, text: &str| fs::write(tree.path.join(name), text).unwrap();
        let saved = |name: &str| {
            let name = format!("worktree/saved:{name}");
            run(tree.git().args(["show", &name]), None)
        };
        let state = || {
            let refs = run(git(&project).args(["for-each-ref"]), None).unwrap();
            (
                tree.head().unwrap(),
                refs,
                tree.patch("--cached", "HEAD").unwrap(),
            )
        };
        let before = state();
        // As long as before and in the same second.
        write("file", "one\ntwo\nTHREE\n");
        write("new", "new");
        write(".env", "password");
        let large = fs::File::create(tree.path.join("large")).unwrap();
        large.set_len(SAVED_SIZE + 1).unwrap();
        // Git cannot add a repository without a commit.
        run(git(&tree.path).args(["init", "--quiet", "other"]), None).unwrap();
        tree.save("first").unwrap();
        assert_eq!(saved("file").unwrap(), "one\ntwo\nTHREE\n");
        assert_eq!(saved("new").unwrap(), "new");
        for name in [".env", "large", "other"] {
            assert!(saved(name).is_err(), "{name}");
        }
        assert_eq!(state(), before);

        fs::remove_file(tree.path.join("new")).unwrap();
        fs::write(tree.git_directory.join("saved-index"), "damaged").unwrap();
        fs::write(tree.git_directory.join("saved-index.lock"), "").unwrap();
        run(git(&project).args(["gc", "--quiet", "--prune=now"]), None).unwrap();
        tree.save("second").unwrap();
        assert!(saved("new").is_err());
        let first = run(tree.git().args(["show", "worktree/saved~1:new"]), None);
        assert_eq!(first.unwrap(), "new");
        // The user can also remove what only logs name.
        let expire = ["reflog", "expire", "--expire=now", "--all"];
        run(git(&project).args(expire), None).unwrap();
        run(git(&project).args(["gc", "--quiet", "--prune=now"]), None).unwrap();
        tree.save("third").unwrap();
        assert_eq!(saved("file").unwrap(), "one\ntwo\nTHREE\n");
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn restore_removes_what_a_check_left_behind() {
        let (project, trees) = project("restore");
        let tree = Worktree::create(&project, &trees, "work", "HEAD").unwrap();
        fs::write(tree.path.join("new"), "new").unwrap();
        tree.stage().unwrap();
        fs::write(tree.path.join("file"), "damaged").unwrap();
        fs::write(tree.path.join("new"), "damaged").unwrap();
        fs::write(tree.path.join("junk"), "junk").unwrap();
        tree.restore().unwrap();
        assert_eq!(fs::read_to_string(tree.path.join("new")).unwrap(), "new");
        assert!(
            fs::read_to_string(tree.path.join("file"))
                .unwrap()
                .starts_with("one")
        );
        assert!(!tree.path.join("junk").exists());
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }
}
