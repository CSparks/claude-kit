//! Does a shell command start a Rust build past a wrapper or from a script it names (hooks/lib/build-scripts.mjs,
//! KIT-T2236)? Only a call the shims on PATH can catch counts.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::{local_files, Env};
use kit_shell::js::SPACE_CLASS;
use kit_shell::shell_segments::{segments, to_path};
use regex::Regex;
use serde_json::Value;

use crate::broker_calls::{unquote, uses_tool};

const MAX_DEPTH: u32 = 4;
const MAX_SCRIPT_BYTES: u64 = 1 << 18;
const TOOL: &str = r"cargo(?:-nextest|-ndk)?(?:\.exe)?";

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("fixed pattern")
}

fn word_pattern(source: &str) -> Regex {
    pattern(&format!("^(?i-u:{source})$"))
}

pub(crate) static BUILD_TOOL: LazyLock<Regex> = LazyLock::new(|| word_pattern(TOOL));
/// cargo at a command position of an ASCII-lowercased script line, past any assignments.
static SCRIPT_CALL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?mR)(?:^|[;&|(`{{!]|(?-u:\b)(?:if|while|until|then|do|else|exec|time|nice|env|call)[{SPACE_CLASS}])[ \t]*(?:[a-z_](?-u:\w)*=[^{SPACE_CLASS}]*[ \t]+)*{TOOL}(?:[ \t\r;&|)]|$)"
    ))
});
static SHELL_CALL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r#"(?-u:\b)(?:exec|execSync|system|popen)[{SPACE_CLASS}]*\([{SPACE_CLASS}]*['"`]{TOOL}(?-u:\b)"#))
});
static SPAWN_CALL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"(?-u:\b)(?:spawn|spawnSync|execFile|execFileSync|run|call|check_call|check_output|Popen)[{SPACE_CLASS}]*\([{SPACE_CLASS}]*\[?[{SPACE_CLASS}]*['"`]{TOOL}(?-u:\b)"#
    ))
});
static WITH_SHELL: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?-u:\b)shell[{SPACE_CLASS}]*[:=][{SPACE_CLASS}]*(?:true|True)(?-u:\b)")));
static COMMENT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"(?mR)^[{SPACE_CLASS}]*(?:#|::|(?i-u:rem)[{SPACE_CLASS}]|//)[^\n\r\u{{2028}}\u{{2029}}]*"))
});
/// A quoted part stays with the word it is written in.
static WORD: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#"(?:"[^"]*"|'[^']*'|[^{SPACE_CLASS}"'])+|[^{SPACE_CLASS}]+"#)));
static SKIPPED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:[A-Za-z_](?-u:\w)*=[^\n\r\x{2028}\x{2029}]*|(?i-u:do|then|else|elif|while|until|if|!|\{|&|time|exec|env|call|command))$")
});
/// A wrapper whose own flags and numbers stand before the command it runs.
static WRAPPERS_WITH_OPERANDS: LazyLock<Regex> = LazyLock::new(|| word_pattern("nice|timeout|stdbuf|nohup"));
static WRAPPER_OPERAND: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:-[^\n\r\x{2028}\x{2029}]*|[0-9]+[smhd]?)$"));
static SHELLS: LazyLock<Regex> = LazyLock::new(|| word_pattern("bash|sh|zsh|dash"));
static POWERSHELLS: LazyLock<Regex> = LazyLock::new(|| word_pattern("pwsh|powershell"));
static INTERPRETERS: LazyLock<Regex> = LazyLock::new(|| word_pattern("node|python3?|py"));
static PACKAGE_RUNNERS: LazyLock<Regex> = LazyLock::new(|| word_pattern("npm|pnpm|yarn"));
static CHANGE_DIR: LazyLock<Regex> = LazyLock::new(|| word_pattern("cd|pushd|set-location"));
static SHELL_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u:\.(?:sh|bash|ps1|cmd|bat))$"));
static CODE_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u:\.(?:[cm]?js|ts|py))$"));
static PS1_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u:\.ps1)$"));
static SHEBANG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^#![^\n\r\x{2028}\x{2029}]*(?-u:\b)(?:bash|sh|zsh|dash)(?-u:\b)"));
static EXTENSION: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u:\.(?:exe|cmd))$"));
static INLINE_SHELL: LazyLock<Regex> = LazyLock::new(|| pattern("^-[a-z]*c$"));
static INLINE_POWERSHELL: LazyLock<Regex> = LazyLock::new(|| word_pattern("-(?:c|command)"));
static CMD_FLAG: LazyLock<Regex> = LazyLock::new(|| word_pattern("/{1,2}[a-z]"));

#[derive(Clone, Copy)]
struct Context<'a> {
    cwd: &'a str,
    /// The folder of the script that names a path.
    beside: Option<&'a str>,
    depth: u32,
    env: &'a Env,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Code,
    Shell,
    /// A path run with no extension: a shell script only when its first line says so.
    Bare,
}

fn words(text: &str) -> Vec<&str> {
    WORD.find_iter(text).map(|found| unquote(found.as_str())).collect()
}

/// The call a segment makes, past keywords, assignments and wrapper commands.
fn command_of<'a, 'b>(all: &'a [&'b str]) -> &'a [&'b str] {
    let mut i = 0;
    while i < all.len() {
        if SKIPPED.is_match(all[i]) {
            i += 1;
        } else if WRAPPERS_WITH_OPERANDS.is_match(all[i]) {
            i += 1;
            while i < all.len() && WRAPPER_OPERAND.is_match(all[i]) {
                i += 1;
            }
        } else {
            break;
        }
    }
    &all[i..]
}

fn name_of(word: &str) -> String {
    let word = word.replace('\\', "/");
    EXTENSION.replace(word.rsplit('/').next().unwrap_or(""), "").into_owned()
}

fn at(dir: &str, path: &str, env: &Env) -> String {
    jspath::resolve(Style::native(), dir, &[&to_path(&path.replace('\\', "/"), env)])
}

fn operand<'a>(args: &[&'a str]) -> &'a str {
    args.iter().copied().find(|a| !a.starts_with('-')).unwrap_or("")
}

fn read(path: &str) -> String {
    let small = local_files::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_SCRIPT_BYTES);
    let bytes = if small { local_files::read(path).unwrap_or_default() } else { Vec::new() };
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A relative path is looked for from the working directory, then beside the script that names it.
fn find(path: &str, ctx: Context) -> Option<(String, String)> {
    [Some(ctx.cwd), ctx.beside].into_iter().flatten().filter(|dir| !dir.is_empty()).find_map(|dir| {
        let full = at(dir, path, ctx.env);
        let text = read(&full);
        (!text.is_empty()).then_some((full, text))
    })
}

fn code_starts_build(text: &str, env: &Env) -> bool {
    let code = COMMENT_LINE.replace_all(text, "");
    SHELL_CALL.is_match(&code) || (SPAWN_CALL.is_match(&code) && (!env.is_windows() || WITH_SHELL.is_match(&code)))
}

fn file_starts_build(path: &str, ctx: Context, kind: Kind) -> bool {
    if path.is_empty() {
        return false;
    }
    let Some((full, text)) = find(path, ctx) else { return false };
    if kind == Kind::Code {
        return code_starts_build(&text, ctx.env);
    }
    if kind == Kind::Bare && !SHEBANG.is_match(&text) {
        return false;
    }
    let text = COMMENT_LINE.replace_all(&text, "");
    let beside = jspath::dirname(Style::native(), &full);
    SCRIPT_CALL.is_match(&text.to_ascii_lowercase())
        || scan(&text, Context { beside: Some(&beside), depth: ctx.depth + 1, ..ctx })
}

fn package_starts_build(args: &[&str], ctx: Context) -> bool {
    let flag = args.iter().position(|a| matches!(*a, "--prefix" | "-C" | "--dir" | "--cwd"));
    let dir = match flag {
        Some(flag) => at(ctx.cwd, args.get(flag + 1).copied().filter(|a| !a.is_empty()).unwrap_or("."), ctx.env),
        None => ctx.cwd.to_string(),
    };
    let rest: Vec<&str> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with('-') && flag.is_none_or(|flag| *i != flag + 1))
        .map(|(_, a)| *a)
        .collect();
    let named = if matches!(rest.first(), Some(&"run" | &"run-script")) { rest.get(1) } else { rest.first() };
    let name = named.copied().unwrap_or("undefined");
    let manifest = read(&jspath::resolve(Style::native(), &dir, &["package.json"]));
    let Ok(manifest) = serde_json::from_str::<Value>(&manifest) else { return false };
    [format!("pre{name}"), name.to_string(), format!("post{name}")]
        .iter()
        .filter_map(|key| manifest.get("scripts")?.get(key)?.as_str())
        .any(|script| uses_tool(script, &BUILD_TOOL) || scan(script, Context { cwd: &dir, beside: None, depth: ctx.depth + 1, ..ctx }))
}

fn nested(command: &str, ctx: Context) -> bool {
    uses_tool(command, &BUILD_TOOL) || scan(command, Context { depth: ctx.depth + 1, ..ctx })
}

fn call_starts_build(head: &str, args: &[&str], ctx: Context) -> bool {
    let name = name_of(head);
    if SHELLS.is_match(&name) {
        return match args.iter().position(|a| INLINE_SHELL.is_match(a)) {
            Some(inline) => nested(args.get(inline + 1).copied().unwrap_or(""), ctx),
            None => file_starts_build(operand(args), ctx, Kind::Shell),
        };
    }
    if head == "." || head == "source" {
        return file_starts_build(args.first().copied().unwrap_or(""), ctx, Kind::Shell);
    }
    if POWERSHELLS.is_match(&name) {
        return match args.iter().position(|a| INLINE_POWERSHELL.is_match(a)) {
            Some(inline) => nested(&args[inline + 1..].join(" "), ctx),
            None => file_starts_build(args.iter().copied().find(|a| PS1_FILE.is_match(a)).unwrap_or(""), ctx, Kind::Shell),
        };
    }
    if name.to_lowercase() == "cmd" {
        let rest: Vec<&str> = args.iter().copied().filter(|a| !CMD_FLAG.is_match(a)).collect();
        return nested(&rest.join(" "), ctx);
    }
    if INTERPRETERS.is_match(&name) {
        return file_starts_build(args.iter().copied().find(|a| CODE_FILE.is_match(a)).unwrap_or(""), ctx, Kind::Code);
    }
    if PACKAGE_RUNNERS.is_match(&name) {
        return package_starts_build(args, ctx);
    }
    if SHELL_FILE.is_match(head) {
        return file_starts_build(head, ctx, Kind::Shell);
    }
    head.contains(['\\', '/']) && file_starts_build(head, ctx, Kind::Bare)
}

fn scan(command: &str, ctx: Context) -> bool {
    if ctx.depth > MAX_DEPTH {
        return false;
    }
    let mut cwd = ctx.cwd.to_string();
    for segment in &segments(command, "").parts {
        let all = words(&segment.text);
        let Some((&head, args)) = command_of(&all).split_first() else { continue };
        if BUILD_TOOL.is_match(head) {
            return true;
        }
        if CHANGE_DIR.is_match(head) {
            let to = operand(args);
            cwd = at(&cwd, if to.is_empty() { "." } else { to }, ctx.env);
        } else if call_starts_build(head, args, Context { cwd: &cwd, ..ctx }) {
            return true;
        }
    }
    false
}

/// `cwd` is the folder the command runs in.
pub fn script_starts_build(command: &str, cwd: &str, env: &Env) -> bool {
    scan(command, Context { cwd, beside: None, depth: 0, env })
}

#[cfg(test)]
#[path = "build_scripts_tests.rs"]
mod tests;
