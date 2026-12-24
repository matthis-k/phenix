//! What a plugin contributes to let people use a session.
use crate::{Service, Source};
use phenix_kernel::CallbackError;
use phenix_plugin::{Contribution, Failure, PluginInstance, PluginSet, Registrar};
use std::collections::BTreeMap;

/// How a front end gets its sessions.
#[derive(Clone, Copy)]
pub enum Run {
    /// Shows one open session, given by ID, until the user is done with it. A
    /// failed turn that should end the program is returned as its [`crate::Problem`].
    One(fn(&Service, &str) -> Result<(), CallbackError>),
    /// Opens sessions itself from the source, until the user is done with them.
    /// The flag tells whether they are stored and can be opened again.
    Hosting(fn(&Service, bool, Source) -> Result<(), CallbackError>),
}

/// Lets people use sessions. It is itself a loadable plugin.
#[derive(Clone, Copy)]
pub struct Frontend {
    id: &'static str,
    pub run: Run,
}

impl Frontend {
    /// A front end for one session.
    pub fn new(id: &'static str, run: fn(&Service, &str) -> Result<(), CallbackError>) -> Self {
        Self {
            id,
            run: Run::One(run),
        }
    }

    /// A front end that opens its own sessions.
    pub fn hosting(
        id: &'static str,
        run: fn(&Service, bool, Source) -> Result<(), CallbackError>,
    ) -> Self {
        Self {
            id,
            run: Run::Hosting(run),
        }
    }
}

impl Contribution for Frontend {
    const KIND: &'static str = "agent.frontend";
    fn id(&self) -> &str {
        self.id
    }
}

impl PluginInstance for Frontend {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        registrar.add(*self)
    }
}

/// The front ends of the loaded plugins by name. Two with one name are an error.
pub fn frontends(set: &PluginSet) -> Result<BTreeMap<&'static str, Frontend>, String> {
    let mut found = BTreeMap::new();
    for snapshot in set.snapshots() {
        for (_, kind, id) in snapshot.keys() {
            if kind == Frontend::KIND
                && let Some(frontend) = snapshot.get::<Frontend>(id)
                && found.insert(frontend.id, *frontend).is_some()
            {
                return Err(format!(
                    "plugin {:?}: front end {id:?} is already provided by another plugin",
                    snapshot.name()
                ));
            }
        }
    }
    Ok(found)
}
