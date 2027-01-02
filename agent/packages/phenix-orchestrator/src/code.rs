//! Tools that look at the whole project: search, and where the code is large or
//! deeply nested. Git says which files belong to it.
use crate::{
    git,
    tools::{self, offer},
};
use phenix_graph::ContractValue;
use phenix_kernel::CallbackError;
use phenix_sessions::{Access, Context, Files, Parts, SessionPlugin};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write as _,
    fs,
    path::{Component, Path, PathBuf},
};

const FOUND: usize = 32 * 1024;
const LINE: usize = 240;
/// Larger files are data or generated.
const FILE: u64 = 1024 * 1024;
const LISTED: usize = 40;

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.code-search")]
struct Search {
    #[serde(default)]
    pattern: String,
    #[serde(default)]
    path: String,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.code-size")]
struct Size {
    #[serde(default)]
    path: String,
}

/// A path below the project, `.` for all of it.
fn below(path: &str) -> Result<&str, String> {
    let inside = |part| matches!(part, Component::Normal(_) | Component::CurDir);
    match path {
        "" => Ok("."),
        path if Path::new(path).components().all(inside) => Ok(path),
        _ => Err("the path is relative to the project and stays in it".into()),
    }
}

/// How large and how nested a text is.
#[derive(Debug, PartialEq, Eq)]
struct Measure {
    lines: usize,
    /// The levels of indentation of all lines together. Says nothing about
    /// languages, but grows with branches, loops and nested functions.
    nesting: usize,
    deepest: usize,
    /// The first line with the deepest level.
    at: usize,
}

fn measure(text: &str) -> Measure {
    let lines = || {
        text.lines()
            .enumerate()
            .filter(|line| !line.1.trim().is_empty())
    };
    let indent = |line: &str| {
        let tabs = line.bytes().take_while(|byte| *byte == b'\t').count();
        let spaces = line[tabs..]
            .bytes()
            .take_while(|byte| *byte == b' ')
            .count();
        (tabs, spaces)
    };
    // The most frequent step to the right is one level.
    let mut steps = [0; 9];
    let mut before = 0;
    for (_, line) in lines() {
        let (_, spaces) = indent(line);
        if let Some(count) = spaces
            .checked_sub(before)
            .and_then(|step| steps.get_mut(step))
        {
            *count += 1;
        }
        before = spaces;
    }
    let unit = (2..steps.len()).rev().max_by_key(|step| steps[*step]);
    let unit = unit.filter(|step| steps[*step] > 0).unwrap_or(4);
    let mut found = Measure {
        lines: 0,
        nesting: 0,
        deepest: 0,
        at: 1,
    };
    for (index, line) in lines() {
        let (tabs, spaces) = indent(line);
        let level = tabs + spaces / unit;
        found.lines += 1;
        found.nesting += level;
        if level > found.deepest {
            (found.deepest, found.at) = (level, index + 1);
        }
    }
    found
}

fn size(root: &Path, files: &[String], cancelled: &dyn Fn() -> bool) -> String {
    let mut measured = Vec::new();
    for file in files {
        if cancelled() {
            break;
        }
        let path = root.join(file);
        let regular = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= FILE);
        let text = regular.then(|| fs::read(&path).ok()).flatten();
        // Binary files are no text.
        if let Some(text) = text.and_then(|bytes| String::from_utf8(bytes).ok()) {
            measured.push((file, measure(&text)));
        }
    }
    let lines: usize = measured.iter().map(|(_, found)| found.lines).sum();
    measured.sort_by_key(|(file, found)| (std::cmp::Reverse(found.nesting), *file));
    let mut text = format!(
        "{} text files with {lines} lines that are not blank. The files with the most nesting \
         first. Nesting adds up the indentation of all lines, so it hints at complexity and \
         does not prove it.\n\nnesting  lines  deepest level (line)  file",
        measured.len()
    );
    for (file, found) in measured.iter().take(LISTED) {
        let _ = write!(
            text,
            "\n{:7}  {:5}  {} ({})  {file}",
            found.nesting, found.lines, found.deepest, found.at
        );
    }
    if let Some(more) = measured.len().checked_sub(LISTED).filter(|more| *more > 0) {
        let _ = write!(text, "\n{more} more files. Give a path to see them.");
    }
    text
}

fn search(found: &str, more: bool) -> String {
    let mut text = String::new();
    for line in found.lines() {
        text.push_str(&line[..line.floor_char_boundary(LINE)]);
        text.push_str(if line.len() > LINE { "…\n" } else { "\n" });
    }
    if text.is_empty() {
        text.push_str("nothing found");
    }
    if more {
        text.push_str("There is more. Use a narrower pattern or a path.");
    }
    text
}

/// Give the user's own chat these tools, too. Without them a model lists folder
/// after folder and reads whole files to find a name.
pub struct ChatSearch;

impl SessionPlugin for ChatSearch {
    fn extend(&self, context: &Context, parts: Parts) -> Result<Parts, CallbackError> {
        match context.session.parent {
            Some(_) => Ok(parts),
            None => offer_in(context, None, parts),
        }
    }
}

