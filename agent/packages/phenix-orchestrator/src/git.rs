//! Private Git worktrees. The user's checkout and branches never change: a
//! worktree has a detached HEAD, and its commits appear on a branch
//! `phenix/<name>` that the user can merge.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const PREFIX: &str = "phenix/";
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

/// What one commit changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub files: usize,
    pub added: usize,
    pub removed: usize,
    /// Removed lines that somebody else wrote since the base commit.
    pub rewrote_other: usize,
    /// Removed lines that the same author wrote since the base commit.
    pub rewrote_own: usize,
}

/// A piece of a change. Clients compute the same list from Git, so they notice
/// what an explanation leaves out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hunk {
    pub path: String,
    /// First line and number of lines.
    pub old: (usize, usize),
    pub new: (usize, usize),
    /// With the headers of the file if it is the first one there.
    #[serde(skip)]
    pub text: String,
}

impl Hunk {
    fn new(path: &str, (old, new): ((usize, usize), (usize, usize))) -> Self {
        Self {
            path: path.into(),
            old,
            new,
            text: String::new(),
        }
    }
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

    pub fn branch(&self) -> String {
        format!("{PREFIX}{}", self.name)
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
        let branch = format!("refs/heads/{}", self.branch());
        // Do not move a branch that the user changed.
        let old = run(
            self.git()
                .args(["rev-parse", "--verify", "--quiet", &branch]),
            None,
        );
        if old.map_or(true, |old| old.trim() == before) {
            run(self.git().args(["update-ref", &branch, &commit]), None)?;
        }
        Ok(Some(commit))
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
                .args(options)
                .args([from, to]),
            None,
        )
    }

    pub fn patch(&self, from: &str, to: &str) -> Result<String, String> {
        self.diff(&[], from, to)
    }

    pub fn summary(&self, from: &str, to: &str) -> Result<String, String> {
        Ok(self.diff(&["--stat=100"], from, to)?.trim_end().into())
    }

    /// Measure the change from `from` to `to`, made by `author`. Lines count as
    /// rewritten if they were written after `base`.
    pub fn change(&self, base: &str, from: &str, to: &str, author: &str) -> Result<Change, String> {
        let mut change = Change::default();
        let range = format!("{base}..{from}");
        let log = run(self.git().args(["log", "--format=%H%x09%an", &range]), None)?;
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
            let blame = run(
                self.git()
                    .args(["blame", "--porcelain"])
                    .args(ranges)
                    .args([from, "--", file]),
                None,
            )?;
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

    /// Every part of the change from `from` to `to`, in Git's order. Nothing is
    /// left out: a change without lines, such as a new mode or a binary file, is
    /// a hunk of zero lines.
    pub fn hunks(&self, from: &str, to: &str) -> Result<Vec<Hunk>, String> {
        let diff = |options: &[&str]| {
            let mut command = self.git();
            command
                .args(["diff", "--no-color", "--no-ext-diff", "--no-textconv"])
                .args([
                    "--find-renames=50%",
                    "-l1000",
                    "--submodule=short",
                    "--ignore-submodules=none",
                    "--unified=3",
                ])
                .args(["--inter-hunk-context=0", "--diff-algorithm=histogram"])
                .args(["--indent-heuristic", "--no-relative", "-O/dev/null"])
                .args(options)
                .args([from, to]);
            run(&mut command, None)
        };
        let names = diff(&["--name-status", "-z"])?;
        let mut names = names.split_terminator('\0');
        let mut paths = Vec::new();
        while let (Some(status), Some(path)) = (names.next(), names.next()) {
            if status.starts_with('R') {
                paths.push(names.next().ok_or("git: unexpected names")?);
                continue;
            }
            paths.push(path);
            // Git shows a file that became a link as removed and added.
            if status == "T" {
                paths.push(path);
            }
        }
        let patch = diff(&["--patch"])?;
        let mut paths = paths.into_iter();
        let mut hunks: Vec<Hunk> = Vec::new();
        for line in patch.split_inclusive('\n') {
            // Lines of a file begin with a space, `+`, `-` or `\`.
            if line.starts_with("diff --git ") {
                let path = paths.next().ok_or("git: unexpected patch")?;
                hunks.push(Hunk::new(path, ((0, 0), (0, 0))));
            }
            let last = hunks.last_mut().ok_or("git: unexpected patch")?;
            match hunk(line) {
                Some(sides) if last.new == (0, 0) && last.old == (0, 0) => {
                    (last.old, last.new) = sides;
                }
                Some(sides) => {
                    let path = last.path.clone();
                    hunks.push(Hunk::new(&path, sides));
                }
                None => {}
            }
            let last = hunks.last_mut().expect("not empty");
            last.text.push_str(line);
        }
        Ok(hunks)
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
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
    }

    #[test]
    fn hunks_name_every_change_also_those_without_lines() {
        let (project, trees) = project("hunks");
        let tree = Worktree::create(&project, &trees, "work", "HEAD").unwrap();
        let base = tree.head().unwrap();
        let lines = |first: &str| format!("{first}\n{}last\n", "same\n".repeat(20));
        fs::write(tree.path.join("a b"), lines("diff --git a/x b/x")).unwrap();
        fs::write(tree.path.join("empty"), "").unwrap();
        fs::write(tree.path.join("binary"), b"\0\x01").unwrap();
        fs::write(tree.path.join("link"), "text\n").unwrap();
        let first = tree.commit("a", "first").unwrap().unwrap();
        let of = |hunks: Vec<Hunk>| {
            let parts = hunks
                .into_iter()
                .map(|hunk| (hunk.path, hunk.old, hunk.new));
            parts.collect::<Vec<_>>()
        };
        let named = |path: &str, old, new| (path.to_owned(), old, new);
        let none = (0, 0);
        assert_eq!(
            of(tree.hunks(&base, &first).unwrap()),
            [
                named("a b", none, (1, 22)),
                named("binary", none, none),
                named("empty", none, none),
                named("link", none, (1, 1)),
            ]
        );
        let changed = lines("other").replace("last", "end");
        fs::write(tree.path.join("a b"), changed).unwrap();
        fs::remove_file(tree.path.join("link")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("empty", tree.path.join("link")).unwrap();
        let second = tree.commit("a", "second").unwrap().unwrap();
        let hunks = tree.hunks(&first, &second).unwrap();
        assert!(hunks[0].text.contains("+other") && !hunks[0].text.contains("+end"));
        assert_eq!(
            of(hunks),
            [
                named("a b", (1, 4), (1, 4)),
                named("a b", (19, 4), (19, 4)),
                named("link", (1, 1), none),
                named("link", none, (1, 1)),
            ]
        );
        fs::rename(tree.path.join("a b"), tree.path.join("c")).unwrap();
        let third = tree.commit("a", "third").unwrap().unwrap();
        let hunks = tree.hunks(&second, &third).unwrap();
        assert!(hunks[0].text.contains("\nrename from a b\n"));
        assert_eq!(of(hunks), [named("c", none, none)]);
        assert!(!tree.is_merged(&first) && tree.is_merged(&base));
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
