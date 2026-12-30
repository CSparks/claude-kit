//! The arguments of `q code|sym|file` (`parseCodeArgs`, scripts/code-index-query.mjs).

use std::rc::Rc;

use kit_store::dispatch::code_index_extract::langs_of_token;
use kit_store::js::number;

use crate::filter::is_glob;
use crate::js_pattern::{translate, Options, Refused};

pub const DEFAULT_LIMIT: f64 = 40.0;

/// Which files a `--test` or `--not-test` keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tests {
    Only,
    None,
}

pub type PathTest = Rc<dyn Fn(&str) -> bool>;

#[derive(Clone, Default)]
pub struct Flags {
    pub before: i64,
    pub after: i64,
    /// The most hits shown; 0 or no number shows all.
    pub limit: f64,
    pub kinds: Option<Vec<String>>,
    pub types: Option<Vec<String>>,
    pub langs: Option<Vec<String>>,
    /// The one `--path`; none when it holds a wildcard or there are several, which are then in `any_paths`.
    pub path: Option<String>,
    pub paths: Vec<String>,
    pub any_paths: Option<Vec<String>>,
    /// The word after the last `--path` value, unless it is an option.
    pub path_next: Option<String>,
    pub not_paths: Vec<String>,
    pub globs: Vec<String>,
    pub unknown: Vec<String>,
    pub project: Option<String>,
    pub dir: Option<String>,
    pub repo: Option<String>,
    pub rev: Option<String>,
    pub regex: bool,
    pub multiline: bool,
    pub ignore_case: bool,
    pub word: bool,
    pub legacy: bool,
    pub clean_room: bool,
    pub tests: Option<Tests>,
    pub fuzzy: bool,
    pub files_only: bool,
    pub only: bool,
    pub count: bool,
    /// True for a path a clean-room search keeps back.
    pub closed: Option<PathTest>,
}

const VALUE_FLAGS: &[&str] = &[
    "--kind", "--lang", "--path", "--not-path", "--glob", "-g", "--include", "--type", "--limit", "--project", "--dir", "--repo", "--rev", "-C", "-A", "-B",
];
/// The value flags that may carry their value after `=`.
const ATTACHED: &[&str] =
    &["--kind", "--lang", "--path", "--not-path", "--glob", "--include", "--type", "--limit", "--project", "--dir", "--repo", "--rev"];
/// Habits from grep that this search has always.
const GREP_HABITS: &[&str] = &["-n", "--line-number", "-r", "-R", "--recursive", "-H", "--with-filename", "--no-heading", "--color=never", "-s"];
/// What a flag at the end of the line has for a value.
const NO_VALUE: &str = "undefined";

fn is_line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `-B2` and `--lang=rust` as `-B 2` and `--lang rust`.
fn split_attached(args: &[String]) -> Vec<String> {
    let split = |arg: &String| -> Option<[String; 2]> {
        if let Some(count) = ["-A", "-B", "-C"].iter().find(|flag| arg.starts_with(**flag)) {
            let digits = &arg[count.len()..];
            return (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| [count.to_string(), digits.to_string()]);
        }
        let (name, value) = arg.split_once('=')?;
        (ATTACHED.contains(&name) && !value.contains(is_line_end)).then(|| [name.to_string(), value.to_string()])
    };
    args.iter().flat_map(|arg| split(arg).map_or_else(|| vec![arg.clone()], Vec::from)).collect()
}

/// An option name, with or without a value; text with spaces or pattern characters after a dash is search text.
fn is_flag_shaped(arg: &str) -> bool {
    let Some(name) = arg.strip_prefix("--").or_else(|| arg.strip_prefix('-')) else { return false };
    let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(name.len());
    let rest = &name[end..];
    name.starts_with(|c: char| c.is_ascii_alphabetic()) && (rest.is_empty() || (rest.starts_with('=') && !rest.contains(is_line_end)))
}

pub fn clean_path(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    slashed.strip_prefix("./").unwrap_or(&slashed).to_string()
}

fn list(value: &str) -> Vec<String> {
    value.split(',').map(str::to_string).collect()
}

fn count(value: &str) -> i64 {
    let n = number(value);
    if n.is_nan() { 0 } else { n as i64 }
}

impl Flags {
    pub fn new() -> Flags {
        Flags { limit: DEFAULT_LIMIT, ..Flags::default() }
    }

    /// The one `--path` when it names something.
    pub fn one_path(&self) -> Option<&str> {
        self.path.as_deref().filter(|path| !path.is_empty())
    }

    /// Has `shown` reached the limit.
    pub fn is_full(&self, shown: usize) -> bool {
        self.has_limit() && shown as f64 >= self.limit
    }

    pub fn has_limit(&self) -> bool {
        self.limit != 0.0 && !self.limit.is_nan()
    }

    /// `slice(0, limit)` of rows that many long.
    pub fn kept(&self, rows: usize) -> usize {
        match (self.has_limit(), self.limit < 0.0) {
            (false, _) => rows,
            (true, true) => rows.saturating_sub(-self.limit as usize),
            (true, false) => rows.min(self.limit as usize),
        }
    }

    fn add_path(&mut self, value: String, next: Option<&String>) {
        self.path_next = next.filter(|next| !next.starts_with('-')).cloned();
        self.paths.push(value.clone());
        let is_one_place = self.paths.len() == 1 && !is_glob(&value);
        self.path = is_one_place.then_some(value);
        self.any_paths = (!is_one_place).then(|| self.paths.clone());
    }

