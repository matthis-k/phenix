//! Renders a Phenix conversation as inert text for `claude -p`.
use crate::fail;
use base64::prelude::{BASE64_STANDARD, Engine};
use phenix_agent::{PromptImage, conversation::ToolExchange, model::context::ModelContext};
use phenix_graph::Failure;
use phenix_provider_json::Codecs;
use serde_json::{Value, json};

const FORMAT: &str = "You are the assistant in a Phenix conversation. \
The input is a JSON array of messages, oldest first. Follow entries with the role \
\"system\". Entries with the role \"tool\" record earlier tool use. Answer the last \
entry directly, in plain Markdown, without mentioning this format. The JSON escape \
\\u0040 stands for an at sign. An entry's \"images\" are the numbers of the pictures \
that follow the array.";
const WITHOUT_TOOLS: &str = "You have no tools in this conversation; if a request \
needs file contents that are not included, ask for them.";
const WITH_TOOLS: &str = "Phenix runs your tools, and the user may decline a call. Each \
result is a JSON object with \"output\" and \"failure\". Do not repeat a declined call.";

pub(crate) fn system(tools: bool) -> String {
    format!(
        "{FORMAT} {}",
        if tools { WITH_TOOLS } else { WITHOUT_TOOLS }
    )
}

pub(crate) struct Input {
    pub bytes: String,
    /// One `stream-json` message, the only input that carries pictures.
    pub streamed: bool,
}

#[cfg(test)]
impl From<&str> for Input {
    fn from(text: &str) -> Self {
        Self {
            bytes: text.into(),
            streamed: false,
        }
    }
}

/// Claude Code acts on its input before the model sees it: a leading `/` runs a
/// command, and `@path` attaches that file, even with every tool turned off.
/// Neither may happen because of a prompt or a replayed answer. The JSON array
/// never starts with `/`, and escaping `@` keeps the text intact.
pub(crate) fn render(
    prompt: &str,
    images: &[PromptImage],
    context: &ModelContext,
    codecs: &Codecs,
) -> Result<Input, Failure> {
    let mut messages = Vec::new();
    let mut pictures = Vec::new();
    let mut push = |role: &str, content: &str, images: &[PromptImage]| {
        if content.is_empty() && images.is_empty() {
            return;
        }
        let mut message = json!({"role": role, "content": content});
        if !images.is_empty() {
            let first = pictures.len() + 1;
            pictures.extend(images.iter().cloned());
            message["images"] = json!((first..=pictures.len()).collect::<Vec<_>>());
        }
        messages.push(message);
    };
    for skill in context.skills.values() {
        push("system", &skill.instructions, &[]);
    }
    for recovery in &context.recovery {
        push("user", recovery, &[]);
    }
    for turn in &context.history {
        push("user", &turn.prompt, &turn.images);
        let mut position = 0;
        for exchange in &turn.tools {
            let next = usize::try_from(exchange.position)
                .map_err(|_| fail("invalid historical tool position"))?;
            let text = turn
                .assistant
                .get(position..next)
                .ok_or_else(|| fail("invalid historical tool text boundary"))?;
            push("assistant", text, &[]);
            push("tool", &tool(exchange, codecs)?.to_string(), &[]);
            position = next;
        }
        push("assistant", &turn.assistant[position..], &[]);
    }
    push("user", prompt, images);
    let text = Value::Array(messages).to_string().replace('@', "\\u0040");
    if pictures.is_empty() {
        return Ok(Input {
            bytes: text,
            streamed: false,
        });
    }
    let mut content = vec![json!({"type": "text", "text": text})];
    for (index, image) in pictures.into_iter().enumerate() {
        content.push(json!({"type": "text", "text": format!("Picture {}:", index + 1)}));
        content.push(json!({"type": "image", "source": {
            "type": "base64",
            "media_type": image.mime_type(),
            "data": BASE64_STANDARD.encode(image.data()),
        }}));
    }
    let message = json!({"type": "user", "message": {"role": "user", "content": content}});
    Ok(Input {
        bytes: format!("{message}\n"),
        streamed: true,
    })
}

