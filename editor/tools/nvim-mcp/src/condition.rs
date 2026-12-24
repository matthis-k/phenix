//! What a chain can wait for or expect.

use crate::editor::Editor;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Deserialize, JsonSchema, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// Text on one line of the screen.
    Text {
        text: String,
        /// Only in this window; 0 is the current one.
        #[serde(skip_serializing_if = "Option::is_none")]
        window: Option<u64>,
        /// Only in the window that shows this buffer.
        #[serde(skip_serializing_if = "Option::is_none")]
        buffer: Option<u64>,
    },
    /// A visible window that has everything named here.
    Window {
        #[serde(skip_serializing_if = "Option::is_none")]
        filetype: Option<String>,
        /// Part of its title.
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// Part of its buffer's name.
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// Whether it is the one that has the cursor.
        #[serde(skip_serializing_if = "Option::is_none")]
        current: Option<bool>,
    },
    /// The mode as in the state that `act` returns, such as `insert`.
    Mode { mode: String },
    /// An autocommand since this call began, or since the event that was last
    /// waited for. It counts even if it came before this step.
    Event {
        /// Such as `User` or `BufWritePost`.
        event: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pattern: Option<String>,
    },
    /// Lua code that returns something true, such as `return vim.bo.modified`.
    Lua { code: String },
}

impl Condition {
    /// Refuse what could never fail or never hold.
    pub fn check(&self) -> Result<(), String> {
        match self {
            Self::Text { text, .. } if text.is_empty() => Err("name the text".into()),
            Self::Window {
                filetype: None,
                title: None,
                name: None,
                current: None,
            } => Err("name something about the window".into()),
            _ => Ok(()),
        }
    }

    pub async fn holds(&self, editor: &Editor) -> Result<bool, String> {
        let answer = match self {
            Self::Text { text, window, buffer } => {
                let part = editor.part(*window, *buffer).await?;
                let found = match part {
                    Some(part) => part.find(text),
                    None => editor.screen().find(text),
                };
                return Ok(!found.is_empty());
            }
            Self::Mode { mode } => return Ok(editor.screen().mode == *mode),
            Self::Window { .. } => {
                let wanted = json!(self).to_string();
                editor.lua(include_str!("lua/window.lua"), vec![wanted.into()]).await?
            }
            Self::Event { event, pattern } => {
                let id = event_id(event, pattern.as_deref());
                editor.lua(include_str!("lua/heard.lua"), vec![id.into()]).await?
            }
            Self::Lua { code } => {
                let run = "return assert(load(..., '=lua'))() and 'true' or 'false'";
                editor.lua(run, vec![code.as_str().into()]).await?
            }
        };
        Ok(answer == "true")
    }
}

fn event_id(event: &str, pattern: Option<&str>) -> String {
    format!("{event} {}", pattern.unwrap_or("*"))
}

/// Note the events among these conditions from now on, so that none is missed
/// before its turn. Returns whether there are any.
pub async fn listen<'a>(editor: &Editor, conditions: impl Iterator<Item = &'a Condition>) -> Result<bool, String> {
    let events: BTreeMap<String, &Condition> = conditions
        .filter_map(|condition| match condition {
            Condition::Event { event, pattern } => Some((event_id(event, pattern.as_deref()), condition)),
            _ => None,
        })
        .collect();
    if events.is_empty() {
        return Ok(false);
    }
    let wanted = json!(events).to_string();
    editor.lua(include_str!("lua/listen.lua"), vec![wanted.into()]).await?;
    Ok(true)
}

pub async fn stop_listening(editor: &Editor) -> Result<(), String> {
    editor
        .lua(include_str!("lua/listen.lua"), vec!["{}".into()])
        .await
        .map(|_| ())
}
