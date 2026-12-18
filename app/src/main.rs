//! Minimal drag & drop GUI: drop a .mkv file, view/edit its text subtitles in place.

mod app;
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
use std::{path::Path, sync::Arc};

fn main() -> eframe::Result {
    let mut options = eframe::NativeOptions {
        // Fills the screen at launch; the inner size is what "restore" goes back to.
        viewport: egui::ViewportBuilder::default().with_inner_size([1080.0, 700.0]).with_min_inner_size(ui::MIN_WINDOW)
            .with_maximized(true)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    keep_quit_shortcut_in_app(&mut options);
    eframe::run_native(
        "MKV Subtitle Editor",
        options,
        Box::new(|cc| {
            install_fallback_fonts(&cc.egui_ctx);
            ui::apply_style(&cc.egui_ctx);
            let mut app = App::default();
            app.load_preferences(settings::language_file());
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

/// egui's built-in fonts lack CJK glyphs; add a system font as fallback when available.
fn install_fallback_fonts(ctx: &egui::Context) {
    let candidates = [
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        "C:\\Windows\\Fonts\\msgothic.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    ];
    for p in candidates {
        if let Ok(bytes) = std::fs::read(p) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert("fallback".into(), Arc::new(egui::FontData::from_owned(bytes)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push("fallback".into());
            }
            ctx.set_fonts(fonts);
            return;
        }
    }
}
