//! What the user lets commands and file tools of sessions do. Rules only take away
//! from the user's own permissions.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// From the least to the most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    None,
    Read,
    Write,
}

/// The rules of one kind of sandbox.
#[derive(Clone, Debug)]
pub struct Permissions {
    /// By canonical path. The closest rule above a file applies.
    pub files: BTreeMap<PathBuf, Access>,
    pub network: bool,
}

impl Permissions {
    pub const OPEN: Self = Self {
        files: BTreeMap::new(),
        network: true,
    };

    /// The closest rule for a canonical path.
    pub fn rule(&self, path: &Path) -> Option<(&Path, Access)> {
        path.ancestors().find_map(|above| {
            let (path, access) = self.files.get_key_value(above)?;
            Some((path.as_path(), *access))
        })
    }

    /// What both allow.
    pub fn within(&self, limit: &Self) -> Self {
        let access = |rules: &Self, path| rules.rule(path).map_or(Access::Write, |(_, one)| one);
        let paths = self.files.keys().chain(limit.files.keys());
        let files = paths.map(|path| (path.clone(), access(self, path).min(access(limit, path))));
        Self {
            files: files.collect(),
            network: self.network && limit.network,
        }
    }

    pub fn hides(&self, path: &Path) -> bool {
        matches!(self.rule(path), Some((_, Access::None)))
    }
}

/// The user's rules for every kind of sandbox, as written. What a session starts can
/// do no more than that session, so read them through [`Self::of_agents`] or apply
/// them together.
#[derive(Clone, Debug)]
pub struct Sandboxes {
    pub chats: Permissions,
    /// Sessions that another session started.
    pub agents: Permissions,
    pub checks: Permissions,
}

impl Sandboxes {
    pub const OPEN: Self = Self {
        chats: Permissions::OPEN,
        agents: Permissions::OPEN,
        checks: Permissions::OPEN,
    };

    pub fn of_agents(&self) -> Permissions {
        self.agents.within(&self.chats)
    }
}

#[test]
fn nobody_passes_on_more_than_they_have() {
    use Access::{None, Read, Write};
    let rules = |rules: &[(&str, Access)]| Permissions {
        files: rules
            .iter()
            .map(|(path, one)| (path.into(), *one))
            .collect(),
        network: true,
    };
    let chat = rules(&[("/h", Read), ("/h/a", None), ("/h/w", Write)]);
    let agent = rules(&[("/h/a/b", Write), ("/h/w", Read), ("/x", None)]);
    let found = agent.within(&chat);
    for (path, access) in [
        ("/h/c", Read),
        ("/h/a/b/c", None),
        ("/h/w/c", Read),
        ("/x/y", None),
    ] {
        assert_eq!(found.rule(Path::new(path)).unwrap().1, access, "{path}");
    }
    assert!(found.rule(Path::new("/other")).is_none());
}
