//! Application state and actions (file loading, selection, search, saving, closing).

use crate::{
    history::{Change, History},
    search, worker,
};
use eframe::egui;
use mkv::MkvFile;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    path::{Path, PathBuf},
};
use subs::Cue;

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
    /// Rows whose checkbox is ticked (candidates for deletion).
    pub selected: Vec<bool>,
    /// Last clicked checkbox, start of a Shift+click range.
    pub anchor: Option<usize>,
    /// Indices of the rows shown (all of them unless the search filter is active). Only
    /// recomputed when the search changes, so a line does not vanish while being typed in.
    pub visible: Vec<usize>,
    /// Undo / redo of the pending changes of this track.
    pub history: History,
    /// Cached result of `App::preview`, keyed by the changes it was computed for.
    preview: Option<(u64, Note)>,
}

/// How much attention a message deserves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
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
        Self { open: false, query: String::new(), replacement: String::new(), case_sensitive: false, filter: true, focus: false }
    }
}

#[derive(Clone, Default)]
pub struct AddForm {
    pub start: String,
    pub end: String,
    pub text: String,
    pub error: Option<String>,
    preview: Option<(u64, Note)>,
}

pub enum Dialog {
    ConfirmDelete,
    AddLine(AddForm),
    ConfirmQuit,
}

struct Pending {
    job: worker::Job,
    /// Kept to reopen the "add line" dialog if the save is refused.
    form: Option<AddForm>,
    added_at_ms: Option<i64>,
}

pub struct App {
    pub loaded: Option<Loaded>,
    pub enc_name: String,
    /// The encoding was picked by hand: stop detecting it for this file.
    pub enc_manual: bool,
    pub hint: Option<&'static str>,
    pub allow_rewrite: bool,
    pub search: Search,
    pub dialog: Option<Dialog>,
    /// (is_error, message)
    pub status: Option<(bool, String)>,
    /// Row (position in `visible`) the list must scroll to.
    pub scroll_to: Option<usize>,
    /// Rows drawn during the last frame.
    pub shown_rows: Range<usize>,
    pending: Option<Pending>,
    quit_after_save: bool,
    /// The user chose to quit: let the next close request through.
    allow_close: bool,
}

