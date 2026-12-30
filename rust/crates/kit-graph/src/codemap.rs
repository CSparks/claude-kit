//! A hand-written map of the code against the files there are: what it leaves out, and what it names that is gone.

use std::sync::LazyLock;

use kit_store::js::regex;
use regex::Regex;

use crate::extract::{extension, extensions};

static QUOTED: LazyLock<Regex> = LazyLock::new(|| regex("`([^`]+)`"));

/// A path as a map may write it: whole, its last part, without its first folders, a folder, or with `*`.
struct Token<'a> {
    text: &'a str,
    pattern: Option<Regex>,
}

impl<'a> Token<'a> {
    fn new(text: &'a str) -> Token<'a> {
        let pattern = text.contains('*').then(|| text.split('*').map(regex::escape).collect::<Vec<_>>().join(".*"));
        Token { text, pattern: pattern.and_then(|pattern| Regex::new(&format!("^{pattern}$")).ok()) }
    }

    fn names(&self, path: &str) -> bool {
        let last = path.rsplit('/').next().unwrap_or(path);
        if let Some(pattern) = &self.pattern {
            return pattern.is_match(path) || pattern.is_match(last);
        }
        let text = self.text;
        path == text || last == text || path.ends_with(&format!("/{text}")) || path.starts_with(&format!("{text}/")) || path.contains(&format!("/{text}/"))
    }
}

pub struct Checked {
    pub undocumented: Vec<String>,
    pub stale: Vec<String>,
}

pub fn check(map: &str, paths: &[&str]) -> Checked {
    let tokens: Vec<Token> = QUOTED
        .captures_iter(map)
        .filter_map(|found| found.get(1))
        .map(|text| text.as_str().trim())
        .filter(|text| text.contains(['/', '.']) && !text.contains(' '))
        .map(|text| Token::new(text.strip_suffix('/').unwrap_or(text)))
        .collect();
    let is_gone = |token: &&Token| {
        let is_code = extensions().any(|known| known == extension(token.text));
        token.pattern.is_none() && is_code && !paths.iter().any(|path| token.names(path))
    };
    Checked {
        undocumented: paths.iter().filter(|path| !tokens.iter().any(|token| token.names(path))).map(|path| (*path).to_string()).collect(),
        stale: tokens.iter().filter(is_gone).map(|token| token.text.to_string()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_is_held_against_the_files() {
        let told = check("See `src/a.rs`, `lib/`, `*.ts`, `gone.rs` and `a word.rs`.", &["src/a.rs", "lib/x.go", "web/b.ts", "web/c.py"]);
        assert_eq!((told.undocumented, told.stale), (vec!["web/c.py".to_string()], vec!["gone.rs".to_string()]));
    }
}
