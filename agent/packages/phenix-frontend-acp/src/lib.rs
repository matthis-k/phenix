//! ACP front end over the official SDK: a client of the session service.
use base64::prelude::{BASE64_STANDARD, Engine};
use phenix_agent::{
    PromptImage, ToolCall, ToolOutcome, UserPrompt, conversation::ConversationHistory, model::Need,
};
use phenix_graph::View;
use phenix_sessions::{
    Event, Frontend, Limited, Message, Next, Origin, Outcome, Problem, ProblemKind, Refusal,
    RefusalKind, Stats, TurnResult,
};
use std::convert::Infallible;

use acp::schema::v1::{
    ContentBlock, ContentChunk, ImageContent, MessageId, PromptRequest, PromptResponse,
    SessionNotification, SessionUpdate, StopReason, TextContent, ToolCall as WireToolCall,
    ToolCallContent, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields,
};
use agent_client_protocol as acp;
use serde_json::{Map, Value, json};

mod approval;
mod client;
mod inspection;
mod management;
#[cfg(test)]
mod tests;
mod transport;

/// Plugin entry point.
pub fn frontend() -> Result<Frontend, Infallible> {
    Ok(Frontend::hosting("acp", transport::serve))
}

macro_rules! key {
    ($name:literal) => {
        concat!("io.github.matthis-k.phenix-ai/", $name)
    };
}
pub(crate) use key;

/// Marks a notice about the turn, which is not part of an answer.
const RECOVERY: &str = key!("recovery");
/// Who sent a message that the user did not write.
const ORIGIN: &str = key!("origin");
/// When the shown thing began, in milliseconds since 1970.
const TIME: &str = key!("time");
const MAX_IMAGES: usize = 8;
const TURN: &str = key!("turn");

fn invalid(message: &str) -> acp::Error {
    acp::Error::invalid_params().data(message)
}

fn internal(message: &str) -> acp::Error {
    acp::Error::internal_error().data(message)
}

fn refused(refusal: Refusal) -> acp::Error {
    match refusal.kind {
        RefusalKind::Invalid => acp::Error::invalid_params().data(refusal.data),
        RefusalKind::Unsupported => acp::Error::method_not_found(),
    }
}

/// Only validated protocol content becomes a message.
fn decode(request: PromptRequest) -> acp::Result<Message> {
    let mut texts = Vec::with_capacity(request.prompt.len());
    let mut images = Vec::new();
    for block in request.prompt {
        match block {
            ContentBlock::Text(text) => texts.push(text.text),
            ContentBlock::ResourceLink(link) => {
                texts.push(format!("Resource link: {} ({})", link.name, link.uri));
            }
            ContentBlock::Image(image) => {
                let data = BASE64_STANDARD
                    .decode(image.data)
                    .map_err(|_| invalid("invalid image data"))?;
                let image = PromptImage::new(&image.mime_type, data)
                    .map_err(|_| invalid("images must be PNG, JPEG, GIF or WebP up to 5 MB"))?;
                images.push(image);
            }
            _ => return Err(invalid("unsupported ACP content block")),
        }
    }
    let text = texts.join("\n");
    if (text.is_empty() && images.is_empty()) || text.len() > 128 * 1024 {
        return Err(invalid("empty or oversized prompt"));
    }
    if images.len() > MAX_IMAGES {
        return Err(invalid("too many images in one prompt"));
    }
    Ok(Message::user(UserPrompt { text, images }))
}

fn respond(result: TurnResult) -> acp::Result<PromptResponse> {
    let reason = match result.outcome {
        Outcome::Complete => StopReason::EndTurn,
        Outcome::Cancelled => StopReason::Cancelled,
        Outcome::Failed(problem) => return Err(failure(&problem)),
    };
    let mut response = PromptResponse::new(reason);
    response.meta = Some(single(TURN, turn_stats(&result.stats)));
    Ok(response)
}

