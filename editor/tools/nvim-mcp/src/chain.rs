//! Steps that use an editor as a person would, and running them in order.

use crate::condition::{listen, stop_listening, Condition};
use crate::editor::{check_size, Editor, HANDLED};
use crate::picture::Painter;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;
use tokio::time::{sleep, Instant};

const LONGEST_WAIT: f64 = 300.0;

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// What to show of the screen, and how.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// Only this window with its border; 0 is the current one. See `inspect`.
    pub window: Option<u64>,
    /// Only the window that shows this buffer.
    pub buffer: Option<u64>,
    /// Return text alone, without a picture.
    #[serde(default)]
    pub text_only: bool,
    /// Save the picture to a file and return only its path and size. For when the
    /// person wants to see it and you do not need to.
    #[serde(default)]
    pub save: bool,
}

/// The whole screen without a picture.
pub const TEXT: View = View {
    window: None,
    buffer: None,
    text_only: true,
    save: false,
};

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Press keys in Neovim's notation: `:Phenix auth<CR>`, `<Esc>`, `<C-w>j`, `<Space>e`.
    /// A literal `<` is `<lt>`.
    Keys {
        keys: String,
        /// Pause after each key, to type at a person's pace: 100 is usual.
        /// Default: all at once.
        interval_ms: Option<u64>,
    },
    /// Type text exactly as written. A line break presses Enter.
    Type {
        text: String,
        /// As for `keys`.
        interval_ms: Option<u64>,
    },
    /// Also return the screen as it is at this point. Fields as for the `look` tool.
    Look {
        window: Option<u64>,
        buffer: Option<u64>,
        #[serde(default)]
        text_only: bool,
        #[serde(default)]
        save: bool,
    },
    /// Click a screen position, or text that is on the screen once.
    Click {
        /// [column, row], counted from 0.
        at: Option<(usize, usize)>,
        text: Option<String>,
        button: Option<Button>,
    },
    /// Turn the mouse wheel at a position: [column, row].
    Scroll {
        at: (usize, usize),
        direction: Direction,
        /// Wheel notches. Default: 1.
        times: Option<u8>,
    },
    /// Change the screen size: [columns, rows]. Not in an attached editor.
    Resize { size: (u32, u32) },
    /// Wait until something holds. Fails if that takes too long.
    WaitFor {
        #[serde(rename = "for")]
        condition: Condition,
        /// Wait until it no longer holds. Not for events.
        #[serde(default)]
        not: bool,
        /// Default: 10.
        seconds: Option<f64>,
    },
    /// Check that something holds now. Fails if it does not.
    Expect {
        that: Condition,
        /// Expect that it does not hold.
        #[serde(default)]
        not: bool,
    },
    /// Run Lua inside Neovim, to set something up. Fails if it raises an error.
    Lua { code: String },
    /// Let time pass. Prefer `wait_for`.
    Wait { ms: u64 },
}

/// The screen or a part of it at one moment.
pub struct Shot {
    pub text: String,
    pub png: Option<Vec<u8>>,
    /// The picture is for the person, not for the agent.
    pub save: bool,
}

#[derive(Default)]
pub struct Outcome {
    /// How many steps succeeded.
    pub done: usize,
    /// Why the next one did not.
    pub problem: Option<String>,
    /// What `look` steps saw, with the index of the step.
    pub looks: Vec<(usize, Shot)>,
}

pub async fn see(editor: &Editor, view: &View, fonts: &[PathBuf]) -> Result<Shot, String> {
    if view.save && view.text_only {
        return Err("name either `save` or `text_only`".into());
    }
    let part = editor.part(view.window, view.buffer).await?;
    let screen = editor.screen();
    let shown = part.as_ref().unwrap_or(&screen);
    let png = if view.text_only {
        None
    } else {
        Some(Painter::new(fonts)?.paint(shown)?)
    };
    Ok(Shot {
        text: shown.text(),
        png,
        save: view.save,
    })
}

/// Run steps in order, up to the first that fails or ends the editor.
pub async fn run(editor: &Editor, steps: &[Step], fonts: &[PathBuf]) -> Outcome {
    let mut outcome = Outcome::default();
    let conditions = steps.iter().filter_map(|step| match step {
        Step::WaitFor { condition, .. } | Step::Expect { that: condition, .. } => Some(condition),
        _ => None,
    });
    let listening = match listen(editor, conditions).await {
        Ok(listening) => listening,
        Err(e) => {
            outcome.problem = Some(format!("cannot listen for events: {e}"));
            return outcome;
        }
    };
    for (index, wanted) in steps.iter().enumerate() {
        let result = match wanted {
            Step::Look {
                window,
                buffer,
                text_only,
                save,
            } => {
                let view = View {
                    window: *window,
                    buffer: *buffer,
                    text_only: *text_only,
                    save: *save,
                };
                let shot = see(editor, &view, fonts).await;
                shot.map(|shot| outcome.looks.push((index, shot)))
            }
            wanted => step(editor, wanted).await,
        };
        if let Err(e) = result {
            outcome.problem = Some(e);
            break;
        }
        outcome.done = index + 1;
        editor.settle(HANDLED).await;
        if editor.has_exited() {
            break;
        }
    }
    if editor.has_exited() {
        // Quitting may be the point, but not with steps left to do.
        if outcome.done < steps.len() {
            outcome.problem = Some("Neovim exited early".into());
        }
    } else if listening {
        // Fails only if Neovim waits for a key. The next chain cleans up then.
        let _ = stop_listening(editor).await;
    }
    outcome
}

