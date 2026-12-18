//! Widgets: toolbar, search bar, line list and dialogs.

use crate::{
    app::{AddForm, App, Dialog, Note, Tone},
    history::Change,
};
use eframe::egui::{self, Color32, Key, Modifiers};

const RED: Color32 = Color32::from_rgb(220, 70, 60);
const GREEN: Color32 = Color32::from_rgb(70, 160, 90);
const ORANGE: Color32 = Color32::from_rgb(230, 150, 40);
const ROW_H: f32 = 46.0;
const ALLOW_REWRITE: &str = "Allow shifting the end of the file";
const FIND_ID: &str = "find_field";
const REPLACE_ID: &str = "replace_field";

/// Gives a widget without visible text a name (screen readers, UI tests).
fn name(response: &egui::Response, kind: egui::WidgetType, label: String) {
    response.widget_info(|| egui::WidgetInfo::labeled(kind, true, label.clone()));
}

fn pick_file(app: &mut App) {
    if app.dirty() {
        return app.error("There are unsaved changes: save or revert them before opening another file.");
    }
    if let Some(path) = rfd::FileDialog::new().add_filter("Matroska", &["mkv"]).pick_file() {
        app.request_open(&path);
    }
}

fn pick_export(app: &mut App) {
    let Some((name, extension)) = app.export_name() else { return };
    let mut dialog = rfd::FileDialog::new().add_filter("Subtitles", &[extension]).set_file_name(name);
    if let Some(folder) = app.loaded.as_ref().and_then(|l| l.path.parent()) {
        dialog = dialog.set_directory(folder);
    }
    if let Some(path) = dialog.save_file() {
        app.export_to(&path);
    }
}

/// Label of a shortcut using the platform's command key: "⌘S" on macOS, "Ctrl+S" on Linux/Windows.
fn shortcut_label(key: &str) -> String {
    let command = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
    format!("{command}{key}")
}

/// Keyboard shortcuts (`COMMAND` is ⌘ on macOS, Ctrl elsewhere).
fn shortcuts(app: &mut App, ctx: &egui::Context) {
    // The search fields keep their own text undo.
    let in_search_field = ctx
        .memory(|m| m.focused())
        .is_some_and(|id| id == egui::Id::new(FIND_ID) || id == egui::Id::new(REPLACE_ID));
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
    if app.search.open && pressed(Modifiers::NONE, Key::Escape) {
        app.close_search();
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    app.poll_save(&ctx);
    app.handle_close_request(&ctx);
    shortcuts(app, &ctx);
    if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) {
        app.request_open(&path);
    }
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
    let busy = app.saving();

    egui::Panel::top("top").show(ui, |ui| {
        ui.add_enabled_ui(!busy, |ui| {
            toolbar(app, ui);
            if app.search.open && app.loaded.is_some() {
                ui.separator();
                search_bar(app, ui);
            }
        });
    });
    egui::Panel::bottom("status").show(ui, |ui| {
        // Room for the preview and the status together: the list does not jump when one appears.
        ui.set_min_height(2.0 * ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y);
        let preview = app.preview();
        if let Some(note) = &preview {
            note_label(ui, note);
        }
        match &app.status {
            Some((true, m)) => {
                ui.colored_label(RED, m);
            }
            Some((false, m)) => {
                ui.colored_label(GREEN, m);
            }
            None if preview.is_none() => {
                ui.weak("Changes are written directly into the file, without rebuilding the container.");
            }
            None => {}
        }
    });
    egui::CentralPanel::default().show(ui, |ui| {
        if app.loaded.is_none() {
            let color = if hovering { Color32::from_rgb(90, 160, 240) } else { ui.visuals().weak_text_color() };
            ui.centered_and_justified(|ui| {
                ui.label(egui::RichText::new(format!("Drop a .mkv file here (or {})", shortcut_label("O"))).size(26.0).color(color));
            });
        } else {
            ui.add_enabled_ui(!busy, |ui| {
                list_header(app, ui);
                ui.separator();
                cue_list(app, ui);
            });
        }
    });

    if app.saving() {
        progress_dialog(app, &ctx);
    } else {
        match app.dialog.take() {
            Some(Dialog::ConfirmDelete) => delete_dialog(app, &ctx),
            Some(Dialog::AddLine(form)) => add_dialog(app, &ctx, form),
            Some(Dialog::ConfirmQuit) => quit_dialog(app, &ctx),
            None => {}
        }
    }
}

fn note_label(ui: &mut egui::Ui, note: &Note) {
    let color = match note.tone {
        Tone::Good => GREEN,
        Tone::Warning => ORANGE,
        Tone::Error => RED,
    };
    ui.colored_label(color, &note.text);
}