fn failure(problem: &Problem) -> acp::Error {
    match problem.kind {
        ProblemKind::Recovery => invalid(&problem.message),
        ProblemKind::Model(need) => {
            let mut data = json!({
                "format": "phenix.basic.error.v1", "code": "ModelFailed",
                "message": problem.message,
            });
            if need == Some(Need::Allowance) {
                data["usage_limit"] = true.into();
            }
            acp::Error::internal_error().data(data)
        }
        ProblemKind::Unavailable => acp::Error::internal_error().data(json!({
            "format": "phenix.provider.error.v1", "code": "Unavailable",
        })),
        ProblemKind::Limit | ProblemKind::Internal => internal(&problem.message),
    }
}

fn turn_stats(stats: &Stats) -> Value {
    json!({
        "toolCalls": stats.tool_calls, "failedTools": stats.failed_tools,
        "lastInputTokens": stats.last_input_tokens, "lastOutputTokens": stats.last_output_tokens,
    })
}

fn single(key: &str, value: Value) -> Map<String, Value> {
    Map::from_iter([(key.to_owned(), value)])
}

/// A tool's arguments or result for the user to read. This is not the JSON that
/// a provider's codec exchanges with a model.
fn shown(value: View) -> Value {
    // JSON readers lose digits of larger numbers.
    let number = |small: Option<Value>, text: String| small.unwrap_or_else(|| text.into());
    match value {
        View::Unit => Value::Null,
        View::Bool(value) => value.into(),
        View::Signed(value) => number(
            i64::try_from(value).ok().map(Value::from),
            value.to_string(),
        ),
        View::Unsigned(value) => number(
            u64::try_from(value).ok().map(Value::from),
            value.to_string(),
        ),
        View::Float(value) => value.into(),
        View::Text(text) => text.into(),
        View::Sequence(items) => items.into_iter().map(shown).collect(),
        View::Record(fields) => fields
            .into_iter()
            .map(|(name, value)| (name, shown(value)))
            .collect(),
    }
}

fn limit_notice(limited: &Limited) -> String {
    let model = limited.model.as_deref().unwrap_or("The model");
    let next = match &limited.next {
        Next::Model(next) => format!(
            "{} goes on and starts this answer again.",
            next.as_deref().unwrap_or("Another model")
        ),
        Next::Wait => "This turn waits and goes on by itself when there is usage again.".into(),
    };
    format!(
        "{model} reached a usage limit: {} {next}",
        limited.problem.trim_end()
    )
}

/// Say when the content of this update began, if it is known.
fn timed(mut update: SessionNotification, at: Option<u64>) -> SessionNotification {
    if let Some(at) = at {
        let meta = update.meta.get_or_insert_default();
        meta.insert(TIME.into(), at.into());
    }
    update
}

/// Turns the events of one session into ACP updates.
struct Projection<'a>(&'a str);

type Notify<'a> = &'a mut dyn FnMut(SessionNotification) -> acp::Result<()>;

fn text(text: String) -> ContentChunk {
    ContentChunk::new(ContentBlock::Text(TextContent::new(text)))
}

