//! Tools with JSON arguments and results, and what several plugins share.
use phenix_agent::tools::Tool;
use phenix_graph::{ContractValue, ResourceGrant, ValidatedResourceSet};
use phenix_kernel::CallbackError;
use phenix_provider_json::{Codec, with_codecs};
use phenix_sessions::{ModelInfo, Parts, Service};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const ACTION: &str = "session-action";

type Run<A> = Box<dyn Fn(A, &dyn Fn() -> bool) -> Result<Value, String> + Send + Sync>;

/// Bound to one session, so it is a grant and not part of the tool.
struct Action<A>(Run<A>);

/// One argument: name, JSON schema and whether the model must give it. Every
/// field of the argument type has a default, so that a missing one becomes an
/// answer to the model instead of a failed turn.
pub type Argument<'a> = (&'a str, Value, bool);

pub fn text(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

pub fn texts(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": description})
}

/// Offer a tool in the session being composed. `run` also gets a check for
/// cancellation.
pub fn offer<A: ContractValue + Serialize + DeserializeOwned>(
    mut parts: Parts,
    name: &'static str,
    description: &str,
    arguments: &[Argument],
    run: impl Fn(A, &dyn Fn() -> bool) -> Result<Value, String> + Send + Sync + 'static,
) -> Result<Parts, CallbackError> {
    let tool =
        Tool::with_resource_context(name, ACTION, |action: &Action<A>, context, arguments: A| {
            (action.0)(arguments, &|| context.is_cancelled()).map(|value| match value {
                Value::String(text) => text,
                value => value.to_string(),
            })
        })
        .description(description);
    let properties: Map<_, _> = arguments
        .iter()
        .map(|(name, schema, _)| ((*name).to_owned(), schema.clone()))
        .collect();
    let required: Vec<_> = arguments.iter().filter(|a| a.2).map(|a| a.0).collect();
    let codec = Codec::serde::<A>(json!({
        "type": "object", "properties": properties, "required": required,
        "additionalProperties": false,
    }));
    let grant = ResourceGrant::new(ACTION, Action::<A>(Box::new(run)));
    let resources = ValidatedResourceSet::try_new(vec![grant])?;
    parts.tools = parts.tools.with_plugin(
        format!("phenix-orchestrator.{name}"),
        with_codecs(tool, [codec]),
        BTreeMap::from([(name.to_owned(), resources)]),
    );
    Ok(parts)
}

/// Names are shown to the user and used by the model to address a session.
pub fn valid_name(name: &str) -> Result<(), String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
    if name.is_empty() || name.len() > 40 || !name.chars().all(allowed) {
        return Err("a name has 1 to 40 letters, digits, - or _".into());
    }
    Ok(())
}

/// The model with this ID, or the only one whose ID or label contains the text.
pub fn pick_model(service: &Service, wanted: &str) -> Result<ModelInfo, String> {
    let models = service.models()?;
    if let Some(model) = models.iter().find(|model| model.id == wanted) {
        return Ok(model.clone());
    }
    let found = matching(models, wanted);
    match found.as_slice() {
        [model] => Ok(model.clone()),
        [] => Err(format!("no model matches {wanted:?}")),
        several => {
            let ids: Vec<_> = several.iter().take(20).map(|m| m.id.as_str()).collect();
            Err(format!(
                "{} models match {wanted:?}, for example: {}",
                several.len(),
                ids.join(", ")
            ))
        }
    }
}

/// Check a level of effort that a model asked for. Empty: the default.
pub fn pick_effort(model: Option<&ModelInfo>, wanted: &str) -> Result<Option<String>, String> {
    let Some(model) = model.filter(|_| !wanted.is_empty()) else {
        // The host knows the levels of the parent's model.
        return Ok((!wanted.is_empty()).then(|| wanted.to_owned()));
    };
    if model.efforts.iter().any(|level| level == wanted) {
        return Ok(Some(wanted.into()));
    }
    Err(if model.efforts.is_empty() {
        format!("{} has no levels of effort to choose from", model.id)
    } else {
        format!(
            "the effort of {} is one of {}",
            model.id,
            model.efforts.join(", ")
        )
    })
}

pub fn matching(models: Vec<ModelInfo>, wanted: &str) -> Vec<ModelInfo> {
    let wanted = wanted.to_lowercase();
    let contains = |text: &str| text.to_lowercase().contains(&wanted);
    models
        .into_iter()
        .filter(|model| contains(&model.id) || contains(&model.label))
        .collect()
}

/// Keep the start of a long text.
pub fn shorten(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let end = text.floor_char_boundary(limit);
    format!("{}\n[{} bytes left out]", &text[..end], text.len() - end)
}
