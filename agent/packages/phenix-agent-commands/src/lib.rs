//! The commands of the agent program, each a launcher plugin.
use phenix_agent::{
    conversation::Conversation,
    frontend::TurnLimits,
    harness::{self, Composition, Environment},
    local::{FILES, READ_TEXT, ReadableFiles, read_text},
    mock::MockModel,
    model::{
        fake::{self, FakeArguments},
        selection::ModelSelection,
    },
    tools::Tool,
};
mod advanced;
mod binding;
use advanced::ChatTools;
mod credentials;
mod management;
mod options;
mod providers;
mod recovery;
mod sessions;
use phenix_graph::{ResourceGrant, ValidatedResourceSet};
use phenix_kernel::CallbackError;
use phenix_launcher::{Command, Plugins};
use phenix_plugin::PluginSet;
use phenix_provider::{
    AccountId, AccountIdentity, CredentialVerification, Limits, ProviderFactory, ProviderInstance,
};
use phenix_provider_json::Codecs;
use phenix_sessions::{Info, Problem, ProblemKind, Run, Service, SessionAction, Setup, Source};
use sessions::{Binding, history, open as open_history};
use std::{
    collections::BTreeMap,
    convert::Infallible,
    error::Error,
    fs::File,
    io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, Mutex},
};

/// A front end that opens its own sessions.
type HostedRun = fn(&Service, bool, Source) -> Result<(), CallbackError>;
/// The only session of a front end that does not.
const NATIVE: &str = "native";

fn fake_model(profile: &str) -> binding::Model {
    binding::Model {
        provider_id: "fake".into(),
        connection_id: String::new(),
        protocol_id: String::new(),
        model_id: profile.into(),
    }
}

fn fixture_tools() -> Environment {
    Environment::new().with_tool(Tool::new("repeat", |args: FakeArguments| {
        if !(0..=16).contains(&args.count) {
            return Err("invalid repeat count".into());
        }
        Ok(args.text.repeat(args.count as usize))
    }))
}

fn host_fake(
    serve: HostedRun,
    profile: &str,
    root: Option<&Path>,
    limits: TurnLimits,
    identity: &options::SessionIdentityArgs,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let advanced = match profile {
        "local" => false,
        "advanced" => true,
        _ => return Err(io::Error::other("unknown fake composition profile").into()),
    };
    let _lock = root.map(lock_session_root).transpose()?;
    let files = LocalFiles::default();
    serve(
        &Service::new(),
        root.is_some(),
        Source::Preselected {
            workspace: &|cwd| Ok(files.workspace_key(Some(cwd), identity.workspace_id.as_deref())?),
            compose: &mut |action, id, workspace| {
                let conversation = match root {
                    Some(root) => {
                        let binding =
                            Binding::new(id, workspace.into(), fake_model(profile), &files);
                        session_history(root, action, id, &binding, identity.adopt_unbound_session)?
                    }
                    None => open_history(":memory:")?.1,
                };
                let additional = if advanced {
                    BTreeMap::from([("reference".into(), fixture_tools())])
                } else {
                    BTreeMap::new()
                };
                let host = harness::compose(
                    |_| fake::tool_roundtrip(if advanced { "reference" } else { "local" }),
                    fixture_tools(),
                    additional,
                    Composition {
                        extensions: vec![conversation.extension()],
                        ..Default::default()
                    },
                )?;
                Ok(phenix_sessions::Agent::new(host, conversation, limits))
            },
        },
    )
}

/// Launcher-owned file grants. The model only receives alias names and the
/// read-only capability; neither the model nor a front end may open a path.
#[derive(Default)]
struct LocalFiles {
    files: BTreeMap<String, String>,
    file_grant: Option<ResourceGrant>,
    workspace: Option<File>,
    writable: bool,
    commands: BTreeMap<String, Vec<String>>,
}

/// Validate the same opened object that the tool will use. An explicit file
/// alias may follow a symlink; a workspace root may not.
fn open_grant(path: &Path, directory: bool) -> io::Result<File> {
    #[cfg(unix)]
    let file = {
        use rustix::fs::{Mode, OFlags, open};
        let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
        if directory {
            flags |= OFlags::DIRECTORY | OFlags::NOFOLLOW;
        }
        File::from(open(path, flags, Mode::empty())?)
    };
    #[cfg(not(unix))]
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if directory && !metadata.is_dir() {
        return Err(io::Error::other("workspace root must be a directory"));
    }
    if !directory && !metadata.is_file() {
        return Err(io::Error::other("file grant must target a regular file"));
    }
    Ok(file)
}

