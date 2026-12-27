//! `--provider fake`: a scripted model for tests and demonstrations. It uses
//! the ordinary agent loop, storage and tools, and no network.
use super::{
    CallbackError, HostedRun, LaunchError, project,
    sessions::{Binding, open as open_history, workspace_key},
};
use phenix_agent::{
    conversation::Conversation,
    frontend::TurnLimits,
    harness::{self, Composition, Environment},
    local::READ_TEXT,
    mock::MockModel,
    model::fake::{self, FakeArguments},
    tools::Tool,
};
use phenix_kernel::Kernel;
use phenix_plugin::PluginSet;
use phenix_sessions::{Agent, Context, Grants, Info, Parts, Service, Source};
use std::{collections::BTreeMap, path::Path, sync::Arc};

pub fn model() -> super::binding::Model {
    super::binding::Model {
        provider_id: "fake".into(),
        connection_id: String::new(),
        protocol_id: String::new(),
        model_id: "local".into(),
    }
}

/// A chat without files. Every prompt runs the tool `repeat` once.
pub fn compose(conversation: &Conversation) -> Result<Arc<Kernel>, CallbackError> {
    let repeat = Tool::new("repeat", |args: FakeArguments| {
        if !(0..=16).contains(&args.count) {
            return Err("invalid repeat count".into());
        }
        Ok(args.text.repeat(args.count as usize))
    });
    harness::compose(
        |_| fake::tool_roundtrip("local"),
        Environment::new().with_tool(repeat),
        BTreeMap::new(),
        Composition {
            extensions: vec![conversation.extension()],
            ..Default::default()
        },
    )
}

pub fn host(
    serve: HostedRun,
    root: Option<&Path>,
    limits: TurnLimits,
    identity: &super::options::SessionIdentityArgs,
) -> Result<(), LaunchError> {
    let _lock = root
        .map(|root| super::lock_session_root(root, super::Ownership::Exclusive))
        .transpose()?;
    let grants = Grants::default();
    let named = identity.workspace_id.as_deref();
    serve(
        &Service::new(),
        root.is_some(),
        Source::Preselected {
            workspace: &|cwd| Ok(workspace_key(&grants, Some(cwd), named)?),
            compose: &mut |action, id, workspace| {
                let conversation = match root {
                    Some(root) => {
                        let binding = Binding::new(id, workspace.into(), model(), &grants);
                        let adopt = identity.adopt_unbound_session;
                        super::session_history(root, action, id, &binding, adopt)?
                    }
                    None => open_history(":memory:")?.1,
                };
                let kernel = compose(&conversation)?;
                Ok(Agent::new(kernel, conversation, limits))
            },
        },
    )
}

/// Ephemeral chats with the granted files. With `--workspace`, a chat has the
/// same tools and plugins as one whose model the user chose.
pub fn host_files(
    serve: HostedRun,
    plugins: &PluginSet,
    grants: Grants,
    ask_every_read: bool,
    limits: TurnLimits,
) -> Result<(), LaunchError> {
    let service = Service::new();
    let directory = match grants.directory() {
        Some(_) => Some(project::directory(&grants, ask_every_read)?),
        None => None,
    };
    serve(
        &service,
        false,
        Source::Preselected {
            workspace: &|cwd| Ok(workspace_key(&grants, Some(cwd), None)?),
            compose: &mut |_, id, _| {
                let conversation = open_history(":memory:")?.1;
                match &directory {
                    Some(root) => project_chat(&service, plugins, root, id, conversation, limits),
                    None => {
                        let kernel = files_chat(&grants, &conversation)?;
                        Ok(Agent::new(kernel, conversation, limits))
                    }
                }
            },
        },
    )
}

/// The prompts `read`, `secret`, `link` and `list` use the project, and `recall`
/// searches the chat.
fn project_chat(
    service: &Service,
    plugins: &PluginSet,
    project: &project::ProjectDirectory,
    id: &str,
    conversation: Conversation,
    limits: TurnLimits,
) -> Result<Agent, CallbackError> {
    let (files, approval) = project::tools(plugins, project, "offline fixture")?;
    let info = Info::new(id);
    let context = Context {
        service,
        session: &info,
        history: &conversation,
    };
    let parts = phenix_sessions::plugins(plugins)
        .iter()
        .try_fold(Parts::default(), |parts, plugin| {
            plugin.extend(&context, parts)
        })?;
    let mut composition = Composition {
        extensions: vec![conversation.extension()],
        ..Default::default()
    };
    let local = parts.compose(&mut composition);
    let script = [
        ("read", "workspace-read", "sample.txt"),
        ("secret", "workspace-read", ".env"),
        ("link", "workspace-read", "link.txt"),
        ("list", "workspace-list", "."),
        ("recall", "history-search", "read"),
    ];
    let model = MockModel {
        environment: project::PROJECT.into(),
        environment_by_prompt: BTreeMap::from([("recall".into(), "local".into())]),
        tool_by_prompt: script
            .map(|(prompt, tool, _)| (prompt.into(), tool.into()))
            .into(),
        arguments_by_prompt: script
            .map(|(prompt, _, argument)| (prompt.into(), argument.to_owned().into()))
            .into(),
        ..Default::default()
    };
    let additional = BTreeMap::from([(project::PROJECT.into(), files)]);
    let kernel = harness::compose(|_| model, local, additional, composition)?;
    Ok(Agent::new(kernel, conversation, limits).with_read_only_approval(approval))
}

/// A prompt is the alias of a file and reads it.
fn files_chat(grants: &Grants, conversation: &Conversation) -> Result<Arc<Kernel>, CallbackError> {
    let identity = grants.identity();
    let files = identity["files"]["files"].as_object();
    let aliases = files
        .into_iter()
        .flat_map(|files| files.keys().cloned())
        .chain(["missing".into()]);
    let tool_by_prompt = aliases.map(|alias| (alias, READ_TEXT.into())).collect();
    harness::compose(
        |context| MockModel {
            tool_by_prompt,
            available_tools: context.tools["local"].clone(),
            ..Default::default()
        },
        grants.tools()?,
        BTreeMap::new(),
        Composition {
            extensions: vec![conversation.extension()],
            ..Default::default()
        },
    )
}
