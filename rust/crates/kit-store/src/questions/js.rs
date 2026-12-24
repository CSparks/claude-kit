//! JavaScript string behaviour the modules of this folder share; patterns are `crate::js`'s.

use kit_base::jstext;

/// `text.replace(/\s+/g, " ")`.
pub fn collapse_space(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for c in text.chars() {
        let space = jstext::is_space(c);
        if !space {
            out.push(c);
        } else if !in_space {
            out.push(' ');
        }
        in_space = space;
    }
    out
}

/// `text.split(/\s+/).filter(Boolean)`.
pub fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(jstext::is_space).filter(|word| !word.is_empty())
}

/// `text.slice(0, units)`, by UTF-16 units.
pub fn utf16_prefix(text: &str, units: usize) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(units).collect::<Vec<u16>>())
}

pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}
