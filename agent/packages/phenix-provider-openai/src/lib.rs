//! OpenAI API keys and ChatGPT accounts have separate catalogs and protocols.
//! Uses the same ordinary Model contribution as mock providers. Model catalog
//! observations require explicit provider and credential selection; no fallback.

use phenix_agent::{
    ModelInput,
    model::{Model, ModelBackend, ModelOutput, ModelProfile, ModelStream},
};
use phenix_graph::Failure;
use phenix_plugin::{PluginInstance, Registrar};
use phenix_provider::{
    Authorization, Limits, ModelBuild, ModelDiscovery, ModelProtocol, ProtocolFactory,
};
use phenix_provider_json::{Carried, Codecs};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use uuid::Uuid;

mod catalog;
mod chatgpt;
mod problem;
mod responses;
mod stream;
mod tools;

pub use catalog::OpenAiCatalog;

#[cfg(test)]
mod roundtrip;

/// Chat Completions protocol adapter; provider identity and request
/// authorization are supplied by the selected provider declaration.
#[derive(Clone)]
pub struct ChatCompletions {
    route: Cow<'static, str>,
    catalog: Option<Cow<'static, str>>,
    send_parallel_tool_calls: bool,
}

impl Default for ChatCompletions {
    fn default() -> Self {
        Self::with_routes("chat/completions", Some("models".into()))
    }
}

impl ChatCompletions {
    pub fn with_routes(
        route: impl Into<Cow<'static, str>>,
        catalog: Option<Cow<'static, str>>,
    ) -> Self {
        Self {
            route: route.into(),
            catalog,
            send_parallel_tool_calls: true,
        }
    }

    /// Some compatible endpoints reject even `parallel_tool_calls: false`.
    /// Omit the field for those declarations. Models can request several tools
    /// at once either way; they run one after the other.
    pub fn without_parallel_tool_calls_parameter(mut self) -> Self {
        self.send_parallel_tool_calls = false;
        self
    }
}

impl ModelProtocol for ChatCompletions {
    fn id(&self) -> &str {
        CHAT_COMPLETIONS
    }

    fn default_discovery(&self) -> Option<Arc<dyn ModelDiscovery>> {
        self.catalog.clone().map(|route| {
            Arc::new(OpenAiCatalog::new(route, CHAT_COMPLETIONS)) as Arc<dyn ModelDiscovery>
        })
    }

    fn model(&self, build: ModelBuild) -> Result<Model, Failure> {
        model(build, &self.route, Wire::Chat(self.clone()))
    }
}

/// The Responses API of ChatGPT accounts, or of any provider that names its
/// routes.
struct Responses(Option<Routes>);

struct Routes {
    inference: String,
    catalog: Option<String>,
}

impl ModelProtocol for Responses {
    fn id(&self) -> &str {
        RESPONSES
    }

    fn default_discovery(&self) -> Option<Arc<dyn ModelDiscovery>> {
        let Some(routes) = &self.0 else {
            return Some(Arc::new(catalog::AccountCatalog::Plan));
        };
        let route = routes.catalog.clone()?;
        Some(Arc::new(OpenAiCatalog::new(route, RESPONSES)))
    }

    fn model(&self, build: ModelBuild) -> Result<Model, Failure> {
        if let Some(routes) = &self.0 {
            return model(build, &routes.inference, Wire::Responses { plan: false });
        }
        if build.limits.completion_tokens.is_some() {
            return Err(fail("ChatGPT cannot enforce a completion token limit"));
        }
        model(build, "responses", Wire::Responses { plan: true })
    }
}

const CHAT_COMPLETIONS: &str = "chat-completions";
const RESPONSES: &str = "responses";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatOptions {
    route: String,
    /// Model catalog in the OpenAI format, if the provider has one.
    catalog: Option<String>,
    /// See [`ChatCompletions::without_parallel_tool_calls_parameter`].
    #[serde(default = "enabled")]
    parallel_tool_calls_parameter: bool,
}

