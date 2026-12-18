//! Application state and actions (file loading, editing, search, saving, closing).

use crate::{
    fonts::Fonts,
    history::{Change, History},
    i18n::{fill, Lang},
    search, settings, worker,
};
use eframe::egui;
use mkv::MkvFile;
use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    path::{Path, PathBuf},
};
use subs::Cue;

/// Proposed duration of a new line.
const NEW_LINE_MS: i64 = 2000;

/// One row of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// A line of the file (index in `cues`).
    Cue(usize),
    /// A new line, not in the file yet (`Draft::id`).
    New(u64),
}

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
    next_id: u64,
    /// Cached result of `App::preview`, keyed by the changes it was computed for.
    preview: Option<(u64, Note)>,
}

impl Loaded {
    /// Every row: the lines of the file, each followed by the new lines placed after it.
    fn rows(&self) -> Vec<Row> {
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
    fn sync_rows(&mut self) {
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
    fn is_edited(&self, i: usize) -> bool {
        self.cues[i].is_modified() || self.times[i].is_some()
    }

    /// Start and end of line `i` as they will be saved (as in the file while being typed).
    fn start_end(&self, i: usize) -> (i64, Option<i64>) {
        let cue = &self.cues[i];
        let typed = self.times[i].as_ref().and_then(|t| t.parse(cue));
        typed.unwrap_or_else(|| (cue.start_ms, cue.duration_ms.map(|d| cue.start_ms.saturating_add(d))))
    }

    /// The new times of each line, or the first line whose times cannot be written and why.
    fn new_times(&self, lang: Lang) -> Result<Vec<worker::NewTimes>, (Row, Note)> {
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
    fn apply(&mut self, change: &Change, forward: bool) -> Row {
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
    fn new_lines(&self, lang: Lang) -> Result<Vec<worker::NewLine>, (Row, Note)> {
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

/// How much attention a message deserves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    /// Something is still missing.
    Info,
    /// Saving will need a confirmation.
    Warning,
    Error,
}

/// What a write would do.
#[derive(Debug, Clone)]
pub struct Note {
    pub tone: Tone,
    pub text: String,
}

pub struct Search {
    pub open: bool,
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    /// Show only the matching lines.
    pub filter: bool,
    /// Give the keyboard focus to the search field on the next frame.
    pub focus: bool,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            replacement: String::new(),
            case_sensitive: false,
            filter: true,
            focus: false,
        }
    }
}

pub enum Dialog {
    /// Saving shifts the end of the file: ask first. Holds what will happen.
    ConfirmRewrite(String),
    ConfirmQuit,
}

struct Pending {
    job: worker::Job,
    added_at_ms: Option<i64>,
}

pub struct App {
    pub loaded: Option<Loaded>,
    pub lang: Lang,
    /// The languages the selector offers.
    pub languages: Vec<Lang>,
    pub fonts: Fonts,
    /// Where the language choice is saved; `None`: it is not kept.
    preferences: Option<PathBuf>,
    pub enc_name: String,
    /// The encoding was picked by hand: stop detecting it for this file.
    pub enc_manual: bool,
    pub hint: Option<&'static str>,
    pub search: Search,
    pub dialog: Option<Dialog>,
    /// (is_error, message)
    pub status: Option<(bool, String)>,
    /// Row (position in `visible`) the list must scroll to.
    pub scroll_to: Option<usize>,
    /// Rows drawn during the last frame.
    pub shown_rows: Range<usize>,
    /// Row whose text was edited last: where "Add line" adds.
    pub current: Option<Row>,
    /// Row whose text field must take the keyboard focus.
    pub focus: Option<Row>,
    /// Status message about the detected encoding, to drop it when the track changes.
    detected: Option<String>,
    pending: Option<Pending>,
    quit_after_save: bool,
    /// The user chose to quit: let the next close request through.
    allow_close: bool,
}

impl Default for App {
    fn default() -> Self {
        Self {
            loaded: None,
            lang: Lang::default(),
            languages: {
                // By the name shown, which is what one looks for in the selector.
                let mut languages = Lang::ALL.to_vec();
                languages.sort_by_key(|l| l.native_name());
                languages
            },
            fonts: Fonts::default(),
            preferences: None,
            enc_name: "UTF-8".into(),
            enc_manual: false,
            hint: None,
            search: Search::default(),
            dialog: None,
            status: None,
            scroll_to: None,
            shown_rows: 0..0,
            current: None,
            focus: None,
            detected: None,
            pending: None,
            quit_after_save: false,
            allow_close: false,
        }
    }
}

impl App {
    pub fn error(&mut self, msg: impl Into<String>) {
        self.status = Some((true, msg.into()));
    }

    /// Uses the fonts of this system, and only offers the languages they can show.
    pub fn use_fonts(&mut self, fonts: Fonts) {
        self.languages.retain(|&l| fonts.supports(l));
        self.fonts = fonts;
    }

    /// Takes the saved language, or the system's, and remembers later choices in `file`.
    pub fn load_preferences(&mut self, file: Option<PathBuf>) {
        self.lang = settings::initial_language(file.as_deref(), &self.languages);
        self.preferences = file;
    }

    pub fn set_language(&mut self, lang: Lang) {
        if lang == self.lang {
            return;
        }
        self.lang = lang;
        self.status = None; // written in the previous language
        if let Some(Err(e)) = self.preferences.as_deref().map(|file| settings::save_language(file, lang)) {
            self.error(fill(lang.settings_failed(), &[("e", &e)]));
        }
    }

    pub fn saving(&self) -> bool {
        self.pending.is_some()
    }

    pub fn progress(&self) -> Option<f32> {
        self.pending.as_ref().and_then(|p| p.job.progress.fraction())
    }

    /// Opens another file (drop, "Open…", command line), refusing to lose pending edits.
    pub fn request_open(&mut self, path: &Path) {
        if self.saving() || self.dialog.is_some() {
            return;
        }
        if self.dirty() {
            return self.error(self.lang.unsaved_open());
        }
        self.enc_name = "UTF-8".into();
        self.enc_manual = false;
        self.search = Search::default();
        self.open(path, None);
    }

    /// (Re)loads `path` with the current encoding, on `track` if it still exists.
    fn open(&mut self, path: &Path, track: Option<u64>) {
        let is_mkv_ext = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mkv"));
        if !is_mkv_ext {
            return self.error(fill(self.lang.not_mkv(), &[("path", &path.display())]));
        }
        let mut note = None;
        match edit::recover(path) {
            Ok(edit::Recovery::RolledBack) => note = Some(self.lang.rolled_back()),
            Ok(edit::Recovery::Completed) => note = Some(self.lang.completed()),
            Ok(edit::Recovery::Nothing) => {}
            Err(e) => return self.error(fill(self.lang.journal_failed(), &[("e", &e)])),
        }
        let file = match MkvFile::open(path) {
            Ok(f) => f,
            Err(e) => return self.error(fill(self.lang.rejected(), &[("e", &e)])),
        };
        let tracks: Vec<(u64, String)> = subs::editable_tracks(&file)
            .iter()
            .map(|t| {
                let lang = t.language.as_deref().unwrap_or("und");
                let name = t.name.as_deref().map(|n| format!(" \"{n}\"")).unwrap_or_default();
                (t.number, format!("#{} · {} · {}{}", t.number, lang, t.codec_id, name))
            })
            .collect();
        let encoded = subs::encoded_text_tracks(&file);
        let Some(&(first, _)) = tracks.first() else {
            return self.error(if encoded > 0 { self.lang.only_encoded_tracks() } else { self.lang.no_text_track() });
        };
        let requested = track.is_some();
        let track = track.filter(|t| tracks.iter().any(|(n, _)| n == t)).unwrap_or(first);
        self.loaded = Some(Loaded {
            path: path.to_path_buf(),
            file: Some(file),
            tracks,
            track,
            cues: vec![],
            caps: vec![],
            deleted: vec![],
            times: vec![],
            drafts: vec![],
            selected: vec![],
            anchor: None,
            next_id: 0,
            visible: vec![],
            history: History::default(),
            preview: None,
        });
        let skipped = (encoded > 0).then(|| fill(self.lang.skipped_tracks(), &[("n", &encoded)]));
        let notice = note.map(str::to_string).or(skipped).map(|n| (false, n));
        self.status = None;
        // `requested` is set when reloading after a write: the encoding must not change then.
        if requested {
            self.load_track(track);
        } else {
            self.show_track(track);
        }
        if notice.is_some() && !self.status.as_ref().is_some_and(|s| s.0) {
            self.status = notice; // takes precedence over the detected encoding
        }
    }

    /// Switches to `track`, detecting its encoding unless one was picked by hand.
    pub fn show_track(&mut self, track: u64) {
        let detected = self.loaded.as_ref().filter(|_| !self.enc_manual).and_then(|l| {
            let file = l.file.as_ref()?;
            let t = file.tracks.iter().find(|t| t.number == track)?;
            subs::auto_encoding(file, t).ok()
        });
        if self.status.as_ref().is_some_and(|s| Some(&s.1) == self.detected.as_ref()) {
            self.status = None; // about the previous track
        }
        if let Some(enc) = detected {
            self.enc_name = enc.name().to_string();
            if enc.name() != "UTF-8" {
                let message = fill(self.lang.detected(), &[("enc", &enc.name())]);
                self.detected = Some(message.clone());
                self.status = Some((false, message));
            }
        }
        self.load_track(track);
    }

    /// Re-decodes the shown track with an encoding picked by hand.
    pub fn set_encoding(&mut self, name: &str) {
        self.enc_name = name.to_string();
        self.enc_manual = true;
        if let Some(track) = self.loaded.as_ref().map(|l| l.track) {
            self.load_track(track);
        }
    }

    /// (Re)decodes the selected track with the current encoding. Discards unsaved edits.
    pub fn load_track(&mut self, track: u64) {
        let enc = subs::encoding_by_name(&self.enc_name);
        let Some(l) = self.loaded.as_mut() else { return };
        let Some(file) = l.file.as_ref() else { return };
        let Some(t) = file.tracks.iter().find(|t| t.number == track) else { return };
        match subs::load_cues(file, t, enc) {
            Ok(cues) => {
                l.caps = cues.iter().map(|c| edit::max_data_len(file, &c.block)).collect();
                self.hint = (cues.iter().any(|c| c.had_decode_errors))
                    .then(|| subs::detect_encoding(file, t).ok())
                    .flatten()
                    .map(subs::Encoding::name)
                    .filter(|n| *n != enc.name());
                l.deleted = vec![false; cues.len()];
                l.times = vec![None; cues.len()];
                l.drafts.clear();
                l.selected = vec![false; cues.len()];
                l.anchor = None;
                l.cues = cues;
                l.track = track;
                l.history = History::default();
                l.preview = None;
                self.current = None;
                self.focus = None;
                self.refresh_filter();
            }
            Err(e) => self.error(fill(self.lang.read_failed(), &[("e", &e)])),
        }
    }

    /// Unsaved changes (ticked checkboxes are not).
    pub fn dirty(&self) -> bool {
        self.loaded.as_ref().is_some_and(|l| l.counts() != (0, 0, 0))
    }

    // ------------------------------------------------------------------ search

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

    // ------------------------------------------------------------------ selection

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

    // ------------------------------------------------------------------ editing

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

    // ------------------------------------------------------------------ undo / redo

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
    fn report(&mut self, touched: &[Row], done: &str) {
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
    fn show(&mut self, row: Row) {
        let position = self.loaded.as_ref().and_then(|l| l.visible.iter().position(|&r| r == row));
        self.scroll_to = position.filter(|p| !self.shown_rows.contains(p));
    }

    // ------------------------------------------------------------------ preview

    /// What saving the pending changes would do (`None` if there are none). Nothing is written.
    pub fn preview(&mut self) -> Option<Note> {
        if !self.dirty() {
            return None;
        }
        let lang = self.lang;
        let l = self.loaded.as_mut()?;
        let file = l.file.as_ref()?;
        let mut key = DefaultHasher::new();
        (lang as usize, &self.enc_name, &l.deleted).hash(&mut key);
        for c in l.cues.iter().filter(|c| c.is_modified()) {
            (c.index, &c.text).hash(&mut key);
        }
        for (i, t) in l.times.iter().enumerate() {
            if let Some(t) = t {
                (i, &t.start, &t.end).hash(&mut key);
            }
        }
        for d in &l.drafts {
            (d.id, &d.start, &d.end, &d.text).hash(&mut key);
        }
        let key = key.finish();
        if l.preview.as_ref().is_none_or(|p| p.0 != key) {
            let note = match l.new_times(lang).and_then(|times| Ok((times, l.new_lines(lang)?))) {
                Err((_, note)) => note,
                Ok((times, new_lines)) => {
                    let changes =
                        worker::Changes { cues: &l.cues, times: &times, delete: &l.deleted, new_lines: &new_lines };
                    let planned = worker::plan(file, l.track, &changes, &self.enc_name, true, lang);
                    describe(lang, planned, l.counts())
                }
            };
            l.preview = Some((key, note));
        }
        l.preview.as_ref().map(|p| p.1.clone())
    }

    // ------------------------------------------------------------------ export

    /// Suggested file name for the exported track: `movie.<language or track number>.<ext>`.
    pub fn export_name(&self) -> Option<(String, &'static str)> {
        let l = self.loaded.as_ref()?;
        let t = l.file.as_ref()?.tracks.iter().find(|t| t.number == l.track)?;
        let extension = subs::export_extension(&t.codec_id)?;
        let stem = l.path.file_stem()?.to_string_lossy();
        let tag = match t.language.as_deref() {
            Some(language) if language != "und" => language.to_string(),
            _ => format!("track{}", t.number),
        };
        Some((format!("{stem}.{tag}.{extension}"), extension))
    }

    /// Writes the shown track, unsaved changes included, to `destination`. The .mkv is not
    /// modified. An existing destination is replaced: the file dialog has already asked.
    pub fn export_to(&mut self, destination: &Path) {
        let enc = subs::encoding_by_name(&self.enc_name);
        let lang = self.lang;
        let Some(l) = self.loaded.as_ref() else { return };
        let Some(file) = l.file.as_ref() else { return };
        let Some(t) = file.tracks.iter().find(|t| t.number == l.track) else { return };
        let times = match l.new_times(lang) {
            Ok(times) => times,
            Err((_, note)) => return self.error(note.text),
        };
        let (mut kept, mut lines) = (Vec::new(), Vec::new());
        for (i, cue) in l.cues.iter().enumerate().filter(|(i, _)| !l.deleted[*i]) {
            let mut line = subs::ExportLine::from(cue);
            if let Some((start, end)) = times[i] {
                line.start_ms = start;
                line.duration_ms = end.map(|end| end - start);
            }
            lines.push(line);
            kept.push(cue.clone());
        }
        let mut inserts = Vec::new();
        // A new line still empty is left out; one with text but wrong times is an error.
        for d in l.drafts.iter().filter(|d| !d.text.trim().is_empty()) {
            let Some((start, end)) = d.times() else { return self.error(lang.new_times()) };
            match subs::new_line(file, t, &kept, start, end, &d.text, enc, &inserts) {
                Ok(line) => {
                    lines.push(subs::ExportLine::unsaved(t, &line, start, end, &d.text));
                    inserts.push(line);
                }
                Err(e) => return self.error(fill(lang.export_failed(), &[("e", &e)])),
            }
        }
        lines.sort_by_key(|line| line.start_ms);
        let result = subs::export_lines(file, t, &lines, enc)
            .map_err(|e| e.to_string())
            .and_then(|content| subs::write_export(&l.path, destination, &content, true).map_err(|e| e.to_string()));
        let damaged = kept.iter().filter(|c| c.had_decode_errors).count();
        let message = if self.dirty() { lang.exported_unsaved() } else { lang.exported() };
        match result {
            Err(e) => self.error(fill(lang.export_failed(), &[("e", &e)])),
            Ok(()) if damaged > 0 => self.error(fill(lang.export_damaged(), &[("n", &damaged), ("enc", &enc.name())])),
            Ok(()) => {
                let name = destination.file_name().unwrap_or_default().to_string_lossy();
                self.status = Some((false, fill(message, &[("n", &lines.len()), ("name", &name)])));
            }
        }
    }

    // ------------------------------------------------------------------ saving

    /// Saves the pending changes, after asking if that shifts the end of the file.
    pub fn save(&mut self, ctx: &egui::Context) {
        if self.saving() || !self.dirty() {
            return;
        }
        let checked = self.loaded.as_ref().map(|l| l.new_times(self.lang).and_then(|_| l.new_lines(self.lang)));
        if let Some(Err((row, note))) = checked {
            self.quit_after_save = false;
            self.focus = Some(row);
            self.show(row);
            return self.error(note.text);
        }
        match self.preview() {
            Some(Note { tone: Tone::Warning, text }) => self.dialog = Some(Dialog::ConfirmRewrite(text)),
            _ => self.start_save(ctx, false),
        }
    }

    pub fn confirm_rewrite(&mut self, ctx: &egui::Context) {
        self.start_save(ctx, true);
    }

    pub fn cancel_rewrite(&mut self) {
        self.quit_after_save = false;
    }

    /// Writes in the background; `poll_save` picks up the result.
    fn start_save(&mut self, ctx: &egui::Context, allow_rewrite: bool) {
        let encoding = subs::encoding_by_name(&self.enc_name).name();
        let lang = self.lang;
        let Some(l) = self.loaded.as_mut() else { return };
        let (Ok(times), Ok(new_lines)) = (l.new_times(lang), l.new_lines(lang)) else { return };
        let Some(file) = l.file.take() else { return };
        let added_at_ms = new_lines.first().map(|n| n.start_ms);
        let request = worker::Request {
            path: l.path.clone(),
            file,
            track: l.track,
            cues: l.cues.clone(),
            times,
            delete: l.deleted.clone(),
            new_lines,
            encoding,
            allow_rewrite,
            lang,
        };
        self.status = None;
        self.pending = Some(Pending { job: worker::spawn(request, ctx.clone()), added_at_ms });
    }

    pub fn poll_save(&mut self, ctx: &egui::Context) {
        let Some(outcome) = self.pending.as_ref().and_then(|p| p.job.poll()) else { return };
        let Some(pending) = self.pending.take() else { return };
        let Some((path, track)) = self.loaded.as_ref().map(|l| (l.path.clone(), l.track)) else { return };
        match outcome {
            worker::Outcome::Refused { file, message } => {
                if let Some(l) = self.loaded.as_mut() {
                    l.file = Some(*file); // nothing was written: pending changes are intact
                }
                self.quit_after_save = false;
                self.error(message);
            }
            worker::Outcome::Failed(e) => {
                self.quit_after_save = false;
                self.open(&path, Some(track)); // restores a consistent file through the journal
                self.error(fill(self.lang.write_failed(), &[("e", &e)]));
            }
            worker::Outcome::Saved(message) => {
                self.open(&path, Some(track));
                self.status = Some((false, message));
                if let (Some(at), Some(l)) = (pending.added_at_ms, self.loaded.as_ref()) {
                    let starts = |r: &Row| matches!(r, Row::Cue(i) if l.cues[*i].start_ms >= at);
                    self.scroll_to = l.visible.iter().position(starts);
                }
                if self.quit_after_save {
                    self.quit_after_save = false;
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    // ------------------------------------------------------------------ closing

    /// Holds the window open while saving, or asks before losing pending edits.
    pub fn handle_close_request(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.saving() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.error(self.lang.busy_close());
        } else if self.dirty() && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::ConfirmQuit);
        }
    }

    pub fn quit_without_saving(&mut self, ctx: &egui::Context) {
        self.allow_close = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub fn save_and_quit(&mut self, ctx: &egui::Context) {
        self.quit_after_save = true;
        self.save(ctx);
    }
}

/// Turns a plan computed with the shift allowed into the pending-changes message.
fn describe(lang: Lang, planned: Result<edit::Plan, String>, (edited, added, deleted): (usize, usize, usize)) -> Note {
    let plan = match planned {
        Ok(plan) => plan,
        Err(text) => return Note { tone: Tone::Error, text },
    };
    let size = |bytes| lang.size(bytes);
    let (tone, effect) = match plan.level {
        edit::Level::None => (Tone::Good, lang.effect_none().to_string()),
        edit::Level::InPlace => (Tone::Good, fill(lang.effect_in_place(), &[("bytes", &size(plan.bytes_written()))])),
        edit::Level::Rewrite => (
            Tone::Warning,
            fill(
                lang.effect_rewrite(),
                &[("size", &size(plan.bytes_written())), ("from", &size(plan.orig_len)), ("to", &size(plan.new_len))],
            ),
        ),
    };
    let what = lang.changes(edited, added, deleted);
    Note { tone, text: fill(lang.pending(), &[("what", &what), ("effect", &effect)]) }
}
