//! The sign-in that Claude Code itself reports. Phenix reads no credentials.
use crate::{
    fail,
    stream::{NOT_INSTALLED, SIGNED_OUT},
};
use phenix_graph::Failure;
use phenix_provider::{ObservationContext, Readiness, ReadinessCheck};
use serde_json::Value;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Claude Code reads only local files for this.
const TIMEOUT: Duration = Duration::from_secs(10);
const RESPONSE_BYTES: u64 = 64 * 1024;

pub(crate) struct Status(pub PathBuf);

impl ReadinessCheck for Status {
    fn check(&self, context: ObservationContext<'_>) -> Result<Readiness, Failure> {
        let timeout = context.limits.timeout.unwrap_or(TIMEOUT).min(TIMEOUT);
        match ask(&self.0, timeout, context.cancelled)? {
            Some(status) => readiness(&status),
            None => Ok(Readiness {
                problem: Some(NOT_INSTALLED),
                draws_from: None,
            }),
        }
    }
}

/// `None` if Claude Code is not installed.
fn ask(
    executable: &Path,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<Vec<u8>>, Failure> {
    let deadline = Instant::now() + timeout;
    let mut child = match Command::new(executable)
        .args(["auth", "status", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Failure::external("Claude Code could not start", error)),
    };
    let stdout = child.stdout.take().expect("piped stdout");
    let output = thread::spawn(move || {
        let mut output = Vec::new();
        let read = stdout.take(RESPONSE_BYTES).read_to_end(&mut output);
        read.map(|_| output)
    });
    let ended = wait(&mut child, deadline, cancelled);
    if !matches!(ended, Ok(true)) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(fail("Claude Code did not report its sign-in in time"));
    }
    // The exit code only repeats `loggedIn`.
    match output.join() {
        Ok(Ok(output)) => Ok(Some(output)),
        _ => Err(fail("Claude Code's sign-in report could not be read")),
    }
}

fn wait(child: &mut Child, deadline: Instant, cancelled: &dyn Fn() -> bool) -> io::Result<bool> {
    while Instant::now() < deadline && !cancelled() {
        if child.try_wait()?.is_some() {
            return Ok(true);
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(false)
}

fn readiness(status: &[u8]) -> Result<Readiness, Failure> {
    let unreadable = || fail("this Claude Code version does not report its sign-in");
    let status: Value = serde_json::from_slice(status).map_err(|_| unreadable())?;
    if !status["loggedIn"].as_bool().ok_or_else(unreadable)? {
        return Ok(Readiness {
            problem: Some(SIGNED_OUT),
            draws_from: None,
        });
    }
    // Claude Code can also bill an API key or a cloud account, for example
    // because `ANTHROPIC_API_KEY` is set. Do not call that a plan.
    let draws_from = match status["authMethod"].as_str() {
        Some("claude.ai" | "oauth_token") => None,
        Some("api_key" | "api_key_helper") => Some("Claude Code with API key"),
        Some("third_party") => Some("Claude Code with cloud account"),
        _ => Some("Claude Code"),
    };
    Ok(Readiness {
        problem: None,
        draws_from: draws_from.map(Into::into),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_names_what_is_missing_and_what_pays() {
        let read = |status: &str| readiness(status.as_bytes());
        let signed_out = read(r#"{"loggedIn":false,"authMethod":"none"}"#).unwrap();
        assert_eq!(signed_out.problem, Some(SIGNED_OUT));
        for (method, expected) in [
            ("claude.ai", None),
            ("oauth_token", None),
            ("api_key", Some("Claude Code with API key")),
            ("third_party", Some("Claude Code with cloud account")),
            ("new_method", Some("Claude Code")),
        ] {
            let status = format!(r#"{{"loggedIn":true,"authMethod":"{method}"}}"#);
            let ready = read(&status).unwrap();
            assert_eq!(ready.problem, None);
            assert_eq!(ready.draws_from.as_deref(), expected, "{method}");
        }
        // Unknown is not signed out.
        assert!(read("Usage: claude [options]").is_err());
        assert!(read("{}").is_err());
    }

    #[test]
    #[cfg(unix)]
    fn a_missing_or_stuck_program_is_told_apart() {
        let ask = |program: &Path, timeout| ask(program, timeout, &|| false);
        let missing = ask(Path::new("/nonexistent/claude"), TIMEOUT).unwrap();
        assert!(missing.is_none());
        let fake = crate::session::tests::Fake::new("status", r#"echo "$*"; exit 1"#);
        let output = ask(&fake.0.join("claude"), TIMEOUT).unwrap().unwrap();
        assert_eq!(output, b"auth status --json\n");
        let stuck = crate::session::tests::Fake::new("stuck", "exec sleep 30");
        assert!(ask(&stuck.0.join("claude"), Duration::from_millis(50)).is_err());
    }
}
