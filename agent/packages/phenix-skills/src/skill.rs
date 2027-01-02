//! One skill: its description, its instructions and the files beside them.
use crate::Files;
use serde::Deserialize;
use std::{
    fmt::Write as _,
    fs,
    path::{Component, Path, PathBuf},
};

const SKILL: &str = "SKILL.md";
const MAX_FILE: u64 = 256 * 1024;
const MAX_LISTED: usize = 50;

/// Where the files of a skill are.
#[derive(Clone)]
pub enum Folder {
    Directory(PathBuf),
    Embedded(&'static str, Files),
}

/// What the program needs from the front matter. The rest is for others.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Header {
    name: String,
    description: String,
    #[serde(default)]
    disable_model_invocation: bool,
}

#[derive(Clone)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// Only the user starts it, by its name.
    pub only_user: bool,
    instructions: String,
    folder: Folder,
}

impl Folder {
    fn name(&self) -> String {
        match self {
            Self::Directory(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Self::Embedded(name, _) => (*name).into(),
        }
    }

    fn place(&self) -> String {
        match self {
            Self::Directory(path) => path.display().to_string(),
            Self::Embedded(name, _) => format!("the built-in skill {name}"),
        }
    }

    fn read(&self, file: &str) -> Result<String, String> {
        let missing = || format!("the skill has no file {file:?}");
        match self {
            Self::Embedded(_, files) => files
                .iter()
                .find(|(name, _)| *name == file)
                .map(|(_, text)| (*text).to_owned())
                .ok_or_else(missing),
            Self::Directory(path) => {
                let normal = |part| matches!(part, Component::Normal(_));
                if file.is_empty() || !Path::new(file).components().all(normal) {
                    return Err(missing());
                }
                // Nix links files of the user's folder into its store. Any other
                // link that leaves the folder could share a private file.
                let root = path.canonicalize().map_err(|_| missing())?;
                let target = root.join(file).canonicalize().map_err(|_| missing())?;
                if !target.starts_with(&root) && !target.starts_with("/nix/store") {
                    return Err(format!("{file:?} leads out of the skill"));
                }
                let metadata = fs::metadata(&target).map_err(|_| missing())?;
                if !metadata.is_file() {
                    return Err(missing());
                }
                if metadata.len() > MAX_FILE {
                    return Err(format!("{file:?} is larger than {MAX_FILE} bytes"));
                }
                fs::read_to_string(&target).map_err(|error| format!("{file:?}: {error}"))
            }
        }
    }

    /// The files beside `SKILL.md`, without those for other programs.
    fn others(&self) -> Vec<String> {
        let mut found = Vec::new();
        match self {
            Self::Embedded(_, files) => found.extend(files.iter().map(|(name, _)| (*name).into())),
            Self::Directory(path) => walk(path, Path::new(""), &mut found),
        }
        found.retain(|name: &String| !is_known(name));
        found.sort();
        found
    }
}

/// The skill itself, and what only Codex reads.
fn is_known(file: &str) -> bool {
    [SKILL, "agents/openai.yaml"].contains(&file)
}

/// Links to directories are not followed, so this ends.
fn walk(root: &Path, below: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(below))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = below.join(entry.file_name());
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(root, &path, found);
        } else if let Some(path) = path.to_str().filter(|path| !is_known(path)) {
            found.push(path.to_owned());
        }
        if found.len() > MAX_LISTED {
            return;
        }
    }
}

/// The front matter of a skill and the text after it.
fn split(text: &str) -> Option<(&str, &str)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text.strip_prefix("---")?.trim_start_matches([' ', '\r']);
    let rest = rest.strip_prefix('\n')?;
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Some((&rest[..at], &rest[at + line.len()..]));
        }
        at += line.len();
    }
    None
}

fn in_name(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'
}

/// What may be skills that a message starts: a line begins with `/` and the name.
pub fn started(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.lines();
    lines.filter_map(|line| {
        let line = line.trim_start().strip_prefix('/')?;
        let end = line.find(|c| !in_name(c)).unwrap_or(line.len());
        // Not a path or another word.
        let word = line[end..].starts_with(|c: char| c == '/' || c == '_' || c.is_alphanumeric());
        (end > 0 && !word).then(|| &line[..end])
    })
}

/// Many published skills have a description with an unquoted `: `, which is no
/// valid YAML. Other programs accept it, so take such lines as they are.
fn header(text: &str) -> Result<Header, serde_yaml_ng::Error> {
    serde_yaml_ng::from_str(text).or_else(|error| {
        let quoted = text.lines().map(|line| match line.split_once(": ") {
            Some((key, value)) if key.chars().all(in_name) && value.contains(": ") => {
                format!("{key}: {}\n", serde_json::Value::from(value.trim()))
            }
            _ => format!("{line}\n"),
        });
        serde_yaml_ng::from_str(&quoted.collect::<String>()).map_err(|_| error)
    })
}

impl Skill {
    pub fn read(folder: Folder) -> Result<Self, String> {
        let failed = |problem: String| format!("{}: {problem}", folder.place());
        let text = folder.read(SKILL).map_err(failed)?;
        let (front, instructions) =
            split(&text).ok_or_else(|| failed(format!("{SKILL} has no front matter")))?;
        let header = header(front).map_err(|error| failed(error.to_string()))?;
        if header.name.is_empty()
            || !header.name.chars().all(in_name)
            || header.name != folder.name()
        {
            let problem =
                "the name has lowercase letters, digits and -, and is also that of the folder";
            return Err(failed(problem.into()));
        }
        // It is part of a list with one line for each skill.
        let words: Vec<_> = header.description.split_whitespace().collect();
        if words.is_empty() {
            return Err(failed("the description is empty".into()));
        }
        Ok(Self {
            name: header.name,
            description: words.join(" "),
            only_user: header.disable_model_invocation,
            instructions: instructions.trim().to_owned(),
            folder,
        })
    }

