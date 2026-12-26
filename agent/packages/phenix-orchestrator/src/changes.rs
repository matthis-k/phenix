//! Changes that wait for the user's judgment. Clients get each as `change` in
//! what its session publishes. It outlives the program, in one file per
//! worktree. Whether the user merged or dropped the branch is up to Git.
use crate::{
    checks::Check,
    git::{Hunk, Worktree},
    tools::{offer, shorten, text},
};
use phenix_graph::ContractValue;
use phenix_kernel::CallbackError;
use phenix_sessions::{Context, Parts, Service};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fmt::Write as _, fs, path::PathBuf};

const KEY: &str = "change";
const DIRECTORY: &str = "changes";
const EXPLAIN: &str = "change-explain";
const EXPLAIN_DIFF: &str = "diff-explain";
const EXPLAINED: &str = "explained";
/// Of all hunks together, as the tool shows them.
const SHOWN: usize = 96 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub name: String,
    project: PathBuf,
    /// The worktree. It may be gone while the branch is still there.
    directory: PathBuf,
    branch: String,
    pub base: String,
    pub commit: String,
    /// Somebody still works on it.
    pub running: bool,
    /// How the work ended, such as `finished` or `undecided`.
    pub outcome: Option<String>,
    pub findings: Vec<Finding>,
    pub checks: Vec<Passed>,
    pub reply: Reply,
    pub guide: Option<Guide>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub by: String,
    pub text: String,
    pub open: bool,
    /// The commit that it was found in. Later ones may move its lines.
    pub commit: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Passed {
    name: String,
    passed: bool,
}

/// Where the user's remarks go, and what to write above them.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reply {
    pub session: String,
    pub intro: String,
}

/// A model's explanation of the change. It cannot hide anything: whoever shows
/// it takes the hunks from Git and lists those that no segment names.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Guide {
    commit: String,
    overview: String,
    segments: Vec<Segment>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Segment {
    title: String,
    text: String,
    hunks: Vec<Hunk>,
}

impl Change {
    pub fn new(name: &str, tree: &Worktree, base: &str, reply: Reply) -> Self {
        Self {
            name: name.into(),
            project: tree.project().into(),
            directory: tree.path.clone(),
            branch: tree.branch(),
            base: base.into(),
            commit: base.into(),
            running: false,
            outcome: None,
            findings: Vec::new(),
            checks: Vec::new(),
            reply,
            guide: None,
        }
    }

    pub fn set_checks(&mut self, checks: &[Check]) {
        let passed = |check: &Check| Passed {
            name: check.name.clone(),
            passed: check.passed,
        };
        self.checks = checks.iter().map(passed).collect();
    }

    fn file(&self, service: &Service) -> Option<PathBuf> {
        let name = self.directory.file_name()?.to_str()?;
        let directory = service.directory()?.join(DIRECTORY);
        Some(directory.join(format!("{name}.json")))
    }

    /// Tell clients, and keep it for the next start. A lost file costs the
    /// findings and the explanation, never the change itself.
    pub fn publish(&self, service: &Service, session: &str) {
        let value = json!(self);
        if let Some(file) = self.file(service) {
            let stored = json!({"session": session, "change": value}).to_string();
            let written = fs::create_dir_all(file.parent().expect("has a directory"))
                .and_then(|()| fs::write(file.with_extension("new"), stored))
                .and_then(|()| fs::rename(file.with_extension("new"), &file));
            drop(written);
        }
        service.publish(session, KEY, value);
    }
}

/// The change that this session published last.
pub fn of(service: &Service, session: &str) -> Option<Change> {
    let value = service.published(session).remove(KEY)?;
    serde_json::from_value(value).ok()
}

/// Publish what earlier runs of the program left, and forget changes whose
/// branch the user removed or merged.
pub fn restore(service: &Service) {
    let (Some(project), Some(directory)) = (service.project(), service.directory()) else {
        return;
    };
    let Ok(entries) = fs::read_dir(directory.join(DIRECTORY)) else {
        return;
    };
    for entry in entries.flatten() {
        let stored = fs::read(entry.path()).ok();
        let Some(stored) = stored.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            continue;
        };
        let (session, change) = (&stored["session"], stored["change"].clone());
        let (Some(session), Ok(mut change)) =
            (session.as_str(), serde_json::from_value::<Change>(change))
        else {
            continue;
        };
        if change.project != project.path {
            continue;
        }
        if !crate::git::is_open(&project.path, &change.branch) {
            let _ = fs::remove_file(entry.path());
            continue;
        }
        // Nobody works on it in a program that just started.
        if std::mem::take(&mut change.running) {
            change.outcome = Some("stopped".into());
        }
        if service.published(session).is_empty() {
            service.publish(session, KEY, json!(change));
        }
    }
}

