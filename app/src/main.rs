//! Minimal drag & drop GUI: drop a .mkv file, view/edit its text subtitles in place.

// No console window behind the application on Windows (kept in debug builds, for messages).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod fonts;
mod history;
mod i18n;
mod search;
mod settings;
mod ui;
#[cfg(test)]
mod ui_tests;
mod worker;

use app::App;
use eframe::egui;
use std::path::Path;

fn main() -> eframe::Result {
    let mut options = eframe::NativeOptions {
        // Fills the screen at launch; the inner size is what "restore" goes back to.
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("MKV Subtitle Editor ", env!("CARGO_PKG_VERSION")))
            .with_inner_size([1080.0, 700.0])
            .with_min_inner_size(ui::MIN_WINDOW)
            .with_maximized(true)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    keep_quit_shortcut_in_app(&mut options);
    eframe::run_native(
        "MKV Subtitle Editor",
        options,
        Box::new(|cc| {
            ui::apply_style(&cc.egui_ctx);
            let mut app = App::default();
            app.use_fonts(fonts::Fonts::load());
            app.load_preferences(settings::language_file());
            app.fonts.install(&cc.egui_ctx, app.lang);
            if let Some(arg) = std::env::args().nth(1) {
                app.request_open(Path::new(&arg)); // convenience: `mkv-editor file.mkv`
            }
            Ok(Box::new(app))
        }),
    )
}

/// winit's default macOS menu makes ⌘Q terminate the process at once, which would skip the
/// "unsaved changes" warning. Without it, ⌘Q reaches the app, which closes the window normally.
#[cfg(target_os = "macos")]
fn keep_quit_shortcut_in_app(options: &mut eframe::NativeOptions) {
    use winit::platform::macos::EventLoopBuilderExtMacOS;
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_default_menu(false);
    }));
}

#[cfg(not(target_os = "macos"))]
fn keep_quit_shortcut_in_app(_options: &mut eframe::NativeOptions) {}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui::show(self, ui);
    }
}
