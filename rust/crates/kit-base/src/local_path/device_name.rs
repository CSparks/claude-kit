//! File names that Windows opens as a device wherever they stand.

const NAMED: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
const NUMBERED: [&str; 2] = ["COM", "LPT"];
/// The superscript digits count as the plain ones.
const NUMBERS: &str = "123456789\u{b9}\u{b2}\u{b3}";

/// Whether one part of a path is a device: an extension, a `:stream` and spaces before them change nothing.
pub fn is_device_name(part: &str) -> bool {
    let stem = part.split(['.', ':']).next().unwrap_or("").trim_end().to_ascii_uppercase();
    let is_numbered = |prefix: &&str| {
        let mut rest = stem.strip_prefix(*prefix).unwrap_or("").chars();
        rest.next().is_some_and(|digit| NUMBERS.contains(digit)) && rest.next().is_none()
    };
    NAMED.contains(&stem.as_str()) || NUMBERED.iter().any(|prefix| is_numbered(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_known_in_every_spelling() {
        for name in ["CON", "nul", "Com1", "LPT9", "COM\u{b9}", "lpt\u{b3}.txt", "nul.tar.gz", "aux ", "con  .txt", "NUL:", "nul:stream", "conin$", "PRN."] {
            assert!(is_device_name(name), "{name}");
        }
        for name in ["", "console.js", "com", "COM0", "com10", "null", "a.con", "lpt", "C:", ".nul"] {
            assert!(!is_device_name(name), "{name}");
        }
    }
}
