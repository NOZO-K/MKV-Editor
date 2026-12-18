//! Saving on a background thread, so that rewriting a large file never freezes the window.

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
    /// `delete[i]`: remove `cues[i]` (its space stays reserved).
    pub delete: Vec<bool>,
    pub new_line: Option<NewLine>,
    pub encoding: &'static str,
    pub allow_rewrite: bool,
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
/// `delete` may be empty when no line is to be removed.
pub fn plan(
    file: &MkvFile,
    track: u64,
    cues: &[Cue],
    delete: &[bool],
    new_line: Option<&NewLine>,
    encoding: &str,
    allow_rewrite: bool,
) -> Result<edit::Plan, String> {
    let enc = subs::encoding_by_name(encoding);
    let mut kept = Vec::new();
    let mut deletes = Vec::new();
    for (i, cue) in cues.iter().enumerate() {
        if delete.get(i) == Some(&true) {
            deletes.push(cue.block);
        } else {
            kept.push(cue.clone());
        }
    }
    let describe = |e: subs::Error| match e {
        subs::Error::Unmappable { index: 0, ch, encoding } => format!("'{ch}' cannot be written in {encoding}."),
        subs::Error::Unmappable { index, ch, encoding } => format!("Line {index}: '{ch}' cannot be written in {encoding}."),
        subs::Error::BadTimes => "The end must be after the start.".into(),
        subs::Error::EmptyText => "The text is empty.".into(),
        other => other.to_string(),
    };
    let edits = subs::pending_edits(&kept, enc).map_err(describe)?;
    let mut inserts = Vec::new();
    if let Some(n) = new_line {
        let track = file.tracks.iter().find(|t| t.number == track).ok_or("Track not found.")?;
        let line = subs::new_line(file, track, cues, n.start_ms, n.end_ms, &n.text, enc, &inserts).map_err(describe)?;
        inserts.push(line);
    }
    let opts = edit::Options { allow_rewrite, compact_deletions: false };
    edit::plan_full(file, &edits, &deletes, &inserts, opts).map_err(|e| match e {
        edit::Error::NoRoom { rewrite_bytes, .. } => format!(
            "Not enough room at this place in the file. The end of the file has to be shifted (≈ {} to rewrite): \
             tick \"Allow shifting the end of the file\" to continue.",
            human(rewrite_bytes)
        ),
        edit::Error::NoCluster { .. } => {
            "This time is too far from the video: no part of the file can hold the line.".into()
        }
        other => other.to_string(),
    })
}

fn run(request: Request, progress: &Progress, ctx: &egui::Context) -> Outcome {
    let r = &request;
    let planned = plan(&r.file, r.track, &r.cues, &r.delete, r.new_line.as_ref(), r.encoding, r.allow_rewrite);
    let plan = match planned {
        Ok(p) => p,
        Err(message) => return Outcome::Refused { file: Box::new(request.file), message },
    };
    let deleted = request.delete.iter().filter(|d| **d).count();
    let added = request.new_line.is_some();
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

    let mut message = String::new();
    if deleted > 0 {
        message += &format!("{deleted} line(s) deleted, freed space kept in reserve. ");
    }
    if added {
        message += "Line added. ";
    }
    message += &match plan.level {
        edit::Level::None => "Nothing to save.".to_string(),
        edit::Level::InPlace => format!(
            "Saved in place: {} of {} bytes changed (file not remuxed, size unchanged).",
            plan.bytes_written(),
            plan.orig_len
        ),
        edit::Level::Rewrite => format!(
            "Saved: end of the file shifted ({} rewritten; {} → {}). Indexes and sizes updated.",
            human(plan.bytes_written()),
            human(plan.orig_len),
            human(plan.new_len)
        ),
    };
    Outcome::Saved(message)
}
