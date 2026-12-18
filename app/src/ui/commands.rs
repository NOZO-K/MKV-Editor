//! File dialogs and keyboard shortcuts.

use super::*;
use crate::app::App;
use eframe::egui::{self, Key, Modifiers};

pub(super) fn pick_file(app: &mut App) {
    if app.dirty() {
        return app.error(app.lang.unsaved_open());
    }
    if let Some(path) = rfd::FileDialog::new().add_filter("Matroska", &["mkv"]).pick_file() {
        app.request_open(&path);
    }
}

pub(super) fn pick_export(app: &mut App) {
    let Some((file_name, extension)) = app.export_name() else { return };
    let mut dialog =
        rfd::FileDialog::new().add_filter(app.lang.subtitle_files(), &[extension]).set_file_name(file_name);
    if let Some(folder) = app.loaded.as_ref().and_then(|l| l.path.parent()) {
        dialog = dialog.set_directory(folder);
    }
    if let Some(path) = dialog.save_file() {
        app.export_to(&path);
    }
}

/// Label of a shortcut using the platform's command key: "⌘S" on macOS, "Ctrl+S" on Linux/Windows.
pub(super) fn shortcut_label(key: &str) -> String {
    let command = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
    format!("{command}{key}")
}

/// Keyboard shortcuts (`COMMAND` is ⌘ on macOS, Ctrl elsewhere).
pub(super) fn shortcuts(app: &mut App, ctx: &egui::Context) {
    // The search fields keep their own text undo.
    let in_search_field = ctx
        .memory(eframe::egui::Memory::focused)
        .is_some_and(|id| id == egui::Id::unique(FIND_ID) || id == egui::Id::unique(REPLACE_ID));
    let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
    if pressed(Modifiers::COMMAND, Key::Q) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    if app.saving() || app.dialog.is_some() {
        return;
    }
    if !in_search_field {
        // Redo first: a shortcut without Shift also matches when Shift is held.
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            app.redo();
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            app.undo();
        }
    }
    if pressed(Modifiers::COMMAND, Key::S) {
        app.save(ctx);
    }
    if pressed(Modifiers::COMMAND, Key::O) {
        pick_file(app);
    }
    if app.loaded.is_some() && pressed(Modifiers::COMMAND, Key::F) {
        app.open_search();
    }
    if pressed(Modifiers::COMMAND, Key::N) {
        app.add_line(None);
    }
    if app.search.open && pressed(Modifiers::NONE, Key::Escape) {
        app.close_search();
    }
}
