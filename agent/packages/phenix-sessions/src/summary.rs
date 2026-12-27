//! What a model is told when it writes the state of a task that waits for usage.
use crate::{Info, Message, Origin};
use phenix_agent::conversation::Conversation;
use std::fmt::Write as _;

const TASK: &str = "\
A task has to wait, because its model reached a usage limit. Below is what happened so \
far. Write the state until now for the user, who may not have followed it: what the goal \
is, what is done, what was found, what is not done, and what the next step would be. Do \
not continue the task and do not answer its questions. Say only what the text shows. Use \
a few short sentences or list items.";

/// Completed turns to show, the newest ones.
const TURNS: usize = 6;
/// Bytes of one text, and of the unfinished turn.
const TEXT: usize = 6 * 1024;
const UNFINISHED: usize = 32 * 1024;

/// Keep the beginning and the end, where a result usually is.
fn shorten(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.into();
    }
    let head = &text[..text.floor_char_boundary(limit / 2)];
    let tail = &text[text.ceil_char_boundary(text.len() - limit / 2)..];
    format!("{head}\n[…]\n{tail}")
}

fn sender(message: &Message) -> &str {
    match &message.origin {
        Origin::User => "the user",
        Origin::Session { name, .. } => name,
    }
}

/// Describe a turn that could not end. `waiting` are messages that nobody has
/// answered, and `others` the sessions that this one started.
pub(crate) fn request(
    history: &Conversation,
    turn: &[Message],
    waiting: &[Message],
    others: &[Info],
) -> String {
    let mut text = TASK.to_owned();
    let mut section = |title: &str, body: &str| {
        let _ = write!(text, "\n\n## {title}\n\n{body}");
    };
    let past = history.read_history().unwrap_or_default();
    let skip = past.turns.len().saturating_sub(TURNS);
    for record in &past.turns[skip..] {
        section("Earlier message", &shorten(&record.prompt, TEXT));
        section("Answer", &shorten(&record.assistant, TEXT));
    }
    for message in turn {
        let title = format!("Message from {}, not answered yet", sender(message));
        section(&title, &shorten(&message.prompt.text, TEXT));
    }
    let prompt = Message::join(turn).text;
    let begun = past.recoveries.iter().rev();
    let begun = begun
        .take_while(|begun| begun.attempt.prompt == prompt)
        .find(|begun| !begun.attempt.tools.is_empty());
    if let Some(begun) = begun {
        section("Work on it", &shorten(&begun.summary(), UNFINISHED));
    }
    for message in waiting {
        let title = format!("Message from {}, not read yet", sender(message));
        section(&title, &shorten(&message.prompt.text, TEXT));
    }
    for other in others {
        let mut state = other.state.as_str().to_owned();
        if let Some(problem) = &other.problem {
            let _ = write!(state, ": {problem}");
        }
        section(&format!("Agent {}", other.display_name()), &state);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn a_long_text_keeps_both_ends() {
        assert_eq!(shorten("short", 5), "short");
        assert_eq!(shorten("ääbbbbbbcc", 5), "ä\n[…]\ncc");
    }
}
