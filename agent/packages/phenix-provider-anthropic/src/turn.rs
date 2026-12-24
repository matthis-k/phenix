//! One turn as Messages API content: names, argument envelopes and feedback.
use crate::fail;
use anthropic::types::messages::{
    Base64ImageSource, Base64ImageSourceMediaType, ContentBlock, ContentBlockParam, Message,
    MessageParam, TextBlockParam, Tool, ToolInputSchema, ToolResultBlockParam, ToolUnion,
    ToolUseBlockParam,
};
use base64::prelude::{BASE64_STANDARD, Engine};
use phenix_agent::{PromptImage, ToolCall, ToolOutcome, ToolResult, model::context::ModelContext};
use phenix_graph::Failure;
use phenix_provider_json::{Binding, Codecs};
use serde_json::json;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

struct Pending {
    answer: Message,
    id: String,
    call: ToolCall,
}

#[derive(Default)]
pub(crate) struct Exchange {
    bindings: Vec<Binding>,
    pending: Mutex<Option<Pending>>,
}

fn name(index: usize) -> String {
    format!("tool_{index}")
}

impl Exchange {
    pub(crate) fn declarations(&self) -> Result<Vec<ToolUnion>, Failure> {
        self.bindings
            .iter()
            .enumerate()
            .map(|(index, binding)| {
                let schema = ToolInputSchema::try_from(binding.parameters())
                    .map_err(|error| Failure::external("invalid tool input schema", error))?;
                Ok(Tool::new(name(index), schema)
                    .description(binding.description())
                    .into())
            })
            .collect()
    }

    /// Request the tool that `answer` ends with.
    pub(crate) fn accept(&self, answer: Message) -> Result<ToolCall, Failure> {
        let mut uses = answer.content.iter().filter_map(|block| match block {
            ContentBlock::ToolUse(tool) => Some(tool),
            _ => None,
        });
        let (Some(tool), None) = (uses.next(), uses.next()) else {
            return Err(fail("expected one sequential Anthropic tool call"));
        };
        let (_, binding) = self
            .bindings
            .iter()
            .enumerate()
            .find(|(index, _)| name(*index) == tool.name)
            .ok_or_else(|| fail("unselected Anthropic tool name"))?;
        let call = binding.call(&tool.input)?;
        let id = tool.id.clone();
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| fail("Anthropic tool exchange lock poisoned"))?;
        if pending.is_some() {
            return Err(fail("Anthropic tool call already pending"));
        }
        *pending = Some(Pending {
            answer,
            id,
            call: call.clone(),
        });
        Ok(call)
    }
}

pub(crate) struct Turn {
    pub instructions: Vec<TextBlockParam>,
    pub messages: Vec<MessageParam>,
    pub exchange: Arc<Exchange>,
}

impl Turn {
    pub(crate) fn new(
        prompt: &str,
        images: &[PromptImage],
        context: &ModelContext,
        codecs: &Codecs,
    ) -> Result<Self, Failure> {
        let exchange = Arc::new(Exchange {
            bindings: codecs.bind(&context.tools)?,
            ..Default::default()
        });
        let instructions = context
            .skills
            .values()
            .filter(|skill| !skill.instructions.trim().is_empty())
            .map(|skill| TextBlockParam::new(&skill.instructions))
            .collect();
        let mut messages: Vec<_> = context.recovery.iter().map(MessageParam::user).collect();
        let mut historical_names = BTreeMap::new();
        for (turn_index, turn) in context.history.iter().enumerate() {
            messages.push(user(&turn.prompt, &turn.images));
            let mut position = 0;
            for (index, tool) in turn.tools.iter().enumerate() {
                let next = usize::try_from(tool.position)
                    .map_err(|_| fail("invalid historical tool position"))?;
                let text = turn
                    .assistant
                    .get(position..next)
                    .ok_or_else(|| fail("invalid historical tool text boundary"))?;
                // History is data, not a request to restore execution authority.
                let call = &tool.call;
                let selected = exchange.bindings.iter().position(|binding| {
                    binding.environment() == call.environment
                        && binding.descriptor().name == call.name
                });
                let name = selected.map(name).unwrap_or_else(|| {
                    let next = historical_names.len();
                    historical_names
                        .entry((&call.environment, &call.name))
                        .or_insert_with(|| format!("history_tool_{next}"))
                        .clone()
                });
                let arguments = codecs
                    .for_tool(&call.environment, &call.name, call.arguments.schema())
                    .ok_or_else(|| fail("missing JSON codec for historical tool arguments"))?
                    .encode(&call.arguments)?;
                let id = format!("history_{turn_index}_{index}");
                let mut content = visible(text);
                content.push(
                    ToolUseBlockParam::builder()
                        .id(&id)
                        .name(name)
                        .input(json!({ "value": arguments }))
                        .build()
                        .into(),
                );
                messages.push(MessageParam::assistant(content));
                messages.push(answer(&id, call, &tool.outcome, codecs)?);
                position = next;
            }
            let rest = visible(&turn.assistant[position..]);
            if !rest.is_empty() {
                messages.push(MessageParam::assistant(rest));
            }
        }
        messages.push(user(prompt, images));
        Ok(Self {
            instructions,
            messages,
            exchange,
        })
    }

    pub(crate) fn feedback(&mut self, result: &ToolResult, codecs: &Codecs) -> Result<(), Failure> {
        let Pending {
            answer: request,
            id,
            call,
        } = self
            .exchange
            .pending
            .lock()
            .map_err(|_| fail("Anthropic tool exchange lock poisoned"))?
            .take()
            .ok_or_else(|| fail("unsolicited Anthropic tool feedback"))?;
        if result.invocation().call() != &call {
            return Err(fail("Anthropic tool feedback mismatch"));
        }
        // Signed thinking blocks must return unchanged within this turn.
        // Never persist them in the provider-neutral journal.
        self.messages.push(request.into());
        self.messages
            .push(answer(&id, &call, result.outcome(), codecs)?);
        Ok(())
    }
}

fn user(text: &str, images: &[PromptImage]) -> MessageParam {
    if images.is_empty() {
        return MessageParam::user(text);
    }
    let mut content = visible(text);
    content.extend(images.iter().map(|image| {
        ContentBlockParam::image(
            Base64ImageSource::builder()
                .data(BASE64_STANDARD.encode(image.data()))
                .media_type(Base64ImageSourceMediaType::from_raw(image.mime_type()))
                .build(),
        )
    }));
    MessageParam::user(content)
}

/// The API rejects blank text.
fn visible(text: &str) -> Vec<ContentBlockParam> {
    if text.trim().is_empty() {
        return vec![];
    }
    vec![ContentBlockParam::text(text)]
}

fn answer(
    id: &str,
    call: &ToolCall,
    outcome: &ToolOutcome,
    codecs: &Codecs,
) -> Result<MessageParam, Failure> {
    let content = codecs.outcome(call, outcome)?.to_string();
    let result = ToolResultBlockParam::new(id)
        .content(content)
        .is_error(outcome.failure().is_some());
    Ok(MessageParam::user([ContentBlockParam::from(result)]))
}
