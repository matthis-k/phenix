//! Advanced is an explicit host composition. Only the project environment
//! gets a directory handle. History search sees this session's completed text.
use super::{BTreeMap, Conversation, Environment, Error, File, Tool, io, sessions::workspace_key};
use phenix_sessions::{FileAccess, FileTools, Grants, Source, ToolApproval};
use serde_json::{Value, json};

const RECENT: usize = 12;
const SEARCH: &str = "history-search";
const PROJECT: &str = "project";
type LaunchError = Box<dyn Error + Send + Sync>;

pub struct ChatTools {
    pub local: Environment,
    pub additional: BTreeMap<String, Environment>,
    pub context_turns: Option<usize>,
}

impl ChatTools {
    pub fn basic(grants: &Grants) -> Result<Self, LaunchError> {
        Ok(Self {
            local: grants.tools()?,
            additional: BTreeMap::new(),
            context_turns: None,
        })
    }
}

pub fn capabilities() -> Value {
    json!({"environment": PROJECT, "contextTurns": RECENT,
        "tools": [SEARCH, "workspace-list", "workspace-read"], "approval": "once"})
}

#[cfg(target_os = "linux")]
pub fn project(grants: &Grants) -> io::Result<File> {
    use std::os::unix::fs::MetadataExt;
    let root = grants
        .only_directory()
        .ok_or_else(|| {
            io::Error::other(
                "Advanced requires only --workspace pointing at the launcher directory",
            )
        })?
        .try_clone()?;
    let granted = root.metadata()?;
    let cwd = std::fs::metadata(".")?;
    if (granted.dev(), granted.ino()) != (cwd.dev(), cwd.ino()) {
        return Err(io::Error::other(
            "workspace differs from launcher directory",
        ));
    }
    Ok(root)
}

#[cfg(not(target_os = "linux"))]
pub fn project(_: &Grants) -> io::Result<File> {
    Err(io::Error::other(
        "Advanced project reads require Linux openat2",
    ))
}

fn search(history: &Conversation, query: String) -> Result<String, String> {
    if query.trim().is_empty() || query.len() > 256 {
        return Err("expected a nonempty search string up to 256 bytes".into());
    }
    let turns = history.load().map_err(|_| "history unavailable")?;
    let mut hits = Vec::new();
    for (index, turn) in turns.iter().enumerate().rev() {
        for (role, text) in [("user", &turn.prompt), ("assistant", &turn.assistant)] {
            if let Some(offset) = text.find(&query) {
                let start = text.ceil_char_boundary(offset.saturating_sub(96));
                let end = text.floor_char_boundary((offset + query.len() + 192).min(text.len()));
                hits.push(json!({"turn": index+1, "role": role, "excerpt": &text[start..end]}));
                if hits.len() == 6 {
                    return Ok(Value::Array(hits).to_string());
                }
            }
        }
    }
    Ok(Value::Array(hits).to_string())
}

pub fn extend(
    mut base: ChatTools,
    files: FileTools,
    root: &File,
    conversation: &Conversation,
    destination: String,
) -> Result<(ChatTools, ToolApproval), LaunchError> {
    let project = std::env::current_dir()?;
    let approval = ToolApproval::new(PROJECT, format!("{destination} · root {project:?}"));
    let access = FileAccess::ApprovedRead(approval.clone());
    let project = files.add(Environment::new(), root, access)?;
    let history = conversation.clone();
    base.local = base.local.with_tool(
        Tool::new(SEARCH, move |query: String| search(&history, query))
            .description("Search completed user and assistant messages in this session by literal text. Returns up to six recent excerpts."),
    );
    if base.additional.insert(PROJECT.into(), project).is_some() {
        return Err(io::Error::other("duplicate project environment").into());
    }
    base.context_turns = Some(RECENT);
    Ok((base, approval))
}