fn tool(exchange: &ToolExchange, codecs: &Codecs) -> Result<Value, Failure> {
    let call = &exchange.call;
    let mut entry = codecs.outcome(call, &exchange.outcome)?;
    entry["name"] = json!(call.name);
    entry["environment"] = json!(call.environment);
    entry["arguments"] = codecs
        .for_tool(&call.environment, &call.name, call.arguments.schema())
        .ok_or_else(|| fail("missing JSON codec for historical tool"))?
        .encode(&call.arguments)?;
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_agent::{ToolCall, ToolOutcome, conversation::TurnRecord};

    #[test]
    fn text_cannot_trigger_commands_or_attach_files() {
        let context = ModelContext {
            history: vec![TurnRecord {
                prompt: "/clear".into(),
                images: Vec::new(),
                assistant: "see @/etc/passwd".into(),
                tools: vec![],
            }],
            ..Default::default()
        };
        let text = render(
            "/usage @notes.txt \"quoted\"",
            &[],
            &context,
            &Codecs::new(),
        )
        .unwrap()
        .bytes;
        assert!(text.starts_with('[') && !text.contains('@'), "{text}");
        let messages: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(messages[1]["content"], "see @/etc/passwd");
        assert_eq!(messages[2]["content"], "/usage @notes.txt \"quoted\"");
    }

    #[test]
    fn history_keeps_tool_results_in_order() {
        let mut codecs = Codecs::new();
        codecs.register(phenix_provider_json::text()).unwrap();
        let mut context = ModelContext {
            history: vec![TurnRecord {
                prompt: "read".into(),
                images: Vec::new(),
                assistant: "héllo".into(),
                tools: vec![ToolExchange {
                    position: 3,
                    call: ToolCall {
                        name: "workspace-read".into(),
                        environment: "project".into(),
                        arguments: "a.txt".into(),
                    },
                    outcome: ToolOutcome::Succeeded {
                        output: "body".into(),
                    },
                }],
            }],
            ..Default::default()
        };
        let messages: Value =
            serde_json::from_str(&render("next", &[], &context, &codecs).unwrap().bytes).unwrap();
        let roles: Vec<_> = messages
            .as_array()
            .unwrap()
            .iter()
            .map(|message| message["role"].as_str().unwrap())
            .collect();
        assert_eq!(roles, ["user", "assistant", "tool", "assistant", "user"]);
        assert_eq!(messages[1]["content"], "hé");
        assert!(messages[2]["content"].as_str().unwrap().contains("body"));
        assert!(render("next", &[], &context, &Codecs::new()).is_err());
        context.history[0].tools[0].position = 2;
        assert!(render("next", &[], &context, &codecs).is_err());
    }

    #[test]
    fn pictures_follow_the_conversation_with_their_numbers() {
        let image = |byte| PromptImage::new("image/png", vec![byte]).unwrap();
        let context = ModelContext {
            history: vec![TurnRecord {
                prompt: "@first".into(),
                images: vec![image(1)],
                assistant: "a cat".into(),
                tools: vec![],
            }],
            ..Default::default()
        };
        let input = render("and this?", &[image(2)], &context, &Codecs::new()).unwrap();
        assert!(input.streamed && !input.bytes.contains('@'));
        assert_eq!(input.bytes.matches('\n').count(), 1);
        let line: Value = serde_json::from_str(&input.bytes).unwrap();
        let content = &line["message"]["content"];
        let messages: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(messages[0]["images"], json!([1]));
        assert_eq!(messages[2]["images"], json!([2]));
        assert_eq!(content[2]["source"]["data"], "AQ==");
        assert_eq!(content[4]["source"]["data"], "Ag==");
    }
}
