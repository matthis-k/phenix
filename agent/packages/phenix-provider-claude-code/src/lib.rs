//! Claude through the user's own installed, unmodified Claude Code.
//!
//! Each turn runs `claude -p` once. Claude Code signs in, stores its
//! credentials and contacts Anthropic itself; this crate never reads, stores or
//! forwards them. Sign in with `claude` in a terminal first. Anthropic does not
//! permit third-party applications to offer that sign-in themselves:
//! <https://code.claude.com/docs/en/legal-and-compliance>
//!
//! Phenix keeps the conversation. Claude Code gets no project settings and no
//! session storage, so every run receives the whole history as text. Its own
//! tools are off. It sees the selected Phenix tools through a private loopback
//! MCP server, which only forwards each call to the ordinary agent loop. The
//! process waits there while Phenix asks for approval and runs the tool.
use phenix_agent::{
    ModelInput, TurnPrompt,
    model::{Model, ModelBackend, ModelProfile, ModelStream},
};
use phenix_graph::{Failure, process::Cancellation};
use phenix_provider::{
    Anonymous, ConnectionDefinition, Endpoint, Limits, ModelBuild, ModelDiscovery, ModelProtocol,
    ProtocolDefinition, ProviderDefinition, valid_effort,
};
use phenix_provider_json::Codecs;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

mod control;
mod models;
mod prompt;
mod session;
mod sign_in;
mod stream;
mod tools;
mod usage;

use session::Session;

pub const PROVIDER: &str = "claude-code";
pub const CONNECTION: &str = "local";
const EXECUTABLE: &str = "claude";

/// Runs `claude` from `PATH`. The connection is anonymous because Phenix
/// supplies no credential, not because Claude Code runs without an account.
pub fn definition() -> Result<ProviderDefinition, Failure> {
    ProviderDefinition::new(
        PROVIDER,
        vec![
            ConnectionDefinition::new(
                CONNECTION,
                // Required by the declaration. Only Claude Code contacts Anthropic.
                Endpoint::new("https://api.anthropic.com")?,
                Anonymous,
                vec![ProtocolDefinition::new(ClaudeCode::new(EXECUTABLE))?],
            )?
            .with_label("Claude plan")
            .with_readiness(sign_in::Status(EXECUTABLE.into()))
            .with_usage(usage::PlanUsage(EXECUTABLE.into())),
        ],
    )
}

/// Model protocol that starts one Claude Code process per response.
pub struct ClaudeCode {
    executable: PathBuf,
}

impl ClaudeCode {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
        }
    }
}

impl ModelProtocol for ClaudeCode {
    fn id(&self) -> &str {
        "claude-code"
    }

    fn default_discovery(&self) -> Option<Arc<dyn ModelDiscovery>> {
        Some(Arc::new(models::Offered(self.executable.clone())))
    }

    fn model(&self, build: ModelBuild) -> Result<Model, Failure> {
        let ModelBuild {
            provider,
            model,
            effort,
            codecs,
            limits,
            ..
        } = build;
        if !valid_model(&model) {
            return Err(fail("invalid Claude Code model ID"));
        }
        // Like the model, this becomes a process argument.
        if effort.as_deref().is_some_and(|level| !valid_effort(level)) {
            return Err(fail("invalid Claude Code effort"));
        }
        if limits.completion_tokens.is_some() {
            return Err(fail("Claude Code cannot enforce a completion token limit"));
        }
        let executable = self.executable.clone();
        Ok(Model::new(
            format!("{provider}-model"),
            ModelProfile::new(provider, model),
            move || Backend {
                executable: executable.clone(),
                effort: effort.clone(),
                codecs: codecs.clone(),
                limits,
                paused: Paused::default(),
            },
        ))
    }
}

/// The ID becomes a process argument and must not read as an option.
fn valid_model(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._:/@[]".contains(&b))
}

/// Where a response leaves its process when the model requests a tool.
/// Dropping the backend during that wait stops the process.
type Paused = Arc<Mutex<Option<Session>>>;

fn pause(paused: &Paused, session: Option<Session>) -> Option<Session> {
    std::mem::replace(
        &mut *paused.lock().unwrap_or_else(PoisonError::into_inner),
        session,
    )
}

struct Backend {
    executable: PathBuf,
    effort: Option<String>,
    codecs: Codecs,
    limits: Limits,
    paused: Paused,
}

impl ModelBackend for Backend {
    fn respond(
        &mut self,
        input: ModelInput,
        profile: &ModelProfile,
        cancellation: Option<Cancellation>,
    ) -> Result<ModelStream, Failure> {
        let paused = pause(&self.paused, None);
        let session = match input {
            ModelInput::Prompt(TurnPrompt {
                text,
                images,
                context,
            }) => {
                drop(paused);
                Session::start(
                    &self.executable,
                    &profile.model,
                    self.effort.as_deref(),
                    prompt::render(&text, &images, &context, &self.codecs)?,
                    self.codecs.bind(&context.tools)?,
                    self.limits,
                )?
            }
            ModelInput::ToolResult(result) => {
                let mut session =
                    paused.ok_or_else(|| fail("tool feedback without a Claude Code turn"))?;
                session.feedback(&result, &self.codecs)?;
                session
            }
        };
        Ok(Box::new(session.respond(self.paused.clone(), cancellation)))
    }
}

fn fail(message: impl Into<String>) -> Failure {
    Failure::application_message(message)
}
