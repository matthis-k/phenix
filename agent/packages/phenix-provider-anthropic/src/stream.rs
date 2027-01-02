//! Bounded HTTP/SSE adaptation; graph scheduling and tool dispatch stay outside.
use crate::{problem, turn::Turn};
use anthropic::{
    streaming::MessageAccumulator,
    types::messages::{ContentBlockDelta, Message, MessageStreamEvent, StopReason},
};
use phenix_agent::model::{
    ModelOutput, ModelStream,
    status::{ProviderStatus, Usage},
};
use phenix_graph::{Failure, process::Cancellation};
use phenix_provider::{
    Limits,
    response::{Response, stream},
};
use phenix_provider_sse::{Error as TransportError, Request, post};
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use zeroize::Zeroizing;

const FRAME_BYTES: usize = 1024 * 1024;

pub(crate) type SharedTurn = Arc<Mutex<Turn>>;

pub(crate) fn lock(turn: &SharedTurn) -> MutexGuard<'_, Turn> {
    turn.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ask until the model answers or requests a usable tool. It sees why its
/// other requests were rejected. `request` returns headers and body for the
/// turn so far.
pub(crate) fn start(
    endpoint: String,
    request: impl Fn() -> Result<(Vec<Zeroizing<String>>, Vec<u8>), Failure> + Send + 'static,
    limits: Limits,
    turn: SharedTurn,
    activation: Option<Cancellation>,
) -> Result<ModelStream, Failure> {
    stream("anthropic-sse", activation, move |response| {
        loop {
            let (headers, body) = request()?;
            let message = receive(&endpoint, &headers, &body, limits, response)?;
            let status = ProviderStatus {
                usage: Some(usage(&message)),
                ..Default::default()
            };
            match message.stop_reason {
                Some(StopReason::EndTurn | StopReason::StopSequence) => {
                    lock(&turn).finish(message);
                    return Ok((status, ModelOutput::Complete));
                }
                Some(StopReason::ToolUse) => {
                    if let Some(call) = lock(&turn).accept(message)? {
                        return Ok((status, ModelOutput::Tool(call)));
                    }
                    response.status(status)?;
                }
                Some(StopReason::MaxTokens) => return Err(problem::CUT_OFF.into()),
                Some(StopReason::Refusal) => return Err(problem::REFUSED.into()),
                Some(StopReason::ModelContextWindowExceeded) => {
                    return Err(problem::TOO_LONG.into());
                }
                other => {
                    let reason = other.as_ref().map_or("no stop reason", StopReason::as_str);
                    return Err(problem::unreadable(reason).into());
                }
            }
        }
    })
}

/// Anthropic counts cached input separately. The status counts it as input.
fn usage(message: &Message) -> Usage {
    let usage = &message.usage;
    let count = |tokens: Option<i64>| tokens.and_then(|tokens| u64::try_from(tokens).ok());
    let cached = count(usage.cache_read_input_tokens);
    let written = count(usage.cache_creation_input_tokens);
    Usage {
        input_tokens: count(Some(usage.input_tokens))
            .map(|tokens| tokens + cached.unwrap_or(0) + written.unwrap_or(0)),
        output_tokens: count(Some(usage.output_tokens)),
        cached_input_tokens: cached,
        cache_write_tokens: written,
        reasoning_tokens: usage
            .output_tokens_details
            .as_ref()
            .and_then(|details| count(Some(details.thinking_tokens))),
    }
}

fn receive(
    endpoint: &str,
    authorization: &[Zeroizing<String>],
    body: &[u8],
    limits: Limits,
    response: &Response,
) -> Result<Message, Failure> {
    let headers: Vec<_> = authorization.iter().map(|value| value.as_str()).collect();
    let mut decoder = Decoder::new();
    let mut refusal = Vec::new();
    post(
        Request {
            endpoint,
            body,
            headers: &headers,
            timeout: limits.timeout,
            response_bytes: limits.response_bytes,
        },
        &mut refusal,
        || response.is_cancelled(),
        |bytes| decoder.feed(bytes, |text| response.delta(text)),
    )
    .map_err(|error| match error {
        TransportError::Consumer(failure) => failure,
        TransportError::Status(status) => match problem::refused(status, &refusal) {
            Some(problem) => problem.into(),
            None => Failure::external(format!("Anthropic {error}"), error),
        },
        TransportError::ContentType(received) => {
            problem::unreadable(received.as_deref().unwrap_or("no content type")).into()
        }
        TransportError::Limit => problem::unreadable("response too large").into(),
        // Callers can tell a temporary outage from a fault.
        other if other.upstream_unavailable() => {
            Failure::external(format!("Anthropic {other}"), other)
        }
        other => problem::broken(&other.to_string()).into(),
    })?;
    decoder.finish()
}

struct Decoder {
    parser: sse_parse::SseParser,
    message: MessageAccumulator,
}

impl Decoder {
    fn new() -> Self {
        Self {
            parser: sse_parse::SseParser::new().max_buffer(FRAME_BYTES),
            message: MessageAccumulator::new(),
        }
    }

    fn feed(
        &mut self,
        bytes: &[u8],
        mut emit: impl FnMut(String) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        self.parser.feed(bytes);
        if self.parser.overflows() != 0 {
            return Err(problem::unreadable("event too large").into());
        }
        while let Some(frame) = self.parser.next_event() {
            let value: Value = serde_json::from_str(&frame.data)
                .map_err(|_| Failure::from(problem::unreadable("invalid event")))?;
            if value["type"] == "error" {
                return Err(problem::failed(&value["error"]).into());
            }
            let event: MessageStreamEvent = serde_json::from_value(value)
                .map_err(|_| Failure::from(problem::unreadable("invalid event")))?;
            self.message.push(&event);
            if let MessageStreamEvent::ContentBlockDelta(part) = event
                && let ContentBlockDelta::Text(delta) = part.delta
                && !delta.text.is_empty()
            {
                emit(delta.text)?;
            }
        }
        Ok(())
    }

    fn finish(self) -> Result<Message, Failure> {
        self.message
            .finish()
            .map_err(|_| problem::unreadable("incomplete answer").into())
    }
}
