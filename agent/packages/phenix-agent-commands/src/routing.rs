//! Which model goes on when one reached its usage limit. The user lists models
//! that may stand in for each other; nothing else ever changes the model.
use crate::binding::Model;
use phenix_sessions::{Account, Route, UsageQuery, now};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

/// This class does not go on with the work. Its models write what the state is
/// when the user asks for it during a wait.
const SUMMARY: &str = "summary";

/// `PROVIDER/CONNECTION/MODEL`, optionally with the protocol before the model,
/// and optionally followed by a space and a level of effort.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    provider: String,
    connection: String,
    model: String,
    pub effort: Option<String>,
}

impl Entry {
    fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let (name, effort) = (words.next()?, words.next().map(str::to_owned));
        let mut parts = name.splitn(3, '/').map(str::to_owned);
        let entry = Self {
            provider: parts.next()?,
            connection: parts.next()?,
            model: parts.next()?,
            effort,
        };
        let complete = [&entry.provider, &entry.connection, &entry.model]
            .iter()
            .all(|part| !part.is_empty());
        (complete && words.next().is_none()).then_some(entry)
    }

    pub fn names(&self, model: &Model) -> bool {
        self.of(&model.provider_id, &model.connection_id)
            && (self.model == model.model_id || self.model_of(&model.protocol_id) == model.model_id)
    }

    pub fn of(&self, provider: &str, connection: &str) -> bool {
        self.provider == provider && self.connection == connection
    }

    /// The name of the model at a connection with this protocol.
    pub fn model_of(&self, protocol: &str) -> &str {
        let rest = self.model.strip_prefix(protocol);
        rest.and_then(|rest| rest.strip_prefix('/'))
            .unwrap_or(&self.model)
    }
}

/// The file with the lists. It is read again at each limit, so that a change
/// needs no restart.
#[derive(Clone)]
pub struct Classes(pub PathBuf);

type Lists = BTreeMap<String, Vec<Entry>>;

impl Classes {
    /// Without the file there are no lists.
    pub fn read(&self) -> io::Result<Lists> {
        let text = match fs::read_to_string(&self.0) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Lists::new()),
            Err(error) => return Err(problem(&self.0, &error.to_string())),
        };
        parse(&text).map_err(|error| problem(&self.0, &error))
    }

    /// The models that may go on with work of this one, itself included, in the
    /// user's order. The first list with the model counts.
    pub fn with(&self, model: &Model) -> Vec<Entry> {
        let lists = self.read().unwrap_or_default();
        let list = lists
            .into_iter()
            .find(|(name, list)| name != SUMMARY && list.iter().any(|entry| entry.names(model)));
        list.map(|(_, list)| list).unwrap_or_default()
    }

    pub fn summary(&self) -> Vec<Entry> {
        let mut lists = self.read().unwrap_or_default();
        lists.remove(SUMMARY).unwrap_or_default()
    }
}

fn problem(path: &Path, problem: &str) -> io::Error {
    io::Error::other(format!("model classes in {}: {problem}", path.display()))
}

fn parse(text: &str) -> Result<Lists, String> {
    let lists: BTreeMap<String, Vec<String>> =
        serde_json::from_str(text).map_err(|error| error.to_string())?;
    let entry = |text: String| {
        Entry::parse(&text)
            .ok_or_else(|| format!("expected PROVIDER/CONNECTION/MODEL [EFFORT], not {text:?}"))
    };
    lists
        .into_iter()
        .map(|(name, list)| Ok((name, list.into_iter().map(entry).collect::<Result<_, _>>()?)))
        .collect()
}

/// What a provider tells about the usage that is left for a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// Some, or the provider does not tell.
    Maybe,
    /// Nothing until this time, in milliseconds since 1970, if it is known.
    Nothing(Option<u64>),
}

fn left(report: &Value, model: &str) -> Left {
    let model = model.to_lowercase();
    let windows = report["windows"].as_array().into_iter().flatten();
    let used_up: Vec<_> = windows
        .filter(|window| window["remaining"] == 0)
        .filter(|window| {
            let only = window["model"].as_str();
            only.is_none_or(|part| model.contains(&part.to_lowercase()))
        })
        .map(|window| window["resets_at"].as_u64().map(|seconds| seconds * 1000))
        .collect();
    if used_up.is_empty() {
        return Left::Maybe;
    }
    // Every window must allow the model. One that does not tell its reset
    // leaves the time unknown, and so does one in the past.
    let resets: Option<Vec<_>> = used_up.into_iter().collect();
    let last = resets.and_then(|resets| resets.into_iter().max());
    Left::Nothing(last.filter(|reset| *reset > now()))
}

