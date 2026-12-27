//! SDK owns JSON-RPC framing and dispatch. The host owns session composition.
use crate::{
    client::{AGENT, Client as Connected, Peer, describe},
    decode, inspection, internal, invalid, key, management, refused, respond, single,
};
use acp::schema::{
    ProtocolVersion,
    v1::{
        AgentCapabilities, CancelNotification, CloseSessionRequest, CloseSessionResponse,
        InitializeRequest, InitializeResponse, ListSessionsRequest, ListSessionsResponse,
        LoadSessionRequest, LoadSessionResponse, NewSessionRequest, NewSessionResponse,
        PromptCapabilities, PromptRequest, PromptResponse, SessionCapabilities,
        SessionCloseCapabilities, SessionInfo, SessionListCapabilities,
    },
};
use acp::{Agent as AgentRole, Responder};
use agent_client_protocol as acp;
use futures::SinkExt;
use phenix_kernel::CallbackError;
use phenix_sessions::{
    Agent, Compose, Consent, Info, Management, Service, SessionAction, Source, Workspace,
};
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, TrySendError, sync_channel},
    },
    time::Duration,
};

const MODEL_SELECTION: &str = key!("modelSelection");
/// `session/load` accepts a model selection for an existing session.
const MODEL_SWITCH: &str = key!("modelSwitch");
/// `_phenix/providers/usage` reports the limits of an account.
const USAGE_REPORTS: &str = key!("usageReports");
const ANONYMOUS_MODELS: &str = key!("anonymousModels");
/// Both sides: sessions can start others, and the client follows them.
const MANAGED_SESSIONS: &str = key!("managedSessions");
const LIVE_USER_MESSAGE: &str = key!("liveUserMessage");

enum Command {
    Initialize(Box<InitializeRequest>, Responder<InitializeResponse>, Peer),
    New(NewSessionRequest, Responder<NewSessionResponse>),
    List(ListSessionsRequest, Responder<ListSessionsResponse>),
    Load(LoadSessionRequest, Responder<LoadSessionResponse>),
    Close(CloseSessionRequest, Responder<CloseSessionResponse>),
    Manage(management::Request, Responder<serde_json::Value>),
    Usage(management::ProviderUsage, Responder<serde_json::Value>),
}

impl Command {
    fn reject(self, error: acp::Error) -> acp::Result<()> {
        match self {
            Self::Initialize(_, reply, _) => reply.respond_with_error(error),
            Self::New(_, reply) => reply.respond_with_error(error),
            Self::List(_, reply) => reply.respond_with_error(error),
            Self::Load(_, reply) => reply.respond_with_error(error),
            Self::Close(_, reply) => reply.respond_with_error(error),
            Self::Manage(_, reply) | Self::Usage(_, reply) => reply.respond_with_error(error),
        }
    }
}

fn submit(sender: &SyncSender<Command>, command: Command) -> acp::Result<()> {
    match sender.try_send(command) {
        Ok(()) => Ok(()),
        Err(TrySendError::Full(command) | TrySendError::Disconnected(command)) => {
            command.reject(internal("ACP host unavailable or busy"))
        }
    }
}

fn read_line(input: &mut impl BufRead) -> io::Result<Option<String>> {
    // Room for the images of one prompt.
    const MAX: usize = 64 * 1024 * 1024;
    let mut line = Vec::new();
    loop {
        let buffer = input.fill_buf()?;
        if buffer.is_empty() {
            return if line.is_empty() {
                Ok(None)
            } else {
                Err(io::Error::other("unterminated ACP frame"))
            };
        }
        let end = buffer.iter().position(|byte| *byte == b'\n');
        let count = end.map_or(buffer.len(), |index| index + 1);
        if line.len().saturating_add(count) > MAX {
            return Err(io::Error::other("oversized ACP frame"));
        }
        line.extend_from_slice(&buffer[..count]);
        input.consume(count);
        if end.is_some() {
            line.pop();
            return String::from_utf8(line).map(Some).map_err(io::Error::other);
        }
    }
}