/// Give a session that can read the project these tools, too.
pub fn offer_code(context: &Context, parts: Parts) -> Result<Parts, CallbackError> {
    match &context.session.files {
        Files::None => Ok(parts),
        Files::Project => offer_in(context, None, parts),
        Files::Worktree(path) => offer_in(context, Some(path.clone()), parts),
    }
}

fn offer_in(
    context: &Context,
    root: Option<PathBuf>,
    parts: Parts,
) -> Result<Parts, CallbackError> {
    let Some(project) = context.service.project() else {
        return Ok(parts);
    };
    let project = project.path.clone();
    let permissions = context.service.permissions();
    let permissions = match context.session.parent {
        None => permissions.chats.clone(),
        Some(_) => permissions.of_agents(),
    };
    let rules = permissions.files.iter();
    let rules = rules.filter(|(_, access)| **access == Access::None);
    let mut hidden: Vec<PathBuf> = rules.map(|(path, _)| path.clone()).collect();
    if permissions.hides(&project) {
        // The rule may be for a folder above it.
        hidden.push(project.clone());
    }
    let files = move || git::Files::of(&project, root.as_deref());
    let path = || {
        (
            "path",
            tools::text("A file or directory. Empty: the whole project"),
            false,
        )
    };
    let (searched, unseen) = (files.clone(), hidden.clone());
    let parts = offer(
        parts,
        "code-search",
        "Search the project's files for a pattern. Returns path:line:text. Files that look like \
         secrets are left out.",
        &[
            ("pattern", tools::text("Extended regular expression"), true),
            path(),
        ],
        move |Search { pattern, path }, cancelled| {
            if pattern.is_empty() {
                return Err("give a pattern".into());
            }
            let (found, more) =
                searched()?.search(&pattern, below(&path)?, &unseen, FOUND, cancelled)?;
            Ok(search(&found, more).into())
        },
    )?;
    offer(
        parts,
        "code-size",
        "Measure the project's files: lines and nesting, the most nested files first. Shows \
         where complex code may be. Files that look like secrets are left out.",
        &[path()],
        move |Size { path }, cancelled| {
            let files = files()?;
            let listed = files.list(below(&path)?, &hidden)?;
            Ok(size(files.root(), &listed, cancelled).into())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nesting_counts_levels_and_not_columns() {
        let wide = "a\n    b\n        c\n\n    d\n";
        let expected = Measure {
            lines: 4,
            nesting: 4,
            deepest: 2,
            at: 3,
        };
        assert_eq!(measure(wide), expected);
        assert_eq!(measure(&wide.replace("    ", "  ")), expected);
        assert_eq!(measure(&wide.replace("    ", "\t")), expected);
        assert_eq!(measure("").lines, 0);
    }

    #[test]
    fn search_and_size_stay_in_the_project() {
        let (path, _) = git::tests::project("code");
        fs::write(path.join("new.rs"), "fn a() {\n    needle();\n}\n").unwrap();
        fs::write(path.join(".gitignore"), "ignored\n").unwrap();
        fs::write(path.join("ignored"), "needle\n").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", path.join("link")).unwrap();
        let files = git::Files::of(&path, None).unwrap();
        let find =
            |pattern: &str, limit| files.search(pattern, ".", &[], limit, &|| false).unwrap();
        assert_eq!(
            find("need.e", 99),
            ("new.rs:2:    needle();\n".into(), false)
        );
        assert_eq!(find("no such", 99), (String::new(), false));
        assert_eq!(find("root:", 99), (String::new(), false));
        assert!(find(".", 5).1);
        fs::create_dir_all(path.join("deep/.ssh")).unwrap();
        for secret in [".env", "deep/.env.local", "deep/.ssh/config", "Key.PEM"] {
            fs::write(path.join(secret), "password\n").unwrap();
            let found = files
                .search("password", secret, &[], 99, &|| false)
                .unwrap();
            assert_eq!(found, (String::new(), false), "{secret}");
        }
        fs::write(path.join("credentials.rs"), "password\n").unwrap();
        assert_eq!(find("password", 99).0, "credentials.rs:1:password\n");
        assert!(files.search("(", ".", &[], 99, &|| false).is_err());
        let listed = files.list(".", &[path.join("credentials.rs")]).unwrap();
        // Neither secrets nor what the user hides.
        assert_eq!(listed, [".gitignore", "link", "new.rs", "file"]);
        // A project can be a folder in a repository.
        let folder = git::Files::of(&path.join("deep"), None).unwrap();
        fs::write(path.join("deep/a"), "password\n").unwrap();
        let unseen = |hidden: &str| {
            let hidden = [path.join(hidden)];
            let found = folder.search("password", ".", &hidden, 99, &|| false);
            assert_eq!(
                folder.list(".", &hidden).unwrap().is_empty(),
                found.as_ref().unwrap().0.is_empty()
            );
            found.unwrap().0.is_empty()
        };
        assert!(unseen("deep/a") && unseen("deep") && !unseen("a"));
        let text = size(&path, &listed, &|| false);
        assert!(text.contains("1      3  1 (2)  new.rs"), "{text}");
        assert!(
            !text.contains("link") && !text.contains("ignored\n"),
            "{text}"
        );
        for outside in ["../x", "/etc", "a/../../x"] {
            assert!(below(outside).is_err(), "{outside}");
        }
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
