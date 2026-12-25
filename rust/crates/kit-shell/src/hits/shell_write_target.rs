//! Which paths a script's filesystem write calls aim at: a script that reads a source file and writes a scratchpad patch
//! is a reader of the tree. Each call's path argument resolves through `const x = ...` definitions.

use std::sync::LazyLock;

use regex::Regex;

use super::shell_write_scan::patterns::{fs_write, pattern, WRITE_CALLS, WRITE_NAMES};
use crate::js;

const MAX_DEPTH: usize = 4;
const PATH_FUNCTIONS: &[&str] = &["join", "resolve", "normalize", "relative", "basename", "dirname", "extname", "String", "tmpdir"];
const PATH_MODULES: &[&str] = &["path", "posix", "win32", "os"];
const FIRST_ARG_ONLY: &[&str] = &[
    "writeFile", "writeFileSync", "writeSync", "writev", "writevSync", "appendFile", "appendFileSync", "openSync",
    "createWriteStream", "outputFile", "truncate", "truncateSync", "ftruncateSync", "rm", "rmSync", "rmdir", "rmdirSync",
    "unlink", "unlinkSync",
];
const RECEIVER_STYLE: &[&str] = &["write_text", "write_bytes", "touch"];

static CALL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"(?:(?-u:\b)(?:{WRITE_NAMES})|\.(?:{WRITE_CALLS}))[{}]*\(", js::SPACE_CLASS))
});
static INTERPOLATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{([^}]*)\}"));
static IDENTIFIER: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"[A-Za-z_$][A-Za-z0-9_$]*([{}]*[.(])?", js::SPACE_CLASS)));
static PATH_MEMBER: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    pattern(&format!(
        r"(?-u:\b)(?:path|posix|win32|os)[{s}]*\.[{s}]*(?:join|resolve|normalize|relative|basename|dirname|extname|sep|tmpdir)(?-u:\b)"
    ))
});
static MEMBER_ACCESS: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    pattern(&format!(r"[A-Za-z0-9_$\]\)][{s}]*\.[{s}]*[A-Za-z_$]"))
});

fn is_quote(b: u8) -> bool {
    matches!(b, b'"' | b'\'' | b'`')
}

/// The byte index of the quote that closes the string opened at `start`, or the end of the code.
fn end_of_string(code: &str, start: usize) -> usize {
    let bytes = code.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 1;
        } else if bytes[i] == bytes[start] {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

/// The text from `from` up to the first top-level stop character (or the closing bracket), honouring strings.
fn take_until<'a>(code: &'a str, from: usize, stops: &str) -> &'a str {
    let bytes = code.as_bytes();
    let mut depth = 0;
    let mut i = from;
    while i < bytes.len() {
        let c = bytes[i];
        if is_quote(c) {
            i = end_of_string(code, i);
        } else if b"([{".contains(&c) {
            depth += 1;
        } else if b")]}".contains(&c) {
            if depth == 0 {
                return &code[from..i];
            }
            depth -= 1;
        } else if depth == 0 && stops.as_bytes().contains(&c) {
            return &code[from..i];
        }
        i += 1;
    }
    &code[from..]
}

/// The string pieces of an expression (template interpolations unwrapped) and what is left outside them.
fn pieces(expression: &str) -> (Vec<String>, String) {
    let mut literals = Vec::new();
    let mut rest = String::new();
    let mut chars = expression.char_indices();
    let mut skip_to = 0;
    for (i, c) in chars.by_ref() {
        if i < skip_to {
            continue;
        }
        if !matches!(c, '"' | '\'' | '`') {
            rest.push(c);
            continue;
        }
        let end = end_of_string(expression, i);
        let body = &expression[i + 1..end];
        if c == '`' {
            let inner: Vec<&str> =
                INTERPOLATION.captures_iter(body).filter_map(|m| m.get(1)).map(|m| m.as_str()).collect();
            literals.push(INTERPOLATION.replace_all(body, "").into_owned());
            rest.push(' ');
            rest.push_str(&inner.join(" + "));
            rest.push(' ');
        } else {
            literals.push(body.to_string());
        }
        rest.push(' ');
        skip_to = end + 1;
    }
    (literals, rest)
}

/// The bare identifiers of what stands outside the strings.
fn identifiers_of(rest: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut from = 0;
    while let Some(found) = IDENTIFIER.captures_at(rest, from) {
        let Some(whole) = found.get(0) else { break };
        let glued = rest[..whole.start()]
            .bytes()
            .next_back()
            .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$' | b'.'));
        if glued {
            from = whole.start() + 1;
            continue;
        }
        from = whole.end();
        let after = found.get(1).map_or("", |m| js::trim(m.as_str()));
        let name = &rest[whole.start()..found.get(1).map_or(whole.end(), |m| m.start())];
        let module = PATH_MODULES.contains(&name) && after == ".";
        let function = PATH_FUNCTIONS.contains(&name) && after == "(";
        if !module && !function {
            names.push(name);
        }
    }
    names
}

fn resolve(expression: &str, code: &str, depth: usize) -> Option<Vec<String>> {
    if depth > MAX_DEPTH {
        return None;
    }
    let (mut out, rest) = pieces(expression);
    if MEMBER_ACCESS.is_match(&PATH_MEMBER.replace_all(&rest, "")) || rest.contains('[') {
        return None;
    }
    let s = js::SPACE_CLASS;
    for name in identifiers_of(&rest) {
        let source = format!(r"(?-u:\b)(?:const|let|var)[{s}]+{}[{s}]*=[{s}]*", regex::escape(name));
        let definition = Regex::new(&source).ok()?.find(code)?;
        let inner = resolve(take_until(code, definition.end(), ";\n"), code, depth + 1)?;
        out.extend(inner);
    }
    Some(out)
}

/// The string literals that make up the path of every write call; `None` when any call's path cannot be resolved, or the
/// code holds a write shape this module does not read.
pub fn write_call_targets(code: &str) -> Option<Vec<String>> {
    if !CALL.is_match(code) || fs_write(&CALL.replace_all(code, " ")).is_some() {
        return None;
    }
    let mut targets = Vec::new();
    for found in CALL.find_iter(code) {
        let call = js::trim(found.as_str().trim_end_matches('('));
        let name = call.strip_prefix('.').unwrap_or(call);
        let arguments = take_until(code, found.end(), "");
        if RECEIVER_STYLE.contains(&name) || (found.as_str().starts_with('.') && js::trim(arguments).is_empty()) {
            return None;
        }
        let first_only = FIRST_ARG_ONLY.contains(&name) || name.starts_with("WriteAll");
        let path = if first_only { take_until(code, found.end(), ",") } else { arguments };
        let resolved = resolve(path, code, 0).filter(|found| !found.is_empty())?;
        targets.extend(resolved);
    }
    Some(targets)
}
