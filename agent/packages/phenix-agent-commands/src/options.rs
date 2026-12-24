//! Typed options of the commands. The host resolves plugin identities and grants.
use clap::{Args, Subcommand};
use phenix_agent::frontend::TurnLimits;
use phenix_provider::Limits;
use phenix_sessions::Project;
use std::{collections::BTreeMap, io, path::PathBuf, time::Duration};

#[derive(Args)]
pub struct RunArgs {
    /// How to use the agent: the name of a front-end plugin, such as acp or terminal.
    #[arg(long)]
    pub frontend: String,
    /// Host composition profile (local, managed, advanced or read-fixture).
    #[arg(long)]
    pub profile: String,
    /// Provider identity; omit for managed or advanced sessions with model selection.
    #[arg(long)]
    pub provider: Option<String>,
    /// Host-granted account identity PROVIDER/CONNECTION/UUID[=LABEL].
    #[arg(long)]
    pub grant_account: Vec<String>,
    /// Provision a stable local account for this trusted PROVIDER/CONNECTION.
    #[arg(long)]
    pub grant_provider: Vec<String>,
    /// Allow one anonymous PROVIDER/CONNECTION/PROTOCOL/MODEL in managed sessions.
    #[arg(long, requires = "session_root")]
    pub grant_anonymous_model: Vec<String>,
    /// Where managed accounts keep secrets: auto, keyring or file.
    #[arg(long)]
    pub credential_store: Option<String>,
    /// Exact provider connection, required for remote providers.
    #[arg(long)]
    pub connection: Option<String>,
    /// Exact model protocol, required for remote providers.
    #[arg(long)]
    pub protocol: Option<String>,
    /// Exact remote model ID.
    #[arg(long)]
    pub model: Option<String>,
    /// Credential source, not a secret value.
    #[arg(long)]
    pub credential: Option<String>,
    /// Database of the session, for a front end with only one, such as terminal; :memory: selects ephemeral storage.
    #[arg(long, conflicts_with_all = ["session_root", "ephemeral"])]
    pub database: Option<String>,
    /// Private session root, for a front end that opens its own sessions, such as acp.
    #[arg(long, conflicts_with = "ephemeral")]
    pub session_root: Option<String>,
    /// Ephemeral fixture storage instead of a session root.
    #[arg(long)]
    pub ephemeral: bool,
    #[command(flatten)]
    pub identity: SessionIdentityArgs,
    #[command(flatten)]
    pub grants: Grants,
    #[command(flatten)]
    pub agents: AgentArgs,
    #[command(flatten)]
    pub turn: TurnLimitArgs,
    #[command(flatten)]
    pub provider_limits: ProviderLimitArgs,
}

#[derive(Args, Default)]
pub struct SessionIdentityArgs {
    /// Stable host-selected workspace ID for a preselected durable session.
    #[arg(long, value_parser = workspace_id)]
    pub workspace_id: Option<String>,
    /// Bind an older populated journal after verifying its original configuration.
    #[arg(long)]
    pub adopt_unbound_session: bool,
}

fn workspace_id(value: &str) -> Result<String, &'static str> {
    if !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    {
        Ok(value.into())
    } else {
        Err("expected 1 to 128 ASCII letters, digits, dots, hyphens or underscores")
    }
}

#[derive(Args)]
pub struct ProviderConnection {
    #[arg(long)]
    pub provider: String,
    #[arg(long)]
    pub connection: String,
    /// env:, file:, keyring: or explicitly anonymous.
    #[arg(long)]
    pub credential: String,
}

#[derive(Subcommand)]
pub enum ProviderCommand {
    /// List loaded provider identities.
    List {
        /// Include connection, protocol and verification support metadata.
        #[arg(long)]
        details: bool,
    },
    /// Verify a new key from stdin, then save to an explicit writable slot.
    Authenticate {
        #[command(flatten)]
        selection: ProviderConnection,
        #[command(flatten)]
        limits: ProviderLimitArgs,
    },
    /// Request a catalog observation for one protocol.
    Models {
        #[command(flatten)]
        selection: ProviderConnection,
        #[arg(long)]
        protocol: String,
        #[command(flatten)]
        limits: ProviderLimitArgs,
    },
    /// Verify a credential if the provider declares a verification method.
    Verify {
        #[command(flatten)]
        selection: ProviderConnection,
        #[command(flatten)]
        limits: ProviderLimitArgs,
    },
}

