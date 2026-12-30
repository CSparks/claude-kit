//! The words of a command line, read as far as finding the kit's program needs.

use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Quoting {
    Read,
    /// A quote is a character like any other.
    Ignored,
}

/// A program of the kit that runs a command under its own name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// `kit <command>`.
    Kit,
    /// `kit-build [options] cargo`.
    Build,
    /// `kit-q`, which is `q`.
    Search,
}

/// How the folders of the kit's checkout and of its published copies start.
const KIT_FOLDER: &str = "claude-kit";
const EXTENSIONS: [&str; 5] = [".exe", ".cmd", ".bat", ".ps1", ".com"];

/// The quote that opens at `at` and its byte length: `"`, `'`, or `\"` inside a text that is quoted itself.
fn quote_at(text: &str, at: usize) -> Option<&str> {
    ["\\\"", "\"", "'"].into_iter().find(|quote| text[at..].starts_with(quote))
}

/// Where the text quoted by the quote at `at` closes, before `end`: the start of the closing quote.
fn closing(text: &str, at: usize, end: usize, quote: &str) -> Option<usize> {
    let mut from = at + quote.len();
    loop {
        let found = from + text[from..end].find(quote)?;
        if quote != "\"" || !text[..found].ends_with('\\') || text[..found].ends_with("\\\\") {
            return Some(found);
        }
        from = found + quote.len();
    }
}

/// The end of the word at `at`. With `escapes` a backtick between two letters belongs to it.
pub fn word_end(text: &str, at: usize, end: usize, quoting: Quoting, escapes: bool) -> usize {
    let mut i = at;
    while i < end {
        let Some(c) = text[i..end].chars().next() else { break };
        if let Some(quote) = quote_at(&text[..end], i).filter(|_| quoting == Quoting::Read) {
            i = closing(text, i, end, quote).unwrap_or(i) + quote.len();
            continue;
        }
        let between = || {
            let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            letter(text[at..i].chars().next_back()) && letter(text[i + 1..end].chars().next())
        };
        if c.is_whitespace() || matches!(c, ';' | '|' | '&' | '(' | ')') || c == '`' && !(escapes && between()) {
            break;
        }
        i += c.len_utf8();
    }
    i
}

/// The texts inside the quotes of the word at `word` that hold commands: a substitution in double quotes, or with
/// `runs_text` the whole.
pub fn spans(text: &str, word: Range<usize>, runs_text: bool) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut i = word.start;
    while i < word.end {
        let close = quote_at(&text[..word.end], i).and_then(|quote| Some((quote, closing(text, i, word.end, quote)?)));
        let Some((quote, close)) = close else {
            i += text[i..].chars().next().map_or(1, char::len_utf8);
            continue;
        };
        let body = i + quote.len()..close;
        let inner = &text[body.clone()];
        if runs_text {
            out.push(body);
        } else if let Some(at) = inner.find("$(").into_iter().chain(inner.find('`')).min().filter(|_| quote != "'") {
            out.push(body.start + at..close);
        }
        i = close + quote.len();
    }
    out
}

fn base(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    EXTENSIONS.iter().find_map(|extension| name.strip_suffix(extension)).unwrap_or(&name).to_string()
}

fn unquoted(word: &str) -> String {
    word.replace("\\\"", "\"").replace(['"', '\'', '`', '^'], "")
}

/// The command a word names: folder, extension, quotes and case left out.
pub fn name_of(word: &str) -> String {
    base(&unquoted(word).replace('\\', "/"))
}

/// The program of the kit a word names, a backslash read as a separator or as an escape, and the folder it is in when that
/// is not the kit's own.
pub fn program(word: &str) -> Option<(Program, String)> {
    let paired = ['"', '\''].iter().all(|&quote| word.matches(quote).count() % 2 == 0);
    if !paired {
        return None;
    }
    let plain = unquoted(word);
    [plain.replace('\\', "/"), plain.replace('\\', "")].iter().find_map(|path| {
        let found = match base(path).as_str() {
            "kit" => Program::Kit,
            "kit-build" => Program::Build,
            "kit-q" => Program::Search,
            _ => return None,
        };
        Some((found, foreign_folder(path)))
    })
}

/// The folder of `path` in the letters every reader takes as one word, "" for none and for the `bin` of a kit.
fn foreign_folder(path: &str) -> String {
    let Some((folder, _)) = path.rsplit_once('/') else { return String::new() };
    let is_own = folder.split('/').any(|part| part.starts_with(KIT_FOLDER)) && folder.ends_with("/bin");
    if is_own {
        return String::new();
    }
    let kept = folder.chars().filter(|c| c.is_alphanumeric() || matches!(c, '/' | ':' | '.' | '_' | '-' | '$' | '~'));
    format!("{}/", kept.collect::<String>())
}

fn is_variable(name: &str) -> bool {
    !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `NAME=value`.
pub fn assignment(word: &str) -> Option<(&str, &str)> {
    word.split_once('=').map(|(name, value)| (name.trim_end_matches('+'), value)).filter(|(name, _)| is_variable(name))
}

/// PowerShell's `$name = `, with the byte length up to the value.
pub fn variable_assignment(text: &str) -> Option<(&str, usize)> {
    let rest = text.strip_prefix('$')?;
    let length = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | ':')))?;
    let after = rest[length..].trim_start_matches([' ', '\t']);
    let value = after.strip_prefix('=').or_else(|| after.strip_prefix("+=")).filter(|value| !value.starts_with('='))?;
    let name = &rest[..length];
    Some((name, text.len() - value.len())).filter(|_| !name.is_empty())
}

/// A number, with the unit `timeout` takes.
pub fn is_number(word: &str) -> bool {
    let digits = word.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(word);
    digits.starts_with(|c: char| c.is_ascii_digit()) && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
}