/// Text as keys: nothing in it is notation.
fn literal(text: &str) -> String {
    text.replace('<', "<lt>").replace("\r\n", "<CR>").replace('\n', "<CR>")
}

/// Split Neovim's notation into single keys.
fn single_keys(keys: &str) -> Vec<&str> {
    let (mut rest, mut single) = (keys, vec![]);
    while let Some(first) = rest.chars().next() {
        let name = rest.strip_prefix('<').and_then(|name| name.split_once('>'));
        let name = name.filter(|(name, _)| !name.is_empty() && !name.contains(|c: char| c == '<' || c.is_whitespace()));
        let length = name.map_or(first.len_utf8(), |(name, _)| name.len() + 2);
        let (key, after) = rest.split_at(length);
        single.push(key);
        rest = after;
    }
    single
}

async fn press(editor: &Editor, keys: &str, interval: Option<u64>) -> Result<(), String> {
    let Some(interval) = interval.map(Duration::from_millis) else {
        return editor.keys(keys).await;
    };
    let single = single_keys(keys);
    if interval.as_secs_f64() * single.len() as f64 > LONGEST_WAIT {
        return Err(format!("typing would take more than {LONGEST_WAIT} seconds"));
    }
    for key in single {
        editor.keys(key).await?;
        sleep(interval).await;
    }
    Ok(())
}

async fn step(editor: &Editor, step: &Step) -> Result<(), String> {
    match step {
        Step::Keys { keys, interval_ms } => press(editor, keys, *interval_ms).await,
        Step::Type { text, interval_ms } => press(editor, &literal(text), *interval_ms).await,
        // Has a result, so `run` handles it.
        Step::Look { .. } => Ok(()),
        Step::Click { at, text, button } => {
            let at = match (at, text) {
                (Some(at), None) => on_screen(editor, *at)?,
                (None, Some(text)) => find(editor, text)?,
                _ => return Err("name either `at` or `text`".into()),
            };
            let button = match button.unwrap_or(Button::Left) {
                Button::Left => "left",
                Button::Middle => "middle",
                Button::Right => "right",
            };
            editor.mouse(button, "press", at).await?;
            editor.mouse(button, "release", at).await
        }
        Step::Scroll { at, direction, times } => {
            let at = on_screen(editor, *at)?;
            let direction = match direction {
                Direction::Up => "up",
                Direction::Down => "down",
                Direction::Left => "left",
                Direction::Right => "right",
            };
            for _ in 0..times.unwrap_or(1) {
                editor.mouse("wheel", direction, at).await?;
            }
            Ok(())
        }
        Step::Resize { size } => {
            if !editor.is_owned() {
                return Err("an attached editor keeps the size its person gave it".into());
            }
            check_size(*size)?;
            editor.resize(*size).await
        }
        Step::WaitFor {
            condition,
            not,
            seconds,
        } => {
            if *not && matches!(condition, Condition::Event { .. }) {
                return Err("an event cannot stop having happened; use `expect`".into());
            }
            let seconds = seconds.unwrap_or(10.0);
            if !(0.0..=LONGEST_WAIT).contains(&seconds) {
                return Err(format!("wait between 0 and {LONGEST_WAIT} seconds"));
            }
            condition.check()?;
            let deadline = Instant::now() + Duration::from_secs_f64(seconds);
            loop {
                // A missing window or a busy editor may only need time.
                let state = condition.holds(editor).await;
                if state.as_ref().is_ok_and(|holds| holds != not) {
                    return Ok(());
                }
                if editor.has_exited() {
                    return Err("Neovim exited".into());
                }
                if Instant::now() >= deadline {
                    let reason = state.err().map(|e| format!(" ({e})")).unwrap_or_default();
                    return Err(format!("{} after {seconds} seconds{reason}", unmet(condition, *not)));
                }
                sleep(Duration::from_millis(30)).await;
            }
        }
        Step::Expect { that, not } => {
            that.check()?;
            if that.holds(editor).await? == *not {
                return Err(unmet(that, *not));
            }
            Ok(())
        }
        Step::Lua { code } => editor.run(code).await.map(|_| ()),
        Step::Wait { ms } => {
            let time = Duration::from_millis(*ms);
            if time.as_secs_f64() > LONGEST_WAIT {
                return Err(format!("wait at most {LONGEST_WAIT} seconds"));
            }
            sleep(time).await;
            Ok(())
        }
    }
}

fn unmet(condition: &Condition, not: bool) -> String {
    let state = if not { "still holds" } else { "does not hold" };
    format!("this {state}: {}", json!(condition))
}

fn on_screen(editor: &Editor, at: (usize, usize)) -> Result<(usize, usize), String> {
    let screen = editor.screen();
    if at.0 < screen.width && at.1 < screen.height {
        Ok(at)
    } else {
        Err(format!(
            "[{}, {}] is outside the {}x{} screen",
            at.0, at.1, screen.width, screen.height
        ))
    }
}

fn find(editor: &Editor, text: &str) -> Result<(usize, usize), String> {
    match editor.screen().find(text)[..] {
        [at] => Ok(at),
        [] => Err(format!("`{text}` is not on the screen")),
        ref many => Err(format!("`{text}` is on the screen {} times: {many:?}", many.len())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notation_splits_into_single_keys() {
        assert_eq!(single_keys("a<C-w>é<lt>"), ["a", "<C-w>", "é", "<lt>"]);
        assert_eq!(single_keys("a < b> <>"), ["a", " ", "<", " ", "b", ">", " ", "<", ">"]);
    }

    #[test]
    fn typed_text_is_never_notation() {
        assert_eq!(literal("a <CR> b\r\nc\n"), "a <lt>CR> b<CR>c<CR>");
    }
}
