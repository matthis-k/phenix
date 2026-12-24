//! What a plugin contributes to let people use a session.
use crate::Service;
use phenix_kernel::CallbackError;
use phenix_plugin::{Contribution, Failure, PluginInstance, PluginSet, Registrar};
use std::collections::BTreeMap;

type Run = fn(&Service, &str) -> Result<(), CallbackError>;

/// Shows one open session, given by ID, until the user is done with it. A failed
/// turn that should end the program is returned as its [`crate::Problem`].
///
/// It is itself a loadable plugin.
#[derive(Clone, Copy)]
pub struct Frontend {
    id: &'static str,
    run: Run,
}

impl Frontend {
    pub fn new(id: &'static str, run: Run) -> Self {
        Self { id, run }
    }

    pub fn run(&self, service: &Service, session: &str) -> Result<(), CallbackError> {
        (self.run)(service, session)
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
