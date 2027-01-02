//! Tools for files and commands on this computer. The user grants each file,
//! directory and command with an option of `run`. The model receives names and
//! relative paths; neither it nor a front end can open another path.
use clap::Args;
use phenix_agent::{
    harness::Environment,
    local::{
        FILES, READ_TEXT, ReadableFiles,
        grant::{file_key, open_grant},
        read_text,
    },
};
use phenix_graph::{ResourceGrant, ValidatedResourceSet};
use phenix_kernel::CallbackError;
use phenix_launcher::{
    Options,
    clap::{ArgMatches, FromArgMatches},
};
use phenix_plugin::{Failure, PluginInstance, Registrar};
use phenix_sessions::{Directory, FileAccess, FileTools, ToolGrant, ToolOptions};
use serde_json::{Value, json};
use std::{collections::BTreeMap, convert::Infallible, fs::File, io, path::Path};

const RUN: &str = "run";
const MAX_FILES: usize = 32;
const MAX_BYTES: usize = 128 * 1024;

fn problem(message: &str) -> CallbackError {
    io::Error::other(message).into()
}

/// Plugin entry point: `tools.files`.
pub fn files() -> Result<impl PluginInstance, Infallible> {
    Ok(Files)
}

/// Plugin entry point: `tools.commands`. It needs the directory options of
/// `tools.files`.
pub fn commands() -> Result<impl PluginInstance, Infallible> {
    Ok(Commands)
}

struct Files;

impl PluginInstance for Files {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        registrar.add(Options::new::<FileOptions>(RUN, "tools.files"))?;
        registrar.add(ToolOptions::new("files", FileGrant::open))?;
        registrar.add(FileTools::new(directory_tools))
    }
}

struct Commands;

impl PluginInstance for Commands {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        registrar.add(Options::new::<CommandOptions>(RUN, "tools.commands"))?;
        registrar.add(ToolOptions::new("commands", CommandGrant::open))
    }
}

#[derive(Args)]
#[group(id = "directory", multiple = false)]
struct DirectoryOptions {
    /// Grant a read-only workspace root.
    #[arg(long)]
    workspace: Option<String>,
    /// Grant a writable workspace root.
    #[arg(long)]
    workspace_write: Option<String>,
}

impl DirectoryOptions {
    fn open(&self) -> io::Result<Option<File>> {
        let Some(path) = self.workspace.as_ref().or(self.workspace_write.as_ref()) else {
            return Ok(None);
        };
        let path = Path::new(path);
        if !path.is_absolute() {
            return Err(io::Error::other("the workspace root must be absolute"));
        }
        open_grant(path, true).map(Some)
    }
}

#[derive(Args)]
struct FileOptions {
    #[command(flatten)]
    directory: DirectoryOptions,
    /// Grant a file as ALIAS=/absolute/path (repeatable).
    #[arg(long, value_name = "ALIAS=PATH")]
    file: Vec<String>,
}

struct FileGrant {
    /// Aliases with the identity of the granted file.
    files: BTreeMap<String, String>,
    file_grant: Option<ResourceGrant>,
    directory: Option<File>,
    writable: bool,
}

impl FileGrant {
    fn open(options: &ArgMatches) -> Result<Option<Box<dyn ToolGrant>>, CallbackError> {
        let options = FileOptions::from_arg_matches(options)?;
        let mut files = BTreeMap::new();
        let mut opened = BTreeMap::new();
        for file in &options.file {
            let (alias, path) = file
                .split_once('=')
                .ok_or_else(|| problem("expected file ALIAS=PATH"))?;
            let path = Path::new(path);
            if alias.is_empty()
                || alias.len() > 64
                || !alias
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                || !path.is_absolute()
                || files.contains_key(alias)
                || files.len() >= MAX_FILES
            {
                return Err(problem("invalid or duplicate file grant"));
            }
            let file = open_grant(path, false)?;
            files.insert(alias.to_owned(), file_key(&file, path)?);
            opened.insert(alias.to_owned(), file);
        }
        let directory = options.directory.open()?;
        if files.is_empty() && directory.is_none() {
            return Ok(None);
        }
        Ok(Some(Box::new(Self {
            files,
            file_grant: (!opened.is_empty())
                .then(|| ResourceGrant::new(FILES, ReadableFiles::new(opened, MAX_BYTES))),
            directory,
            writable: options.directory.workspace_write.is_some(),
        })))
    }
}

impl ToolGrant for FileGrant {
    fn identity(&self) -> Value {
        json!({
            "directory": self.directory.is_some(), "writable": self.writable,
            "files": self.files,
        })
    }

    fn directory(&self) -> Option<Directory<'_>> {
        self.directory.as_ref().map(|root| Directory {
            root,
            only_read: !self.writable && self.files.is_empty(),
        })
    }

    fn add(&self, mut tools: Environment) -> Result<Environment, CallbackError> {
        if let Some(root) = &self.directory {
            let access = if self.writable {
                FileAccess::Write
            } else {
                FileAccess::Read
            };
            tools = directory_tools(tools, root, access)?;
        }
        let Some(grant) = &self.file_grant else {
            return Ok(tools);
        };
        let resources = ValidatedResourceSet::try_new(vec![grant.clone()])?;
        let names = self.files.keys().cloned().collect::<Vec<_>>().join(", ");
        let tool = read_text().description(format!(
            "Read UTF-8 text from a granted alias. Available aliases: {names}"
        ));
        Ok(tools.with_plugin(
            "phenix-tools.env.local.files",
            tool,
            BTreeMap::from([(READ_TEXT.into(), resources)]),
        ))
    }
}

