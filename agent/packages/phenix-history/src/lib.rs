//! Session plugins that decide how much of a long chat the model sees.
//!
//! - [`recent`] shows it only the newest turns. The stored chat stays complete.
//!   Turns that only other sessions caused do not count.
//! - [`search`] lets it look up older messages of the same chat.
//!
//! Each works without the other. Both apply to chats that the user opened, not
//! to sessions that another session started.
use phenix_agent::{conversation::Conversation, tools::Tool};
use phenix_kernel::CallbackError;
use phenix_launcher::Error;
use phenix_plugin::PluginInstance;
use phenix_sessions::{Context, Parts, SessionExtension, SessionPlugin};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{convert::Infallible, num::NonZeroUsize};

const SEARCH: &str = "history-search";
const HITS: usize = 6;
const MAX_QUERY: usize = 256;

/// Plugin entry point: `session.history-search`.
pub fn search() -> Result<impl PluginInstance, Infallible> {
    Ok(SessionExtension::new(SEARCH, Search))
}

/// Plugin entry point: `session.recent-turns`.
pub fn recent(options: &str) -> Result<impl PluginInstance + use<>, Error> {
    let recent: Recent = serde_json::from_str(options)?;
    Ok(SessionExtension::new("recent-turns", recent))
}

struct Search;

impl SessionPlugin for Search {
    fn extend(&self, context: &Context, mut parts: Parts) -> Result<Parts, CallbackError> {
        if context.session.parent.is_none() {
            let history = context.history.clone();
            let tool = Tool::new(SEARCH, move |query: String| find(&history, &query)).description(
                "Search completed user and assistant messages in this session by literal text. \
                 Returns up to six recent excerpts.",
            );
            parts.tools = parts.tools.with_tool(tool);
        }
        Ok(parts)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recent {
    /// Completed turns with a message from the user that the model sees.
    turns: NonZeroUsize,
}

impl SessionPlugin for Recent {
    fn extend(&self, context: &Context, mut parts: Parts) -> Result<Parts, CallbackError> {
        if context.session.parent.is_none() {
            let recent = context.history.recent_turns(self.turns);
            parts.extensions.push(recent);
        }
        Ok(parts)
    }
}

fn find(history: &Conversation, query: &str) -> Result<String, String> {
    if query.trim().is_empty() || query.len() > MAX_QUERY {
        return Err("expected a nonempty search string up to 256 bytes".into());
    }
    let turns = history.load().map_err(|_| "history unavailable")?;
    let mut hits = Vec::new();
    for (index, turn) in turns.iter().enumerate().rev() {
        for (role, text) in [("user", &turn.prompt), ("assistant", &turn.assistant)] {
            if let Some(offset) = text.find(query) {
                let start = text.ceil_char_boundary(offset.saturating_sub(96));
                let end = text.floor_char_boundary((offset + query.len() + 192).min(text.len()));
                hits.push(json!({"turn": index + 1, "role": role, "excerpt": &text[start..end]}));
                if hits.len() == HITS {
                    return Ok(Value::Array(hits).to_string());
                }
            }
        }
    }
    Ok(Value::Array(hits).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_agent::conversation::{ConversationCodec, TurnRecord};
    use phenix_sessions::{Info, Service};
    use phenix_storage::{Address, Codec, Grant, Operation, Registry, Scope};

    fn history(turns: &[(&str, &str)]) -> Conversation {
        let registry = Registry::new();
        registry.mount_sqlite("conversation", ":memory:").unwrap();
        let address = Address::parse("store://conversation/turns").unwrap();
        registry
            .register(&address, ConversationCodec.schema())
            .unwrap();
        let access = registry.session([Grant::new(
            Scope::Dataset(address.clone()),
            [Operation::Read, Operation::Write],
        )]);
        let history = Conversation::new(access, address, None, None);
        for (index, (prompt, assistant)) in turns.iter().enumerate() {
            let turn = TurnRecord {
                prompt: (*prompt).into(),
                images: Vec::new(),
                assistant: (*assistant).into(),
                tools: Vec::new(),
            };
            history.append(index, &turn).unwrap();
        }
        history
    }

    #[test]
    fn search_returns_the_newest_matches_first_and_cuts_between_characters() {
        let long = format!("{}needle{}", "é".repeat(200), "é".repeat(200));
        let history = history(&[("a needle", "no"), ("other", &long)]);
        let hits: Value = serde_json::from_str(&find(&history, "needle").unwrap()).unwrap();
        assert_eq!(hits[0]["turn"], 2);
        assert_eq!(hits[0]["role"], "assistant");
        assert!(hits[0]["excerpt"].as_str().unwrap().len() < 310);
        assert_eq!(
            hits[1],
            json!({"turn": 1, "role": "user", "excerpt": "a needle"})
        );
        assert_eq!(hits.as_array().unwrap().len(), 2);
        assert_eq!(find(&history, "absent").unwrap(), "[]");
        assert!(find(&history, " ").is_err());
        assert!(find(&history, &"x".repeat(MAX_QUERY + 1)).is_err());
    }

    #[test]
    fn search_stops_at_the_limit() {
        let history = history(&[("same", "same"); HITS]);
        let hits: Vec<Value> = serde_json::from_str(&find(&history, "same").unwrap()).unwrap();
        assert_eq!(hits.len(), HITS);
        assert_eq!(hits.last().unwrap()["turn"], HITS / 2 + 1);
    }

    #[test]
    fn only_chats_of_the_user_are_extended() {
        let (service, history) = (Service::new(), history(&[]));
        let turns = NonZeroUsize::new(2).unwrap();
        let plugins: [&dyn SessionPlugin; 2] = [&Search, &Recent { turns }];
        for parent in [None, Some("s-1".to_owned())] {
            let chat = parent.is_none();
            let mut session = Info::new("s-2");
            session.parent = parent;
            let context = Context {
                service: &service,
                session: &session,
                history: &history,
            };
            let mut parts = Parts::default();
            for plugin in plugins {
                parts = plugin.extend(&context, parts).unwrap();
            }
            assert_eq!(parts.extensions.len(), usize::from(chat));
            assert!(!parts.outside_effects);
        }
    }

    #[test]
    fn a_limit_of_no_turns_is_refused() {
        assert!(recent(r#"{"turns": 1}"#).is_ok());
        for options in [r#"{"turns": 0}"#, "{}", r#"{"turns": 1, "x": 1}"#] {
            assert!(recent(options).is_err(), "{options}");
        }
    }
}
