//! `$NAME` and `${NAME}` replaced by their assigned literal wherever the shell would expand them to exactly that.

use super::{is_powershell, Values};
use crate::js::{self, u};

/// `\w@%+=:,./~-`, not opening with `~`: a value the shell neither splits nor globs.
fn plain_value(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('~')
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./~-".contains(&b))
}

/// What may follow a PowerShell variable for it to expand to its value alone.
fn powershell_word_end(unit: u16) -> bool {
    js::is_space_unit(unit) || js::in_set(unit, "/\\\"';|&),")
}

/// The unit index just past the variable name that starts at `from`.
fn name_end(text: &[u16], from: usize) -> usize {
    let starts = text.get(from).is_some_and(|&c| js::is_word_unit(c) && !(u(b'0')..=u(b'9')).contains(&c));
    if !starts {
        return from;
    }
    from + text[from..].iter().take_while(|&&c| js::is_word_unit(c)).count()
}

/// In PowerShell the variable must end its word or meet a path separator.
pub fn expand_variables(text: &str, values: Option<&Values>, shell: &str) -> String {
    let Some(values) = values.filter(|v| !v.is_empty()) else { return text.to_string() };
    let power = is_powershell(shell);
    let escape = if power { u(b'`') } else { u(b'\\') };
    let src = js::units(text);
    let mut out: Vec<u16> = Vec::with_capacity(src.len());
    let mut quote = 0u16;
    let mut i = 0;
    while i < src.len() {
        let ch = src[i];
        if quote != u(b'\'') && ch == escape && i + 1 < src.len() {
            out.extend_from_slice(&src[i..i + 2]);
            i += 2;
            continue;
        }
        if ch == u(b'"') || ch == u(b'\'') {
            if quote == 0 {
                quote = ch;
            } else if quote == ch {
                quote = 0;
            }
        } else if ch == u(b'$') && quote != u(b'\'') {
            let braced = js::is(&src, i + 1, b'{');
            let start = i + if braced { 2 } else { 1 };
            let end = name_end(&src, start);
            let name = js::string(js::slice(&src, start, end));
            let closed = if braced { js::is(&src, end, b'}') } else { !(power && js::is(&src, end, b':')) };
            let after = if braced { end + 1 } else { end };
            let ends = !power || src.get(after).is_none_or(|&c| powershell_word_end(c));
            let value = if !name.is_empty() && closed && ends {
                values.get(&if power { name.to_ascii_lowercase() } else { name })
            } else {
                None
            };
            if let Some(value) = value.filter(|v| quote == u(b'"') || plain_value(v)) {
                out.extend(value.encode_utf16());
                i = after;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    js::string(&out)
}
