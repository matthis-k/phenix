//! What a turn leaves for the next one, so that its request can repeat the
//! previous one exactly and only append to it. Providers cache the start of a
//! request, and the journal cannot rebuild it: it stores neither reasoning nor
//! the exact calls. Without anything carried over, an adapter rebuilds the
//! conversation from the journal, which is correct but not cached.
use phenix_agent::TurnPrompt;
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

/// Clones share the turn. It lives in memory only, as long as the model.
pub struct Carried<T>(Arc<Mutex<Slot<T>>>);

struct Slot<T> {
    left: Option<(TurnPrompt, T)>,
    /// Distinguishes this turn from later ones when its time is over.
    turn: u64,
}

impl<T> Clone for Carried<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Carried<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Slot {
            left: None,
            turn: 0,
        })))
    }
}

fn lock<T>(slot: &Mutex<Slot<T>>) -> MutexGuard<'_, Slot<T>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T> Carried<T> {
    /// Keep the state of the turn that `prompt` started.
    pub fn keep(&self, prompt: TurnPrompt, state: T) {
        let previous = {
            let mut slot = lock(&self.0);
            slot.turn += 1;
            slot.left.replace((prompt, state))
        };
        drop(previous);
    }

    /// The state of the previous turn, if `next` follows exactly it: the same
    /// tools and instructions, and the same history with that turn at its end.
    /// Whatever was kept is gone afterwards.
    pub fn take(&self, next: &TurnPrompt) -> Option<T> {
        let (prompt, state) = lock(&self.0).left.take()?;
        let (before, now) = (&prompt.context, &next.context);
        let (last, earlier) = now.history.split_last()?;
        let follows = last.prompt == prompt.text
            && last.images == prompt.images
            && earlier == before.history
            && now.tools == before.tools
            && now.skills == before.skills
            && now.recovery == before.recovery;
        follows.then_some(state)
    }
}

impl<T: Send + 'static> Carried<T> {
    /// Like [`Self::keep`], but drop the state if no turn follows in time.
    pub fn keep_for(&self, time: Duration, prompt: TurnPrompt, state: T) {
        self.keep(prompt, state);
        let turn = lock(&self.0).turn;
        let slot = Arc::downgrade(&self.0);
        let expire = move || {
            thread::sleep(time);
            let Some(slot) = slot.upgrade() else { return };
            let mut slot = lock(&slot);
            let left = if slot.turn == turn {
                slot.left.take()
            } else {
                None
            };
            drop(slot);
            drop(left);
        };
        // Without a thread to end it, the state must not stay.
        if thread::Builder::new()
            .name("carried-turn".into())
            .spawn(expire)
            .is_err()
        {
            lock(&self.0).left.take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_agent::{conversation::TurnRecord, model::context::ModelContext};

    fn prompt(text: &str, earlier: &[&str]) -> TurnPrompt {
        let record = |text: &&str| TurnRecord {
            prompt: (*text).into(),
            images: Vec::new(),
            assistant: "answer".into(),
            tools: Vec::new(),
        };
        TurnPrompt {
            text: text.into(),
            images: Vec::new(),
            context: ModelContext {
                history: earlier.iter().map(record).collect(),
                ..Default::default()
            }
            .into(),
        }
    }

    #[test]
    fn only_the_very_next_turn_continues() {
        let carried = Carried::default();
        for (next, continues) in [
            (prompt("c", &["a", "b"]), true),
            // The turn failed, so the journal does not count it.
            (prompt("b", &["a"]), false),
            // Another turn came between.
            (prompt("d", &["a", "b", "c"]), false),
            // Older turns were left out.
            (prompt("c", &["b"]), false),
            (prompt("c", &["a", "x"]), false),
        ] {
            carried.keep(prompt("b", &["a"]), ());
            assert_eq!(carried.take(&next).is_some(), continues);
            assert!(carried.take(&next).is_none());
        }
        let mut changed = prompt("c", &["a", "b"]);
        let mut context = (*changed.context).clone();
        context.tools.insert("local".into(), Default::default());
        changed.context = context.into();
        carried.keep(prompt("b", &["a"]), ());
        assert!(carried.take(&changed).is_none());
    }

    #[test]
    fn a_turn_that_nothing_follows_is_dropped_in_time() {
        let (carried, state) = (Carried::default(), Arc::new(()));
        carried.keep_for(Duration::ZERO, prompt("a", &[]), state.clone());
        while Arc::strong_count(&state) > 1 {
            thread::yield_now();
        }
        assert!(carried.take(&prompt("b", &["a"])).is_none());
    }
}
