//! Widgets: toolbar, search bar, line list, status bar and dialogs.

mod commands;
mod dialogs;
mod list;
mod panels;
mod style;

use crate::app::{App, Dialog};
use commands::*;
use dialogs::*;
use eframe::egui::{self, vec2, Frame, Margin, RichText, Shape, Stroke};
use list::*;
use panels::*;
pub use style::apply_style;
use style::*;

/// The smallest window in which the toolbar holds on one line, in every language.
pub const MIN_WINDOW: [f32; 2] = [1150.0, 560.0];
const ROW_H: f32 = 52.0;
const HEADER_H: f32 = 22.0;
const CHECK_W: f32 = 28.0;
const NUMBER_W: f32 = 40.0;
const TIME_W: f32 = 104.0;
const STATUS_W: f32 = 140.0;
const ACTIONS_W: f32 = 68.0;
const FIND_ID: &str = "find_field";
const REPLACE_ID: &str = "replace_field";

// ---------------------------------------------------------------------- look

// ---------------------------------------------------------------------- commands

// ---------------------------------------------------------------------- window

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    app.poll_save(&ctx);
    app.handle_close_request(&ctx);
    shortcuts(app, &ctx);
    if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).next()) {
        app.request_open(&path);
    }
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
    let busy = app.saving();

    if app.loaded.is_some() {
        let frame = Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(12, 8));
        egui::Panel::top("top").frame(frame).show(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                toolbar(app, ui);
                file_row(app, ui);
                if app.search.open {
                    ui.separator();
                    search_bar(app, ui);
                }
            });
        });
    }
    let frame = Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(12, 6));
    egui::Panel::bottom("status").frame(frame).show(ui, |ui| status_bar(app, ui));
    let frame = Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(12, 6));
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        if app.loaded.is_none() {
            empty_window(app, ui, hovering);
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
            Some(Dialog::ConfirmRewrite(effect)) => rewrite_dialog(app, &ctx, effect),
            Some(Dialog::ConfirmQuit) => quit_dialog(app, &ctx),
            None => {}
        }
    }
}

fn empty_window(app: &mut App, ui: &mut egui::Ui, hovering: bool) {
    let lang = app.lang;
    let c = colors(ui);
    let area = ui.available_rect_before_wrap().shrink(32.0);
    // A dashed outline says "drop here"; it lights up while a file is over the window.
    let outline = if hovering { c.accent } else { ui.visuals().weak_text_color() };
    if hovering {
        ui.painter().rect_filled(area, 12.0, c.accent.gamma_multiply(0.08));
    }
    let corners = [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom(), area.left_top()];
    ui.painter().extend(Shape::dashed_line(&corners, Stroke::new(1.5, outline), 8.0, 6.0));
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.5 - 120.0).max(40.0));
        ui.label(RichText::new(lang.empty_title()).size(28.0).strong());
        ui.label(RichText::new(lang.empty_hint()).size(16.0));
        ui.add_space(16.0);
        let button = primary(ui, lang.open_file()).min_size(vec2(180.0, 40.0));
        if ui.add(button).on_hover_text(shortcut_label("O")).clicked() {
            pick_file(app);
        }
        ui.add_space(12.0);
        ui.weak(lang.empty_note());
    });
}

// ---------------------------------------------------------------------- top panel

// ---------------------------------------------------------------------- list

// ---------------------------------------------------------------------- dialogs
