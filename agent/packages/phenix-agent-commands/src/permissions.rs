//! The user's file with the permissions of each sandbox.
use phenix_sessions::{Access, Permissions, Sandboxes};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Rule {
    None,
    Read,
    Write,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Rules {
    files: BTreeMap<String, Rule>,
    network: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Settings {
    /// For every sandbox, unless it has a rule of its own for the same path.
    all: Rules,
    chats: Rules,
    agents: Rules,
    checks: Rules,
}

fn resolve(all: &Rules, own: &Rules, home: &Path) -> Result<Permissions, String> {
    let mut permissions = Permissions::OPEN;
    for (name, rule) in all.files.iter().chain(&own.files) {
        let path = match name.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                home.join(rest.trim_start_matches('/'))
            }
            _ => PathBuf::from(name),
        };
        // A wrong path would protect nothing, so it is an error.
        let path = path
            .canonicalize()
            .map_err(|error| format!("{name}: {error}"))?;
        let access = match rule {
            Rule::None if path.parent().is_none() => {
                return Err("/ cannot be \"none\", or no program would run".into());
            }
            Rule::None => Access::None,
            Rule::Read => Access::Read,
            Rule::Write => Access::Write,
        };
        permissions.files.insert(path, access);
    }
    permissions.network = own.network.or(all.network).unwrap_or(true);
    Ok(permissions)
}

fn parse(text: &str, home: &Path) -> Result<Sandboxes, String> {
    let settings: Settings = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let resolve = |own| resolve(&settings.all, own, home);
    Ok(Sandboxes {
        chats: resolve(&settings.chats)?,
        agents: resolve(&settings.agents)?,
        checks: resolve(&settings.checks)?,
    })
}

pub fn read(path: &Path) -> io::Result<Sandboxes> {
    let home = std::env::home_dir().unwrap_or_default();
    std::fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| parse(&text, &home))
        .and_then(|mut found| {
            // A command must not change its own rules.
            let file = path.canonicalize().map_err(|error| error.to_string())?;
            for permissions in [&mut found.chats, &mut found.agents, &mut found.checks] {
                let rule = permissions.files.entry(file.clone());
                rule.or_insert(Access::Read);
            }
            Ok(found)
        })
        .map_err(|error| io::Error::other(format!("permissions in {}: {error}", path.display())))
}

#[test]
fn each_sandbox_has_its_own_rules() {
    let home = std::env::temp_dir().join(format!("phenix-permissions-{}", std::process::id()));
    std::fs::create_dir_all(home.join("notes/public")).unwrap();
    let real = home.canonicalize().unwrap();
    let text = r#"{
        "all": {"files": {"~": "read", "~/notes": "none"}, "network": false},
        "chats": {"files": {"~/notes": "write"}, "network": true},
        "agents": {"files": {"~/notes/public": "read"}}
    }"#;
    let found = parse(text, &home).unwrap();
    let rule = |permissions: &Permissions, path| permissions.rule(&real.join(path)).unwrap().1;
    assert_eq!(rule(&found.chats, "notes/a"), Access::Write);
    assert_eq!(rule(&found.agents, "other"), Access::Read);
    assert_eq!(rule(&found.agents, "notes/public/a"), Access::Read);
    assert!(found.agents.hides(&real.join("notes/a")) && found.checks.hides(&real.join("notes")));
    assert!(found.chats.network && !found.agents.network);
    for wrong in [
        r#"{"all": {"files": {"~/missing": "none"}}}"#,
        r#"{"all": {"files": {"/": "none"}}}"#,
        r#"{"all": {"files": {"~": "execute"}}}"#,
        r#"{"chat": {}}"#,
    ] {
        assert!(parse(wrong, &home).is_err(), "{wrong}");
    }
    std::fs::remove_dir_all(home).unwrap();
}
