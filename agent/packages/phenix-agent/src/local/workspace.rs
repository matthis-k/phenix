//! Linux workspace reads use the kernel's single-operation beneath-root
//! resolution, not canonicalize followed by open. The host grants a root
//! directory handle; no client cwd or model-supplied absolute path is used.
use crate::tools::Tool;
use phenix_plugin::{Failure, PluginInstance, Registrar};
use rustix::fs::{Dir, Mode, OFlags, ResolveFlags, openat2};

pub mod edit;
use std::{
    fmt::Write as _,
    fs::File,
    io::{BufRead, BufReader, Read},
    path::{Component, Path},
};

pub const WORKSPACE: &str = "readable-workspace";
pub const READ: &str = "workspace-read";
pub const LIST: &str = "workspace-list";

const MAX_BYTES: usize = 128 * 1024;
const MAX_ENTRIES: usize = 512;

type Approval = std::sync::Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

pub struct Workspace {
    root: File,
    approval: Option<Approval>,
}

impl Workspace {
    pub fn new(root: File) -> Result<Self, String> {
        if !root.metadata().map_err(|e| e.to_string())?.is_dir() {
            return Err("workspace grant must be a directory".into());
        }
        Ok(Self {
            root,
            approval: None,
        })
    }

    /// Require a host decision for each read or listing. The host can
    /// consume a single-use permit for the exact operation and argument.
    pub fn with_approval(
        mut self,
        check: impl Fn(&str, &str) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.approval = Some(std::sync::Arc::new(check));
        self
    }

    fn approve(&self, tool: &str, argument: &str) -> Result<(), String> {
        let denied = self
            .approval
            .as_ref()
            .is_some_and(|check| !check(tool, argument));
        if denied {
            return Err("project access denied".into());
        }
        Ok(())
    }

    fn directory(&self, path: &str) -> Result<File, String> {
        self.open_flags(path, OFlags::RDONLY | OFlags::DIRECTORY)
    }

    fn open_flags(&self, path: &str, flags: OFlags) -> Result<File, String> {
        if path.is_empty()
            || path.len() > 4096
            || path.chars().any(char::is_control)
            || (path != "."
                && !Path::new(path)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_))))
        {
            return Err("expected a relative workspace path".into());
        }
        let flags = flags | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = openat2(
            &self.root,
            path,
            flags,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
        )
        .map_err(|e| format!("workspace open failed: {e}"))?;
        Ok(File::from(fd))
    }

    /// Read a file, or only some of its lines: `src/lib.rs:20-80`. See
    /// [`numbered`] for the line numbers in the result.
    pub fn read(&self, wanted: &str) -> Result<String, String> {
        // The user approves the whole argument.
        self.approve(READ, wanted)?;
        let (path, lines) = match lines(wanted) {
            Some((path, first, last)) => (path, Some((first, last))),
            None => (wanted, None),
        };
        let file = self.open_flags(path, OFlags::RDONLY)?;
        let metadata = file.metadata().map_err(|e| e.to_string())?;
        if !metadata.is_file() {
            return Err("expected a regular file".into());
        }
        if let Some((first, last)) = lines {
            return Ok(numbered(
                &passage(BufReader::new(file), first, last)?,
                first,
            ));
        }
        if metadata.len() > MAX_BYTES as u64 {
            return Err("the file is too large; read some of its lines, such as PATH:1-400".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("workspace file exceeds byte limit".into());
        }
        let text = String::from_utf8(bytes).map_err(|_| "workspace file is not UTF-8")?;
        Ok(numbered(&text, 1))
    }

    pub fn list(&self, path: &str) -> Result<String, String> {
        self.approve(LIST, path)?;
        let directory = self.directory(path)?;
        let dir = Dir::new(directory).map_err(|e| e.to_string())?;
        let mut names = Vec::new();
        let mut bytes = 0;
        for entry in dir {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_str().map_err(|_| "non-UTF8 entry")?;
            if matches!(name, "." | "..") {
                continue;
            }
            let name = format!("{name:?}");
            bytes += name.len() + 1;
            if names.len() >= MAX_ENTRIES || bytes > MAX_BYTES {
                return Err("workspace directory exceeds listing limit".into());
            }
            names.push(name);
        }
        names.sort_unstable();
        Ok(names.join("\n"))
    }
}

/// Split `PATH:FIRST-LAST`.
fn lines(wanted: &str) -> Option<(&str, usize, usize)> {
    let (path, range) = wanted.rsplit_once(':')?;
    let (first, last) = range.split_once('-')?;
    Some((path, first.parse().ok()?, last.parse().ok()?))
}

