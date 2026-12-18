//! Modal windows: saving, confirmations.

use super::*;
use crate::{
    app::{App, Dialog, Loaded},
    i18n::fill,
};
use eframe::egui::{self, Align, Key, Layout};

pub(super) fn escape(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(Key::Escape))
}

pub(super) fn progress_dialog(app: &App, ctx: &egui::Context) {
    egui::Modal::new(egui::Id::unique("saving")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.heading(app.lang.writing());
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
        ui.weak(app.lang.writing_note());
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

/// Dialog functions are called with `app.dialog` taken out; they put it back to stay open.
pub(super) fn rewrite_dialog(app: &mut App, ctx: &egui::Context, effect: String) {
    let lang = app.lang;
    let mut decision = None;
    egui::Modal::new(egui::Id::unique("confirm_rewrite")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(lang.rewrite_title());
        ui.add_space(8.0);
        ui.label(&effect);
        ui.weak(lang.rewrite_note());
        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let confirm = primary(ui, lang.rewrite_and_save());
            if ui.add(confirm).clicked() {
                decision = Some(true);
            }
            if ui.button(lang.cancel()).clicked() {
                decision = Some(false);
            }
        });
    });
    if escape(ctx) {
        decision = Some(false);
    }
    match decision {
        Some(true) => app.confirm_rewrite(ctx),
        Some(false) => app.cancel_rewrite(),
        None => app.dialog = Some(Dialog::ConfirmRewrite(effect)),
    }
}

pub(super) fn quit_dialog(app: &mut App, ctx: &egui::Context) {
    let lang = app.lang;
    let (edited, added, deleted) = app.loaded.as_ref().map_or((0, 0, 0), Loaded::counts);
    let mut open = true;
    egui::Modal::new(egui::Id::unique("confirm_quit")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(lang.quit_title());
        ui.add_space(8.0);
        ui.label(fill(lang.quit_body(), &[("what", &lang.changes(edited, added, deleted))]));
        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let save = primary(ui, lang.save_and_quit());
            if ui.add(save).clicked() {
                open = false;
                app.save_and_quit(ctx);
            }
            if ui.button(lang.cancel()).clicked() {
                open = false;
            }
            if ui.button(lang.quit_anyway()).clicked() {
                open = false;
                app.quit_without_saving(ctx);
            }
        });
    });
    if open && !escape(ctx) {
        app.dialog = Some(Dialog::ConfirmQuit);
    }
}
