//! Bounded HTTP/SSE adaptation; graph scheduling and tool dispatch stay outside.
use crate::{
    Limits, problem,
    tools::{Answer, Turn, WireCall},
};
use phenix_agent::model::{
    ModelOutput, ModelProblem, ModelStream,
    status::{ProviderStatus, Usage},
};
use phenix_graph::{Failure, process::Cancellation};
use phenix_provider::response::{Response, stream};
use phenix_provider_sse::{Error as TransportError, Request, post};
use serde_json::Value;
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use zeroize::Zeroizing;

/// More requests in one answer are a provider or model fault.
const MAX_CALLS: usize = 128;

pub(super) type SharedTurn = Arc<Mutex<Turn>>;

pub(super) fn lock(turn: &SharedTurn) -> MutexGuard<'_, Turn> {
    turn.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Headers and body.
pub(super) type Contents = (Vec<Zeroizing<String>>, Vec<u8>);

pub(super) struct Call {
    pub endpoint: String,
    /// The request for the turn so far.
    pub request: Box<dyn Fn() -> Result<Contents, Failure> + Send>,
    /// Whether requests must say that earlier reasoning is missing.
    pub mark_reasoning: Arc<AtomicBool>,
    pub limits: Limits,
    pub protocol: super::Wire,
}

/// Ask until the model answers or requests a usable tool. It sees why its
/// other requests were rejected.
pub(super) fn start(
    call: Call,
    turn: SharedTurn,
    activation: Option<Cancellation>,
) -> Result<ModelStream, Failure> {
    stream("openai-sse", activation, move |response| {
        loop {
            let marked = call.mark_reasoning.load(Ordering::Relaxed);
            let (headers, body) = (call.request)()?;
            let sent = run(
                &call.endpoint,
                &headers,
                &body,
                (call.limits, &call.protocol),
                response,
            );
            let Completed { status, answer } = match sent {
                Err(error)
                    if ModelProblem::from_error(&error) == Some(&problem::REASONING) && !marked =>
                {
                    call.mark_reasoning.store(true, Ordering::Relaxed);
                    continue;
                }
                sent => sent?,
            };
            if answer.calls.is_empty() {
                lock(&turn).finish(answer);
                return Ok((status, ModelOutput::Complete));
            }
            if let Some(tool) = lock(&turn).accept(answer)? {
                return Ok((status, ModelOutput::Tool(tool)));
            }
            response.status(status)?;
        }
    })
}

fn unreadable(what: &str) -> Failure {
    problem::unreadable(what).into()
}

struct Decoder {
    parser: sse_parse::SseParser,
    utf8_tail: Vec<u8>,
    stopped: bool,
    answer: Answer,
    /// The position in `answer.calls` of each provider index.
    indices: Vec<u64>,
    done: bool,
    usage: Option<Usage>,
    /// Whether the answer is in the Responses format, and then of a plan.
    responses: Option<bool>,
    items: Vec<Value>,
}

impl Decoder {
    fn new(limit: usize) -> Self {
        Self {
            parser: sse_parse::SseParser::new().max_buffer(limit),
            utf8_tail: Vec::new(),
            stopped: false,
            answer: Answer::default(),
            indices: vec![],
            done: false,
            usage: None,
            responses: None,
            items: vec![],
        }
    }

    fn feed(
        &mut self,
        bytes: &[u8],
        mut emit: impl FnMut(String) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let mut candidate = std::mem::take(&mut self.utf8_tail);
        candidate.extend_from_slice(bytes);
        if let Err(error) = std::str::from_utf8(&candidate) {
            if error.error_len().is_some() {
                return Err(unreadable("invalid UTF-8"));
            }
            self.utf8_tail
                .extend_from_slice(&candidate[error.valid_up_to()..]);
        }
        self.parser.feed(bytes);
        if self.parser.overflows() != 0 {
            return Err(unreadable("event too large"));
        }
        while let Some(event) = self.parser.next_event() {
            if let Some(text) = self.frame(&event.data)? {
                self.answer.text.push_str(&text);
                emit(text)?;
            }
        }
        Ok(())
    }

