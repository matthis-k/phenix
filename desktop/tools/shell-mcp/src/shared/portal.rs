//! Asks the person what to share, through the desktop portal.

use super::bounds::Pick;
use futures_util::StreamExt;
use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::time::Duration;
use tokio::time::timeout;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{proxy::SignalStream, Connection, Proxy};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";
/// People may be away for a moment, but the agent should not hang for hours. The
/// Phenix desktop closes the dialog a little earlier.
const CHOICE: Duration = Duration::from_secs(310);

type Options<'a> = HashMap<&'a str, Value<'a>>;
type Results = HashMap<String, OwnedValue>;

pub struct Share {
    pub pick: Pick,
    /// The size of its pictures, if the portal tells.
    pub size: Option<(i32, i32)>,
    /// The stream in PipeWire.
    pub node: u32,
    bus: Connection,
    session: OwnedObjectPath,
    closed: SignalStream<'static>,
}

fn failed(e: impl std::fmt::Display) -> String {
    format!("the desktop portal failed: {e}")
}

/// Call a method that answers with a signal once the person decided.
async fn request<B>(screen: &Proxy<'_>, method: &str, token: &str, body: &B) -> Result<Results, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let bus = screen.connection();
    let name = bus.unique_name().map(|name| name.as_str()).unwrap_or_default();
    let sender = name.trim_start_matches(':').replace('.', "_");
    let path = format!("{DESKTOP}/request/{sender}/{token}");
    let answer = Proxy::new(bus, PORTAL, path, "org.freedesktop.portal.Request")
        .await
        .map_err(failed)?;
    // Listen before asking, or a quick answer is lost.
    let mut answers = answer.receive_signal("Response").await.map_err(failed)?;
    screen.call_method(method, body).await.map_err(failed)?;
    let message = match timeout(CHOICE, answers.next()).await {
        Ok(message) => message.ok_or_else(|| failed("it is gone"))?,
        Err(_) => {
            let _ = answer.call_method("Close", &()).await;
            return Err("nobody answered the share dialog; ask the person to close it if it is still open, and before you try again".into());
        }
    };
    match message.body().deserialize::<(u32, Results)>().map_err(failed)? {
        (0, results) => Ok(results),
        (1, _) => Err("the person chose nothing to share; do not ask again unless they want you to".into()),
        _ => Err("the share dialog ended without an answer".into()),
    }
}

/// Where `phenix-share-picker` notes what was picked. The portal does not tell.
fn note() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|run| PathBuf::from(run).join("phenix-share-pick"))
}

impl Share {
    pub async fn ask() -> Result<Self, String> {
        let bus = Connection::session().await.map_err(failed)?;
        let screen = Proxy::new(&bus, PORTAL, DESKTOP, "org.freedesktop.portal.ScreenCast")
            .await
            .map_err(failed)?;
        let kinds: u32 = screen.get_property("AvailableSourceTypes").await.map_err(failed)?;

        let options = Options::from([
            ("handle_token", "phenix_create".into()),
            ("session_handle_token", "phenix".into()),
        ]);
        let results = request(&screen, "CreateSession", "phenix_create", &(options,)).await?;
        let session: String = results
            .get("session_handle")
            .and_then(|value| value.try_clone().ok()?.try_into().ok())
            .ok_or_else(|| failed("no session"))?;
        let session = OwnedObjectPath::try_from(session).map_err(failed)?;
        let closed = Proxy::new(&bus, PORTAL, session.clone(), "org.freedesktop.portal.Session")
            .await
            .map_err(failed)?
            .receive_signal("Closed")
            .await
            .map_err(failed)?;

        // An older note is about something else.
        let note = note();
        if let Some(note) = &note {
            let _ = std::fs::remove_file(note);
        }
        let options = Options::from([
            ("handle_token", "phenix_select".into()),
            ("types", kinds.into()),
            ("multiple", false.into()),
        ]);
        request(&screen, "SelectSources", "phenix_select", &(&session, options)).await?;
        let options = Options::from([("handle_token", "phenix_start".into())]);
        let mut results = request(&screen, "Start", "phenix_start", &(&session, "", options)).await?;
        let noted = note.and_then(|note| std::fs::read_to_string(note).ok());

        let streams: Vec<(u32, Results)> = results
            .remove("streams")
            .and_then(|value| value.try_into().ok())
            .ok_or_else(|| failed("no stream"))?;
        let [(node, about)] = &streams[..] else {
            return Err(failed("not one stream"));
        };
        let text = |name: &str| -> Option<String> { about.get(name)?.try_clone().ok()?.try_into().ok() };
        let size = about
            .get("size")
            .and_then(|value| value.try_clone().ok()?.try_into().ok());
        // A whole screen is the one thing that the portal itself names.
        let pick = match (text("mapping_id"), noted) {
            (Some(name), _) => Pick::Screen(name),
            (None, Some(note)) => Pick::read(&note).unwrap_or(Pick::Other(UNKNOWN)),
            (None, None) => Pick::Other(UNKNOWN),
        };

        Ok(Self {
            pick,
            size,
            node: *node,
            bus: bus.clone(),
            session,
            closed,
        })
    }

    /// A new connection to PipeWire that reaches only this stream.
    pub async fn connect(&self) -> Result<OwnedFd, String> {
        let body = (ObjectPath::from(&self.session), Options::new());
        let interface = Some("org.freedesktop.portal.ScreenCast");
        let answer = self
            .bus
            .call_method(Some(PORTAL), DESKTOP, interface, "OpenPipeWireRemote", &body)
            .await
            .map_err(failed)?;
        let remote: zbus::zvariant::OwnedFd = answer.body().deserialize().map_err(failed)?;
        Ok(remote.into())
    }

    /// Whether the person stopped sharing.
    pub async fn is_over(&mut self) -> bool {
        timeout(Duration::ZERO, self.closed.next()).await.is_ok()
    }

    pub async fn stop(self) {
        let path = self.session.clone();
        // The portal also ends a session whose program is gone.
        let _ = self
            .bus
            .call_method(Some(PORTAL), path, Some("org.freedesktop.portal.Session"), "Close", &())
            .await;
    }
}

const UNKNOWN: &str =
    "the portal does not tell which window or area this is; that needs the share picker of the Phenix desktop";
