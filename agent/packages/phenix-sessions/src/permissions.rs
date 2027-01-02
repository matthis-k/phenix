//! What the user lets commands and file tools of sessions do. Rules only take away
//! from the user's own permissions.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    pub fn hides(&self, path: &Path) -> bool {
        matches!(self.rule(path), Some((_, Access::None)))
    }
}

/// The user's rules for every kind of sandbox.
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
}
