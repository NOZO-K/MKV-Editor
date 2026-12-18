//! What the user does to the lines: search, selection, changes, undo and redo.

use super::*;
use crate::{history::Change, i18n::fill, search};

impl App {
    /// Unsaved changes (ticked checkboxes are not).
    pub fn dirty(&self) -> bool {
        self.loaded.as_ref().is_some_and(|l| l.counts() != (0, 0, 0))
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.search.open && !search::find(text, &self.search.query, self.search.case_sensitive).is_empty()
    }

    pub fn filtering(&self) -> bool {
        self.search.open && self.search.filter && !self.search.query.is_empty()
    }

    pub fn refresh_filter(&mut self) {
        let filtering = self.filtering();
        let s = &self.search;
        let Some(l) = self.loaded.as_mut() else { return };
        // New lines are always shown: they are work in progress.
        l.visible = l
            .rows()
            .into_iter()
            .filter(|r| match r {
                Row::Cue(i) if filtering => !search::find(&l.cues[*i].text, &s.query, s.case_sensitive).is_empty(),
                _ => true,
            })
            .collect();
        l.anchor = None;
    }

    pub fn open_search(&mut self) {
        self.search.open = true;
        self.search.focus = true;
        self.refresh_filter();
    }

    pub fn close_search(&mut self) {
        self.search.open = false;
        self.refresh_filter();
    }

    /// (occurrences, lines containing at least one)
    pub fn match_counts(&self) -> (usize, usize) {
        let Some(l) = self.loaded.as_ref() else { return (0, 0) };
        let texts = l.cues.iter().map(|c| &c.text).chain(l.drafts.iter().map(|d| &d.text));
        texts.fold((0, 0), |(hits, lines), text| {
            let n = search::find(text, &self.search.query, self.search.case_sensitive).len();
            (hits + n, lines + usize::from(n > 0))
        })
    }

    /// Replaces in every line; the result stays pending until saved.
    pub fn replace_all(&mut self) {
        let s = &self.search;
        let Some(l) = self.loaded.as_mut() else { return };
        let (mut hits, mut lines) = (0, 0);
        let mut changes = Vec::new();
        let mut replace = |text: &str| {
            let (new, n) = search::replace_all(text, &s.query, &s.replacement, s.case_sensitive);
            hits += n;
            lines += usize::from(n > 0);
            (n > 0).then_some(new)
        };
        for (i, cue) in l.cues.iter_mut().enumerate().filter(|(i, _)| !l.deleted[*i]) {
            if let Some(text) = replace(&cue.text) {
                changes.push(Change::Text {
                    cue: i,
                    before: std::mem::replace(&mut cue.text, text),
                    after: cue.text.clone(),
                });
            }
        }
        for draft in &mut l.drafts {
            if let Some(text) = replace(&draft.text) {
                let before = draft.clone();
                draft.text = text;
                changes.push(Change::Draft { before: Some(before), after: Some(draft.clone()) });
            }
        }
        l.history.record(changes, None);
        // The filtered list is left as it is, so the replaced lines stay visible for review.
        self.status = Some((false, fill(self.lang.replaced(), &[("hits", &hits), ("lines", &lines)])));
    }

    pub fn selected_count(&self) -> usize {
        self.loaded.as_ref().map_or(0, |l| l.selected.iter().filter(|s| **s).count())
    }

    /// Ticked lines that the search filter currently hides.
    pub fn hidden_selected_count(&self) -> usize {
        let Some(l) = self.loaded.as_ref() else { return 0 };
        self.selected_count() - l.visible.iter().filter(|r| matches!(r, Row::Cue(i) if l.selected[*i])).count()
    }

    /// The checkbox of row `i` was clicked and is now `value`. With Shift, every shown row
    /// between the previously clicked one and `i` takes the same value.
    pub fn clicked_checkbox(&mut self, i: usize, value: bool, shift: bool) {
        let Some(l) = self.loaded.as_mut() else { return };
        let pos = |x: usize| l.visible.iter().position(|&r| r == Row::Cue(x));
        if let (true, Some(a), Some(b)) = (shift, l.anchor.and_then(pos), pos(i)) {
            for &row in &l.visible[a.min(b)..=a.max(b)] {
                if let Row::Cue(c) = row {
                    l.selected[c] = value;
                }
            }
        }
        l.selected[i] = value;
        l.anchor = Some(i);
    }

    pub fn select_visible(&mut self, value: bool) {
        let Some(l) = self.loaded.as_mut() else { return };
        for &row in &l.visible {
            if let Row::Cue(i) = row {
                l.selected[i] = value;
            }
        }
    }