impl LocalFiles {
    fn parse(specs: &[String]) -> io::Result<Self> {
        let mut files = BTreeMap::new();
        let mut opened = BTreeMap::new();
        let mut workspace = None;
        let mut writable = false;
        let mut commands = BTreeMap::new();
        for spec in specs {
            let (alias, path) = spec
                .split_once('=')
                .ok_or_else(|| io::Error::other("expected file alias or workspace grant"))?;
            if let Some(name) = alias.strip_prefix("command:") {
                let argv: Vec<String> = serde_json::from_str(path).map_err(io::Error::other)?;
                if commands.insert(name.to_owned(), argv).is_some() {
                    return Err(io::Error::other("duplicate command alias"));
                }
                continue;
            }
            if matches!(alias, "workspace" | "workspace-write") {
                if !Path::new(path).is_absolute() || workspace.is_some() {
                    return Err(io::Error::other("invalid or duplicate workspace root"));
                }
                workspace = Some(open_grant(Path::new(path), true)?);
                writable = alias == "workspace-write";
                continue;
            }
            if alias.is_empty()
                || alias.len() > 64
                || !alias
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                || !Path::new(path).is_absolute()
                || files.contains_key(alias)
                || files.len() >= 32
            {
                return Err(io::Error::other("invalid or duplicate file grant"));
            }
            let path = Path::new(path);
            let file = open_grant(path, false)?;
            let identity = sessions::file_key(&file, path)?;
            files.insert(alias.to_owned(), identity);
            opened.insert(alias.to_owned(), file);
        }
        if !commands.is_empty() && workspace.is_none() {
            return Err(io::Error::other(
                "command grants require an explicit workspace",
            ));
        }
        Ok(Self {
            files,
            file_grant: (!opened.is_empty())
                .then(|| ResourceGrant::new(FILES, ReadableFiles::new(opened, 128 * 1024))),
            workspace,
            writable,
            commands,
        })
    }

    fn environment(&self) -> Result<Environment, Box<dyn Error + Send + Sync>> {
        let mut environment = Environment::new();
        if let Some(root) = &self.workspace {
            let write = if self.writable {
                WriteAccess::Files
            } else {
                WriteAccess::No
            };
            environment = workspace_environment(environment, root, write)?;
            if !self.commands.is_empty() {
                environment = command_environment(environment, root, &self.commands)?;
            }
        }
        let Some(grant) = &self.file_grant else {
            return Ok(environment);
        };
        let resources = ValidatedResourceSet::try_new(vec![grant.clone()])?;
        let names = self.files.keys().cloned().collect::<Vec<_>>().join(", ");
        let tool = read_text().description(format!(
            "Read UTF-8 text from a granted alias. Available aliases: {names}"
        ));
        Ok(environment.with_plugin(
            "phenix-tools.env.local.files",
            tool,
            BTreeMap::from([(READ_TEXT.into(), resources)]),
        ))
    }
}

enum WriteAccess {
    No,
    /// Create and edit files in a directory of the user.
    Files,
    /// Also create directories and delete files, while the check permits it.
    /// Only for a worktree of this program.
    Worktree(Box<dyn Fn() -> bool + Send + Sync>),
}

