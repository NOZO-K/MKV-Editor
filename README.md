# MKV Subtitle Editor

Edits the text subtitles (SRT / ASS / WebVTT) of an .mkv **directly inside the file**, without remuxing.

## Running
    cargo run -p mkv-editor --release              # then drag and drop an .mkv
    cargo run -p mkv-editor --release -- movie.mkv # or open it directly

## CLI (debugging / scripts)
    cargo run -p mkvsub -- list   movie.mkv
    cargo run -p mkvsub -- dump   movie.mkv <track>
    cargo run -p mkvsub -- set    movie.mkv <track> <cue#> "text" [encoding] [--allow-rewrite]
    cargo run -p mkvsub -- delete movie.mkv <track> <cue#> [--compact] [--allow-rewrite]
    cargo run -p mkvsub -- add    movie.mkv <track> <start> <end> "text" [--allow-rewrite]
    cargo run -p mkvsub -- verify movie.mkv        # CRC-32 + SeekHead/Cues consistency

## How it works
Each subtitle block is rewritten where it is; the leftover space is filled with an EBML *Void* element,
so no parent size and no offset (SeekHead/Cues) changes. A text longer than the available room also stays
where it is: the end of the file is shifted and the sizes/indexes (Segment, Cluster, SeekHead, Cues, CRC)
are updated, **only if the option is ticked** (the end of the file is then rewritten, through a temporary file).
Every write is protected by a journal (`<file>.mkvsub-journal`): the next time the file is opened, an interrupted
in-place write is rolled back, and an interrupted rewrite that had already been committed is completed.

## Deleting lines
Tick the checkbox to the left of the lines to delete: the "🗑 Delete (N)" toolbar button becomes active.
Once confirmed, the lines are deleted; the freed space (about 50 bytes per line) is **always kept in reserve**
(an EBML Void block: same file size, nothing shifted). The Cues entries that pointed at these lines are
neutralized. (Compaction is still available from the CLI: `mkvsub delete … --compact`.)

## Adding a line
"➕ Add line" asks for the start, the end (`h:mm:ss.mmm`) and the text; the line is written as soon as you confirm.
It is placed in the Cluster that covers its start time. Reserved (Void) space in that Cluster is reused if it is
large enough and not located too late (in-place write): in practice, this fits a line no longer than one deleted
at the same place. Otherwise the end of the file is shifted, if you allow it. In ASS, the new line takes the style
of the previous one. No new Cues entry is created. A start time more than about 32 s past the end of the video
is rejected.

## Search and replace
⌘F opens the bar: line filtering, case matching, and "Replace all" (applied to every matching line,
ASS tags included). Replacements stay pending until you save.

## Selection, shortcuts, closing
- Shift+click ticks a range; "Select all" applies to the lines currently shown.
- ⌘O open · ⌘S save · ⌘F search · Esc close the search bar or a dialog · ⌘Q quit
  (Ctrl instead of ⌘ outside macOS).
- Closing with pending changes asks for confirmation. The default macOS menu is disabled so that ⌘Q goes
  through this confirmation; quitting from the Dock is not intercepted.
- Writing happens in the background, with a progress bar when the end of the file is rewritten; the window
  cannot be closed in the meantime.

## Tests
    cargo test --workspace    # core + interface driven headlessly (egui_kittest)