/// Two rows: the actions first, so that nothing that appears or changes size can move them, then
/// the open file with its track, encoding and hints.
fn toolbar(app: &mut App, ui: &mut egui::Ui) {
    let dirty = app.dirty();
    let n_selected = app.selected_count();
    let mut export = false;
    ui.horizontal_wrapped(|ui| {
        if ui.button("📂 Open…").on_hover_text(shortcut_label("O")).clicked() {
            pick_file(app);
        }
        let Some(l) = app.loaded.as_ref() else {
            ui.label("No file open");
            return;
        };
        let (can_undo, can_redo) = (l.history.can_undo(), l.history.can_redo());
        ui.separator();
        if ui.add_enabled(can_undo, egui::Button::new("↶ Undo")).on_hover_text(shortcut_label("Z")).clicked() {
            app.undo();
        }
        let redo_keys = format!("{} or {}", shortcut_label("Shift+Z"), shortcut_label("Y"));
        if ui.add_enabled(can_redo, egui::Button::new("↷ Redo")).on_hover_text(redo_keys).clicked() {
            app.redo();
        }
        if ui.add_enabled(dirty, egui::Button::new("Revert changes")).clicked() {
            app.revert();
        }
        if ui.add_enabled(dirty, egui::Button::new("💾 Save")).on_hover_text(shortcut_label("S")).clicked() {
            app.save(ui.ctx());
        }
        ui.separator();
        // A minimum width: the count must not push the following buttons.
        let delete = egui::Button::new(format!("🗑 Delete ({n_selected})")).min_size(egui::vec2(130.0, 0.0));
        if ui.add_enabled(n_selected > 0, delete).clicked() {
            app.dialog = Some(Dialog::ConfirmDelete);
        }
        if ui.button("➕ Add line").clicked() {
            app.dialog = Some(Dialog::AddLine(app.new_add_form()));
        }
        if ui.button("🔍 Search").on_hover_text(shortcut_label("F")).clicked() {
            app.open_search();
        }
        if ui.button("📤 Export…").on_hover_text("Save this track as a subtitle file (UTF-8)").clicked() {
            export = true;
        }
        ui.separator();
        ui.checkbox(&mut app.allow_rewrite, ALLOW_REWRITE)
            .on_hover_text("A text longer than the available room stays where it is in the file: everything after it is shifted\nand sizes / indexes (SeekHead, Cues, CRC) are updated.\nThe file is not remuxed, but its end is rewritten: this can take a while on a large file\n(the amount is shown if the save is refused). A temporary file of that size is created next to it.");
    });
    if export {
        pick_export(app);
    }
    if app.loaded.is_some() {
        file_row(app, ui);
    }
}

