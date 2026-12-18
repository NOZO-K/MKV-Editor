//! The table of subtitle lines.

use super::*;
use crate::{
    app::{App, Loaded, Row, Times},
    history::Change,
    i18n::{fill, Lang},
};
use eframe::egui::{self, vec2, Align, Color32, Layout, RichText, Shape, TextStyle};

/// Counts and column titles; the checkbox acts on the lines currently shown.
pub(super) fn list_header(app: &mut App, ui: &mut egui::Ui) {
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
            name(&response, egui::Role::CheckBox, lang.select_all());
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
pub(super) enum Action {
    Tick(usize, bool, bool),
    ToggleDelete(Row),
    Add(Row),
}

/// What every row needs.
pub(super) struct RowContext {
    pub(super) lang: Lang,
    pub(super) encoding: &'static subs::Encoding,
    pub(super) text_width: f32,
    pub(super) focus: Option<Row>,
    pub(super) current: Option<Row>,
    pub(super) typed: Option<Change>,
    pub(super) actions: Vec<Action>,
}

/// How a row is marked: status word, its colour and an explanation.
pub(super) type Status = Option<(String, Color32, Option<String>)>;

pub(super) fn cue_list(app: &mut App, ui: &mut egui::Ui) {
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
pub(super) fn text_field(ui: &mut egui::Ui, cx: &mut RowContext, row: Row, edit: egui::TextEdit) -> egui::Response {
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

pub(super) fn status_cell(ui: &mut egui::Ui, status: Status) {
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
pub(super) fn actions_cell(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    cell(ui, ACTIONS_W, ROW_H, centered(), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.spacing_mut().button_padding.x = 6.0;
        add(ui);
    });
}

pub(super) fn cue_row(
    ui: &mut egui::Ui,
    cx: &mut RowContext,
    l: &mut Loaded,
    i: usize,
    matching: bool,
) -> Option<Color32> {
    let lang = cx.lang;
    let c = colors(ui);
    let (deleted, cap, mut ticked) = (l.deleted[i], l.caps[i], l.selected[i]);
    let cue = &mut l.cues[i];
    let index = cue.index;
    let line = |template: &str| fill(template, &[("n", &index)]);

    cell(ui, CHECK_W, ROW_H, centered(), |ui| {
        let response = ui.add_enabled(!deleted, egui::Checkbox::without_text(&mut ticked));
        name(&response, egui::Role::CheckBox, &line(lang.select_line()));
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
        name(&response, egui::Role::TextInput, &line(lang.text_line()));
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
            if icon_button(ui, "↺", &line(lang.restore_line())) {
                cx.actions.push(Action::ToggleDelete(Row::Cue(i)));
            }
        } else {
            if icon_button(ui, "➕", &line(lang.add_after())) {
                cx.actions.push(Action::Add(Row::Cue(i)));
            }
            if icon_button(ui, "🗑", &line(lang.delete_line())) {
                cx.actions.push(Action::ToggleDelete(Row::Cue(i)));
            }
        }
    });
    mark
}

/// The start and end of a line, one above the other.
pub(super) fn time_fields(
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
            name(&ui.add(field), egui::Role::TextInput, &label);
        }
    });
}

/// A new line: its times are typed too.
pub(super) fn draft_row(ui: &mut egui::Ui, cx: &mut RowContext, l: &mut Loaded, id: u64) -> Option<Color32> {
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
        name(&response, egui::Role::TextInput, lang.text_new());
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
        if icon_button(ui, "➕", lang.add_after_new()) {
            cx.actions.push(Action::Add(row));
        }
        if icon_button(ui, "🗑", lang.remove_new()) {
            cx.actions.push(Action::ToggleDelete(row));
        }
    });
    mark
}
