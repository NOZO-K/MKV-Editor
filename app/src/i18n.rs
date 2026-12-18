//! Every text of the interface. Each key lists one translation per language, so that a missing
//! one does not compile. `{name}` marks a value inserted by `fill`.

use std::fmt::Display;

const LANGUAGES: usize = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    English,
}

/// Replaces each `{name}` of `template` by its value.
pub fn fill(template: &str, values: &[(&str, &dyn Display)]) -> String {
    values.iter().fold(template.to_string(), |text, (name, value)| text.replace(&format!("{{{name}}}"), &value.to_string()))
}

macro_rules! strings {
    ($($key:ident: [$($text:literal),+ $(,)?],)*) => {
        impl Lang {
            $(pub fn $key(self) -> &'static str {
                const TEXTS: [&str; LANGUAGES] = [$($text),+];
                TEXTS[self as usize]
            })*
        }
    };
}

impl Lang {
    /// "2 edited, 1 added": the pending changes, leaving out what there is none of.
    pub fn changes(self, edited: usize, added: usize, deleted: usize) -> String {
        [(edited, self.n_edited()), (added, self.n_added()), (deleted, self.n_deleted())]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, text)| fill(text, &[("n", &n)]))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

strings! {
    // Toolbar
    open: ["📂 Open…"],
    undo: ["↺ Undo"],
    redo: ["↻ Redo"],
    either: ["{a} or {b}"],
    add_line: ["➕ Add line"],
    delete_n: ["🗑 Delete ({n})"],
    delete_n_hint: ["Mark the ticked lines for deletion"],
    search: ["🔍 Search"],
    export: ["📤 Export…"],
    export_hint: ["Save this track as a subtitle file (UTF-8)"],
    discard: ["Discard changes"],
    save: ["💾 Save"],
    encoding: ["Encoding:"],
    locked: ["Save or discard your changes to switch track or encoding."],
    try_encoding: ["⚠ invalid bytes in {enc} — try {hint}"],
    // Search bar
    find: ["Find"],
    replace_with: ["Replace with"],
    match_case: ["Match case"],
    only_matching: ["Only matching lines"],
    replace_all: ["Replace all"],
    close: ["✖ Close"],
    matches: ["{hits} match(es) in {lines} line(s)"],
    // List
    select_all: ["Select all"],
    col_time: ["Time"],
    col_text: ["Text"],
    col_status: ["Status"],
    line_count: ["{n} line(s)"],
    shown_of: ["{shown} of {total} line(s) shown"],
    hidden_ticked: ["{n} ticked line(s) hidden by the filter"],
    shift_hint: ["Shift+click ticks a range"],
    select_line: ["Select line {n}"],
    delete_line: ["Delete line {n}"],
    restore_line: ["Restore line {n}"],
    add_after: ["Add a line after line {n}"],
    add_after_new: ["Add a line after this new line"],
    remove_new: ["Remove new line"],
    start_new: ["Start of new line"],
    end_new: ["End of new line"],
    text_new: ["Text of new line"],
    text_hint: ["Subtitle text"],
    status_edited: ["• Edited"],
    status_new: ["+ New"],
    status_deleted: ["× Deleted"],
    status_longer: ["⚠ Longer"],
    status_not_in: ["⚠ '{ch}' not in {enc}"],
    status_bad_bytes: ["⚠ Invalid bytes"],
    status_times: ["⚠ Check times"],
    tip_in_place: ["{len} of {cap} bytes: written in place."],
    tip_longer: ["{len} bytes for {cap} available: the end of the file will be shifted."],
    tip_bad_bytes: ["Pick the right encoding to read this line."],
    tip_times: ["Use h:mm:ss.mmm, with the end after the start."],
    // Empty window
    empty_title: ["Drop an .mkv file here"],
    empty_hint: ["to edit its text subtitles (SRT, ASS, WebVTT)"],
    open_file: ["Open a file…"],
    empty_note: ["Changes are written straight into the file: the video is never re-encoded."],
    // Status bar and messages
    idle_hint: ["Changes stay here until you save them."],
    pending: ["To save: {what}. {effect}"],
    n_edited: ["{n} edited"],
    n_added: ["{n} added"],
    n_deleted: ["{n} deleted"],
    effect_none: ["Nothing to write."],
    effect_in_place: ["Written in place ({bytes}): the file size does not change."],
    effect_rewrite: ["The end of the file will be shifted: {size} rewritten, using as much temporary disk space; the file goes from {from} to {to}."],
    saved_in_place: ["Saved: {what}. {changed} of {total} bytes changed, file size unchanged."],
    saved_rewrite: ["Saved: {what}. End of the file shifted ({size} rewritten; {from} to {to})."],
    saved_nothing: ["Nothing to save."],
    unsaved_open: ["There are unsaved changes: save or discard them before opening another file."],
    not_mkv: ["'{path}' is not an .mkv file: only .mkv files are accepted."],
    rolled_back: ["An interrupted write was rolled back (file restored)."],
    completed: ["An interrupted write was completed automatically."],
    journal_failed: ["Could not recover from the journal: {e}"],
    rejected: ["File rejected: {e}"],
    only_encoded_tracks: ["The text subtitle tracks of this file are compressed or encrypted, which is not supported."],
    no_text_track: ["This file has no text subtitle track (SRT/ASS/WebVTT)."],
    skipped_tracks: ["{n} compressed or encrypted subtitle track(s) are not shown: editing them is not supported."],
    detected: ["Encoding detected: {enc}. If the text looks wrong, pick another one in the list."],
    read_failed: ["Could not read the subtitles: {e}"],
    replaced: ["{hits} replacement(s) in {lines} line(s) — not saved yet."],
    marked_deleted: ["{n} line(s) marked for deletion: removed from the file when you save."],
    undone: ["Undone: {what}."],
    redone: ["Redone: {what}."],
    what_line: ["line {n}"],
    what_new: ["a new line"],
    what_lines: ["{n} lines"],
    exported: ["{n} line(s) exported to {name} (UTF-8)."],
    exported_unsaved: ["{n} line(s) exported to {name} (UTF-8, unsaved changes included)."],
    export_failed: ["Export failed: {e}"],
    export_damaged: ["Exported, but {n} line(s) have bytes that are invalid in {enc} and were replaced by a placeholder. Choose the right encoding and export again."],
    write_failed: ["Write failed: {e}"],
    busy_close: ["Writing in progress: wait before closing the window."],
    new_times: ["New line: use h:mm:ss.mmm, with the end after the start."],
    new_without_text: ["Type the text of the new line at {time}."],
    unmappable: ["Line {n}: '{ch}' cannot be written in {enc}."],
    unmappable_new: ["'{ch}' cannot be written in {enc}."],
    no_cluster: ["This time is too far from the video: no part of the file can hold the line."],
    no_room: ["Not enough room: the end of the file has to be shifted (about {size})."],
    // Dialogs
    rewrite_title: ["Rewrite the end of the file?"],
    rewrite_note: ["This can take a while on a large file. Do not quit meanwhile."],
    rewrite_and_save: ["Rewrite and save"],
    cancel: ["Cancel"],
    quit_title: ["Save your changes?"],
    quit_body: ["Not saved yet: {what}."],
    save_and_quit: ["💾 Save and quit"],
    quit_anyway: ["Quit without saving"],
    writing: ["Writing…"],
    writing_note: ["Do not quit the application or open the file in another program."],
}
