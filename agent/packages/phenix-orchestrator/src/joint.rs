//! Several models review the project together, without changing it.
//!
//! Each reviews the same areas alone. Then each gets the full reports of the
//! others and confirms or refutes every finding with evidence. What is disputed
//! gets one more round, and what stays disputed goes to whoever asked. The
//! steps are fixed here; the orchestrator only names the areas and writes the
//! result.
use crate::{
    ask::{self, Broke},
    code,
    tools::{offer, pick_effort, pick_model, shorten, text, texts, valid_name},
};
use phenix_agent::model::context::Skill;
use phenix_graph::ContractValue;
use phenix_kernel::CallbackError;
use phenix_sessions::{Context, Files, Info, Message, NewSession, Parts, Service};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Instant,
};

pub const KIND: &str = "reviewer";
const REPORT: &str = "report-findings";
const JUDGE: &str = "judge-findings";
/// Bytes of a report for another reviewer, and of one text for the orchestrator.
const WHOLE: usize = 64 * 1024;
const PASSAGE: usize = 2 * 1024;
const REVIEWERS: std::ops::RangeInclusive<usize> = 2..=4;
const AREAS: usize = 12;
const SEVERITIES: [&str; 3] = ["high", "medium", "low"];
const EXAMINED: [&str; 3] = ["fully", "partly", "no"];

/// By ID of the parent and name.
pub type Joints = Arc<Mutex<BTreeMap<String, Arc<Joint>>>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

const REVIEWER: &str = "\
You are one of several models that review the same project. You can read it, search it \
with code-search and measure it with code-size, but not change it or run it. The program \
tells you what to do in each turn and passes reports on. You cannot talk to the others.

A finding is a concrete problem or a concrete answer to the goal: name the file and line, \
what is wrong, when it happens and what follows from it. Report what you have checked in \
the files, not what is likely. Do not raise matters of taste. An area is examined only \
partly if its answer needs something that you could not do, such as running the tests.