/// Wait for the first of these models. One that was refused although its provider
/// reports no reached limit may be back at any time.
pub fn wait(spent: &[Left]) -> Route {
    let reset = |left: &Left| match left {
        Left::Nothing(reset) => *reset,
        Left::Maybe => None,
    };
    Route::Wait {
        until: spent.iter().filter_map(reset).min(),
        maybe_sooner: spent.iter().any(|left| reset(left).is_none()),
    }
}

/// Asks each account once.
#[derive(Default)]
pub struct Reports(Vec<(Account, Value)>);

impl Reports {
    pub fn left(
        &mut self,
        account: &Account,
        model: &str,
        query: impl FnOnce() -> Option<UsageQuery>,
    ) -> Left {
        if let Some((_, report)) = self.0.iter().find(|(known, _)| known == account) {
            return left(report, model);
        }
        let report = query().and_then(|query| query().ok()).unwrap_or_default();
        let found = left(&report, model);
        self.0.push((account.clone(), report));
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn model(protocol: &str, name: &str) -> Model {
        Model {
            provider_id: "openai".into(),
            connection_id: "chatgpt".into(),
            protocol_id: protocol.into(),
            model_id: name.into(),
        }
    }

    #[test]
    fn an_entry_names_a_model_with_or_without_its_protocol() {
        for text in ["openai/chatgpt/a/b", "openai/chatgpt/responses/a/b high"] {
            assert!(
                Entry::parse(text)
                    .unwrap()
                    .names(&model("responses", "a/b"))
            );
        }
        let entry = Entry::parse("openai/chatgpt/a high").unwrap();
        assert_eq!(entry.effort.as_deref(), Some("high"));
        assert!(!entry.names(&model("responses", "a/b")));
        for text in [
            "",
            "openai/chatgpt",
            "openai//a",
            "openai/chatgpt/a high now",
        ] {
            assert_eq!(Entry::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_known_reset_does_not_hide_a_model_with_an_unknown_one() {
        let waits = |spent: &[Left]| match wait(spent) {
            Route::Wait {
                until,
                maybe_sooner,
            } => (until, maybe_sooner),
            _ => panic!("no wait"),
        };
        let (late, soon) = (Left::Nothing(Some(9)), Left::Nothing(Some(5)));
        assert_eq!(waits(&[late, soon]), (Some(5), false));
        assert_eq!(waits(&[late, Left::Maybe]), (Some(9), true));
        assert_eq!(waits(&[late, Left::Nothing(None)]), (Some(9), true));
    }

    #[test]
    fn a_bad_list_names_the_entry() {
        assert!(
            parse(r#"{"strong": ["gpt"]}"#)
                .unwrap_err()
                .contains("\"gpt\"")
        );
        assert!(parse("[]").is_err());
    }

    #[test]
    fn only_a_window_that_applies_to_the_model_and_is_empty_counts() {
        let soon = now() / 1000 + 60;
        let report = |windows: Value| json!({"windows": windows});
        let used = |model: Value, resets: Value| json!({"remaining": 0, "model": model, "resets_at": resets});
        let open = json!({"remaining": 3, "model": null, "resets_at": soon});
        let unknown = json!({"remaining": null, "model": null, "resets_at": null});
        assert_eq!(left(&json!(null), "opus"), Left::Maybe);
        assert_eq!(left(&report(json!([open, unknown])), "opus"), Left::Maybe);
        let sonnet = report(json!([used(json!("Sonnet"), json!(soon))]));
        assert_eq!(left(&sonnet, "claude-opus"), Left::Maybe);
        assert_eq!(
            left(&sonnet, "claude-sonnet"),
            Left::Nothing(Some(soon * 1000))
        );
        let two = report(json!([
            used(json!(null), json!(soon)),
            used(json!(null), json!(soon + 9))
        ]));
        assert_eq!(left(&two, "opus"), Left::Nothing(Some((soon + 9) * 1000)));
        let past = report(json!([used(json!(null), json!(5))]));
        assert_eq!(left(&past, "opus"), Left::Nothing(None));
        let one_unknown = report(json!([
            used(json!(null), json!(soon)),
            used(json!(null), json!(null))
        ]));
        assert_eq!(left(&one_unknown, "opus"), Left::Nothing(None));
    }
}
