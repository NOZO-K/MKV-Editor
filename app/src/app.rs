//! Application state and actions (file loading, editing, search, saving, closing).

mod document;
mod edits;
mod files;
mod saving;

use crate::{
    fonts::Fonts,
    i18n::{fill, Lang},
    settings, worker,
};
pub use document::*;
use std::{ops::Range, path::PathBuf};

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

    // ------------------------------------------------------------------ search

    // ------------------------------------------------------------------ selection

    // ------------------------------------------------------------------ editing

    // ------------------------------------------------------------------ undo / redo

    // ------------------------------------------------------------------ preview

    // ------------------------------------------------------------------ export

    // ------------------------------------------------------------------ saving

    // ------------------------------------------------------------------ closing
}
