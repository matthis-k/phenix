//! One question to a session and its answer, for code that waits for it.
use crate::agents::orchestrator;
use phenix_sessions::{Message, Outcome, ProblemKind, Service, TurnResult};
use std::{sync::mpsc, thread, time::Duration};

const RETRIES: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(30)];

pub type Answer = mpsc::Receiver<TurnResult>;

/// Why there is no answer.
pub enum Broke {
    Stopped,
    Failed(String),
}

impl From<String> for Broke {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

pub fn send(service: &Service, parent: &str, session: &str, text: &str) -> Result<Answer, String> {
    let (sender, receiver) = mpsc::channel();
    let from = orchestrator(service, parent);
    let message = Message::from_session(parent, &from, text);
    service.send(session, message, move |result| {
        let _ = sender.send(result);
    })?;
    Ok(receiver)
}

/// Wait for the answer. A provider that is briefly unavailable gets another
/// chance: `again` sends the same question.
pub fn wait<E: From<Broke>>(
    mut answer: Answer,
    mut again: impl FnMut() -> Result<Answer, E>,
) -> Result<String, E> {
    let mut retries = RETRIES.iter();
    loop {
        let result = answer.recv().map_err(|_| Broke::Stopped)?;
        match result.outcome {
            Outcome::Complete => return Ok(result.answer),
            Outcome::Cancelled => return Err(Broke::Stopped.into()),
            Outcome::Failed(problem) => match retries.next() {
                Some(delay) if problem.kind == ProblemKind::Unavailable => {
                    thread::sleep(*delay);
                    answer = again()?;
                }
                _ => return Err(Broke::Failed(problem.message).into()),
            },
        }
    }
}
