//! Skills: instructions for one kind of work, which a model loads when it
//! needs them. They use the open Agent Skills format, a folder with a
//! `SKILL.md`, so published skills work without changes.
//!
//! - [`skills`] gives chats and agents the tool that loads them, and adds a
//!   command that lists them.
//! - A [`Collection`] brings skills. Any plugin can contribute one. [`directory`]
//!   is a plugin for a folder of skills, for example of a published set.
//!
//! The user's own folders come first: a skill there stands in for one of the
//! same name from a collection.
mod library;
mod session;
mod skill;

use library::Library;
use phenix_launcher::{Command, Error, clap};
use phenix_plugin::{Contribution, Failure, PluginInstance, PluginSet, Registrar};
use phenix_sessions::SessionExtension;
use serde::Deserialize;
use skill::Folder;
use std::{collections::BTreeSet, path::PathBuf, process::ExitCode};

/// Files of a skill by their path in its folder.
pub type Files = &'static [(&'static str, &'static str)];

#[derive(Clone)]
enum Source {
    Directory(PathBuf),
    Embedded(&'static [(&'static str, Files)]),
}

/// Skills that a plugin brings.
#[derive(Clone)]
pub struct Collection {
    id: String,
    source: Source,
    replaces: BTreeSet<String>,
}

impl Collection {
    /// Skills compiled into the program, as pairs of their name and their files.
    /// One of the files is `SKILL.md`.
    pub fn embedded(id: impl Into<String>, skills: &'static [(&'static str, Files)]) -> Self {
        Self::new(id, Source::Embedded(skills))
    }

    /// The folders with a `SKILL.md` in this one. If it is a Claude Code plugin,
    /// the skills that its manifest names.
    pub fn directory(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self::new(id, Source::Directory(path.into()))
    }

    fn new(id: impl Into<String>, source: Source) -> Self {
        Self {
            id: id.into(),
            source,
            replaces: BTreeSet::new(),
        }
    }

    /// Stand in for these skills of other collections. Without this, two
    /// collections with a skill of the same name are an error.
    pub fn replacing(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.replaces.extend(names.into_iter().map(Into::into));
        self
    }

    fn folders(&self) -> Result<Vec<Folder>, String> {
        match &self.source {
            Source::Directory(path) => skill::folders(path),
            Source::Embedded(skills) => Ok(skills
                .iter()
                .map(|(name, files)| Folder::Embedded(name, files))
                .collect()),
        }
    }
}

impl Contribution for Collection {
    const KIND: &'static str = "agent.skills";
    fn id(&self) -> &str {
        &self.id
    }
}

/// A collection alone is a plugin.
impl PluginInstance for Collection {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        registrar.add(self.clone())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DirectoryOptions {
    id: String,
    path: PathBuf,
    #[serde(default)]
    replaces: BTreeSet<String>,
}

/// Plugin entry point: the skills in a folder.
pub fn directory(options: &str) -> Result<impl PluginInstance + use<>, Error> {
    let options: DirectoryOptions = serde_json::from_str(options)?;
    Ok(Collection::directory(options.id, options.path).replacing(options.replaces))
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    /// Folders of the user, which may be missing. The first one with a skill of
    /// some name wins. `~/` is the home directory.
    user: Vec<PathBuf>,
    /// The kinds of started sessions that get skills. The user's chats always do.
    kinds: BTreeSet<String>,
}

struct SkillsPlugin(Options);

impl PluginInstance for SkillsPlugin {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        SessionExtension::new("skills", session::Skills::new(self.0.clone()))
            .contribute(registrar)?;
        let user = self.0.user.clone();
        let clap = clap::Command::new("skills");
        let command = Command::with_args(clap, move |args: SkillsArgs, plugins| {
            show(&args, &Library::new(plugins, &user)?)
        });
        registrar.add(command.check(check))
    }
}

/// Plugin entry point: `session.skills`.
pub fn skills(options: &str) -> Result<impl PluginInstance + use<>, Error> {
    Ok(SkillsPlugin(serde_json::from_str(options)?))
}

/// The collections must work on their own; what the user has cannot stop the
/// program.
fn check(plugins: &PluginSet) -> Result<(), String> {
    let library = Library::new(plugins, &[])?;
    match library.broken().first() {
        Some(problem) => Err(problem.clone()),
        None => Ok(()),
    }
}

#[derive(clap::Args)]
#[command(about = "List the skills, or show what a model gets from one")]
struct SkillsArgs {
    name: Option<String>,
}

fn show(args: &SkillsArgs, library: &Library) -> Result<ExitCode, Error> {
    match &args.name {
        Some(name) => println!("{}", library.find(name)?.load()?),
        None => {
            println!("Used by the model where they fit:\n{}", library.automatic());
            print!("Started by you, or proposed to you:\n{}", library.of_user());
            for problem in library.broken() {
                eprintln!("left out: {problem}");
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