#[cfg(target_os = "linux")]
fn workspace_environment(
    environment: Environment,
    root: &File,
    write: WriteAccess,
) -> Result<Environment, Box<dyn Error + Send + Sync>> {
    use phenix_agent::local::workspace::{LIST, READ, ReadWorkspace, WORKSPACE, Workspace};
    let workspace = Workspace::new(root.try_clone()?).map_err(io::Error::other)?;
    let resources = ValidatedResourceSet::try_new(vec![ResourceGrant::new(WORKSPACE, workspace)])?;
    let environment = environment.with_plugin(
        "phenix-tools.env.local.workspace",
        ReadWorkspace,
        BTreeMap::from([(READ.into(), resources.clone()), (LIST.into(), resources)]),
    );
    use phenix_agent::local::workspace::edit::{
        CREATE, EDIT, EditableWorkspace, REMOVE, WRITABLE, remove_tool,
    };
    let editable = EditableWorkspace::new(root.try_clone()?).map_err(io::Error::other)?;
    let (editable, removes) = match write {
        WriteAccess::No => return Ok(environment),
        WriteAccess::Files => (editable, false),
        WriteAccess::Worktree(check) => (editable.while_permitted(check), true),
    };
    let resources = ValidatedResourceSet::try_new(vec![ResourceGrant::new(WRITABLE, editable)])?;
    let environment = if removes {
        environment.with_plugin(
            "phenix-tools.env.local.workspace-remove",
            remove_tool(),
            BTreeMap::from([(REMOVE.into(), resources.clone())]),
        )
    } else {
        environment
    };
    Ok(environment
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
fn workspace_environment(
    _: Environment,
    _: &File,
    _: WriteAccess,
) -> Result<Environment, Box<dyn Error + Send + Sync>> {
    Err(io::Error::other("workspace grants require Linux openat2").into())
}

#[cfg(target_os = "linux")]
fn command_environment(
    environment: Environment,
    root: &File,
    aliases: &BTreeMap<String, Vec<String>>,
) -> Result<Environment, Box<dyn Error + Send + Sync>> {
    use phenix_agent::local::command::{COMMANDS, Commands, RUN, run_tool};
    let commands = Commands::new(
        root.try_clone()?,
        aliases.clone(),
        std::time::Duration::from_secs(60),
    )
    .map_err(io::Error::other)?;
    let names = aliases.keys().cloned().collect::<Vec<_>>().join(", ");
    let resources = ValidatedResourceSet::try_new(vec![ResourceGrant::new(COMMANDS, commands)])?;
    Ok(environment.with_plugin(
        "phenix-tools.env.local.commands",
        run_tool().description(format!("Run an approved fixed command. Aliases: {names}")),
        BTreeMap::from([(RUN.into(), resources)]),
    ))
}

#[cfg(not(target_os = "linux"))]
fn command_environment(
    _: Environment,
    _: &File,
    _: &BTreeMap<String, Vec<String>>,
) -> Result<Environment, Box<dyn Error + Send + Sync>> {
    Err(io::Error::other("command grants require Linux").into())
}

fn host_read_fixture(
    serve: HostedRun,
    files: LocalFiles,
    limits: TurnLimits,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    serve(
        &Service::new(),
        false,
        Source::Preselected {
            workspace: &|cwd| Ok(files.workspace_key(Some(cwd), None)?),
            compose: &mut |_, _, _| {
                let conversation = open_history(":memory:")?.1;
                let local = files.environment()?;
                let host = harness::compose(
                    |context| MockModel {
                        tool_by_prompt: files
                            .files
                            .keys()
                            .map(|alias| (alias.clone(), READ_TEXT.into()))
                            .chain(std::iter::once(("missing".into(), READ_TEXT.into())))
                            .collect(),
                        available_tools: context.tools["local"].clone(),
                        ..Default::default()
                    },
                    local,
                    BTreeMap::new(),
                    Composition {
                        extensions: vec![conversation.extension()],
                        ..Default::default()
                    },
                )?;
                Ok(phenix_sessions::Agent::new(host, conversation, limits))
            },
        },
    )
}

fn authorize_provider(
    plugins: Plugins,
    factory: &ProviderFactory,
    source: &str,
) -> Result<ProviderInstance, Box<dyn Error + Send + Sync>> {
    let account = AccountIdentity {
        id: AccountId::generate(),
        label: None,
    };
    if source == "anonymous" {
        Ok(factory.authorize_anonymous(plugins, account)?)
    } else {
        Ok(factory.authorize(plugins, account, credentials::source(source)?)?)
    }
}

fn chat_codecs(tools: &harness::ToolContributions) -> Result<Codecs, phenix_graph::Failure> {
    let mut defaults = Codecs::new();
    defaults.register(phenix_provider_json::text())?;
    defaults.with_selected(tools)
}

/// A remote model selected for a session.
#[derive(Clone, Copy)]
struct ChatModel<'a> {
    plugins: Plugins,
    instance: &'a ProviderInstance,
    model: &'a binding::Model,
    limits: Limits,
}

fn chat_host(
    chat: ChatModel,
    tools: ChatTools,
    mut composition: Composition,
) -> Result<phenix_kernel::host::KernelHost, Box<dyn Error + Send + Sync>> {
    let owner = chat.instance.plugin_id().to_owned();
    let ChatTools {
        local,
        additional,
        context_turns,
    } = tools;
    composition
        .extensions
        .extend(context_turns.map(phenix_agent::conversation::recent_turns));
    let models = harness::Models::new().try_with_tool_contributions(owner.clone(), |_, tools| {
        chat.instance
            .model(
                chat.plugins,
                &chat.model.protocol_id,
                &chat.model.model_id,
                chat_codecs(tools)?,
                chat.limits,
            )
            .map_err(Into::into)
    });
    harness::compose_selected(
        models,
        ModelSelection {
            offer: Some(phenix_kernel::Key::new(owner, "model")),
            ..Default::default()
        },
        local,
        additional,
        composition,
    )
}

/// Exclusive launcher ownership prevents two processes executing tools
/// against the same history. The OS releases the lock on process exit.
#[cfg(unix)]
fn lock_session_root(root: &Path) -> io::Result<File> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let metadata = std::fs::symlink_metadata(root)?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::other("session root must be a private directory"));
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(root.join(".owner"))?;
    file.try_lock().map_err(io::Error::other)?;
    Ok(file)
}

