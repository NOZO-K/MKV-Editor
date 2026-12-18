//! Colors, sizes and the widgets shared by every part of the window.

use super::*;
use eframe::egui::{self, vec2, Align, Color32, CornerRadius, Layout, RichText, Stroke, TextStyle};

/// State colours, readable on the light and on the dark background (WCAG AA). They always come
/// with a symbol and a word: colour is never the only cue.
pub(super) struct Palette {
    pub(super) accent: Color32,
    pub(super) on_accent: Color32,
    pub(super) added: Color32,
    pub(super) warning: Color32,
    pub(super) danger: Color32,
}

pub(super) fn colors(ui: &egui::Ui) -> Palette {
    let rgb = Color32::from_rgb;
    if ui.visuals().dark_mode {
        Palette {
            accent: rgb(110, 168, 254),
            on_accent: rgb(11, 27, 51),
            added: rgb(111, 208, 140),
            warning: rgb(240, 180, 90),
            danger: rgb(255, 138, 128),
        }
    } else {
        Palette {
            accent: rgb(27, 95, 201),
            on_accent: Color32::WHITE,
            added: rgb(30, 115, 58),
            warning: rgb(138, 86, 0),
            danger: rgb(179, 38, 30),
        }
    }
}

/// Larger targets and text than egui's defaults, rounded corners. Follows the system theme.
pub fn apply_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 4.0);
        style.spacing.interact_size.y = 28.0;
        for (name, size) in [
            (TextStyle::Body, 14.0),
            (TextStyle::Button, 14.0),
            (TextStyle::Monospace, 13.0),
            (TextStyle::Heading, 20.0),
        ] {
            if let Some(font) = style.text_styles.get_mut(&name) {
                font.size = size;
            }
        }
        let widgets = &mut style.visuals.widgets;
        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.corner_radius = CornerRadius::same(4);
        }
        // An outline, so that an unticked box and a button stay visible on a light background.
        widgets.inactive.bg_stroke = Stroke::new(1.0, widgets.noninteractive.fg_stroke.color.gamma_multiply(0.4));
    });
}

/// The one highlighted button of a screen.
pub(super) fn primary(ui: &egui::Ui, label: &str) -> egui::Button<'static> {
    let c = colors(ui);
    egui::Button::new(RichText::new(label).strong().color(c.on_accent)).fill(c.accent)
}

/// Gives a widget without visible text a name (screen readers, UI tests).
pub(super) fn name(response: &egui::Response, kind: egui::Role, label: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(kind, true, label));
}

pub(super) fn icon_button(ui: &mut egui::Ui, icon: &str, label: &str) -> bool {
    let response = ui.add(egui::Button::new(icon).frame_when_inactive(false)).on_hover_text(label);
    name(&response, egui::Role::Button, label);
    response.clicked()
}

/// A table cell of fixed width, so that the columns line up whatever they hold.
pub(super) fn cell<R>(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    layout: Layout,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(vec2(width, height), layout, |ui| {
        ui.set_min_size(vec2(width, height));
        ui.set_max_width(width);
        add(ui)
    })
    .inner
}

pub(super) fn centered() -> Layout {
    Layout::left_to_right(Align::Center)
}

/// What is left for the text column.
pub(super) fn text_width(ui: &egui::Ui) -> f32 {
    let fixed = CHECK_W + NUMBER_W + TIME_W + STATUS_W + ACTIONS_W + 5.0 * ui.spacing().item_spacing.x;
    (ui.available_width() - fixed - 12.0).max(200.0)
}