#[derive(Subcommand)]
pub enum CredentialCommand {
    /// Import exact secret bytes from stdin into a writable slot.
    Save {
        #[arg(long)]
        source: String,
    },
    /// Clear a writable secret slot.
    Clear {
        #[arg(long)]
        source: String,
    },
}

#[derive(Subcommand)]
pub enum RecoveryCommand {
    List {
        #[arg(long)]
        database: String,
    },
    Acknowledge {
        #[arg(long)]
        database: String,
        #[arg(long)]
        attempt: usize,
        #[arg(long)]
        revision: String,
        #[arg(long)]
        note: String,
    },
}

#[derive(Args, Default)]
pub struct Grants {
    /// Grant a read-only workspace root.
    #[arg(long, conflicts_with = "workspace_write")]
    workspace: Option<String>,
    /// Grant a writable workspace root.
    #[arg(long)]
    workspace_write: Option<String>,
    /// Grant a file as ALIAS=/absolute/path (repeatable).
    #[arg(long, value_name = "ALIAS=PATH")]
    file: Vec<String>,
    /// Grant fixed executable arguments as ALIAS=JSON (repeatable).
    #[arg(long, value_name = "ALIAS=JSON")]
    command: Vec<String>,
}

impl Grants {
    pub fn specs(&self) -> io::Result<Vec<String>> {
        let mut specs = Vec::new();
        if let Some(path) = &self.workspace {
            specs.push(format!("workspace={path}"));
        }
        if let Some(path) = &self.workspace_write {
            specs.push(format!("workspace-write={path}"));
        }
        for file in &self.file {
            let (alias, _) = file
                .split_once('=')
                .ok_or_else(|| io::Error::other("expected file ALIAS=PATH"))?;
            // A file option must never become a write or command grant.
            if matches!(alias, "workspace" | "workspace-write") || alias.contains(':') {
                return Err(io::Error::other("reserved file alias"));
            }
            specs.push(file.clone());
        }
        for command in &self.command {
            specs.push(format!("command:{command}"));
        }
        Ok(specs)
    }
}

// What sessions started by another session may use. Nobody is asked again.
#[derive(Args, Default)]
pub struct AgentArgs {
    /// Git project that agents may read, and change in worktrees of their own.
    #[arg(long, value_name = "PATH")]
    agent_project: Option<PathBuf>,
    /// Command that checks a worktree, as NAME=JSON (repeatable). It runs code
    /// that a model wrote, with your permissions.
    #[arg(long, value_name = "NAME=JSON", requires = "agent_project")]
    agent_check: Vec<String>,
}

impl AgentArgs {
    pub fn is_empty(&self) -> bool {
        self.agent_project.is_none()
    }

    pub fn project(&self) -> io::Result<Option<Project>> {
        let Some(path) = &self.agent_project else {
            return Ok(None);
        };
        let path = path.canonicalize()?;
        if !path.is_dir() {
            return Err(io::Error::other("the agent project must be a directory"));
        }
        let mut checks = BTreeMap::new();
        for check in &self.agent_check {
            let (name, argv) = check
                .split_once('=')
                .filter(|(name, _)| !name.is_empty())
                .ok_or_else(|| io::Error::other("expected agent check NAME=JSON"))?;
            let argv: Vec<String> = serde_json::from_str(argv).map_err(io::Error::other)?;
            if argv.is_empty() || checks.insert(name.to_owned(), argv).is_some() {
                return Err(io::Error::other("empty or duplicate agent check"));
            }
        }
        Ok(Some(Project { path, checks }))
    }
}