    fn frame(&mut self, data: &str) -> Result<Option<String>, Failure> {
        // The end marker is authoritative. Nothing that follows can matter.
        if self.done {
            return Ok(None);
        }
        if let Some(plan) = self.responses {
            return if data == "[DONE]" {
                Ok(None)
            } else {
                self.response_frame(data, plan)
            };
        }
        if data == "[DONE]" {
            if !self.stopped {
                return Err(unreadable("no finish reason"));
            }
            self.done = true;
            return Ok(None);
        }
        let value: Value = serde_json::from_str(data).map_err(|_| unreadable("event"))?;
        if !value["error"].is_null() {
            return Err(problem::failed("error", &value["error"]).into());
        }
        // Some providers report usage with the last choice or repeat it.
        let usage = &value["usage"];
        if usage.is_object() {
            self.usage = Some(Usage {
                input_tokens: usage["prompt_tokens"].as_u64(),
                output_tokens: usage["completion_tokens"].as_u64(),
                cached_input_tokens: usage["prompt_tokens_details"]["cached_tokens"].as_u64(),
                cache_write_tokens: usage["prompt_tokens_details"]["cache_write_tokens"].as_u64(),
                reasoning_tokens: usage["completion_tokens_details"]["reasoning_tokens"].as_u64(),
            });
        }
        let choice = match value["choices"].as_array().map(Vec::as_slice) {
            Some([]) => return Ok(None),
            Some([choice]) if choice["index"].as_u64().unwrap_or(0) == 0 => choice,
            _ => return Err(unreadable("choices")),
        };
        let delta = &choice["delta"];
        if !(delta.is_object() || delta.is_null())
            || !matches!(delta["role"].as_str(), None | Some("" | "assistant"))
            || ["function_call", "refusal", "audio"]
                .iter()
                .any(|key| !delta[*key].is_null())
        {
            return Err(unreadable("delta"));
        }
        let text = match &delta["content"] {
            Value::Null => None,
            Value::String(text) if text.is_empty() => None,
            Value::String(text) => Some(text.clone()),
            _ => return Err(unreadable("content")),
        };
        if let Some(reasoning) = delta[crate::tools::REASONING].as_str() {
            self.answer.reasoning_text.push_str(reasoning);
        }
        let calls = match &delta["tool_calls"] {
            Value::Null => &[][..],
            Value::Array(calls) => calls,
            _ => return Err(unreadable("tool_calls")),
        };
        if self.stopped && (text.is_some() || !calls.is_empty()) {
            return Err(unreadable("text after the finish reason"));
        }
        for call in calls {
            self.call_fragment(call)?;
        }
        match choice["finish_reason"].as_str() {
            None | Some("") => {}
            // Some providers report `stop` although the model requests tools.
            Some("stop" | "tool_calls") => self.stopped = true,
            Some("length") => return Err(problem::CUT_OFF.into()),
            Some("content_filter") => return Err(problem::FILTERED.into()),
            Some(reason) => return Err(unreadable(reason)),
        }
        Ok(text)
    }

    /// The first fragment of a call names it. Later ones add arguments; some
    /// providers repeat the ID and name there.
    fn call_fragment(&mut self, call: &Value) -> Result<(), Failure> {
        let function = &call["function"];
        if !matches!(call["type"].as_str(), None | Some("" | "function")) {
            return Err(unreadable("tool type"));
        }
        let calls = &mut self.answer.calls;
        let id = call["id"].as_str().unwrap_or_default();
        let position = match call["index"].as_u64() {
            Some(index) => self.indices.iter().position(|known| *known == index),
            // Without an index, a new ID starts a new call.
            None => calls
                .len()
                .checked_sub(1)
                .filter(|last| id.is_empty() || calls[*last].id == id),
        };
        let position = position.unwrap_or_else(|| {
            let next = calls.len();
            self.indices
                .push(call["index"].as_u64().unwrap_or(next as u64));
            calls.push(WireCall::default());
            next
        });
        if calls.len() > MAX_CALLS {
            return Err(unreadable("too many tool calls"));
        }
        let pending = &mut calls[position];
        if pending.id.is_empty() {
            pending.id = id.into();
        }
        if pending.name.is_empty() {
            pending.name = function["name"].as_str().unwrap_or_default().into();
        }
        match &function["arguments"] {
            Value::Null => {}
            Value::String(part) => pending.arguments.push_str(part),
            // Some providers send the arguments as an object.
            whole => pending.arguments = whole.to_string(),
        }
        Ok(())
    }

    fn response_frame(&mut self, data: &str, plan: bool) -> Result<Option<String>, Failure> {
        use super::responses::{Event, event};
        match event(data, &self.answer.text, &self.items, plan)? {
            Event::Ignore => Ok(None),
            Event::Delta(text) => Ok(Some(text)),
            Event::Item(item) => {
                self.items.push(item);
                Ok(None)
            }
            Event::Complete {
                calls,
                reasoning,
                usage,
            } => {
                self.answer.calls = calls;
                self.answer.reasoning_items = reasoning;
                self.usage = usage;
                self.done = true;
                Ok(None)
            }
        }
    }