impl Default for App {
    fn default() -> Self {
        Self {
            loaded: None,
            enc_name: "UTF-8".into(),
            enc_manual: false,
            hint: None,
            allow_rewrite: false,
            search: Search::default(),
            dialog: None,
            status: None,
            scroll_to: None,
            shown_rows: 0..0,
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
            return self.error("There are unsaved changes: save or revert them before opening another file.");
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
            return self.error(format!("'{}' is not an .mkv file: only .mkv files are accepted.", path.display()));
        }
        let mut note = None;
        match edit::recover(path) {
            Ok(edit::Recovery::RolledBack) => note = Some("An interrupted write was rolled back (file restored)."),
            Ok(edit::Recovery::Completed) => note = Some("An interrupted write was completed automatically."),
            Ok(edit::Recovery::Nothing) => {}
            Err(e) => return self.error(format!("Could not recover from the journal: {e}")),
        }
        let file = match MkvFile::open(path) {
            Ok(f) => f,
            Err(e) => return self.error(format!("File rejected: {e}")),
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
            return self.error(if encoded > 0 {
                "The text subtitle tracks of this file are compressed or encrypted, which is not supported."
            } else {
                "This file has no text subtitle track (SRT/ASS/WebVTT)."
            });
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
            selected: vec![],
            anchor: None,
            visible: vec![],
            history: History::default(),
            preview: None,
        });
        let skipped = (encoded > 0)
            .then(|| format!("{encoded} compressed or encrypted subtitle track(s) are not shown: editing them is not supported."));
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
        const DETECTED: &str = "Encoding detected: ";
        if self.status.as_ref().is_some_and(|s| s.1.starts_with(DETECTED)) {
            self.status = None; // about the previous track
        }
        if let Some(enc) = detected {
            self.enc_name = enc.name().to_string();
            if enc.name() != "UTF-8" {
                let message = format!("{DETECTED}{}. If the text looks wrong, pick another one in the list.", enc.name());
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
                    .map(|e| e.name())
                    .filter(|n| *n != enc.name());
                l.selected = vec![false; cues.len()];
                l.anchor = None;
                l.cues = cues;
                l.track = track;
                l.history = History::default();
                l.preview = None;
                self.refresh_filter();
            }
            Err(e) => self.error(format!("Could not read the subtitles: {e}")),
        }
    }

    /// Unsaved text edits (ticked checkboxes are not "unsaved changes").
    pub fn dirty(&self) -> bool {
        self.loaded.as_ref().is_some_and(|l| l.cues.iter().any(Cue::is_modified))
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
        l.visible = (0..l.cues.len())
            .filter(|&i| !filtering || !search::find(&l.cues[i].text, &s.query, s.case_sensitive).is_empty())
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
        l.cues.iter().fold((0, 0), |(hits, lines), c| {
            let n = search::find(&c.text, &self.search.query, self.search.case_sensitive).len();
            (hits + n, lines + usize::from(n > 0))
        })
    }

    /// Replaces in every line; the result stays pending until saved.
    pub fn replace_all(&mut self) {
        let s = &self.search;
        let Some(l) = self.loaded.as_mut() else { return };
        let (mut hits, mut lines) = (0, 0);
        let mut changes = Vec::new();
        for (i, cue) in l.cues.iter_mut().enumerate() {
            let (text, n) = search::replace_all(&cue.text, &s.query, &s.replacement, s.case_sensitive);
            if n > 0 {
                changes.push(Change { cue: i, before: std::mem::replace(&mut cue.text, text), after: cue.text.clone() });
                hits += n;
                lines += 1;
            }
        }
        l.history.record(changes, None);
        // The filtered list is left as it is, so the replaced lines stay visible for review.
        self.status = Some((false, format!("{hits} replacement(s) in {lines} line(s) — not saved yet.")));
    }

    // ------------------------------------------------------------------ selection

    pub fn selected_count(&self) -> usize {
        self.loaded.as_ref().map_or(0, |l| l.selected.iter().filter(|s| **s).count())
    }

    /// Ticked lines that the search filter currently hides.
    pub fn hidden_selected_count(&self) -> usize {
        let Some(l) = self.loaded.as_ref() else { return 0 };
        self.selected_count() - l.visible.iter().filter(|&&i| l.selected[i]).count()
    }

    /// Bytes freed in the file by the ticked lines (their blocks become reserved space).
    pub fn selected_bytes(&self) -> u64 {
        self.loaded.as_ref().map_or(0, |l| {
            l.cues
                .iter()
                .zip(&l.selected)
                .filter(|(_, s)| **s)
                .map(|(c, _)| c.block.container.end - c.block.container.offset)
                .sum()
        })
    }

    /// The checkbox of row `i` was clicked and is now `value`. With Shift, every shown row
    /// between the previously clicked one and `i` takes the same value.
    pub fn clicked_checkbox(&mut self, i: usize, value: bool, shift: bool) {
        let Some(l) = self.loaded.as_mut() else { return };
        let pos = |x: usize| l.visible.iter().position(|&v| v == x);
        if let (true, Some(a), Some(b)) = (shift, l.anchor.and_then(pos), pos(i)) {
            for &row in &l.visible[a.min(b)..=a.max(b)] {
                l.selected[row] = value;
            }
        }
        l.selected[i] = value;
        l.anchor = Some(i);
    }

    pub fn select_visible(&mut self, value: bool) {
        let Some(l) = self.loaded.as_mut() else { return };
        for &i in &l.visible {
            l.selected[i] = value;
        }
    }

    // ------------------------------------------------------------------ editing

    /// Restores every line to what is in the file. This can be undone too.
    pub fn revert(&mut self) {
        let Some(l) = self.loaded.as_mut() else { return };
        let mut changes = Vec::new();
        for (i, cue) in l.cues.iter_mut().enumerate().filter(|(_, c)| c.is_modified()) {
            let before = std::mem::replace(&mut cue.text, cue.original.clone());
            changes.push(Change { cue: i, before, after: cue.text.clone() });
        }
        l.history.record(changes, None);
        self.status = None;
        self.refresh_filter();
    }

    // ------------------------------------------------------------------ undo / redo

    pub fn undo(&mut self) {
        let Some(l) = self.loaded.as_mut() else { return };
        if let Some(touched) = l.history.undo(&mut l.cues) {
            self.reveal(&touched, "Undone");
        }
    }

    pub fn redo(&mut self) {
        let Some(l) = self.loaded.as_mut() else { return };
        if let Some(touched) = l.history.redo(&mut l.cues) {
            self.reveal(&touched, "Redone");
        }
    }

    /// Reports an undo / redo and brings the first line it touched into view.
    fn reveal(&mut self, touched: &[usize], done: &str) {
        let Some(l) = self.loaded.as_ref() else { return };
        let what = match touched {
            [i] => format!("line {}", l.cues[*i].index),
            _ => format!("{} lines", touched.len()),
        };
        let row = touched.first().and_then(|i| l.visible.iter().position(|v| v == i));
        self.scroll_to = row.filter(|r| !self.shown_rows.contains(r));
        self.status = Some((false, format!("{done}: {what}.")));
    }

    // ------------------------------------------------------------------ preview

    /// What saving the pending changes would do (`None` if there are none). Nothing is written.
    pub fn preview(&mut self) -> Option<Note> {
        if !self.dirty() {
            return None;
        }
        let allow_rewrite = self.allow_rewrite;
        let l = self.loaded.as_mut()?;
        let file = l.file.as_ref()?;
        let mut key = DefaultHasher::new();
        allow_rewrite.hash(&mut key);
        let mut lines = 0;
        for c in l.cues.iter().filter(|c| c.is_modified()) {
            (c.index, &c.text).hash(&mut key);
            lines += 1;
        }
        let key = key.finish();
        if l.preview.as_ref().is_none_or(|p| p.0 != key) {
            let planned = worker::plan(file, l.track, &l.cues, &[], None, &self.enc_name, true);
            let mut note = describe(planned, allow_rewrite);
            note.text = format!("To save: {lines} line(s). {}", note.text);
            l.preview = Some((key, note));
        }
        l.preview.as_ref().map(|p| p.1.clone())
    }

    /// The same for the line being typed in the "add line" dialog, once it is complete.
    pub fn preview_add(&mut self, form: &mut AddForm) -> Option<Note> {
        let (start_ms, end_ms) = (subs::parse_time(&form.start)?, subs::parse_time(&form.end)?);
        if end_ms <= start_ms || form.text.trim().is_empty() {
            return None;
        }
        let allow_rewrite = self.allow_rewrite;
        let l = self.loaded.as_ref()?;
        let file = l.file.as_ref()?;
        let mut key = DefaultHasher::new();
        (start_ms, end_ms, &form.text, allow_rewrite).hash(&mut key);
        let key = key.finish();
        if form.preview.as_ref().is_none_or(|p| p.0 != key) {
            let line = worker::NewLine { start_ms, end_ms, text: form.text.clone() };
            let planned = worker::plan(file, l.track, &l.cues, &[], Some(&line), &self.enc_name, true);
            form.preview = Some((key, describe(planned, allow_rewrite)));
        }
        form.preview.as_ref().map(|p| p.1.clone())
    }

    /// A blank "add line" form, placed right after the ticked line, or else after the last one.
    pub fn new_add_form(&self) -> AddForm {
        let start = self.loaded.as_ref().map_or(0, |l| {
            let ticked: Vec<usize> = (0..l.cues.len()).filter(|&i| l.selected[i]).collect();
            let after = match ticked[..] {
                [i] => l.cues.get(i),
                _ => l.cues.last(),
            };
            after.map_or(0, |c| c.start_ms + c.duration_ms.unwrap_or(2000))
        });
        AddForm { start: subs::format_time(start), end: subs::format_time(start + 2000), ..Default::default() }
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

    /// Writes the shown track, unsaved edits included, to `destination`. The .mkv is not modified.
    /// An existing destination is replaced: the file dialog has already asked.
    pub fn export_to(&mut self, destination: &Path) {
        let enc = subs::encoding_by_name(&self.enc_name);
        let Some(l) = self.loaded.as_ref() else { return };
        let Some(file) = l.file.as_ref() else { return };
        let Some(t) = file.tracks.iter().find(|t| t.number == l.track) else { return };
        let result = subs::export(file, t, &l.cues, enc)
            .map_err(|e| e.to_string())
            .and_then(|content| subs::write_export(&l.path, destination, &content, true).map_err(|e| e.to_string()));
        let damaged = l.cues.iter().filter(|c| c.had_decode_errors).count();
        let unsaved = if self.dirty() { ", unsaved changes included" } else { "" };
        let count = l.cues.len();
        match result {
            Err(e) => self.error(format!("Export failed: {e}")),
            Ok(()) if damaged > 0 => self.error(format!(
                "Exported, but {damaged} line(s) have bytes that are invalid in {} and were replaced by a placeholder. \
                 Choose the right encoding and export again.",
                enc.name()
            )),
            Ok(()) => {
                let name = destination.file_name().unwrap_or_default().to_string_lossy();
                self.status = Some((false, format!("{count} line(s) exported to {name} (UTF-8{unsaved}).")));
            }
        }
    }

    // ------------------------------------------------------------------ saving

    /// Saves pending text edits, plus either the deletion of the ticked lines or a new line.
    /// Runs in the background; `poll_save` picks up the result.
    fn start_save(&mut self, ctx: &egui::Context, delete_selected: bool, add: Option<(worker::NewLine, AddForm)>) {
        if self.saving() {
            return;
        }
        let encoding = subs::encoding_by_name(&self.enc_name).name();
        let allow_rewrite = self.allow_rewrite;
        let Some(l) = self.loaded.as_mut() else { return };
        let Some(file) = l.file.take() else { return };
        let (new_line, form) = add.map_or((None, None), |(n, f)| (Some(n), Some(f)));
        let added_at_ms = new_line.as_ref().map(|n| n.start_ms);
        let request = worker::Request {
            path: l.path.clone(),
            file,
            track: l.track,
            cues: l.cues.clone(),
            delete: l.selected.iter().map(|&s| delete_selected && s).collect(),
            new_line,
            encoding,
            allow_rewrite,
        };
        self.status = None;
        self.pending = Some(Pending { job: worker::spawn(request, ctx.clone()), form, added_at_ms });
    }

    pub fn save(&mut self, ctx: &egui::Context) {
        if self.dirty() {
            self.start_save(ctx, false, None);
        }
    }

    pub fn delete_selected(&mut self, ctx: &egui::Context) {
        if self.selected_count() > 0 {
            self.start_save(ctx, true, None);
        }
    }

    pub fn add_line(&mut self, ctx: &egui::Context, form: AddForm) {
        let (Some(start_ms), Some(end_ms)) = (subs::parse_time(&form.start), subs::parse_time(&form.end)) else {
            return;
        };
        let line = worker::NewLine { start_ms, end_ms, text: form.text.clone() };
        self.start_save(ctx, false, Some((line, form)));
    }

    pub fn poll_save(&mut self, ctx: &egui::Context) {
        let Some(outcome) = self.pending.as_ref().and_then(|p| p.job.poll()) else { return };
        let Some(pending) = self.pending.take() else { return };
        let Some((path, track)) = self.loaded.as_ref().map(|l| (l.path.clone(), l.track)) else { return };
        match outcome {
            worker::Outcome::Refused { file, message } => {
                if let Some(l) = self.loaded.as_mut() {
                    l.file = Some(*file); // nothing was written: pending edits are intact
                }
                self.quit_after_save = false;
                match pending.form {
                    Some(mut form) => {
                        form.error = Some(message);
                        self.dialog = Some(Dialog::AddLine(form));
                    }
                    None => self.error(message),
                }
            }
            worker::Outcome::Failed(e) => {
                self.quit_after_save = false;
                self.open(&path, Some(track)); // restores a consistent file through the journal
                self.error(format!("Write failed: {e}"));
            }
            worker::Outcome::Saved(message) => {
                self.open(&path, Some(track));
                self.status = Some((false, message));
                if let (Some(at), Some(l)) = (pending.added_at_ms, self.loaded.as_ref()) {
                    self.scroll_to = l.visible.iter().position(|&i| l.cues[i].start_ms >= at);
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
            self.error("Writing in progress: wait before closing the window.");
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

/// Turns a plan computed with the shift allowed into a message for the current setting.
fn describe(planned: Result<edit::Plan, String>, allow_rewrite: bool) -> Note {
    match planned {
        Err(text) => Note { tone: Tone::Error, text },
        Ok(plan) if plan.level != edit::Level::Rewrite => Note { tone: Tone::Good, text: plan.summary() },
        Ok(plan) => {
            let ask = if allow_rewrite { "" } else { " Tick \"Allow shifting the end of the file\" first." };
            Note { tone: Tone::Warning, text: plan.summary() + ask }
        }
    }
}
