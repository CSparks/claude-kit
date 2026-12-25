//! Which grep and rg calls the code index answers exactly, and the `q code` command that does
//! (hooks/lib/index-answerable.mjs).

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, is_absolute, Style};
use kit_shell::git_subcommand::git_command;
use kit_shell::inert::guard::relative;
use kit_shell::shell_segments::unquote_spans;
use kit_store::dispatch::code_index_extract::classify;
use regex::Regex;

use crate::js_regex;
use crate::text::{base_name, pattern, slashed};

static QUOTE_FREE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9A-Za-z_./:=-]+$"));
static PLAIN_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[\p{L}\p{N}_./\\:=+%~-][\p{L}\p{N}_./\\:=+%~@-]*$"));
static VARIABLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{\w+\}|\$\w+"));
static WORD: LazyLock<Regex>= LazyLock::new(|| pattern(r#"(?:"(?:[^"\\]|\\{DOT})*"|'[^']*'|[^{S}"'])+"#));
static GREP_TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:grep|egrep|fgrep|rg)$"));
static IGNORED_FLAG: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:-r|-R|-n|-H|-s|--recursive|--line-number|--no-heading|--with-filename|--no-messages|-I|--no-ignore-messages)$")
});
static COLOR: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--color(={DOT}*)?$"));
static CONTEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[ABC]$"));
static CONTEXT_JOINED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[ABC][0-9]+$"));
static DIGITS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]+$"));
static BUNDLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[rRnHsi]{2,}$"));
static GLOB_EXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:({DOT}*)[\\/])?\*\.([A-Za-z0-9]+)$"));
static REGEX_META: LazyLock<Regex> = LazyLock::new(|| pattern(r"[.\[\]\\^$*+?(){}|]"));
/// Constructs the JavaScript engine reads differently from grep and rg; `(?` counts unless `:` follows.
static FOREIGN_REGEX: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\(\?(?:[^:]|$)|\[\[:|\\[pPhRAzZKGXQE]|\(\?P<"));

const UNSCOPED: &str = "!";

/// The shell word of a command line: bare, else in single quotes.
pub fn quote(text: &str) -> String {
    if QUOTE_FREE.is_match(text) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// A path as an operand of a suggested command: quoted only when a shell would read it as other than itself. A
/// variable the command names stays bare, so the shell expands it.
pub fn path_arg(path: &str) -> String {
    if PLAIN_PATH.is_match(&VARIABLE.replace_all(path, "v")) {
        path.to_string()
    } else {
        quote(path)
    }
}

/// The real path of the nearest existing ancestor plus the remainder.
fn canon(path: &str, cwd: &str) -> String {
    let style = Style::native();
    let mut rest: Vec<String> = Vec::new();
    let mut at = jspath::resolve(style, cwd, &[path]);
    while !Path::new(&at).exists() && jspath::dirname(style, &at) != at {
        rest.insert(0, jspath::basename(style, &at).to_string());
        at = jspath::dirname(style, &at);
    }
    let real = jspath::realpath(&at).unwrap_or(at);
    let mut parts = vec![real.as_str()];
    parts.extend(rest.iter().map(String::as_str));
    jspath::join(style, &parts)
}

fn lang_of(path: &str) -> Option<&'static str> {
    classify(path).map(|class| class.lang).filter(|lang| !lang.is_empty())
}

/// The language a glob names by what follows its last dot, or by its last character when it has none.
fn glob_lang(glob: &str) -> String {
    let tail = glob.rfind('.').map_or_else(|| glob.chars().last().map_or_else(String::new, String::from), |dot| glob[dot..].to_string());
    lang_of(&format!("x{tail}")).unwrap_or(UNSCOPED).to_string()
}

fn type_lang(name: &str) -> &'static str {
    match name {
        "rust" => "rust",
        "py" | "python" => "py",
        "md" | "markdown" => "md",
        "toml" => "toml",
        "json" => "json",
        "yaml" => "yaml",
        "sh" => "sh",
        "css" => "css",
        "html" => "html",
        "go" => "go",
        "java" => "java",
        "c" => "c",
        "cpp" => "cpp",
        _ => UNSCOPED,
    }
}

/// Where the search runs.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub q: &'a str,
    pub root: &'a str,
    /// The directory the judged segment runs in.
    pub cwd: &'a str,
    /// The session's working directory.
    pub process_cwd: &'a str,
}

#[derive(Debug)]
pub struct Equivalent {
    pub q: String,
    pub pattern: String,
}

struct Flags {
    fixed: bool,
    extended: bool,
    ignore: bool,
    word: bool,
    files: bool,
    count: bool,
    context: Vec<String>,
    lang: String,
}

/// The flags and positionals of the call, None at an option the index does not model.
fn read_flags(tool: &str, words: &[String]) -> Option<(Flags, Vec<String>)> {
    let mut f = Flags {
        fixed: tool == "fgrep",
        extended: tool == "egrep" || tool == "rg",
        ignore: false,
        word: false,
        files: false,
        count: false,
        context: Vec::new(),
        lang: String::new(),
    };
    let mut positionals = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let t = words[i].as_str();
        let next = words.get(i + 1).map(String::as_str).filter(|n| !n.is_empty());
        if !t.starts_with('-') || t == "-" {
            positionals.push(t.to_string());
        } else if IGNORED_FLAG.is_match(t) || COLOR.is_match(t) {
        } else if t == "-i" {
            f.ignore = true;
        } else if t == "-w" {
            f.word = true;
        } else if t == "-F" {
            f.fixed = true;
        } else if t == "-E" {
            f.extended = true;
        } else if t == "-l" {
            f.files = true;
        } else if t == "-c" {
            f.count = true;
        } else if CONTEXT.is_match(t) && next.is_some_and(|n| DIGITS.is_match(n)) {
            i += 1;
            f.context.extend([t.to_string(), words[i].clone()]);
        } else if CONTEXT_JOINED.is_match(t) {
            f.context.extend([t[..2].to_string(), t[2..].to_string()]);
        } else if t.starts_with("--include=") {
            f.lang = glob_lang(t);
        } else if let Some(glob) = next.filter(|_| t == "-g" || t == "--glob") {
            f.lang = glob_lang(glob);
            i += 1;
        } else if let Some(kind) = next.filter(|_| t == "-t" || t == "--type") {
            f.lang = type_lang(&kind.to_lowercase()).to_string();
            i += 1;
        } else if BUNDLE.is_match(t) {
            f.ignore |= t.contains('i');
        } else {
            return None;
        }
        i += 1;
    }
    Some((f, positionals))
}

/// The `q code` equivalent of a search, None when the index does not answer it exactly. With `file`, a search of one
/// named file: no language scope is needed and the file is `--dir`.
pub fn index_equivalent(command: &str, place: Place, file: bool) -> Option<Equivalent> {
    let mut words: Vec<String> = WORD.find_iter(command).map(|w| unquote_spans(w.as_str())).collect();
    let mut tool = if words.is_empty() { String::new() } else { base_name(&words.remove(0)) };
    if tool == "git" {
        let git = git_command(&words);
        if git.sub == "grep" {
            words = git.args;
            tool = "grep".to_string();
        }
    }
    if !GREP_TOOL.is_match(&tool) {
        return None;
    }
    let (mut f, positionals) = read_flags(&tool, &words)?;
    // A lone `<dir>/*.<ext>` operand is the language scope of its extension within that directory.
    if !file && f.lang.is_empty() && positionals.len() == 2 {
        if let Some(found) = GLOB_EXT.captures(&positionals[1]) {
            f.lang = lang_of(&format!("x.{}", &found[2])).unwrap_or("").to_string();
        }
    }
    if positionals.is_empty() || (!file && (f.lang.is_empty() || f.lang == UNSCOPED)) {
        return None;
    }
    let searched = positionals[0].as_str();
    if searched.is_empty() || searched.contains('\n') || (file && positionals.len() != 2) {
        return None;
    }
    let style = Style::native();
    let mut under = Vec::new();
    for path in positionals.iter().skip(1).filter(|_| !file) {
        let spot = match GLOB_EXT.captures(path) {
            Some(glob) => glob.get(1).map_or(".", |m| m.as_str()).to_string(),
            None => path.clone(),
        };
        let real = canon(&jspath::resolve(style, place.cwd, &[&spot]), place.process_cwd);
        let rel = slashed(&relative(&canon(place.root, place.process_cwd), &real));
        if rel.starts_with("..") || is_absolute(style, &rel) || rel.contains(['*', '?', '[']) {
            return None;
        }
        under.push(rel);
    }
    if under.len() > 1 {
        return None;
    }
    let literal = !REGEX_META.is_match(searched);
    let shape = if f.fixed || literal {
        if f.fixed && !literal { "fixed" } else { "literal" }
    } else if !f.word && f.extended && !FOREIGN_REGEX.is_match(searched) && js_regex::is_valid(searched) {
        "regex"
    } else {
        return None;
    };
    let mut args = vec!["code".to_string(), quote(searched)];
    let flags = [(shape == "regex", "--regex"), (f.ignore, "-i"), (f.word, "-w")];
    args.extend(flags.iter().filter(|(on, _)| *on).map(|(_, name)| name.to_string()));
    if file {
        let named = &positionals[1];
        let spelled = if place.cwd == place.process_cwd { named.clone() } else { slashed(&jspath::resolve(style, place.cwd, &[named])) };
        args.extend(["--dir".to_string(), quote(&spelled)]);
    } else {
        args.extend(["--lang".to_string(), f.lang.clone()]);
        if let Some(rel) = under.first().filter(|r| !r.is_empty()) {
            args.extend(["--path".to_string(), path_arg(rel)]);
        }
    }
    args.append(&mut f.context);
    let trailing = [(f.files, "-l"), (f.count, "-c")];
    args.extend(trailing.iter().filter(|(on, _)| *on).map(|(_, name)| name.to_string()));
    Some(Equivalent { q: format!("node \"{}\" {}", place.q, args.join(" ")), pattern: searched.to_string() })
}
