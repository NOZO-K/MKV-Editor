//! Drives the real widgets headlessly (clicks, typing, shortcuts) and checks the file on disk.

use crate::{
    app::{App, Dialog, Row, Tone},
    i18n::{fill, Lang},
    ui,
};
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::{kittest::Queryable, Harness};
use mkv::MkvFile;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const SRT: u64 = 3;

fn fixture(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/ui-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.mkv"));
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/sample.mkv"), &path).unwrap();
    path
}

fn texts(path: &Path) -> Vec<String> {
    let f = MkvFile::open(path).unwrap();
    let mut blocks = f.subtitle_blocks(SRT).unwrap();
    blocks.sort_by_key(|b| b.timestamp);
    blocks
        .iter()
        .map(|b| {
            String::from_utf8_lossy(&f.bytes()[b.text_offset as usize..(b.text_offset + b.text_len) as usize])
                .into_owned()
        })
        .collect()
}

fn harness(path: &Path) -> Harness<'static, App> {
    let mut app = App::default();
    app.request_open(path);
    assert!(app.loaded.is_some(), "{:?}", app.status);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 800.0))
        .build_ui_state(|ui, app: &mut App| ui::show(app, ui), app);
    ui::apply_style(&h.ctx);
    h.run_steps(3);
    h
}

fn click(h: &mut Harness<'static, App>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn shortcut(h: &mut Harness<'static, App>, modifiers: Modifiers, key: Key) {
    h.key_press_modifiers(modifiers, key);
    h.run_steps(3);
}