#[cfg(not(unix))]
fn lock_session_root(_: &Path) -> io::Result<File> {
    Err(io::Error::other("private session storage requires Unix"))
}

fn session_history(
    root: &Path,
    action: SessionAction,
    id: &str,
    binding: &Binding,
    adopt: bool,
) -> Result<Conversation, Box<dyn Error + Send + Sync>> {
    history(&session_database(root, action, id)?, binding, adopt)
}

#[cfg(unix)]
fn session_database(
    root: &Path,
    action: SessionAction,
    id: &str,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    if !id.starts_with("s-")
        || id.len() <= 2
        || id.len() > 96
        || !id[2..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
    {
        return Err(io::Error::other("invalid session identity").into());
    }
    let directory = root.join(id);
    if action == SessionAction::Create {
        std::fs::DirBuilder::new().mode(0o700).create(&directory)?;
    }
    let metadata = std::fs::symlink_metadata(&directory)?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::other("session directory is not private").into());
    }
    let database = directory.join("conversation.sqlite");
    if action == SessionAction::Load {
        let metadata = std::fs::symlink_metadata(&database)?;
        if !metadata.is_file() {
            return Err(io::Error::other("invalid session database").into());
        }
    }
    database
        .into_os_string()
        .into_string()
        .map_err(|_| io::Error::other("non-UTF8 session path").into())
}

#[cfg(not(unix))]
fn session_database(
    _: &Path,
    _: SessionAction,
    _: &str,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    Err(io::Error::other("private session storage requires Unix").into())
}

fn host_chat(
    serve: HostedRun,
    chat: ChatModel,
    root: &Path,
    files: LocalFiles,
    limits: TurnLimits,
    identity: &options::SessionIdentityArgs,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let _lock = lock_session_root(root)?;
    serve(
        &Service::new(),
        true,
        Source::Preselected {
            workspace: &|cwd| Ok(files.workspace_key(Some(cwd), identity.workspace_id.as_deref())?),
            compose: &mut |action, id, workspace| {
                let binding = Binding::new(id, workspace.into(), chat.model.clone(), &files);
                let conversation =
                    session_history(root, action, id, &binding, identity.adopt_unbound_session)?;
                let host = chat_host(
                    ChatModel {
                        instance: &chat.instance.for_conversation(id),
                        ..chat
                    },
                    ChatTools::basic(&files)?,
                    Composition {
                        extensions: vec![conversation.extension()],
                        ..Default::default()
                    },
                )?;
                Ok(phenix_sessions::Agent::new(host, conversation, limits)
                    .with_unavailability_check(upstream_unavailable))
            },
        },
    )
}

fn select_provider(
    plugins: Plugins,
    provider: &str,
    connection: &str,
) -> Result<ProviderFactory, Box<dyn Error + Send + Sync>> {
    let factory = providers::select(plugins, provider, connection)
        .ok_or_else(|| io::Error::other("unknown provider or connection"))?;
    if factory
        .sign_in()
        .is_some_and(|sign_in| sign_in.owns_credential())
    {
        let error = format!(
            "{} requires browser sign-in in managed sessions",
            factory.label()
        );
        return Err(io::Error::other(error).into());
    }
    Ok(factory)
}

fn require_protocol(factory: &ProviderFactory, protocol: &str) -> io::Result<()> {
    if factory.protocol_ids().any(|id| id == protocol) {
        Ok(())
    } else {
        Err(io::Error::other("unknown connection protocol"))
    }
}

/// Exit code 75 tells a caller that the provider is temporarily unavailable.
fn finish(result: Result<(), phenix_launcher::Error>) -> Result<ExitCode, phenix_launcher::Error> {
    match result {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(error) if upstream_unavailable(error.as_ref()) => {
            eprintln!("{error}");
            Ok(ExitCode::from(75))
        }
        Err(error) => Err(error),
    }
}

/// Plugin entry point: `run` starts an agent.
pub fn run() -> Result<Command, Infallible> {
    let clap = clap::Command::new("run").about("Start a composed agent");
    Ok(Command::with_args(clap, |args, plugins| finish(run_agent(plugins, args))).check(check))
}

fn check(plugins: &PluginSet) -> Result<(), String> {
    providers::check(plugins)?;
    phenix_sessions::frontends(plugins).map(drop)
}

/// Plugin entry point: `provider` inspects providers and their credentials.
pub fn provider() -> Result<Command, Infallible> {
    let clap = clap::Command::new("provider")
        .about("Inspect provider declarations and remote observations");
    Ok(Command::with_subcommands(clap, |command, plugins| {
        finish(run_provider(plugins, command))
    })
    .check(providers::check))
}

