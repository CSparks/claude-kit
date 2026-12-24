//! What several session hooks share. One module per JavaScript file under `hooks/`.

pub mod blocks_hit;
pub mod rule_block;

/// The characters JavaScript's `\s` matches, for use inside a character class.
pub(crate) const JS_SPACE: &str = r"\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";
