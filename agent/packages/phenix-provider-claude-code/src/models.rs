//! The models that Claude Code offers to the account it is signed in to.
//!
//! An alias such as `sonnet` always means the newest version. Claude Code says
//! which one that is now, so Phenix keeps no list of its own. It may leave
//! older versions out, but runs them by their full name.
//! <https://code.claude.com/docs/en/model-config>
use crate::{
    control::{self, TIMEOUT},
    fail, valid_model,
};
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

    fn unlisted_example(&self) -> Option<&str> {
        Some("Opus 5.5")
    }

    fn confirm(
        &self,
        name: &str,
        context: ObservationContext<'_>,
    ) -> Result<ModelListing, Failure> {
        let id = full_name(name).ok_or_else(|| fail("this is not the name of a Claude model"))?;
        // Claude Code asks Anthropic about a model that it does not list.
        let request = json!({"subtype": "set_model", "model": id});
        let timeout = context.limits.timeout.unwrap_or(TIMEOUT).min(TIMEOUT);
        match control::answer_from(&self.0, request, timeout, context.cancelled)? {
            Ok(_) => Ok(ModelListing {
                label: title(&id),
                images: None,
                // The answer does not say which levels the model takes.
                efforts: Vec::new(),
                id,
            }),
            Err(reason) if reason.starts_with("Unable to validate") => {
                Err(fail("Claude Code could not check this model now"))
            }
            Err(_) => Err(fail(
                "Claude Code does not offer this model to this account",
            )),
        }
    }
}

/// `claude-opus-5-5` from `Opus 5.5` or from the name itself.
fn full_name(typed: &str) -> Option<String> {
    let name = typed.trim().to_lowercase().replace([' ', '.'], "-");
    let name = if name.starts_with("claude-") {
        name
    } else {
        format!("claude-{name}")
    };
    // An alias, such as `opus`, is in the list already.
    (valid_model(&name) && name.contains(|c: char| c.is_ascii_digit())).then_some(name)
}

/// `Opus 5.5` from `claude-opus-5-5`, also with a release date or `[1m]` behind
/// it. `None` for names of another form.
fn title(id: &str) -> Option<String> {
    if let Some(long) = id.strip_suffix("[1m]") {
        return title(long).map(|title| format!("{title} (1M)"));
    }
    let (family, version) = id.strip_prefix("claude-")?.split_once('-')?;
    let mut numbers: Vec<_> = version.split('-').collect();
    let date = |n: &&str| n.len() == 8 && n.bytes().all(|b| b.is_ascii_digit());
    if numbers.len() > 1 && numbers.last().is_some_and(date) {
        numbers.pop();
    }
    let plain = family.bytes().all(|b| b.is_ascii_lowercase())
        && numbers
            .iter()
            .all(|n| (1..=2).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()));
    let (first, rest) = family.split_at_checked(1)?;
    plain.then(|| format!("{}{rest} {}", first.to_uppercase(), numbers.join(".")))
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
            .or_else(|| title(exact))
            .or_else(|| title(id))
            .or_else(|| valid_model(exact).then(|| exact.to_owned()));
        found.push(ModelListing {
            id: id.to_owned(),
            label,
            images: None,
            efforts: model["supportedEffortLevels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|level| level.as_str().map(str::to_owned))
                .collect(),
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
    fn a_typed_version_becomes_the_full_name() {
        for typed in ["Opus 5.5", " claude-opus-5-5 ", "opus-5-5"] {
            assert_eq!(full_name(typed).as_deref(), Some("claude-opus-5-5"));
        }
        for typed in ["", "opus", "opus 5\n5", "--model 5", "5;rm"] {
            assert!(
                full_name(typed).is_none_or(|name| name == "claude---model-5"),
                "{typed}"
            );
        }
        assert_eq!(title("claude-opus-5-5").as_deref(), Some("Opus 5.5"));
        assert_eq!(
            title("claude-sonnet-4-5-20250929").as_deref(),
            Some("Sonnet 4.5")
        );
        assert_eq!(title("claude-20250929"), None);
        assert_eq!(title("claude-3-opus"), None);
    }

    #[test]
    fn claude_code_decides_whether_an_unlisted_model_exists() {
        use crate::session::tests::Fake;
        let ask = |name: &str, answer: &str| {
            let fake = Fake::new(
                name,
                &format!(
                    r#"read -r line; case "$line" in *claude-opus-5-5*) ;; *) exit 1 ;; esac
echo '{{"type":"control_response","response":{{"request_id":"phenix",{answer}}}}}'; cat >/dev/null"#
                ),
            );
            control::answer_from(
                &fake.0.join("claude"),
                json!({"subtype": "set_model", "model": "claude-opus-5-5"}),
                TIMEOUT,
                &|| false,
            )
            .unwrap()
        };
        assert!(ask("known", r#""subtype":"success""#).is_ok());
        assert_eq!(
            ask("unknown", r#""subtype":"error","error":"no such model""#),
            Err("no such model".into())
        );
    }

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
            model("claude-opus-5-5", "claude-opus-5-5", "claude-opus-5-5", "Custom model"),
            model("claude-odd", "claude-odd", "Odd", "An odd one"),
            model("--resume", "", "Bad", "Bad 1"),
        ]});
        let shown: Vec<_> = listings(&answer)
            .unwrap()
            .into_iter()
            .map(|model| (model.id, model.label.unwrap_or_default()))
            .collect();
        let expected = [
            ("sonnet", "Sonnet 5.6"),
            ("opus[1m]", "Opus 5.6 (1M)"),
            ("haiku", ""),
            ("claude-opus-5-5", "Opus 5.5"),
            ("claude-odd", "claude-odd"),
        ];
        assert_eq!(
            shown,
            expected.map(|(id, label)| (id.to_owned(), label.to_owned()))
        );
        let mut leveled = model("sonnet", "", "Sonnet", "");
        leveled["supportedEffortLevels"] = json!(["low", "max"]);
        let found = listings(&json!({"models": [leveled, model("haiku", "", "", "")]})).unwrap();
        assert_eq!(found[0].efforts, ["low", "max"]);
        assert!(found[1].efforts.is_empty());
        assert!(listings(&json!({"models": []})).is_err());
        assert!(listings(&json!({})).is_err());
    }
}