/// Plugin entry point: `credential` manages explicitly selected secret slots.
pub fn credential() -> Result<Command, Infallible> {
    use options::CredentialCommand;
    let clap = clap::Command::new("credential").about("Manage explicitly selected secret slots");
    Ok(Command::with_subcommands(clap, |command, _| {
        finish(match command {
            CredentialCommand::Save { source } => credentials::manage("save", &source),
            CredentialCommand::Clear { source } => credentials::manage("clear", &source),
        })
    }))
}

/// Plugin entry point: `recovery` reviews interrupted durable attempts.
pub fn recovery() -> Result<Command, Infallible> {
    let clap =
        clap::Command::new("recovery").about("Inspect or acknowledge interrupted durable attempts");
    Ok(Command::with_subcommands(clap, |command, _| {
        finish(recovery::run(command))
    }))
}

fn run_provider(
    plugins: Plugins,
    command: options::ProviderCommand,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    use options::ProviderCommand;
    match command {
        ProviderCommand::List { details } => {
            if details {
                println!("{}", providers::descriptions(plugins)?);
            } else {
                println!("{}", serde_json::to_string(&providers::ids(plugins))?);
            }
            Ok(())
        }
        ProviderCommand::Authenticate { selection, limits } => {
            let limits = limits.limits()?;
            let factory = select_provider(plugins, &selection.provider, &selection.connection)?;
            let result = credentials::enroll_at(
                plugins,
                &factory,
                AccountIdentity {
                    id: AccountId::generate(),
                    label: None,
                },
                &selection.credential,
                limits,
            )?;
            match result {
                CredentialVerification::Accepted => {
                    println!("accepted");
                    Ok(())
                }
                CredentialVerification::Rejected => {
                    Err(io::Error::other("provider rejected credential; slot unchanged").into())
                }
                CredentialVerification::Unsupported => Err(io::Error::other(
                    "provider does not support verified key enrollment; slot unchanged",
                )
                .into()),
            }
        }
        ProviderCommand::Verify { selection, limits } => {
            let limits = limits.limits()?;
            let factory = select_provider(plugins, &selection.provider, &selection.connection)?;
            let instance = authorize_provider(plugins, &factory, &selection.credential)?;
            match instance.verify_credentials(plugins, limits, || false)? {
                CredentialVerification::Accepted => {
                    println!("accepted");
                    Ok(())
                }
                CredentialVerification::Rejected => {
                    Err(io::Error::other("provider rejected credential").into())
                }
                CredentialVerification::Unsupported => {
                    Err(io::Error::other("provider has no credential verification method").into())
                }
            }
        }
        ProviderCommand::Models {
            selection,
            protocol,
            limits,
        } => {
            let limits = limits.limits()?;
            let factory = select_provider(plugins, &selection.provider, &selection.connection)?;
            require_protocol(&factory, &protocol)?;
            let instance = authorize_provider(plugins, &factory, &selection.credential)?;
            let catalog = instance.discover(plugins, &protocol, limits, || false)?;
            println!(
                "{}",
                serde_json::json!({
                    "plugin": catalog.plugin,
                    "revision": catalog.revision,
                    "provider": catalog.provider,
                    "connection": catalog.connection,
                    "protocol": catalog.protocol,
                    "models": catalog.models,
                })
            );
            Ok(())
        }
    }
}

