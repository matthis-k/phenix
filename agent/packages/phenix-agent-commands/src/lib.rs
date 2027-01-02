//! The commands of the agent program, each a launcher plugin.
use phenix_agent::{
    conversation::Conversation,
    frontend::TurnLimits,
    harness::{self, Composition, Environment},
    model::selection::ModelSelection,
};
mod binding;
mod credentials;
mod management;
mod offline;
mod options;
mod project;
mod providers;
mod recovery;
mod routing;
mod sessions;
use clap::{ArgMatches, Args, FromArgMatches};
use phenix_kernel::CallbackError;
use phenix_kernel::Kernel;
use phenix_launcher::{Command, Plugins};
use phenix_plugin::PluginSet;
use phenix_provider::{
    AccountId, AccountIdentity, CredentialVerification, Limits, ProviderFactory, ProviderInstance,
};
use phenix_provider_json::Codecs;
use phenix_sessions::{
    FileTools, Grants, Info, Problem, ProblemKind, Run, Service, SessionAction, Setup, Source,
};
use sessions::{Binding, history, open as open_history, workspace_key};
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

type LaunchError = Box<dyn Error + Send + Sync>;
/// A front end that opens its own sessions.
type HostedRun = fn(&Service, bool, Source) -> Result<(), CallbackError>;
/// The only session of a front end that does not.
const NATIVE: &str = "native";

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
    effort: Option<&'a str>,
    limits: Limits,
}