/// Put its number before every tenth line, and before the first one of a part.
/// Without numbers, models read parts of a file again only to learn where a
/// line is. Numbering every line would make source code about a tenth longer.
fn numbered(text: &str, first: usize) -> String {
    let mut result = String::with_capacity(text.len() + text.len() / 64);
    for (number, line) in (first..).zip(text.split_inclusive('\n')) {
        if number % 10 == 0 || (number == first && first > 1) {
            let _ = write!(result, "{number}|");
        }
        result.push_str(line);
    }
    result
}

fn passage(mut file: impl BufRead, first: usize, last: usize) -> Result<String, String> {
    if first == 0 || last < first {
        return Err("lines count from 1, and the last one is not before the first".into());
    }
    let mut text = String::new();
    let mut number = 0;
    let mut line = Vec::new();
    while number < last {
        line.clear();
        let limit = MAX_BYTES as u64 + 1;
        let read = file
            .by_ref()
            .take(limit)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        number += 1;
        if read as u64 == limit || (number >= first && text.len() + read > MAX_BYTES) {
            return Err("these lines exceed the limit of 128 KiB".into());
        }
        if number >= first {
            text.push_str(std::str::from_utf8(&line).map_err(|_| "workspace file is not UTF-8")?);
        }
    }
    if number < first {
        return Err(format!("the file has only {number} lines"));
    }
    Ok(text)
}

/// Both tools use the same capability without exposing its directory handle.
/// This plugin can be placed in any host-selected environment.
pub struct ReadWorkspace;

impl PluginInstance for ReadWorkspace {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        Tool::with_resource(READ, WORKSPACE, |workspace: &Workspace, path: String| {
            workspace.read(&path)
        })
        .description(
            "Read a UTF-8 file relative to the granted workspace root (128 KiB max), or only some \
             of its lines: src/lib.rs:20-80. Every tenth line starts with its number and a bar, \
             such as 40|, which are not in the file. Count from there to name a line; you need \
             not read lines again that you already have.",
        )
        .register(registrar)?;
        Tool::with_resource(LIST, WORKSPACE, |workspace: &Workspace, path: String| {
            workspace.list(&path)
        })
        .description("List sorted quoted names in a workspace directory; use . for root")
        .register(registrar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn reads_and_lists_beneath_granted_handle_without_following_links() {
        let parent =
            std::env::temp_dir().join(format!("phenix-workspace-test-{}", std::process::id()));
        let root = parent.join("root");
        fs::create_dir(&parent).unwrap();
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("nested/text"), "contents").unwrap();
        fs::write(parent.join("outside"), "private").unwrap();
        symlink(parent.join("outside"), root.join("link")).unwrap();
        symlink(&parent, root.join("escape")).unwrap();
        let workspace = Workspace::new(File::open(&root).unwrap()).unwrap();
        assert_eq!(workspace.read("nested/text").unwrap(), "contents");
        assert_eq!(
            workspace.list(".").unwrap(),
            "\"escape\"\n\"link\"\n\"nested\""
        );
        for path in [
            "../outside",
            "/etc/passwd",
            "link",
            "escape/outside",
            "nested",
            "",
        ] {
            assert!(workspace.read(path).is_err(), "{path}");
        }
        assert!(workspace.list("escape").is_err());
        fs::write(root.join("large"), vec![b'x'; MAX_BYTES + 1]).unwrap();
        assert!(workspace.read("large").is_err());
        assert!(workspace.read("large:1-1").is_err());
        fs::write(root.join("lines"), "1\n2\n3\n4").unwrap();
        for (range, text) in [("1-1", "1\n"), ("2-3", "2|2\n3\n"), ("4-99", "4|4")] {
            assert_eq!(workspace.read(&format!("lines:{range}")).unwrap(), text);
        }
        for wrong in ["lines:0-1", "lines:3-2", "lines:5-6", "../outside:1-1"] {
            assert!(workspace.read(wrong).is_err(), "{wrong}");
        }
        fs::write(root.join("many"), "line\n".repeat(MAX_BYTES)).unwrap();
        assert!(workspace.read("many").is_err());
        assert_eq!(
            workspace.read("many:90000-90001").unwrap(),
            "90000|line\nline\n"
        );
        let text = "\tx\n".repeat(21);
        let marked = numbered(&text, 1);
        let lines: Vec<_> = marked.lines().collect();
        assert_eq!((lines[8], lines[9], lines[19]), ("\tx", "10|\tx", "20|\tx"));
        assert_eq!(marked.replace("10|", "").replace("20|", ""), text);
        fs::rename(&root, parent.join("renamed")).unwrap();
        fs::create_dir(&root).unwrap();
        assert_eq!(workspace.read("nested/text").unwrap(), "contents");
        // The user approves the lines, not only the file.
        let workspace = workspace.with_approval(|_, value| value == "lines:1-1");
        assert!(workspace.read("lines:1-1").is_ok());
        assert!(workspace.read("lines").is_err());
        fs::remove_dir_all(parent).unwrap();
    }
}
