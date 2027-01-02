//! Changes that wait for the user's judgment. Clients get each as `change` in
//! what its session publishes. It outlives the program, in one file per
//! worktree. Whether the user merged or dropped the branch is up to Git.
use crate::{
    checks::Check,
    git::Worktree,
    tools::{offer, text},
};
use phenix_graph::ContractValue;
use phenix_kernel::CallbackError;
use phenix_sessions::{Context, Parts, Service};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

const KEY: &str = "change";
const DIRECTORY: &str = "changes";
const EXPLAIN_DIFF: &str = "diff-explain";
const EXPLAINED: &str = "explained";
const REVIEW_DIFF: &str = "diff-review";
const REVIEWED: &str = "reviewed";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub name: String,
    project: PathBuf,
    /// The worktree. It may be gone while the branch is still there.
    directory: PathBuf,
    branch: String,
    pub base: String,
    commit: String,
    /// Paths that differ between the two commits.
    #[serde(default)]
    files: Vec<String>,
    /// Somebody still works on it.
    pub running: bool,
    /// How the work ended, such as `finished` or `undecided`.
    pub outcome: Option<String>,
    pub findings: Vec<Finding>,
    pub checks: Vec<Passed>,
    pub reply: Reply,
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
    /// Replaces `intro` after a restart, if the work cannot go on then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restarted: Option<String>,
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
            files: Vec::new(),
            running: false,
            outcome: None,
            findings: Vec::new(),
            checks: Vec::new(),
            reply,
        }
    }

    pub fn commit(&self) -> &str {
        &self.commit
    }

    pub fn set_commit(&mut self, tree: &Worktree, commit: String) {
        // Without the names the user still has the change.
        self.files = tree.files(&self.base, &commit).unwrap_or_default();
        self.commit = commit;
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
    /// findings, never the change itself.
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
        // Each plugin that publishes changes restores them, but only one has to.
        if change.project != project.path || !service.published(session).is_empty() {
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
        if let Some(intro) = change.reply.restarted.take() {
            change.reply.intro = intro;
        }
        service.publish(session, KEY, json!(change));
    }
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.change-segment")]
struct Part {
    #[serde(default)]
    title: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    hunks: Vec<i64>,
    #[serde(default)]
    parts: Vec<Lines>,
}

/// Some lines of a hunk.
#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.change-lines")]
struct Lines {
    hunk: i64,
    from: i64,
    to: i64,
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
                "parts": {
                    "type": "array",
                    "description": "Instead of a whole hunk, lines of one that does several \
                        things. Only for hunks whose lines have numbers",
                    "items": {
                        "type": "object",
                        "properties": {
                            "hunk": {"type": "integer"},
                            "from": {"type": "integer", "description": "First line"},
                            "to": {"type": "integer", "description": "Last line"},
                        },
                        "required": ["hunk", "from", "to"],
                        "additionalProperties": false,
                    },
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

/// What a reviewer tells about a diff. Without a hunk it is about all of it.
#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.diff-finding")]
struct Remark {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hunk: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<i64>,
    #[serde(default)]
    severity: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    text: String,
}

const SEVERITIES: [&str; 3] = ["high", "medium", "low"];

fn remarks() -> Value {
    json!({
        "type": "array",
        "description": "One for each problem, the worst first. Empty if you found none",
        "items": {
            "type": "object",
            "properties": {
                "hunk": {"type": "integer",
                    "description": "Number of its hunk. Leave it out if the finding is about the whole change"},
                "from": {"type": "integer", "description": "First line in the hunk, by its number"},
                "to": {"type": "integer", "description": "Last line. Name only the lines that are wrong"},
                "severity": {"type": "string", "enum": SEVERITIES,
                    "description": "high: breaks something that is used. medium: wrong in some \
                        cases. low: worth a look"},
                "title": text("The problem in a few words"),
                "text": text(
                    "When it happens, what goes wrong then, and how to fix it, in one to three \
                     sentences. Say what you did not check",
                ),
            },
            "required": ["severity", "title", "text"],
            "additionalProperties": false,
        },
    })
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.diff-review")]
struct ReviewDiff {
    #[serde(default)]
    diff: String,
    #[serde(default)]
    overview: String,
    #[serde(default)]
    findings: Vec<Remark>,
}

/// Offer a tool that reviews a diff from the user's message. Like
/// [`offer_explain_diff`], it reads nothing and the client checks the numbers.
pub fn offer_review_diff(context: &Context, parts: Parts) -> Result<Parts, CallbackError> {
    let (service, id) = (context.service.clone(), context.session.id.clone());
    offer(
        parts,
        REVIEW_DIFF,
        "Give the user your review of a diff. They see each finding at its lines. Only for a \
         message that asks for it and gives the diff a name and its hunks and lines numbers.",
        &[
            ("diff", text("The name of the diff"), true),
            (
                "overview",
                text("What you looked at and what you could not check, in one or two sentences"),
                true,
            ),
            ("findings", remarks(), true),
        ],
        move |arguments: ReviewDiff, _| {
            if arguments.diff.is_empty() {
                return Err("name the diff".into());
            }
            for finding in &arguments.findings {
                if finding.title.trim().is_empty() || finding.text.trim().is_empty() {
                    return Err("every finding needs a title and a text".into());
                }
                if !SEVERITIES.contains(&finding.severity.as_str()) {
                    return Err("the severity of a finding is high, medium or low".into());
                }
            }
            service.publish(&id, REVIEWED, json!(arguments));
            Ok("recorded".into())
        },
    )
}
