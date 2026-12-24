//! The raw-text rule in front of every reader command (KIT-D217): a reader may be harmless only when each word it is
//! given is written so that what the program receives is what the text says. Words already stripped of quotes, escapes
//! and empty arguments cannot show that, so the lexer's raw words are read.

use std::sync::LazyLock;

use regex::Regex;

use crate::shell_lexer::{lex, LexOptions, Token, TokenKind};

use super::pattern;

const BRACKETS: [&str; 4] = ["[", "]", "[[", "]]"];
/// What makes an unquoted word more than its own text.
const SPECIAL: [char; 13] = ['\'', '"', '\\', '{', '}', '*', '?', '[', ']', '$', '`', '<', '>'];

static BRACED_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{[A-Za-z0-9_]+\}"));

/// The text between `quote` marks when `raw` is one whole quoted string.
fn inside(raw: &str, quote: char) -> Option<&str> {
    raw.strip_prefix(quote)?.strip_suffix(quote).filter(|held| !held.contains(quote))
}

/// Unquoted with nothing the shell reads into it, or one whole quoted string it leaves alone.
fn is_plain(raw: &str) -> bool {
    if let Some(held) = inside(raw, '\'') {
        return !held.is_empty();
    }
    if let Some(held) = inside(raw, '"') {
        return !held.is_empty() && !held.contains(['$', '`', '\\']);
    }
    !raw.is_empty() && (BRACKETS.contains(&raw) || !raw.contains(SPECIAL))
}

/// A glob, a `$` or a backslash in a word that cannot turn into an option: behind a plain path prefix, or after `--`.
fn is_bound_operand(raw: &str, after_dashes: bool) -> bool {
    let (held, quoted) = inside(raw, '"').map_or((raw, false), |held| (held, true));
    let held = BRACED_NAME.replace_all(held, "$$x");
    let refused = ['\'', '"', '`', '<', '>', '{', '}'];
    if held.starts_with('-') || held.contains(refused) || held.contains("$(") {
        return false;
    }
    if after_dashes {
        return true;
    }
    let prefix = held.find(['*', '?', '[', '$', '\\']).map_or("", |at| &held[..at]);
    // An unquoted expansion splits into more words, prefix or not.
    prefix.contains('/') && (quoted || !held.contains('$'))
}

/// The values of the words after `leader` in the segment `text`, redirect targets aside; `None` when one is not plain.
/// sed takes a glob or a `$` only after its script, awk nowhere.
pub(super) fn reader_args(text: &str, shell: &str, leader: &str, name: &str) -> Option<Vec<String>> {
    let tokens = lex(text, LexOptions::shell(shell)).tokens;
    if tokens.iter().any(|t| t.kind == TokenKind::Open && t.op.contains(['$', '`', '<', '>'])) {
        return None;
    }
    let mut words = tokens.iter().filter(|t: &&Token| t.kind == TokenKind::Word && !t.redirect);
    words.find(|t| t.value.trim_start_matches(['(', '{']) == leader)?;
    let sed = name.eq_ignore_ascii_case("sed");
    let awk = name.to_ascii_lowercase().ends_with("awk");
    let (mut after_dashes, mut operand_seen) = (false, false);
    let mut args = Vec::new();
    for word in words {
        let bound = || !awk && (!sed || operand_seen) && is_bound_operand(&word.raw, after_dashes);
        if !is_plain(&word.raw) && !bound() {
            return None;
        }
        after_dashes |= word.value == "--";
        operand_seen |= !word.value.starts_with('-');
        args.push(word.value.clone());
    }
    Some(args)
}
