//! Two models work on one change until both approve it.
//!
//! Both first assess the task without seeing each other, then criticize the
//! other assessment once. After that one writes and the other reviews, and they
//! swap after every round. The run ends when both approve the same commit and
//! its checks pass, or at a round limit if there is one. This program passes everything on and
//! decides when it is over; no model can.
use crate::{
    NO_PROJECT,
    agents::WORKTREES,
    ask::{self, Answer, Broke},
    changes::{self, Change, Reply},
    checks::{self, Check},
    code,
    git::{self, Worktree},
    joint::{self, Joints},
    tools::{offer, pick_effort, pick_model, shorten, text, texts, valid_name},
};
use phenix_agent::model::context::Skill;
use phenix_graph::ContractValue;
use phenix_kernel::CallbackError;
use phenix_sessions::{
    Context, Files, Finished, Message, NewSession, Parts, Project, Service, SessionPlugin,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Instant,
};

const KIND: &str = "review";
const VERDICT: &str = "review-verdict";
const PATCH: usize = 64 * 1024;
const ASSESSMENT: usize = 16 * 1024;

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// Rounds before a run that names no limit ends without an agreement.
    rounds: Option<usize>,
}

type Runs = Arc<Mutex<BTreeMap<String, Arc<Run>>>>;

pub struct Reviews {
    options: Options,
    /// By ID of the parent and name.
    runs: Runs,
    joints: Joints,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn key(parent: &str, name: &str) -> String {
    format!("{parent}/{name}")
}

struct Finding {
    id: String,
    text: String,
    /// Which of the two models.
    by: usize,
    open: bool,
    reopened: usize,
    /// The commit that it was found in.
    commit: String,
}

/// What a verdict changed, by finding ID.
#[derive(Default)]
struct Changes {
    raised: Vec<String>,
    closed: Vec<String>,
    reopened: Vec<String>,
}

struct Progress {
    phase: String,
    running: bool,
    round: usize,
    limit: Option<usize>,
    findings: Vec<Finding>,
    /// The model whose turn runs now. Only its verdict counts.
    asked: Option<usize>,
    /// The last verdict of that turn.
    verdict: Option<bool>,
    changes: Changes,
    /// The commit each model approved.
    approved: [Option<String>; 2],
    commit: String,
    /// The commit each model has seen: it wrote or reviewed it to the end.
    seen: [String; 2],
    checks: Vec<Check>,
    /// The commit that the checks are about.
    checked: Option<String>,
    /// What the user decided since the review began.
    decisions: Vec<String>,
    assessments: [String; 2],
    stops: Stops,
}

struct Run {
    service: Service,
    project: Project,
    parent: String,
    name: String,
    task: String,
    /// Session IDs, and names for the text.
    sessions: [String; 2],
    names: [String; 2],
    models: [String; 2],
    checks: Vec<String>,
    tree: Worktree,
    base: String,
    progress: Mutex<Progress>,
}

/// How often somebody had stopped each session when the run began.
type Stops = [Option<u64>; 2];

enum End {
    Agreed,
    /// The round limit was reached.
    Undecided,
    Stopped,
    Failed(String),
}

impl From<Broke> for End {
    fn from(broke: Broke) -> Self {
        match broke {
            Broke::Stopped => Self::Stopped,
            Broke::Failed(reason) => Self::Failed(reason),
        }
    }
}

impl From<String> for End {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

const REVIEWER: &str = "\
You and another model work on the same task in one private Git worktree of the project. \
You take turns: one writes while the other reviews, and you swap after each round. The \
program tells you whose turn it is; as the reviewer you can only read. You cannot talk \
to the other model except through these turns. Changes are committed for you.

End every writing and reviewing turn with review-verdict. The work is done when both of \
you approve the same commit and the checks pass. Approve only what you would merge. A \
finding is a concrete problem with the file, what goes wrong and why. Do not raise \
matters of taste, do not rewrite what works, and do not repeat a finding that is \
recorded. Close a finding when it is solved or when you are convinced that it is wrong. \
If the other model is wrong, say why with evidence instead of giving in.";

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.verdict")]
struct Verdict {
    #[serde(default)]
    approve: bool,
    #[serde(default)]
    findings: Vec<String>,
    #[serde(default)]
    closed: Vec<String>,
    #[serde(default)]
    reopened: Vec<String>,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.review")]
struct Start {
    #[serde(default)]
    name: String,
    #[serde(default)]
    task: String,
    #[serde(default)]
    models: Vec<String>,
    #[serde(default)]
    efforts: Vec<String>,
    #[serde(default)]
    checks: Vec<String>,
    #[serde(default)]
    base: String,
    #[serde(default)]
    rounds: i64,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.review-continue")]
struct Continue {
    #[serde(default)]
    name: String,
    #[serde(default)]
    decision: String,
    #[serde(default)]
    rounds: i64,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.review-status")]
struct Status {
    #[serde(default)]
    name: String,
}

impl Progress {
    /// Record a verdict of one model, and tell it what is open.
    fn judge(&mut self, by: usize, verdict: Verdict) -> Result<Value, String> {
        let known = |id: &String| self.findings.iter().any(|finding| finding.id == *id);
        if let Some(id) = verdict
            .closed
            .iter()
            .chain(&verdict.reopened)
            .find(|id| !known(id))
        {
            return Err(format!("there is no finding {id}"));
        }
        for finding in &mut self.findings {
            if finding.open && verdict.closed.contains(&finding.id) {
                finding.open = false;
                self.changes.closed.push(finding.id.clone());
            } else if !finding.open && verdict.reopened.contains(&finding.id) {
                finding.open = true;
                finding.reopened += 1;
                self.changes.reopened.push(finding.id.clone());
            }
        }
        for text in verdict.findings {
            let id = format!("F{}", self.findings.len() + 1);
            self.changes.raised.push(id.clone());
            self.findings.push(Finding {
                id,
                text,
                by,
                open: true,
                reopened: 0,
                commit: self.commit.clone(),
            });
        }
        let own: Vec<_> = self
            .findings
            .iter()
            .filter(|finding| finding.open && finding.by == by)
            .map(|finding| finding.id.as_str())
            .collect();
        if self.asked != Some(by) {
            return Ok(json!({
                "recorded": true, "your_open_findings": own,
                "approve": "not counted: it is not your turn",
            }));
        }
        if verdict.approve && !own.is_empty() {
            self.verdict = Some(false);
            return Err(format!(
                "recorded, but not as an approval: your findings {} are open. Close them \
                 to approve.",
                own.join(", ")
            ));
        }
        self.verdict = Some(verdict.approve);
        Ok(json!({"recorded": true, "approve": verdict.approve, "your_open_findings": own}))
    }

