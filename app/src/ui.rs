//! Widgets: toolbar, search bar, line list, status bar and dialogs.

use crate::{
    app::{App, Dialog, Loaded, Note, Row, Times, Tone},
    history::Change,
    i18n::{fill, Lang},
};
use eframe::egui::{
    self, vec2, Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Modifiers, RichText, Shape, Stroke, TextStyle,
};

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

/// State colours, readable on the light and on the dark background (WCAG AA). They always come
/// with a symbol and a word: colour is never the only cue.
struct Palette {
    accent: Color32,
    on_accent: Color32,
    added: Color32,
    warning: Color32,
    danger: Color32,
}

fn colors(ui: &egui::Ui) -> Palette {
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
fn primary(ui: &egui::Ui, label: &str) -> egui::Button<'static> {
    let c = colors(ui);
    egui::Button::new(RichText::new(label).strong().color(c.on_accent)).fill(c.accent)
}

/// Gives a widget without visible text a name (screen readers, UI tests).
fn name(response: &egui::Response, kind: egui::Role, label: String) {
    response.widget_info(|| egui::WidgetInfo::labeled(kind, true, label.clone()));
}

fn icon_button(ui: &mut egui::Ui, icon: &str, label: String) -> bool {
    let response = ui.add(egui::Button::new(icon).frame_when_inactive(false)).on_hover_text(&label);
    name(&response, egui::Role::Button, label);
    response.clicked()
}

/// A table cell of fixed width, so that the columns line up whatever they hold.
fn cell<R>(ui: &mut egui::Ui, width: f32, height: f32, layout: Layout, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(width, height), layout, |ui| {
        ui.set_min_size(vec2(width, height));
        ui.set_max_width(width);
        add(ui)
    })
    .inner
}

fn centered() -> Layout {
    Layout::left_to_right(Align::Center)
}

/// What is left for the text column.
fn text_width(ui: &egui::Ui) -> f32 {
    let fixed = CHECK_W + NUMBER_W + TIME_W + STATUS_W + ACTIONS_W + 5.0 * ui.spacing().item_spacing.x;
    (ui.available_width() - fixed - 12.0).max(200.0)
}

// ---------------------------------------------------------------------- commands

fn pick_file(app: &mut App) {
    if app.dirty() {
        return app.error(app.lang.unsaved_open());
    }
    if let Some(path) = rfd::FileDialog::new().add_filter("Matroska", &["mkv"]).pick_file() {
        app.request_open(&path);
    }
}

fn pick_export(app: &mut App) {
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
fn shortcut_label(key: &str) -> String {
    let command = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
    format!("{command}{key}")
}

/// Keyboard shortcuts (`COMMAND` is ⌘ on macOS, Ctrl elsewhere).
fn shortcuts(app: &mut App, ctx: &egui::Context) {
    // The search fields keep their own text undo.
    let in_search_field = ctx
        .memory(|m| m.focused())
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

fn status_bar(app: &mut App, ui: &mut egui::Ui) {
    // Room for the preview and the status together: the list does not jump when one appears.
    ui.set_min_height(2.0 * ui.text_style_height(&TextStyle::Body) + ui.spacing().item_spacing.y);
    ui.set_min_width(ui.available_width());
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        ui.add_enabled_ui(!app.saving() && app.dialog.is_none(), |ui| language_selector(app, ui));
        ui.with_layout(Layout::top_down(Align::Min), |ui| messages(app, ui));
    });
}