impl Projection<'_> {
    fn update(&self, update: SessionUpdate) -> SessionNotification {
        SessionNotification::new(self.0.to_owned(), update)
    }

    /// The text, even if it is empty, and then each image of the same message.
    fn message(&self, message: &Message, notify: Notify) -> acp::Result<()> {
        let images = message.prompt.images.iter().map(|image| {
            let data = BASE64_STANDARD.encode(image.data());
            ContentChunk::new(ContentBlock::Image(ImageContent::new(
                data,
                image.mime_type(),
            )))
        });
        std::iter::once(text(message.prompt.text.clone()))
            .chain(images)
            .try_for_each(|mut chunk| {
                if let Origin::Session { id, name } = &message.origin {
                    let origin = json!({"kind": "agent", "session": id, "name": name});
                    chunk = chunk.meta(single(ORIGIN, origin));
                }
                notify(self.update(SessionUpdate::UserMessageChunk(chunk)))
            })
    }

    fn tool(&self, id: &str, call: &ToolCall) -> SessionNotification {
        let title = format!("{} ({})", call.name, call.environment);
        let call = WireToolCall::new(id.to_owned(), title)
            .status(ToolCallStatus::Pending)
            .raw_input(call.arguments.view().map(shown));
        self.update(SessionUpdate::ToolCall(call))
    }

    fn finished(&self, id: &str, outcome: &ToolOutcome) -> SessionNotification {
        let (status, output) = match outcome {
            ToolOutcome::Failed { reason, .. } => (ToolCallStatus::Failed, reason.clone()),
            ToolOutcome::Succeeded { output } => {
                let output = match output.view() {
                    Some(View::Text(text)) => text.to_owned(),
                    Some(value) => shown(value).to_string(),
                    None => "Structured tool result".into(),
                };
                (ToolCallStatus::Completed, output)
            }
        };
        let content = ContentBlock::Text(TextContent::new(output));
        let fields = ToolCallUpdateFields::new()
            .status(status)
            .content(vec![ToolCallContent::from(content)]);
        let update = ToolCallUpdate::new(id.to_owned(), fields);
        self.update(SessionUpdate::ToolCallUpdate(update))
    }

    /// `user` shows messages the user wrote. A client that sent one knows it.
    fn event(&self, event: &Event, at: u64, user: bool, notify: Notify) -> acp::Result<()> {
        let notify: Notify = &mut |update| notify(timed(update, Some(at)));
        match event {
            Event::Started(messages) => messages
                .iter()
                .filter(|message| user || message.origin != Origin::User)
                .try_for_each(|message| self.message(message, notify)),
            Event::Text(delta) => {
                notify(self.update(SessionUpdate::AgentMessageChunk(text(delta.clone()))))
            }
            Event::Tool { id, call } => notify(self.tool(id, call)),
            Event::ToolFinished { id, outcome, .. } => notify(self.finished(id, outcome)),
            Event::Limited(limited) if limited.repeated => Ok(()),
            Event::Limited(limited) => {
                let chunk = text(limit_notice(limited))
                    .message_id(MessageId::new(format!("limit:{at}")))
                    .meta(single(RECOVERY, true.into()));
                notify(self.update(SessionUpdate::AgentMessageChunk(chunk)))
            }
            Event::Summary { model, text: state } => {
                let chunk = text(format!("State until now, written by {model}:\n\n{state}"))
                    .message_id(MessageId::new(format!("state:{at}")));
                notify(self.update(SessionUpdate::AgentMessageChunk(chunk)))
            }
            Event::Report(_) | Event::Ended(_) => Ok(()),
        }
    }

    /// Replay committed history without executing a graph or reading a provider.
    /// Chunk boundaries may differ from live streaming; tool order is retained.
    fn history(&self, history: ConversationHistory, notify: Notify) -> acp::Result<()> {
        let turns = history.turns.into_iter().zip(history.parts);
        let turns = turns.zip(history.times);
        for (index, ((record, parts), times)) in turns.enumerate() {
            let mut times = times.into_iter();
            let prompt = UserPrompt {
                text: record.prompt,
                images: record.images,
            };
            let began = times.next();
            for message in Message::split(prompt, &parts) {
                self.message(&message, &mut |update| notify(timed(update, began)))?;
            }
            // In the order of `TurnTimes`.
            let mut show = |update| notify(timed(update, times.next()));
            let answer = |from: usize, to: usize| {
                (from != to).then(|| {
                    let chunk = text(record.assistant[from..to].to_owned());
                    self.update(SessionUpdate::AgentMessageChunk(chunk))
                })
            };
            let mut cursor = 0;
            for (sequence, exchange) in record.tools.iter().enumerate() {
                let position = exchange.position as usize;
                answer(cursor, position).map_or(Ok(()), &mut show)?;
                let id = format!("history:{}:{}", index + 1, sequence + 1);
                show(self.tool(&id, &exchange.call))?;
                show(self.finished(&id, &exchange.outcome))?;
                cursor = position;
            }
            answer(cursor, record.assistant.len()).map_or(Ok(()), &mut show)?;
        }
        for recovery in history.recoveries {
            // A recovery is a journal notice, never a continuation of the
            // last answer. Give ordinary ACP clients a message boundary too.
            let chunk = text(recovery.summary())
                .message_id(MessageId::new(format!("recovery:{}", recovery.index)))
                .meta(single(RECOVERY, true.into()));
            notify(self.update(SessionUpdate::AgentMessageChunk(chunk)))?;
        }
        Ok(())
    }
}