fn wait_saved(h: &mut Harness<'static, App>) {
    let start = Instant::now();
    while h.state().saving() {
        assert!(start.elapsed() < Duration::from_secs(10), "save never finished");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
    h.run_steps(3);
}

fn set_text(h: &mut Harness<'static, App>, row: usize, text: &str) {
    h.state_mut().loaded.as_mut().unwrap().cues[row].text = text.into();
    h.run_steps(2);
}

/// Types wherever the keyboard focus is.
fn type_here(h: &mut Harness<'static, App>, text: &str) {
    h.event(egui::Event::Text(text.into()));
    h.run_steps(3);
}

fn save(h: &mut Harness<'static, App>) {
    click(h, "💾 Save");
    wait_saved(h);
}

fn selected(h: &Harness<'static, App>) -> Vec<bool> {
    h.state().loaded.as_ref().unwrap().selected.clone()
}

fn close_window(h: &mut Harness<'static, App>) -> bool {
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    h.step();
    let cancelled = h.output().viewport_output[&egui::ViewportId::ROOT]
        .commands
        .iter()
        .any(|c| matches!(c, egui::ViewportCommand::CancelClose));
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
    h.run_steps(3);
    cancelled
}

#[test]
fn shift_click_selects_a_range_and_master_checkbox_selects_all() {
    let mut h = harness(&fixture("shift"));
    click(&mut h, "Select line 1");
    h.get_by_label("Select line 3").click_modifiers(Modifiers::SHIFT);
    h.run_steps(3);
    assert_eq!(selected(&h), [true, true, true]);
    click(&mut h, "Select all");
    assert_eq!(selected(&h), [false, false, false]);
    click(&mut h, "Select all");
    assert_eq!(selected(&h), [true, true, true]);
}

#[test]
fn deleting_waits_for_save_and_can_be_undone() {
    let path = fixture("delete");
    let len = std::fs::metadata(&path).unwrap().len();
    let mut h = harness(&path);
    // Ticked lines: one click, no confirmation.
    click(&mut h, "Select line 2");
    click(&mut h, "🗑 Delete (1)");
    assert!(h.state().dirty() && h.state().dialog.is_none());
    assert_eq!(texts(&path).len(), 3, "nothing written before saving");
    click(&mut h, "Restore line 2");
    assert!(!h.state().dirty());
    click(&mut h, "↺ Undo");
    assert!(h.state().dirty());
    click(&mut h, "↺ Undo");
    assert!(!h.state().dirty());

    // The button of a row.
    click(&mut h, "Delete line 2");
    save(&mut h);
    assert_eq!(texts(&path), ["Hello world", "Third"], "{:?}", h.state().status);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
}

#[test]
fn search_filters_and_replaces_then_command_s_saves() {
    let path = fixture("search");
    let mut h = harness(&path);
    shortcut(&mut h, Modifiers::COMMAND, Key::F);
    h.get_by_label("Find").type_text("HELLO");
    h.run_steps(3);
    assert_eq!(h.state().loaded.as_ref().unwrap().visible, [Row::Cue(0)]);
    assert!(h.query_by_label("Select line 2").is_none(), "filtered out");

    h.get_by_label("Replace with").focus();
    h.run_steps(2);
    h.get_by_label("Replace with").type_text("Howdy");
    h.run_steps(3);
    click(&mut h, "Replace all");
    assert!(h.state().dirty());
    assert_eq!(texts(&path)[0], "Hello world", "nothing written before saving");

    shortcut(&mut h, Modifiers::COMMAND, Key::S);
    wait_saved(&mut h);
    assert_eq!(texts(&path)[0], "Howdy world", "{:?}", h.state().status);

    shortcut(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!h.state().search.open);
    assert_eq!(h.state().loaded.as_ref().unwrap().visible, [Row::Cue(0), Row::Cue(1), Row::Cue(2)]);
}

#[test]
fn ticked_lines_hidden_by_the_filter_are_reported() {
    let mut h = harness(&fixture("hidden"));
    click(&mut h, "Select line 2");
    shortcut(&mut h, Modifiers::COMMAND, Key::F);
    h.get_by_label("Find").type_text("hello");
    h.run_steps(3);
    assert_eq!(h.state().hidden_selected_count(), 1);
    h.get_by_label("1 ticked line(s) hidden by the filter");
}

#[test]
fn saving_keeps_the_chosen_encoding() {
    let path = fixture("encoding");
    let mut h = harness(&path);
    h.state_mut().enc_name = "windows-1252".into();
    h.state_mut().load_track(SRT);
    set_text(&mut h, 0, "Café");
    click(&mut h, "💾 Save");
    wait_saved(&mut h);
    assert_eq!(h.state().enc_name, "windows-1252");
    assert_eq!(h.state().loaded.as_ref().unwrap().cues[0].text, "Café");
}

#[test]
fn shifting_the_end_of_the_file_asks_first() {
    let path = fixture("rewrite");
    let before = std::fs::read(&path).unwrap();
    let mut h = harness(&path);
    let long = "x".repeat(300);
    set_text(&mut h, 0, &long);
    click(&mut h, "💾 Save");
    assert!(matches!(h.state().dialog, Some(Dialog::ConfirmRewrite(_))));
    click(&mut h, "Cancel");
    assert!(h.state().dialog.is_none() && h.state().dirty());
    assert_eq!(std::fs::read(&path).unwrap(), before);

    click(&mut h, "💾 Save");
    click(&mut h, "Rewrite and save");
    wait_saved(&mut h);
    assert_eq!(texts(&path)[0], long);
}

#[test]
fn a_line_is_typed_in_the_list_and_written_on_save() {
    let path = fixture("add");
    let before = std::fs::read(&path).unwrap();
    let mut h = harness(&path);
    // One click, then type: the new line has the focus.
    click(&mut h, "Add a line after line 1");
    type_here(&mut h, "New line");
    let loaded = h.state().loaded.as_ref().unwrap();
    assert_eq!((loaded.drafts.len(), loaded.drafts[0].text.as_str()), (1, "New line"));
    assert_eq!(loaded.visible[1], Row::New(loaded.drafts[0].id), "right under line 1");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    click(&mut h, "💾 Save");
    if h.state().dialog.is_some() {
        click(&mut h, "Rewrite and save");
    }
    wait_saved(&mut h);
    let t = texts(&path);
    assert_eq!((t.len(), t[1].as_str()), (4, "New line"), "{:?}", h.state().status);
}

#[test]
fn replacing_a_line_is_written_in_place_in_one_save() {
    let path = fixture("swap");
    let len = std::fs::metadata(&path).unwrap().len();
    let mut h = harness(&path);
    let start = subs::format_time(h.state().loaded.as_ref().unwrap().cues[1].start_ms);
    click(&mut h, "Delete line 2");
    click(&mut h, "Add a line after line 1");
    type_here(&mut h, "Shorter");
    h.state_mut().loaded.as_mut().unwrap().drafts[0].start = start;
    h.state_mut().loaded.as_mut().unwrap().drafts[0].end = "0:00:30.000".into();
    h.run_steps(3);
    assert_eq!(h.state_mut().preview().unwrap().tone, Tone::Good);
    save(&mut h);
    assert_eq!(texts(&path), ["Hello world", "Shorter", "Third"], "{:?}", h.state().status);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
}

#[test]
fn an_unfinished_new_line_blocks_saving_and_can_be_dropped() {
    let path = fixture("unfinished");
    let before = std::fs::read(&path).unwrap();
    let mut h = harness(&path);
    click(&mut h, "➕ Add line");
    assert_eq!(h.state_mut().preview().unwrap().tone, Tone::Info);
    save(&mut h);
    assert!(h.state().status.as_ref().is_some_and(|s| s.0), "{:?}", h.state().status);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    type_here(&mut h, "Text");
    h.state_mut().loaded.as_mut().unwrap().drafts[0].end = "nonsense".into();
    h.run_steps(3);
    assert_eq!(h.state_mut().preview().unwrap().tone, Tone::Error);
    click(&mut h, "Remove new line");
    assert!(!h.state().dirty());
    // Undoing brings the line back with what was typed.
    click(&mut h, "↺ Undo");
    assert_eq!(h.state().loaded.as_ref().unwrap().drafts[0].text, "Text");
}

#[test]
fn closing_with_pending_edits_asks_first() {
    let path = fixture("close");
    let mut h = harness(&path);
    assert!(!close_window(&mut h), "nothing pending: closing is allowed");

    set_text(&mut h, 0, "Short");
    assert!(close_window(&mut h));
    assert!(matches!(h.state().dialog, Some(Dialog::ConfirmQuit)));
    click(&mut h, "Cancel");
    assert!(h.state().dialog.is_none() && h.state().dirty());

    assert!(close_window(&mut h));
    click(&mut h, "💾 Save and quit");
    wait_saved(&mut h);
    assert_eq!(texts(&path)[0], "Short");
    assert!(!close_window(&mut h));
}

#[test]
fn quit_without_saving_leaves_the_file_alone() {
    let path = fixture("discard");
    let before = std::fs::read(&path).unwrap();
    let mut h = harness(&path);
    set_text(&mut h, 0, "Short");
    shortcut(&mut h, Modifiers::COMMAND, Key::Q);
    assert!(close_window(&mut h));
    click(&mut h, "Quit without saving");
    assert!(!close_window(&mut h));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn window_cannot_close_while_saving() {
    let path = fixture("busy");
    let mut h = harness(&path);
    set_text(&mut h, 0, "Short");
    let ctx = h.ctx.clone();
    h.state_mut().save(&ctx);
    assert!(h.state().saving());
    // A separate context delivers the close request before the result can be picked up.
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    let mut out = ctx.run_ui(input, |ui| h.state_mut().handle_close_request(ui.ctx()));
    out.textures_delta.clear();
    assert!(out.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .iter()
        .any(|c| matches!(c, egui::ViewportCommand::CancelClose)));
    wait_saved(&mut h);
    assert_eq!(texts(&path)[0], "Short");
}

#[test]
fn compressed_subtitle_tracks_are_refused() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/zlib.mkv");
    let mut app = App::default();
    app.request_open(&path);
    assert!(app.loaded.is_none());
    assert!(app.status.is_some_and(|(error, m)| error && m.contains("compressed")));
    let f = MkvFile::open(&path).unwrap();
    assert!(subs::editable_tracks(&f).is_empty());
    let track = f.tracks.iter().find(|t| t.number == SRT).unwrap();
    assert!(matches!(subs::load_cues(&f, track, subs::encoding_by_name("UTF-8")), Err(subs::Error::Encoded(SRT))));
}

#[test]
fn export_includes_unsaved_edits_and_leaves_the_video_alone() {
    let path = fixture("export");
    let before = std::fs::read(&path).unwrap();
    let mut h = harness(&path);
    assert_eq!(h.state().export_name(), Some(("export.track3.srt".into(), "srt")));
    h.get_by_label("📤 Export…");
    set_text(&mut h, 0, "Changed");
    click(&mut h, "Delete line 3");
    click(&mut h, "➕ Add line");
    type_here(&mut h, "Appended");
    let out = path.with_extension("srt");
    h.state_mut().export_to(&out);
    let srt = std::fs::read_to_string(&out).unwrap();
    assert!(srt.starts_with("1\n00:00:"), "{srt}");
    assert!(srt.contains("\nChanged\n\n2\n") && srt.contains("Second line éàç"), "{srt}");
    assert!(srt.contains("\nAppended\n") && !srt.contains("Third"), "{srt}");
    assert!(h.state().dirty(), "exporting is not saving");

    h.state_mut().export_to(&path);
    assert!(h.state().status.as_ref().is_some_and(|s| s.0), "the video must not be overwritten");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn ass_export_keeps_the_header_and_never_overwrites_without_permission() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/sample.mkv");
    let f = MkvFile::open(&source).unwrap();
    let track = f.tracks.iter().find(|t| t.number == 4).unwrap();
    let enc = subs::encoding_by_name("UTF-8");
    let cues = subs::load_cues(&f, track, enc).unwrap();
    let ass = subs::export(&f, track, &cues, enc).unwrap();
    assert!(ass.starts_with("[Script Info]"), "{ass}");
    assert!(ass.contains("Style: Default,Arial,20"), "{ass}");
    assert!(ass.contains("Dialogue: 0,0:00:00.50,0:00:01.50,Default,,0,0,0,,Hello ASS\n"), "{ass}");

    let out = fixture("export-ass").with_extension("ass");
    std::fs::write(&out, "keep me").unwrap();
    assert!(subs::write_export(&source, &out, &ass, false).is_err());
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "keep me");
}

