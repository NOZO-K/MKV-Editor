//! Toolbar, file and search rows, messages and status bar.

use super::*;
use crate::{
    app::{App, Note, Tone},
    i18n::fill,
};
use eframe::egui::{self, vec2, Align, Layout, TextStyle};

pub(super) fn status_bar(app: &mut App, ui: &mut egui::Ui) {
    // Room for the preview and the status together: the list does not jump when one appears.
    ui.set_min_height(2.0 * ui.text_style_height(&TextStyle::Body) + ui.spacing().item_spacing.y);
    ui.set_min_width(ui.available_width());
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        ui.add_enabled_ui(!app.saving() && app.dialog.is_none(), |ui| language_selector(app, ui));
        ui.with_layout(Layout::top_down(Align::Min), |ui| messages(app, ui));
    });
}

/// Languages are listed under their own name, so that anyone can find theirs.
pub(super) fn language_selector(app: &mut App, ui: &mut egui::Ui) {
    let before = app.lang;
    let mut chosen = before;
    egui::ComboBox::from_id_salt("language")
        .height(400.0) // every language at once, without scrolling
        .selected_text(chosen.native_name())
        .show_ui(ui, |ui| {
            for &lang in &app.languages {
                ui.selectable_value(&mut chosen, lang, lang.native_name());
            }
        })
        .response
        .on_hover_text(app.lang.language());
    if chosen != before {
        app.set_language(chosen);
        app.fonts.install(ui.ctx(), chosen);
    }
}

pub(super) fn messages(app: &mut App, ui: &mut egui::Ui) {
    let c = colors(ui);
    let preview = app.preview();
    if let Some(note) = &preview {
        note_label(ui, note);
    }
    match &app.status {
        Some((true, message)) => {
            ui.colored_label(c.danger, format!("⚠ {message}"));
        }
        Some((false, message)) => {
            ui.label(message);
        }
        None if preview.is_none() && app.loaded.is_some() => {
            ui.weak(app.lang.idle_hint());
        }
        None => {}
    }
}

pub(super) fn note_label(ui: &mut egui::Ui, note: &Note) {
    let c = colors(ui);
    let (color, symbol) = match note.tone {
        Tone::Good => (c.accent, "•"),
        Tone::Info => (ui.visuals().text_color(), "•"),
        Tone::Warning => (c.warning, "⚠"),
        Tone::Error => (c.danger, "⚠"),
    };
    ui.colored_label(color, format!("{symbol} {}", note.text));
}

/// The actions, on a row of their own so that nothing that changes can move them. The buttons
/// about saving stay at the right end.
pub(super) fn toolbar(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    let dirty = app.dirty();
    let n_selected = app.selected_count();
    let mut export = false;
    ui.horizontal(|ui| {
        if ui.button(lang.open()).on_hover_text(shortcut_label("O")).clicked() {
            pick_file(app);
        }
        let Some(l) = app.loaded.as_ref() else { return };
        let (can_undo, can_redo) = (l.history.can_undo(), l.history.can_redo());
        ui.separator();
        if ui.add_enabled(can_undo, egui::Button::new(lang.undo())).on_hover_text(shortcut_label("Z")).clicked() {
            app.undo();
        }
        let redo_keys = fill(lang.either(), &[("a", &shortcut_label("Shift+Z")), ("b", &shortcut_label("Y"))]);
        if ui.add_enabled(can_redo, egui::Button::new(lang.redo())).on_hover_text(redo_keys).clicked() {
            app.redo();
        }
        ui.separator();
        if ui.button(lang.add_line()).on_hover_text(shortcut_label("N")).clicked() {
            app.add_line(None);
        }
        // A minimum width: the count must not push the following buttons.
        let delete = egui::Button::new(fill(lang.delete_n(), &[("n", &n_selected)])).min_size(vec2(130.0, 0.0));
        if ui.add_enabled(n_selected > 0, delete).on_hover_text(lang.delete_n_hint()).clicked() {
            app.delete_selected();
        }
        if ui.button(lang.search()).on_hover_text(shortcut_label("F")).clicked() {
            app.open_search();
        }
        if ui.button(lang.export()).on_hover_text(lang.export_hint()).clicked() {
            export = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let save = primary(ui, lang.save()).min_size(vec2(96.0, 0.0));
            if ui.add_enabled(dirty, save).on_hover_text(shortcut_label("S")).clicked() {
                app.save(ui.ctx());
            }
            if ui.add_enabled(dirty, egui::Button::new(lang.discard())).clicked() {
                app.revert();
            }
        });
    });
    if export {
        pick_export(app);
    }
}

