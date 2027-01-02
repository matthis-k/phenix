//! Tools that the user grants with options of `run`, and access to files that
//! sessions get in other ways.
use crate::ToolApproval;
use phenix_agent::harness::Environment;
use phenix_kernel::CallbackError;
use phenix_launcher::clap::ArgMatches;
use phenix_plugin::{Contribution, PluginSet};
use serde_json::Value;
use std::{collections::BTreeMap, fs::File};

/// A directory that the user granted.
pub struct Directory<'a> {
    pub root: &'a File,
    /// The grant allows only to read files in it, and nothing else.
    pub only_read: bool,
}

/// What the options of one plugin allow.
pub trait ToolGrant {
    /// Tells this grant from others. A stored session is
    /// only opened with the same grants. The host stores only a digest.
    fn identity(&self) -> Value;
    /// The project directory, if this grant has one.
    fn directory(&self) -> Option<Directory<'_>> {
        None
    }
    /// Add the tools for one session.
    fn add(&self, tools: Environment) -> Result<Environment, CallbackError>;
}

type Open = fn(&ArgMatches) -> Result<Option<Box<dyn ToolGrant>>, CallbackError>;

/// Reads the options that a plugin adds to `run` with
/// [`phenix_launcher::Options`]. `None` means that the user set none of them.
#[derive(Clone, Copy)]
pub struct ToolOptions {
    id: &'static str,
    open: Open,
}

impl ToolOptions {
    pub fn new(id: &'static str, open: Open) -> Self {
        Self { id, open }
    }
}

impl Contribution for ToolOptions {
    const KIND: &'static str = "agent.tool-options";
    fn id(&self) -> &str {
        self.id
    }
}

/// Every tool grant of one run.
#[derive(Default)]
pub struct Grants(BTreeMap<String, Box<dyn ToolGrant>>);

impl Grants {
    pub fn open(set: &PluginSet, options: &ArgMatches) -> Result<Self, CallbackError> {
        let mut grants = Self::default();
        for snapshot in set.snapshots() {
            for (_, kind, id) in snapshot.keys() {
                if kind != ToolOptions::KIND {
                    continue;
                }
                let Some(tools) = snapshot.get::<ToolOptions>(id) else {
                    continue;
                };
                if let Some(grant) = (tools.open)(options)? {
                    grants.add(id, grant)?;
                }
            }
        }
        Ok(grants)
    }

    pub fn add(&mut self, id: &str, grant: Box<dyn ToolGrant>) -> Result<(), CallbackError> {
        if grant.directory().is_some() && self.directory().is_some() {
            return Err("two plugins grant a project directory".into());
        }
        if self.0.insert(id.to_owned(), grant).is_some() {
            return Err(format!("tool options {id:?} are provided twice").into());
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the only grant is to read files in a directory.
    pub fn only_directory(&self) -> Option<&File> {
        let directory = self.directory()?;
        (self.0.len() == 1 && directory.only_read).then_some(directory.root)
    }

    pub fn directory(&self) -> Option<Directory<'_>> {
        self.0.values().find_map(|grant| grant.directory())
    }

    pub fn identity(&self) -> Value {
        let grants = self.0.iter();
        Value::Object(
            grants
                .map(|(id, grant)| (id.clone(), grant.identity()))
                .collect(),
        )
    }

    pub fn tools(&self) -> Result<Environment, CallbackError> {
        self.0
            .values()
            .try_fold(Environment::new(), |tools, grant| grant.add(tools))
    }
}

/// How a session may use the files in a directory.
pub enum FileAccess {
    Read,
    /// Read, except what the check refuses. It receives the argument of a call.
    ReadUnless(Box<dyn Fn(&str) -> bool + Send + Sync>),
    /// Each read or listing needs the consent that the approval describes.
    ApprovedRead(ToolApproval),
    /// Read, create and edit files.
    Write,
    /// Also create directories and delete files, while the check permits it.
    /// Only for a worktree of this program.
    Worktree(Box<dyn Fn() -> bool + Send + Sync>),
}

type AddFiles = fn(Environment, &File, FileAccess) -> Result<Environment, CallbackError>;

/// The tools for files in a directory. `run` uses them for sessions that work
/// on their own and for chats that may ask before a read.
#[derive(Clone, Copy)]
pub struct FileTools {
    add: AddFiles,
}

impl FileTools {
    pub fn new(add: AddFiles) -> Self {
        Self { add }
    }

    /// The file tools of the loaded plugins.
    pub fn find(set: &PluginSet) -> Result<Self, &'static str> {
        set.snapshots()
            .find_map(|snapshot| snapshot.get::<Self>(Self::ID).map(|tools| *tools))
            .ok_or("no plugin provides file tools")
    }

    const ID: &str = "files";

    pub fn add(
        &self,
        tools: Environment,
        root: &File,
        access: FileAccess,
    ) -> Result<Environment, CallbackError> {
        (self.add)(tools, root, access)
    }
}

impl Contribution for FileTools {
    const KIND: &'static str = "agent.file-tools";
    fn id(&self) -> &str {
        Self::ID
    }
}
