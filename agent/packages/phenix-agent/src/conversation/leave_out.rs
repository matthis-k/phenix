//! Leaving old tool results out of what the model sees. The journal keeps them.
use super::TurnRecord;
use crate::{ToolOutcome, tools::ToolValue};

/// A note is not much shorter than a result below this size.
const SMALL: usize = 1000;

fn text(outcome: &ToolOutcome) -> Option<&str> {
    match outcome {
        ToolOutcome::Succeeded { output } => output.as_text().filter(|text| text.len() > SMALL),
        ToolOutcome::Failed { .. } => None,
    }
}

/// How many of the oldest turns give up their long results.
///
/// The results of the latest turn always stay, because the next one is often
/// about them. Those before it leave together once they exceed `limit` bytes.
/// Every change makes the provider read the rest of the conversation again, so
/// few large steps are cheaper than many small ones. The answer depends only on
/// the turns: it is the same after a restart.
fn turns_without_results(turns: &[TurnRecord], limit: usize) -> usize {
    let (mut without, mut waiting) = (0, 0);
    let older = turns.len().saturating_sub(1);
    for (index, turn) in turns[..older].iter().enumerate() {
        let results = turn.tools.iter().filter_map(|tool| text(&tool.outcome));
        waiting += results.map(str::len).sum::<usize>();
        if waiting > limit {
            (without, waiting) = (index + 1, 0);
        }
    }
    without
}

/// Replace old results with a note that names them as `TURN.CALL`, both counted
/// from 1 in the whole conversation. `turns` must be all of it.
pub(super) fn leave_out(turns: &mut [TurnRecord], limit: usize) {
    let without = turns_without_results(turns, limit);
    for (turn, record) in turns[..without].iter_mut().enumerate() {
        for (call, tool) in record.tools.iter_mut().enumerate() {
            let Some(size) = text(&tool.outcome).map(str::len) else {
                continue;
            };
            let note = format!(
                "[Phenix left out this old result of {size} bytes. Its ID is {}.{}.]",
                turn + 1,
                call + 1
            );
            tool.outcome = ToolOutcome::Succeeded {
                output: ToolValue::new(&note),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ToolCall, conversation::ToolExchange};

    fn turn(results: &[&str]) -> TurnRecord {
        let exchange = |result: &&str| ToolExchange {
            position: 0,
            call: ToolCall {
                name: "read".into(),
                arguments: ToolValue::new(&"file".to_owned()),
                environment: "local".into(),
            },
            outcome: ToolOutcome::Succeeded {
                output: ToolValue::new(&(*result).to_owned()),
            },
        };
        TurnRecord {
            prompt: "prompt".into(),
            images: Vec::new(),
            assistant: String::new(),
            tools: results.iter().map(exchange).collect(),
        }
    }

    #[test]
    fn old_results_leave_in_groups_and_the_latest_turn_keeps_its_own() {
        let long = "x".repeat(2000);
        let all = vec![turn(&["short", &long]); 8];
        let mut before: Vec<TurnRecord> = Vec::new();
        let mut changes = Vec::new();
        for count in 1..=all.len() {
            let mut seen = all[..count].to_vec();
            leave_out(&mut seen, 5000);
            assert_eq!(seen[count - 1], all[count - 1]);
            if seen[..count - 1] != before {
                changes.push(count);
            }
            before = seen;
        }
        // Three results of 2,000 bytes exceed the limit.
        assert_eq!(changes, [4, 7]);
        let output = |turn: usize, call: usize| {
            let outcome = &before[turn].tools[call].outcome;
            outcome.output().unwrap().as_text().unwrap()
        };
        assert_eq!(output(5, 0), "short");
        assert!(output(5, 1).ends_with("Its ID is 6.2.]"));
        assert_eq!(output(6, 1), long);
    }
}