fn stdio(closed: Arc<AtomicBool>) -> impl acp::ConnectTo<AgentRole> {
    let (mut sender, receiver) = futures::channel::mpsc::channel::<io::Result<String>>(16);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            match read_line(&mut input) {
                Ok(Some(line)) => {
                    if futures::executor::block_on(sender.send(Ok(line))).is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    let _ = sender.try_send(Err(error));
                    break;
                }
            }
        }
        closed.store(true, Ordering::Release);
    });
    let outgoing = futures::sink::unfold(
        blocking::Unblock::new(io::stdout()),
        |mut output, line: String| async move {
            use futures::AsyncWriteExt;
            output.write_all(line.as_bytes()).await?;
            output.write_all(b"\n").await?;
            output.flush().await?;
            Ok::<_, io::Error>(output)
        },
    );
    acp::Lines::new(outgoing, receiver)
}

fn valid_id(id: &str) -> bool {
    id.len() <= 96
        && id.starts_with("s-")
        && id[2..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
        && id.len() > 2
}

/// Stable ACP v1 over stdin and stdout. Load is advertised only for stored
/// sessions. Cancellation retires the request without waiting for a running
/// native job.
pub(crate) fn serve(
    service: &Service,
    restorable: bool,
    source: Source,
) -> Result<(), CallbackError> {
    serve_on(service, restorable, source, stdio)
}

pub(super) fn serve_on<T: acp::ConnectTo<AgentRole>>(
    service: &Service,
    restorable: bool,
    source: Source,
    transport: impl FnOnce(Arc<AtomicBool>) -> T + Send + 'static,
) -> Result<(), CallbackError> {
    let no_workspace = |_: &Path| Err("the managed host finds the workspace".into());
    let mut no_session = |_: SessionAction, _: &str, _: &str| -> Result<Agent, CallbackError> {
        Err("the managed host composes sessions".into())
    };
    let (management, workspace_key, make_session): (_, Workspace, Compose) = match source {
        Source::Managed(host) => (Some(host), &no_workspace, &mut no_session),
        Source::Preselected { workspace, compose } => (None, workspace, compose),
    };
    let client = Arc::new(Connected::default());
    service.listen(client.clone());
    // The workspaces of sessions that this host did not bind itself.
    let mut workspaces = BTreeMap::<String, String>::new();
    let (tx, rx) = sync_channel(16);
    let closed = Arc::new(AtomicBool::new(false));
    let initialize = tx.clone();
    let new = tx.clone();
    let load = tx.clone();
    let close = tx.clone();
    let list = tx.clone();
    let providers = tx.clone();
    let status = tx.clone();
    let auth_begin = tx.clone();
    let auth_poll = tx.clone();
    let auth_cancel = tx.clone();
    let models = tx.clone();
    let usage = tx.clone();
    let credentials = tx.clone();
    let import = tx.clone();
    let revoke = tx.clone();
    let prompts = service.clone();
    let cancellation = service.clone();
    let inspected = service.clone();
    let summarized = service.clone();
    let on_close = closed.clone();
    let connection = AgentRole
        .builder()
        .name("phenix")
        .on_receive_request(
            async move |request: InitializeRequest, reply, peer| {
                let command = Command::Initialize(Box::new(request), reply, peer);
                submit(&initialize, command)
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: NewSessionRequest, reply, _peer| {
                submit(&new, Command::New(request, reply))
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: ListSessionsRequest, reply, _peer| {
                submit(&list, Command::List(request, reply))
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: LoadSessionRequest, reply, _peer| {
                submit(&load, Command::Load(request, reply))
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: CloseSessionRequest, reply, _peer| {
                submit(&close, Command::Close(request, reply))
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::ProviderList, reply, _peer| {
                submit(
                    &providers,
                    Command::Manage(management::Request::Providers(request), reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::ProviderStatus, reply, _peer| {
                submit(
                    &status,
                    Command::Manage(management::Request::Status(request), reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::AuthBegin, reply, _peer| {
                submit(
                    &auth_begin,
                    Command::Manage(management::Request::AuthBegin(request), reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::AuthPoll, reply, _peer| {
                submit(
                    &auth_poll,
                    Command::Manage(management::Request::AuthPoll(request), reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::AuthCancel, reply, _peer| {
                submit(
                    &auth_cancel,
                    Command::Manage(management::Request::AuthCancel(request), reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::ProviderModels, reply, _peer| {
                submit(
                    &models,
                    Command::Manage(management::Request::Models(request), reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::ProviderUsage, reply, _peer| {
                submit(&usage, Command::Usage(request, reply))
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |_request: management::Capabilities, reply, _peer| {
                submit(
                    &credentials,
                    Command::Manage(management::Request::Capabilities, reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::Import, reply, _peer| {
                submit(
                    &import,
                    Command::Manage(management::Request::Import(request), reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: management::Revoke, reply, _peer| {
                submit(
                    &revoke,
                    Command::Manage(management::Request::Revoke(request), reply),
                )
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: PromptRequest, reply: Responder<PromptResponse>, _peer| {
                let id = request.session_id.to_string();
                if prompts.info(&id).is_none() {
                    return reply.respond_with_error(invalid("unknown session"));
                }
                let message = match decode(request) {
                    Ok(message) => message,
                    Err(error) => return reply.respond_with_error(error),
                };
                // The reply waits in a slot, so that a refusal can use it too.
                let slot = Arc::new(Mutex::new(Some(reply)));
                let answer = slot.clone();
                let answered = move |result| {
                    if let Some(reply) = take(&answer) {
                        let _ = reply.respond_with_result(respond(result));
                    }
                };
                match prompts.send(&id, message, answered) {
                    Ok(()) => Ok(()),
                    Err(refused) => match take(&slot) {
                        Some(reply) => reply.respond_with_error(invalid(&refused)),
                        None => Ok(()),
                    },
                }
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: inspection::SessionGraph, reply, _peer| match inspected
                .inspect(&request.session_id, inspection::graph)
            {
                Some(graph) => reply.respond(graph),
                None => reply.respond_with_error(invalid("unknown session")),
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: inspection::Summarize, reply, _peer| {
                summarized.summarize(&request.session_id, request.stop, |written| {
                    let answer = written.map(|()| serde_json::json!({}));
                    let _ = reply.respond_with_result(answer.map_err(|error| invalid(&error)));
                });
                Ok(())
            },
            acp::on_receive_request!(),
        )
        .on_receive_notification(
            async move |notice: CancelNotification, _peer| {
                cancellation.stop(&notice.session_id.to_string());
                Ok(())
            },
            acp::on_receive_notification!(),
        )
        .on_close(move |_peer| async move {
            on_close.store(true, Ordering::Release);
            Ok(())
        });
    let wire_closed = closed.clone();
    let wire = std::thread::spawn(move || {
        let result =
            futures::executor::block_on(connection.connect_to(transport(wire_closed.clone())))
                .map_err(|_| io::Error::other("ACP transport failed"));
        wire_closed.store(true, Ordering::Release);
        result
    });
    let mut initialized = false;
    while !closed.load(Ordering::Acquire) {
        let command = match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(command) => command,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        // A session that starts another one may hold the host for a moment.
        let mut host = match &management {
            Some(host) => Some(
                host.lock()
                    .map_err(|_| io::Error::other("management host panicked"))?,
            ),
            None => None,
        };
        if !initialized && !matches!(command, Command::Initialize(..)) {
            let _ = command.reject(invalid("initialize required"));
            continue;
        }
        match command {
            Command::Initialize(request, reply, peer) => {
                let result = if request.protocol_version == ProtocolVersion::V1 {
                    if !initialized {
                        let supports = |key: &str| {
                            let meta = request.client_capabilities.meta.as_ref();
                            meta.and_then(|meta| meta.get(key)?.as_bool()) == Some(true)
                        };
                        let echo = supports(LIVE_USER_MESSAGE);
                        client.echo_user.store(echo, Ordering::Release);
                        let follows = supports(MANAGED_SESSIONS);
                        client.follows_sessions.store(follows, Ordering::Release);
                        client.connect(peer);
                        initialized = true;
                    }
                    let echo = client.echo_user.load(Ordering::Acquire);
                    let capabilities = capabilities(restorable, echo, host.as_deref());
                    Ok(InitializeResponse::new(ProtocolVersion::V1)
                        .agent_capabilities(capabilities))
                } else {
                    Err(invalid("unsupported ACP protocol version"))
                };
                let _ = reply.respond_with_result(result);
            }
            Command::New(request, reply) => {
                let result = (|| {
                    if service.at_capacity()
                        || !request.cwd.is_absolute()
                        || !request.mcp_servers.is_empty()
                        || !request.additional_directories.is_empty()
                    {
                        return Err(invalid(
                            "unsupported session configuration or session limit",
                        ));
                    }
                    let id = service.next_id();
                    let (session, info) = if let Some(host) = host.as_deref_mut() {
                        let selection = request
                            .meta
                            .as_ref()
                            .and_then(|meta| meta.get(MODEL_SELECTION))
                            .cloned()
                            .ok_or_else(|| {
                                invalid("explicit account and model selection required")
                            })?;
                        host.create_session(&id, &request.cwd, selection)
                            .map_err(refused)?
                    } else {
                        let workspace = workspace_key(&request.cwd)
                            .map_err(|_| invalid("workspace unavailable"))?;
                        let session = make_session(SessionAction::Create, &id, &workspace)
                            .map_err(|_| internal("session creation failed"))?;
                        workspaces.insert(id.clone(), workspace);
                        (session, Info::new(&id))
                    };
                    client.show(&id);
                    service.open(info, session).map_err(|e| internal(&e))?;
                    Ok(NewSessionResponse::new(id))
                })();
                let _ = reply.respond_with_result(result);
            }
            Command::List(request, reply) => {
                let result = (|| {
                    let host = host
                        .as_ref()
                        .filter(|host| host.can_list_sessions())
                        .ok_or_else(acp::Error::method_not_found)?;
                    let cwd = match request.cwd {
                        Some(path) if path.is_absolute() => path,
                        Some(_) => return Err(invalid("absolute project required")),
                        None => {
                            std::env::current_dir().map_err(|_| internal("project unavailable"))?
                        }
                    };
                    let (sessions, next) = host
                        .list_sessions(&cwd, request.cursor.as_deref())
                        .map_err(refused)?;
                    let sessions = sessions
                        .into_iter()
                        .map(|(stored, title)| {
                            // The process knows more about an open session.
                            let info = service.info(&stored.id).unwrap_or_else(|| Info {
                                published: service.published(&stored.id),
                                ..stored
                            });
                            SessionInfo::new(info.id.clone(), cwd.clone())
                                .title(title)
                                .meta(single(AGENT, describe(&info)))
                        })
                        .collect();
                    Ok(ListSessionsResponse::new(sessions).next_cursor(next))
                })();
                let _ = reply.respond_with_result(result);
            }
            Command::Load(request, reply) => {
                let id = request.session_id.to_string();
                let result = (|| {
                    if !restorable || !valid_id(&id) {
                        return Err(invalid("session load unavailable"));
                    }
                    if !request.cwd.is_absolute()
                        || !request.mcp_servers.is_empty()
                        || !request.additional_directories.is_empty()
                    {
                        return Err(invalid("unsupported session configuration"));
                    }
                    if service.is_closing(&id) {
                        return Err(invalid("this session is still closing"));
                    }
                    let selection = request
                        .meta
                        .as_ref()
                        .and_then(|meta| meta.get(MODEL_SELECTION))
                        .cloned();
                    if selection.is_some()
                        && !host.as_ref().is_some_and(|host| host.can_switch_models())
                    {
                        return Err(invalid("session/load cannot change model selection"));
                    }
                    let replay = || {
                        service
                            .replay(&id, |history, live| client.replay(&id, history, live))
                            .ok_or_else(|| invalid("unknown session"))?
                    };
                    if service.info(&id).is_none() {
                        if service.at_capacity() {
                            return Err(invalid("session limit"));
                        }
                        let (session, info) = if let Some(host) = host.as_deref_mut() {
                            match selection {
                                Some(selection) => host
                                    .switch_session(&id, &request.cwd, selection)
                                    .map_err(refused)?,
                                None => host.load_session(&id, &request.cwd).map_err(refused)?,
                            }
                        } else {
                            let workspace = workspace_key(&request.cwd)
                                .map_err(|_| invalid("workspace unavailable"))?;
                            let session = make_session(SessionAction::Load, &id, &workspace)
                                .map_err(|_| {
                                    invalid("session unavailable for this configuration")
                                })?;
                            workspaces.insert(id.clone(), workspace);
                            (session, Info::new(&id))
                        };
                        client.replay(&id, session.history(), None)?;
                        return service.open(info, session).map_err(|e| internal(&e));
                    }
                    let Some(host) = host.as_deref_mut() else {
                        let workspace = workspace_key(&request.cwd)
                            .map_err(|_| invalid("workspace unavailable"))?;
                        if workspaces.get(&id) != Some(&workspace) {
                            return Err(invalid("session workspace mismatch"));
                        }
                        return replay();
                    };
                    // Reserve an open session before the host revokes its provider
                    // instance or rebinds its journal. A running turn wins: the
                    // client joins it with the authority it already has.
                    let Some(reservation) = service.reserve(&id) else {
                        if selection.is_some() {
                            return Err(invalid("this session is busy"));
                        }
                        return replay();
                    };
                    let switched = selection.is_some();
                    let (session, info) = match selection {
                        Some(selection) => host
                            .switch_session(&id, &request.cwd, selection)
                            .map_err(refused)?,
                        None => host.load_session(&id, &request.cwd).map_err(refused)?,
                    };
                    // The old composition has no authority any more, so replace it
                    // even if the replay fails.
                    reservation.replace(session, info, switched);
                    replay()
                })();
                let _ = reply.respond_with_result(result.map(|()| LoadSessionResponse::new()));
            }
            Command::Close(request, reply) => {
                let closed = service.close_session(&request.session_id.to_string());
                for id in closed.iter().flatten() {
                    client.hide(id);
                    workspaces.remove(id);
                    if let Some(host) = host.as_deref_mut() {
                        host.session_closed(id);
                    }
                }
                let result = closed.map(|_| CloseSessionResponse::new());
                let _ = reply.respond_with_result(result.map_err(|error| invalid(&error)));
            }
            Command::Usage(request, reply) => {
                let query = match host.as_ref() {
                    Some(host) => request
                        .account()
                        .and_then(|account| host.usage(&account).map_err(refused)),
                    None => Err(acp::Error::method_not_found()),
                };
                match query {
                    Ok(query) => {
                        // Read-only and bounded by the provider, so shutdown
                        // does not wait for it.
                        std::thread::spawn(move || {
                            reply.respond_with_result(query().map_err(refused))
                        });
                    }
                    Err(error) => {
                        let _ = reply.respond_with_error(error);
                    }
                }
            }
            Command::Manage(request, reply) => {
                let result = match host.as_deref_mut() {
                    Some(host) => request.dispatch(host),
                    None => Err(acp::Error::method_not_found()),
                };
                let _ = reply.respond_with_result(result);
            }
        }
    }
    closed.store(true, Ordering::Release);
    let stopped = service.close();
    drop(tx);
    drop(rx);
    wire.join()
        .map_err(|_| io::Error::other("ACP transport panicked"))??;
    stopped
}

fn capabilities(
    restorable: bool,
    echo_user: bool,
    host: Option<&(dyn Management + Send + 'static)>,
) -> AgentCapabilities {
    let mut capabilities = AgentCapabilities::new()
        .load_session(restorable)
        .prompt_capabilities(PromptCapabilities::new().image(true));
    let mut sessions = SessionCapabilities::new().close(SessionCloseCapabilities::new());
    let mut meta = serde_json::Map::new();
    if echo_user {
        meta.insert(LIVE_USER_MESSAGE.into(), true.into());
    }
    if let Some(host) = host {
        if host.can_list_sessions() {
            sessions = sessions.list(SessionListCapabilities::new());
        }
        if host.can_create_sessions() {
            meta.insert(MODEL_SELECTION.into(), true.into());
            for (supported, key) in [
                (host.can_switch_models(), MODEL_SWITCH),
                (host.can_report_usage(), USAGE_REPORTS),
                (host.can_start_sessions(), MANAGED_SESSIONS),
            ] {
                if supported {
                    meta.insert(key.into(), true.into());
                }
            }
            if let Some(consent) = host.project_reads() {
                let reads = match consent {
                    Consent::Given => "allow",
                    Consent::Chat | Consent::EachCall => "ask",
                };
                meta.insert(key!("projectReads").into(), reads.into());
            }
            let models = host.anonymous_models();
            if !models.is_empty() {
                meta.insert(ANONYMOUS_MODELS.into(), models.into());
            }
        }
    }
    capabilities = capabilities.session_capabilities(sessions);
    if !meta.is_empty() {
        capabilities.meta = Some(meta);
    }
    capabilities
}

fn take<T>(slot: &Mutex<Option<T>>) -> Option<T> {
    slot.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

#[cfg(test)]
mod tests {
    use super::read_line;
    use std::io::Cursor;

    #[test]
    fn physical_frames_are_bounded_and_not_protocol_parsed() {
        let mut input = Cursor::new(b"{}\n[]\n");
        assert_eq!(read_line(&mut input).unwrap().as_deref(), Some("{}"));
        assert_eq!(read_line(&mut input).unwrap().as_deref(), Some("[]"));
        assert!(read_line(&mut input).unwrap().is_none());
        assert!(read_line(&mut Cursor::new(b"no newline")).is_err());
        assert!(read_line(&mut Cursor::new(vec![b'a'; 32 * 1024 * 1024 + 1])).is_err());
    }
}
