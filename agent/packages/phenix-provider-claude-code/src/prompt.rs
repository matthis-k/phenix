//! Renders a Phenix conversation as inert text for `claude -p`.
use crate::fail;
use base64::prelude::{BASE64_STANDARD, Engine};
use phenix_agent::{PromptImage, conversation::ToolExchange, model::context::ModelContext};
use phenix_graph::Failure;
use phenix_provider_json::Codecs;
use serde_json::{Value, json};

const FORMAT: &str = "You are the assistant in a Phenix conversation. \
The input is one or more JSON arrays of messages, oldest first. Follow entries with the role \
\"system\". Entries with the role \"tool\" record earlier tool use. Answer the last \
entry directly, in plain Markdown, without mentioning this format. The JSON escape \
\\u0040 stands for an at sign. An entry's \"images\" are the numbers of the pictures \
that follow its array.";
const WITHOUT_TOOLS: &str = "You have no tools in this conversation; if a request \
needs file contents that are not included, ask for them.";
const WITH_TOOLS: &str = "Phenix runs your tools, and the user may decline a call. A call \
that failed returns a JSON object with \"output\" and \"failure\". Do not repeat a declined call.";

pub(crate) fn system(tools: bool) -> String {
    format!(
        "{FORMAT} {}",
        if tools { WITH_TOOLS } else { WITHOUT_TOOLS }
    )
}

/// One `stream-json` message. Everything up to a prompt is one text block, and
/// the pictures it mentions follow it. The next conversation repeats those
/// blocks unchanged and adds one, because Anthropic caches whole blocks:
/// <https://platform.claude.com/docs/en/build-with-claude/prompt-caching>
///
/// Claude Code acts on its input before the model sees it: a leading `/` runs a
/// command, and `@path` attaches that file, even with every tool turned off.
/// Neither may happen because of a prompt or a replayed answer. A JSON array
/// never starts with `/`, and escaping `@` keeps the text intact.
#[derive(Default)]
struct Message {
    blocks: Vec<Value>,
    entries: Vec<Value>,
    images: Vec<PromptImage>,
    /// Pictures of the whole conversation, which are numbered from 1.
    pictures: usize,
}

impl Message {
    fn push(&mut self, role: &str, content: &str, images: &[PromptImage]) {
        if content.is_empty() && images.is_empty() {
            return;
        }
        let mut entry = json!({"role": role, "content": content});
        if !images.is_empty() {
            let first = self.pictures + self.images.len() + 1;
            self.images.extend(images.iter().cloned());
            entry["images"] = json!((first..first + images.len()).collect::<Vec<_>>());
        }
        self.entries.push(entry);
    }

    /// End the block with a prompt.
    fn prompt(&mut self, text: &str, images: &[PromptImage]) {
        self.push("user", text, images);
        let entries = Value::Array(std::mem::take(&mut self.entries));
        let text = entries.to_string().replace('@', "\\u0040");
        self.blocks.push(json!({"type": "text", "text": text}));
        for image in self.images.drain(..) {
            self.pictures += 1;
            let title = format!("Picture {}:", self.pictures);
            self.blocks.push(json!({"type": "text", "text": title}));
            self.blocks.push(json!({"type": "image", "source": {
                "type": "base64",
                "media_type": image.mime_type(),
                "data": BASE64_STANDARD.encode(image.data()),
            }}));
        }
    }

    fn finish(self) -> Input {
        let message = json!({"type": "user", "message": {"role": "user", "content": self.blocks}});
        Input {
            line: format!("{message}\n"),
            pictures: self.pictures,
        }
    }
}

pub(crate) struct Input {
    pub line: String,
    /// How many pictures the conversation has with this message.
    pub pictures: usize,
}

/// The whole conversation, for a new process.
pub(crate) fn render(
    prompt: &str,
    images: &[PromptImage],
    context: &ModelContext,
    codecs: &Codecs,
) -> Result<Input, Failure> {
    let mut message = Message::default();
    for skill in context.skills.values() {
        message.push("system", &skill.instructions, &[]);
    }
    for recovery in &context.recovery {
        message.push("user", recovery, &[]);
    }
    for turn in &context.history {
        message.prompt(&turn.prompt, &turn.images);
        let mut position = 0;
        for exchange in &turn.tools {
            let next = usize::try_from(exchange.position)
                .map_err(|_| fail("invalid historical tool position"))?;
            let text = turn
                .assistant
                .get(position..next)
                .ok_or_else(|| fail("invalid historical tool text boundary"))?;
            message.push("assistant", text, &[]);
            message.push("tool", &tool(exchange, codecs)?.to_string(), &[]);
            position = next;
        }
        message.push("assistant", &turn.assistant[position..], &[]);
    }
    message.prompt(prompt, images);
    Ok(message.finish())
}