fn enabled() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResponsesOptions {
    /// Without a route this is the variant of ChatGPT accounts.
    route: Option<String>,
    catalog: Option<String>,
}

fn options<T: DeserializeOwned>(protocol: &str, options: &Value) -> Result<T, Failure> {
    T::deserialize(options).map_err(|error| fail(format!("{protocol} options: {error}")))
}

/// Plugin offering `chat-completions` and `responses` to any provider.
pub struct Protocols;

pub fn protocols() -> Result<Protocols, Failure> {
    Ok(Protocols)
}

impl PluginInstance for Protocols {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), phenix_plugin::Failure> {
        registrar.add(ProtocolFactory::new(CHAT_COMPLETIONS, |value| {
            let chat: ChatOptions = options(CHAT_COMPLETIONS, value)?;
            let protocol = ChatCompletions::with_routes(chat.route, chat.catalog.map(Cow::from));
            Ok(if chat.parallel_tool_calls_parameter {
                protocol
            } else {
                protocol.without_parallel_tool_calls_parameter()
            })
        }))?;
        registrar.add(ProtocolFactory::new(RESPONSES, |value| {
            let ResponsesOptions { route, catalog } = options(RESPONSES, value)?;
            match (route, catalog) {
                (None, Some(_)) => Err(fail("responses options: `catalog` needs a `route`")),
                (None, None) => Ok(Responses(None)),
                (Some(inference), catalog) => Ok(Responses(Some(Routes { inference, catalog }))),
            }
        }))
    }
}

/// Each connection has exactly one model protocol. A ChatGPT session can
/// never fall back to API-key billing or Chat Completions.
pub fn definition() -> Result<phenix_provider::ProviderDefinition, Failure> {
    use phenix_provider::{
        ApiKey, ConnectionDefinition, Endpoint, ProtocolDefinition, ProviderDefinition,
        sign_in::SignIn,
    };
    let endpoint = Endpoint::new("https://api.openai.com/v1")?;
    let api = ConnectionDefinition::new(
        "api",
        endpoint.clone(),
        ApiKey::bearer(),
        vec![ProtocolDefinition::named(
            CHAT_COMPLETIONS,
            json!({ "route": "chat/completions", "catalog": "models" }),
        )?],
    )?
    .with_label("OpenAI API")
    .with_verifier(catalog::AccountCatalog::Api);
    let plan = ConnectionDefinition::new(
        "chatgpt",
        endpoint,
        ApiKey::bearer(),
        vec![ProtocolDefinition::named(RESPONSES, json!({}))?],
    )?
    .with_label("ChatGPT plan")
    .with_sign_in(SignIn::for_session(
        chatgpt::METHOD,
        "Sign in with ChatGPT",
        |slot, account| Arc::new(chatgpt::Account::new(slot, account.as_uuid())),
    ))
    .with_verifier(catalog::AccountCatalog::Plan);
    ProviderDefinition::new("openai", vec![api, plan])
}

#[derive(Clone)]
enum Wire {
    Chat(ChatCompletions),
    Responses { plan: bool },
}

fn model(build: ModelBuild, route: &str, protocol: Wire) -> Result<Model, Failure> {
    let ModelBuild {
        provider,
        model,
        effort,
        conversation,
        authority,
        codecs,
        limits,
    } = build;
    let target = authority.target(route)?;
    if model.trim().is_empty()
        || limits.request_bytes == Some(0)
        || limits.response_bytes == Some(0)
        || limits.completion_tokens == Some(0)
        || limits.timeout.is_some_and(|timeout| timeout.is_zero())
    {
        return Err(fail("invalid OpenAI model configuration"));
    }
    let mark_reasoning = Arc::new(AtomicBool::new(false));
    let carried = Carried::default();
    Ok(Model::new(
        format!("{provider}-model"),
        // Adapter capabilities do not prove capabilities of the selected
        // remote model. Advertise only capabilities backed by model evidence.
        ModelProfile::new(provider, model),
        move || Backend {
            protocol: protocol.clone(),
            endpoint: target.url().into(),
            authorize: {
                let target = target.clone();
                Arc::new(move || target.authorize())
            },
            limits,
            effort: effort.clone(),
            codecs: codecs.clone(),
            mark_reasoning: mark_reasoning.clone(),
            conversation,
            carried: carried.clone(),
            turn: None,
        },
    ))
}