#[test]
fn legacy_encoding_is_applied_when_opening() {
    let path = fixture("detect");
    let mut h = harness(&path);
    h.state_mut().set_encoding("windows-1252");
    // Every line: a single one among UTF-8 lines would rightly leave the track in UTF-8.
    for cue in &mut h.state_mut().loaded.as_mut().unwrap().cues {
        cue.text = "Où étiez-vous passés ? Ça a été très désagréable.".into();
    }
    h.run_steps(3);
    click(&mut h, "💾 Save");
    click(&mut h, "Rewrite and save");
    wait_saved(&mut h);

    let h = harness(&path);
    assert_eq!(h.state().enc_name, "windows-1252");
    assert!(h.state().loaded.as_ref().unwrap().cues[0].text.starts_with("Où étiez"));
}

fn line(h: &Harness<'static, App>, row: usize) -> String {
    h.state().loaded.as_ref().unwrap().cues[row].text.clone()
}

#[test]
fn typing_can_be_undone_and_redone_with_the_keyboard() {
    let mut h = harness(&fixture("undo_typing"));
    // The text field and the node inside it both carry the value.
    h.get_all_by_value("Hello world").next().unwrap().focus();
    h.run_steps(2);
    for piece in ["a", "b"] {
        h.get_all_by_value(&line(&h, 0)).next().unwrap().type_text(piece);
        h.run_steps(2);
    }
    let typed = line(&h, 0);
    assert_eq!(typed.len(), "Hello world".len() + 2);

    shortcut(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(line(&h, 0), "Hello world", "quick keystrokes are undone together");
    assert!(!h.state().dirty());
    shortcut(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(line(&h, 0), typed);
    shortcut(&mut h, Modifiers::COMMAND, Key::Z);
    shortcut(&mut h, Modifiers::COMMAND, Key::Y);
    assert_eq!(line(&h, 0), typed);
}

#[test]
fn replace_all_and_revert_can_be_undone() {
    let mut h = harness(&fixture("undo_replace"));
    shortcut(&mut h, Modifiers::COMMAND, Key::F);
    h.get_by_label("Find").type_text("Hello");
    h.run_steps(3);
    h.state_mut().search.replacement = "Howdy".into();
    h.run_steps(2);
    click(&mut h, "Replace all");
    assert_eq!(line(&h, 0), "Howdy world");
    click(&mut h, "↺ Undo");
    assert_eq!(line(&h, 0), "Hello world");
    click(&mut h, "↻ Redo");
    click(&mut h, "Discard changes");
    assert_eq!(line(&h, 0), "Hello world");
    click(&mut h, "↺ Undo");
    assert_eq!(line(&h, 0), "Howdy world");
}

#[test]
fn preview_announces_a_shift_before_writing() {
    let path = fixture("preview");
    let before = std::fs::read(&path).unwrap();
    let mut h = harness(&path);
    assert!(h.state_mut().preview().is_none());

    set_text(&mut h, 0, "Hi");
    let note = h.state_mut().preview().unwrap();
    assert_eq!(note.tone, Tone::Good, "{}", note.text);
    assert!(note.text.contains("in place"), "{}", note.text);

    set_text(&mut h, 0, &"x".repeat(300));
    let note = h.state_mut().preview().unwrap();
    assert_eq!(note.tone, Tone::Warning, "{}", note.text);
    assert!(note.text.contains("shifted"), "{}", note.text);
    h.get_by_label(&format!("⚠ {}", note.text));
    assert_eq!(std::fs::read(&path).unwrap(), before, "a preview writes nothing");
}

#[test]
fn buttons_stay_in_place_when_something_changes() {
    let mut h = harness(&fixture("stable"));
    let fixed = ["📂 Open…", "↺ Undo", "➕ Add line", "📤 Export…", "Discard changes", "💾 Save"];
    let places = |h: &Harness<'static, App>| fixed.map(|label| h.get_by_label(label).rect());
    let before = places(&h);
    set_text(&mut h, 0, "changed");
    click(&mut h, "Select line 1");
    click(&mut h, "➕ Add line");
    assert_eq!(places(&h), before);

    click(&mut h, "🔍 Search");
    let replace = h.get_by_label("Replace all").rect();
    h.state_mut().search.query = "a".into();
    h.run_steps(3);
    assert_eq!(h.get_by_label("Replace all").rect(), replace);
}

#[test]
fn the_toolbar_fits_the_smallest_window_in_every_language() {
    let mut h = harness(&fixture("fit"));
    let [width, height] = ui::MIN_WINDOW;
    h.set_size(egui::vec2(width, height));
    h.state_mut().fonts = crate::fonts::Fonts::load();
    set_text(&mut h, 0, "changed");
    // Not every system has the fonts for Chinese and Japanese: the app does not offer them there.
    let languages: Vec<Lang> = Lang::ALL.into_iter().filter(|&l| h.state().fonts.supports(l)).collect();
    for lang in languages {
        h.state_mut().lang = lang;
        h.state().fonts.install(&h.ctx, lang);
        h.run_steps(3);
        let delete = fill(lang.delete_n(), &[("n", &0)]);
        let labels = [
            lang.open(),
            lang.undo(),
            lang.redo(),
            lang.add_line(),
            &delete,
            lang.search(),
            lang.export(),
            lang.discard(),
            lang.save(),
        ];
        let mut right = 0.0;
        for label in labels {
            let rect = h.get_by_label(label).rect();
            assert!(
                rect.left() >= right,
                "{lang:?}: {label} overlaps the button before it ({} < {right})",
                rect.left()
            );
            right = rect.right();
        }
        assert!(right <= width, "{lang:?}: {right} is off the window");
    }
}

#[test]
fn the_language_is_chosen_in_the_window_and_remembered() {
    let path = fixture("language");
    let choice = path.with_extension("lang");
    std::fs::write(&choice, "en").unwrap();
    let mut h = harness(&path);
    // No system fonts here: only the languages egui's own fonts can draw are listed.
    h.state_mut().use_fonts(Default::default());
    h.state_mut().load_preferences(Some(choice.clone()));
    h.run_steps(3);
    h.get_by_value("English").click();
    h.run_steps(3);
    click(&mut h, "Français");
    assert_eq!(h.state().lang, Lang::French);
    h.get_by_label("💾 Enregistrer");
    assert_eq!(std::fs::read_to_string(&choice).unwrap(), "fr");

    let mut app = App::default();
    app.load_preferences(Some(choice));
    assert_eq!(app.lang, Lang::French);
}

/// (start, duration) of every subtitle line of the file, in time order.
fn times(path: &Path) -> Vec<(i64, u64)> {
    let f = MkvFile::open(path).unwrap();
    let mut times: Vec<_> =
        f.subtitle_blocks(SRT).unwrap().iter().map(|b| (b.timestamp, b.duration.unwrap())).collect();
    times.sort_unstable();
    times
}

/// Replaces the content of the field named `label`, as typed by hand.
fn retype(h: &mut Harness<'static, App>, label: &str, value: &str) {
    h.get_by_label(label).focus();
    h.run_steps(2);
    shortcut(h, Modifiers::COMMAND, Key::A);
    type_here(h, value);
}

#[test]
fn the_times_of_a_line_are_edited_and_written_on_save() {
    let path = fixture("retime");
    let len = std::fs::metadata(&path).unwrap().len();
    let mut h = harness(&path);
    retype(&mut h, "Start of line 2", "0:00:02.200");
    retype(&mut h, "End of line 2", "0:00:03.900");
    assert!(h.state().dirty());
    assert_eq!(times(&path)[1], (2000, 1000), "nothing written before saving");
    save(&mut h);
    assert_eq!(times(&path), [(500, 1000), (2200, 1700), (3500, 1000)], "{:?}", h.state().status);
    assert_eq!(texts(&path), ["Hello world", "Second line éàç", "Third"]);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
    assert!(!h.state().dirty());
}

#[test]
fn wrong_times_block_saving_and_can_be_undone() {
    let path = fixture("bad_times");
    let original = std::fs::read(&path).unwrap();
    let mut h = harness(&path);
    retype(&mut h, "End of line 1", "0:00:00.100"); // before the start
    click(&mut h, "💾 Save");
    assert!(!h.state().saving());
    let status = h.state().status.clone().unwrap();
    assert!(status.0 && status.1.starts_with("Line 1:"), "{status:?}");
    assert_eq!(std::fs::read(&path).unwrap(), original);
    click(&mut h, "Discard changes");
    assert!(!h.state().dirty());
    click(&mut h, "↺ Undo");
    assert!(h.state().dirty());
    click(&mut h, "↺ Undo");
    assert!(!h.state().dirty(), "typing back to the file's times leaves nothing to save");
}
