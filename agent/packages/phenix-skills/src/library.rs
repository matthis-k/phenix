//! All skills of a program: those of the user and those of the collections.
use crate::{Collection, skill::Skill};
use phenix_plugin::{Contribution, PluginSet};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::{Path, PathBuf},
};

pub struct Library {
    skills: BTreeMap<String, Skill>,
    broken: Vec<String>,
}

fn home(path: &Path) -> PathBuf {
    match (path.strip_prefix("~"), std::env::home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_owned(),
    }
}

/// The collections of the loaded plugins.
pub fn collections(set: &PluginSet) -> Vec<Collection> {
    let mut found = Vec::new();
    for snapshot in set.snapshots() {
        for (_, kind, id) in snapshot.keys() {
            if kind == Collection::KIND {
                found.extend(snapshot.get::<Collection>(id).map(|one| (*one).clone()));
            }
        }
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

impl Library {
    pub fn new(set: &PluginSet, user: &[PathBuf]) -> Result<Self, String> {
        Self::of(&collections(set), user)
    }

    pub fn of(collections: &[Collection], user: &[PathBuf]) -> Result<Self, String> {
        let mut library = Self {
            skills: BTreeMap::new(),
            broken: Vec::new(),
        };
        let mut from: BTreeMap<String, &Collection> = BTreeMap::new();
        for collection in collections {
            for skill in library.read(collection.folders()?) {
                if let Some(other) = from.get(&skill.name) {
                    let (this, that) = (
                        collection.replaces.contains(&skill.name),
                        other.replaces.contains(&skill.name),
                    );
                    if this == that {
                        return Err(format!(
                            "the skill {:?} is in the collections {:?} and {:?}",
                            skill.name, other.id, collection.id
                        ));
                    }
                    if that {
                        continue;
                    }
                }
                from.insert(skill.name.clone(), collection);
                library.skills.insert(skill.name.clone(), skill);
            }
        }
        // The first folder wins, so it comes last.
        for path in user.iter().rev().map(|path| home(path)) {
            if !path.exists() {
                continue;
            }
            match crate::skill::folders(&path) {
                Ok(folders) => {
                    for skill in library.read(folders) {
                        library.skills.insert(skill.name.clone(), skill);
                    }
                }
                Err(problem) => library.broken.push(problem),
            }
        }
        Ok(library)
    }

    /// One broken skill does not take the others away.
    fn read(&mut self, folders: Vec<crate::skill::Folder>) -> Vec<Skill> {
        let mut skills = Vec::new();
        for folder in folders {
            match Skill::read(folder) {
                Ok(skill) => skills.push(skill),
                Err(problem) => self.broken.push(problem),
            }
        }
        skills
    }

    pub fn broken(&self) -> &[String] {
        &self.broken
    }

    pub fn find(&self, name: &str) -> Result<&Skill, String> {
        self.skills
            .get(name)
            .ok_or_else(|| format!("there is no skill {name:?}"))
    }

    /// The skills that a model may choose, one line for each.
    pub fn automatic(&self) -> String {
        lines(self.skills.values().filter(|skill| !skill.only_user))
    }

    /// The others, which the user starts.
    pub fn of_user(&self) -> String {
        lines(self.skills.values().filter(|skill| skill.only_user))
    }

    /// The skills that the user started in a message: a line begins with `/`
    /// and the name.
    pub fn started(&self, text: &str) -> BTreeSet<String> {
        text.lines()
            .filter_map(|line| line.trim_start().strip_prefix('/'))
            .filter_map(|line| line.split_whitespace().next())
            .filter(|name| self.skills.contains_key(*name))
            .map(str::to_owned)
            .collect()
    }
}

fn lines<'a>(skills: impl IntoIterator<Item = &'a Skill>) -> String {
    let mut text = String::new();
    for skill in skills {
        let _ = writeln!(text, "- {}: {}", skill.name, skill.description);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Files;

    const A: Files = &[("SKILL.md", "---\nname: a\ndescription: first\n---\none")];
    const OTHER_A: Files = &[("SKILL.md", "---\nname: a\ndescription: second\n---\ntwo")];
    const BROKEN: Files = &[("SKILL.md", "text")];

    #[test]
    fn a_name_belongs_to_one_collection_unless_one_replaces_it() {
        let first = Collection::embedded("first", &[("a", A), ("b", BROKEN)]);
        let second = Collection::embedded("second", &[("a", OTHER_A)]);
        let error = Library::of(&[first.clone(), second.clone()], &[]).err();
        assert!(error.unwrap().contains(r#""first" and "second""#));
        let replacing = second.replacing(["a"]);
        for order in [
            [first.clone(), replacing.clone()],
            [replacing.clone(), first.clone()],
        ] {
            let library = Library::of(&order, &[]).unwrap();
            assert_eq!(library.find("a").unwrap().load().unwrap(), "two");
            assert_eq!(library.broken().len(), 1);
        }
        let twice = first.replacing(["a"]);
        assert!(Library::of(&[twice, replacing], &[]).is_err());
    }

    #[test]
    fn folders_of_the_user_win_and_may_be_missing() {
        let root = std::env::temp_dir().join(format!("phenix-user-skills-{}", std::process::id()));
        for (folder, name, text) in [("x", "a", "mine"), ("y", "a", "later"), ("y", "c", "new")] {
            let folder = root.join(folder).join(name);
            std::fs::create_dir_all(&folder).unwrap();
            let text = format!("---\nname: {name}\ndescription: d\n---\n{text}");
            std::fs::write(folder.join("SKILL.md"), text).unwrap();
        }
        let user = ["x", "y", "missing"].map(|name| root.join(name));
        let library = Library::of(&[Collection::embedded("one", &[("a", A)])], &user).unwrap();
        assert_eq!(library.find("a").unwrap().load().unwrap(), "mine");
        assert_eq!(library.find("c").unwrap().load().unwrap(), "new");
        assert!(library.broken().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_manifest_names_the_skills_of_a_plugin() {
        let root = std::env::temp_dir().join(format!("phenix-manifest-{}", std::process::id()));
        for name in ["a", "draft"] {
            let folder = root.join("skills").join(name);
            std::fs::create_dir_all(&folder).unwrap();
            let text = format!("---\nname: {name}\ndescription: d\n---\n");
            std::fs::write(folder.join("SKILL.md"), text).unwrap();
        }
        let names = |manifest: &str| {
            std::fs::create_dir_all(root.join(".claude-plugin")).unwrap();
            std::fs::write(root.join(".claude-plugin/plugin.json"), manifest).unwrap();
            let library = Library::of(&[Collection::directory("p", &root)], &[])?;
            Ok::<_, String>(library.skills.into_keys().collect::<Vec<_>>())
        };
        assert_eq!(names(r#"{"skills": ["./skills/a"]}"#).unwrap(), ["a"]);
        assert_eq!(names("{}").unwrap(), ["a", "draft"]);
        assert!(names(r#"{"skills": ["../skills/a"]}"#).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
