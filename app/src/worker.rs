//! Saving on a background thread, so that rewriting a large file never freezes the window.

use crate::i18n::{fill, Lang};
use eframe::egui;
use edit::human_size as human;
use mkv::MkvFile;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
};
use subs::Cue;

/// A line to create.
#[derive(Clone)]
pub struct NewLine {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

pub struct Request {
    pub path: PathBuf,
    pub file: MkvFile,
    pub track: u64,
    pub cues: Vec<Cue>,
    /// `delete[i]`: remove `cues[i]`.
    pub delete: Vec<bool>,
    pub new_lines: Vec<NewLine>,
    pub encoding: &'static str,
    pub allow_rewrite: bool,
    pub lang: Lang,
}

/// The pending changes of a track.
pub struct Changes<'a> {
    pub cues: &'a [Cue],
    pub delete: &'a [bool],
    pub new_lines: &'a [NewLine],
}

pub enum Outcome {
    /// Planning failed: the file was not touched and is handed back.
    Refused { file: Box<MkvFile>, message: String },
    /// Writing failed part-way: the journal restores consistency when the file is reopened.
    Failed(String),
    Saved(String),
}

#[derive(Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    /// `None` while there is nothing measurable (planning, small in-place writes).
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| self.done.load(Ordering::Relaxed) as f32 / total as f32)
    }
}

pub struct Job {
    rx: Receiver<Outcome>,
    pub progress: Arc<Progress>,
}

impl Job {
    pub fn poll(&self) -> Option<Outcome> {
        match self.rx.try_recv() {
            Ok(o) => Some(o),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Outcome::Failed("the writer thread stopped unexpectedly".into())),
        }
    }
}

pub fn spawn(request: Request, ctx: egui::Context) -> Job {
    let (tx, rx) = mpsc::channel();
    let progress = Arc::new(Progress::default());
    let shared = progress.clone();
    thread::spawn(move || {
        let outcome = run(request, &shared, &ctx);
        let _ = tx.send(outcome);
        ctx.request_repaint();
    });
    Job { rx, progress }
}

/// Computes what writing these changes would do; nothing is written.
pub fn plan(
    file: &MkvFile,
    track: u64,
    changes: &Changes,
    encoding: &str,
    allow_rewrite: bool,
    lang: Lang,
) -> Result<edit::Plan, String> {
    let enc = subs::encoding_by_name(encoding);
    let mut kept = Vec::new();
    let mut deletes = Vec::new();
    for (i, cue) in changes.cues.iter().enumerate() {
        if changes.delete.get(i) == Some(&true) {
            deletes.push(cue.block);
        } else {
            kept.push(cue.clone());
        }
    }
    let describe = |e: subs::Error| match e {
        subs::Error::Unmappable { index: 0, ch, encoding } => fill(lang.unmappable_new(), &[("ch", &ch), ("enc", &encoding)]),
        subs::Error::Unmappable { index, ch, encoding } => {
            fill(lang.unmappable(), &[("n", &index), ("ch", &ch), ("enc", &encoding)])
        }
        other => other.to_string(),
    };
    let edits = subs::pending_edits(&kept, enc).map_err(describe)?;
    let mut inserts = Vec::new();
    if !changes.new_lines.is_empty() {
        let track = file.tracks.iter().find(|t| t.number == track).ok_or("Track not found.")?;
        // The lines that stay give the style; a number freed by a deletion can be used again.
        let like: &[Cue] = if kept.is_empty() { changes.cues } else { &kept };
        for n in changes.new_lines {
            let line = subs::new_line(file, track, like, n.start_ms, n.end_ms, &n.text, enc, &inserts).map_err(describe)?;
            inserts.push(line);
        }
    }
    let opts = edit::Options { allow_rewrite, compact_deletions: false };
    edit::plan_full(file, &edits, &deletes, &inserts, opts).map_err(|e| match e {
        edit::Error::NoRoom { rewrite_bytes, .. } => fill(lang.no_room(), &[("size", &human(rewrite_bytes))]),
        edit::Error::NoCluster { .. } => lang.no_cluster().into(),
        other => other.to_string(),
    })
}

fn run(request: Request, progress: &Progress, ctx: &egui::Context) -> Outcome {
    let r = &request;
    let changes = Changes { cues: &r.cues, delete: &r.delete, new_lines: &r.new_lines };
    let plan = match plan(&r.file, r.track, &changes, r.encoding, r.allow_rewrite, r.lang) {
        Ok(p) => p,
        Err(message) => return Outcome::Refused { file: Box::new(request.file), message },
    };
    let edited = r.cues.iter().enumerate().filter(|(i, c)| c.is_modified() && r.delete.get(*i) != Some(&true)).count();
    let what = r.lang.changes(edited, r.new_lines.len(), r.delete.iter().filter(|d| **d).count());
    let lang = r.lang;
    let path = request.path.clone();
    drop(request); // release the memory mapping before writing (required on Windows)

    let result = edit::apply_with_progress(&path, &plan, &mut |done, total| {
        progress.total.store(total, Ordering::Relaxed);
        progress.done.store(done, Ordering::Relaxed);
        ctx.request_repaint();
    });
    if let Err(e) = result {
        return Outcome::Failed(e.to_string());
    }
    Outcome::Saved(match plan.level {
        edit::Level::None => lang.saved_nothing().to_string(),
        edit::Level::InPlace => fill(
            lang.saved_in_place(),
            &[("what", &what), ("changed", &plan.bytes_written()), ("total", &plan.orig_len)],
        ),
        edit::Level::Rewrite => fill(
            lang.saved_rewrite(),
            &[
                ("what", &what),
                ("size", &human(plan.bytes_written())),
                ("from", &human(plan.orig_len)),
                ("to", &human(plan.new_len)),
            ],
        ),
    })
}
