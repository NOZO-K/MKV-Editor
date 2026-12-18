# Changelog

What changes for users, version by version. Versions follow [Semantic Versioning](https://semver.org);
`scripts/release.sh prepare X.Y.Z` moves the *Unreleased* entries under a new one.

## [Unreleased]

### Fixed
- Damaged files holding absurd times are refused or clamped instead of showing wrong values.

## [0.1.1] - 2026-12-18

### Changed
- Updated the interface library (egui 0.38) and encoding detection (chardetng 1.0).
- Building from source now requires Rust 1.96 or later.

### Fixed
- Screen readers now announce the track and encoding lists and the text of each line.

## [0.1.0] - 2026-12-18

First published version.

### Added
- Edit the text subtitles (SRT, ASS/SSA, WebVTT) of an `.mkv` inside the file, without remuxing.
- Change the start and end times of a line, add lines and delete lines.
- Search and replace, undo and redo, export of a track to a subtitle file.
- Choice of the character encoding, detected when the file is opened.
- Interface in Chinese (simplified), English, French, German, Italian, Japanese, Portuguese
  (Brazil) and Spanish.
- Journaled writes that are rolled back or completed after a crash.
- `mkvsub` command-line tool.