    fn open_findings(&self) -> Vec<&Finding> {
        self.findings
            .iter()
            .filter(|finding| finding.open)
            .collect()
    }

    /// Both approve the current commit, and nothing failed on it.
    fn agreed(&self) -> bool {
        let approved = |commit: &Option<String>| commit.as_ref() == Some(&self.commit);
        self.approved.iter().all(approved)
            && approved(&self.checked)
            && self.checks.iter().all(|check| check.passed)
    }
}

impl Run {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        lock(&self.progress)
    }

    fn enter(&self, phase: String) {
        self.progress().phase = phase;
    }

    fn record(&self, event: &str, mut fields: Value) {
        fields["type"] = "review".into();
        fields["event"] = event.into();
        fields["run"] = self.tree.name.clone().into();
        fields["name"] = self.name.clone().into();
        self.service.record(&fields);
    }

    fn stops(&self) -> Stops {
        [0, 1].map(|model| self.service.stops(&self.sessions[model]))
    }

    /// Whether somebody stopped one of the sessions, also between two turns.
    fn stopped(&self) -> bool {
        self.service.is_closed() || self.progress().stops != self.stops()
    }

    fn send(&self, model: usize, text: &str) -> Result<Answer, End> {
        if self.stopped() {
            return Err(End::Stopped);
        }
        let session = &self.sessions[model];
        Ok(ask::send(&self.service, &self.parent, session, text)?)
    }

    fn answer(&self, model: usize, text: &str, answer: Answer) -> Result<String, End> {
        ask::wait(answer, || self.send(model, text)).map_err(|end| match end {
            End::Failed(reason) => End::Failed(format!("{}: {reason}", self.names[model])),
            end => end,
        })
    }

    fn ask(&self, model: usize, text: &str) -> Result<String, End> {
        let receiver = self.send(model, text)?;
        self.answer(model, text, receiver)
    }

    /// Ask both at the same time.
    fn ask_both(&self, texts: [String; 2]) -> Result<[String; 2], End> {
        let receivers = [self.send(0, &texts[0])?, self.send(1, &texts[1])?];
        let [first, second] = receivers;
        let first = self.answer(0, &texts[0], first)?;
        Ok([first, self.answer(1, &texts[1], second)?])
    }