    /// Adds an empty line after `after`, or else after the line being worked on.
    pub fn add_line(&mut self, after: Option<Row>) {
        if self.saving() {
            return;
        }
        let Some(l) = self.loaded.as_mut() else { return };
        let ticked: Vec<usize> = (0..l.cues.len()).filter(|&i| l.selected[i]).collect();
        let row = after.or(self.current.filter(|r| l.visible.contains(r))).or(match ticked[..] {
            [i] => Some(Row::Cue(i)),
            _ => l.visible.last().copied(),
        });
        let (anchor, order, start) = match row {
            Some(Row::Cue(i)) => {
                let first = l.drafts.iter().filter(|d| d.after == Some(i)).map(|d| d.order).min_by(f64::total_cmp);
                let (start, end) = l.start_end(i);
                (Some(i), first.map_or(0.0, |o| o - 1.0), end.unwrap_or(start + NEW_LINE_MS))
            }
            Some(Row::New(id)) => match l.drafts.iter().find(|d| d.id == id) {
                Some(d) => {
                    let next = l.drafts.iter().filter(|o| o.after == d.after && o.order > d.order);
                    let next = next.map(|o| o.order).min_by(f64::total_cmp);
                    let start = d.times().map_or_else(|| subs::parse_time(&d.start).unwrap_or(0), |t| t.1);
                    (d.after, next.map_or(d.order + 1.0, |n| (d.order + n) / 2.0), start)
                }
                None => (None, 0.0, 0),
            },
            None => (None, 0.0, 0),
        };
        // Stop where the next line starts, if there is room before it.
        let following = anchor.map_or(0, |i| i + 1);
        let next_start = (following..l.cues.len()).find(|&i| !l.deleted[i]).map(|i| l.start_end(i).0);
        let end = next_start.filter(|&n| n > start).map_or(start + NEW_LINE_MS, |n| n.min(start + NEW_LINE_MS));
        let draft = Draft {
            id: l.next_id,
            after: anchor,
            order,
            start: subs::format_time(start),
            end: subs::format_time(end),
            text: String::new(),
        };
        l.next_id += 1;
        let row = Row::New(draft.id);
        l.drafts.push(draft.clone());
        l.history.record(vec![Change::Draft { before: None, after: Some(draft) }], None);
        l.sync_rows();
        self.status = None;
        self.focus = Some(row);
        self.show(row);
    }

    /// Marks a line of the file for deletion or restores it; a new line is simply removed.
    pub fn toggle_delete(&mut self, row: Row) {
        let Some(l) = self.loaded.as_mut() else { return };
        let change = match row {
            Row::Cue(i) => Change::Deleted { cue: i, after: !l.deleted[i] },
            Row::New(id) => Change::Draft { before: l.drafts.iter().find(|d| d.id == id).cloned(), after: None },
        };
        l.apply(&change, true);
        l.history.record(vec![change], None);
        l.sync_rows();
        self.status = None;
    }

    /// Marks every ticked line for deletion.
    pub fn delete_selected(&mut self) {
        let Some(l) = self.loaded.as_mut() else { return };
        let changes: Vec<Change> = (0..l.cues.len())
            .filter(|&i| l.selected[i] && !l.deleted[i])
            .map(|i| Change::Deleted { cue: i, after: true })
            .collect();
        for c in &changes {
            l.apply(c, true);
        }
        let n = changes.len();
        l.history.record(changes, None);
        l.selected.fill(false);
        self.status = Some((false, fill(self.lang.marked_deleted(), &[("n", &n)])));
    }

    /// Restores every line to what is in the file. This can be undone too.
    pub fn revert(&mut self) {
        let Some(l) = self.loaded.as_mut() else { return };
        let mut changes = Vec::new();
        for (i, cue) in l.cues.iter().enumerate() {
            if cue.is_modified() {
                changes.push(Change::Text { cue: i, before: cue.text.clone(), after: cue.original.clone() });
            }
            if let Some(times) = &l.times[i] {
                changes.push(Change::Times { cue: i, before: Some(times.clone()), after: None });
            }
            if l.deleted[i] {
                changes.push(Change::Deleted { cue: i, after: false });
            }
        }
        changes.extend(l.drafts.iter().map(|d| Change::Draft { before: Some(d.clone()), after: None }));
        for c in &changes {
            l.apply(c, true);
        }
        l.history.record(changes, None);
        self.status = None;
        self.refresh_filter();
    }

    pub fn undo(&mut self) {
        let Some(l) = self.loaded.as_mut() else { return };
        let Some(changes) = l.history.undo() else { return };
        let touched: Vec<Row> = changes.iter().rev().map(|c| l.apply(c, false)).collect();
        l.sync_rows();
        self.report(&touched, self.lang.undone());
    }

    pub fn redo(&mut self) {
        let Some(l) = self.loaded.as_mut() else { return };
        let Some(changes) = l.history.redo() else { return };
        let touched: Vec<Row> = changes.iter().map(|c| l.apply(c, true)).collect();
        l.sync_rows();
        self.report(&touched, self.lang.redone());
    }

    /// Reports an undo / redo and brings the first line it touched into view.
    pub(super) fn report(&mut self, touched: &[Row], done: &str) {
        let Some(l) = self.loaded.as_ref() else { return };
        let what = match touched {
            [Row::Cue(i)] => fill(self.lang.what_line(), &[("n", &l.cues[*i].index)]),
            [Row::New(_)] => self.lang.what_new().into(),
            _ => fill(self.lang.what_lines(), &[("n", &touched.len())]),
        };
        self.status = Some((false, fill(done, &[("what", &what)])));
        if let Some(&first) = touched.iter().min_by_key(|r| l.visible.iter().position(|v| v == *r)) {
            self.show(first);
        }
    }

    /// Scrolls to `row` if it is out of view.
    pub(super) fn show(&mut self, row: Row) {
        let position = self.loaded.as_ref().and_then(|l| l.visible.iter().position(|&r| r == row));
        self.scroll_to = position.filter(|p| !self.shown_rows.contains(p));
    }
}
