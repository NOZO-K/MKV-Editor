//! Text search used by the "find / replace / filter" bar.

use std::ops::Range;

fn same_char(a: char, b: char, case_sensitive: bool) -> bool {
    a == b || (!case_sensitive && a.to_lowercase().eq(b.to_lowercase()))
}

/// Byte length of the match of `query` at the start of `text`, if any.
fn match_len(text: &str, query: &str, case_sensitive: bool) -> Option<usize> {
    let mut chars = text.char_indices();
    for q in query.chars() {
        let (_, c) = chars.next()?;
        if !same_char(c, q, case_sensitive) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(i, _)| i))
}

/// Non-overlapping occurrences of `query` in `text`, as byte ranges.
pub fn find(text: &str, query: &str, case_sensitive: bool) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    let mut pos = 0;
    while let Some(c) = text[pos..].chars().next() {
        match match_len(&text[pos..], query, case_sensitive) {
            Some(n) => {
                out.push(pos..pos + n);
                pos += n;
            }
            None => pos += c.len_utf8(),
        }
    }
    out
}

/// Replaces every occurrence; returns the new text and the number of replacements.
pub fn replace_all(text: &str, query: &str, replacement: &str, case_sensitive: bool) -> (String, usize) {
    let hits = find(text, query, case_sensitive);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for r in &hits {
        out.push_str(&text[last..r.start]);
        out.push_str(replacement);
        last = r.end;
    }
    out.push_str(&text[last..]);
    (out, hits.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_with_accents() {
        assert_eq!(find("Éclair, ÉCLAIR, éclair", "éclair", false).len(), 3);
        assert_eq!(find("Éclair, ÉCLAIR, éclair", "éclair", true).len(), 1);
        assert_eq!(replace_all("Ñandú, ÑANDÚ.", "ñandú", "ok", false), ("ok, ok.".to_string(), 2));
    }

    #[test]
    fn edge_cases() {
        assert!(find("abc", "", false).is_empty());
        assert!(find("ab", "abc", false).is_empty());
        assert_eq!(find("aaaa", "aa", false), vec![0..2, 2..4]);
        // A replacement containing the query must not loop.
        assert_eq!(replace_all("a a", "a", "aa", true).0, "aa aa");
    }
}
