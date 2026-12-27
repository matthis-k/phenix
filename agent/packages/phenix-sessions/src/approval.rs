//! A host can require consent before a particular environment's tool may use
//! its resource. The host decides which calls need the user; no client option
//! creates a grant.
use phenix_agent::{ToolCall, ToolOutcome, conversation::Conversation};
use phenix_kernel::CallbackError;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

/// A question to the user about one call.
pub struct Question<'a> {
    pub id: &'a str,
    pub title: &'a str,
    /// Whether [`Answer::AllowInChat`] is a choice.
    pub offer_chat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Deny,
    AllowOnce,
    /// Also allow later calls whose consent is [`Consent::Chat`].
    AllowInChat,
}

/// Shows a question to the user.
pub type Ask<'a> = &'a mut dyn FnMut(&Question) -> Answer;

/// What a call needs before it may use the resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consent {
    /// The user already gave it, for example by opening the project.
    Given,
    /// The user decides, and can decide for the rest of the chat.
    Chat,
    /// The user decides about every call.
    EachCall,
}

type Policy = dyn Fn(&str) -> Consent + Send + Sync;

#[derive(Clone)]
pub struct ToolApproval {
    environment: String,
    destination: String,
    policy: Arc<Policy>,
    /// The user allowed the rest of the chat. Lives as long as this
    /// composition: a restart or another model asks again.
    chat: Arc<AtomicBool>,
    allowed: Arc<Mutex<Option<ToolCall>>>,
}

impl ToolApproval {
    /// `policy` receives the argument of a call.
    pub fn new(
        environment: impl Into<String>,
        destination: impl Into<String>,
        policy: impl Fn(&str) -> Consent + Send + Sync + 'static,
    ) -> Self {
        Self {
            environment: environment.into(),
            destination: destination.into(),
            policy: Arc::new(policy),
            chat: Arc::default(),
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
        let consent = (self.policy)(value);
        let offer_chat = consent == Consent::Chat;
        let given = consent == Consent::Given || offer_chat && self.chat.load(Ordering::Acquire);
        let answer = if given {
            Answer::AllowOnce
        } else {
            let title = format!(
                "Share with {} · {} / {} · {value:?}",
                self.destination, self.environment, call.name
            );
            ask(&Question {
                id,
                title: &title,
                offer_chat,
            })
        };
        if answer == Answer::AllowInChat && offer_chat {
            self.chat.store(true, Ordering::Release);
        }
        if answer != Answer::Deny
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
            let answer = ask(&Question {
                id: &format!("review-{}", record.index),
                title: &title,
                offer_chat: false,
            });
            if answer == Answer::Deny || cancelled() {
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

    fn read(path: &str) -> ToolCall {
        ToolCall {
            environment: "project".into(),
            name: "read".into(),
            arguments: path.to_owned().into(),
        }
    }

    #[test]
    fn exact_single_use_permits_do_not_survive_turns() {
        let gate = ToolApproval::new("project", "provider", |_| Consent::EachCall);
        let call = read("path");
        let issue = || gate.request("id", &call, &mut |_| Answer::AllowOnce);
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

    #[test]
    fn a_chat_is_allowed_only_for_calls_that_offer_it() {
        let gate = ToolApproval::new("project", "provider", |path| match path {
            "given" => Consent::Given,
            "secret" => Consent::EachCall,
            _ => Consent::Chat,
        });
        // Whether the user was asked, and whether the call may run.
        let attempt = |path: &str, answer: Answer| {
            let mut asked = false;
            gate.request("id", &read(path), &mut |question| {
                asked = true;
                assert_eq!(question.offer_chat, path != "secret");
                answer
            });
            (asked, gate.consume("read", path))
        };
        assert_eq!(attempt("given", Answer::Deny), (false, true));
        assert_eq!(attempt("a", Answer::AllowOnce), (true, true));
        assert_eq!(attempt("a", Answer::Deny), (true, false));
        // An answer that was not offered allows this call at most.
        assert_eq!(attempt("secret", Answer::AllowInChat), (true, true));
        assert_eq!(attempt("a", Answer::AllowInChat), (true, true));
        drop(TurnGuard(Some(gate.clone())));
        assert_eq!(attempt("b", Answer::Deny), (false, true));
        assert_eq!(attempt("secret", Answer::Deny), (true, false));
    }
}
