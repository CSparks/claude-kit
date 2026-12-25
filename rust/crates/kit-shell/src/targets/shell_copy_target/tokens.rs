//! The tokens of a copy's argument text, redirects cut out, and bash's brace expansion of its words.

use std::sync::LazyLock;

use regex::Regex;

use crate::inert::shell_substitutions::substitution_end;
use crate::js::{self, u, SPACE_CLASS};
use crate::targets::pattern;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopyToken {
    pub v: String,
    pub quoted: bool,
    pub impure: bool,
    /// An unquoted glob character made it impure.
    pub glob: bool,
    /// Anything else made it impure.
    pub other: bool,
}

const GNU_UNQUOTED_SPECIAL: &str = "*?[]{}()$`\\!#";
const PS_UNQUOTED_SPECIAL: &str = "*?[]{}()$`,#@";
const GLOB_CHARS: &str = "*?[]";

#[derive(Default)]
struct Word {
    units: Vec<u16>,
    token: CopyToken,
}

#[derive(Default)]
struct Reader {
    out: Vec<CopyToken>,
    current: Option<Word>,
    drop_next: bool,
}

impl Reader {
    fn start(&mut self, quoted: bool) -> &mut Word {
        self.current.get_or_insert_with(|| Word { units: Vec::new(), token: CopyToken { quoted, ..CopyToken::default() } })
    }

    fn flush(&mut self) {
        let Some(mut word) = self.current.take() else { return };
        if self.drop_next {
            self.drop_next = false;
        } else {
            word.token.v = js::string(&word.units);
            self.out.push(word.token);
        }
    }

    // A word of digits or `&` right before a redirect is its descriptor; the word it names is dropped unless it is `&N`.
    fn redirect(&mut self, text: &[u16], at: usize) -> usize {
        let descriptor = |w: &Word| {
            !w.token.quoted
                && !w.units.is_empty()
                && (w.units == [u(b'&')] || w.units.iter().all(|&c| js::in_set(c, "0123456789")))
        };
        if self.current.as_ref().is_some_and(descriptor) {
            self.current = None;
        } else {
            self.flush();
        }
        let mut next = at + 1;
        if text.get(next) == Some(&text[at]) {
            next += 1;
        }
        let digit = |i: usize| text.get(i).is_some_and(|&c| js::in_set(c, "0123456789"));
        if text.get(next) == Some(&u(b'&')) && (digit(next + 1) || text.get(next + 1) == Some(&u(b'-'))) {
            let mut end = next + 2;
            while digit(next + 1) && digit(end) {
                end += 1;
            }
            next = end;
        } else {
            self.drop_next = true;
        }
        next
    }
}

/// The tokens of `text` with redirects cut out, and whether a quote never closes. A command substitution stays inside
/// its word.
pub fn tokenize(text: &str, powershell: bool) -> (Vec<CopyToken>, bool) {
    let special = if powershell { PS_UNQUOTED_SPECIAL } else { GNU_UNQUOTED_SPECIAL };
    let text = js::units(text);
    let mut reader = Reader::default();
    let mut quote = 0;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            } else if let Some(word) = reader.current.as_mut() {
                word.units.push(c);
                let next = text.get(i + 1).copied();
                let expands = js::in_set(c, "$`")
                    || next.is_some_and(|n| js::in_set(n, "$`"))
                    || (c == u(b'\\') && next.is_some_and(|n| js::in_set(n, "$`\"\\\n")));
                if quote == u(b'"') && expands {
                    word.token.impure = true;
                    word.token.other = true;
                }
            }
        } else if c == u(b'"') || c == u(b'\'') {
            reader.start(true);
            quote = c;
        } else if js::is_space_unit(c) {
            reader.flush();
        } else if let Some(end) = substitution_end(&text, i, powershell).filter(|&end| end > 0) {
            let word = reader.start(false);
            word.units.extend_from_slice(js::slice(&text, i, end));
            word.token.impure = true;
            word.token.other = true;
            i = end;
            continue;
        } else if c == u(b'>') || c == u(b'<') {
            i = reader.redirect(&text, i);
            continue;
        } else {
            let word = reader.start(false);
            word.units.push(c);
            if c >= 0x80 || js::in_set(c, special) || (c == u(b'~') && word.units.len() == 1) {
                word.token.impure = true;
                if js::in_set(c, GLOB_CHARS) {
                    word.token.glob = true;
                } else {
                    word.token.other = true;
                }
            }
        }
        i += 1;
    }
    reader.flush();
    (reader.out, quote != 0)
}

static BRACE_WORD: LazyLock<Regex> = LazyLock::new(|| {
    let outside = format!(r#"[^{SPACE_CLASS}'"{{}}$`\\]*"#);
    let plain = format!(r#"[^{SPACE_CLASS}'"{{}}$`\\,]*"#);
    pattern(&format!(r"^{outside}(?:\{{{plain}(?:,{plain})+\}}{outside})+$"))
});
static FIRST_GROUP: LazyLock<Regex> = LazyLock::new(|| pattern(r"\{([^{}]*)\}"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| pattern(&format!("[{SPACE_CLASS}]+")));

fn expand_word(word: &str, out: &mut Vec<String>) {
    let Some(group) = FIRST_GROUP.captures(word) else {
        out.push(word.to_string());
        return;
    };
    let (Some(all), Some(inside)) = (group.get(0), group.get(1)) else { return };
    for alternative in inside.as_str().split(',') {
        expand_word(&format!("{}{alternative}{}", &word[..all.start()], &word[all.end()..]), out);
    }
}

fn expanded(word: &str) -> String {
    if !BRACE_WORD.is_match(word) {
        return word.to_string();
    }
    let mut out = Vec::new();
    expand_word(word, &mut out);
    out.join(" ")
}

/// The argument text with each brace word expanded as bash does. Text holding a quote is left as is: its words cannot be
/// split safely, and stays unproven.
pub fn expand_braces(text: &str) -> String {
    if text.contains(['\'', '"']) {
        return text.to_string();
    }
    let mut out = String::new();
    let mut from = 0;
    for space in SPACES.find_iter(text) {
        out.push_str(&expanded(&text[from..space.start()]));
        out.push_str(space.as_str());
        from = space.end();
    }
    out.push_str(&expanded(&text[from..]));
    out
}
