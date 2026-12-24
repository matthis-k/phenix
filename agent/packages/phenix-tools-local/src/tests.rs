use super::*;
use phenix_agent::{
    AgentEvent, ToolValue,
    frontend::run_turn,
    harness::{self, Composition},
    local::workspace::{
        READ,
        edit::{EDIT, Edit},
    },
    mock::MockModel,
};
use phenix_launcher::{Command, Constructor, Plugins, clap, command, load};
use phenix_provider_json::Codecs;
use phenix_sessions::Grants;
use std::process::ExitCode;

const RUN_COMMAND: Constructor = || {
    let run = clap::Command::new(RUN).no_binary_name(true);
    Ok(Box::new(Command::new(run, |_, _| Ok(ExitCode::SUCCESS))))
};
const FILES_PLUGIN: Constructor = || Ok(Box::new(files()?));
const COMMANDS_PLUGIN: Constructor = || Ok(Box::new(commands()?));

fn grants(options: &[&str]) -> Result<Grants, CallbackError> {
    let manifest = [
        ("commands", COMMANDS_PLUGIN),
        ("files", FILES_PLUGIN),
        ("run", RUN_COMMAND),
    ];
    let plugins: Plugins = Box::leak(Box::new(load(&manifest)?));
    Grants::open(
        plugins,
        &command(plugins, RUN)?.try_get_matches_from(options)?,
    )
}

#[test]
fn options_become_grants_only_if_they_are_valid() {
    let here = std::env::current_dir().unwrap();
    let here = here.to_str().unwrap();
    let file = format!("one={here}/Cargo.toml");
    assert!(grants(&[]).unwrap().is_empty());
    let check = r#"check=["true"]"#;
    for refused in [
        &["--workspace", "."][..],
        &["--workspace", here, "--workspace-write", here],
        &["--file", "one"],
        &["--file", "one=Cargo.toml"],
        &["--file", "a:b=/dev/null"],
        &["--file", &file, "--file", &file],
        &["--command", check],
        &["--workspace", here, "--command", "check=true"],
        &["--workspace", here, "--command", check, "--command", check],
    ] {
        assert!(grants(refused).is_err(), "{refused:?}");
    }
    let identities: Vec<_> = [
        &["--workspace", here][..],
        &["--workspace-write", here],
        &["--file", &file],
        &["--workspace", here, "--command", check],
        &["--workspace", here, "--command", r#"check=["false"]"#],
    ]
    .into_iter()
    .map(|options| grants(options).unwrap().identity().to_string())
    .collect();
    for (index, identity) in identities.iter().enumerate() {
        assert!(!identities[..index].contains(identity), "{identity}");
        assert!(!identity.contains(here));
    }
}

#[test]
fn granted_root_identity_and_write_authority_survive_session_composition() {
    let root = std::env::temp_dir().join(format!("phenix-cli-workspace-{}", std::process::id()));
    let moved = root.with_extension("moved");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("source"), "original").unwrap();
    let path = root.to_str().unwrap();
    let read = grants(&["--workspace", path]).unwrap();
    let write = grants(&["--workspace-write", path]).unwrap();
    let link = root.join("alias");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let link = link.to_str().unwrap();
    assert!(grants(&["--workspace", link]).is_err());
    assert!(grants(&["--file", &format!("note={link}/source")]).is_ok());
    std::fs::rename(&root, &moved).unwrap();
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("source"), "ungranted").unwrap();

    for (granted, writable) in [(&read, false), (&write, true)] {
        let models = harness::Models::new().try_with_tool_contributions(
            harness::DEFAULT_MODEL_PLUGIN,
            |context, contributions| {
                let tools = &context.tools["local"];
                assert_eq!(tools.contains_key(EDIT), writable);
                assert_eq!(tools.contains_key("workspace-create"), writable);
                assert!(tools.contains_key(READ));
                let mut codecs = Codecs::new();
                codecs.register(phenix_provider_json::text())?;
                let codecs = codecs.with_selected(contributions)?;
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
                    tool_by_prompt: [("read".into(), READ.into()), ("edit".into(), EDIT.into())]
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
            granted.tools().unwrap(),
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
            assert!(events.contains(&AgentEvent::Delta("tool failed: tool unavailable: ".into())));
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