pub(super) fn file_row(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    let dirty = app.dirty();
    let mut new_track = None;
    let mut enc_changed = false;
    ui.horizontal(|ui| {
        let Some(l) = app.loaded.as_ref() else { return };
        ui.strong(l.path.file_name().and_then(|s| s.to_str()).unwrap_or("?"));
        ui.separator();
        let label = l.tracks.iter().find(|t| t.0 == l.track).map(|t| t.1.clone()).unwrap_or_default();
        ui.add_enabled_ui(!dirty, |ui| {
            let track_list = egui::ComboBox::from_id_salt("track")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (n, track_name) in &l.tracks {
                        if ui.selectable_label(*n == l.track, track_name).clicked() && *n != l.track {
                            new_track = Some(*n);
                        }
                    }
                })
                .response
                .on_disabled_hover_text(lang.locked());
            name(&track_list, egui::Role::ComboBox, lang.track());
            let encoding_label = ui.label(lang.encoding());
            egui::ComboBox::from_id_salt("enc")
                .selected_text(app.enc_name.clone())
                .show_ui(ui, |ui| {
                    for enc in subs::ENCODINGS {
                        if ui.selectable_value(&mut app.enc_name, enc.to_string(), *enc).changed() {
                            enc_changed = true;
                        }
                    }
                })
                .response
                .on_disabled_hover_text(lang.locked())
                .labelled_by(encoding_label.id);
        });
        if dirty {
            ui.weak(lang.locked());
        }
        if let Some(h) = app.hint {
            let text = fill(lang.try_encoding(), &[("enc", &app.enc_name), ("hint", &h)]);
            if ui.button(text).clicked() && !dirty {
                app.enc_name = h.to_string();
                enc_changed = true;
            }
        }
    });
    if let Some(t) = new_track {
        app.show_track(t);
    }
    if enc_changed {
        let name = app.enc_name.clone();
        app.set_encoding(&name);
    }
}

pub(super) fn search_bar(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    let (hits, lines) = app.match_counts();
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let field = egui::TextEdit::singleline(&mut app.search.query)
            .id(egui::Id::unique(FIND_ID))
            .hint_text(lang.find())
            .desired_width(160.0);
        let response = ui.add(field);
        name(&response, egui::Role::TextInput, lang.find());
        if std::mem::take(&mut app.search.focus) {
            response.request_focus();
        }
        changed |= response.changed();
        changed |= ui.checkbox(&mut app.search.case_sensitive, lang.match_case()).changed();
        changed |= ui.checkbox(&mut app.search.filter, lang.only_matching()).changed();
        ui.separator();
        let field = egui::TextEdit::singleline(&mut app.search.replacement)
            .id(egui::Id::unique(REPLACE_ID))
            .hint_text(lang.replace_with())
            .desired_width(160.0);
        name(&ui.add(field), egui::Role::TextInput, lang.replace_with());
        if ui.add_enabled(hits > 0, egui::Button::new(lang.replace_all())).clicked() {
            app.replace_all();
        }
        if ui.button(lang.close()).on_hover_text("Esc").clicked() {
            app.close_search();
        }
        // Last: it appears while typing and must not push anything.
        if !app.search.query.is_empty() {
            ui.weak(fill(lang.matches(), &[("hits", &hits), ("lines", &lines)]));
        }
    });
    if changed {
        app.refresh_filter();
    }
}