fn chat_kernel(
    chat: ChatModel,
    local: Environment,
    additional: BTreeMap<String, Environment>,
    composition: Composition,
) -> Result<Arc<Kernel>, Box<dyn Error + Send + Sync>> {
    let owner = chat.instance.plugin_id().to_owned();
    let models = harness::Models::new().try_with_tool_contributions(owner.clone(), |_, tools| {
        chat.instance
            .model(
                chat.plugins,
                &chat.model.protocol_id,
                &chat.model.model_id,
                chat.effort,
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

/// Whether other launchers may use the same session root. Those that share it
/// lock each session they open instead.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ownership {
    Exclusive,
    Shared,
}

/// A wrong path would protect nothing, so it is an error.
fn protected(paths: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let resolve = |path: &PathBuf| {
        path.canonicalize()
            .map_err(|error| io::Error::other(format!("--protect {}: {error}", path.display())))
    };
    paths.iter().map(resolve).collect()
}

/// Commands need it, so say at the start if it does not work here.
fn check_sandbox() -> io::Result<()> {
    let output = std::process::Command::new("bwrap")
        .args(["--unshare-pid", "--dev-bind", "/", "/", "--proc", "/proc"])
        .args(["--", "sh", "-c", "exit 0"])
        .output();
    let problem = match output {
        Ok(output) if output.status.success() => return Ok(()),
        Ok(output) => String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        Err(error) => error.to_string(),
    };
    Err(io::Error::other(format!(
        "--shell and --protect need bubblewrap to hide files: {problem}"
    )))
}

/// Prevents two processes from executing tools against the same history. The OS
/// releases the lock on process exit.
#[cfg(unix)]
fn lock_session_root(root: &Path, ownership: Ownership) -> io::Result<File> {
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
    match ownership {
        Ownership::Exclusive => file.try_lock(),
        Ownership::Shared => file.try_lock_shared(),
    }
    .map_err(|_| io::Error::other("another Phenix process uses this session root alone"))?;
    Ok(file)
}

#[cfg(not(unix))]
fn lock_session_root(_: &Path, _: Ownership) -> io::Result<File> {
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
    grants: Grants,
    limits: TurnLimits,
    identity: &options::SessionIdentityArgs,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let _lock = lock_session_root(root, Ownership::Exclusive)?;
    serve(
        &Service::new(),
        true,
        Source::Preselected {
            workspace: &|cwd| {
                Ok(workspace_key(
                    &grants,
                    Some(cwd),
                    identity.workspace_id.as_deref(),
                )?)
            },
            compose: &mut |action, id, workspace| {
                let binding = Binding::new(id, workspace.into(), chat.model.clone(), &grants);
                let conversation =
                    session_history(root, action, id, &binding, identity.adopt_unbound_session)?;
                let kernel = chat_kernel(
                    ChatModel {
                        instance: &chat.instance.for_conversation(id),
                        ..chat
                    },
                    grants.tools()?,
                    BTreeMap::new(),
                    Composition {
                        extensions: vec![conversation.extension()],
                        ..Default::default()
                    },
                )?;
                Ok(phenix_sessions::Agent::new(kernel, conversation, limits)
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
    let clap = options::RunArgs::augment_args(clap);
    let run = |matches: &ArgMatches, plugins| finish(run_agent(plugins, matches));
    Ok(Command::new(clap, run).check(check))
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

fn run_agent(plugins: Plugins, matches: &ArgMatches) -> Result<(), Box<dyn Error + Send + Sync>> {
    let args = options::RunArgs::from_arg_matches(matches)?;
    let grants = Grants::open(plugins, matches)?;
    let frontend = phenix_sessions::frontends(plugins)?
        .get(args.frontend.as_str())
        .ok_or_else(|| format!("no plugin provides the front end {:?}", args.frontend))?
        .run;
    let limits = TurnLimits::from(&args.turn);
    let provider_limits = args.provider_limits.limits()?;
    let identity = &args.identity;
    if (identity.workspace_id.is_some() || identity.adopt_unbound_session)
        && (args.ephemeral || args.database.as_deref() == Some(":memory:"))
    {
        return Err(io::Error::other("session identity options require durable storage").into());
    }
    // Without a provider, the user chooses a model for each chat.
    if args.provider.is_none() {
        if identity.workspace_id.is_some() || identity.adopt_unbound_session {
            return Err(io::Error::other(
                "session identity options require --provider; other chats are bound to their project and account",
            )
            .into());
        }
        if args.connection.is_some()
            || args.protocol.is_some()
            || args.model.is_some()
            || args.effort.is_some()
            || args.credential.is_some()
            || args.database.is_some()
            || args.ephemeral
        {
            return Err(io::Error::other(
                "--connection, --protocol, --model, --effort, --credential, --database and --ephemeral require --provider",
            )
            .into());
        }
        let Run::Hosting(serve) = frontend else {
            return Err(format!("the front end {:?} requires --provider", args.frontend).into());
        };
        let protected = protected(&args.protect)?;
        if args.shell || !protected.is_empty() {
            check_sandbox()?;
        }
        let project = if grants.is_empty() {
            None
        } else if args.session_root.is_none() {
            return Err(io::Error::other(
                "--workspace requires a private --session-root or --provider",
            )
            .into());
        } else {
            let mut project = project::directory(&grants, args.ask_every_read)?;
            project.protected.clone_from(&protected);
            Some(project)
        };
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
        let _lock = root
            .as_deref()
            .map(|root| lock_session_root(root, Ownership::Shared))
            .transpose()?;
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
        if project.is_some() || agents.is_some() {
            // Otherwise only the first session would report it.
            FileTools::find(plugins)?;
        }
        if agents.is_some() && root.is_none() {
            return Err(io::Error::other("agents require a private session root").into());
        }
        if let Some(path) = &args.model_classes {
            // A mistake in the file should not wait for the first limit.
            routing::Classes(path.clone()).read()?;
        }
        if let Some(root) = &root {
            let sessions = management::Sessions {
                root: root.canonicalize()?,
                limits,
                service: service.clone(),
                project: agents.clone(),
                classes: args.model_classes.map(routing::Classes),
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
                protected,
                shell: args.shell.then(std::env::current_dir).transpose()?,
                directory: root.canonicalize()?,
            })?;
        }
        return serve(&service, restorable, Source::Managed(management));
    }
    if !args.agents.is_empty() {
        return Err(io::Error::other("agent options do not go with --provider").into());
    }
    if !args.protect.is_empty() {
        return Err(io::Error::other("--protect does not go with --provider").into());
    }
    if args.shell {
        return Err(io::Error::other("--shell does not go with --provider").into());
    }
    if args.model_classes.is_some() {
        return Err(io::Error::other("--model-classes does not go with --provider").into());
    }
    if args.credential_store.is_some()
        || !args.grant_account.is_empty()
        || !args.grant_provider.is_empty()
        || !args.grant_anonymous_model.is_empty()
    {
        return Err(io::Error::other("account grants do not go with --provider").into());
    }
    let provider = args.provider.as_deref().expect("handled above");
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
            || args.effort.is_some()
            || args.credential.is_some()
            || !args.provider_limits.is_empty()
        {
            return Err(
                io::Error::other("fake provider does not accept remote provider options").into(),
            );
        }
        let show = match frontend {
            Run::Hosting(serve) if !grants.is_empty() && args.ephemeral => {
                return offline::host_files(serve, plugins, grants, args.ask_every_read, limits);
            }
            _ if !grants.is_empty() => {
                return Err(io::Error::other(
                    "the fake provider uses tools only with --ephemeral and a front end that opens sessions",
                )
                .into());
            }
            Run::Hosting(serve) => {
                let root = args.session_root.as_deref().map(Path::new);
                return offline::host(serve, root, limits, identity);
            }
            Run::One(show) => show,
        };
        let conversation = native_history(&args, offline::model(), &grants)?;
        let kernel = offline::compose(&conversation)?;
        return run_frontend(show, conversation, kernel, limits);
    }

    if args.ephemeral {
        return Err(io::Error::other("a remote provider requires explicit storage").into());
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
        effort: args.effort.as_deref(),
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
                grants,
                limits,
                identity,
            );
        }
    };

    let conversation = native_history(&args, model.clone(), &grants)?;
    let kernel = chat_kernel(
        chat,
        grants.tools()?,
        BTreeMap::new(),
        Composition {
            extensions: vec![conversation.extension()],
            ..Default::default()
        },
    )?;
    run_frontend(show, conversation, kernel, limits)
}

fn native_history(
    args: &options::RunArgs,
    model: binding::Model,
    grants: &Grants,
) -> Result<Conversation, Box<dyn Error + Send + Sync>> {
    let path = args.database.as_deref().expect("validated database");
    if path == ":memory:" {
        return Ok(open_history(path)?.1);
    }
    let workspace = workspace_key(grants, None, args.identity.workspace_id.as_deref())?;
    let binding = Binding::new(NATIVE, workspace, model, grants);
    history(path, &binding, args.identity.adopt_unbound_session)
}

/// Open the one preselected session and leave it to a front end.
fn run_frontend(
    show: fn(&Service, &str) -> Result<(), CallbackError>,
    conversation: Conversation,
    kernel: Arc<Kernel>,
    limits: TurnLimits,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let service = Service::new();
    let agent = phenix_sessions::Agent::new(kernel, conversation, limits)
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
        Binding, Grants, Ownership, SessionAction, lock_session_root, offline, session_history,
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
        let lock = lock_session_root(&root, Ownership::Exclusive).unwrap();
        assert!(lock_session_root(&root, Ownership::Exclusive).is_err());
        assert!(lock_session_root(&root, Ownership::Shared).is_err());
        let session_history = |root: &std::path::Path, action, id: &str| {
            let binding = Binding::new(
                id,
                "project:one".into(),
                offline::model(),
                &Grants::default(),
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
        assert!(lock_session_root(&root, Ownership::Exclusive).is_ok());
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(lock_session_root(&root, Ownership::Exclusive).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// The grants of these options with the plugins of the tests.
#[cfg(test)]
fn fixture_grants(options: &[&str]) -> Grants {
    let plugins = providers::fixture();
    let command = phenix_launcher::command(plugins, "run").unwrap();
    let required = ["run", "--frontend", "terminal"];
    let matches = command.get_matches_from(required.iter().chain(options));
    Grants::open(plugins, &matches).unwrap()
}
