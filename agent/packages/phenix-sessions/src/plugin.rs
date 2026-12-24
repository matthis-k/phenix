//! What a plugin can add to sessions.
use crate::{Info, Service};
use phenix_agent::{
    harness::{Composition, Environment, Extension},
    model::context::Skill,
};
use phenix_kernel::{CallbackError, Key};
use phenix_plugin::{Contribution, Failure, PluginInstance, PluginSet, Registrar};
use std::sync::Arc;

/// The session being composed.
pub struct Context<'a> {
    pub service: &'a Service,
    pub session: &'a Info,
}

/// Everything a plugin may change before the model is composed.
#[derive(Default)]
pub struct Parts {
    /// Tools in the `local` environment. Bring JSON codecs for argument types
    /// other than text.
    pub tools: Environment,
    /// Instructions the model sees in every turn.
    pub skills: Vec<Skill>,
    /// Set this when a tool can change something that a later turn cannot
    /// inspect. An interrupted call then waits for the user's review.
    pub outside_effects: bool,
}

const SKILLS: &str = "session-skills";

struct Skills(Vec<Skill>);

impl PluginInstance for Skills {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        self.0
            .iter()
            .try_for_each(|skill| registrar.add(skill.clone()))
    }
}

impl Parts {
    /// Select the skills in `composition` and return the tools.
    pub fn compose(self, composition: &mut Composition) -> Environment {
        if !self.skills.is_empty() {
            let keys = self.skills.iter().map(|skill| Key::new(SKILLS, &*skill.id));
            composition.skills.extend(keys);
            let skills = Skills(self.skills);
            composition
                .extensions
                .push(Extension::new(SKILLS, skills, |_, _| Ok(())));
        }
        self.tools
    }
}

pub trait SessionPlugin: Send + Sync {
    /// Called once, before the first session.
    fn start(&self, _service: &Service) -> Result<(), CallbackError> {
        Ok(())
    }

    /// Called whenever a session is composed, also when a stored one is
    /// opened again. Offer a tool in every session whose history may contain
    /// it, because a provider needs its codec to replay the call.
    fn extend(&self, _context: &Context, parts: Parts) -> Result<Parts, CallbackError> {
        Ok(parts)
    }
}

/// Contributes a [`SessionPlugin`]. It is itself a loadable plugin.
#[derive(Clone)]
pub struct SessionExtension {
    id: String,
    plugin: Arc<dyn SessionPlugin>,
}

impl SessionExtension {
    pub fn new(id: impl Into<String>, plugin: impl SessionPlugin + 'static) -> Self {
        Self {
            id: id.into(),
            plugin: Arc::new(plugin),
        }
    }
}

impl Contribution for SessionExtension {
    const KIND: &'static str = "agent.session";
    fn id(&self) -> &str {
        &self.id
    }
}

impl PluginInstance for SessionExtension {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        registrar.add(self.clone())
    }
}

/// The session plugins among the loaded ones, in name order.
pub fn plugins(set: &PluginSet) -> Vec<Arc<dyn SessionPlugin>> {
    let mut found = Vec::new();
    for snapshot in set.snapshots() {
        for (_, kind, id) in snapshot.keys() {
            if kind == SessionExtension::KIND
                && let Some(extension) = snapshot.get::<SessionExtension>(id)
            {
                found.push((id.to_owned(), extension.plugin.clone()));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.into_iter().map(|(_, plugin)| plugin).collect()
}