    /// Ask for a turn that ends with a verdict.
    fn judged(&self, model: usize, text: &str) -> Result<bool, End> {
        {
            let mut progress = self.progress();
            (progress.asked, progress.verdict) = (Some(model), None);
        }
        let judged = self.verdict(model, text);
        self.progress().asked = None;
        judged
    }

    fn verdict(&self, model: usize, text: &str) -> Result<bool, End> {
        self.ask(model, text)?;
        if self.progress().verdict.is_none() {
            let reminder = format!("You did not call {VERDICT}. Call it now for this commit.");
            self.ask(model, &reminder)?;
        }
        Ok(self.progress().verdict.unwrap_or(false))
    }

    fn assess(&self) -> Result<(), End> {
        self.enter("both assess the task".into());
        let task = format!(
            "Task:\n{}\n\nAssess it before anybody writes. Read what you need. Report how you \
             would solve it, the risks, and how to check the result. The other model does the \
             same and does not see your answer yet. Change nothing and do not call {VERDICT}.",
            self.task
        );
        let first = self.ask_both([task.clone(), task])?;
        self.enter("each criticizes the other assessment".into());
        let criticize = |other: &str| {
            format!(
                "The other model's assessment:\n\n{}\n\nName what is wrong or missing in it and \
                 in yours. Then give the plan you now support. This happens once, then one of \
                 you writes.",
                shorten(other, ASSESSMENT)
            )
        };
        let plans = self.ask_both([criticize(&first[1]), criticize(&first[0])])?;
        self.record("assessed", json!({}));
        self.progress().assessments = plans;
        Ok(())
    }

    fn findings(&self, open: bool) -> String {
        let progress = self.progress();
        let mut text = String::new();
        for finding in progress.findings.iter().filter(|f| f.open == open) {
            let _ = write!(
                text,
                "\n- {} by {}: {}",
                finding.id, self.names[finding.by], finding.text
            );
            if finding.reopened > 0 {
                let _ = write!(text, " (reopened {} times)", finding.reopened);
            }
        }
        text
    }

    /// Findings and failed checks, as both models see them.
    fn open_points(&self) -> String {
        let mut text = self.findings(true);
        if text.is_empty() {
            text.push_str(" none");
        }
        let progress = self.progress();
        let checks: Vec<_> = progress.checks.iter().map(Check::describe).collect();
        if !self.checks.is_empty() && progress.checked.as_ref() != Some(&progress.commit) {
            format!("Open findings:{text}\n\nThe checks have not run on the last commit.")
        } else if checks.is_empty() {
            format!("Open findings:{text}")
        } else {
            format!("Open findings:{text}\n\n{}", checks.join("\n"))
        }
    }

    /// The user's decisions, which hold for both models until the end.
    fn decisions(&self) -> String {
        let progress = self.progress();
        let decided = progress.decisions.iter();
        decided
            .map(|decision| format!("\n\nThe user decided: {decision}"))
            .collect()
    }

    fn write_prompt(&self, writer: usize, round: usize) -> String {
        let mut text = format!("Round {round}: you write.{}", self.decisions());
        if round == 1 {
            let other = shorten(&self.progress().assessments[1 - writer], ASSESSMENT);
            let _ = write!(
                text,
                "\n\nThe other model's plan after seeing yours:\n\n{other}\n\nImplement the task."
            );
        } else {
            let _ = write!(
                text,
                "\n\n{}\n\nSolve the open points. If a finding is wrong, close it and say why. \
                 If you want to change nothing, change nothing.",
                self.open_points()
            );
        }
        let _ = write!(
            text,
            " Then call {VERDICT}: approve if you would merge the result as it is now."
        );
        text
    }

    fn review_prompt(&self, reviewer: usize, round: usize) -> Result<String, String> {
        let (seen, commit) = {
            let progress = self.progress();
            (progress.seen[reviewer].clone(), progress.commit.clone())
        };
        // Includes what an interrupted turn left.
        let mut patch = if seen != commit {
            let patch = self.tree.patch(&seen, &commit)?;
            format!(
                "The other model wrote this change. Read the files for the rest.\n\n{}",
                shorten(&patch, PATCH)
            )
        } else {
            "The other model changed no file in this round.".into()
        };
        if let Some(left_out) = checks::left_out(&self.tree) {
            let _ = write!(patch, "\n\n{left_out}");
        }
        let decisions = self.decisions();
        Ok(format!(
            "Round {round}: you review.{decisions}\n\n{patch}\n\n{}\n\nJudge the whole work for the task, not \
             only this change. Then call {VERDICT}. If you do not approve, you write next.",
            self.open_points()
        ))
    }

