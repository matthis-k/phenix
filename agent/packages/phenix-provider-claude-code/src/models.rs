//! The models that Claude Code offers to the account it is signed in to.
//!
//! An alias such as `sonnet` always means the newest version. Claude Code says
//! which one that is now, so Phenix keeps no list of its own.
use crate::{control, fail, valid_model};
use phenix_graph::Failure;
use phenix_provider::{ModelDiscovery, ModelListing, ObservationContext};
use serde_json::{Value, json};
use std::path::PathBuf;

pub(crate) struct Offered(pub PathBuf);

impl ModelDiscovery for Offered {
    fn discover(&self, context: ObservationContext<'_>) -> Result<Vec<String>, Failure> {
        let models = self.listings(context)?;
        Ok(models.into_iter().map(|model| model.id).collect())
    }

    fn listings(&self, context: ObservationContext<'_>) -> Result<Vec<ModelListing>, Failure> {
        let request = json!({"subtype": "initialize"});
        listings(&control::ask(&self.0, request, &context)?)
    }
}

/// `Sonnet 5.6` from `Sonnet 5.6 · Most efficient for simpler tasks`. `None` if
/// the description does not begin with the name and a version.
fn versioned(description: &str, name: &str) -> Option<String> {
    let title = description.split(" · ").next()?.trim();
    let version = title.strip_prefix(name)?.strip_prefix(' ')?;
    let valid = title.len() <= 64
        && version.starts_with(|c: char| c.is_ascii_digit())
        && !title.chars().any(char::is_control);
    valid.then(|| title.to_owned())
}

fn listings(answer: &Value) -> Result<Vec<ModelListing>, Failure> {
    let models = answer["models"]
        .as_array()
        .ok_or_else(|| fail("this Claude Code version does not report its models"))?;
    let mut found: Vec<ModelListing> = Vec::new();
    for model in models {
        let text = |key: &str| model[key].as_str().unwrap_or_default();
        let id = text("value");
        // The default is one of the other models, as Claude Code chooses.
        if id == "default" || !valid_model(id) || found.iter().any(|other| other.id == id) {
            continue;
        }
        let exact = text("resolvedModel");
        let label = versioned(text("description"), text("displayName"))
            .or_else(|| valid_model(exact).then(|| exact.to_owned()));
        found.push(ModelListing {
            id: id.to_owned(),
            label,
            images: None,
        });
    }
    if found.is_empty() {
        return Err(fail("Claude Code reported no models"));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_version_that_an_alias_means_now() {
        let model = |value: &str, exact: &str, name: &str, description: &str| {
            json!({"value": value, "resolvedModel": exact, "displayName": name,
                "description": description})
        };
        let answer = json!({"models": [
            model("default", "claude-opus-5-6", "Default", "Use the default model"),
            model("sonnet", "claude-sonnet-5-6", "Sonnet", "Sonnet 5.6 · Most efficient"),
            model("opus[1m]", "claude-opus-5-6[1m]", "Opus (1M)", "Opus 5.6 for long sessions"),
            model("haiku", "", "Haiku", "Haiku for quick answers"),
            model("--resume", "", "Bad", "Bad 1"),
        ]});
        let shown: Vec<_> = listings(&answer)
            .unwrap()
            .into_iter()
            .map(|model| (model.id, model.label.unwrap_or_default()))
            .collect();
        let expected = [
            ("sonnet", "Sonnet 5.6"),
            ("opus[1m]", "claude-opus-5-6[1m]"),
            ("haiku", ""),
        ];
        assert_eq!(
            shown,
            expected.map(|(id, label)| (id.to_owned(), label.to_owned()))
        );
        assert!(listings(&json!({"models": []})).is_err());
        assert!(listings(&json!({})).is_err());
    }
}
