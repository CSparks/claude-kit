//! Proves that a `node -e` program writing through `process.argv[N]` writes into a folder the same command made with
//! `mktemp -d` (hooks/lib/temp-argv-writes.mjs). Anything outside the one shape is left unproven.
//!
//! The command is a `&&` chain that opens with `name=$(mktemp -d)`, runs only programs that cannot rebind a shell
//! variable, expands nothing but that name, and holds one `node -e '<code>' args`. The code loads only fs, and names
//! `process` only as the path of a whole-file read or write, or to exit or print.

use std::sync::LazyLock;

use regex::Regex;

use crate::js;
use crate::shell_lexer::{lex, LexOptions, Mark, Token, TokenKind};

use super::{around, pattern};

const HARMLESS_LEADS: [&str; 11] = ["node", "curl", "cygpath", "head", "tail", "cat", "wc", "ls", "echo", "mkdir", "stat"];
const CHAIN: &str = "&&";
const PLACEHOLDER: &str = "\"mktemp-file\"";

static ASSIGNMENT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"^([a-z_][A-Za-z0-9_]*)=(?:\$\(mktemp -d\)|"\$\(mktemp -d\)")$"#));
static SINGLE_QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^'[^']*'$"));
static SEGMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9_.-]+$"));
static PATH_CALL: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    around(&format!(
        r"(?<![A-Za-z0-9_])(readFileSync|writeFileSync|appendFileSync)\([{s}]*process\.argv\[([0-9]+)\](?=[{s}]*[,)])",
        s = js::SPACE_CLASS
    ))
});
static PROCESS_CALL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)process\.(?:exit|stdout\.write)\("));
static FS_LOAD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"(?-u:\b)require\([{s}]*(?:"(?:node:)?fs"|'(?:node:)?fs')[{s}]*\)"#,
        s = js::SPACE_CLASS
    ))
});
static REACHES_ARGV: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?-u:\b)(?:process|argv|require|import|eval|Function|constructor|globalThis|global|this|Reflect|module|with)(?-u:\b)|\\u")
});

/// The token runs between operators, or `None` unless every operator is `&&` and no heredoc or comment stands.
fn chain(tokens: &[Token]) -> Option<Vec<Vec<&Token>>> {
    let mut parts: Vec<Vec<&Token>> = vec![Vec::new()];
    for token in tokens {
        if matches!(token.kind, TokenKind::Heredoc | TokenKind::Comment) {
            return None;
        }
        if token.kind != TokenKind::Op {
            if let Some(part) = parts.last_mut() {
                part.push(token);
            }
        } else if token.op == CHAIN {
            parts.push(Vec::new());
        } else {
            return None;
        }
    }
    Some(parts)
}

/// The variable the first part binds to a fresh temp folder, or empty.
fn bound_name(first: &[&Token], marks: &[Mark]) -> String {
    let Some((word, bounds)) = first.split_first() else { return String::new() };
    if bounds.iter().any(|t| !matches!(t.kind, TokenKind::Open | TokenKind::Close)) {
        return String::new();
    }
    if marks.iter().any(|mark| mark.at < word.start || mark.at >= word.end) {
        return String::new();
    }
    ASSIGNMENT.captures(&word.raw).and_then(|c| c.get(1)).map_or_else(String::new, |m| m.as_str().to_string())
}

/// True when the part is one harmless program whose words expand only the bound name.
fn harmless(part: &[&Token], own: &Regex) -> bool {
    part.first().is_some_and(|lead| HARMLESS_LEADS.contains(&lead.raw.as_str()))
        && part.iter().all(|token| {
            matches!(token.kind, TokenKind::Redirect | TokenKind::Word)
                && (SINGLE_QUOTED.is_match(&token.raw) || !own.replace_all(&token.raw, "").contains(['$', '`']))
        })
}

fn inside_temp(raw: &str, name: &str) -> bool {
    let Some(inner) = raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')) else { return false };
    let rest = inner.strip_prefix(&format!("${name}")).or_else(|| inner.strip_prefix(&format!("${{{name}}}")));
    rest.and_then(|r| r.strip_prefix('/'))
        .is_some_and(|r| r.split('/').all(|part| part != "." && part != ".." && SEGMENT.is_match(part)))
}

/// The program with each proven argument read replaced by a literal name, or `None`.
pub fn temp_argv_proven(command: &str, code_token: &Token) -> Option<String> {
    let lexed = lex(js::trim(command), LexOptions::shell("bash"));
    let parts = chain(&lexed.tokens)?;
    let (first, later) = parts.split_first()?;
    let name = bound_name(first, &lexed.marks);
    if name.is_empty() {
        return None;
    }
    // The name is `[a-z_]\w*`, so it needs no escaping.
    let own = pattern(&format!(r"\${name}(?-u:\b)|\$\{{{name}\}}"));
    if !later.iter().all(|part| harmless(part, &own)) {
        return None;
    }
    let mut nodes = later.iter().filter(|part| part.first().is_some_and(|t| t.raw == "node"));
    let (Some(node), None) = (nodes.next(), nodes.next()) else { return None };
    let words: Vec<&&Token> = node.iter().filter(|t| t.kind == TokenKind::Word && !t.redirect).collect();
    let [_, flag, code, args @ ..] = words.as_slice() else { return None };
    if flag.raw != "-e" || code.raw != code_token.raw || !SINGLE_QUOTED.is_match(&code.raw) {
        return None;
    }
    if args.iter().any(|arg| arg.value.starts_with('-')) {
        return None;
    }
    // A read is held to the folder too: the program may give a write function a read function's name.
    let mut read = String::new();
    let mut kept = 0;
    for found in PATH_CALL.captures_iter(&code.value) {
        let found = found.ok()?;
        let (whole, method, index) = (found.get(0)?, found.get(1)?, found.get(2)?);
        let index: usize = index.as_str().parse().ok()?;
        let arg = index.checked_sub(1).and_then(|at| args.get(at))?;
        if !inside_temp(&arg.raw, &name) {
            return None;
        }
        read.push_str(&code.value[kept..whole.start()]);
        read.push_str(method.as_str());
        read.push('(');
        read.push_str(PLACEHOLDER);
        kept = whole.end();
    }
    read.push_str(&code.value[kept..]);
    let rest = FS_LOAD.replace_all(&read, " ");
    let rest = PROCESS_CALL.replace_all(&rest, " ");
    (!REACHES_ARGV.is_match(&rest)).then_some(read)
}
