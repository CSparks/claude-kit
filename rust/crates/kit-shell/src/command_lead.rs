//! Which word leads a shell command once wrappers and grouping words are skipped.

use kit_base::kit_command::WRAPPERS;

use crate::js;
use crate::shell_options::unescaped;

const RESERVED: [&str; 8] = ["!", "if", "then", "else", "elif", "do", "while", "until"];
const PREFIX_KEYWORDS: [&str; 9] = ["!", "if", "then", "else", "elif", "do", "while", "until", "{"];

/// How many of the first words of a segment only group or introduce its command (`} else { git`).
pub fn group_words<S: AsRef<str>>(words: &[S]) -> usize {
    words.iter().take_while(|word| matches!(word.as_ref(), "{" | "}" | "&") || RESERVED.contains(&word.as_ref())).count()
}

/// The bare command name: directory and `.exe`, `.bat` or `.cmd` removed.
pub fn command_name(word: &str) -> String {
    let name = js::drop_path(word);
    let cut = name.len().saturating_sub(4);
    let tail = &name.as_bytes()[cut..];
    let extension = [".exe", ".bat", ".cmd"].iter().any(|ext| tail.eq_ignore_ascii_case(ext.as_bytes()));
    if extension { name[..cut].to_string() } else { name.into_owned() }
}

/// The byte length of an env assignment at the start of `text`, when a space follows it.
fn assignment(text: &str) -> Option<usize> {
    let name = text.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
    if name == 0 || text.as_bytes()[0].is_ascii_digit() || text.as_bytes().get(name) != Some(&b'=') {
        return None;
    }
    let mut at = name + 1;
    while let Some(c) = text[at..].chars().next() {
        if c == '"' || c == '\'' {
            let Some(close) = text[at + 1..].find(c) else { break };
            at += close + 2;
        } else if js::is_space(c) {
            break;
        } else {
            at += c.len_utf8();
        }
    }
    text[at..].chars().next().is_some_and(js::is_space).then_some(at)
}

/// The byte length of the one thing at the start of `text` that may stand before a command word.
fn prefix(text: &str) -> Option<usize> {
    let spaces = text.len() - text.trim_start_matches(js::is_space).len();
    if spaces > 0 {
        return Some(spaces);
    }
    let keyword = PREFIX_KEYWORDS
        .iter()
        .find(|k| text.strip_prefix(**k).is_some_and(|rest| rest.chars().next().is_some_and(js::is_space)));
    if let Some(keyword) = keyword {
        return Some(keyword.len());
    }
    let parens = text.len() - text.trim_start_matches('(').len();
    if parens > 0 {
        return Some(parens);
    }
    assignment(text)
}

/// The segment text from its command word on: compound-command keywords, grouping and env assignments cut.
pub fn from_command_word(text: &str) -> &str {
    let mut rest = text;
    while let Some(length) = prefix(rest) {
        rest = &rest[length..];
    }
    rest
}

/// Positional words a wrapper takes before its command, none when an option appears and `flag_replaces` is set.
#[derive(Clone, Copy, Debug)]
pub struct Operands {
    pub name: &'static str,
    pub count: usize,
    pub flag_replaces: bool,
}

/// What widens the walk for a caller that must not be fooled by a wrapper it does not know.
#[derive(Clone, Copy, Default)]
pub struct WalkOptions<'a> {
    /// More wrapper names, asked with the bare command name.
    pub extra_wrapper: Option<&'a dyn Fn(&str) -> bool>,
    pub operands: &'a [Operands],
    /// A `--` after a wrapper ends its options.
    pub strict: bool,
}

/// `^\d+(?:\.\d+)?[smhd]?$`.
fn is_number(word: &str) -> bool {
    let word = word.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(word);
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    match word.split_once('.') {
        Some((whole, part)) => digits(whole) && digits(part),
        None => digits(word),
    }
}

/// The command name a word reads as with its escapes resolved, when that differs from [`command_name`].
pub fn escaped_name(word: &str) -> Option<String> {
    unescaped(word).map(|plain| command_name(&plain))
}

fn is_wrapper(name: &str) -> bool {
    WRAPPERS.iter().any(|w| name.eq_ignore_ascii_case(w))
}

fn walk<S: AsRef<str>>(
    words: &[S],
    matches: &mut dyn FnMut(&str, &[S]) -> bool,
    options: &WalkOptions,
    stop_at_command: bool,
) -> Option<usize> {
    let mut wrapped = false;
    let mut after_flag = false;
    let mut owed = 0;
    let mut owed_unless_flag = false;
    for (i, word) in words.iter().enumerate() {
        let word = word.as_ref();
        let mut name = command_name(word);
        if matches(&name, &words[i + 1..]) {
            return Some(i);
        }
        // Either reading may be the command: the path reading, or the one with its escapes resolved.
        if let Some(plain) = escaped_name(word) {
            if matches(&plain, &words[i + 1..]) {
                return Some(i);
            }
            if is_wrapper(&plain) {
                name = plain;
            }
        }
        if RESERVED.contains(&word) {
            continue;
        }
        if options.strict && wrapped && word == "--" {
            after_flag = false;
            continue;
        }
        let wrapper = is_wrapper(&name) || options.extra_wrapper.is_some_and(|extra| extra(&name));
        let flag = wrapped && word.starts_with('-');
        let value = wrapped && (after_flag || is_number(word));
        if flag && owed_unless_flag {
            owed = 0;
        }
        let operand = wrapped && !flag && !value && owed > 0;
        if !wrapper && !crate::data_command::is_env_assignment(word) && !flag && !value && !operand {
            return stop_at_command.then_some(i);
        }
        if operand {
            owed -= 1;
        }
        if wrapper {
            let lower = name.to_lowercase();
            let taken = options.operands.iter().find(|o| o.name == lower);
            owed += taken.map_or(0, |o| o.count);
            owed_unless_flag = taken.is_some_and(|o| o.flag_replaces);
        }
        wrapped |= wrapper;
        after_flag = flag;
    }
    None
}

/// The index of the first word `matches(name, rest)` accepts, found past wrappers (`sudo -u root`, `env A=1`,
/// `timeout 5`) and grouping words; `None` when another command leads.
pub fn lead_index<S: AsRef<str>>(
    words: &[S],
    mut matches: impl FnMut(&str, &[S]) -> bool,
    options: &WalkOptions,
) -> Option<usize> {
    walk(words, &mut matches, options, false)
}

/// The index of the command a segment runs: the first word past wrappers, assignments, options and their values; `None`
/// when only those stand.
pub fn command_word_index<S: AsRef<str>>(words: &[S], options: &WalkOptions) -> Option<usize> {
    walk(words, &mut |_, _| false, options, true)
}
