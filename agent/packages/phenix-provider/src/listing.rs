//! One reader for the model lists that providers publish. Their shapes differ
//! little, so a provider only says where its list is.
use crate::ModelListing;
use phenix_graph::Failure;
use serde_json::Value;

/// Kinds that hold a conversation. Lists also name models for embeddings,
/// pictures or speech.
const CHAT: [&str; 6] = ["chat", "model", "base", "fine-tuned", "language", "code"];

/// The models of a list that can chat over `protocol`, in the list's order.
///
/// Reads `{"data": [...]}` and a bare list. Everything except `id` is optional:
/// - OpenAI: <https://platform.openai.com/docs/api-reference/models/list>
/// - Anthropic: <https://platform.claude.com/docs/en/api/models/list>
/// - OpenRouter: <https://openrouter.ai/docs/api/api-reference/models/get-models>
/// - OpenCode, which also names each model's protocols:
///   <https://opencode.ai/docs/console/api/models>
/// - Mistral: <https://docs.mistral.ai/api/endpoint/models>
pub fn parse_models(body: &[u8], protocol: &str) -> Result<Vec<ModelListing>, Failure> {
    let invalid = || Failure::application_message("invalid model catalog response");
    let value: Value = serde_json::from_slice(body).map_err(|_| invalid())?;
    let entries = value["data"]
        .as_array()
        .or_else(|| value.as_array())
        .ok_or_else(invalid)?;
    let mut models: Vec<ModelListing> = Vec::new();
    for entry in entries {
        let id = entry["id"]
            .as_str()
            .filter(|id| !id.is_empty() && !id.chars().any(|c| c.is_control() || c.is_whitespace()))
            .ok_or_else(invalid)?;
        if !usable(entry, protocol) {
            continue;
        }
        if models.iter().any(|model| model.id == id) {
            return Err(invalid());
        }
        let label = ["display_name", "name"]
            .into_iter()
            .find_map(|key| entry[key].as_str())
            .filter(|name| !name.trim().is_empty() && !name.chars().any(char::is_control));
        models.push(ModelListing {
            id: id.to_owned(),
            label: label.map(str::to_owned),
            images: images(entry),
            efforts: efforts(entry),
        });
    }
    Ok(models)
}

fn usable(entry: &Value, protocol: &str) -> bool {
    let speaks = match (&entry["recommended_api"], &entry["api"]) {
        // A model can speak several protocols. Offer it once.
        (Value::String(recommended), _) => recommended == protocol,
        (_, Value::Object(protocols)) => protocols.contains_key(protocol),
        _ => true,
    };
    speaks
        && entry["type"]
            .as_str()
            .is_none_or(|kind| CHAT.contains(&kind))
        && entry["capabilities"]["completion_chat"] != false
        && entry["lifecycle"] != "retired"
}

fn images(entry: &Value) -> Option<bool> {
    let capabilities = &entry["capabilities"];
    [
        &capabilities["image_input"]["supported"],
        &capabilities["vision"],
    ]
    .into_iter()
    .find_map(Value::as_bool)
    .or_else(|| {
        [
            &entry["modalities"]["input"],
            &entry["architecture"]["input_modalities"],
        ]
        .into_iter()
        .find_map(Value::as_array)
        .map(|inputs| inputs.iter().any(is_image))
    })
}

/// The levels of effort that a request may name, from low to high.
fn efforts(entry: &Value) -> Vec<String> {
    let texts = |levels: &Value| -> Option<Vec<String>> {
        let levels = levels.as_array()?.iter();
        Some(levels.filter_map(Value::as_str).map(Into::into).collect())
    };
    let capabilities = &entry["capabilities"];
    // OpenCode: a list.
    if let Some(levels) = texts(&capabilities["reasoning"]["effort"]) {
        return levels;
    }
    // Anthropic: one entry for each level.
    if capabilities["effort"]["supported"] == true {
        return ["low", "medium", "high", "xhigh", "max"]
            .into_iter()
            .filter(|level| capabilities["effort"][level]["supported"] == true)
            .map(Into::into)
            .collect();
    }
    // OpenRouter: a list from high to low, or null if every level works.
    // <https://openrouter.ai/docs/guides/best-practices/reasoning-tokens>
    let reasoning = &entry["reasoning"];
    let mut levels = match reasoning.get("supported_efforts") {
        None => Vec::new(),
        Some(Value::Null) => ["max", "xhigh", "high", "medium", "low", "minimal", "none"]
            .map(Into::into)
            .into(),
        Some(levels) => texts(levels).unwrap_or_default(),
    };
    if reasoning["mandatory"] == true {
        levels.retain(|level| level != "none");
    }
    levels.reverse();
    levels
}