/// Languages are listed under their own name, so that anyone can find theirs.
fn language_selector(app: &mut App, ui: &mut egui::Ui) {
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

fn messages(app: &mut App, ui: &mut egui::Ui) {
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

fn note_label(ui: &mut egui::Ui, note: &Note) {
    let c = colors(ui);
    let (color, symbol) = match note.tone {
        Tone::Good => (c.accent, "•"),
        Tone::Info => (ui.visuals().text_color(), "•"),
        Tone::Warning => (c.warning, "⚠"),
        Tone::Error => (c.danger, "⚠"),
    };
    ui.colored_label(color, format!("{symbol} {}", note.text));
}

// ---------------------------------------------------------------------- top panel

/// The actions, on a row of their own so that nothing that changes can move them. The buttons
/// about saving stay at the right end.
fn toolbar(app: &mut App, ui: &mut egui::Ui) {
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

fn file_row(app: &mut App, ui: &mut egui::Ui) {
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
            name(&track_list, egui::Role::ComboBox, lang.track().into());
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

fn search_bar(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    let (hits, lines) = app.match_counts();
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let field = egui::TextEdit::singleline(&mut app.search.query)
            .id(egui::Id::unique(FIND_ID))
            .hint_text(lang.find())
            .desired_width(160.0);
        let response = ui.add(field);
        name(&response, egui::Role::TextInput, lang.find().into());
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
        name(&ui.add(field), egui::Role::TextInput, lang.replace_with().into());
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

// ---------------------------------------------------------------------- list

/// Counts and column titles; the checkbox acts on the lines currently shown.
fn list_header(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    let Some(l) = app.loaded.as_ref() else { return };
    let shown = l.visible.iter().filter(|r| matches!(r, Row::Cue(_))).count();
    let total = l.cues.len();
    let ticked = l.visible.iter().filter(|r| matches!(r, Row::Cue(i) if l.selected[*i])).count();
    let hidden = app.hidden_selected_count();
    ui.horizontal(|ui| {
        ui.weak(if shown == total {
            fill(lang.line_count(), &[("n", &total)])
        } else {
            fill(lang.shown_of(), &[("shown", &shown), ("total", &total)])
        });
        ui.weak(format!("· {}", lang.shift_hint()));
        if hidden > 0 {
            ui.colored_label(colors(ui).warning, fill(lang.hidden_ticked(), &[("n", &hidden)]));
        }
    });
    let width = text_width(ui);
    let mut select = None;
    ui.horizontal(|ui| {
        cell(ui, CHECK_W, HEADER_H, centered(), |ui| {
            let mut all = shown > 0 && ticked == shown;
            let checkbox = egui::Checkbox::without_text(&mut all).indeterminate(ticked > 0 && ticked < shown);
            let response = ui.add_enabled(shown > 0, checkbox);
            name(&response, egui::Role::CheckBox, lang.select_all().into());
            if response.clicked() {
                select = Some(all);
            }
        });
        let titles =
            [("#", NUMBER_W), (lang.col_time(), TIME_W), (lang.col_text(), width), (lang.col_status(), STATUS_W)];
        for (title, width) in titles {
            cell(ui, width, HEADER_H, centered(), |ui| ui.strong(title));
        }
    });
    if let Some(value) = select {
        app.select_visible(value);
    }
}

/// Something asked from a row, carried out once the list is drawn.
enum Action {
    Tick(usize, bool, bool),
    ToggleDelete(Row),
    Add(Row),
}

/// What every row needs.
struct RowContext {
    lang: Lang,
    encoding: &'static subs::Encoding,
    text_width: f32,
    focus: Option<Row>,
    current: Option<Row>,
    typed: Option<Change>,
    actions: Vec<Action>,
}

/// How a row is marked: status word, its colour and an explanation.
type Status = Option<(String, Color32, Option<String>)>;

fn cue_list(app: &mut App, ui: &mut egui::Ui) {
    let matching: Vec<bool> = app.loaded.as_ref().map_or_else(Vec::new, |l| {
        l.visible
            .iter()
            .map(|&row| match row {
                Row::Cue(i) => app.is_match(&l.cues[i].text),
                Row::New(id) => l.drafts.iter().any(|d| d.id == id && app.is_match(&d.text)),
            })
            .collect()
    });
    let mut cx = RowContext {
        lang: app.lang,
        encoding: subs::encoding_by_name(&app.enc_name),
        text_width: 0.0,
        focus: app.focus,
        current: None,
        typed: None,
        actions: Vec::new(),
    };
    let scroll_to = app.scroll_to.take();
    let mut shown = 0..0;
    let now = ui.input(|i| i.time);
    let Some(l) = app.loaded.as_mut() else { return };
    let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
    if let Some(row) = scroll_to {
        area = area.vertical_scroll_offset(row.saturating_sub(2) as f32 * (ROW_H + ui.spacing().item_spacing.y));
    }
    area.show_rows(ui, ROW_H, l.visible.len(), |ui, range| {
        shown = range.clone();
        cx.text_width = text_width(ui);
        for position in range {
            let row = l.visible[position];
            // Reserved first so that the row's background is painted under its widgets.
            let background = ui.painter().add(Shape::Noop);
            let mut mark = None;
            let drawn = ui.horizontal(|ui| {
                ui.set_height(ROW_H);
                mark = match row {
                    Row::Cue(i) => cue_row(ui, &mut cx, l, i, matching[position]),
                    Row::New(id) => draft_row(ui, &mut cx, l, id),
                };
            });
            let rect = drawn.response.rect.expand2(vec2(4.0, 2.0));
            let fill = match mark {
                Some(color) => color.gamma_multiply(0.09),
                None if position % 2 == 1 => ui.visuals().faint_bg_color,
                None => Color32::TRANSPARENT,
            };
            ui.painter().set(background, Shape::rect_filled(rect, 6.0, fill));
            if let Some(color) = mark {
                let bar = egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height()));
                ui.painter().rect_filled(bar, 1.0, color);
            }
        }
    });
    app.shown_rows = shown;
    app.current = cx.current.or(app.current);
    app.focus = cx.focus;
    if let Some(change) = cx.typed {
        l.history.record(vec![change], Some(now));
        app.status = None;
    }
    for action in cx.actions {
        match action {
            Action::Tick(i, value, shift) => app.clicked_checkbox(i, value, shift),
            Action::ToggleDelete(row) => app.toggle_delete(row),
            Action::Add(row) => app.add_line(Some(row)),
        }
    }
}

/// The text field of a row; takes the keyboard focus when asked to.
fn text_field(ui: &mut egui::Ui, cx: &mut RowContext, row: Row, edit: egui::TextEdit) -> egui::Response {
    let response = ui.add_sized([cx.text_width, ROW_H - 8.0], edit);
    if cx.focus == Some(row) {
        response.request_focus();
        cx.focus = None;
    }
    if response.has_focus() {
        cx.current = Some(row);
    }
    response
}

fn status_cell(ui: &mut egui::Ui, status: Status) {
    cell(ui, STATUS_W, ROW_H, centered(), |ui| {
        if let Some((text, color, tip)) = status {
            let label = ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
            if let Some(tip) = tip {
                label.on_hover_text(tip);
            }
        }
    });
}

/// The cell holding the buttons of a row.
fn actions_cell(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    cell(ui, ACTIONS_W, ROW_H, centered(), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.spacing_mut().button_padding.x = 6.0;
        add(ui);
    });
}

fn cue_row(ui: &mut egui::Ui, cx: &mut RowContext, l: &mut Loaded, i: usize, matching: bool) -> Option<Color32> {
    let lang = cx.lang;
    let c = colors(ui);
    let (deleted, cap, mut ticked) = (l.deleted[i], l.caps[i], l.selected[i]);
    let cue = &mut l.cues[i];
    let index = cue.index;
    let line = |template: &str| fill(template, &[("n", &index)]);

    cell(ui, CHECK_W, ROW_H, centered(), |ui| {
        let response = ui.add_enabled(!deleted, egui::Checkbox::without_text(&mut ticked));
        name(&response, egui::Role::CheckBox, line(lang.select_line()));
        if response.clicked() {
            cx.actions.push(Action::Tick(i, ticked, ui.input(|input| input.modifiers.shift)));
        }
    });
    cell(ui, NUMBER_W, ROW_H, centered(), |ui| {
        let number = RichText::new(index.to_string());
        ui.label(if matching { number.strong().color(c.warning) } else { number });
    });
    let original = Times::of(cue);
    let mut times = l.times[i].clone().unwrap_or_else(|| original.clone());
    let valid = times.parse(cue).is_some();
    if deleted {
        cell(ui, TIME_W, ROW_H, centered(), |ui| {
            let label = ui.label(RichText::new(&original.start).monospace().weak().strikethrough());
            if !original.end.is_empty() {
                label.on_hover_text(format!("{} – {}", original.start, original.end));
            }
        });
    } else {
        let labels = [line(lang.start_line()), line(lang.end_line())];
        time_fields(ui, ("times", i), &mut times, valid, labels);
        let after = (times != original).then_some(times);
        if after != l.times[i] {
            cx.typed = Some(Change::Times { cue: i, before: l.times[i].clone(), after: after.clone() });
            l.times[i] = after;
        }
    }
    cell(ui, cx.text_width, ROW_H, centered(), |ui| {
        if deleted {
            let text = RichText::new(cue.text.replace('\n', " ")).strikethrough().weak();
            ui.add(egui::Label::new(text).truncate());
            return;
        }
        let before = cue.text.clone();
        let edit =
            egui::TextEdit::multiline(&mut cue.text).id_salt(("cue", i)).desired_rows(2).desired_width(cx.text_width);
        let response = text_field(ui, cx, Row::Cue(i), edit);
        name(&response, egui::Role::TextInput, line(lang.text_line()));
        if response.changed() {
            cx.typed = Some(Change::Text { cue: i, before, after: cue.text.clone() });
        }
    });

    let status: Status = if deleted {
        Some((lang.status_deleted().into(), c.danger, None))
    } else if !valid {
        Some((lang.status_times().into(), c.danger, Some(lang.tip_times().into())))
    } else if cue.is_modified() {
        Some(match subs::encode(&cue.text, cx.encoding) {
            Err(ch) => {
                let text = fill(lang.status_not_in(), &[("ch", &ch), ("enc", &cx.encoding.name())]);
                (text, c.danger, None)
            }
            Ok(bytes) => {
                let len = bytes.len() + cue.prefix.len();
                let values: [(&str, &dyn std::fmt::Display); 2] = [("len", &len), ("cap", &cap)];
                if len <= cap {
                    (lang.status_edited().into(), c.accent, Some(fill(lang.tip_in_place(), &values)))
                } else {
                    (lang.status_longer().into(), c.warning, Some(fill(lang.tip_longer(), &values)))
                }
            }
        })
    } else if l.times[i].is_some() {
        Some((lang.status_edited().into(), c.accent, None))
    } else if cue.had_decode_errors {
        Some((lang.status_bad_bytes().into(), c.warning, Some(lang.tip_bad_bytes().into())))
    } else {
        None
    };
    let mark = status.as_ref().map(|s| s.1);
    status_cell(ui, status);

    actions_cell(ui, |ui| {
        if deleted {
            if icon_button(ui, "↺", line(lang.restore_line())) {
                cx.actions.push(Action::ToggleDelete(Row::Cue(i)));
            }
        } else {
            if icon_button(ui, "➕", line(lang.add_after())) {
                cx.actions.push(Action::Add(Row::Cue(i)));
            }
            if icon_button(ui, "🗑", line(lang.delete_line())) {
                cx.actions.push(Action::ToggleDelete(Row::Cue(i)));
            }
        }
    });
    mark
}

/// The start and end of a line, one above the other.
fn time_fields(
    ui: &mut egui::Ui,
    salt: impl egui::AsIdSalt + Copy,
    times: &mut Times,
    valid: bool,
    labels: [String; 2],
) {
    let danger = colors(ui).danger;
    cell(ui, TIME_W, ROW_H, Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().interact_size.y = 22.0;
        ui.spacing_mut().item_spacing.y = 4.0;
        for (n, (value, label)) in [&mut times.start, &mut times.end].into_iter().zip(labels).enumerate() {
            let mut field = egui::TextEdit::singleline(value)
                .id_salt((salt, n))
                .font(TextStyle::Monospace)
                .desired_width(TIME_W - 10.0);
            if !valid {
                field = field.text_color(danger);
            }
            name(&ui.add(field), egui::Role::TextInput, label);
        }
    });
}

/// A new line: its times are typed too.
fn draft_row(ui: &mut egui::Ui, cx: &mut RowContext, l: &mut Loaded, id: u64) -> Option<Color32> {
    let lang = cx.lang;
    let c = colors(ui);
    let row = Row::New(id);
    let draft = l.drafts.iter_mut().find(|d| d.id == id)?;
    let before = draft.clone();
    let valid = draft.times().is_some();

    cell(ui, CHECK_W, ROW_H, centered(), |_| {});
    cell(ui, NUMBER_W, ROW_H, centered(), |ui| ui.label(RichText::new("+").strong().color(c.added)));
    let mut times = Times { start: draft.start.clone(), end: draft.end.clone() };
    time_fields(ui, ("new times", id), &mut times, valid, [lang.start_new().into(), lang.end_new().into()]);
    (draft.start, draft.end) = (times.start, times.end);
    cell(ui, cx.text_width, ROW_H, centered(), |ui| {
        let edit = egui::TextEdit::multiline(&mut draft.text)
            .id_salt(("new", id))
            .hint_text(lang.text_hint())
            .desired_rows(2)
            .desired_width(cx.text_width);
        let response = text_field(ui, cx, row, edit);
        name(&response, egui::Role::TextInput, lang.text_new().into());
    });
    let status: Status = Some(if draft.times().is_some() {
        (lang.status_new().into(), c.added, None)
    } else {
        (lang.status_times().into(), c.danger, Some(lang.tip_times().into()))
    });
    let mark = status.as_ref().map(|s| s.1);
    status_cell(ui, status);
    if *draft != before {
        cx.typed = Some(Change::Draft { before: Some(before), after: Some(draft.clone()) });
    }
    actions_cell(ui, |ui| {
        if icon_button(ui, "➕", lang.add_after_new().into()) {
            cx.actions.push(Action::Add(row));
        }
        if icon_button(ui, "🗑", lang.remove_new().into()) {
            cx.actions.push(Action::ToggleDelete(row));
        }
    });
    mark
}

// ---------------------------------------------------------------------- dialogs

fn escape(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(Key::Escape))
}

fn progress_dialog(app: &App, ctx: &egui::Context) {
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
fn rewrite_dialog(app: &mut App, ctx: &egui::Context, effect: String) {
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

fn quit_dialog(app: &mut App, ctx: &egui::Context) {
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