    /// Run the checks, unless they are about this commit already.
    fn check(&self) -> Result<(), End> {
        let commit = self.progress().commit.clone();
        if self.progress().checked.as_ref() == Some(&commit) {
            return Ok(());
        }
        self.enter("the checks run".into());
        let checks = checks::run(
            &self.service,
            &self.project,
            &self.tree,
            &self.checks,
            &|| self.stopped(),
        );
        if self.stopped() {
            // A check that was interrupted says nothing. Continuing runs them.
            return Err(End::Stopped);
        }
        let mut progress = self.progress();
        (progress.checks, progress.checked) = (checks, Some(commit));
        Ok(())
    }

    fn tokens(&self) -> u64 {
        let tokens = |id: &String| self.service.info(id).map_or(0, |info| info.tokens);
        self.sessions.iter().map(tokens).sum()
    }

    fn round(&self, round: usize) -> Result<(), End> {
        let (began, tokens) = (Instant::now(), self.tokens());
        let writer = (round - 1) % 2;
        let reviewer = 1 - writer;
        let before = self.tree.head()?;
        self.progress().changes = Changes::default();

        self.enter(format!("round {round}: {} writes", self.names[writer]));
        self.service.set_writer(&self.sessions[writer], true);
        // The other model may run a check for the user. It ends now.
        drop(checks::quiet(&self.tree));
        let written = self.judged(writer, &self.write_prompt(writer, round));
        self.service.set_writer(&self.sessions[writer], false);
        let author = &self.models[writer];
        let message = format!("{}: round {round}\n\nWritten by {author}\n", self.name);
        // Keep the work of an interrupted turn, too.
        let quiet = checks::quiet(&self.tree);
        let commit = self.tree.commit(author, &message)?;
        drop(quiet);
        let changed = commit.is_some();
        if let Some(commit) = commit {
            let mut progress = self.progress();
            progress.approved = [None, None];
            progress.commit = commit;
            progress.checks.clear();
        }
        let satisfied = written?;
        let commit = self.progress().commit.clone();
        self.progress().seen[writer] = commit.clone();
        self.check()?;
        self.progress().approved[writer] = satisfied.then(|| commit.clone());

        if !self.progress().agreed() {
            self.enter(format!("round {round}: {} reviews", self.names[reviewer]));
            let approved = self.judged(reviewer, &self.review_prompt(reviewer, round)?)?;
            let mut progress = self.progress();
            progress.approved[reviewer] = approved.then(|| commit.clone());
            progress.seen[reviewer] = commit.clone();
        }

        let change = self.tree.change(&self.base, &before, &commit, author)?;
        let progress = self.progress();
        let raised: Vec<_> = progress
            .findings
            .iter()
            .filter(|finding| progress.changes.raised.contains(&finding.id))
            .map(|f| json!({"id": f.id, "by": self.models[f.by], "text": f.text}))
            .collect();
        let approved: Vec<_> = (0..2)
            .filter(|model| progress.approved[*model].is_some())
            .map(|model| &self.models[model])
            .collect();
        let record = json!({
            "round": round, "writer": author, "reviewer": self.models[reviewer],
            "commit": commit, "changed": changed, "files": change.files,
            "added": change.added, "removed": change.removed,
            "rewrote_other": change.rewrote_other, "rewrote_own": change.rewrote_own,
            "uncounted": change.uncounted,
            "raised": raised, "closed": progress.changes.closed,
            "reopened": progress.changes.reopened, "open": progress.open_findings().len(),
            "checks": progress.checks.iter().map(Check::record).collect::<Vec<_>>(),
            "approved_by": approved, "ms": began.elapsed().as_millis() as u64,
            "tokens": self.tokens().saturating_sub(tokens),
        });
        drop(progress);
        self.record("round", record);
        Ok(())
    }

