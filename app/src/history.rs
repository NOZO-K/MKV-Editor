//! Undo / redo of the changes that are not written to the file yet.

use crate::app::{Draft, Times};

/// Keystrokes on the same line closer than this (seconds) are undone together.
const TYPING_PAUSE: f64 = 1.0;

/// One change to one line.
#[derive(Clone)]
pub enum Change {
    /// The text of a line of the file (`cue` is its index in the track).
    Text { cue: usize, before: String, after: String },
    /// The times of a line of the file (`None`: as in the file).
    Times { cue: usize, before: Option<Times>, after: Option<Times> },
    /// A line of the file marked for deletion, or restored.
    Deleted { cue: usize, after: bool },
    /// A new line added (`before` is `None`), edited, or removed (`after` is `None`).
    Draft { before: Option<Draft>, after: Option<Draft> },
}

impl Change {
    fn is_noop(&self) -> bool {
        match self {
            Change::Text { before, after, .. } => before == after,
            Change::Times { before, after, .. } => before == after,
            Change::Deleted { .. } => false,
            Change::Draft { before, after } => before == after,
        }
    }

    /// Absorbs `next` if it is more typing in the same line.
    fn merge(&mut self, next: &Change) -> bool {
        match (self, next) {
            (Change::Text { cue, after, .. }, Change::Text { cue: other, after: new, .. }) if cue == other => {
                after.clone_from(new);
                true
            }
            (Change::Times { cue, after, .. }, Change::Times { cue: other, after: new, .. }) if cue == other => {
                after.clone_from(new);
                true
            }
            (
                Change::Draft { before: Some(_), after: Some(a) },
                Change::Draft { before: Some(_), after: Some(new) },
            ) if a.id == new.id => {
                a.clone_from(new);
                true
            }
            _ => false,
        }
    }
}

struct Step {
    changes: Vec<Change>,
    /// Time of the last keystroke, while further typing may still be merged into this step.
    typed_at: Option<f64>,
}

#[derive(Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl History {
    /// Records changes already made to the lines. `typing` is the time of a keystroke.
    pub fn record(&mut self, mut changes: Vec<Change>, typing: Option<f64>) {
        changes.retain(|c| !c.is_noop());
        if changes.is_empty() {
            return;
        }
        self.undone.clear();
        if let (Some(now), [change], Some(last)) = (typing, changes.as_slice(), self.done.last_mut()) {
            let recent = last.typed_at.is_some_and(|t| now - t < TYPING_PAUSE);
            if recent && last.changes.len() == 1 && last.changes[0].merge(change) {
                last.typed_at = Some(now);
                if last.changes[0].is_noop() {
                    self.done.pop(); // typed back to what it was
                }
                return;
            }
        }
        self.done.push(Step { changes, typed_at: typing });
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Takes back the last step; returns its changes, to be reverted last first.
    pub fn undo(&mut self) -> Option<Vec<Change>> {
        let mut step = self.done.pop()?;
        step.typed_at = None;
        let changes = step.changes.clone();
        self.undone.push(step);
        if let Some(last) = self.done.last_mut() {
            last.typed_at = None;
        }
        Some(changes)
    }

    /// Returns the changes of the last undone step, to be applied again.
    pub fn redo(&mut self) -> Option<Vec<Change>> {
        let step = self.undone.pop()?;
        let changes = step.changes.clone();
        self.done.push(step);
        Some(changes)
    }
}