/// Explicit ephemeral fixture for installed clients. Uses the real
/// Advanced tools and policy with deterministic model requests.
pub fn fixture(
    serve: super::HostedRun,
    files: FileTools,
    grants: Grants,
    limits: super::TurnLimits,
) -> Result<(), LaunchError> {
    use super::{Composition, MockModel, harness};
    let root = project(&grants)?;
    serve(
        &phenix_sessions::Service::new(),
        false,
        Source::Preselected {
            workspace: &|cwd| Ok(workspace_key(&grants, Some(cwd), None)?),
            compose: &mut |_, _, _| {
                let conversation = super::open_history(":memory:")?.1;
                let base = ChatTools::basic(&Grants::default())?;
                let (tools, gate) =
                    extend(base, files, &root, &conversation, "offline fixture".into())?;
                let host = harness::compose(
                    |_| MockModel {
                        environment: PROJECT.into(),
                        environment_by_prompt: BTreeMap::from([("recall".into(), "local".into())]),
                        tool_by_prompt: BTreeMap::from([
                            ("read".into(), "workspace-read".into()),
                            ("list".into(), "workspace-list".into()),
                            ("link".into(), "workspace-read".into()),
                            ("recall".into(), SEARCH.into()),
                        ]),
                        arguments_by_prompt: BTreeMap::from([
                            ("read".into(), "sample.txt".to_owned().into()),
                            ("list".into(), ".".to_owned().into()),
                            ("link".into(), "link.txt".to_owned().into()),
                            ("recall".into(), "read".to_owned().into()),
                        ]),
                        ..Default::default()
                    },
                    tools.local,
                    tools.additional,
                    Composition {
                        extensions: vec![conversation.extension()],
                        ..Default::default()
                    },
                )?;
                Ok(phenix_sessions::Agent::new(host, conversation, limits)
                    .with_read_only_approval(gate))
            },
        },
    )
}

#[test]
#[cfg(target_os = "linux")]
fn project_accepts_only_the_launch_directory_and_no_other_grants() {
    let path = std::env::current_dir().unwrap();
    let here = path.to_str().unwrap();
    let parent = path.parent().unwrap().to_str().unwrap();
    let file = format!("other={here}/Cargo.toml");
    let accepts = |options: &[&str]| project(&crate::fixture_grants(options)).is_ok();
    assert!(!accepts(&[]));
    assert!(!accepts(&["--workspace-write", here]));
    assert!(!accepts(&["--workspace", parent]));
    assert!(!accepts(&["--workspace", here, "--file", &file]));
    assert!(!accepts(&[
        "--workspace",
        here,
        "--command",
        r#"check=["true"]"#
    ]));
    assert!(accepts(&["--workspace", here]));
}

#[test]
#[cfg(target_os = "linux")]
fn advanced_keeps_every_basic_plugin_contribution_and_codec() {
    use super::{Composition, MockModel, harness, providers};
    use std::collections::BTreeSet;
    let compose = |advanced: bool| {
        let (_, history) = super::open_history(":memory:").unwrap();
        // Nonempty base exercises local grants, extra environments and codec binding.
        let sample = format!("sample={}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
        let grants = crate::fixture_grants(&["--file", &sample]);
        let mut base = ChatTools::basic(&grants).unwrap();
        base.additional.insert(
            "other".into(),
            Environment::new().with_tool(Tool::new("echo", |text: String| Ok(text))),
        );
        let tools = if advanced {
            extend(
                base,
                FileTools::find(providers::fixture()).unwrap(),
                &File::open(".").unwrap(),
                &history,
                "test".into(),
            )
            .unwrap()
            .0
        } else {
            base
        };
        let models = harness::Models::new().try_with_tool_contributions(
            harness::DEFAULT_MODEL_PLUGIN,
            |context, contributions| {
                let bindings = super::chat_codecs(contributions)?.bind(&context.tools)?;
                assert!(bindings.iter().any(|b| b.environment() == "other"));
                assert!(
                    bindings
                        .iter()
                        .any(|b| b.descriptor().name == phenix_agent::local::READ_TEXT)
                );
                Ok(MockModel::default())
            },
        );
        let host = harness::compose_selected(
            models,
            Default::default(),
            tools.local,
            tools.additional,
            Composition {
                extensions: vec![history.extension()],
                ..Default::default()
            },
        )
        .unwrap();
        let mut plugins = BTreeSet::new();
        for snapshot in host.plugins().snapshots() {
            plugins.insert((snapshot.name().to_owned(), String::new(), String::new()));
            for (owner, kind, id) in snapshot.keys() {
                plugins.insert((owner.to_owned(), kind.to_owned(), id.to_owned()));
            }
        }
        plugins
    };
    let basic = compose(false);
    let advanced = compose(true);
    assert!(
        basic.is_subset(&advanced),
        "lost {:?}",
        basic.difference(&advanced)
    );
    assert!(advanced.len() > basic.len());
}
