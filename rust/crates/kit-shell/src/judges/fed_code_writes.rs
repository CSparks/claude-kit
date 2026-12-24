//! Code that echo or printf feeds into node, python or perl, judged for writes it may make to source
//! (hooks/lib/fed-code-writes.mjs). The path reader proves what a write touches; where it cannot, the line is refused.
//! A `bash -c` or `sh -c` string is judged the same way. PowerShell also feeds a bare quoted string.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::hits::shell_write_scan::patterns::fs_write;
use crate::hits::shell_write_target::write_call_targets;
use crate::inert::inert_spans::{command_words, is_pipe, segments_of, LineSegment};
use crate::js;
use crate::shell_lexer::{lex, LexOptions, Token};

use super::{around, pattern};

/// Whether one path is a source file.
pub type IsSource<'a> = &'a dyn Fn(&str) -> bool;

const MAX_SHELL_DEPTH: usize = 3;
const LINE: &str = r"[^\n\r\u{2028}\u{2029}]";

static PRINTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:echo|printf|write-output|write)$"));
static INTERPRETER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^(?:node(?:js)?|python[0-9.]*|pypy[0-9.]*|py|perl)(?:\.exe)?$"));
// A call by a method name the code puts together as it runs.
static JOINED_NAME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"\[[{s}]*(?:['"`][A-Za-z0-9_$]*['"`][{s}]*\+|[A-Za-z_$][A-Za-z0-9_$]*[{s}]*\+[{s}]*['"`])[^\]]*\][{s}]*\(|getattr[{s}]*\([^)]*\+"#,
        s = js::SPACE_CLASS
    ))
});
// The flags with their code glued on: `-c'...'`, `--eval=...`.
static NODE_ATTACHED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--(?:eval|print)=((?s).+)$"));
static PYTHON_ATTACHED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[BIuOEsSqb]*[cm]((?s).+)$"));
static PERL_ATTACHED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[lnpaswW0-9]*[eE]((?s).+)$"));
static SHELL: LazyLock<Regex> =LazyLock::new(|| pattern(r"(?i)^(?:bash|sh|zsh|dash)(?:\.exe)?$"));
// Words that stand before a command word and run it.
static WRAPPER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"^(?:env|command|exec|nohup|nice|sudo|time|timeout|then|do|else|[{{}}(!]|[0-9]+(?:\.[0-9]+)?[smhd]?|-{LINE}*|[A-Za-z_][A-Za-z0-9_]*={LINE}*)$"
    ))
});
// Per interpreter, the flags that bring its own program: what is piped in is then data.
static NODE_PROGRAM: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:-e|-p|-pe|--eval|--print)$"));
static PYTHON_PROGRAM: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[BIuOEsSqb]*[cm]$"));
static PERL_PROGRAM: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[lnpaswW0-9]*[eE]$"));
// Flags whose next word is their value, not a script.
static VALUE_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-(?:r|W|X|-require|-import|-loader)$"));
static DASH_C: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z0-9_]*c$"));
static ESCAPED: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\\{LINE}")));
static QUOTED_PARTS: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#"("(?:[^"\\]|\\{LINE})*")|'[^']*'"#)));
// Perl has no path reader: a call that writes, runs a program or loads code refuses.
static PERL_WRITE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?-u:\b)(?:rename|unlink|copy|move|cp|mv|truncate|symlink|link|mkdir|rmdir|system|exec|qx|eval|do|require|use|rmtree|remove_tree|syswrite|sysopen)(?-u:\b)|::|->|`")
});
static PERL_PRAGMA: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"(?-u:\b)use[{s}]+(?:strict|warnings|utf8)[{s}]*;", s = js::SPACE_CLASS))
});
static GROUP_END: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:\}|\)|done|fi|esac)$"));
// A whole perl program that only matches and prints.
static PERL_MATCH_ONLY: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    around(&format!(
        r"^[{s}]*(?:(?:print|next|last)[{s}]+)?(?:(?:if|unless)[{s}]+)?!?/(?:[^/\\$@{{\n]|\\{LINE}|\$(?=/))*/[imsxg]*[{s}]*(?:(?:&&|and)[{s}]*print[{s}]*)?;?[{s}]*$",
        s = js::SPACE_CLASS
    ))
});
static PERL_OPEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)open(?-u:\b)"));
static PERL_READ_OPEN: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    around(&format!(
        r#"(?<![A-Za-z0-9_])open[{s}]*\(?[{s}]*(?:my[{s}]+)?\$?[A-Za-z0-9_]+[{s}]*,[{s}]*(['"])<(?![+])[^'"|]*\1"#,
        s = js::SPACE_CLASS
    ))
});
static PYTHON_OPEN: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    around(&format!(
        r#"(?<![A-Za-z0-9_])open[{s}]*\([{s}]*(['"])([^'"\\]*)\1[{s}]*,[{s}]*(['"])[rbtU]*[wax+][bt+]*\3"#,
        s = js::SPACE_CLASS
    ))
});
static COPY_OR_RENAME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?-u:\b)(?:cp|cpSync|copyFile|copyFileSync|rename|renameSync|symlink|symlinkSync|link|linkSync)[{}]*\(",
        js::SPACE_CLASS
    ))
});
static EXTENSION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\.[A-Za-z0-9]+$"));

/// The command word without its directory and group parentheses.
pub fn interpreter_name(token: &Token) -> String {
    let value = token.value.as_str();
    let line_end = value.find(['\n', '\r', '\u{2028}', '\u{2029}']).unwrap_or(value.len());
    let (head, tail) = value.split_at(line_end);
    let name = format!("{}{tail}", head.rsplit(['\\', '/']).next().unwrap_or(head));
    name.trim_start_matches('(').trim_end_matches(')').to_string()
}

pub fn is_interpreter_word(name: &str) -> bool {
    INTERPRETER.is_match(name)
}

/// The flags that bring the interpreter's own program; `name` is an interpreter.
pub fn own_program(name: &str) -> &'static Regex {
    by_interpreter(name, [&NODE_PROGRAM, &PYTHON_PROGRAM, &PERL_PROGRAM])
}

/// The one of `[node, python, perl]` that goes with the interpreter `name`.
fn by_interpreter(name: &str, [node, python, perl]: [&'static Regex; 3]) -> &'static Regex {
    let starts = |head: &str| name.get(..head.len()).is_some_and(|h| h.eq_ignore_ascii_case(head));
    if starts("node") {
        node
    } else if starts("py") {
        python
    } else {
        perl
    }
}

/// The code a flag of the interpreter `name` carries in its own word.
pub fn attached_code<'a>(name: &str, word: &'a str) -> Option<&'a str> {
    let found = by_interpreter(name, [&NODE_ATTACHED, &PYTHON_ATTACHED, &PERL_ATTACHED]);
    found.captures(word).and_then(|c| c.get(1)).map(|code| code.as_str())
}

/// True when the code calls a method by a name it joins as it runs.
pub fn joins_a_name(code: &str) -> bool {
    JOINED_NAME.is_match(code)
}

/// The segment's words from the first one that is no wrapper of the command after it.
pub fn from_runner<'a>(segment: &LineSegment<'a>) -> Vec<&'a Token> {
    let mut words = command_words(segment);
    match words.iter().position(|t| !WRAPPER.is_match(&t.value)) {
        Some(at) => words.split_off(at),
        None => Vec::new(),
    }
}

/// True when the words run an interpreter that takes its program from stdin: no flag brings a program and no script is
/// named.
pub fn reads_program(words: &[&Token]) -> bool {
    let Some((lead, args)) = words.split_first() else { return false };
    let name = interpreter_name(lead);
    if !INTERPRETER.is_match(&name) {
        return false;
    }
    let brings = own_program(&name);
    let mut i = 0;
    while i < args.len() {
        let value = args[i].value.as_str();
        if value == "-" || value == "/dev/stdin" {
            return true;
        }
        if brings.is_match(value) {
            return false;
        }
        if VALUE_FLAG.is_match(value) {
            i += 1;
        } else if value != "}" && !value.starts_with('-') {
            return false;
        }
        i += 1;
    }
    true
}

/// The words one segment prints: an echo's or printf's arguments, or PowerShell's bare string before a pipe.
fn printed_by<'a>(segment: &LineSegment<'a>, shell: &str) -> Vec<&'a Token> {
    let mut words = from_runner(segment);
    let Some(lead) = words.first() else { return Vec::new() };
    if PRINTER.is_match(&interpreter_name(lead)) {
        words.remove(0);
        return words;
    }
    if shell == "powershell" && is_pipe(segment.after) && lead.raw.starts_with(['"', '\'']) { words } else { Vec::new() }
}

/// The range of the segments whose output can reach the interpreter at `index`.
fn upstream(segments: &[LineSegment], index: usize) -> std::ops::Range<usize> {
    let empty = |segment: &LineSegment| command_words(segment).is_empty();
    let mut i = index;
    while i > 0
        && !is_pipe(segments[i].before)
        && (segments[i].before.is_some_and(|t| t.kind == crate::shell_lexer::TokenKind::Open) || empty(&segments[i - 1]))
    {
        i -= 1;
    }
    let end = i;
    while i > 0 && is_pipe(segments[i].before) {
        let lead = command_words(&segments[i - 1]).first().copied();
        if lead.is_none_or(|lead| GROUP_END.is_match(&lead.value)) {
            return 0..index;
        }
        i -= 1;
    }
    i..end
}

/// True when the shell may put a value into the word: a `$` or backtick that single quotes and escapes do not hold.
pub fn filled_in(raw: &str) -> bool {
    let unquoted = QUOTED_PARTS.replace_all(raw, |c: &Captures| c.get(1).map_or("", |m| m.as_str()).to_string());
    ESCAPED.replace_all(&unquoted, "").contains(['$', '`'])
}

