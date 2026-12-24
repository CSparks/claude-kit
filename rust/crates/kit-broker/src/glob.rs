//! The glob dialect of the broker's config (scripts/broker/glob.mjs): `**/`, `**`, `*`, `?`, `/`-separated.

use regex::Regex;

const SPECIAL: &str = ".+^${}()|[]\\";
const ANY: &str = r"[^\n\r\u{2028}\u{2029}]*";
const PLANE_16: u32 = 0x10_0000;

/// One `char` per UTF-16 unit, so `?` covers half of an astral character as it does in JavaScript. A surrogate is
/// carried in plane 16, which no unit of real text reaches unsplit.
fn units(text: &str) -> String {
    text.encode_utf16()
        .filter_map(|u| char::from_u32(u32::from(u)).or_else(|| char::from_u32(PLANE_16 + u32::from(u))))
        .collect()
}

fn source(glob: &str) -> String {
    let glob: Vec<char> = units(glob).chars().collect();
    let mut re = String::from("^");
    let mut i = 0;
    while i < glob.len() {
        let c = glob[i];
        if c == '*' && glob.get(i + 1) == Some(&'*') {
            if glob.get(i + 2) == Some(&'/') {
                re.push_str(&format!("(?:{ANY}/)?"));
                i += 2;
            } else {
                re.push_str(ANY);
                i += 1;
            }
        } else if c == '*' {
            re.push_str("[^/]*");
        } else if c == '?' {
            re.push_str("[^/]");
        } else {
            if SPECIAL.contains(c) {
                re.push('\\');
            }
            re.push(c);
        }
        i += 1;
    }
    re.push('$');
    re
}

/// A compiled glob. A configured glob too large to compile matches nothing.
pub struct Glob(Option<Regex>);

impl Glob {
    pub fn new(glob: &str) -> Glob {
        Glob(Regex::new(&source(glob)).ok())
    }

    pub fn is_match(&self, path: &str) -> bool {
        self.0.as_ref().is_some_and(|re| re.is_match(&units(path)))
    }
}

pub fn matches_any<S: AsRef<str>>(globs: &[S], path: &str) -> bool {
    globs.iter().any(|glob| Glob::new(glob.as_ref()).is_match(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_and_marks_follow_the_dialect() {
        for (glob, path, hit) in [
            ("**/*.rs", "a.rs", true),
            ("**/*.rs", "a/b/c.rs", true),
            ("*.rs", "a/c.rs", false),
            ("crates/**", "crates/a/b", true),
            ("a?c", "abc", true),
            ("a?c", "a/c", false),
            ("a?c", "a\u{1F600}c", false),
            ("a??c", "a\u{1F600}c", true),
            ("a.(b)+[c]{d}|$^", "a.(b)+[c]{d}|$^", true),
            ("a.c", "abc", false),
        ] {
            assert_eq!(matches_any(&[glob], path), hit, "{glob} {path}");
        }
    }
}