    /// Tell clients what there is to judge. The first session stands for the
    /// review; what the user wants changed goes to the parent, which continues it.
    fn publish(&self, outcome: Option<&str>) {
        let progress = self.progress();
        if progress.commit == self.base {
            return;
        }
        let reply = Reply {
            session: self.parent.clone(),
            intro: format!(
                "I reviewed the change of review {} (branch {}). Continue it with \
                 review-continue and pass these points on as my decision, word for word:",
                self.name,
                self.tree.branch()
            ),
            restarted: Some(format!(
                "I reviewed the change of review {} (branch {}). That review ended with the \
                 last program and cannot continue. Start a new one with review-start, with \
                 that branch as base and these points as the task, word for word:",
                self.name,
                self.tree.branch()
            )),
        };
        let mut change = Change::new(&self.name, &self.tree, &self.base, reply);
        change.set_commit(&self.tree, progress.commit.clone());
        change.running = outcome.is_none();
        change.outcome = outcome.map(Into::into);
        change.set_checks(&progress.checks);
        let finding = |finding: &Finding| changes::Finding {
            id: finding.id.clone(),
            by: self.names[finding.by].clone(),
            text: finding.text.clone(),
            open: finding.open,
            commit: finding.commit.clone(),
        };
        change.findings = progress.findings.iter().map(finding).collect();
        drop(progress);
        change.publish(&self.service, &self.sessions[0]);
    }

    fn drive(&self) -> End {
        let run = || -> Result<End, End> {
            if self.progress().assessments.iter().all(String::is_empty) {
                self.assess()?;
            }
            loop {
                let round = {
                    let mut progress = self.progress();
                    if progress.limit.is_some_and(|limit| progress.round >= limit) {
                        return Ok(End::Undecided);
                    }
                    progress.round += 1;
                    progress.round
                };
                if let Err(end) = self.round(round) {
                    // Continuing repeats the round.
                    self.progress().round -= 1;
                    return Err(end);
                }
                if self.progress().agreed() {
                    return Ok(End::Agreed);
                }
            }
        };
        run().unwrap_or_else(|end| end)
    }

    /// Run in the background until the end, then report to the parent.
    fn launch(self: Arc<Self>, decision: Option<String>) {
        let stops = self.stops();
        {
            let mut progress = self.progress();
            progress.stops = stops;
            progress.decisions.extend(decision);
        }
        thread::spawn(move || {
            let began = Instant::now();
            self.publish(None);
            let end = self.drive();
            self.publish(None);
            let (phase, detail) = match &end {
                End::Agreed => ("agreed", None),
                End::Undecided => ("undecided", None),
                End::Stopped => ("stopped", None),
                End::Failed(reason) => ("failed", Some(reason.clone())),
            };
            for session in &self.sessions {
                self.service.set_writer(session, false);
                // The other one has nothing to do then.
                if matches!(end, End::Stopped | End::Failed(_)) {
                    self.service.stop(session);
                }
            }
            let rounds = {
                let mut progress = self.progress();
                progress.phase = phase.into();
                progress.running = false;
                progress.round
            };
            self.publish(Some(phase));
            let ms = began.elapsed().as_millis() as u64;
            self.record(
                "end",
                json!({"outcome": phase, "problem": detail, "rounds": rounds, "ms": ms}),
            );
            let message = Message::from_session(&self.sessions[0], &self.name, self.report(&end));
            let message = match end {
                End::Stopped => message.quiet(),
                _ => message,
            };
            let _ = self.service.send(&self.parent, message, |_| {});
        });
    }

    fn report(&self, end: &End) -> String {
        let (round, commit) = {
            let progress = self.progress();
            (progress.round, progress.commit.clone())
        };
        let name = &self.name;
        let mut text = match end {
            End::Agreed => format!(
                "Review {name}: {} and {} both approve commit {} after {round} rounds.",
                self.names[0],
                self.names[1],
                &commit[..12.min(commit.len())]
            ),
            End::Undecided => format!(
                "Review {name}: no agreement after {round} rounds. Show the user both positions \
                 on each open point and ask for a decision. Do not decide yourself. Then use \
                 review-continue."
            ),
            End::Stopped => format!("Review {name} was stopped after {round} complete rounds."),
            End::Failed(reason) => format!(
                "Review {name} failed after {round} complete rounds: {reason}\nreview-continue tries again."
            ),
        };
        if commit == self.base {
            text.push_str("\n\nNo file was changed.");
        } else {
            let summary = self.tree.summary(&self.base, &commit);
            let _ = write!(
                text,
                "\n\nThe work is on branch {} and is not merged:\n{}",
                self.tree.branch(),
                summary.unwrap_or_else(|error| error)
            );
        }
        let _ = write!(text, "\n\n{}", self.open_points());
        if let Some(left_out) = checks::left_out(&self.tree) {
            let _ = write!(text, "\n\n{left_out}");
        }
        // Otherwise the reader would think that nobody found anything.
        let closed = self.findings(false);
        if !closed.is_empty() {
            let _ = write!(text, "\n\nClosed findings:{closed}");
        }
        text
    }

