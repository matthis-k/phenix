//! One turn as Messages API content: names, argument envelopes and feedback.
use crate::{fail, problem};
use anthropic::types::messages::{
    Base64ImageSource, Base64ImageSourceMediaType, ContentBlock, ContentBlockParam, Message,
    MessageParam, TextBlockParam, Tool, ToolInputSchema, ToolResultBlockParam, ToolUnion,
    ToolUseBlockParam,
};
use base64::prelude::{BASE64_STANDARD, Engine};
use phenix_agent::{PromptImage, ToolCall, ToolResult, TurnPrompt, model::context::ModelContext};
use phenix_graph::Failure;
use phenix_provider_json::{Calls, Codecs, Rejection, ToolRequest, tool_name};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Turn {
    pub instructions: Vec<TextBlockParam>,
    pub messages: Vec<MessageParam>,
    calls: Calls,
    /// Results of the last answer. The API wants them all in one message.
    results: Vec<ContentBlockParam>,
    /// The final answer is in `messages`.
    pub finished: bool,
}

impl Turn {
    pub(crate) fn new(
        prompt: &str,
        images: &[PromptImage],
        context: &ModelContext,
        codecs: &Codecs,
    ) -> Result<Self, Failure> {
        let calls = Calls::new(codecs.bind(&context.tools)?);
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
                let selected = calls.bindings().iter().position(|binding| {
                    binding.environment() == call.environment
                        && binding.descriptor().name == call.name
                });
                let name = selected.map(tool_name).unwrap_or_else(|| {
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
                messages.push(MessageParam::user([answer(
                    &id,
                    codecs.outcome(call, &tool.outcome)?,
                    tool.outcome.failure().is_some(),
                )]));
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
            calls,
            results: vec![],
            finished: false,
        })
    }

    /// Append the next turn. Everything before it stays as it was sent, so the
    /// provider can still have it cached.
    pub(crate) fn follow(&mut self, prompt: &TurnPrompt, codecs: &Codecs) -> Result<(), Failure> {
        self.calls = Calls::new(codecs.bind(&prompt.context.tools)?);
        self.messages.push(user(&prompt.text, &prompt.images));
        self.finished = false;
        Ok(())
    }

    /// Record the final answer, unless the API would reject it as input: it
    /// refuses blank text and empty messages.
    pub(crate) fn finish(&mut self, message: Message) {
        let blank = |block: &ContentBlock| matches!(block, ContentBlock::Text(text) if text.text.trim().is_empty());
        if !message.content.is_empty() && !message.content.iter().any(blank) {
            self.messages.push(message.into());
            self.finished = true;
        }
    }

    pub(crate) fn declarations(&self) -> Result<Vec<ToolUnion>, Failure> {
        self.calls
            .bindings()
            .iter()
            .enumerate()
            .map(|(index, binding)| {
                let schema = ToolInputSchema::try_from(binding.parameters())
                    .map_err(|error| Failure::external("invalid tool input schema", error))?;
                Ok(Tool::new(tool_name(index), schema)
                    .description(binding.description())
                    .into())
            })
            .collect()
    }

    /// Record an answer that requests tools. Returns the first call to run.
    /// Without one, the model must see its rejected requests.
    pub(crate) fn accept(&mut self, message: Message) -> Result<Option<ToolCall>, Failure> {
        let requests: Vec<_> = message
            .content
            .iter()
            .filter_map(|block| match block {
                ContentBlock::ToolUse(tool) => Some(ToolRequest {
                    id: tool.id.clone(),
                    name: tool.name.clone(),
                    arguments: Some(tool.input.clone()),
                }),
                _ => None,
            })
            .collect();
        if requests.is_empty() {
            return Err(problem::unreadable("no tool call").into());
        }
        let rejections = self.calls.accept(requests)?;
        // Signed thinking blocks must return unchanged to this model.
        // Never persist them in the provider-neutral journal.
        self.messages.push(message.into());
        self.results
            .extend(rejections.into_iter().map(|Rejection { id, reason }| {
                answer(&id, json!({"output": null, "failure": reason}), true)
            }));
        Ok(self.next())
    }

    /// Record a result. Returns the next call of the same answer, if any.
    pub(crate) fn feedback(
        &mut self,
        result: &ToolResult,
        codecs: &Codecs,
    ) -> Result<Option<ToolCall>, Failure> {
        let (id, call) = self.calls.finish(result)?;
        let outcome = result.outcome();
        self.results.push(answer(
            &id,
            codecs.outcome(&call, outcome)?,
            outcome.failure().is_some(),
        ));
        Ok(self.next())
    }

    fn next(&mut self) -> Option<ToolCall> {
        let next = self.calls.start_next();
        if next.is_none() {
            let results = std::mem::take(&mut self.results);
            self.messages.push(MessageParam::user(results));
        }
        next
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

fn answer(id: &str, outcome: Value, failed: bool) -> ContentBlockParam {
    ToolResultBlockParam::new(id)
        .content(outcome.to_string())
        .is_error(failed)
        .into()
}
