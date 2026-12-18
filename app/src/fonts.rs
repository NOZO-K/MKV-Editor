//! System fonts for the scripts egui's own fonts lack.

use crate::i18n::Lang;
use eframe::egui;
use std::{fs, sync::Arc};

/// Fonts with simplified Chinese, most suitable first: (path, face in a collection).
const CHINESE: &[(&str, u32)] = &[
    ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
    ("/System/Library/Fonts/STHeiti Light.ttc", 0),
    ("C:\\Windows\\Fonts\\msyh.ttc", 0),
    ("C:\\Windows\\Fonts\\simsun.ttc", 0),
    // Noto Sans CJK holds one face per region: the third is simplified Chinese.
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 2),
    ("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 2),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 2),
    ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 2),
    ("/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc", 2),
    ("/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf", 0),
    ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
];

/// Fonts with Japanese: the same characters are drawn differently from the Chinese ones.
const JAPANESE: &[(&str, u32)] = &[
    ("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0),
    ("C:\\Windows\\Fonts\\YuGothR.ttc", 0),
    ("C:\\Windows\\Fonts\\meiryo.ttc", 0),
    ("C:\\Windows\\Fonts\\msgothic.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf", 0),
    ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
];

fn first(candidates: &[(&str, u32)]) -> Option<Arc<egui::FontData>> {
    candidates.iter().find_map(|&(path, index)| {
        let mut data = egui::FontData::from_owned(fs::read(path).ok()?);
        data.index = index;
        Some(Arc::new(data))
    })
}

/// The fonts found on this system (none by default).
#[derive(Default)]
pub struct Fonts {
    chinese: Option<Arc<egui::FontData>>,
    japanese: Option<Arc<egui::FontData>>,
}

impl Fonts {
    pub fn load() -> Self {
        Self { chinese: first(CHINESE), japanese: first(JAPANESE) }
    }

    /// Whether the interface can be shown in `lang`.
    pub fn supports(&self, lang: Lang) -> bool {
        match lang {
            Lang::Chinese => self.chinese.is_some(),
            Lang::Japanese => self.japanese.is_some(),
            _ => true,
        }
    }

    /// Adds them after egui's text fonts, the one matching `lang` first. They serve every
    /// language: subtitles and file names can be in any script. They come before egui's icon
    /// font, which holds icons at the places of some full-width punctuation, and after its emoji
    /// font, so that symbols such as ⚠ keep their look.
    pub fn install(&self, ctx: &egui::Context, lang: Lang) {
        let mut order = [("chinese", &self.chinese), ("japanese", &self.japanese)];
        if lang == Lang::Japanese {
            order.reverse();
        }
        let mut definitions = egui::FontDefinitions::default();
        for (name, data) in order {
            let Some(data) = data else { continue };
            definitions.font_data.insert(name.into(), data.clone());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                let list = definitions.families.entry(family).or_default();
                let icons = list.iter().position(|f| f == "emoji-icon-font");
                list.insert(icons.unwrap_or(list.len()), name.into());
            }
        }
        ctx.set_fonts(definitions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing character shows as an empty box. Skipped on systems without the fonts.
    #[test]
    fn the_system_fonts_hold_every_chinese_and_japanese_text() {
        let fonts = Fonts::load();
        for lang in [Lang::Chinese, Lang::Japanese] {
            if !fonts.supports(lang) {
                eprintln!("no font for {lang:?} on this system");
                continue;
            }
            let ctx = egui::Context::default();
            fonts.install(&ctx, lang);
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            let font = egui::FontId::proportional(14.0);
            // What is drawn for a character. `has_glyph` is not used: it reports every character of
            // the font that also draws the "missing" box as missing.
            let drawn = |c: char| {
                let galley = ctx.fonts_mut(|f| f.layout_no_wrap(c.to_string(), font.clone(), egui::Color32::WHITE));
                galley.rows[0].glyphs[0].uv_rect
            };
            let missing_box = drawn('\u{10fffd}'); // a private-use character no font holds
                                                   // Ideographs, kana and full-width punctuation: what only these fonts provide.
            let cjk = |c: &char| matches!(c, '\u{3000}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}');
            let missing: String = lang
                .all_texts()
                .chain([lang.native_name()])
                .flat_map(str::chars)
                .filter(cjk)
                .filter(|&c| drawn(c) == missing_box)
                .collect();
            assert!(missing.is_empty(), "{lang:?}: {missing}");
            // Full-width punctuation as wide as an ideograph: not an icon of an emoji font.
            let width = |c| ctx.fonts_mut(|f| f.glyph_width(&font, c));
            for c in ['！', '（', '？', '：'] {
                assert_eq!(width(c), width('国'), "{lang:?}: {c}");
            }
        }
    }
}