When you judge a finding of somebody else, look at the place yourself. Confirm it only if \
you saw that it holds, refute it only with evidence against it, and say unclear if you \
cannot tell. If it is the same defect as another finding, also yours, name that one in \
same_as. Do not give in to be polite, and do not defend your own finding against \
good evidence.";

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.joint-review")]
struct Start {
    #[serde(default)]
    name: String,
    #[serde(default)]
    goal: String,
    #[serde(default)]
    areas: Vec<String>,
    #[serde(default)]
    models: Vec<String>,
    #[serde(default)]
    efforts: Vec<String>,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.joint-finding")]
struct Raised {
    #[serde(default)]
    area: String,
    #[serde(default)]
    severity: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    text: String,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.joint-area")]
struct Covered {
    #[serde(default)]
    area: String,
    #[serde(default)]
    examined: String,
    #[serde(default)]
    note: String,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.joint-report")]
struct Report {
    #[serde(default)]
    findings: Vec<Raised>,
    #[serde(default)]
    areas: Vec<Covered>,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.joint-judgement")]
struct Judgement {
    #[serde(default)]
    finding: String,
    #[serde(default)]
    verdict: String,
    #[serde(default)]
    evidence: String,
    #[serde(default)]
    same_as: String,
}

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.session.joint-judgements")]
struct Judgements {
    #[serde(default)]
    judgements: Vec<Judgement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Confirmed,
    Refuted,
    Unclear,
}

impl Verdict {
    const ALL: [(&'static str, Self); 3] = [
        ("confirmed", Self::Confirmed),
        ("refuted", Self::Refuted),
        ("unclear", Self::Unclear),
    ];

    fn as_str(self) -> &'static str {
        let named = Self::ALL.iter().find(|(_, verdict)| *verdict == self);
        named.expect("all are listed").0
    }
}

struct Opinion {
    verdict: Verdict,
    evidence: String,
    /// Given in the last round, with the other opinions at hand.
    again: bool,
}

struct Finding {
    id: String,
    by: usize,
    area: String,
    severity: String,
    title: String,
    text: String,
    /// The place in the list of an earlier finding about the same defect.
    same_as: Option<usize>,
    /// By reviewer. Its author can only have one after the last round.
    opinions: BTreeMap<usize, Opinion>,
}

/// What came out for a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Agreed,
    Disputed,
    Withdrawn,
    /// Nobody else could judge it.
    Unchecked,
}

impl Finding {
    fn result(&self) -> Outcome {
        let others = || self.opinions.iter().filter(|(by, _)| **by != self.by);
        let own = self.opinions.get(&self.by).map(|own| own.verdict);
        if own == Some(Verdict::Refuted) {
            Outcome::Withdrawn
        } else if others().next().is_none() {
            Outcome::Unchecked
        } else if own != Some(Verdict::Unclear)
            && others().all(|(_, opinion)| opinion.verdict == Verdict::Confirmed)
        {
            Outcome::Agreed
        } else {
            Outcome::Disputed
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Review,
    Check,
    Dispute,
    Over,
}

struct Progress {
    phase: Phase,
    findings: Vec<Finding>,
    /// What each reviewer says about each area.
    covered: BTreeMap<(usize, String), (String, String)>,
    /// The text of each reviewer's report.
    reports: Vec<String>,
    /// Why a reviewer does not take part any more.
    gone: Vec<Option<String>>,
}

impl Progress {
    fn new(reviewers: usize) -> Self {
        Self {
            phase: Phase::Review,
            findings: Vec::new(),
            covered: BTreeMap::new(),
            reports: vec![String::new(); reviewers],
            gone: vec![None; reviewers],
        }
    }

    fn silent_areas(&self, by: usize, areas: &[String]) -> Vec<String> {
        let silent = |area: &&String| !self.covered.contains_key(&(by, (*area).clone()));
        areas.iter().filter(silent).cloned().collect()
    }

    fn report(&mut self, by: usize, areas: &[String], report: Report) -> Result<Value, String> {
        if self.phase != Phase::Review {
            return Err("the reports are done; no new findings".into());
        }
        let named = report.findings.iter().map(|finding| &finding.area);
        let mut named = named.chain(report.areas.iter().map(|covered| &covered.area));
        if let Some(unknown) = named.find(|area| !areas.contains(area)) {
            return Err(format!(
                "nothing was recorded: there is no area {unknown:?}. The areas are: {}",
                areas.join("; ")
            ));
        }
        if report
            .findings
            .iter()
            .any(|f| f.title.trim().is_empty() || f.text.trim().is_empty())
        {
            return Err("nothing was recorded: every finding needs a title and a text".into());
        }
        let severities = report.findings.iter();
        let severities = severities.map(|finding| ("severity", &finding.severity, SEVERITIES));
        let examined = report.areas.iter();
        let examined = examined.map(|covered| ("examined", &covered.examined, EXAMINED));
        let mut choices = severities.chain(examined);
        if let Some((name, _, allowed)) =
            choices.find(|(_, given, allowed)| !allowed.contains(&given.as_str()))
        {
            return Err(format!(
                "nothing was recorded: {name} is one of {}",
                allowed.join(", ")
            ));
        }
        let unexplained = |covered: &&Covered| covered.note.trim().is_empty();
        if let Some(covered) = report.areas.iter().find(unexplained) {
            return Err(format!(
                "nothing was recorded: say in the note of {:?} what you examined, or why not",
                covered.area
            ));
        }
        let mut recorded = Vec::new();
        for finding in report.findings {
            let number = self.findings.iter().filter(|known| known.by == by).count() + 1;
            let id = format!("{}{number}", letter(by));
            recorded.push(id.clone());
            self.findings.push(Finding {
                id,
                by,
                area: finding.area,
                severity: finding.severity,
                title: finding.title,
                text: finding.text,
                same_as: None,
                opinions: BTreeMap::new(),
            });
        }
        for area in report.areas {
            self.covered
                .insert((by, area.area), (area.examined, area.note));
        }
        Ok(json!({"recorded": recorded, "areas_still_missing": self.silent_areas(by, areas)}))
    }

    /// The findings that a reviewer has to judge in this phase and has not yet.
    fn left(&self, by: usize) -> Vec<&Finding> {
        let open = |finding: &&Finding| {
            let opinion = finding.opinions.get(&by);
            match self.phase {
                Phase::Check => finding.by != by && opinion.is_none(),
                Phase::Dispute => {
                    self.contested(finding) && !opinion.is_some_and(|opinion| opinion.again)
                }
                _ => false,
            }
        };
        self.findings.iter().filter(open).collect()
    }

    /// Whether the last round is about this finding, also while it runs.
    fn contested(&self, finding: &Finding) -> bool {
        finding.result() == Outcome::Disputed || finding.opinions.values().any(|o| o.again)
    }

    /// The first finding about the same defect.
    fn first(&self, mut index: usize) -> usize {
        while let Some(earlier) = self.findings[index].same_as {
            index = earlier;
        }
        index
    }

    fn unite(&mut self, one: usize, other: usize) {
        let (one, other) = (self.first(one), self.first(other));
        if one != other {
            self.findings[one.max(other)].same_as = Some(one.min(other));
        }
    }

    /// The findings with this result, each with the later ones about the same
    /// defect and the same result.
    fn with(&self, result: Outcome) -> Vec<(&Finding, Vec<&Finding>)> {
        let mut defects: BTreeMap<usize, Vec<&Finding>> = BTreeMap::new();
        for (index, finding) in self.findings.iter().enumerate() {
            if finding.result() == result {
                defects.entry(self.first(index)).or_default().push(finding);
            }
        }
        let split = |mut same: Vec<_>| (same.remove(0), same);
        defects.into_values().map(split).collect()
    }

    fn judge(&mut self, by: usize, judgements: Vec<Judgement>) -> Result<Value, String> {
        let phase = self.phase;
        if !matches!(phase, Phase::Check | Phase::Dispute) {
            return Err("there is nothing to judge now".into());
        }
        let mut accepted = Vec::new();
        for judgement in judgements {
            let id = judgement.finding.trim().to_owned();
            let refuse = |why: &str| Err(format!("nothing was recorded: {id}: {why}"));
            let Some(index) = self.findings.iter().position(|finding| finding.id == id) else {
                return refuse("there is no such finding");
            };
            let finding = &self.findings[index];
            if phase == Phase::Check && finding.by == by {
                return refuse("this is your own finding");
            }
            if phase == Phase::Dispute && !self.contested(finding) {
                return refuse("this finding is not disputed");
            }
            let verdict = Verdict::ALL
                .iter()
                .find(|(name, _)| *name == judgement.verdict);
            let Some((_, verdict)) = verdict else {
                return refuse("the verdict is confirmed, refuted or unclear");
            };
            if judgement.evidence.trim().is_empty() {
                return refuse("give your evidence");
            }
            let same_as = match judgement.same_as.trim() {
                "" => None,
                other => match self.findings.iter().position(|finding| finding.id == other) {
                    Some(other) if other != index => Some(other),
                    _ => return refuse("same_as names another finding"),
                },
            };
            let same_as = same_as.filter(|_| *verdict == Verdict::Confirmed);
            let opinion = Opinion {
                verdict: *verdict,
                evidence: judgement.evidence,
                again: phase == Phase::Dispute,
            };
            accepted.push((index, opinion, same_as));
        }
        for (index, opinion, same_as) in accepted {
            if let Some(other) = same_as {
                self.unite(index, other);
            }
            self.findings[index].opinions.insert(by, opinion);
        }
        let left: Vec<_> = self.left(by).iter().map(|finding| &finding.id).collect();
        Ok(json!({"recorded": true, "still_to_judge": left}))
    }
}

/// A question and how to wait for its answer.
type Asked = (String, Result<ask::Answer, Broke>);

fn letter(reviewer: usize) -> char {
    char::from(b'A' + reviewer as u8)
}

pub struct Joint {
    service: Service,
    parent: String,
    name: String,
    goal: String,
    areas: Vec<String>,
    reviewers: Vec<Info>,
    /// How often somebody had stopped each session when the review began.
    stops: Vec<Option<u64>>,
    progress: Mutex<Progress>,
}

impl Joint {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        lock(&self.progress)
    }

    /// "A (name, model)"
    fn who(&self, reviewer: usize) -> String {
        let info = &self.reviewers[reviewer];
        let model = info.model.as_deref().unwrap_or("unknown model");
        format!("{} ({model})", letter(reviewer))
    }

    fn send(&self, reviewer: usize, text: &str) -> Result<ask::Answer, Broke> {
        let session = &self.reviewers[reviewer].id;
        if self.service.is_closed() || self.service.stops(session) != self.stops[reviewer] {
            return Err(Broke::Stopped);
        }
        Ok(ask::send(&self.service, &self.parent, session, text)?)
    }

    /// Ask everybody who is still there at the same time. Whoever fails is out,
    /// and the others go on.
    fn ask(&self, question: impl Fn(usize) -> Option<String>) -> Vec<Option<String>> {
        let ask = |reviewer: usize| {
            if self.progress().gone[reviewer].is_some() {
                return None;
            }
            let text = question(reviewer)?;
            let answer = self.send(reviewer, &text);
            Some((text, answer))
        };
        let asked: Vec<_> = (0..self.reviewers.len()).map(ask).collect();
        let wait = |(reviewer, asked): (usize, Option<Asked>)| {
            let (text, answer) = asked?;
            let answer = answer.and_then(|answer| ask::wait(answer, || self.send(reviewer, &text)));
            let reason = match answer {
                Ok(answer) => return Some(answer),
                Err(Broke::Stopped) => "was stopped".into(),
                Err(Broke::Failed(reason)) => format!("failed: {reason}"),
            };
            self.progress().gone[reviewer] = Some(reason);
            None
        };
        asked.into_iter().enumerate().map(wait).collect()
    }

    fn enter(&self, phase: Phase) {
        self.progress().phase = phase;
    }

    fn review(&self) {
        let mut task = format!("Goal of the review:\n{}\n\nAreas:", self.goal);
        for area in &self.areas {
            let _ = write!(task, "\n- {area}");
        }
        let _ = write!(
            task,
            "\n\nReview all areas alone. {} do the same, and later each of you checks the \
             findings of the others. Before you end the turn, call {REPORT} with every finding \
             and with what you examined in each area. Name the areas exactly as above. If you \
             could not examine one, say so: that is a result, too. Then write a short report in \
             words with what does not fit into findings.",
            match self.reviewers.len() {
                2 => "Another model will".to_owned(),
                count => format!("{} other models will", count - 1),
            }
        );
        let answers = self.ask(|_| Some(task.clone()));
        for (reviewer, answer) in answers.into_iter().enumerate() {
            self.progress().reports[reviewer] = answer.unwrap_or_default();
        }
        self.ask(|reviewer| {
            let silent = self.progress().silent_areas(reviewer, &self.areas);
            (!silent.is_empty()).then(|| {
                format!(
                    "You did not say what you examined in: {}. Call {REPORT} for that now, \
                     with findings that you did not record yet.",
                    silent.join("; ")
                )
            })
        });
    }

    /// The whole report of one reviewer, as another one gets it.
    fn whole(&self, reviewer: usize) -> String {
        let progress = self.progress();
        let mut text = format!(
            "Report of reviewer {}, word for word:\n",
            self.who(reviewer)
        );
        let findings = progress
            .findings
            .iter()
            .filter(|finding| finding.by == reviewer);
        for finding in findings {
            let Finding {
                id,
                area,
                severity,
                title,
                text: what,
                ..
            } = finding;
            let _ = write!(text, "\n{id} [{area}, {severity}] {title}\n{what}\n");
        }
        let _ = write!(text, "\n{}", progress.reports[reviewer]);
        shorten(&text, WHOLE)
    }

    fn judged(&self, question: impl Fn(usize) -> Option<String>) {
        self.ask(question);
        self.ask(|reviewer| {
            let progress = self.progress();
            let left: Vec<_> = progress
                .left(reviewer)
                .iter()
                .map(|f| f.id.clone())
                .collect();
            (!left.is_empty()).then(|| {
                format!(
                    "You did not judge {}. Call {JUDGE} for them now.",
                    left.join(", ")
                )
            })
        });
    }

    fn check(&self) {
        self.enter(Phase::Check);
        self.judged(|reviewer| {
            if self.progress().left(reviewer).is_empty() {
                return None;
            }
            let others = (0..self.reviewers.len()).filter(|other| *other != reviewer);
            let reports: Vec<_> = others
                .filter(|other| self.progress().findings.iter().any(|f| f.by == *other))
                .map(|other| self.whole(other))
                .collect();
            Some(format!(
                "Now check the findings of the others. Look at each place in the project \
                 yourself, then call {JUDGE} with a verdict and your evidence for every \
                 finding.\n\n{}",
                reports.join("\n\n---\n\n")
            ))
        });
    }

    fn dispute(&self) {
        self.enter(Phase::Dispute);
        self.judged(|reviewer| {
            let progress = self.progress();
            let left = progress.left(reviewer);
            if left.is_empty() {
                return None;
            }
            let mut text = format!(
                "These findings are disputed. Read what the others say, look again where they \
                 point to, and call {JUDGE} once more for each. For your own finding, confirmed \
                 means that you stand by it and refuted that you withdraw it. This is the last \
                 round; a dispute may stay."
            );
            for finding in left {
                let own = if finding.by == reviewer {
                    " (yours)"
                } else {
                    ""
                };
                let _ = write!(text, "\n\n{}{own}", self.describe(finding, WHOLE));
            }
            Some(text)
        });
    }

    fn describe(&self, finding: &Finding, limit: usize) -> String {
        let mut text = format!(
            "{} [{}, {}] {}, by {}\n{}",
            finding.id,
            finding.area,
            finding.severity,
            finding.title,
            self.who(finding.by),
            shorten(&finding.text, limit)
        );
        for (by, opinion) in &finding.opinions {
            let _ = write!(
                text,
                "\n- {}: {}. {}",
                self.who(*by),
                opinion.verdict.as_str(),
                shorten(&opinion.evidence, limit)
            );
        }
        text
    }

    fn run(&self) {
        let began = Instant::now();
        self.review();
        self.check();
        self.dispute();
        self.enter(Phase::Over);
        let progress = self.progress();
        let count = |result| progress.with(result).len();
        self.service.record(&json!({
            "type": "joint-review", "name": self.name, "parent": self.parent,
            "models": self.reviewers.iter().map(|info| &info.model).collect::<Vec<_>>(),
            "agreed": count(Outcome::Agreed), "disputed": count(Outcome::Disputed),
            "withdrawn": count(Outcome::Withdrawn), "unchecked": count(Outcome::Unchecked),
            "gone": progress.gone, "ms": began.elapsed().as_millis() as u64,
        }));
        let stopped = |gone: &Option<String>| gone.as_deref() == Some("was stopped");
        let quiet = progress.gone.iter().all(stopped);
        drop(progress);
        let from = &self.reviewers[0].id;
        let message = Message::from_session(from, &self.name, self.result());
        let message = if quiet { message.quiet() } else { message };
        // Fails only if nobody has the parent open.
        let _ = self.service.send(&self.parent, message, |_| {});
    }

    fn result(&self) -> String {
        let progress = self.progress();
        let mut text = format!(
            "Joint review {} is over. Goal: {}\n\nReviewers:",
            self.name, self.goal
        );
        for (reviewer, gone) in progress.gone.iter().enumerate() {
            let state = gone.as_deref().unwrap_or("took part until the end");
            let _ = write!(text, "\n- {}: {state}", self.who(reviewer));
        }
        let sections = [
            (Outcome::Agreed, "Agreed: every other reviewer confirmed it"),
            (Outcome::Disputed, "Disputed after the last round"),
            (Outcome::Withdrawn, "Withdrawn by its author"),
            (Outcome::Unchecked, "Not checked by anybody else"),
        ];
        for (result, title) in sections {
            let found = progress.with(result);
            if found.is_empty() && matches!(result, Outcome::Withdrawn | Outcome::Unchecked) {
                continue;
            }
            let _ = write!(text, "\n\n## {title}: {}", found.len());
            for (finding, same) in found {
                let _ = write!(text, "\n\n{}", self.describe(finding, PASSAGE));
                for other in same {
                    let other = self.describe(other, PASSAGE);
                    let _ = write!(text, "\n\nThe same defect, also reported: {other}");
                }
            }
        }
        text.push_str("\n\n## Coverage");
        for area in &self.areas {
            let said = |by: usize| Some((by, progress.covered.get(&(by, area.clone()))?));
            let said: Vec<_> = (0..self.reviewers.len()).filter_map(said).collect();
            let all = |wanted: &str| said.iter().all(|(_, (examined, _))| examined == wanted);
            let state = if said.is_empty() || all("no") {
                "NOT COVERED"
            } else if said.len() == self.reviewers.len() && all("fully") {
                "covered by all"
            } else {
                "PARTLY COVERED"
            };
            let _ = write!(text, "\n\n{area}: {state}");
            for (by, (examined, note)) in said {
                let note = shorten(note, PASSAGE);
                let _ = write!(text, "\n- {}: examined {examined}. {note}", letter(by));
            }
        }
        text.push_str(
            "\n\nWrite the result for the user: what is agreed, what is disputed, and what was \
             not or only partly covered. Give each finding with its severity, its file and \
             line, and when it happens. Count the same defect once. Give your own judgement of \
             each disputed finding by its evidence, and mark it as yours. Ask the user about \
             what the evidence does not settle. Name again what you could not do as the user \
             asked, such as a model or a level of effort.",
        );
        text
    }
}

fn start(
    service: &Service,
    joints: &Joints,
    parent: &str,
    arguments: Start,
) -> Result<Value, String> {
    valid_name(&arguments.name)?;
    if arguments.goal.trim().is_empty() {
        return Err("give the review a goal".into());
    }
    let mut areas = Vec::new();
    for area in arguments.areas.iter().map(|area| area.trim().to_owned()) {
        if !area.is_empty() && !areas.contains(&area) {
            areas.push(area);
        }
    }
    if areas.is_empty() || areas.len() > AREAS {
        return Err(format!("name 1 to {AREAS} areas"));
    }
    if service.project().is_none() {
        return Err("the user did not give agents a project".into());
    }
    if !REVIEWERS.contains(&arguments.models.len()) {
        let (least, most) = (REVIEWERS.start(), REVIEWERS.end());
        return Err(format!("a joint review has {least} to {most} models"));
    }
    if !arguments.efforts.is_empty() && arguments.efforts.len() != arguments.models.len() {
        return Err("give one effort for each model, or none".into());
    }
    let key = format!("{parent}/{}", arguments.name);
    if lock(joints).contains_key(&key) {
        return Err("a joint review with this name exists; use another name".into());
    }
    let mut picked = Vec::new();
    for (index, model) in arguments.models.iter().enumerate() {
        let model = pick_model(service, model)?;
        let wanted = arguments.efforts.get(index).map_or("", String::as_str);
        let effort = pick_effort(Some(&model), wanted)?;
        picked.push((model, effort));
    }
    let mut reviewers: Vec<Info> = Vec::new();
    for (index, (model, effort)) in picked.into_iter().enumerate() {
        let session = NewSession {
            parent: parent.into(),
            name: format!("{}-{}", arguments.name, letter(index)),
            kind: Some(KIND.into()),
            model: Some(model.id),
            effort,
            files: Files::Project,
        };
        let info = service.start(&session).inspect_err(|_| {
            for started in &reviewers {
                let _ = service.close_session(&started.id);
            }
        })?;
        reviewers.push(info);
    }
    let joint = Arc::new(Joint {
        service: service.clone(),
        parent: parent.into(),
        name: arguments.name,
        goal: arguments.goal,
        areas,
        stops: reviewers
            .iter()
            .map(|info| service.stops(&info.id))
            .collect(),
        progress: Mutex::new(Progress::new(reviewers.len())),
        reviewers,
    });
    lock(joints).insert(key, joint.clone());
    let named = |info: &Info| json!({"name": info.name, "model": info.model});
    let answer = json!({
        "started": joint.reviewers.iter().map(named).collect::<Vec<_>>(), "areas": joint.areas,
    });
    thread::spawn(move || joint.run());
    Ok(answer)
}

pub fn offer_start(
    context: &Context,
    joints: &Joints,
    parts: Parts,
) -> Result<Parts, CallbackError> {
    let (service, joints) = (context.service.clone(), joints.clone());
    let parent = context.session.id.clone();
    offer(
        parts,
        "joint-review",
        "Let 2 to 4 models review or assess the project together, without changing it. Phenix \
         runs fixed steps: each reviews all areas alone, each checks the findings of the \
         others with evidence, and disputed findings get one more round. Returns at once; the \
         agreed and disputed findings and the coverage arrive later as one message. Prefer it \
         to directing reviewers yourself.",
        &[
            (
                "name",
                text("Short unique name: letters, digits, - or _"),
                true,
            ),
            (
                "goal",
                text("What the review is for, with the context and limits that the models need"),
                true,
            ),
            (
                "areas",
                texts(
                    "Separate parts of the goal, such as \"error handling\". All models cover all",
                ),
                true,
            ),
            ("models", texts("2 to 4 model IDs from agent-models"), true),
            (
                "efforts",
                texts(
                    "How much each model thinks: one of its efforts in agent-models, or \"\" for \
                     its default. Empty: all defaults",
                ),
                false,
            ),
        ],
        move |arguments, _| start(&service, &joints, &parent, arguments),
    )
}

/// What a reviewer gets.
pub fn equip(context: &Context, joints: &Joints, mut parts: Parts) -> Result<Parts, CallbackError> {
    parts.skills.push(Skill {
        id: KIND.into(),
        description: "How several models review a project together".into(),
        instructions: REVIEWER.into(),
    });
    parts = code::offer_code(context, parts)?;
    let find = {
        let (joints, id) = (joints.clone(), context.session.id.clone());
        move || {
            let joints = lock(&joints);
            joints
                .values()
                .find_map(|joint| {
                    let own = joint.reviewers.iter().position(|info| info.id == id)?;
                    Some((joint.clone(), own))
                })
                .ok_or("this review is over")
        }
    };
    let schema = |description: &str, properties: Value, required: &[&str]| {
        json!({
            "type": "array", "description": description,
            "items": {
                "type": "object", "properties": properties, "required": required,
                "additionalProperties": false,
            },
        })
    };
    let area = || text("One of the areas, exactly as given");
    let findings = schema(
        "Every problem that you found and checked",
        json!({
            "area": area(), "title": text("One line"),
            "severity": {"type": "string", "enum": SEVERITIES},
            "text": text(
                "path:line, what is wrong, when it happens, what follows from it, and how you know",
            ),
        }),
        &["area", "severity", "title", "text"],
    );
    let areas = schema(
        "One entry for each area",
        json!({
            "area": area(), "examined": {"type": "string", "enum": EXAMINED},
            "note": text("What you examined, or why you could not"),
        }),
        &["area", "examined", "note"],
    );
    let found = find.clone();
    parts = offer(
        parts,
        REPORT,
        "Record your findings and what you examined. You can call it several times; it adds.",
        &[("findings", findings, true), ("areas", areas, true)],
        move |report: Report, _| {
            let (joint, by) = found()?;
            joint.progress().report(by, &joint.areas, report)
        },
    )?;
    let names: Vec<_> = Verdict::ALL.iter().map(|(name, _)| name).collect();
    let judgements = schema(
        "One entry for each finding",
        json!({
            "finding": text("Its ID, such as B2"),
            "verdict": {"type": "string", "enum": names},
            "evidence": text("What you saw in the files, with path:line"),
            "same_as": text("ID of another finding about the same defect, if there is one"),
        }),
        &["finding", "verdict", "evidence"],
    );
    offer(
        parts,
        JUDGE,
        "Judge findings when the program asks you to. A later judgement replaces an earlier one.",
        &[("judgements", judgements, true)],
        move |Judgements { judgements }, _| {
            let (joint, by) = find()?;
            joint.progress().judge(by, judgements)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raised(area: &str) -> Report {
        Report {
            findings: vec![Raised {
                area: area.into(),
                severity: "high".into(),
                title: "t".into(),
                text: "x".into(),
            }],
            areas: vec![Covered {
                area: area.into(),
                examined: "fully".into(),
                note: "all".into(),
            }],
        }
    }

    fn judgement(finding: &str, verdict: &str) -> Vec<Judgement> {
        vec![Judgement {
            finding: finding.into(),
            verdict: verdict.into(),
            evidence: "f:1".into(),
            same_as: String::new(),
        }]
    }

    #[test]
    fn a_dispute_ends_when_somebody_is_convinced() {
        let areas = ["one".to_owned(), "two".to_owned()];
        let mut progress = Progress::new(3);
        assert!(progress.report(0, &areas, raised("three")).is_err());
        let answer = progress.report(0, &areas, raised("one")).unwrap();
        assert_eq!(
            answer,
            json!({"recorded": ["A1"], "areas_still_missing": ["two"]})
        );
        progress.report(1, &areas, raised("two")).unwrap();
        assert!(progress.judge(1, judgement("A1", "refuted")).is_err());

        progress.phase = Phase::Check;
        assert!(progress.report(0, &areas, raised("one")).is_err());
        assert_eq!(progress.findings[0].result(), Outcome::Unchecked);
        for (finding, verdict) in [("A1", "confirmed"), ("B1", "maybe"), ("C1", "refuted")] {
            assert!(progress.judge(0, judgement(finding, verdict)).is_err());
        }
        progress.judge(0, judgement("B1", "confirmed")).unwrap();
        progress.judge(1, judgement("A1", "refuted")).unwrap();
        let answer = progress.judge(2, judgement("A1", "confirmed")).unwrap();
        assert_eq!(answer["still_to_judge"], json!(["B1"]));
        progress.judge(2, judgement("B1", "confirmed")).unwrap();
        assert_eq!(progress.findings[0].result(), Outcome::Disputed);
        assert_eq!(progress.findings[1].result(), Outcome::Agreed);

        progress.phase = Phase::Dispute;
        assert!(progress.judge(0, judgement("B1", "refuted")).is_err());
        assert_eq!(progress.left(0).len(), 1);
        // The others still say something about a finding that is settled now.
        progress.judge(1, judgement("A1", "confirmed")).unwrap();
        assert_eq!(progress.findings[0].result(), Outcome::Agreed);
        assert_eq!(progress.left(2).len(), 1);
        progress.judge(0, judgement("A1", "refuted")).unwrap();
        assert_eq!(progress.findings[0].result(), Outcome::Withdrawn);
        assert!(progress.left(0).is_empty());
    }

    #[test]
    fn the_same_defect_counts_once() {
        let areas = ["one".to_owned()];
        let mut progress = Progress::new(3);
        for by in 0..3 {
            progress.report(by, &areas, raised("one")).unwrap();
        }
        progress.phase = Phase::Check;
        let same = |finding: &str, same_as: &str| {
            let mut judgements = judgement(finding, "confirmed");
            judgements[0].same_as = same_as.into();
            judgements
        };
        assert!(progress.judge(0, same("B1", "B1")).is_err());
        assert!(progress.judge(0, same("B1", "B2")).is_err());
        progress.judge(0, same("C1", "B1")).unwrap();
        progress.judge(1, same("C1", "A1")).unwrap();
        // Everybody says so, in a circle.
        progress.judge(1, same("A1", "B1")).unwrap();
        progress.judge(2, judgement("A1", "confirmed")).unwrap();
        progress.judge(2, judgement("B1", "refuted")).unwrap();
        let agreed = progress.with(Outcome::Agreed);
        assert_eq!(agreed.len(), 1);
        assert_eq!(
            (agreed[0].0.id.as_str(), agreed[0].1[0].id.as_str()),
            ("A1", "C1")
        );
        assert_eq!(progress.with(Outcome::Disputed).len(), 1);
    }
}