#[cfg(target_os = "linux")]
fn directory_tools(
    tools: Environment,
    root: &File,
    access: FileAccess,
) -> Result<Environment, CallbackError> {
    use phenix_agent::local::workspace::{
        LIST, READ, ReadWorkspace, WORKSPACE, Workspace,
        edit::{CREATE, EDIT, EditableWorkspace, REMOVE, WRITABLE, remove_tool},
    };
    let mut readable = Workspace::new(root.try_clone()?).map_err(io::Error::other)?;
    let mut plugin = "phenix-tools.env.local.workspace";
    let access = match access {
        FileAccess::ApprovedRead(approval) => {
            readable = readable.with_approval(move |tool, value| approval.consume(tool, value));
            plugin = "phenix-tools.env.project.workspace";
            FileAccess::Read
        }
        FileAccess::ReadUnless(refused) => {
            readable = readable.with_approval(move |_, value| !refused(value));
            FileAccess::Read
        }
        access => access,
    };
    let resources = ValidatedResourceSet::try_new(vec![ResourceGrant::new(WORKSPACE, readable)])?;
    let tools = tools.with_plugin(
        plugin,
        ReadWorkspace,
        BTreeMap::from([(READ.into(), resources.clone()), (LIST.into(), resources)]),
    );
    let editable = EditableWorkspace::new(root.try_clone()?).map_err(io::Error::other)?;
    let (editable, removes) = match access {
        FileAccess::Read | FileAccess::ReadUnless(_) | FileAccess::ApprovedRead(_) => {
            return Ok(tools);
        }
        FileAccess::Write => (editable, false),
        FileAccess::Worktree(check) => (editable.while_permitted(check), true),
    };
    let resources = ValidatedResourceSet::try_new(vec![ResourceGrant::new(WRITABLE, editable)])?;
    let tools = if removes {
        tools.with_plugin(
            "phenix-tools.env.local.workspace-remove",
            remove_tool(),
            BTreeMap::from([(REMOVE.into(), resources.clone())]),
        )
    } else {
        tools
    };
    Ok(tools
        .with_plugin(
            "phenix-tools.env.local.workspace-edit",
            phenix_provider_json::workspace::edit(),
            BTreeMap::from([(EDIT.into(), resources.clone())]),
        )
        .with_plugin(
            "phenix-tools.env.local.workspace-create",
            phenix_provider_json::workspace::create(),
            BTreeMap::from([(CREATE.into(), resources)]),
        ))
}

#[cfg(not(target_os = "linux"))]
fn directory_tools(_: Environment, _: &File, _: FileAccess) -> Result<Environment, CallbackError> {
    Err(problem("workspace grants require Linux openat2"))
}

#[derive(Args)]
struct CommandOptions {
    /// Grant fixed executable arguments as ALIAS=JSON (repeatable). They run in
    /// the workspace root.
    #[arg(long, value_name = "ALIAS=JSON", requires = "directory")]
    command: Vec<String>,
}

struct CommandGrant {
    /// Aliases with the program and its arguments.
    commands: BTreeMap<String, Vec<String>>,
    #[cfg_attr(not(target_os = "linux"), expect(dead_code))]
    root: File,
}

impl CommandGrant {
    fn open(options: &ArgMatches) -> Result<Option<Box<dyn ToolGrant>>, CallbackError> {
        let mut commands = BTreeMap::new();
        for command in CommandOptions::from_arg_matches(options)?.command {
            let (alias, argv) = command
                .split_once('=')
                .ok_or_else(|| problem("expected command ALIAS=JSON"))?;
            let argv: Vec<String> = serde_json::from_str(argv)?;
            if commands.insert(alias.to_owned(), argv).is_some() {
                return Err(problem("duplicate command alias"));
            }
        }
        if commands.is_empty() {
            return Ok(None);
        }
        let root = DirectoryOptions::from_arg_matches(options)?
            .open()?
            .ok_or_else(|| problem("command grants require an explicit workspace"))?;
        Ok(Some(Box::new(Self { commands, root })))
    }
}

impl ToolGrant for CommandGrant {
    fn identity(&self) -> Value {
        json!(self.commands)
    }

    #[cfg(target_os = "linux")]
    fn add(&self, tools: Environment) -> Result<Environment, CallbackError> {
        use phenix_agent::local::command::{COMMANDS, Commands, RUN, run_tool};
        let commands = Commands::new(
            self.root.try_clone()?,
            self.commands.clone(),
            std::time::Duration::from_secs(60),
        )
        .map_err(io::Error::other)?;
        let names = self.commands.keys().cloned().collect::<Vec<_>>().join(", ");
        let resources =
            ValidatedResourceSet::try_new(vec![ResourceGrant::new(COMMANDS, commands)])?;
        Ok(tools.with_plugin(
            "phenix-tools.env.local.commands",
            run_tool().description(format!("Run an approved fixed command. Aliases: {names}")),
            BTreeMap::from([(RUN.into(), resources)]),
        ))
    }

    #[cfg(not(target_os = "linux"))]
    fn add(&self, _: Environment) -> Result<Environment, CallbackError> {
        Err(problem("command grants require Linux"))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
