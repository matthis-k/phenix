//! The tools that a model requests, in the order it requested them. An answer
//! may request several. The agent loop runs one at a time, so the rest wait.
use crate::{Binding, fail};
use phenix_agent::{ToolCall, ToolResult, model::ModelProblem};
use phenix_graph::Failure;
use serde_json::Value;
use std::collections::VecDeque;

/// Consecutive answers whose tool requests are all unusable.
const MAX_UNUSABLE_ANSWERS: u32 = 3;

/// One request as the model wrote it.
pub struct ToolRequest {
    pub id: String,
    pub name: String,
    /// JSON that follows [`Binding::parameters`], if the model wrote valid JSON.
    pub arguments: Option<Value>,
}

/// Nothing ran. The adapter must answer the request `id` with `reason`, so that
/// the model can correct it.
#[derive(Debug, PartialEq, Eq)]
pub struct Rejection {
    pub id: String,
    pub reason: String,
}

/// Requests and results of one turn. Results belong to the last requested call.
#[derive(Default)]
pub struct Calls {
    bindings: Vec<Binding>,
    waiting: VecDeque<(String, ToolCall)>,
    running: Option<(String, ToolCall)>,
    unusable_answers: u32,
}

/// The name of a tool in requests. Native names can repeat across environments
/// and can contain characters that providers reject.
pub fn tool_name(index: usize) -> String {
    format!("tool_{index}")
}

impl Calls {
    pub fn new(bindings: Vec<Binding>) -> Self {
        Self {
            bindings,
            ..Default::default()
        }
    }

    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }

    /// Queue the usable requests of one answer. A model that only sends
    /// unusable ones gets a few chances to correct them.
    pub fn accept(
        &mut self,
        requests: impl IntoIterator<Item = ToolRequest>,
    ) -> Result<Vec<Rejection>, Failure> {
        if self.running.is_some() || !self.waiting.is_empty() {
            return Err(fail("the previous tool calls have no results yet"));
        }
        let mut rejections = Vec::new();
        let mut last = "";
        for request in requests {
            match self.decode(&request) {
                Ok(call) => self.waiting.push_back((request.id, call)),
                Err((code, reason)) => {
                    last = code;
                    rejections.push(Rejection {
                        id: request.id,
                        reason,
                    });
                }
            }
        }
        if !self.waiting.is_empty() {
            self.unusable_answers = 0;
        } else if !rejections.is_empty() {
            self.unusable_answers += 1;
            if self.unusable_answers >= MAX_UNUSABLE_ANSWERS {
                return Err(ModelProblem::detailed(
                    "The model repeatedly requested tools incorrectly. Send again, or choose another model",
                    [last],
                )
                .into());
            }
        }
        Ok(rejections)
    }

    /// The next call to run, if any is left.
    pub fn start_next(&mut self) -> Option<ToolCall> {
        self.running = self.waiting.pop_front();
        self.running.as_ref().map(|(_, call)| call.clone())
    }

    /// Match a result with the call that [`Self::start_next`] returned. Returns
    /// the request ID and the call.
    pub fn finish(&mut self, result: &ToolResult) -> Result<(String, ToolCall), Failure> {
        let running = self
            .running
            .take()
            .ok_or_else(|| fail("tool result without a tool call"))?;
        if result.invocation().call() != &running.1 {
            return Err(fail("tool result for a different tool call"));
        }
        Ok(running)
    }

    /// The error has a code for the user and a sentence for the model.
    fn decode(&self, request: &ToolRequest) -> Result<ToolCall, (&'static str, String)> {
        let binding = self
            .bindings
            .iter()
            .enumerate()
            .find(|(index, _)| tool_name(*index) == request.name)
            .map(|(_, binding)| binding)
            .ok_or_else(|| match self.bindings.len() {
                0 => (
                    "no-tools",
                    "No tools are available. Answer without one.".to_owned(),
                ),
                _ => (
                    "unknown-tool",
                    format!("Unknown tool. Use one of these names: {}.", self.names()),
                ),
            })?;
        request
            .arguments
            .as_ref()
            .ok_or_else(|| {
                (
                    "invalid-json",
                    "the arguments are not valid JSON".to_owned(),
                )
            })
            .and_then(|arguments| {
                binding
                    .call(arguments)
                    .map_err(|error| ("invalid-arguments", error.to_string()))
            })
            .map_err(|(code, error)| {
                let reason = format!(
                    "The tool did not run: {error}. Its arguments must match this JSON schema: {}",
                    binding.parameters()
                );
                (code, reason)
            })
    }

    fn names(&self) -> String {
        let names = self.bindings.iter().enumerate().map(|(index, binding)| {
            let tool = &binding.descriptor().name;
            format!("{} ({}/{tool})", tool_name(index), binding.environment())
        });
        names.collect::<Vec<_>>().join(", ")
    }
}
