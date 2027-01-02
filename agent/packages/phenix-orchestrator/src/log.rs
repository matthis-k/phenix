//! Records what sessions do, and shows where work was done twice. The log has
//! no messages except the task-related texts that a review records: findings. Other
//! plugins add their own records, such as each use of a skill.
use phenix_kernel::CallbackError;
use phenix_launcher::{Command, Error, clap};
use phenix_sessions::{Event, Info, Listener, Next, Origin, Outcome, Service, SessionPlugin, now};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, Mutex, PoisonError},
};

const DIRECTORY: &str = "log";

pub struct Log;

impl SessionPlugin for Log {
    fn start(&self, service: &Service) -> Result<(), CallbackError> {
        let Some(directory) = service.directory() else {
            return Ok(());
        };
        let directory = directory.join(DIRECTORY);
        fs::create_dir_all(&directory)?;
        let name = format!("{:013}-{}.jsonl", now(), std::process::id());
        service.listen(Arc::new(Recorder {
            path: directory.join(name),
            state: Mutex::default(),
        }));
        Ok(())
    }
}

#[derive(Default)]
struct State {
    /// Opened with the first record, so that an unused program leaves no file.
    file: Option<File>,
    /// The recorded description of each session.
    known: BTreeMap<String, Value>,
    /// Who wrote the messages of the running turn.
    from: BTreeMap<String, Vec<Value>>,
}

struct Recorder {
    path: PathBuf,
    state: Mutex<State>,
}

impl Recorder {
    /// Logging never disturbs the work, so a write that fails is lost.
    fn write(&self, state: &mut State, mut record: Value) {
        record["time"] = now().into();
        if state.file.is_none() {
            let mut options = OpenOptions::new();
            options.create(true).append(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            state.file = options.open(&self.path).ok();
        }
        if let Some(file) = &mut state.file {
            let _ = file.write_all(format!("{record}\n").as_bytes());
        }
    }

    fn with(&self, act: impl FnOnce(&mut State)) {
        act(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

impl Listener for Recorder {
    fn event(&self, session: &str, event: &Event) {
        match event {
            Event::Started(messages) => self.with(|state| {
                let from = messages.iter().map(|message| match &message.origin {
                    Origin::User => "user".into(),
                    Origin::Session { id, .. } => id.clone().into(),
                });
                state.from.insert(session.into(), from.collect());
            }),
            Event::Ended(result) => self.with(|state| {
                let (outcome, problem) = match &result.outcome {
                    Outcome::Complete => ("complete", None),
                    Outcome::Cancelled => ("cancelled", None),
                    Outcome::Failed(problem) => ("failed", Some(problem.message.clone())),
                };
                let stats = &result.stats;
                let usage = &stats.usage;
                let record = json!({
                    "type": "turn", "session": session, "from": state.from.remove(session),
                    "outcome": outcome, "problem": problem, "tools": stats.tool_calls,
                    "failed_tools": stats.failed_tools, "tokens": stats.tokens,
                    "responses": stats.responses, "input": usage.input_tokens,
                    "cached": usage.cached_input_tokens, "cache_written": usage.cache_write_tokens,
                    "output": usage.output_tokens, "thinking": usage.reasoning_tokens,
                    "ms": stats.elapsed.as_millis() as u64,
                });
                self.write(state, record);
            }),
            Event::Limited(limited) => self.with(|state| {
                let (next, model) = match &limited.next {
                    Next::Model(model) => ("model", model.clone()),
                    Next::Wait => ("wait", None),
                };
                let record = json!({
                    "type": "limit", "session": session, "limited": limited.model,
                    "problem": limited.problem, "next": next, "model": model,
                });
                self.write(state, record);
            }),
            _ => {}
        }
    }

    fn changed(&self, session: &Info) {
        let record = json!({
            "type": "session", "session": session.id, "parent": session.parent,
            "name": session.name, "kind": session.kind, "model": session.model,
        });
        self.with(|state| {
            if state.known.get(&session.id) != Some(&record) {
                state.known.insert(session.id.clone(), record.clone());
                self.write(state, record);
            }
        });
    }

    fn record(&self, record: &Value) {
        self.with(|state| self.write(state, record.clone()));
    }
}

#[derive(clap::Args)]
#[command(about = "Show where models did work twice in reviews")]
struct ChurnArgs {
    /// Private directory with the stored sessions.
    #[arg(long, value_name = "PATH")]
    session_root: PathBuf,
    /// Show only reviews whose name contains this.
    name: Option<String>,
    /// Print the summaries as JSON.
    #[arg(long)]
    json: bool,
}

pub fn command() -> Command {
    let clap = clap::Command::new("churn");
    Command::with_args(clap, |args: ChurnArgs, _| churn(&args))
}

fn churn(args: &ChurnArgs) -> Result<ExitCode, Error> {
    let records = read(&args.session_root.join(DIRECTORY))?;
    let mut runs = summarize(&records);
    if let Some(name) = &args.name {
        runs.retain(|run| run["name"].as_str().is_some_and(|text| text.contains(name)));
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&runs)?);
    } else if runs.is_empty() {
        println!("No reviews are recorded.");
    } else {
        for run in &runs {
            print!("{}", render(run));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Every record, oldest first. A line that was cut off is skipped.
fn read(directory: &Path) -> Result<Vec<Value>, Error> {
    let mut paths: Vec<_> = match fs::read_dir(directory) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error.into()),
    };
    paths.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "jsonl")
    });
    paths.sort();
    let mut records = Vec::new();
    for path in paths {
        for line in BufReader::new(File::open(path)?).lines() {
            records.extend(serde_json::from_str::<Value>(&line?));
        }
    }
    Ok(records)
}

