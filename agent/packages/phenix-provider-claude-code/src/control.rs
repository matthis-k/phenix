//! Questions to Claude Code itself, over the control protocol of its SDK.
use crate::{fail, session::ARGUMENTS, stream::NOT_INSTALLED};
use phenix_graph::Failure;
use phenix_provider::ObservationContext;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

const REQUEST: &str = "phenix";
/// Claude Code can ask Anthropic first, so allow for a slow start.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(30);
const RESPONSE_BYTES: u64 = 1024 * 1024;

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The answer to one control request of the Agent SDK. No model is asked.
/// <https://code.claude.com/docs/en/agent-sdk/typescript>
pub(crate) fn ask(
    executable: &Path,
    request: Value,
    context: &ObservationContext<'_>,
) -> Result<Value, Failure> {
    let timeout = context.limits.timeout.unwrap_or(TIMEOUT).min(TIMEOUT);
    answer_from(executable, request, timeout, context.cancelled)?
        .map_err(|_| fail("this Claude Code version does not support this request"))
}

/// The inner error is Claude Code's reason to refuse the request.
pub(crate) fn answer_from(
    executable: &Path,
    request: Value,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<Result<Value, String>, Failure> {
    let deadline = Instant::now() + timeout;
    let child = Command::new(executable)
        .args(ARGUMENTS)
        .arg("--input-format=stream-json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => NOT_INSTALLED.into(),
            _ => Failure::external("Claude Code could not start", error),
        })?;
    let mut process = Process(child);
    let stdout = process.0.stdout.take().expect("piped stdout");
    let (sender, lines) = channel();
    // Ends when the process does.
    thread::spawn(move || {
        for line in BufReader::new(stdout.take(RESPONSE_BYTES)).lines() {
            let Ok(line) = line else { return };
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    let request = json!({
        "type": "control_request", "request_id": REQUEST, "request": request,
    });
    // Stays open until the answer: Claude Code exits at the end of its input.
    let mut stdin = process.0.stdin.take().expect("piped stdin");
    // A write error means that Claude Code exited, which ends its output too.
    let _ = writeln!(stdin, "{request}");
    answer(&lines, deadline, cancelled)
}

fn answer(
    lines: &Receiver<String>,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
) -> Result<Result<Value, String>, Failure> {
    loop {
        if cancelled() {
            return Err(fail("Claude Code request cancelled"));
        }
        if Instant::now() >= deadline {
            return Err(fail("Claude Code did not answer in time"));
        }
        let line = match lines.recv_timeout(Duration::from_millis(20)) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(fail("Claude Code ended without an answer"));
            }
        };
        let Ok(mut event) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let response = &mut event["response"];
        if response["request_id"] == REQUEST {
            return Ok(if response["subtype"] == "success" {
                Ok(response["response"].take())
            } else {
                Err(response["error"].as_str().unwrap_or_default().to_owned())
            });
        }
    }
}