    fn status(&self) -> Value {
        let progress = self.progress();
        let findings = |finding: &Finding| {
            json!({
                "id": finding.id, "by": self.names[finding.by], "text": finding.text,
                "open": finding.open, "reopened": finding.reopened,
            })
        };
        json!({
            "phase": progress.phase, "round": progress.round, "limit": progress.limit,
            "branch": self.tree.branch(), "commit": progress.commit,
            "findings": progress.findings.iter().map(findings).collect::<Vec<_>>(),
            "checks": progress.checks.iter().map(Check::record).collect::<Vec<_>>(),
        })
    }
}

fn round_limit(asked: i64, default: Option<usize>) -> Result<Option<usize>, String> {
    match asked {
        0 => Ok(default),
        1..=50 => Ok(Some(asked as usize)),
        _ => Err("rounds is between 1 and 50".into()),
    }
}

/// `provider / model` without the provider, usable in a session name.
fn short(model: &str) -> String {
    let model = model.rsplit(['/', ' ']).next().unwrap_or(model);
    model
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

impl Reviews {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            runs: Runs::default(),
            joints: Joints::default(),
        }
    }
}

fn start(
    service: &Service,
    runs: &Runs,
    parent: &str,
    rounds: Option<usize>,
    arguments: Start,
) -> Result<Value, String> {
    valid_name(&arguments.name)?;
    if arguments.task.trim().is_empty() {
        return Err("give the models a task".into());
    }
    let limit = round_limit(arguments.rounds, rounds)?;
    let key = key(parent, &arguments.name);
    if lock(runs).contains_key(&key) {
        return Err("a review with this name exists; use another name".into());
    }
    let project = service.project().ok_or(NO_PROJECT)?;
    let [first, second] = arguments.models.as_slice() else {
        return Err("a review needs exactly two models".into());
    };
    let picked = [pick_model(service, first)?, pick_model(service, second)?];
    let efforts = match arguments.efforts.as_slice() {
        [] => [None, None],
        [first, second] => [
            pick_effort(Some(&picked[0]), first)?,
            pick_effort(Some(&picked[1]), second)?,
        ],
        _ => return Err("give one effort for each of the two models, or none".into()),
    };
    let checks = if arguments.checks.is_empty() {
        project.checks.keys().cloned().collect()
    } else {
        arguments.checks
    };
    if let Some(name) = checks
        .iter()
        .find(|name| !project.checks.contains_key(*name))
    {
        return Err(format!("there is no check {name:?}"));
    }
    let base = match arguments.base.as_str() {
        "" => "HEAD",
        base => base,
    };
    let trees = service.directory().ok_or("no directory")?.join(WORKTREES);
    let tree = Worktree::create(&project.path, &trees, &arguments.name, base)?;
    let commit = tree.head()?;
    let mut started: Vec<phenix_sessions::Info> = Vec::new();
    for (index, (model, effort)) in picked.iter().zip(efforts).enumerate() {
        let session = NewSession {
            parent: parent.into(),
            name: format!("{}-{}-{}", arguments.name, index + 1, short(&model.id)),
            kind: Some(KIND.into()),
            model: Some(model.id.clone()),
            effort,
            files: Files::Worktree(tree.path.clone()),
        };
        match service.start(&session) {
            Ok(info) => started.push(info),
            Err(error) => {
                for info in &started {
                    service.withdraw(&info.id);
                }
                tree.discard();
                return Err(error);
            }
        }
    }
    let [first, second] = <[_; 2]>::try_from(started).map_err(|_| "two sessions expected")?;
    let model = |info: &phenix_sessions::Info| info.model.clone().unwrap_or_default();
    let name = |info: &phenix_sessions::Info| info.display_name().to_owned();
    let run = Arc::new(Run {
        service: service.clone(),
        project: project.clone(),
        parent: parent.into(),
        name: arguments.name,
        task: arguments.task,
        names: [name(&first), name(&second)],
        models: [model(&first), model(&second)],
        sessions: [first.id, second.id],
        checks,
        tree,
        base: commit.clone(),
        progress: Mutex::new(Progress {
            phase: "starting".into(),
            running: true,
            round: 0,
            limit,
            findings: Vec::new(),
            asked: None,
            verdict: None,
            changes: Changes::default(),
            approved: [None, None],
            seen: [commit.clone(), commit.clone()],
            commit,
            checks: Vec::new(),
            checked: None,
            decisions: Vec::new(),
            assessments: Default::default(),
            stops: [None, None],
        }),
    });
    lock(runs).insert(key, run.clone());
    run.record(
        "start",
        json!({
            "parent": parent, "sessions": run.sessions, "models": run.models,
            "base": run.base, "checks": run.checks, "limit": limit,
        }),
    );
    let mut notes = Vec::new();
    if git::has_changes(&project.path) {
        notes.push("The project has uncommitted changes. The models do not see them.");
    }
    if run.checks.is_empty() {
        notes.push("There are no checks, so only the two models judge the result.");
    }
    let answer = json!({
        "started": run.names, "branch": run.tree.branch(), "rounds": limit, "notes": notes,
    });
    run.launch(None);
    Ok(answer)
}

impl SessionPlugin for Reviews {
    fn start(&self, service: &Service) -> Result<(), CallbackError> {
        changes::restore(service);
        Ok(())
    }