    /// What a model gets when it loads the skill.
    pub fn load(&self) -> Result<String, String> {
        let mut text = self.instructions.clone();
        let others = self.folder.others();
        if !others.is_empty() {
            let more = if others.len() > MAX_LISTED {
                " and more"
            } else {
                ""
            };
            let shown = &others[..others.len().min(MAX_LISTED)];
            let _ = write!(
                text,
                "\n\n[Other files of this skill, to load with `file` when needed: {}{more}",
                shown.join(", ")
            );
            if let Folder::Directory(path) = &self.folder {
                let _ = write!(text, ". Commands find them in {}", path.display());
            }
            text.push_str(".]");
        }
        Ok(text)
    }

    pub fn file(&self, file: &str) -> Result<String, String> {
        self.folder.read(file.strip_prefix("./").unwrap_or(file))
    }
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    skills: Vec<PathBuf>,
}

/// The skill folders in a directory.
pub fn folders(root: &Path) -> Result<Vec<Folder>, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", root.display());
    let manifest = root.join(".claude-plugin/plugin.json");
    if manifest.exists() {
        let text = fs::read(&manifest).map_err(failed)?;
        let found: Manifest = serde_json::from_slice(&text)
            .map_err(|error| format!("{}: {error}", manifest.display()))?;
        let inside = |part| matches!(part, Component::Normal(_) | Component::CurDir);
        if let Some(path) = found
            .skills
            .iter()
            .find(|path| !path.components().all(inside))
        {
            return Err(format!("{path:?} leads out of {}", root.display()));
        }
        if !found.skills.is_empty() {
            let skills = found.skills.iter();
            return Ok(skills
                .map(|path| Folder::Directory(root.join(path)))
                .collect());
        }
    }
    let root = match root.join("skills") {
        skills if manifest.exists() => skills,
        _ => root.to_owned(),
    };
    let mut paths = Vec::new();
    for entry in fs::read_dir(&root).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.join(SKILL).exists() {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths.into_iter().map(Folder::Directory).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &'static str) -> Result<Skill, String> {
        let files = Box::leak(Box::new([(SKILL, text), ("more.md", "more")]));
        Skill::read(Folder::Embedded("a-skill", files))
    }

    #[test]
    fn a_published_header_is_read_as_yaml() {
        let skill = read(
            "---\r\nname: a-skill\r\ndescription: \"Say \\\"hi\\\": now\"\r\nargument-hint: \"x\"\r\n\
             metadata:\r\n  credits: me\r\ndisable-model-invocation: true\r\n---\r\n\r\nDo it.\r\n---\r\n",
        )
        .unwrap();
        assert_eq!(skill.description, "Say \"hi\": now");
        assert!(skill.only_user);
        let text = skill.load().unwrap();
        assert!(text.starts_with("Do it."), "{text}");
        assert!(text.contains("needed: more.md.]"), "{text}");
        assert_eq!(skill.file("./more.md").unwrap(), "more");
        let folded = read("---\nname: a-skill\ndescription: >\n  One\n  two.\n---\nx").unwrap();
        assert_eq!(folded.description, "One two.");
        assert!(!folded.only_user);
        let loose = read("---\nname: a-skill\ndescription: Use when: x\n---\nx").unwrap();
        assert_eq!(loose.description, "Use when: x");
    }

    #[test]
    fn a_line_of_a_message_starts_a_skill() {
        let text = "/one, now\n see /two\n  /three\n/four/five\n/six_x\n/Seven\n/";
        assert_eq!(started(text).collect::<Vec<_>>(), ["one", "three"]);
    }

    #[test]
    fn a_broken_skill_says_what_is_wrong() {
        for (text, problem) in [
            ("Do it.", "no front matter"),
            ("---\nname: a-skill\n", "no front matter"),
            ("---\nname: a-skill\n---\n", "description"),
            (
                "---\nname: other\ndescription: x\n---\n",
                "that of the folder",
            ),
            ("---\nname: a-skill\ndescription: ' '\n---\n", "empty"),
        ] {
            let error = read(text).err().unwrap();
            assert!(error.contains(problem), "{error}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn files_stay_in_the_folder_of_the_skill() {
        let root = std::env::temp_dir().join(format!("phenix-skill-files-{}", std::process::id()));
        let folder = root.join("a-skill");
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(root.join("private"), "secret").unwrap();
        fs::write(
            folder.join(SKILL),
            "---\nname: a-skill\ndescription: x\n---\nDo it.",
        )
        .unwrap();
        fs::write(folder.join("sub/more.md"), "more").unwrap();
        std::os::unix::fs::symlink(root.join("private"), folder.join("link")).unwrap();
        let skill = Skill::read(Folder::Directory(folder)).unwrap();
        assert_eq!(skill.file("sub/more.md").unwrap(), "more");
        assert!(
            skill
                .load()
                .unwrap()
                .contains("link, sub/more.md. Commands")
        );
        let outside = root.join("private").display().to_string();
        for file in [
            "",
            "../private",
            "link",
            "sub",
            "sub/../../private",
            &outside,
        ] {
            assert!(skill.file(file).is_err(), "{file}");
        }
        for index in 0..MAX_LISTED {
            fs::write(root.join(format!("a-skill/sub/{index}")), "").unwrap();
        }
        assert!(skill.load().unwrap().contains(" and more"));
        fs::remove_dir_all(root).unwrap();
    }
}