/// Asks a session that may use the tool to explain its change.
pub const ASK: &str = "\
Prepare this change for the user's review. Call change-explain without arguments to see \
all hunks with their numbers, then call it with your explanation.";

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.change-segment")]
struct Part {
    #[serde(default)]
    title: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    hunks: Vec<i64>,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.change-explain")]
struct Explain {
    #[serde(default)]
    overview: String,
    #[serde(default)]
    segments: Vec<Part>,
}

fn sides(hunk: &Hunk) -> String {
    let (old, new) = (hunk.old, hunk.new);
    if (old, new) == ((0, 0), (0, 0)) {
        return "no lines".into();
    }
    format!("-{},{} +{},{}", old.0, old.1, new.0, new.1)
}

fn listing(hunks: &[Hunk]) -> String {
    // Every hunk is listed, however long the change is.
    let limit = (SHOWN / hunks.len().max(1)).max(200);
    let long = hunks.iter().map(|hunk| hunk.text.len()).sum::<usize>() > SHOWN;
    let mut text = format!("{} hunks:", hunks.len());
    for (index, hunk) in hunks.iter().enumerate() {
        let shown = if long {
            shorten(&hunk.text, limit)
        } else {
            hunk.text.clone()
        };
        let _ = write!(
            text,
            "\n\n[{}] {} ({})\n{}",
            index + 1,
            hunk.path,
            sides(hunk),
            shown.trim_end()
        );
    }
    text
}

fn explain(service: &Service, session: &str, arguments: Explain) -> Result<Value, String> {
    let mut change = of(service, session).ok_or("this session has no change to explain")?;
    let project = service.project().ok_or("no project")?;
    let tree = Worktree::open(&project.path, &change.directory)?;
    let hunks = tree.hunks(&change.base, &change.commit)?;
    if arguments.segments.is_empty() {
        return Ok(listing(&hunks).into());
    }
    let mut named = vec![false; hunks.len()];
    let mut segments = Vec::new();
    for part in arguments.segments {
        if part.title.trim().is_empty() || part.text.trim().is_empty() {
            return Err("every segment needs a title and a text".into());
        }
        let mut own = Vec::new();
        for number in part.hunks {
            let index = usize::try_from(number - 1).ok();
            let index = index.filter(|index| *index < hunks.len());
            let index = index.ok_or_else(|| format!("there is no hunk {number}"))?;
            named[index] = true;
            own.push(hunks[index].clone());
        }
        segments.push(Segment {
            title: part.title,
            text: part.text,
            hunks: own,
        });
    }
    change.guide = Some(Guide {
        commit: change.commit.clone(),
        overview: arguments.overview,
        segments,
    });
    change.publish(service, session);
    let left: Vec<_> = named
        .iter()
        .enumerate()
        .filter(|(_, named)| !**named)
        .map(|(index, _)| index + 1)
        .collect();
    Ok(json!({"recorded": true, "shown_as_not_explained": left}))
}

/// How a model groups the hunks of a diff.
fn segments() -> Value {
    json!({
        "type": "array",
        "description": "In the order in which you would explain the change. Group hunks by \
            what they are for, also across files",
        "items": {
            "type": "object",
            "properties": {
                "title": text("What this segment does, in a few words"),
                "text": text(
                    "Why it is needed, what to look at closely, and which other segments it \
                     works with and how. The user sees the code beside it, so do not retell \
                     it: one or two sentences for a few lines, a short paragraph for much \
                     code. Say what it does to other code only if you looked at that code, \
                     else say that you did not. Do not praise or suggest more changes"
                ),
                "hunks": {
                    "type": "array", "items": {"type": "integer"},
                    "description": "Numbers of its hunks",
                },
            },
            "required": ["title", "text", "hunks"],
            "additionalProperties": false,
        },
    })
}

fn overview() -> Value {
    text(
        "What the whole change does and how its segments fit together: one sentence for a \
          small change, a few for a large one",
    )
}

/// Offer the tool in a session that works on a change.
pub fn offer_explain(context: &Context, parts: Parts) -> Result<Parts, CallbackError> {
    let (service, id) = (context.service.clone(), context.session.id.clone());
    offer(
        parts,
        EXPLAIN,
        "Explain your change to the user, who reviews it with your text beside the code. \
         Without arguments it lists all hunks with their numbers. The user sees every hunk; \
         those that no segment names are shown as not explained. A new call replaces the \
         earlier explanation.",
        &[
            ("overview", overview(), false),
            ("segments", segments(), false),
        ],
        move |arguments, _| explain(&service, &id, arguments),
    )
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.diff-explain")]
struct ExplainDiff {
    #[serde(default)]
    diff: String,
    #[serde(default)]
    overview: String,
    #[serde(default)]
    segments: Vec<Part>,
}

/// Offer a tool that explains a diff from the user's message. It reads nothing:
/// the client that sent the diff knows its hunks and checks their numbers.
pub fn offer_explain_diff(context: &Context, parts: Parts) -> Result<Parts, CallbackError> {
    let (service, id) = (context.service.clone(), context.session.id.clone());
    offer(
        parts,
        EXPLAIN_DIFF,
        "Explain a diff to the user, who reviews it with your text beside the code. Only for \
         a message that asks for it and gives the diff a name and its hunks numbers.",
        &[
            ("diff", text("The name of the diff"), true),
            ("overview", overview(), false),
            ("segments", segments(), true),
        ],
        move |arguments: ExplainDiff, _| {
            let blank = |part: &Part| part.title.trim().is_empty() || part.text.trim().is_empty();
            if arguments.diff.is_empty() || arguments.segments.is_empty() {
                return Err("name the diff and give at least one segment".into());
            }
            if arguments.segments.iter().any(blank) {
                return Err("every segment needs a title and a text".into());
            }
            service.publish(&id, EXPLAINED, json!(arguments));
            Ok("recorded".into())
        },
    )
}
