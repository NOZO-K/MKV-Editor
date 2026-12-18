# MKV Subtitle Editor

Edit the **text subtitles** of an `.mkv` file **directly inside the file**, without remuxing.
A multi-GB video does not have to be copied: only the few bytes of the edited lines are written.

| | |
|---|---|
| **Formats** | SRT · ASS / SSA · WebVTT |
| **Interfaces** | Desktop app (drag & drop) · `mkvsub` command-line tool |
| **Language** | Rust (egui / eframe for the window) |
| **Safety** | Every write is journaled and can be rolled back after a crash |
| **License** | [GPL 3.0](#license) |

---

## Contents

1. [Installation](#installation)
2. [Quick start](#quick-start)
3. [Features](#features)
4. [Keyboard shortcuts](#keyboard-shortcuts)
5. [Command-line tool](#command-line-tool-mkvsub)
6. [How it works](#how-it-works)
7. [Supported files](#supported-files)
8. [Project structure](#project-structure)
9. [Tests](#tests)
10. [Releases](#releases)
11. [License](#license)

---

## Installation

### Download
Each version on the [Releases page](https://github.com/NOZO-K/MKV-Editor/releases) has one archive
per system, holding `mkv-editor` and `mkvsub`; `SHA256SUMS` lets you check what you downloaded.
The programs are not signed with a paid certificate, so the system warns about them:

| System | Archive | First launch |
|---|---|---|
| macOS (Apple silicon and Intel) | `…-macos-universal.tar.gz` | In the extracted folder: `xattr -d com.apple.quarantine mkv-editor mkvsub` |
| Windows (x86-64) | `…-windows-x86_64.zip` | **More info** → **Run anyway** |
| Linux (x86-64, a distribution as recent as the latest Ubuntu) | `…-linux-x86_64.tar.gz` | No warning |

### From source
Requires Rust 1.96 or later (`rustup update stable`).

Install the `mkv-editor` command (once, and again after each update):

```bash
cargo install --path app --locked
```

> The repository root is a Cargo *workspace*: `cargo install --path .` does not work,
> the path must point to `app`.

Without installing, you can also run it from the repository:

```bash
cargo run -p mkv-editor --release # then drag and drop a .mkv file
cargo run -p mkv-editor --release -- movie.mkv # or open it directly
```

---

## Quick start

```mermaid
flowchart LR
    A[Open an .mkv<br/>drag & drop or Ctrl/⌘+O] --> B[Pick the subtitle track<br/>and the encoding]
    B --> C[Edit text and times,<br/>add, delete lines,<br/>with preview]
    C --> D[Save<br/>Ctrl/⌘+S]
    D --> E[(The .mkv is<br/>patched in place)]
```

1. Launch `mkv-editor` and drop a `.mkv` file into the window (any other file type is rejected).
2. Choose the subtitle track. The encoding is detected (UTF-8 unless the bytes are not valid UTF-8);
   if the text looks wrong, pick another one. New and modified lines are written in that encoding.
3. Edit text and times, add and delete lines directly in the list. Everything stays **pending** until you save
   (the track and encoding are locked meanwhile).
4. Press **Ctrl+S** (**⌘S** on macOS): changes are written into the file. You are asked first only
   if the end of the file has to be rewritten.

The window opens maximized and follows the system's light or dark theme.

### 🌍 Languages
The interface is available in **Chinese** (simplified), **English, French, German, Italian,
Japanese, Portuguese** (Brazil) **and Spanish**. Chinese and Japanese use a font of your system and
are only offered if one is found (on Linux, install for instance Noto Sans CJK).
It starts in the language of the system; the selector at the bottom right changes it, and the choice
is remembered (`mkv-editor/language` in the configuration folder of your system). Technical details
reported by the engine, such as why a damaged file was rejected, stay in English.

---

## Features

| Action | How | Written when |
|---|---|---|
| ✏️ Edit a line | Click its text and type | On save (Ctrl/⌘+S) |
| ⏱ Change a line's times | Click its start or end time and type | On save |
| ➕ Add a line | **➕** on a row, **➕ Add line** or Ctrl/⌘+N, then type | On save |
| 🗑 Delete lines | **🗑** on a row, or tick lines → **🗑 Delete (N)** | On save |
| 🔍 Search / replace | Ctrl/⌘+F → filter, case matching, **Replace all** | On save |
| ↺ Undo / redo | **↺ Undo** / **↻ Redo** | Nothing is written |
| 📤 Export | **📤 Export…** → `.srt` / `.ass` / `.ssa` / `.vtt` | Separate file, the .mkv is untouched |

### Reading the list
Each pending change is marked by a colored bar **and** a word in the *Status* column:

| Status | Meaning |
|---|---|
| • Edited | New times, or a new text that fits where the old one was |
| ⚠ Longer | The end of the file will have to be shifted |
| ⚠ Check times | A time is not `h:mm:ss.mmm`, or the end is not after the start: fix it before saving |
| + New | A line that is not in the file yet |
| × Deleted | Struck through, removed on save; **↺** on the row restores it |

### ✏️ Editing and 🔍 search
- *Replace all* applies to every matching line, **ASS tags included**.
- Replacements and edits stay pending until you save.

### ↺ Undo / redo
- Covers everything that is **not written yet**: typing, adding, deleting, *Replace all* and
  *Discard changes*.
- Keystrokes on one line are undone together, up to a pause of one second.
- The history is cleared once the file is saved.

### 👁 Preview before writing
While changes are pending, the bottom of the window says what saving will do: written in place,
or end of the file shifted (and how much would be rewritten). In the second case, saving asks for
confirmation.

### ⏱ Changing times
- Type the new start or end (`h:mm:ss.mmm`) in the *Time* column. Each line is changed on its own:
  there is no shifting of the whole track.
- A small shift is patched where the line is: a few bytes, and the file size does not change.
- A line is **moved** inside the file when its place no longer suits its time, typically when it
  starts more than 0.5 s earlier than before. It is then written like a new line, which may require
  shifting the end of the file (you are asked first). WebVTT cue settings move with it.
- A line whose start changes loses its Cues (index) entry.
- The list is sorted again after saving.

### ➕ Adding a line
- A new row appears under the line you were on, with its start and end times filled in; change
  them if needed (`h:mm:ss.mmm`) and type the text.
- The line goes into the Cluster that covers its start time.
- In ASS, it takes the style of the previous line.
- Free reserved space in that Cluster is reused if it is big enough, including the space of lines
  deleted in the same save. Otherwise the end of the file must be shifted
  ([see below](#how-it-works)).
- No new Cues (index) entry is created.
- A start time more than about 32 s past the end of the video is rejected.

### 🗑 Deleting lines
- **Shift+click** ticks a range; the header checkbox applies to the lines currently shown.
- The freed space (about 50 bytes per line) is **kept in reserve**: the file size does not change
  and nothing is shifted. Index (Cues) entries pointing at these lines are neutralized.
- To reclaim that space instead, use the CLI: `mkvsub delete … --compact`.

### 📤 Exporting
- The shown track is saved as a **UTF-8** file in its own format.
- Lines are exported as shown, **unsaved changes included** (new lines too, deleted ones left out). To keep the original, export before editing.
- Check the encoding first: text is decoded with the selected encoding.

| Kept | Not exported |
|---|---|
| Timings, text, ASS/SSA header and styles, WebVTT header | WebVTT cue identifiers and positioning settings |
| | Fonts attached to the .mkv |

---

## Keyboard shortcuts

| Action | macOS | Linux / Windows |
|---|---|---|
| Open a file | **⌘O** | **Ctrl+O** |
| Save | **⌘S** | **Ctrl+S** |
| Add a line | **⌘N** | **Ctrl+N** |
| Undo | **⌘Z** | **Ctrl+Z** |
| Redo | **⌘⇧Z** or **⌘Y** | **Ctrl+Shift+Z** or **Ctrl+Y** |
| Search / replace | **⌘F** | **Ctrl+F** |
| Close the search bar or a dialog | **Esc** | **Esc** |
| Quit (asks for confirmation if changes are pending) | **⌘Q** | **Ctrl+Q** |
| Tick a range of lines | **Shift+click** | **Shift+click** |

The button tooltips show the shortcut for the current system.

**Closing the window**
- With pending changes, closing the window or quitting with the shortcut asks for confirmation.
- macOS only: the default menu is disabled so that ⌘Q goes through this confirmation; quitting
  from the Dock is not intercepted.
- While a write is running (in the background, with a progress bar when the end of the file is
  rewritten), the window cannot be closed.

---

## Command-line tool (`mkvsub`)

Useful for scripts and debugging. Run with `cargo run -p mkvsub -- <command> …`.

| Command | Arguments | What it does |
|---|---|---|
| `list` | `movie.mkv` | Shows the file layout (top-level elements) and its tracks |
| `dump` | `movie.mkv <track>` | Prints the lines of a track |
| `set` | `movie.mkv <track> <line#> "text" [encoding] [--allow-rewrite]` | Edits a line **in place** |
| `delete` | `movie.mkv <track> <line#> [--compact] [--allow-rewrite]` | Deletes a line (space kept in reserve unless `--compact`) |
| `add` | `movie.mkv <track> <start> <end> "text" [--allow-rewrite]` | Adds a line |
| `export` | `movie.mkv <track> output.srt [encoding]` | Exports a track (**never overwrites** an existing file) |
| `verify` | `movie.mkv` | Checks CRC-32 and SeekHead / Cues consistency |

Example:

```bash
cargo run -p mkvsub -- list movie.mkv # find the track number
cargo run -p mkvsub -- export movie.mkv 3 subtitles.srt  # export track 3
```

`--allow-rewrite` allows shifting the end of the file when a change does not fit in place.
`--dry-run` (for `set`, `delete`, `add`) reports what would be written without touching the file.
`--encoding <name>` (for `dump`, `set`, `add`, `export`) replaces the detected encoding.

---

## How it works

An `.mkv` is a tree of elements, each written as `[ID][size][data]`. Changing the size of one
element normally means changing the size of its parents and every position stored after it,
which is why most tools rewrite (remux) the whole file.

The editor avoids this by filling leftover space with an EBML **Void** element (padding that
players ignore):

```
Before   │ Block: "Hello world!"                          │
After    │ Block: "Hi!"         │ Void (padding)          │
         └──────── same total size: nothing else moves ───┘
```

The editor picks the least invasive strategy for each change:

| Situation | Strategy | Cost |
|---|---|---|
| New text is **shorter or the same size** | Overwrite the block, fill the rest with a Void | A few bytes |
| New text is **longer**, reserved space nearby | Reuse that space | A few bytes |
| New text is **longer**, no space | Shift the end of the file and update sizes and indexes (Segment, Cluster, SeekHead, Cues, CRC). Done through a temporary file, **only if you allow it** | Rewrites the end of the file |

### Crash safety

Every write goes through a journal file, `<file>.mkvsub-journal`. On the next opening:

| Interrupted operation | Result |
|---|---|
| In-place write | **Rolled back**: the file returns to its previous state |
| End-of-file rewrite already committed | **Completed** |

The journal carries a CRC-32. A damaged journal, or one left next to a file whose size no longer
matches, is refused and the file is not modified.

---

## Supported files

| Case | Support |
|---|---|
| SRT, ASS/SSA, WebVTT text tracks stored as is | ✅ Edit and export |
| Clusters / Segments of **unknown size** (live recordings) | ✅ |
| **Compressed or encrypted** tracks (zlib, header stripping…) | ❌ Not shown, edited or exported |
| Junk data before the metadata (e.g. `test4.mkv` of the Matroska test suite) | ❌ File rejected |
| Index position too large for its field, or Clusters with Position/PrevSize | ⚠️ Shifting the end of the file is refused, the file stays untouched. Remuxing once with mkvmerge may help |
| Non-text subtitles (PGS, VobSub…) | ❌ Not handled |

---

## Project structure

```mermaid
flowchart TD
    app["app — <b>mkv-editor</b><br/>window (egui)"]
    cli["cli — <b>mkvsub</b><br/>command line"]
    subs["subs<br/>lines, encodings, export"]
    edit["edit<br/>write planner + journal"]
    mkv["mkv<br/>tracks, clusters, blocks, CRC, indexes"]
    ebml["ebml<br/>low-level reader"]
    app --> subs & edit & mkv
    cli --> subs & edit & mkv & ebml
    subs --> edit & mkv
    edit --> mkv & ebml
    mkv --> ebml
```

| Folder | Role |
|---|---|
| [`app/`](app/) | Desktop application (`mkv-editor`): drag & drop, table, dialogs, background writes. All interface texts are in `i18n.rs` |
| [`crates/cli/`](crates/cli/) | Command-line tool `mkvsub` |
| [`crates/subs/`](crates/subs/) | Subtitle lines, decoding / encoding (`encoding_rs`, `chardetng`), export |
| [`crates/edit/`](crates/edit/) | Turns changes into byte patches, journal and rollback |
| [`crates/mkv/`](crates/mkv/) | Matroska model: tracks, clusters, blocks, CRC-32, SeekHead / Cues |
| [`crates/ebml/`](crates/ebml/) | EBML reading: variable-length IDs and sizes, element traversal (memory-mapped) |
| [`testdata/`](testdata/) | Sample `.mkv` files used by the tests |

---

## Tests

```bash
cargo test --workspace
```

Covers the core and the interface, driven without a window (`egui_kittest`).

The [CI workflow](.github/workflows/ci.yml) runs Clippy and the tests on Linux, macOS and Windows
on every push to a pull request
and every time `main` is updated (merge or direct push).

`crates/subs/tests/robustness.rs` feeds thousands of damaged files to the parser and the writer,
which must report an error and never crash. For a longer campaign (slow, each write is synced):

```bash
ROBUSTNESS_ITERS=2500 cargo test -p subs --test robustness
```

---

## Releases

The version is written in one place, [`Cargo.toml`](Cargo.toml), and shared by every crate. What
each version changes is listed in the [changelog](CHANGELOG.md): add a line under *Unreleased* with
each change a user would notice.

To publish a version:

1. On a branch, run `scripts/release.sh prepare 0.2.0`: it sets the version and dates the changelog
   entries. Commit, open a pull request, merge it.
2. Tag the merged commit and push the tag:

```bash
git switch main && git pull
git tag v0.2.0 && git push origin v0.2.0
```

The [Release workflow](.github/workflows/release.yml) then checks that the tag, the version and the
changelog agree and that the commit is on `main`, runs the tests, builds the programs on the three
systems and publishes them with the changelog entry as notes. A published version is never
replaced. To try the builds without publishing anything, run the workflow by hand from the
*Actions* tab.

---

## License

Copyright © 2026 NOZO-K

This program is free software: you can redistribute it and modify it under the terms of the
[GNU General Public License, version 3](LICENSE). It comes without any warranty.