fn file_row(app: &mut App, ui: &mut egui::Ui) {
    let dirty = app.dirty();
    let mut new_track = None;
    let mut enc_changed = false;
    ui.horizontal(|ui| {
        let Some(l) = app.loaded.as_ref() else { return };
        ui.strong(l.path.file_name().and_then(|s| s.to_str()).unwrap_or("?"));
        ui.separator();
        let label = l.tracks.iter().find(|t| t.0 == l.track).map(|t| t.1.clone()).unwrap_or_default();
        ui.add_enabled_ui(!dirty, |ui| {
            egui::ComboBox::from_id_salt("track").selected_text(label).show_ui(ui, |ui| {
                for (n, track_name) in &l.tracks {
                    if ui.selectable_label(*n == l.track, track_name).clicked() && *n != l.track {
                        new_track = Some(*n);
                    }
                }
            });
            ui.label("Encoding:");
            egui::ComboBox::from_id_salt("enc").selected_text(app.enc_name.clone()).show_ui(ui, |ui| {
                for enc in subs::ENCODINGS {
                    if ui.selectable_value(&mut app.enc_name, enc.to_string(), *enc).changed() {
                        enc_changed = true;
                    }
                }
            });
        });
        if dirty {
            ui.weak("(track/encoding locked while changes are pending)");
        }
        if let Some(h) = app.hint {
            if ui.button(format!("⚠ invalid bytes in {} — try {h}", app.enc_name)).clicked() && !dirty {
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

fn search_bar(app: &mut App, ui: &mut egui::Ui) {
    let (hits, lines) = app.match_counts();
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let field = egui::TextEdit::singleline(&mut app.search.query).id(egui::Id::new(FIND_ID)).hint_text("Find").desired_width(200.0);
        let response = ui.add(field);
        name(&response, egui::WidgetType::TextEdit, "Find".into());
        if std::mem::take(&mut app.search.focus) {
            response.request_focus();
        }
        changed |= response.changed();
        changed |= ui.checkbox(&mut app.search.case_sensitive, "Match case").changed();
        changed |= ui.checkbox(&mut app.search.filter, "Filter lines").changed();
        ui.separator();
        let field = egui::TextEdit::singleline(&mut app.search.replacement).id(egui::Id::new(REPLACE_ID)).hint_text("Replace with").desired_width(200.0);
        name(&ui.add(field), egui::WidgetType::TextEdit, "Replace with".into());
        if ui.add_enabled(hits > 0, egui::Button::new("Replace all")).clicked() {
            app.replace_all();
        }
        if ui.button("✖ Close").on_hover_text("Esc").clicked() {
            app.close_search();
        }
        if !app.search.query.is_empty() {
            ui.weak(format!("{hits} match(es) in {lines} line(s)"));
        }
    });
    if changed {
        app.refresh_filter();
    }
}

/// "Select all" checkbox, acting on the lines currently shown.
fn list_header(app: &mut App, ui: &mut egui::Ui) {
    let Some(l) = app.loaded.as_ref() else { return };
    let (shown, total) = (l.visible.len(), l.cues.len());
    let ticked = l.visible.iter().filter(|&&i| l.selected[i]).count();
    let hidden = app.hidden_selected_count();
    ui.horizontal(|ui| {
        let mut all = shown > 0 && ticked == shown;
        let checkbox = egui::Checkbox::new(&mut all, "Select all").indeterminate(ticked > 0 && ticked < shown);
        if ui.add_enabled(shown > 0, checkbox).clicked() {
            app.select_visible(all);
        }
        ui.weak(if shown == total { format!("{total} line(s)") } else { format!("{shown} of {total} line(s) shown") });
        if hidden > 0 {
            ui.colored_label(ORANGE, format!("{hidden} ticked line(s) hidden by the filter"));
        }
        ui.weak("· Shift+click to tick a range");
    });
}

fn cue_list(app: &mut App, ui: &mut egui::Ui) {
    let enc = subs::encoding_by_name(&app.enc_name);
    let matching: Vec<bool> = app.loaded.as_ref().map_or_else(Vec::new, |l| {
        l.visible.iter().map(|&i| app.is_match(&l.cues[i].text)).collect()
    });
    let scroll_to = app.scroll_to.take();
    let mut clicked = None;
    let mut typed = None;
    let mut shown = 0..0;
    let now = ui.input(|i| i.time);
    let Some(l) = app.loaded.as_mut() else { return };
    let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
    if let Some(row) = scroll_to {
        area = area.vertical_scroll_offset(row.saturating_sub(2) as f32 * (ROW_H + ui.spacing().item_spacing.y));
    }
    area.show_rows(ui, ROW_H, l.visible.len(), |ui, range| {
        shown = range.clone();
        for row in range {
            let i = l.visible[row];
            let cue = &mut l.cues[i];
            ui.horizontal(|ui| {
                ui.set_height(ROW_H);
                let mut ticked = l.selected[i];
                let checkbox = ui.add_sized([24.0, ROW_H], egui::Checkbox::without_text(&mut ticked));
                name(&checkbox, egui::WidgetType::Checkbox, format!("Select line {}", cue.index));
                if checkbox.clicked() {
                    clicked = Some((i, ticked, ui.input(|input| input.modifiers.shift)));
                }
                let number = egui::RichText::new(cue.index.to_string());
                let number = if matching[row] { number.strong().color(ORANGE) } else { number.weak() };
                ui.add_sized([38.0, ROW_H], egui::Label::new(number));
                ui.add_sized([92.0, ROW_H], egui::Label::new(egui::RichText::new(subs::format_time(cue.start_ms)).monospace()));
                let w = (ui.available_width() - 190.0).max(120.0);
                let before = cue.text.clone();
                let edit = egui::TextEdit::multiline(&mut cue.text).id_salt(("cue", i)).desired_rows(2).desired_width(w);
                if ui.add_sized([w, ROW_H], edit).changed() {
                    typed = Some(Change { cue: i, before, after: cue.text.clone() });
                }
                if cue.is_modified() {
                    match subs::encode(&cue.text, enc) {
                        Err(ch) => {
                            ui.colored_label(RED, format!("'{ch}' not available in {}", enc.name()));
                        }
                        Ok(b) => {
                            let len = b.len() + cue.prefix.len();
                            if len <= l.caps[i] {
                                ui.colored_label(GREEN, format!("{len}/{} B · in place", l.caps[i]));
                            } else {
                                ui.colored_label(ORANGE, format!("{len}/{} B · shift required", l.caps[i]));
                            }
                        }
                    }
                } else if cue.had_decode_errors {
                    ui.colored_label(ORANGE, "⚠ invalid bytes");
                } else {
                    ui.weak(format!("{} B max", l.caps[i]));
                }
            });
        }
    });
    if let Some(change) = typed {
        l.history.record(vec![change], Some(now));
    }
    app.shown_rows = shown;
    if let Some((i, value, shift)) = clicked {
        app.clicked_checkbox(i, value, shift);
    }
}

fn escape(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(Key::Escape))
}

fn progress_dialog(app: &App, ctx: &egui::Context) {
    egui::Modal::new(egui::Id::new("saving")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.heading("Writing…");
        ui.add_space(8.0);
        match app.progress() {
            Some(f) => {
                ui.add(egui::ProgressBar::new(f).show_percentage());
            }
            None => {
                ui.spinner();
            }
        }
        ui.add_space(4.0);
        ui.weak("Do not quit the application or open the file in another program.");
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

/// Dialog functions are called with `app.dialog` taken out; they put it back to stay open.
fn delete_dialog(app: &mut App, ctx: &egui::Context) {
    let (n, bytes, hidden, dirty) = (app.selected_count(), app.selected_bytes(), app.hidden_selected_count(), app.dirty());
    let mut decision = None;
    egui::Modal::new(egui::Id::new("confirm_delete")).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.heading("Delete the selected lines?");
        ui.add_space(6.0);
        ui.label(format!("{n} line(s) will be deleted from the file."));
        if hidden > 0 {
            ui.colored_label(ORANGE, format!("Warning: {hidden} of them are hidden by the search filter."));
        }
        ui.label(format!(
            "The freed space (≈ {bytes} bytes) is kept in reserve inside the file: the file size does not change."
        ));
        if dirty {
            ui.label("Pending text changes will be saved at the same time.");
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(format!("🗑 Delete {n} line(s)")).clicked() {
                decision = Some(true);
            }
            if ui.button("Cancel").clicked() {
                decision = Some(false);
            }
        });
    });
    if escape(ctx) {
        decision = Some(false);
    }
    match decision {
        Some(true) => app.delete_selected(ctx),
        Some(false) => {}
        None => app.dialog = Some(Dialog::ConfirmDelete),
    }
}

fn add_dialog(app: &mut App, ctx: &egui::Context, mut form: AddForm) {
    let dirty = app.dirty();
    let preview = app.preview_add(&mut form);
    let mut decision = None;
    egui::Modal::new(egui::Id::new("add_line")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading("Add a line");
        ui.add_space(6.0);
        let start = subs::parse_time(&form.start);
        let end = subs::parse_time(&form.end);
        egui::Grid::new("times").num_columns(2).show(ui, |ui| {
            for (label, value) in [("Start", &mut form.start), ("End", &mut form.end)] {
                let title = ui.label(label);
                ui.add(egui::TextEdit::singleline(value).desired_width(140.0)).labelled_by(title.id);
                ui.end_row();
            }
        });
        let title = ui.label("Text");
        ui.add(egui::TextEdit::multiline(&mut form.text).desired_rows(3).desired_width(f32::INFINITY)).labelled_by(title.id);
        let problem = match (start, end) {
            (Some(a), Some(b)) if b > a => None,
            (Some(_), Some(_)) => Some("The end must be after the start."),
            _ => Some("Expected time format: h:mm:ss.mmm"),
        };
        ui.checkbox(&mut app.allow_rewrite, ALLOW_REWRITE);
        ui.weak("Reserved space is reused when there is enough in the right place. The line is written immediately.");
        if dirty {
            ui.weak("Pending text changes will be saved at the same time.");
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let ready = problem.is_none() && !form.text.trim().is_empty();
            if ui.add_enabled(ready, egui::Button::new("Add")).clicked() {
                decision = Some(true);
            }
            if ui.button("Cancel").clicked() {
                decision = Some(false);
            }
        });
        // Messages come and go while typing: they sit below the buttons, in reserved room, so
        // that neither the buttons nor the centred dialog move.
        ui.vertical(|ui| {
            ui.set_min_height(5.0 * ui.text_style_height(&egui::TextStyle::Body));
            if let Some(p) = problem {
                ui.colored_label(ORANGE, p);
            }
            if let Some(e) = &form.error {
                ui.colored_label(RED, e);
            }
            if let Some(note) = &preview {
                note_label(ui, note);
            }
        });
    });
    if escape(ctx) {
        decision = Some(false);
    }
    match decision {
        Some(true) => {
            form.error = None;
            app.add_line(ctx, form);
        }
        Some(false) => {}
        None => app.dialog = Some(Dialog::AddLine(form)),
    }
}

fn quit_dialog(app: &mut App, ctx: &egui::Context) {
    let mut open = true;
    egui::Modal::new(egui::Id::new("confirm_quit")).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.heading("Quit without saving?");
        ui.add_space(6.0);
        ui.label("Some text changes are not saved.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("💾 Save and quit").clicked() {
                open = false;
                app.save_and_quit(ctx);
            }
            if ui.button("Quit without saving").clicked() {
                open = false;
                app.quit_without_saving(ctx);
            }
            if ui.button("Cancel").clicked() {
                open = false;
            }
        });
    });
    if open && !escape(ctx) {
        app.dialog = Some(Dialog::ConfirmQuit);
    }
}
