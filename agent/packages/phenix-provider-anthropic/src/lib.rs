//! The Claude API with a Console API key. A Claude plan is a different way to
//! pay with its own provider, `claude-code`; neither replaces the other.
//! <https://platform.claude.com/docs/en/api/messages>
use anthropic::types::messages::{
    CacheControlEphemeral, MessageCreateParams, ToolChoice, ToolChoiceAuto,
};
use phenix_agent::{
    ModelInput,
    model::{Model, ModelBackend, ModelOutput, ModelProfile, ModelStream},
};
use phenix_graph::{Failure, process::Cancellation};
use phenix_plugin::{PluginInstance, Registrar};
use phenix_provider::{
    ApiKey, Authorization, ConnectionDefinition, Endpoint, Limits, ModelBuild, ModelDiscovery,
    ModelProtocol, ProtocolDefinition, ProtocolFactory, ProviderDefinition,
};
use phenix_provider_json::{Carried, Codecs};
use serde::Deserialize;
use std::sync::{Arc, Mutex};

mod catalog;
mod problem;
mod stream;
mod turn;

#[cfg(test)]
mod roundtrip;

/// The API version of the SDK's types.
const VERSION_HEADER: &str = "anthropic-version: 2026-10-21";
/// The API requires a limit. Every current model accepts this one, and it
/// leaves room for thinking, which counts towards it.
const COMPLETION_TOKENS: u32 = 64_000;

pub fn definition() -> Result<ProviderDefinition, Failure> {
    let connection = ConnectionDefinition::new(
        "api",
        Endpoint::new("https://api.anthropic.com/v1")?,
        ApiKey::header("x-api-key")?,
        vec![ProtocolDefinition::new(Messages::new(
            "messages",
            Some("models"),
        ))?],
    )?
    .with_label("Anthropic API")
    .with_verifier(catalog::Catalog {
        route: "models".into(),
    });
    ProviderDefinition::new("anthropic", vec![connection])
}

/// Plugin offering `messages` to any provider.
pub struct Protocols;

pub fn protocols() -> Result<Protocols, Failure> {
    Ok(Protocols)
}

impl PluginInstance for Protocols {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), phenix_plugin::Failure> {
        registrar.add(ProtocolFactory::new(MESSAGES, |value| {
            Messages::deserialize(value)
                .map_err(|error| fail(format!("{MESSAGES} options: {error}")))
        }))
    }
}

const MESSAGES: &str = "messages";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Messages {
    route: String,
    /// The provider's model list, if it has one.
    catalog: Option<String>,
}

impl Messages {
    fn new(route: &str, catalog: Option<&str>) -> Self {
        Self {
            route: route.into(),
            catalog: catalog.map(Into::into),
        }
    }
}

impl ModelProtocol for Messages {
    fn id(&self) -> &str {
        MESSAGES
    }

    fn default_discovery(&self) -> Option<Arc<dyn ModelDiscovery>> {
        let route = self.catalog.clone()?;
        Some(Arc::new(catalog::Catalog { route }))
    }

    fn model(&self, build: ModelBuild) -> Result<Model, Failure> {
        let ModelBuild {
            provider,
            model,
            effort,
            authority,
            codecs,
            limits,
            ..
        } = build;
        let target = authority.target(&self.route)?;
        if model.trim().is_empty()
            || limits.request_bytes == Some(0)
            || limits.response_bytes == Some(0)
            || limits.completion_tokens == Some(0)
            || limits.timeout.is_some_and(|timeout| timeout.is_zero())
        {
            return Err(fail("invalid Anthropic model configuration"));
        }
        let carried = Carried::default();
        Ok(Model::new(
            format!("{provider}-model"),
            // Advertise only capabilities backed by evidence for this model.
            ModelProfile::new(provider, model),
            move || Backend {
                endpoint: target.url().into(),
                authorize: {
                    let target = target.clone();
                    Arc::new(move || target.authorize())
                },
                limits,
                effort: effort.clone(),
                codecs: codecs.clone(),
                carried: carried.clone(),
                turn: None,
            },
        ))
    }
}

type Authorize = Arc<dyn Fn() -> Result<Authorization, Failure> + Send + Sync>;

struct Backend {
    endpoint: String,
    authorize: Authorize,
    limits: Limits,
    effort: Option<String>,
    codecs: Codecs,
    /// The previous turn of this conversation, as it was sent.
    carried: Carried<stream::SharedTurn>,
    turn: Option<stream::SharedTurn>,
}