fn count(value: &Value) -> u64 {
    value.as_u64().unwrap_or(0)
}

fn length(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

/// One summary for each review, oldest first.
fn summarize(records: &[Value]) -> Vec<Value> {
    let mut runs: Vec<(String, Vec<&Value>)> = Vec::new();
    for record in records.iter().filter(|record| record["type"] == "review") {
        let id = record["run"].as_str().unwrap_or_default();
        match runs.iter_mut().find(|(known, _)| known == id) {
            Some((_, records)) => records.push(record),
            None => runs.push((id.into(), vec![record])),
        }
    }
    runs.into_iter()
        .map(|(id, records)| summary(&id, &records))
        .collect()
}

fn summary(id: &str, records: &[&Value]) -> Value {
    let of = |event: &'static str| {
        records
            .iter()
            .filter(move |record| record["event"] == event)
    };
    let rounds: Vec<_> = of("round").collect();
    let sum = |key: &str| rounds.iter().map(|round| count(&round[key])).sum::<u64>();
    let mut models: BTreeMap<&str, Value> = BTreeMap::new();
    let mut reopened: BTreeMap<&str, u64> = BTreeMap::new();
    let mut texts: BTreeMap<&str, &str> = BTreeMap::new();
    let mut idle = Vec::new();
    for round in &rounds {
        let writer = round["writer"].as_str().unwrap_or("unknown");
        let model = models.entry(writer).or_insert_with(|| json!({}));
        for key in ["added", "removed", "rewrote_other", "rewrote_own"] {
            model[key] = (count(&model[key]) + count(&round[key])).into();
        }
        for finding in round["raised"].as_array().into_iter().flatten() {
            let text = finding["text"].as_str().unwrap_or_default();
            texts.insert(finding["id"].as_str().unwrap_or_default(), text);
            let by = finding["by"].as_str().unwrap_or("unknown");
            let model = models.entry(by).or_insert_with(|| json!({}));
            model["raised"] = (count(&model["raised"]) + 1).into();
        }
        for id in round["reopened"].as_array().into_iter().flatten() {
            *reopened.entry(id.as_str().unwrap_or_default()).or_default() += 1;
        }
        // The first round has nothing to close.
        if round["changed"] == true && count(&round["round"]) > 1 && length(&round["closed"]) == 0 {
            idle.push(round["round"].clone());
        }
    }
    let returned: Vec<_> = reopened
        .iter()
        .map(|(id, times)| json!({"id": id, "times": times, "text": texts.get(id)}))
        .collect();
    let end = of("end").next_back();
    let added = sum("added");
    let twice = sum("rewrote_other") + sum("rewrote_own");
    json!({
        "run": id, "name": records[0]["name"],
        "outcome": end.map_or(json!("not finished"), |end| end["outcome"].clone()),
        "rounds": rounds.len(), "added": added, "removed": sum("removed"),
        "rewritten": twice,
        "rewritten_uncounted": rounds.iter().find_map(|round| round["uncounted"].as_str()),
        "rewritten_percent": (twice * 100).checked_div(added).unwrap_or(0),
        "models": models, "findings_that_came_back": returned,
        "rounds_that_closed_nothing": idle,
        "failed_checks": rounds.iter().flat_map(|round| round["checks"].as_array())
            .flatten().filter(|check| check["passed"] == false).count(),
        "ms": sum("ms"), "tokens": sum("tokens"),
    })
}

