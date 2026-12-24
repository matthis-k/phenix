//! A host can require one decision by the user before a particular
//! environment's tool may use its resource. No client option creates a grant.
use phenix_agent::{ToolCall, ToolOutcome, conversation::Conversation};
use phenix_kernel::CallbackError;
use std::sync::{Arc, Mutex};

/// Shows a question to the user. The arguments are the call's ID and a title.
pub type Ask<'a> = &'a mut dyn FnMut(&str, &str) -> bool;

#[derive(Clone)]
pub struct ToolApproval {
    environment: String,
    destination: String,
    allowed: Arc<Mutex<Option<ToolCall>>>,
}

impl ToolApproval {
    pub fn new(environment: impl Into<String>, destination: impl Into<String>) -> Self {
        Self {
            environment: environment.into(),
            destination: destination.into(),
            allowed: Arc::default(),
        }
    }

    /// The host wires this check into the resource itself. Mismatches
    /// consume the permit as well, so it cannot be saved for another call.
    pub fn consume(&self, name: &str, value: &str) -> bool {
        self.allowed
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .is_some_and(|call| {
                call.environment == self.environment
                    && call.name == name
                    && call.arguments.as_text() == Some(value)
            })
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut slot) = self.allowed.lock() {
            *slot = None;
        }
    }

    pub(crate) fn request(&self, id: &str, call: &ToolCall, ask: Ask) {
        self.clear();
        if self.environment != call.environment {
            return;
        }
        let Some(value) = call.arguments.as_text() else {
            return;
        };
        if value.is_empty() || value.len() > 4096 || value.chars().any(char::is_control) {
            return;
        }
        let title = format!(
            "Share with {} · {} / {} · {value:?}",
            self.destination, self.environment, call.name
        );
        if ask(id, &title)
            && let Ok(mut slot) = self.allowed.lock()
        {
            *slot = Some(call.clone());
        }
    }
}

/// Clear unconsumed authority on every exit, including failure and cancellation.
pub(crate) struct TurnGuard(pub Option<ToolApproval>);

impl Drop for TurnGuard {
    fn drop(&mut self) {
        if let Some(approval) = &self.0 {
            approval.clear();
        }
    }
}

impl ToolApproval {
    /// Only for a host that exclusively grants read-only operations. This
    /// decision acknowledges one exact journal revision, never retries a tool
    /// and never creates a resource permit.
    pub(crate) fn review(
        &self,
        history: &Conversation,
        ask: Ask,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), CallbackError> {
        for record in history.recoveries()? {
            if record.attempt.review.is_some() || cancelled() {
                continue;
            }
            let mut title = format!(
                "Acknowledge interrupted turn {} and share its saved context with {} without retry?",
                record.index, self.destination
            );
            for tool in &record.attempt.tools {
                let state = match &tool.outcome {
                    None => "unknown",
                    Some(ToolOutcome::Succeeded { .. }) => "completed",
                    Some(ToolOutcome::Failed { .. }) => "failed",
                };
                title.push_str(&format!(
                    " · {} / {} {:?} ({state})",
                    tool.call.environment,
                    tool.call.name,
                    tool.call
                        .arguments
                        .as_text()
                        .unwrap_or("structured argument")
                ));
            }
            if !ask(&format!("review-{}", record.index), &title) || cancelled() {
                break;
            }
            history.acknowledge(
                &record,
                "User reviewed the interrupted turn. Do not retry.".into(),
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_single_use_permits_do_not_survive_turns() {
        let gate = ToolApproval::new("project", "provider");
        let call = ToolCall {
            environment: "project".into(),
            name: "read".into(),
            arguments: "path".to_owned().into(),
        };
        let issue = || gate.request("id", &call, &mut |_, _| true);
        issue();
        assert!(!gate.consume("read", "different"));
        assert!(!gate.consume("read", "path"));
        issue();
        assert!(!gate.consume("list", "path"));
        issue();
        assert!(gate.consume("read", "path"));
        assert!(!gate.consume("read", "path"));
        issue();
        drop(TurnGuard(Some(gate.clone())));
        assert!(!gate.consume("read", "path"));
    }
}
