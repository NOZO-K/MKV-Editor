//! Undo / redo of the changes that are not written to the file yet.

use subs::Cue;

/// Keystrokes on the same line closer than this (seconds) are undone together.
const TYPING_PAUSE: f64 = 1.0;

/// One line, before and after. `cue` is its index in the track.
pub struct Change {
    pub cue: usize,
    pub before: String,
    pub after: String,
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
        changes.retain(|c| c.before != c.after);
        if changes.is_empty() {
            return;
        }
        self.undone.clear();
        if let (Some(now), [change], Some(last)) = (typing, changes.as_slice(), self.done.last_mut()) {
            let recent = last.typed_at.is_some_and(|t| now - t < TYPING_PAUSE);
            if recent && last.changes.len() == 1 && last.changes[0].cue == change.cue {
                last.changes[0].after.clone_from(&change.after);
                last.typed_at = Some(now);
                if last.changes[0].before == change.after {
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

    /// Reverts the last step; returns the lines it touched.
    pub fn undo(&mut self, cues: &mut [Cue]) -> Option<Vec<usize>> {
        let mut step = self.done.pop()?;
        step.typed_at = None;
        for c in &step.changes {
            cues[c.cue].text.clone_from(&c.before);
        }
        let touched = step.changes.iter().map(|c| c.cue).collect();
        self.undone.push(step);
        if let Some(last) = self.done.last_mut() {
            last.typed_at = None;
        }
        Some(touched)
    }

    /// Applies again the last undone step; returns the lines it touched.
    pub fn redo(&mut self, cues: &mut [Cue]) -> Option<Vec<usize>> {
        let step = self.undone.pop()?;
        for c in &step.changes {
            cues[c.cue].text.clone_from(&c.after);
        }
        let touched = step.changes.iter().map(|c| c.cue).collect();
        self.done.push(step);
        Some(touched)
    }
}