fn run_agent(plugins: Plugins, args: options::RunArgs) -> Result<(), Box<dyn Error + Send + Sync>> {
    let frontend = phenix_sessions::frontends(plugins)?
        .get(args.frontend.as_str())
        .ok_or_else(|| format!("no plugin provides the front end {:?}", args.frontend))?
        .run;
    let limits = TurnLimits::from(&args.turn);
    let provider_limits = args.provider_limits.limits()?;
    let grants = args.grants.specs()?;
    let identity = &args.identity;
    if (identity.workspace_id.is_some() || identity.adopt_unbound_session)
        && (args.ephemeral || args.database.as_deref() == Some(":memory:"))
    {
        return Err(io::Error::other("session identity options require durable storage").into());
    }
    let advanced = args.profile == "advanced" && args.provider.is_none();
    if args.profile == "managed" || advanced {
        if identity.workspace_id.is_some() || identity.adopt_unbound_session {
            return Err(io::Error::other(
                "managed sessions require their own project and account binding",
            )
            .into());
        }
        let project = if advanced {
            if args.session_root.is_none() {
                return Err(io::Error::other("Advanced requires a private session root").into());
            }
            Some(advanced::project(&grants)?)
        } else {
            None
        };
        let Run::Hosting(serve) = frontend else {
            return Err(format!(
                "the front end {:?} cannot open managed sessions",
                args.frontend
            )
            .into());
        };
        if args.provider.is_some()
            || args.connection.is_some()
            || args.protocol.is_some()
            || args.model.is_some()
            || args.credential.is_some()
            || args.database.is_some()
            || args.ephemeral
            || (!advanced && !grants.is_empty())
        {
            return Err(io::Error::other(
                "managed sessions accept account grants, not a preselected model or local tool grants",
            )
            .into());
        }
        let mut accounts = args.grant_account;
        // A rotating browser registration requires one stable, locked owner.
        for grant in &accounts {
            let mut parts = grant.splitn(3, '/');
            let (Some(provider), Some(connection)) = (parts.next(), parts.next()) else {
                continue;
            };
            if providers::select(plugins, provider, connection).is_some_and(|factory| {
                factory
                    .sign_in()
                    .is_some_and(|sign_in| sign_in.owns_credential())
            }) {
                return Err(io::Error::other(format!(
                    "use --grant-provider {provider}/{connection} with a private session root"
                ))
                .into());
            }
        }
        let root = args.session_root.as_deref().map(PathBuf::from);
        let _lock = root.as_deref().map(lock_session_root).transpose()?;
        if !args.grant_provider.is_empty() {
            let root = root.as_deref().ok_or_else(|| {
                io::Error::other("provider provisioning requires a private session root")
            })?;
            accounts.extend(management::provision_accounts(
                plugins,
                root,
                &args.grant_provider,
            )?);
        }
        let store = args
            .credential_store
            .as_deref()
            .map(|kind| credentials::AccountStore::new(kind, root.as_deref()))
            .transpose()?;
        let mut management = management::Host::new(
            plugins,
            store.as_ref(),
            &accounts,
            &args.grant_anonymous_model,
            provider_limits,
        )?;
        let service = Service::new();
        let agents = args.agents.project()?;
        if agents.is_some() && root.is_none() {
            return Err(io::Error::other("agents require a private session root").into());
        }
        if let Some(root) = &root {
            let sessions = management::Sessions {
                root: root.canonicalize()?,
                limits,
                service: service.clone(),
                project: agents.clone(),
            };
            management.enable_sessions(sessions, project);
        }
        let restorable = management.can_resume();
        let management = Arc::new(Mutex::new(management));
        if let Some(root) = &root {
            service.configure(Setup {
                factory: Box::new(management::Starter(management.clone())),
                plugins: phenix_sessions::plugins(plugins),
                project: agents,
                directory: root.canonicalize()?,
            })?;
        }
        return serve(&service, restorable, Source::Managed(management));
    }
    if !args.agents.is_empty() {
        return Err(io::Error::other("agent options require managed sessions").into());
    }
    if args.credential_store.is_some()
        || !args.grant_account.is_empty()
        || !args.grant_provider.is_empty()
        || !args.grant_anonymous_model.is_empty()
    {
        return Err(io::Error::other("account grants require managed sessions").into());
    }
    let provider = args
        .provider
        .as_deref()
        .ok_or_else(|| io::Error::other("run requires --provider"))?;
    // The options themselves exclude each other.
    let missing = match frontend {
        Run::One(_) if args.database.is_none() => Some("--database"),
        Run::Hosting(_) if args.session_root.is_none() && !args.ephemeral => {
            Some("--session-root or --ephemeral")
        }
        _ => None,
    };
    if let Some(option) = missing {
        return Err(format!("the front end {:?} requires {option}", args.frontend).into());
    }

    if provider == "fake" {
        if args.connection.is_some()
            || args.protocol.is_some()
            || args.model.is_some()
            || args.credential.is_some()
            || !args.provider_limits.is_empty()
        {
            return Err(
                io::Error::other("fake provider does not accept remote provider options").into(),
            );
        }
        if let Run::Hosting(serve) = frontend
            && args.profile == "advanced"
            && args.ephemeral
            && !grants.is_empty()
        {
            return advanced::fixture(serve, advanced::project(&grants)?, limits);
        }
        if let Run::Hosting(serve) = frontend
            && args.profile == "read-fixture"
            && args.ephemeral
        {
            return host_read_fixture(serve, LocalFiles::parse(&grants)?, limits);
        }
        if !matches!(args.profile.as_str(), "local" | "advanced") || !grants.is_empty() {
            return Err(io::Error::other("invalid fake composition or grant").into());
        }
        let show = match frontend {
            Run::One(show) => show,
            Run::Hosting(serve) => {
                return host_fake(
                    serve,
                    &args.profile,
                    args.session_root.as_deref().map(Path::new),
                    limits,
                    identity,
                );
            }
        };
        let conversation =
            native_history(&args, fake_model(&args.profile), &LocalFiles::default())?;
        let advanced = args.profile == "advanced";
        let additional = if advanced {
            BTreeMap::from([("reference".into(), fixture_tools())])
        } else {
            BTreeMap::new()
        };
        let host = harness::compose(
            |_| fake::tool_roundtrip(if advanced { "reference" } else { "local" }),
            fixture_tools(),
            additional,
            Composition {
                extensions: vec![conversation.extension()],
                ..Default::default()
            },
        )?;
        return run_frontend(show, conversation, host, limits);
    }

    if args.profile != "local" || args.ephemeral {
        return Err(io::Error::other(
            "remote provider requires local composition and explicit storage",
        )
        .into());
    }
    let connection = args
        .connection
        .as_deref()
        .ok_or_else(|| io::Error::other("remote provider requires --connection"))?;
    let model = args
        .model
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| io::Error::other("remote provider requires --model"))?;
    let protocol = args
        .protocol
        .as_deref()
        .ok_or_else(|| io::Error::other("remote provider requires --protocol"))?;
    let credential = args
        .credential
        .as_deref()
        .ok_or_else(|| io::Error::other("remote provider requires --credential"))?;
    let factory = select_provider(plugins, provider, connection)?;
    require_protocol(&factory, protocol)?;
    let instance = authorize_provider(plugins, &factory, credential)?;
    let files = LocalFiles::parse(&grants)?;
    let model = binding::Model {
        provider_id: provider.into(),
        connection_id: connection.into(),
        protocol_id: protocol.into(),
        model_id: model.into(),
    };
    let chat = ChatModel {
        plugins,
        instance: &instance,
        model: &model,
        limits: provider_limits,
    };
    let show = match frontend {
        Run::One(show) => show,
        Run::Hosting(serve) => {
            return host_chat(
                serve,
                chat,
                Path::new(
                    args.session_root
                        .as_deref()
                        .expect("validated session root"),
                ),
                files,
                limits,
                identity,
            );
        }
    };

    let conversation = native_history(&args, model.clone(), &files)?;
    let host = chat_host(
        chat,
        ChatTools::basic(&files)?,
        Composition {
            extensions: vec![conversation.extension()],
            ..Default::default()
        },
    )?;
    run_frontend(show, conversation, host, limits)
}

