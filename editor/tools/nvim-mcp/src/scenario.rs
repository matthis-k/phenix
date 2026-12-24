//! Scenario files: a chain of steps that is played without an agent.

use crate::chain::{run, see, Shot, Step, View};
use crate::editor::{script, Editor, Open};
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What `scenario.lua` makes of a file.
#[derive(Deserialize)]
struct Written {
    name: String,
    steps: Vec<WrittenStep>,
    #[serde(default)]
    open: Open,
}

#[derive(Deserialize)]
struct WrittenStep {
    step: Value,
    line: usize,
}

pub struct Scenario {
    name: String,
    open: Open,
    steps: Vec<Step>,
    /// Where each step is in the file.
    lines: Vec<usize>,
}

pub struct Failure {
    line: usize,
    problem: String,
    /// The last screen, unless the editor is gone.
    pub screen: Option<Shot>,
}

pub struct Report {
    file: PathBuf,
    name: String,
    time: Duration,
    /// What `look` steps saw, with their line in the file.
    pub looks: Vec<(usize, Shot)>,
    pub failure: Option<Failure>,
}

impl Report {
    pub fn summary(&self) -> String {
        let (name, file) = (&self.name, self.file.display());
        match &self.failure {
            None => format!("PASS {name} ({:.1} s)", self.time.as_secs_f64()),
            Some(failure) => format!("FAIL {name}\n{file}:{}: {}", failure.line, failure.problem),
        }
    }
}

pub async fn read(program: &Path, file: &Path) -> Result<Scenario, String> {
    let at = |e: String| format!("{}: {e}", file.display());
    // The script runs elsewhere, so the path has to be complete.
    let path = file.canonicalize().map_err(|e| at(e.to_string()))?;
    let data = script(program, include_str!("lua/scenario.lua"), &path)
        .await
        .map_err(at)?;
    parse(&data).map_err(at)
}

fn parse(data: &str) -> Result<Scenario, String> {
    let written: Written = serde_json::from_str(data).map_err(|e| e.to_string())?;
    if written.open.personal || written.open.directory.is_some() {
        return Err("a scenario runs the same everywhere; use `files` instead of `personal` or `directory`".into());
    }
    let mut lines = vec![];
    let mut steps = vec![];
    for WrittenStep { step, line } in written.steps {
        steps.push(serde_json::from_value(step).map_err(|e| format!("line {line}: {e}"))?);
        lines.push(line);
    }
    let checks = |step: &Step| matches!(step, Step::WaitFor { .. } | Step::Expect { .. });
    if !steps.iter().any(checks) {
        return Err("a scenario needs an `expect` or a `wait_for`, or it tests nothing".into());
    }
    Ok(Scenario {
        name: written.name,
        open: written.open,
        steps,
        lines,
    })
}

/// Play a file in a fresh editor. An error means that it could not be played.
pub async fn play(program: &Path, file: &Path, fonts: &[PathBuf], pictures: bool) -> Result<Report, String> {
    let mut scenario = read(program, file).await?;
    if !pictures {
        for step in &mut scenario.steps {
            if let Step::Look { text_only, .. } = step {
                *text_only = true;
            }
        }
    }
    let start = Instant::now();
    let editor = Editor::start(program, &scenario.open).await?;
    let outcome = run(&editor, &scenario.steps, fonts).await;
    let failure = match outcome.problem {
        None => None,
        Some(problem) => {
            let view = View {
                window: None,
                buffer: None,
                text_only: !pictures,
            };
            let screen = if editor.has_exited() {
                None
            } else {
                see(&editor, &view, fonts).await.ok()
            };
            // The step after the last one that worked.
            let line = scenario.lines.get(outcome.done).copied().unwrap_or_default();
            Some(Failure { line, problem, screen })
        }
    };
    editor.close().await;
    let looks = outcome.looks.into_iter();
    Ok(Report {
        file: file.to_owned(),
        name: scenario.name,
        time: start.elapsed(),
        looks: looks.map(|(index, shot)| (scenario.lines[index], shot)).collect(),
        failure,
    })
}

/// The scenario files that a path names: itself, or those in the directory.
pub fn files(path: &Path) -> Result<Vec<PathBuf>, String> {
    if !path.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let entries = std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|extension| extension == "lua"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("{}: there are no scenarios", path.display()));
    }
    Ok(files)
}

/// Write the pictures of a report to a directory of its own.
pub fn save_pictures(report: &Report, directory: &Path) -> std::io::Result<()> {
    let directory = directory.join(report.file.file_stem().unwrap_or_default());
    std::fs::create_dir_all(&directory)?;
    let looks = report.looks.iter().map(|(line, shot)| (format!("line-{line}"), shot));
    let failure = report.failure.iter().filter_map(|failure| failure.screen.as_ref());
    for (name, shot) in looks.chain(failure.map(|shot| ("failure".to_owned(), shot))) {
        if let Some(png) = &shot.png {
            std::fs::write(directory.join(format!("{name}.png")), png)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse;

    fn problem(steps: &str, open: &str) -> String {
        parse(&format!(r#"{{"name": "x", "steps": [{steps}], "open": {open}}}"#))
            .err()
            .unwrap_or_default()
    }

    #[test]
    fn a_scenario_that_cannot_fail_or_travel_is_refused() {
        let wait = r#"{"line": 3, "step": {"do": "wait", "ms": 1}}"#;
        let expect = r#"{"line": 4, "step": {"do": "expect", "that": {"type": "mode", "mode": "normal"}}}"#;
        assert_eq!(problem(expect, "{}"), "");
        assert!(problem(wait, "{}").contains("tests nothing"));
        assert!(problem(expect, r#"{"personal": true}"#).contains("everywhere"));
        assert!(problem(expect, r#"{"directory": "/srv"}"#).contains("everywhere"));
    }

    #[test]
    fn a_wrong_field_is_named_with_its_line() {
        let step = r#"{"line": 7, "step": {"do": "keys", "keys": "x", "intervall_ms": 5}}"#;
        let problem = problem(step, "{}");
        assert!(
            problem.contains("line 7") && problem.contains("intervall_ms"),
            "{problem}"
        );
    }
}