/// Why `code`, fed to the interpreter named `interpreter`, may write source; empty when it may not.
pub fn judged(code: &str, interpreter: &str, is_source: IsSource) -> &'static str {
    if interpreter.to_ascii_lowercase().contains("perl") {
        if PERL_MATCH_ONLY.is_match(code).unwrap_or(false) {
            return "";
        }
        let unread = PERL_OPEN.find_iter(code).count() > PERL_READ_OPEN.find_iter(code).map_while(Result::ok).count();
        return if unread || PERL_WRITE.is_match(&PERL_PRAGMA.replace_all(code, " ")) {
            "fed perl code may write, run a program or load code"
        } else {
            ""
        };
    }
    let mut open_targets = Vec::new();
    let mut rest = String::new();
    let mut kept = 0;
    for found in PYTHON_OPEN.captures_iter(code).map_while(Result::ok) {
        let (Some(whole), Some(path)) = (found.get(0), found.get(2)) else { continue };
        open_targets.push(path.as_str().to_string());
        rest.push_str(&code[kept..whole.start()]);
        rest.push(' ');
        kept = whole.end();
    }
    rest.push_str(&code[kept..]);
    let targets = if fs_write(&rest).is_some() { write_call_targets(&rest) } else { Some(Vec::new()) };
    let Some(targets) = targets else { return "fed code writes through a path the check cannot read" };
    if COPY_OR_RENAME.is_match(&rest) && targets.iter().any(|path| !EXTENSION.is_match(path)) {
        return "fed code copies or renames onto a name that may be a folder";
    }
    if open_targets.iter().chain(&targets).any(|path| is_source(path)) { "fed code writes a source file" } else { "" }
}