    fn take_value(&mut self, flag: &str, value: &str, next: Option<&String>) {
        match flag {
            "--kind" => self.kinds = Some(list(value)),
            "--type" => self.types = Some(list(value)),
            "--lang" => self.langs = Some(value.split(',').flat_map(langs_of_token).collect()),
            "--path" => self.add_path(clean_path(value), next),
            "--not-path" => self.not_paths.push(clean_path(value)),
            "--glob" | "-g" | "--include" => self.globs.push(match value.strip_prefix('!') {
                Some(dropped) => format!("!{}", clean_path(dropped)),
                None => clean_path(value),
            }),
            "--project" => self.project = Some(value.to_string()),
            "--dir" => self.dir = Some(value.to_string()),
            "--repo" => self.repo = Some(value.to_string()),
            "--rev" => self.rev = Some(value.to_string()),
            "--limit" => self.limit = number(value),
            "-A" => self.after = count(value),
            "-B" => self.before = count(value),
            _ => (self.before, self.after) = (count(value), count(value)),
        }
    }

    /// Sets the switch `arg` names; false when it names none.
    fn switch(&mut self, arg: &str) -> bool {
        match arg {
            "--regex" | "-E" => self.regex = true,
            "--multiline" | "-U" => (self.multiline, self.regex) = (true, true),
            "-i" => self.ignore_case = true,
            "-w" => self.word = true,
            "--legacy" => self.legacy = true,
            "--clean-room" => self.clean_room = true,
            "--test" | "--tests" => self.tests = Some(Tests::Only),
            "--not-test" | "--not-tests" => self.tests = Some(Tests::None),
            "--fuzzy" => self.fuzzy = true,
            "--exact" => self.fuzzy = false,
            "-l" => self.files_only = true,
            "-o" => self.only = true,
            "-c" => self.count = true,
            _ => return GREP_HABITS.contains(&arg),
        }
        true
    }
}

/// The search text and the options of a command line. A lone `--` makes the next word search text whatever it starts with.
pub fn parse(raw: &[String]) -> (String, Flags) {
    let args = split_attached(raw);
    let mut flags = Flags::new();
    let mut words: Vec<String> = Vec::new();
    let mut at = 0;
    while at < args.len() {
        let arg = args[at].as_str();
        let next = args.get(at + 1);
        at += 1;
        if let ("--", Some(next)) = (arg, next) {
            words.push(next.clone());
            at += 1;
        } else if arg == "--repo" && next.is_none_or(|next| next.starts_with('-')) {
            // A bare `--repo` is the repo the caller stands in.
        } else if VALUE_FLAGS.contains(&arg) {
            flags.take_value(arg, next.map_or(NO_VALUE, String::as_str), args.get(at + 1));
            at += 1;
        } else if flags.switch(arg) {
        } else if is_flag_shaped(arg) {
            flags.unknown.push(arg.to_string());
        } else {
            words.push(arg.to_string());
        }
    }
    // With no other text, one option-shaped word is the search text: a CSS variable such as --color-text.
    if words.is_empty() && flags.unknown.len() == 1 {
        words.append(&mut flags.unknown);
    }
    let text = words.join(" ");
    let text = if flags.regex { grep_pattern(&text) } else { text };
    (text, flags)
}

/// In a pattern whose only alternation is grep's `\|`, that is an alternation.
fn bre_alternation(text: &str) -> String {
    let (mut bare, mut escaped) = (false, false);
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => escaped |= chars.next() == Some('|'),
            '|' => bare = true,
            _ => {}
        }
    }
    if escaped && !bare { text.replace(r"\|", "|") } else { text.to_string() }
}

/// Every parenthesis not yet escaped, escaped: grep's reading of a pattern whose groups do not balance.
fn literal_parens(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                out.push(c);
                out.extend(chars.next());
            }
            '(' | ')' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// A pattern typed in grep's dialect, read the way it was meant (scripts/q-grep-pattern.mjs).
fn grep_pattern(text: &str) -> String {
    let compiles = |source: &str| translate(source, Options::default()) != Err(Refused::Invalid);
    let alternated = bre_alternation(text);
    if compiles(&alternated) {
        return alternated;
    }
    let literal = literal_parens(&alternated);
    if compiles(&literal) { literal } else { alternated }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> (String, Flags) {
        parse(&line.split(' ').map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn values_are_read_attached_or_apart() {
        let (text, flags) = read("a b --lang=rs -B2 -C 3 --limit 0 --path ./x\\y next");
        assert_eq!((text.as_str(), flags.before, flags.after), ("a b next", 3, 3));
        assert_eq!((flags.langs.clone().unwrap(), flags.one_path(), flags.path_next.as_deref()), (vec!["rust".to_string()], Some("x/y"), Some("next")));
        assert!(!flags.has_limit());
        assert_eq!(read("x --path a --path b").1.any_paths.unwrap(), ["a", "b"]);
        let lone = read("x --path a/*.rs").1;
        assert_eq!((lone.one_path(), lone.any_paths.clone()), (None, Some(vec!["a/*.rs".to_string()])));
    }

    #[test]
    fn a_word_that_only_looks_like_an_option_is_searched_for() {
        assert_eq!(read("--color-text").0, "--color-text");
        assert_eq!(read("x --color-text").1.unknown, ["--color-text"]);
        assert_eq!(read("-- --regex").0, "--regex");
        assert_eq!(read("->x").0, "->x");
    }

    #[test]
    fn a_pattern_in_the_dialect_of_grep_is_read_as_meant() {
        assert_eq!(read(r"--regex a\|b").0, "a|b");
        assert_eq!(read(r"--regex a\|b|c").0, r"a\|b|c");
        assert_eq!(read("--regex go( *x").0, r"go\( *x");
        assert_eq!(read("--regex (a|b)").0, "(a|b)");
    }
}
