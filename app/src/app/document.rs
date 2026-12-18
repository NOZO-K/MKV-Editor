//! The lines of the open track, with their pending changes.

use super::*;
use crate::{
    history::{Change, History},
    i18n::{fill, Lang},
    worker,
};
use mkv::MkvFile;
use std::{collections::HashSet, path::PathBuf};
use subs::Cue;

/// A line to be added when saving.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub id: u64,
    /// Shown after this line of the file; `None`: before the first one.
    pub after: Option<usize>,
    /// Order among the new lines shown after the same line.
    pub order: f64,
    pub start: String,
    pub end: String,
    pub text: String,
}

impl Draft {
    /// Start and end, if both are valid and in order.
    pub fn times(&self) -> Option<(i64, i64)> {
        let (start, end) = (subs::parse_time(&self.start)?, subs::parse_time(&self.end)?);
        (end > start).then_some((start, end))
    }
}

/// The times of a line of the file, as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct Times {
    pub start: String,
    /// Empty for a line without duration.
    pub end: String,
}

impl Times {
    /// Those in the file.
    pub fn of(cue: &Cue) -> Self {
        let end = cue.duration_ms.map(|d| subs::format_time(cue.start_ms.saturating_add(d)));
        Self { start: subs::format_time(cue.start_ms), end: end.unwrap_or_default() }
    }

    /// Start and end, if valid and in order. A line without duration may keep no end.
    pub fn parse(&self, cue: &Cue) -> worker::NewTimes {
        let start = subs::parse_time(&self.start)?;
        if self.end.trim().is_empty() && cue.duration_ms.is_none() {
            return Some((start, None));
        }
        let end = subs::parse_time(&self.end).filter(|&end| end > start)?;
        Some((start, Some(end)))
    }
}

pub struct Loaded {
    pub path: PathBuf,
    /// `None` while the file is being saved.
    pub file: Option<MkvFile>,
    /// Editable text subtitle tracks: (number, label).
    pub tracks: Vec<(u64, String)>,
    pub track: u64,
    pub cues: Vec<Cue>,
    /// Max frame-data bytes each cue can hold without moving anything.
    pub caps: Vec<usize>,
    /// Lines of the file to be removed when saving.
    pub deleted: Vec<bool>,
    /// New times of lines of the file; `None`: as in the file.
    pub times: Vec<Option<Times>>,
    /// Lines to be added when saving.
    pub drafts: Vec<Draft>,
    /// Rows whose checkbox is ticked.
    pub selected: Vec<bool>,
    /// Last clicked checkbox, start of a Shift+click range.
    pub anchor: Option<usize>,
    /// Rows shown (all of them unless the search filter is active). Only recomputed when the
    /// search changes, so a line does not vanish while being typed in.
    pub visible: Vec<Row>,
    /// Undo / redo of the pending changes of this track.
    pub history: History,
    pub(super) next_id: u64,
    /// Cached result of `App::preview`, keyed by the changes it was computed for.
    pub(super) preview: Option<(u64, Note)>,
}

impl Loaded {
    /// Every row: the lines of the file, each followed by the new lines placed after it.
    pub(super) fn rows(&self) -> Vec<Row> {
        let mut drafts: Vec<&Draft> = self.drafts.iter().collect();
        drafts.sort_by(|a, b| a.after.cmp(&b.after).then(a.order.total_cmp(&b.order)));
        let mut drafts = drafts.into_iter().peekable();
        let mut rows = Vec::with_capacity(self.cues.len() + self.drafts.len());
        while let Some(d) = drafts.next_if(|d| d.after.is_none()) {
            rows.push(Row::New(d.id));
        }
        for i in 0..self.cues.len() {
            rows.push(Row::Cue(i));
            while let Some(d) = drafts.next_if(|d| d.after == Some(i)) {
                rows.push(Row::New(d.id));
            }
        }
        rows
    }