    fn extend(&self, context: &Context, mut parts: Parts) -> Result<Parts, CallbackError> {
        let id = context.session.id.clone();
        let runs = self.runs.clone();
        if context.session.parent.is_some() {
            match context.session.kind.as_deref() {
                Some(KIND) => {}
                Some(joint::KIND) => return joint::equip(context, &self.joints, parts),
                _ => return Ok(parts),
            }
            parts.skills.push(Skill {
                id: KIND.into(),
                description: "How two models work on one change".into(),
                instructions: REVIEWER.into(),
            });
            parts = checks::offer_checks(context, parts)?;
            parts = code::offer_code(context, parts)?;
            return offer(
                parts,
                VERDICT,
                "Judge the current state of the work. Ends your writing or reviewing turn.",
                &[
                    (
                        "approve",
                        json!({"type": "boolean", "description": "You would merge it as it is"}),
                        true,
                    ),
                    (
                        "findings",
                        texts(
                            "New problems, one text each. Start with path:line if it has a place",
                        ),
                        false,
                    ),
                    (
                        "closed",
                        texts("IDs of findings that are solved or wrong"),
                        false,
                    ),
                    (
                        "reopened",
                        texts("IDs of closed findings that still apply"),
                        false,
                    ),
                ],
                move |verdict: Verdict, _| {
                    let run = lock(&runs)
                        .values()
                        .find(|run| run.sessions.contains(&id))
                        .cloned()
                        .ok_or("this review is over")?;
                    let by = usize::from(run.sessions[1] == id);
                    let mut progress = run.progress();
                    if !progress.running {
                        return Err("this review is over".into());
                    }
                    progress.judge(by, verdict)
                },
            );
        }
        parts = joint::offer_start(context, &self.joints, parts)?;
        // Without a project there is nothing to review, but a stored
        // conversation may still contain these calls.
        let name = || ("name", text("Name of the review"), true);
        let count = json!({"type": "integer", "description": "Rounds before the user decides open points. 0: the default, or no limit"});
        let (service, rounds) = (context.service.clone(), self.options.rounds);
        parts = offer(
            parts,
            "review-start",
            "Let two models work on one change to the project: both assess the task, then one \
             writes and the other reviews, and they swap until both approve and the checks \
             pass. Returns at once; the result arrives later as a message. Use it for changes \
             that deserve a second model, not for small ones.",
            &[
                (
                    "name",
                    text("Short unique name: letters, digits, - or _"),
                    true,
                ),
                ("task", text("Everything the models need to know"), true),
                (
                    "models",
                    texts("Two model IDs from agent-models. The first one writes first"),
                    true,
                ),
                (
                    "efforts",
                    texts(
                        "How much each of the two models thinks: one of its efforts in \
                         agent-models, or \"\" for its default. Empty: both defaults",
                    ),
                    false,
                ),
                (
                    "checks",
                    texts("Names of the checks to run. Empty: all"),
                    false,
                ),
                (
                    "base",
                    text("Branch or commit to start from. Empty: HEAD"),
                    false,
                ),
                ("rounds", count.clone(), false),
            ],
            move |arguments, _| start(&service, &runs, &id, rounds, arguments),
        )?;
        let find = {
            let (runs, id) = (self.runs.clone(), context.session.id.clone());
            move |name: &str| {
                let found = lock(&runs).get(&key(&id, name)).cloned();
                found.ok_or_else(|| {
                    "no such review since this program started. The branch of an earlier one \
                     still exists: start a new review with it as base"
                        .to_owned()
                })
            }
        };
        let status = find.clone();
        parts = offer(
            parts,
            "review-status",
            "Show the phase, findings and checks of a review.",
            &[name()],
            move |Status { name }, _| Ok(status(&name)?.status()),
        )?;
        offer(
            parts,
            "review-continue",
            "Continue a review that ended, for example with the user's decision on a dispute.",
            &[
                name(),
                (
                    "decision",
                    text("What the user decided. The models must follow it"),
                    false,
                ),
                ("rounds", count, false),
            ],
            move |arguments: Continue, _| {
                let run = find(&arguments.name)?;
                let more = round_limit(arguments.rounds, rounds)?;
                {
                    let mut progress = run.progress();
                    if progress.running {
                        return Err("this review is running".into());
                    }
                    progress.running = true;
                    progress.limit = more.map(|more| progress.round + more);
                }
                let decision = Some(arguments.decision).filter(|text| !text.trim().is_empty());
                run.record("continue", json!({"decided": decision.is_some()}));
                run.launch(decision);
                Ok("continues".into())
            },
        )
    }