/// Only the next prompt, for the process that has the conversation.
pub(crate) fn follow(prompt: &str, images: &[PromptImage], pictures: usize) -> Input {
    let mut message = Message {
        pictures,
        ..Default::default()
    };
    message.prompt(prompt, images);
    message.finish()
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

    /// The text blocks and every block of a message.
    fn read(input: &Input) -> (Vec<Value>, Vec<Value>) {
        assert_eq!(input.line.matches('\n').count(), 1);
        assert!(!input.line.contains('@'));
        let line: Value = serde_json::from_str(&input.line).unwrap();
        let blocks = line["message"]["content"].as_array().unwrap().clone();
        let arrays = blocks.iter().filter_map(|block| block["text"].as_str());
        let arrays = arrays.filter(|text| text.starts_with('['));
        let entries = arrays.flat_map(|text| serde_json::from_str::<Vec<Value>>(text).unwrap());
        (entries.collect(), blocks)
    }

    fn record(prompt: &str, assistant: &str) -> TurnRecord {
        TurnRecord {
            prompt: prompt.into(),
            images: Vec::new(),
            assistant: assistant.into(),
            tools: vec![],
        }
    }

    #[test]
    fn text_cannot_trigger_commands_or_attach_files() {
        let context = ModelContext {
            history: vec![record("/clear", "see @/etc/passwd")],
            ..Default::default()
        };
        let prompt = "/usage @notes.txt \"quoted\"";
        for input in [
            render(prompt, &[], &context, &Codecs::new()).unwrap(),
            follow(prompt, &[], 0),
        ] {
            let (entries, blocks) = read(&input);
            for block in blocks {
                assert!(block["text"].as_str().unwrap().starts_with('['));
            }
            assert_eq!(entries.last().unwrap()["content"], prompt);
        }
        let (entries, _) = read(&render(prompt, &[], &context, &Codecs::new()).unwrap());
        assert_eq!(entries[1]["content"], "see @/etc/passwd");
    }

    #[test]
    fn the_next_conversation_repeats_every_block() {
        let image = PromptImage::new("image/png", vec![1]).unwrap();
        let mut history = vec![record("a", "b")];
        history[0].images = vec![image.clone()];
        let blocks = |prompt, images: &[_], history: &[TurnRecord]| {
            let context = ModelContext {
                history: history.to_vec(),
                recovery: vec!["interrupted".into()],
                ..Default::default()
            };
            read(&render(prompt, images, &context, &Codecs::new()).unwrap()).1
        };
        let first = blocks("c", std::slice::from_ref(&image), &history);
        history.push(TurnRecord {
            images: vec![image],
            ..record("c", "d")
        });
        let second = blocks("e", &[], &history);
        assert_eq!(second[..first.len()], first);
        assert_eq!(second.len(), first.len() + 1);
    }

    #[test]
    fn history_keeps_tool_results_in_order() {
        let mut codecs = Codecs::new();
        codecs.register(phenix_provider_json::text()).unwrap();
        let mut context = ModelContext {
            history: vec![TurnRecord {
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
                ..record("read", "héllo")
            }],
            ..Default::default()
        };
        let (entries, _) = read(&render("next", &[], &context, &codecs).unwrap());
        let roles: Vec<_> = entries
            .iter()
            .map(|message| message["role"].as_str().unwrap())
            .collect();
        assert_eq!(roles, ["user", "assistant", "tool", "assistant", "user"]);
        assert_eq!(entries[1]["content"], "hé");
        assert!(entries[2]["content"].as_str().unwrap().contains("body"));
        assert!(render("next", &[], &context, &Codecs::new()).is_err());
        context.history[0].tools[0].position = 2;
        assert!(render("next", &[], &context, &codecs).is_err());
    }

    #[test]
    fn pictures_follow_their_messages_with_their_numbers() {
        let image = |byte| PromptImage::new("image/png", vec![byte]).unwrap();
        let mut first = record("@first", "a cat");
        first.images = vec![image(1)];
        let context = ModelContext {
            history: vec![first],
            ..Default::default()
        };
        let input = render("and this?", &[image(2)], &context, &Codecs::new()).unwrap();
        assert_eq!(input.pictures, 2);
        let (entries, blocks) = read(&input);
        assert_eq!(entries[0]["images"], json!([1]));
        assert_eq!(entries[2]["images"], json!([2]));
        assert_eq!(blocks[2]["source"]["data"], "AQ==");
        assert_eq!(blocks[5]["source"]["data"], "Ag==");
        let (entries, blocks) = read(&follow("third", &[image(3)], input.pictures));
        assert_eq!(entries[0]["images"], json!([3]));
        assert_eq!(blocks[1]["text"], "Picture 3:");
    }
}
