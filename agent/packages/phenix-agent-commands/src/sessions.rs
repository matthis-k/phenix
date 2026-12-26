//! Preselected journals bind before their conversation is exposed to a frontend.
use super::binding;
use phenix_agent::local::grant::file_key;
#[cfg(unix)]
use phenix_agent::local::grant::object_key;
#[cfg(not(unix))]
use phenix_agent::local::grant::path_key;
use phenix_agent::{
    ImagesCodec,
    conversation::{Conversation, ConversationCodec, PartsCodec, TimesCodec},
};
use phenix_sessions::Grants;
use phenix_storage::{
    Address, Codec, Error as StorageError, Grant, Operation, Registry, Schema, Scope,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{error::Error, io, path::Path};

type LaunchError = Box<dyn Error + Send + Sync>;

#[derive(PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    session: String,
    workspace: String,
    model: binding::Model,
    grants: String,
}

impl Binding {
    pub fn new(session: &str, workspace: String, model: binding::Model, grants: &Grants) -> Self {
        // Store a deterministic digest rather than paths or command arguments.
        let grants = grants.identity().to_string();
        Self {
            session: session.into(),
            workspace,
            model,
            grants: format!("{:x}", Sha256::digest(grants)),
        }
    }
}

struct BindingCodec;

impl Codec for BindingCodec {
    type Value = Binding;

    fn schema(&self) -> Schema {
        Schema {
            name: "agent.launcher.session-binding".into(),
            revision: 1,
            structure: "session,workspace,model,grants".into(),
            codec: "json".into(),
        }
    }

    fn encode(&self, value: &Binding) -> phenix_storage::Result<Vec<u8>> {
        serde_json::to_vec(value).map_err(|_| StorageError::Codec("invalid session binding".into()))
    }

    fn decode(&self, bytes: &[u8]) -> phenix_storage::Result<Binding> {
        serde_json::from_slice(bytes)
            .map_err(|_| StorageError::Codec("invalid session binding".into()))
    }
}

fn directory_key(path: &Path) -> io::Result<String> {
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_dir() {
        return Err(io::Error::other("workspace must be a directory"));
    }
    #[cfg(unix)]
    {
        Ok(object_key(&metadata))
    }
    #[cfg(not(unix))]
    path_key(path)
}

/// Identifies the workspace of a session. The client's directory must be the
/// granted one.
pub(super) fn workspace_key(
    grants: &Grants,
    cwd: Option<&Path>,
    named: Option<&str>,
) -> io::Result<String> {
    let host = match grants.directory() {
        Some(directory) => Some(file_key(directory.root, Path::new("."))?),
        None if named.is_some() => Some(directory_key(Path::new("."))?),
        None => None,
    };
    let presented = cwd.map(directory_key).transpose()?;
    if let (Some(host), Some(client)) = (&host, &presented)
        && host != client
    {
        return Err(io::Error::other(
            "requested workspace differs from the launcher workspace",
        ));
    }
    match (named, host.or(presented)) {
        (Some(id), _) => Ok(format!("project:{id}")),
        (None, Some(key)) => Ok(key),
        (None, None) => directory_key(Path::new(".")),
    }
}

pub(super) fn open(path: &str) -> Result<(Registry, Conversation), LaunchError> {
    let registry = Registry::new();
    if path == ":memory:" {
        registry.mount_memory("conversation")?;
    } else {
        registry.mount_sqlite("conversation", Path::new(path))?;
    }
    let turns = Address::parse("store://conversation/turns")?;
    let images = Address::parse("store://conversation/images")?;
    registry.register(&turns, ConversationCodec.schema())?;
    let parts = Address::parse("store://conversation/parts")?;
    registry.register(&images, ImagesCodec.schema())?;
    registry.register(&parts, PartsCodec.schema())?;
    let times = Address::parse("store://conversation/times")?;
    registry.register(&times, TimesCodec.schema())?;
    let session = registry.session([&turns, &images, &parts, &times].map(|address| {
        Grant::new(
            Scope::Dataset(address.clone()),
            [Operation::Read, Operation::Write],
        )
    }));
    let conversation = Conversation::new(session, turns, None, None)
        .with_images(images)
        .with_parts(parts)
        .with_times(times);
    Ok((registry, conversation))
}

pub(super) fn history(
    path: &str,
    wanted: &Binding,
    adopt: bool,
) -> Result<Conversation, LaunchError> {
    let (registry, conversation) = open(path)?;
    if binding::read(&registry)?.is_some() {
        return Err(io::Error::other("managed history requires its managed launcher").into());
    }
    let address = Address::parse("store://conversation/binding")?;
    let turns = Address::parse("store://conversation/turns")?;
    registry.register(&address, BindingCodec.schema())?;
    let session = registry.session([
        Grant::new(
            Scope::Dataset(address.clone()),
            [Operation::Read, Operation::Write],
        ),
        Grant::new(Scope::Dataset(turns.clone()), [Operation::Read]),
    ]);
    let saved = match session.get(&address, "identity", &BindingCodec)? {
        Some(saved) => saved,
        None => {
            // Index zero is present even when the only record is an interrupted attempt.
            if !adopt && session.get(&turns, "0", &ConversationCodec)?.is_some() {
                return Err(io::Error::other("unbound journal: verify its original workspace, provider, model and grants, then use --adopt-unbound-session once").into());
            }
            match session.compare_exchange(&address, "identity", None, wanted, &BindingCodec) {
                Ok(_) => return Ok(conversation),
                Err(StorageError::Conflict { .. }) => session
                    .get(&address, "identity", &BindingCodec)?
                    .ok_or_else(|| io::Error::other("session binding disappeared"))?,
                Err(error) => return Err(error.into()),
            }
        }
    };
    if saved != *wanted {
        return Err(io::Error::other("session identity, workspace, provider, model or tool grants differ from the stored binding").into());
    }
    Ok(conversation)
}

#[test]
#[cfg(target_os = "linux")]
fn a_client_must_present_the_granted_workspace() {
    let root = std::env::temp_dir().join(format!("phenix-workspace-key-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("source"), "").unwrap();
    let link = root.join("alias");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let grants = crate::fixture_grants(&["--workspace", root.to_str().unwrap()]);
    let key = |path: &Path| workspace_key(&grants, Some(path), None);
    assert_eq!(key(&link).unwrap(), key(&root).unwrap());
    assert!(key(&root.join("source")).is_err());
    assert!(key(Path::new("/")).is_err());
    std::fs::remove_dir_all(root).unwrap();
}
