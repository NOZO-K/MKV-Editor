//! The one preference kept between runs: the language of the interface.

use crate::i18n::Lang;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// Where the choice is stored, following the habits of each system.
pub fn language_file() -> Option<PathBuf> {
    let folder = |name: &str| env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let config = if cfg!(target_os = "macos") {
        folder("HOME")?.join("Library/Application Support")
    } else if cfg!(target_os = "windows") {
        folder("APPDATA")?
    } else {
        folder("XDG_CONFIG_HOME").or_else(|| folder("HOME").map(|home| home.join(".config")))?
    };
    Some(config.join("mkv-editor").join("language"))
}

/// The saved choice, or else the language of the system, or else English. Only one of the
/// `offered` languages is returned.
pub fn initial_language(file: Option<&Path>, offered: &[Lang]) -> Lang {
    let find = |name: &str| Lang::from_locale(name).filter(|l| offered.contains(l));
    file.and_then(|f| fs::read_to_string(f).ok())
        .and_then(|code| find(&code))
        .or_else(|| sys_locale::get_locales().find_map(|locale| find(&locale)))
        .unwrap_or_default()
}

pub fn save_language(file: &Path, lang: Lang) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, lang.code())
}
