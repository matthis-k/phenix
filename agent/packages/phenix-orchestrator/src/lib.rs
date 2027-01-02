//! Session plugins that let one session direct others.
//!
//! - [`agents`] gives every session that the user opened tools to start
//!   sessions on other models, write to them and stop them.
//! - [`review`] lets two models work on one change: both assess it, one writes,
//!   the other reviews, and they swap until both approve the same commit. It
//!   also lets several models review the project together: each alone first,
//!   then each checks the findings of the others.
//! - [`log`] records what the sessions do, and adds a command that shows where
//!   work was done twice.
//! - [`shell`] lets the user's chats and agents with a worktree run any command,
//!   if the user allows it.
//! - [`project_map`] tells sessions what is where in the project.
//! - [`chat_search`] lets the user's own chat search the project.
//!
//! Each is one entry in the program's plugin list and works without the others.
//! Sessions never talk to each other directly: this program passes messages on.
mod agents;
mod ask;
mod changes;
mod checks;
mod code;
mod command;
mod git;
mod joint;
mod log;
mod map;
mod review;
mod sandbox;
mod shell;
mod tools;

use phenix_launcher::Error;
use phenix_plugin::{Failure, PluginInstance, Registrar};
use phenix_sessions::SessionExtension;

/// The user must fix this, so it says how.
const NO_PROJECT: &str = "the user did not give agents a project: \
start Phenix with --agent-project PATH, or set PHENIX_AGENT_PROJECT before starting Neovim";

pub fn agents(options: &str) -> Result<impl PluginInstance + use<>, Error> {
    let plugin = agents::Agents::new(serde_json::from_str(options)?);
    Ok(SessionExtension::new("agents", plugin))
}

pub fn review(options: &str) -> Result<impl PluginInstance + use<>, Error> {
    let plugin = review::Reviews::new(serde_json::from_str(options)?);
    Ok(SessionExtension::new("review", plugin))
}

struct LogPlugin(SessionExtension);

impl PluginInstance for LogPlugin {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        self.0.contribute(registrar)?;
        registrar.add(log::command())
    }
}

pub fn log() -> Result<impl PluginInstance, Error> {
    Ok(LogPlugin(SessionExtension::new("log", log::Log)))
}

pub fn shell() -> Result<impl PluginInstance, Error> {
    Ok(SessionExtension::new(shell::SHELL, shell::Shell))
}

pub fn project_map() -> Result<impl PluginInstance, Error> {
    Ok(SessionExtension::new(
        "project-map",
        map::ProjectMap::default(),
    ))
}

pub fn chat_search() -> Result<impl PluginInstance, Error> {
    Ok(SessionExtension::new("chat-search", code::ChatSearch))
}
