//! Writing the changes into the file, and closing the window meanwhile.

use super::*;
use crate::{
    i18n::{fill, Lang},
    worker,
};
use eframe::egui;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Turns a plan computed with the shift allowed into the pending-changes message.
pub(super) fn describe(
    lang: Lang,
    planned: Result<edit::Plan, String>,
    (edited, added, deleted): (usize, usize, usize),
) -> Note {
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

impl App {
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
    pub(super) fn start_save(&mut self, ctx: &egui::Context, allow_rewrite: bool) {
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