#[derive(Args, Default)]
pub struct TurnLimitArgs {
    #[arg(long)]
    max_output_bytes: Option<usize>,
    #[arg(long)]
    max_tool_calls: Option<usize>,
    #[arg(long)]
    max_jobs_without_progress: Option<usize>,
    #[arg(long)]
    max_jobs: Option<usize>,
}

impl From<&TurnLimitArgs> for TurnLimits {
    fn from(args: &TurnLimitArgs) -> Self {
        Self {
            max_output_bytes: args.max_output_bytes,
            max_tool_calls: args.max_tool_calls,
            max_jobs_without_progress: args.max_jobs_without_progress,
            max_jobs: args.max_jobs,
        }
    }
}

#[derive(Args, Default)]
pub struct ProviderLimitArgs {
    #[arg(long)]
    provider_max_tokens: Option<u32>,
    #[arg(long)]
    provider_request_bytes: Option<usize>,
    #[arg(long)]
    provider_response_bytes: Option<usize>,
    #[arg(long)]
    provider_timeout_seconds: Option<u64>,
}

impl ProviderLimitArgs {
    pub fn is_empty(&self) -> bool {
        self.provider_max_tokens.is_none()
            && self.provider_request_bytes.is_none()
            && self.provider_response_bytes.is_none()
            && self.provider_timeout_seconds.is_none()
    }

    pub fn limits(&self) -> io::Result<Limits> {
        if self.provider_max_tokens == Some(0)
            || self.provider_request_bytes == Some(0)
            || self.provider_response_bytes == Some(0)
            || self.provider_timeout_seconds == Some(0)
        {
            return Err(io::Error::other("provider limits must be positive"));
        }
        Ok(Limits {
            request_bytes: self.provider_request_bytes,
            response_bytes: self.provider_response_bytes,
            completion_tokens: self.provider_max_tokens,
            timeout: self.provider_timeout_seconds.map(Duration::from_secs),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{Command, FromArgMatches};

    fn parse(args: &[&str]) -> Result<RunArgs, clap::Error> {
        let matches = RunArgs::augment_args(Command::new("run")).try_get_matches_from(args)?;
        RunArgs::from_arg_matches(&matches)
    }

    #[test]
    fn clap_contract_is_valid() {
        RunArgs::augment_args(Command::new("run")).debug_assert();
        ProviderCommand::augment_subcommands(Command::new("provider")).debug_assert();
        CredentialCommand::augment_subcommands(Command::new("credential")).debug_assert();
        RecoveryCommand::augment_subcommands(Command::new("recovery")).debug_assert();
    }

    #[test]
    fn named_options_are_order_independent_and_limits_opt_in() {
        let args = parse(&[
            "run",
            "--database",
            ":memory:",
            "--provider",
            "custom-provider",
            "--credential",
            "anonymous",
            "--frontend",
            "terminal",
            "--model",
            "any-model",
            "--profile",
            "local",
            "--connection",
            "custom-connection",
            "--protocol",
            "custom-protocol",
            "--max-tool-calls",
            "0",
        ])
        .unwrap();
        assert_eq!(args.provider.as_deref(), Some("custom-provider"));
        assert_eq!(args.protocol.as_deref(), Some("custom-protocol"));
        let turn = TurnLimits::from(&args.turn);
        assert_eq!(turn.max_tool_calls, Some(0));
        assert_eq!(turn.max_jobs, None);
        assert!(args.provider_limits.is_empty());
    }

    #[test]
    fn old_positional_grammar_and_conflicting_grants_are_rejected() {
        assert!(parse(&["run", "fake", "local", ":memory:"]).is_err());
        assert!(
            parse(&[
                "run",
                "--frontend",
                "terminal",
                "--profile",
                "local",
                "--provider",
                "fake",
                "--database",
                ":memory:",
                "--workspace",
                "/a",
                "--workspace-write",
                "/b",
            ])
            .is_err()
        );
        let grants = Grants {
            file: vec!["workspace-write=/a".into()],
            ..Default::default()
        };
        assert!(grants.specs().is_err());
    }
}