    fn finished(&self, context: &Context, turn: &Finished) {
        let session = context.session;
        let (Some(KIND | joint::KIND), Some(parent), Some(words)) =
            (session.kind.as_deref(), &session.parent, &turn.from_user)
        else {
            return;
        };
        let name = session.display_name();
        let answer = shorten(&turn.result.answer, ASSESSMENT);
        let words = shorten(words, ASSESSMENT);
        let text =
            format!("The user wrote to {name} directly:\n\n{words}\n\nIts answer:\n\n{answer}");
        let message = Message::from_session(&session.id, name, text).quiet();
        let _ = context.service.send(parent, message, |_| {});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress() -> Progress {
        Progress {
            phase: String::new(),
            running: true,
            round: 1,
            limit: Some(1),
            findings: Vec::new(),
            asked: None,
            verdict: None,
            changes: Changes::default(),
            approved: [None, None],
            seen: Default::default(),
            commit: "c".into(),
            checks: Vec::new(),
            checked: Some("c".into()),
            decisions: Vec::new(),
            assessments: Default::default(),
            stops: [None, None],
        }
    }

    fn verdict(approve: bool, findings: &[&str], closed: &[&str], reopened: &[&str]) -> Verdict {
        let own = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect();
        Verdict {
            approve,
            findings: own(findings),
            closed: own(closed),
            reopened: own(reopened),
        }
    }

    #[test]
    fn an_approval_needs_the_own_findings_closed() {
        let mut progress = progress();
        progress.asked = Some(0);
        assert!(
            progress
                .judge(0, verdict(true, &["broken"], &[], &[]))
                .is_err()
        );
        assert_eq!(progress.verdict, Some(false));
        assert!(progress.judge(0, verdict(true, &[], &[], &[])).is_err());
        assert!(progress.judge(0, verdict(true, &[], &["F9"], &[])).is_err());
        // The other model may approve although it does not share the finding.
        let answer = progress.judge(1, verdict(true, &[], &[], &[])).unwrap();
        // But only in its own turn.
        assert!(
            answer["approve"]
                .as_str()
                .unwrap()
                .contains("not your turn")
        );
        assert_eq!(progress.verdict, Some(false));
        progress.judge(1, verdict(true, &[], &["F1"], &[])).unwrap();
        progress
            .judge(0, verdict(false, &[], &[], &["F1"]))
            .unwrap();
        assert_eq!(progress.findings[0].reopened, 1);
        progress.judge(0, verdict(true, &[], &["F1"], &[])).unwrap();
        assert_eq!(progress.verdict, Some(true));
        assert_eq!(progress.changes.closed, ["F1", "F1"]);
        assert_eq!(progress.changes.reopened, ["F1"]);
    }

    #[test]
    fn both_must_approve_the_same_commit_and_its_checks_must_pass() {
        let mut progress = progress();
        progress.approved = [Some("c".into()), Some("b".into())];
        assert!(!progress.agreed());
        progress.approved[1] = Some("c".into());
        assert!(progress.agreed());
        progress.checked = Some("b".into());
        assert!(!progress.agreed());
        progress.checked = Some("c".into());
        progress.checks.push(Check {
            name: "test".into(),
            passed: false,
            elapsed: std::time::Duration::ZERO,
            output: String::new(),
        });
        assert!(!progress.agreed());
    }
}