type Authorize = Arc<dyn Fn() -> Result<Authorization, Failure> + Send + Sync>;

struct Backend {
    protocol: Wire,
    endpoint: String,
    authorize: Authorize,
    limits: Limits,
    effort: Option<String>,
    codecs: Codecs,
    /// Learned from a refusal, so that later turns avoid it.
    mark_reasoning: Arc<AtomicBool>,
    conversation: Uuid,
    /// The previous turn of this conversation, as it was sent.
    carried: Carried<stream::SharedTurn>,
    turn: Option<stream::SharedTurn>,
}

impl ModelBackend for Backend {
    fn respond(
        &mut self,
        input: ModelInput,
        profile: &ModelProfile,
        cancellation: Option<phenix_graph::process::Cancellation>,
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
                    None => Arc::new(Mutex::new(tools::Turn::new(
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
                    .ok_or_else(|| fail("tool feedback without OpenAI turn"))?;
                if let Some(next) = stream::lock(turn).feedback(&result, &self.codecs)? {
                    return Ok(Box::new(std::iter::once(Ok(ModelOutput::Tool(next)))));
                }
            }
        }
        let turn = self.turn.as_ref().expect("active turn").clone();
        let request = {
            let (turn, protocol) = (turn.clone(), self.protocol.clone());
            let (model, limits) = (profile.model.clone(), self.limits);
            let effort = self.effort.clone();
            let conversation = self.conversation;
            let (authorize, mark) = (self.authorize.clone(), self.mark_reasoning.clone());
            move || {
                let turn = stream::lock(&turn);
                let effort = effort.as_deref();
                let body = match &protocol {
                    Wire::Chat(chat) => {
                        chat.request(&model, effort, &turn, limits, mark.load(Ordering::Relaxed))?
                    }
                    Wire::Responses { plan } => {
                        let plan = plan.then_some(conversation);
                        responses::request(&model, effort, &turn, limits, plan)?
                    }
                };
                drop(turn);
                let headers = authorize()
                    .map_err(|error| match protocol {
                        // A plan token is renewed here, so this can fail at any turn.
                        Wire::Responses { plan: true } => problem::NO_TOKEN.into(),
                        _ => error,
                    })?
                    .into_headers();
                Ok((headers, body))
            }
        };
        let call = stream::Call {
            endpoint: self.endpoint.clone(),
            request: Box::new(request),
            mark_reasoning: self.mark_reasoning.clone(),
            limits: self.limits,
            protocol: self.protocol.clone(),
        };
        stream::start(call, turn, cancellation)
    }
}

impl ChatCompletions {
    /// `mark_reasoning` says where earlier reasoning is missing: Phenix keeps
    /// it only within a turn.
    fn request(
        &self,
        model: &str,
        effort: Option<&str>,
        turn: &tools::Turn,
        limits: Limits,
        mark_reasoning: bool,
    ) -> Result<Vec<u8>, Failure> {
        let mut messages = turn.messages.clone();
        if mark_reasoning {
            for message in &mut messages {
                if message["role"] == "assistant" && message[tools::REASONING].is_null() {
                    message[tools::REASONING] = "(not stored)".into();
                }
            }
        }
        let mut body = json!({
            "model": model,
            "messages": messages,
            "stream": true,
            "stream_options": {"include_usage": true},
            "n": 1,
        });
        if let Some(level) = effort {
            body["reasoning_effort"] = json!(level);
        }
        if let Some(tokens) = limits.completion_tokens {
            body["max_completion_tokens"] = json!(tokens);
        }
        let declarations = turn.declarations();
        if !declarations.is_empty() {
            body["tools"] = json!(declarations);
            if self.send_parallel_tool_calls {
                body["parallel_tool_calls"] = json!(false);
            }
        }
        let bytes =
            serde_json::to_vec(&body).map_err(|_| fail("OpenAI request serialization failed"))?;
        if limits.request_bytes.is_some_and(|max| bytes.len() > max) {
            return Err(fail("OpenAI request exceeds byte limit"));
        }
        Ok(bytes)
    }
}

fn fail(message: impl Into<String>) -> Failure {
    Failure::application_message(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_agent::conversation::TurnRecord;

    #[test]
    fn request_replays_text_history_and_rejects_oversized_input() {
        let context = phenix_agent::model::context::ModelContext {
            history: vec![TurnRecord {
                prompt: "first".into(),
                images: Vec::new(),
                assistant: "answer".into(),
                tools: Vec::new(),
            }],
            ..Default::default()
        };
        let turn = tools::Turn::new("second", &[], &context, &Codecs::new()).unwrap();
        let protocol = ChatCompletions::default();
        let bytes = protocol
            .request("example", None, &turn, Limits::default(), false)
            .unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(body.get("max_completion_tokens").is_none());
        let capped = protocol
            .request(
                "example",
                Some("high"),
                &turn,
                Limits {
                    completion_tokens: Some(17),
                    ..Default::default()
                },
                false,
            )
            .unwrap();
        let capped: Value = serde_json::from_slice(&capped).unwrap();
        assert_eq!(capped["max_completion_tokens"], 17);
        assert_eq!(capped["reasoning_effort"], "high");
        assert!(body.get("reasoning_effort").is_none());
        assert_eq!(body["model"], "example");
        assert_eq!(body["messages"][0]["content"], "first");
        assert_eq!(body["messages"][1]["content"], "answer");
        assert_eq!(body["messages"][2]["content"], "second");
        assert_eq!(body["stream"], true);
        assert_eq!(body["stream_options"]["include_usage"], true);
        assert!(
            protocol
                .request(
                    "example",
                    None,
                    &turn,
                    Limits {
                        request_bytes: Some(1),
                        ..Default::default()
                    },
                    false,
                )
                .is_err()
        );
    }

    #[test]
    fn images_become_data_urls_in_both_protocols() {
        use phenix_agent::PromptImage;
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
        let turn = tools::Turn::new("", &[image], &context, &Codecs::new()).unwrap();
        let url = "data:image/png;base64,AQID";
        let chat = ChatCompletions::default()
            .request("example", None, &turn, Limits::default(), false)
            .unwrap();
        let chat: Value = serde_json::from_slice(&chat).unwrap();
        let part = json!({"type": "image_url", "image_url": {"url": url}});
        let text = json!({"type": "text", "text": "look"});
        assert_eq!(chat["messages"][0]["content"], json!([text, part]));
        assert_eq!(chat["messages"][2]["content"], json!([part]));
        let plan = responses::request(
            "example",
            Some("high"),
            &turn,
            Limits::default(),
            Some(Uuid::nil()),
        )
        .unwrap();
        let plan: Value = serde_json::from_slice(&plan).unwrap();
        let part = json!({"type": "input_image", "image_url": url});
        let text = json!({"type": "input_text", "text": "look"});
        assert_eq!(plan["input"][0]["content"], json!([text, part]));
        assert_eq!(plan["input"][2]["content"], json!([part]));
        assert_eq!(plan["reasoning"], json!({"effort": "high"}));
        assert_eq!(plan["prompt_cache_key"], Uuid::nil().simple().to_string());
        // Other providers may refuse a field that they do not know.
        let other = responses::request("example", None, &turn, Limits::default(), None).unwrap();
        let other: Value = serde_json::from_slice(&other).unwrap();
        assert!(other.get("prompt_cache_key").is_none());
    }
}