    /// Updates the shown rows after new lines came or went, without hiding any line.
    pub(super) fn sync_rows(&mut self) {
        let shown: HashSet<usize> = self
            .visible
            .iter()
            .filter_map(|r| match r {
                Row::Cue(i) => Some(*i),
                Row::New(_) => None,
            })
            .collect();
        self.visible = self.rows().into_iter().filter(|r| !matches!(r, Row::Cue(i) if !shown.contains(i))).collect();
    }

    /// Whether line `i` of the file has a new text or new times.
    pub(super) fn is_edited(&self, i: usize) -> bool {
        self.cues[i].is_modified() || self.times[i].is_some()
    }

    /// Start and end of line `i` as they will be saved (as in the file while being typed).
    pub(super) fn start_end(&self, i: usize) -> (i64, Option<i64>) {
        let cue = &self.cues[i];
        let typed = self.times[i].as_ref().and_then(|t| t.parse(cue));
        typed.unwrap_or_else(|| (cue.start_ms, cue.duration_ms.map(|d| cue.start_ms.saturating_add(d))))
    }

    /// The new times of each line, or the first line whose times cannot be written and why.
    pub(super) fn new_times(&self, lang: Lang) -> Result<Vec<worker::NewTimes>, (Row, Note)> {
        let parse = |(i, typed): (usize, &Option<Times>)| match typed.as_ref().filter(|_| !self.deleted[i]) {
            None => Ok(None),
            Some(t) => t.parse(&self.cues[i]).map(Some).ok_or_else(|| {
                let text = fill(lang.line_times(), &[("n", &self.cues[i].index)]);
                (Row::Cue(i), Note { tone: Tone::Error, text })
            }),
        };
        self.times.iter().enumerate().map(parse).collect()
    }

    /// Pending changes: (edited, added, deleted).
    pub fn counts(&self) -> (usize, usize, usize) {
        let edited = (0..self.cues.len()).filter(|&i| !self.deleted[i] && self.is_edited(i)).count();
        (edited, self.drafts.len(), self.deleted.iter().filter(|d| **d).count())
    }

    /// Does (`forward`) or undoes a change; returns the row it touched.
    pub(super) fn apply(&mut self, change: &Change, forward: bool) -> Row {
        match change {
            Change::Text { cue, before, after } => {
                self.cues[*cue].text.clone_from(if forward { after } else { before });
                Row::Cue(*cue)
            }
            Change::Times { cue, before, after } => {
                self.times[*cue].clone_from(if forward { after } else { before });
                Row::Cue(*cue)
            }
            Change::Deleted { cue, after } => {
                self.deleted[*cue] = *after == forward;
                Row::Cue(*cue)
            }
            Change::Draft { before, after } => {
                let (from, to) = if forward { (before, after) } else { (after, before) };
                let id = from.as_ref().or(to.as_ref()).map_or(0, |d| d.id);
                self.drafts.retain(|d| d.id != id);
                self.drafts.extend(to.clone());
                Row::New(id)
            }
        }
    }

    /// The new lines in time order, or the first one that cannot be written and why.
    pub(super) fn new_lines(&self, lang: Lang) -> Result<Vec<worker::NewLine>, (Row, Note)> {
        let mut lines = Vec::new();
        for row in self.rows() {
            let Row::New(id) = row else { continue };
            let Some(d) = self.drafts.iter().find(|d| d.id == id) else { continue };
            let Some((start_ms, end_ms)) = d.times() else {
                return Err((row, Note { tone: Tone::Error, text: lang.new_times().into() }));
            };
            if d.text.trim().is_empty() {
                let text = fill(lang.new_without_text(), &[("time", &subs::format_time(start_ms))]);
                return Err((row, Note { tone: Tone::Info, text }));
            }
            lines.push(worker::NewLine { start_ms, end_ms, text: d.text.clone() });
        }
        lines.sort_by_key(|l| l.start_ms);
        Ok(lines)
    }
}
