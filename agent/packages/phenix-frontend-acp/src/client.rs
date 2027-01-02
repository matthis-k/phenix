//! What one connected client sees of the session service.
use crate::{Projection, approval, internal, invalid, key};
use acp::schema::v1::SessionNotification;
use agent_client_protocol::{self as acp, Client as ClientRole, ConnectionTo};
use phenix_agent::conversation::Conversation;
use phenix_sessions::{Answer, Block, Event, Info, Last, Listener, Question, Timed, now};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) type Peer = ConnectionTo<ClientRole>;

/// Describes a session that another one started.
pub(crate) const AGENT: &str = key!("agent");

/// Marks the updates that answer `session/load`.
const REPLAY: &str = key!("replay");

#[derive(Clone, Debug, Serialize, Deserialize, acp::JsonRpcNotification)]
#[notification(method = "_phenix/session/changed")]
struct SessionChanged {
    #[serde(flatten)]
    session: Value,
}

pub(crate) fn describe(info: &Info) -> Value {
    json!({
        "parent": info.parent,
        "name": info.name,
        "kind": info.kind,
        "state": info.state.as_str(),
        "blocked": info.state.block().map(Block::as_str),
        "problem": info.problem,
        "retry_at": info.retry_at,
        "instead_of": info.instead_of,
        "last": info.last.map(Last::as_str),
        "asking": info.asking,
        "model": info.model,
        "account": info.account.as_ref().map(|account| json!({
            "provider_id": account.provider_id,
            "connection_id": account.connection_id,
            "profile_id": account.profile_id,
        })),
        "selection": info.selection,
        "queued": info.queued,
        "tokens": info.tokens,
        "published": info.published,
    })
}

#[derive(Default)]
pub(crate) struct Client {
    peer: OnceLock<Peer>,
    /// Sessions the client created or loaded. It gets no updates of others.
    open: Mutex<BTreeSet<String>>,
    pub echo_user: AtomicBool,
    /// The client understands `_phenix/session/changed`.
    pub follows_sessions: AtomicBool,
}

impl Client {
    pub fn connect(&self, peer: Peer) {
        let _ = self.peer.set(peer);
    }

    fn open(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn hide(&self, session: &str) {
        self.open().remove(session);
    }

    pub fn show(&self, session: &str) {
        self.open().insert(session.to_owned());
    }

    /// Replay a session and follow it from here on. The unfinished turn is the
    /// last interrupted one in the journal until it ends.
    pub fn replay(
        &self,
        session: &str,
        history: &Conversation,
        live: Option<&[Timed]>,
    ) -> acp::Result<()> {
        let peer = self
            .peer
            .get()
            .ok_or_else(|| invalid("initialize required"))?;
        let mut history = history
            .read_history()
            .map_err(|_| internal("history load failed"))?;
        if live.is_some() {
            history.recoveries.pop();
        }
        let projection = Projection(session);
        // An update from before the replay may still be on its way.
        let mut notify = |update: SessionNotification| {
            let mut meta = update.meta.clone().unwrap_or_default();
            meta.insert(REPLAY.into(), true.into());
            peer.send_notification(update.meta(meta))
        };
        projection.history(history, &mut notify)?;
        for Timed { at, event } in live.into_iter().flatten() {
            projection.event(event, *at, true, &mut notify)?;
        }
        self.show(session);
        Ok(())
    }
}

/// A closed connection ends the program, so a failed notification needs no
/// handling here.
impl Listener for Client {
    fn event(&self, session: &str, event: &Event) {
        if let Some(peer) = self.peer.get()
            && self.open().contains(session)
        {
            let user = self.echo_user.load(Ordering::Acquire);
            let _ = Projection(session).event(event, now(), user, &mut |update| {
                peer.send_notification(update)
            });
        }
    }

    fn changed(&self, session: &Info) {
        if let Some(peer) = self.peer.get()
            && self.follows_sessions.load(Ordering::Acquire)
        {
            let mut value = describe(session);
            value["sessionId"] = json!(session.id);
            let _ = peer.send_notification(SessionChanged { session: value });
        }
    }

    fn ask(
        &self,
        session: &str,
        question: &Question,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Answer> {
        let peer = self.peer.get()?;
        Some(approval::ask(peer, session, question, cancelled))
    }
}