    fn finish(&mut self) -> Result<Completed, Failure> {
        self.parser.finish();
        if !self.utf8_tail.is_empty() || !self.done || self.parser.next_event().is_some() {
            return Err(unreadable("no completed response"));
        }
        Ok(Completed {
            status: ProviderStatus {
                usage: self.usage.take(),
                ..Default::default()
            },
            answer: std::mem::take(&mut self.answer),
        })
    }
}

struct Completed {
    status: ProviderStatus,
    answer: Answer,
}

fn run(
    endpoint: &str,
    authorization: &[Zeroizing<String>],
    body: &[u8],
    (limits, protocol): (Limits, &super::Wire),
    response: &Response,
) -> Result<Completed, Failure> {
    let mut decoder = Decoder::new(1024 * 1024);
    decoder.responses = match protocol {
        super::Wire::Chat(_) => None,
        super::Wire::Responses { plan } => Some(*plan),
    };
    let plan = decoder.responses == Some(true);
    let headers: Vec<_> = authorization.iter().map(|value| value.as_str()).collect();
    let mut refusal = Vec::new();
    let sent = post(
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
    );
    sent.map_err(|error| match error {
        TransportError::Consumer(failure) => failure,
        TransportError::Status(status) => match problem::refused(status, &refusal, plan) {
            Some(problem) => problem.into(),
            None => Failure::external(format!("OpenAI {error}"), error),
        },
        TransportError::Transfer if plan => problem::BROKEN.into(),
        TransportError::ContentType(received) => {
            problem::unreadable(received.as_deref().unwrap_or("no content type")).into()
        }
        TransportError::Limit => unreadable("response too large"),
        // Callers can tell a temporary outage from a fault.
        other if other.upstream_unavailable() => {
            Failure::external(format!("OpenAI {other}"), other)
        }
        other => problem::broken(&other.to_string()).into(),
    })?;
    decoder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{sync::mpsc::sync_channel, thread};

    const FIRST: &str = "data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"hé\"},\"finish_reason\":null}]}\n\n";
    const LAST: &str = "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":3}}\n\ndata: [DONE]\n\n";

    #[test]
    fn arbitrary_chunks_preserve_utf8_and_report_usage() {
        let mut decoder = Decoder::new(4096);
        let mut text = String::new();
        for byte in format!("{FIRST}{LAST}").as_bytes() {
            decoder
                .feed(&[*byte], |delta| {
                    text.push_str(&delta);
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(text, "hé");
        let usage = decoder.finish().unwrap().status.usage.unwrap();
        assert_eq!(usage.input_tokens, Some(12));
        assert_eq!(usage.output_tokens, Some(3));
        assert_eq!(usage.cached_input_tokens, None);
    }

    fn decode(frames: &[Value]) -> Result<Completed, Failure> {
        let mut decoder = Decoder::new(4096);
        for frame in frames {
            decoder.frame(&frame.to_string())?;
        }
        decoder.frame("[DONE]")?;
        decoder.finish()
    }

    fn choice(delta: Value, finish: Value) -> Value {
        json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]})
    }

    #[test]
    fn several_calls_arrive_together_or_interleaved() {
        let part = |index: u64, id: &str, name: &str, arguments: &str| json!({"index":index,"id":id,"type":"function","function":{"name":name,"arguments":arguments}});
        let (list, read) = (
            part(0, "a", "tool_2", "{\"value\":"),
            part(1, "b", "tool_1", ""),
        );
        for start in [
            vec![choice(
                json!({"role":"assistant","tool_calls":[list, read]}),
                json!(null),
            )],
            vec![
                choice(json!({"role":"assistant","tool_calls":[list]}), json!(null)),
                choice(json!({"role":null,"tool_calls":[read]}), json!("")),
            ],
        ] {
            let mut frames = start;
            // A repeated ID or name is not a second part of it.
            frames.push(choice(json!({"tool_calls":[part(1, "b", "tool_1", "{}"), {"index":0,"function":{"arguments":"7}"}}]}), json!(null)));
            frames.push(choice(json!({}), json!("tool_calls")));
            let calls = decode(&frames).unwrap().answer.calls;
            let calls: Vec<_> = calls
                .iter()
                .map(|call| (&*call.id, &*call.name, &*call.arguments))
                .collect();
            assert_eq!(
                calls,
                [("a", "tool_2", "{\"value\":7}"), ("b", "tool_1", "{}")]
            );
        }
    }

    #[test]
    fn variants_of_compatible_providers_are_accepted() {
        let call = |id: &str| json!({"id":id,"function":{"name":"tool_0","arguments":{"value":1}}});
        let mut end = choice(json!({"content":""}), json!("stop"));
        end["usage"] = json!({"prompt_tokens":3});
        let completed = decode(&[
            choice(json!({"reasoning_content":"first "}), json!(null)),
            choice(json!({"reasoning_content":"think"}), json!(null)),
            choice(json!({"tool_calls":[call("a"), call("b")]}), json!(null)),
            end,
            json!({"choices":[],"cost":"0"}),
        ])
        .unwrap();
        assert_eq!(completed.answer.calls.len(), 2);
        assert_eq!(completed.answer.calls[1].arguments, r#"{"value":1}"#);
        assert_eq!(completed.answer.reasoning_text, "first think");
        assert_eq!(completed.status.usage.unwrap().input_tokens, Some(3));
    }

    #[test]
    fn unusable_answers_say_why() {
        for (frame, shown) in [
            (choice(json!({}), json!("length")), "output limit"),
            (choice(json!({}), json!("content_filter")), "content filter"),
            (choice(json!({}), json!("odd_reason")), "(odd_reason)"),
            (choice(json!({"content":[1]}), json!(null)), "(content)"),
            (
                choice(json!({"content":"cut"}), json!(null)),
                "(no finish reason)",
            ),
            (
                json!({"error":{"code":"odd_code","message":"secret"}}),
                "The provider ended the answer (error, odd_code).",
            ),
        ] {
            let error = decode(&[frame]).err().unwrap();
            let message = ModelProblem::from_error(&error).unwrap().message();
            assert!(message.contains(shown), "{message}");
        }
    }

    #[test]
    fn rejects_truncation_overflow_and_unexpected_terminal() {
        let mut decoder = Decoder::new(4096);
        decoder.feed(FIRST.as_bytes(), |_| Ok(())).unwrap();
        assert!(decoder.finish().is_err());
        assert!(Decoder::new(2).feed(FIRST.as_bytes(), |_| Ok(())).is_err());
        assert!(
            Decoder::new(4096)
                .feed(b"data: [DONE]\n\n", |_| Ok(()))
                .is_err()
        );
    }

    fn ask(
        endpoint: String,
        headers: &'static [&'static str],
        protocol: crate::Wire,
    ) -> ModelStream {
        let headers = || headers.iter().map(|header| header.to_string().into());
        let call = Call {
            endpoint,
            request: Box::new(move || Ok((headers().collect(), b"{}".to_vec()))),
            mark_reasoning: Default::default(),
            limits: Limits {
                timeout: Some(std::time::Duration::from_secs(5)),
                ..Default::default()
            },
            protocol,
        };
        start(call, Default::default(), None).unwrap()
    }

    #[test]
    fn http_delivers_delta_before_server_finishes_and_uses_explicit_key() {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            net::TcpListener,
            time::Duration,
        };

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (release, wait) = sync_channel(0);
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut length = None;
            let mut authorized = false;
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        length = Some(value.trim().parse::<usize>().unwrap());
                    }
                    if name.eq_ignore_ascii_case("authorization") {
                        authorized = value.trim() == "Bearer fixture-key";
                    }
                }
            }
            assert!(authorized);
            let mut body = vec![0; length.unwrap()];
            reader.read_exact(&mut body).unwrap();
            assert_eq!(body, b"{}");
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{FIRST}",
                FIRST.len() + LAST.len()
            )
            .unwrap();
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            socket.write_all(LAST.as_bytes()).unwrap();
        });
        let mut stream = ask(
            format!("http://{address}/v1/chat/completions"),
            &["Authorization: Bearer fixture-key"],
            crate::Wire::Chat(crate::ChatCompletions::default()),
        );
        assert!(matches!(stream.next(), Some(Ok(ModelOutput::Info))));
        assert!(matches!(stream.next(), Some(Ok(ModelOutput::Delta(text))) if text == "hé"));
        release.send(()).unwrap();
        assert!(matches!(stream.next(), Some(Ok(ModelOutput::Status(_)))));
        assert!(matches!(stream.next(), Some(Ok(ModelOutput::Complete))));
        assert!(stream.next().is_none());
        server.join().unwrap();
    }

    #[test]
    fn a_refused_request_is_explained_from_its_error_code() {
        use phenix_agent::model::ModelProblem;
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/responses", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            while !request.ends_with(b"{}") {
                let read = socket.read(&mut chunk).unwrap();
                assert!(read > 0);
                request.extend_from_slice(&chunk[..read]);
            }
            let body =
                r#"{"error":{"code":"unsupported_value","param":"input","message":"secret"}}"#;
            write!(
                socket,
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let mut stream = ask(endpoint, &[], crate::Wire::Responses { plan: true });
        assert!(matches!(stream.next(), Some(Ok(ModelOutput::Info))));
        let error = stream.next().unwrap().err().unwrap();
        server.join().unwrap();
        assert_eq!(
            ModelProblem::from_error(&error).unwrap().message(),
            "The provider refused the request (HTTP 400, unsupported_value, input)."
        );
    }
}