/// A general type, or a media type such as `image/png`.
fn is_image(input: &Value) -> bool {
    input
        .as_str()
        .is_some_and(|input| input.split('/').next() == Some("image"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shown(list: Value, protocol: &str) -> Vec<(String, Option<String>, Option<bool>)> {
        parse_models(list.to_string().as_bytes(), protocol)
            .unwrap()
            .into_iter()
            .map(|model| (model.id, model.label, model.images))
            .collect()
    }

    fn ids(list: Value, protocol: &str) -> Vec<String> {
        shown(list, protocol)
            .into_iter()
            .map(|model| model.0)
            .collect()
    }

    #[test]
    fn known_shapes_name_models_and_their_inputs() {
        let models = shown(
            json!({"data": [
                {"id": "z", "extra": 1},
                {"id": "a", "name": "A", "type": "chat", "modalities": {"input": ["text", "image/png"]}},
                {"id": "b", "name": " ", "architecture": {"input_modalities": ["text"]}},
                {"id": "c", "type": "model", "display_name": "C",
                    "capabilities": {"image_input": {"supported": true}}},
                {"id": "d", "type": "base", "name": "D",
                    "capabilities": {"completion_chat": true, "vision": false}},
            ]}),
            "any",
        );
        let row =
            |id: &str, label: Option<&str>, images| (id.into(), label.map(Into::into), images);
        assert_eq!(
            models,
            [
                row("z", None, None),
                row("a", Some("A"), Some(true)),
                row("b", None, Some(false)),
                row("c", Some("C"), Some(true)),
                row("d", Some("D"), Some(false)),
            ]
        );
        assert_eq!(
            ids(json!([{"id": "bare", "type": "chat"}]), "any"),
            ["bare"]
        );
        assert!(ids(json!({"data": []}), "any").is_empty());
    }

    #[test]
    fn levels_of_effort_come_from_the_list() {
        let yes = json!({"supported": true});
        let list = json!({"data": [
            {"id": "opencode", "capabilities": {"reasoning": {"effort": ["low", "max"]}}},
            {"id": "anthropic", "capabilities": {"effort": {
                "supported": true, "low": yes, "high": yes, "max": {"supported": false}, "xhigh": null}}},
            {"id": "old", "capabilities": {"effort": {"supported": false, "low": yes}}},
            {"id": "openrouter", "reasoning": {"supported_efforts": ["high", "low", "none"], "mandatory": true}},
            {"id": "any", "reasoning": {"supported_efforts": null, "mandatory": false}},
            {"id": "fixed", "reasoning": {"mandatory": false}},
            {"id": "silent"},
        ]});
        let found: Vec<_> = parse_models(list.to_string().as_bytes(), "any")
            .unwrap()
            .into_iter()
            .map(|model| model.efforts.join(" "))
            .collect();
        assert_eq!(
            found,
            [
                "low max",
                "low high",
                "",
                "low high",
                "none minimal low medium high xhigh max",
                "",
                "",
            ]
        );
    }

    #[test]
    fn models_that_cannot_chat_are_left_out() {
        let list = json!({"data": [
            {"id": "embedding", "type": "embedding"},
            {"id": "gone", "lifecycle": "retired"},
            {"id": "ocr", "type": "base", "capabilities": {"completion_chat": false}},
            {"id": "old", "lifecycle": "deprecated"},
        ]});
        assert_eq!(ids(list, "any"), ["old"]);
    }

    #[test]
    fn each_model_is_offered_over_one_protocol_that_it_speaks() {
        let list = json!({"data": [
            {"id": "both", "api": {"chat-completions": {}, "messages": {}},
                "recommended_api": "chat-completions"},
            {"id": "claude", "api": {"messages": {}}, "recommended_api": "messages"},
            {"id": "unranked", "api": {"messages": {}}},
            {"id": "other", "api": {"interactions": {}}, "recommended_api": "interactions"},
            {"id": "silent"},
        ]});
        assert_eq!(ids(list.clone(), "chat-completions"), ["both", "silent"]);
        assert_eq!(ids(list, "messages"), ["claude", "unranked", "silent"]);
    }

    #[test]
    fn malformed_lists_are_refused() {
        for body in [
            r#"{"data":[{"id":"valid"},{}]}"#,
            r#"{"data":[{"id":"a"},{"id":"a"}]}"#,
            r#"{"data":[{"id":"bad\nname"}]}"#,
            r#"{"error":{"message":"secret"}}"#,
        ] {
            assert!(parse_models(body.as_bytes(), "any").is_err());
        }
    }
}