fn render(run: &Value) -> String {
    let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut text = format!(
        "{} ({}): {} after {} rounds, {} min, {} tokens\n",
        word(&run["name"]),
        word(&run["run"]),
        word(&run["outcome"]),
        run["rounds"],
        count(&run["ms"]) / 60_000,
        run["tokens"],
    );
    let _ = writeln!(
        text,
        "  {} lines added, {} removed. {} lines were written in the review and replaced \
         later ({} % of the added ones)",
        run["added"], run["removed"], run["rewritten"], run["rewritten_percent"]
    );
    if let Some(error) = run["rewritten_uncounted"].as_str() {
        let _ = writeln!(text, "  not all replaced lines could be counted: {error}");
    }
    for (model, numbers) in run["models"].as_object().into_iter().flatten() {
        let _ = writeln!(
            text,
            "  {model}: +{} -{}, replaced {} lines of the other model and {} own, raised {} \
             findings",
            count(&numbers["added"]),
            count(&numbers["removed"]),
            count(&numbers["rewrote_other"]),
            count(&numbers["rewrote_own"]),
            count(&numbers["raised"]),
        );
    }
    for finding in run["findings_that_came_back"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let _ = writeln!(
            text,
            "  came back {} times: {} {}",
            finding["times"],
            word(&finding["id"]),
            word(&finding["text"])
        );
    }
    if length(&run["rounds_that_closed_nothing"]) > 0 {
        let _ = writeln!(
            text,
            "  rounds that changed code without closing a finding: {}",
            run["rounds_that_closed_nothing"]
        );
    }
    if count(&run["failed_checks"]) > 0 {
        let _ = writeln!(text, "  failed checks: {}", run["failed_checks"]);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_adds_up_rounds_and_names_what_came_back() {
        let review = |event: &str, mut fields: Value| {
            fields["type"] = "review".into();
            fields["run"] = "r-1".into();
            fields["name"] = "r".into();
            fields["event"] = event.into();
            fields
        };
        let records = [
            review("start", json!({})),
            json!({"type": "turn"}),
            review(
                "round",
                json!({
                    "round": 1, "writer": "a", "added": 10, "changed": true,
                    "raised": [{"id": "F1", "by": "b", "text": "wrong"}], "closed": [],
                }),
            ),
            review(
                "round",
                json!({
                    "round": 2, "writer": "b", "added": 10, "removed": 5, "rewrote_other": 5,
                    "changed": true, "closed": [], "reopened": ["F1"],
                    "checks": [{"passed": false}],
                }),
            ),
            review("end", json!({"outcome": "undecided"})),
        ];
        let runs = summarize(&records);
        assert_eq!(runs.len(), 1);
        let run = &runs[0];
        assert_eq!(run["rewritten_percent"], 25);
        assert_eq!(run["models"]["b"]["rewrote_other"], 5);
        assert_eq!(run["models"]["b"]["raised"], 1);
        assert_eq!(run["findings_that_came_back"][0]["text"], "wrong");
        assert_eq!(run["rounds_that_closed_nothing"], json!([2]));
        assert_eq!(run["failed_checks"], 1);
        assert!(render(run).contains("undecided after 2 rounds"));
    }
}