fn native_history(
    args: &options::RunArgs,
    model: binding::Model,
    files: &LocalFiles,
) -> Result<Conversation, Box<dyn Error + Send + Sync>> {
    let path = args.database.as_deref().expect("validated database");
    if path == ":memory:" {
        return Ok(open_history(path)?.1);
    }
    let workspace = files.workspace_key(None, args.identity.workspace_id.as_deref())?;
    let binding = Binding::new(NATIVE, workspace, model, files);
    history(path, &binding, args.identity.adopt_unbound_session)
}

/// Open the one preselected session and leave it to a front end.
fn run_frontend(
    show: fn(&Service, &str) -> Result<(), CallbackError>,
    conversation: Conversation,
    host: phenix_kernel::host::KernelHost,
    limits: TurnLimits,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let service = Service::new();
    let agent = phenix_sessions::Agent::new(host, conversation, limits)
        .with_unavailability_check(upstream_unavailable);
    service.open(Info::new(NATIVE), agent)?;
    let result = show(&service, NATIVE);
    result.and(service.close())
}

/// Preserve structured upstream evidence through the graph and frontend.
/// Cleanup failures always win over an inconclusive remote observation.
fn upstream_unavailable(mut error: &(dyn Error + 'static)) -> bool {
    loop {
        if error.is::<phenix_agent::frontend::TurnFailure>()
            || error
                .downcast_ref::<phenix_graph::Failure>()
                .is_some_and(|failure| !failure.cleanup().is_empty())
        {
            return false;
        }
        if let Some(transport) =
            error.downcast_ref::<phenix_provider_sse::Error<phenix_graph::Failure>>()
        {
            return transport.upstream_unavailable();
        }
        if let Some(problem) = error.downcast_ref::<Problem>() {
            return problem.kind == ProblemKind::Unavailable;
        }
        match error.source() {
            Some(source) => error = source,
            None => return false,
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::{
        Binding, LocalFiles, SessionAction, fake_model, lock_session_root, session_history,
    };
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    #[test]
    fn live_failure_classification_uses_typed_cause_not_error_text() {
        use phenix_graph::Failure;
        use phenix_provider_sse::Error;
        let unavailable = Failure::external("remote failed", Error::<Failure>::Status(503));
        assert!(super::upstream_unavailable(&unavailable));
        assert!(!super::upstream_unavailable(&Failure::application_message(
            "HTTP status 503"
        )));
        let malformed = Failure::external("remote failed", Error::<Failure>::ContentType(None));
        assert!(!super::upstream_unavailable(&malformed));
        let cleanup = unavailable.with_cleanup(Failure::application_message("cleanup failed"));
        assert!(!super::upstream_unavailable(&cleanup));
    }

    #[test]
    fn acp_session_storage_refuses_shared_roots_and_isolates_sessions() {
        let root =
            std::env::temp_dir().join(format!("phenix-acp-private-test-{}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let lock = lock_session_root(&root).unwrap();
        assert!(lock_session_root(&root).is_err());
        let session_history = |root: &std::path::Path, action, id: &str| {
            let binding = Binding::new(
                id,
                "project:one".into(),
                fake_model("local"),
                &LocalFiles::default(),
            );
            session_history(root, action, id, &binding, false)
        };
        assert!(session_history(&root, SessionAction::Load, "s-1").is_err());
        assert!(session_history(&root, SessionAction::Create, "../escape").is_err());
        session_history(&root, SessionAction::Create, "s-1").unwrap();
        session_history(&root, SessionAction::Create, "s-2").unwrap();
        assert!(session_history(&root, SessionAction::Create, "s-1").is_err());
        assert!(session_history(&root, SessionAction::Load, "s-1").is_ok());
        drop(lock);
        assert!(lock_session_root(&root).is_ok());
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(lock_session_root(&root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod workspace_tests {
    use super::*;
    use phenix_agent::{
        AgentEvent, ToolValue,
        frontend::run_turn,
        local::workspace::{
            READ,
            edit::{EDIT, Edit},
        },
    };

    #[test]
    fn granted_root_identity_and_write_authority_survive_session_composition() {
        let root =
            std::env::temp_dir().join(format!("phenix-cli-workspace-{}", std::process::id()));
        let moved = root.with_extension("moved");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("source"), "original").unwrap();
        let read = LocalFiles::parse(&[format!("workspace={}", root.display())]).unwrap();
        let write = LocalFiles::parse(&[format!("workspace-write={}", root.display())]).unwrap();
        let link = root.join("alias");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert!(LocalFiles::parse(&[format!("workspace={}", link.display())]).is_err());
        assert_eq!(
            read.workspace_key(Some(&link), None).unwrap(),
            read.workspace_key(Some(&root), None).unwrap()
        );
        assert!(
            read.workspace_key(Some(&root.join("source")), None)
                .is_err()
        );
        assert!(LocalFiles::parse(&[format!("note={}/source", link.display())]).is_ok());
        std::fs::rename(&root, &moved).unwrap();
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("source"), "ungranted").unwrap();

        for (grants, writable) in [(&read, false), (&write, true)] {
            let models = harness::Models::new().try_with_tool_contributions(
                harness::DEFAULT_MODEL_PLUGIN,
                |context, contributions| {
                    let tools = &context.tools["local"];
                    assert_eq!(tools.contains_key(EDIT), writable);
                    assert_eq!(tools.contains_key("workspace-create"), writable);
                    assert!(tools.contains_key(READ));
                    let codecs = chat_codecs(contributions)?;
                    codecs.bind(&context.tools)?;
                    assert_eq!(
                        codecs
                            .for_tool(
                                "local",
                                EDIT,
                                &<Edit as phenix_graph::ContractValue>::schema()
                            )
                            .is_some(),
                        writable,
                    );
                    Ok(MockModel {
                        tool_by_prompt: [
                            ("read".into(), READ.into()),
                            ("edit".into(), EDIT.into()),
                        ]
                        .into(),
                        arguments_by_prompt: [
                            ("read".into(), "source".into()),
                            (
                                "edit".into(),
                                ToolValue::new(&Edit {
                                    path: "source".into(),
                                    old: "original".into(),
                                    new: "edited".into(),
                                }),
                            ),
                        ]
                        .into(),
                        ..Default::default()
                    })
                },
            );
            let host = harness::compose_selected(
                models,
                Default::default(),
                grants.environment().unwrap(),
                BTreeMap::new(),
                Composition::default(),
            )
            .unwrap();
            let generation = host.active().unwrap();
            let run = |prompt: &str| {
                let mut events = Vec::new();
                run_turn(&generation, prompt.into(), Default::default(), |event| {
                    events.push(event.clone())
                })
                .unwrap();
                events
            };
            assert!(run("read").contains(&AgentEvent::Delta("original".into())));
            let events = run("edit");
            if writable {
                assert!(events.contains(&AgentEvent::Delta("Replaced one exact match".into())));
                assert!(run("read").contains(&AgentEvent::Delta("edited".into())));
            } else {
                assert!(
                    events.contains(&AgentEvent::Delta("tool failed: tool unavailable: ".into()))
                );
            }
        }
        assert_eq!(
            std::fs::read_to_string(root.join("source")).unwrap(),
            "ungranted"
        );
        assert_eq!(
            std::fs::read_to_string(moved.join("source")).unwrap(),
            "edited"
        );
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(moved).unwrap();
    }
}