impl ModelBackend for Backend {
    fn respond(
        &mut self,
        input: ModelInput,
        profile: &ModelProfile,
        cancellation: Option<Cancellation>,
    ) -> Result<ModelStream, Failure> {
        match input {
            ModelInput::Prompt(prompt) => {
                let previous = self.carried.take(&prompt).filter(|turn| {
                    // A request that failed left the turn unfinished.
                    stream::lock(turn).finished
                });
                let turn = match previous {
                    Some(turn) => {
                        stream::lock(&turn).follow(&prompt, &self.codecs)?;
                        turn
                    }
                    None => Arc::new(Mutex::new(turn::Turn::new(
                        &prompt.text,
                        &prompt.images,
                        &prompt.context,
                        &self.codecs,
                    )?)),
                };
                self.carried.keep(prompt, turn.clone());
                self.turn = Some(turn);
            }
            ModelInput::ToolResult(result) => {
                let turn = self
                    .turn
                    .as_ref()
                    .ok_or_else(|| fail("tool feedback without Anthropic turn"))?;
                if let Some(next) = stream::lock(turn).feedback(&result, &self.codecs)? {
                    return Ok(Box::new(std::iter::once(Ok(ModelOutput::Tool(next)))));
                }
            }
        }
        let turn = self.turn.as_ref().expect("active turn").clone();
        let request = {
            let (turn, authorize) = (turn.clone(), self.authorize.clone());
            let (model, limits) = (profile.model.clone(), self.limits);
            let effort = self.effort.clone();
            move || {
                let body = request(&model, effort.as_deref(), &stream::lock(&turn), limits)?;
                let mut headers = authorize()?.into_headers();
                headers.push(VERSION_HEADER.to_owned().into());
                Ok((headers, body))
            }
        };
        stream::start(
            self.endpoint.clone(),
            request,
            self.limits,
            turn,
            cancellation,
        )
    }
}

/// Thinking keeps each model's default, and so does effort unless one was
/// chosen, because models reject settings that they do not support.
fn request(
    model: &str,
    effort: Option<&str>,
    turn: &turn::Turn,
    limits: Limits,
) -> Result<Vec<u8>, Failure> {
    let tokens = limits.completion_tokens.unwrap_or(COMPLETION_TOKENS);
    let mut params = MessageCreateParams::new(model, turn.messages.clone(), tokens.into())
        // Each request repeats the conversation. Cached input costs less.
        .cache_control(CacheControlEphemeral::new());
    if !turn.instructions.is_empty() {
        params = params.system(turn.instructions.clone());
    }
    let tools = turn.declarations()?;
    if !tools.is_empty() {
        params = params.tools(tools).tool_choice(ToolChoice::Auto(
            ToolChoiceAuto::new().disable_parallel_tool_use(true),
        ));
    }
    let mut body = serde_json::to_value(&params)
        .map_err(|error| Failure::external("Anthropic request serialization failed", error))?;
    // The SDK's streaming method sets this field, so its parameters lack it.
    body["stream"] = true.into();
    if let Some(level) = effort {
        body["output_config"]["effort"] = level.into();
    }
    let body = body.to_string().into_bytes();
    if limits.request_bytes.is_some_and(|max| body.len() > max) {
        return Err(fail("Anthropic request exceeds byte limit"));
    }
    Ok(body)
}

fn fail(message: impl Into<String>) -> Failure {
    Failure::application_message(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_matches_the_sdk_types() {
        assert_eq!(
            VERSION_HEADER,
            format!("anthropic-version: {}", anthropic::Client::API_VERSION)
        );
    }

    #[test]
    fn images_follow_the_text_of_their_prompt() {
        use phenix_agent::{PromptImage, conversation::TurnRecord};
        let image = PromptImage::new("image/png", vec![1, 2, 3]).unwrap();
        let context = phenix_agent::model::context::ModelContext {
            history: vec![TurnRecord {
                prompt: "look".into(),
                images: vec![image.clone()],
                assistant: "a cat".into(),
                tools: Vec::new(),
            }],
            ..Default::default()
        };
        let turn = turn::Turn::new("", &[image], &context, &Codecs::new()).unwrap();
        let body = request("claude-opus-5-6", None, &turn, Limits::default()).unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let image = serde_json::json!({
            "type": "image",
            "source": {"type": "base64", "media_type": "image/png", "data": "AQID"}
        });
        let text = serde_json::json!({"type": "text", "text": "look"});
        assert_eq!(
            body["messages"][0]["content"],
            serde_json::json!([text, image])
        );
        assert_eq!(body["messages"][2]["content"], serde_json::json!([image]));
    }

    #[test]
    fn limits_apply_to_the_request() {
        let turn = turn::Turn::new("hello", &[], &Default::default(), &Codecs::new()).unwrap();
        let limits = |completion_tokens, request_bytes| Limits {
            completion_tokens,
            request_bytes,
            ..Default::default()
        };
        let body = request(
            "claude-opus-5-6",
            Some("high"),
            &turn,
            limits(Some(17), None),
        )
        .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "model": "claude-opus-5-6",
                "max_tokens": 17,
                "messages": [{"role": "user", "content": "hello"}],
                "cache_control": {"type": "ephemeral"},
                "output_config": {"effort": "high"},
                "stream": true
            })
        );
        assert!(request("claude-opus-5-6", None, &turn, limits(None, Some(1))).is_err());
    }
}
