//! The per-shell reading rules and the reason names the lexer marks.

use crate::js::{is_word_unit, u};

pub mod reason {
    pub const DOLLAR: &str = "a $' or $\" string";
    pub const TYPOGRAPHIC: &str = "a typographic quote PowerShell reads as a quote";
    pub const ESCAPE: &str = "an escape character before a quote";
    pub const TEXT_QUOTE: &str = "a single quote cmd reads as text";
    pub const UNCLOSED: &str = "a quote that never closes";
    pub const QUOTE_IN_SUBSTITUTION: &str = "a quote inside a substitution inside double quotes";
    pub const HERE_STRING: &str = "a PowerShell here-string under a shell that may not read one";
    pub const QUOTED_SUBSTITUTION: &str = "a substitution inside double quotes";
    pub const GROUP_COMMENT: &str = "a comment or heredoc inside a group";
    pub const CASE_STATEMENT: &str = "a case statement";
    pub const UNCLOSED_SUBSTITUTION: &str = "a substitution that never closes";
    pub const UNKNOWN_ESCAPE: &str = "an escape character of an unknown shell";
}

/// The reasons that make a line's quoting ambiguous, first found by this order.
pub const AMBIGUOUS: [&str; 9] = [
    reason::DOLLAR, reason::TYPOGRAPHIC, reason::ESCAPE, reason::TEXT_QUOTE, reason::UNCLOSED,
    reason::QUOTE_IN_SUBSTITUTION, reason::HERE_STRING, reason::UNCLOSED_SUBSTITUTION, reason::CASE_STATEMENT,
];

/// The reserved words of bash that a command follows.
pub(crate) const COMMAND_WORDS: [&str; 10] = ["if", "then", "elif", "else", "while", "until", "do", "time", "!", "{"];

/// The Unicode single and double quotes PowerShell reads as quote characters.
pub fn is_typographic_quote(unit: u16) -> bool {
    (0x2018..=0x201E).contains(&unit)
}

/// A hash after one of these (a word character, `$` or `{`) is part of a word.
pub fn is_plain_hash_lead(unit: u16) -> bool {
    is_word_unit(unit) || unit == u(b'$') || unit == u(b'{')
}

/// True when a typographic quote may be a quote: PowerShell reads it as one, and an unnamed shell may be PowerShell.
pub fn reads_typographic_quote(shell: &str) -> bool {
    shell == "powershell" || shell.is_empty()
}

pub struct Rules {
    pub escape: Option<u8>,
    pub quotes: &'static str,
    pub in_double: bool,
    pub backtick: bool,
    pub subs: bool,
    pub ops: &'static str,
    pub flags: &'static str,
    pub ansi: bool,
    pub doubled: bool,
    pub here_strings: bool,
    pub mark_here_strings: bool,
    pub block_comments: bool,
    pub legacy: bool,
    pub text_quote: Option<u8>,
    pub separators: &'static str,
}

const NONE: Rules = Rules {
    escape: None, quotes: "", in_double: false, backtick: false, subs: false, ops: "", flags: "", ansi: false,
    doubled: false, here_strings: false, mark_here_strings: false, block_comments: false, legacy: false,
    text_quote: None, separators: "",
};

const BASH: Rules = Rules {
    escape: Some(b'\\'), quotes: "\"'", in_double: true, backtick: true, subs: true, ops: ";|&\n", flags: "`",
    ansi: true, ..NONE
};
const POWERSHELL: Rules = Rules {
    escape: Some(b'`'), quotes: "\"'", in_double: true, subs: true, ops: ";|&\n", flags: "`\\", doubled: true,
    here_strings: true, block_comments: true, ..NONE
};
const CMD: Rules = Rules { escape: Some(b'^'), quotes: "\"", ops: "|&\n", flags: "`", text_quote: Some(b'\''), ..NONE };
const UNKNOWN: Rules = Rules {
    quotes: "\"'", backtick: true, subs: true, ops: ";|&\n", legacy: true, here_strings: true,
    mark_here_strings: true, block_comments: true, ..NONE
};
const BLIND: Rules = Rules { ops: ";|&\n", separators: "\"'`()<>", ..NONE };

pub fn rules_for(shell: &str, blind: bool) -> &'static Rules {
    match (blind, shell) {
        (true, _) => &BLIND,
        (_, "bash") => &BASH,
        (_, "powershell") => &POWERSHELL,
        (_, "cmd") => &CMD,
        _ => &UNKNOWN,
    }
}