fn trigger(command: &str, shell: &str, is_source: IsSource, depth: usize) -> &'static str {
    let lexed = lex(command, LexOptions::shell(shell));
    let segments = segments_of(&lexed.tokens);
    for segment in &segments {
        let words = from_runner(segment);
        let Some((lead, args)) = words.split_first() else { continue };
        if !SHELL.is_match(&interpreter_name(lead)) || depth >= MAX_SHELL_DEPTH {
            continue;
        }
        let flag = args.iter().position(|arg| DASH_C.is_match(&arg.value));
        if let Some(text) = flag.and_then(|at| args.get(at + 1)) {
            let why = trigger(&text.value, "bash", is_source, depth + 1);
            if !why.is_empty() {
                return why;
            }
        }
    }
    for (index, segment) in segments.iter().enumerate() {
        let words = from_runner(segment);
        if !reads_program(&words) {
            continue;
        }
        let printed: Vec<&Token> =
            segments[upstream(&segments, index)].iter().flat_map(|source| printed_by(source, shell)).collect();
        if printed.is_empty() {
            continue;
        }
        if printed.iter().any(|arg| filled_in(&arg.raw)) {
            return "fed code holds a value the shell fills in";
        }
        let code = printed.iter().map(|arg| arg.value.as_str()).collect::<Vec<_>>().join(" ");
        if joins_a_name(&code) {
            return "fed code calls a method whose name it joins as it runs";
        }
        let why = judged(&code, &interpreter_name(words[0]), is_source);
        if !why.is_empty() {
            return why;
        }
    }
    ""
}

/// Empty, or why the fed code may write source.
pub fn fed_write_trigger(command: &str, shell: &str, is_source: IsSource) -> &'static str {
    trigger(command, shell, is_source, 0)
}
