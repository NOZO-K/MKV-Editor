//! Opening a file or a track, and exporting it.

use super::*;
use crate::{history::History, i18n::fill};
use mkv::MkvFile;
use std::path::Path;

impl App {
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
    pub(super) fn open(&mut self, path: &Path, track: Option<u64>) {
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
}
