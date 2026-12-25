//! A python command that reads its script from stdin where stdin is empty or absent (hooks/lib/python-stdin.mjs). On
//! Windows CPython then spins a core or blocks for good.
//!
//! Allowed: a non-empty heredoc, a here-string, `< file`, a pipe, scripts, `-c`, `-m`, and the flags that print and
//! exit. When quote pairing is ambiguous the command is judged on its quote-blind pieces: only a piece that leads with
//! python can block.

use std::fs;

use kit_base::jspath::{join, Style};
use kit_base::{jstext, Env};
use kit_shell::judges::heredoc::{heredoc_after, Body};
use kit_shell::shell_segments::{blind_segments, segments, Segment};

use crate::pattern::{lazy, lazy_around};

const WRAPPERS: &[&str] = &["env", "exec", "command", "nohup", "time", "sudo"];
const VALUE_FLAGS: &[&str] = &["-W", "-X", "-Q"];
const EXITING_FLAGS: &[&str] = &["--version", "-V", "-VV", "--help", "-h", "-0", "-0p", "--list", "--list-paths"];
const CODE_FLAGS: &[&str] = &["-c", "-m"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    EmptyHeredoc,
    NoStdin,
    StoreStub,
}

impl Reason {
    /// The name the JavaScript gives it.
    pub fn name(self) -> &'static str {
        match self {
            Reason::EmptyHeredoc => "empty-heredoc",
            Reason::NoStdin => "no-stdin",
            Reason::StoreStub => "store-stub",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The python word as the command writes it, folder dropped.
    pub name: String,
    pub reason: Reason,
}

fn tokens(text: &str) -> Vec<&str> {
    lazy!(r#""[^"]*"|'[^']*'|{NS}+"#).find_iter(jstext::trim(text)).map(|m| m.as_str()).collect()
}

fn base(word: &str) -> String {
    lazy!(r"[^\n\r]*[\\/]").replacen(word, 1, "").into_owned()
}

/// The python word of one simple command and its arguments, past env, timeout, exec and command prefixes.
fn python_leader<'a>(tok: &[&'a str]) -> Option<(String, Vec<&'a str>)> {
    let mut i = 0;
    while i < tok.len() {
        let word = base(tok[i]);
        if WRAPPERS.contains(&word.as_str()) || lazy!(r"^[A-Za-z_][A-Za-z0-9_]*=").is_match(tok[i]) {
            i += 1;
        } else if word == "timeout" {
            i += 1;
            while i < tok.len() && (tok[i].starts_with('-') || lazy!(r"^[0-9]+(?:\.[0-9]+)?[smhd]?$").is_match(tok[i])) {
                i += 1;
            }
        } else {
            break;
        }
    }
    let written = tok.get(i).copied().unwrap_or("");
    let written = written.strip_prefix(['"', '\'']).unwrap_or(written);
    let name = base(written.strip_suffix(['"', '\'']).unwrap_or(written));
    if !lazy!(r"^(?i-u:python|pythonw|py)(?:[0-9]+(?:\.[0-9]+)*)?(?i-u:\.exe)?$").is_match(&name) {
        return None;
    }
    let redirect = lazy!(r"^(?:[0-9]*[<>]|&>)");
    let args = tok.get(i + 1..).unwrap_or_default().iter().copied().filter(|a| !redirect.is_match(a)).collect();
    Some((name, args))
}

/// True when the interpreter would read the program from stdin: `-`, or no script or code argument at all.
fn reads_stdin(args: &[&str]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let a = args[i];
        if a == "-" {
            return true;
        }
        // The code or module may be glued to its flag.
        if CODE_FLAGS.iter().any(|flag| a.starts_with(flag)) || EXITING_FLAGS.contains(&a) {
            return false;
        }
        if VALUE_FLAGS.contains(&a) {
            i += 1;
        } else if !a.starts_with('-') {
            return false;
        }
        i += 1;
    }
    true
}

enum Source {
    Present,
    EmptyHeredoc,
    Nothing,
}

fn stdin_source(segment: &Segment, heredoc: Option<&Body>) -> Source {
    if let Some(body) = heredoc {
        return if jstext::trim(&body.body).is_empty() { Source::EmptyHeredoc } else { Source::Present };
    }
    let bare = lazy!(r#""[^"]*"|'[^']*'"#).replace_all(&segment.text, " ");
    let redirected = lazy_around!(r"(?:^|{S})[0-9]*<(?![<(]){S}*{NS}").is_match(&bare).unwrap_or(false);
    if bare.contains("<<<") || redirected || segment.after == "|" { Source::Present } else { Source::Nothing }
}

/// The offset of `part` in `text` at or after `from`, in UTF-16 units; -1 when absent.
fn index_of(text: &[u16], part: &[u16], from: i64) -> i64 {
    let from = usize::try_from(from).unwrap_or(0).min(text.len());
    if part.is_empty() {
        return from as i64;
    }
    text[from..].windows(part.len()).position(|w| w == part).map_or(-1, |at| (from + at) as i64)
}

/// `is_stub` says whether a python name (without `.exe`) resolves into the Microsoft Store stub ([`is_store_python`]).
pub fn python_stdin_command(command: &str, is_stub: &dyn Fn(&str) -> bool, windows: bool) -> Option<Found> {
    let units: Vec<u16> = command.encode_utf16().collect();
    let (mut cursor, mut skip_to) = (0i64, 0i64);
    let quoted = segments(command, "");
    let parts = if quoted.ambiguous() { blind_segments(command) } else { quoted.parts };
    for segment in &parts {
        let text: Vec<u16> = segment.text.encode_utf16().collect();
        let start = index_of(&units, &text, cursor);
        cursor = start + text.len() as i64;
        if start < skip_to {
            continue;
        }
        let heredoc = heredoc_after(command, usize::try_from(start).unwrap_or(0));
        let own = heredoc.filter(|h| (h.at as i64) < cursor);
        if let Some(body) = &own {
            skip_to = body.end as i64;
        }
        let Some((name, args)) = python_leader(&tokens(&segment.text)) else { continue };
        if !reads_stdin(&args) {
            continue;
        }
        match stdin_source(segment, own.as_ref()) {
            Source::EmptyHeredoc if windows => return Some(Found { name, reason: Reason::EmptyHeredoc }),
            Source::Nothing if windows => return Some(Found { name, reason: Reason::NoStdin }),
            _ => {}
        }
        if is_stub(&lazy!(r"(?i-u:\.exe)$").replace(&name, "")) {
            return Some(Found { name, reason: Reason::StoreStub });
        }
    }
    None
}

/// True when a process command line is a python that reads its program from stdin (`python -`, bare `python`).
pub fn is_stdin_python_command_line(line: &str) -> bool {
    python_leader(&tokens(line)).is_some_and(|(_, args)| reads_stdin(&args))
}

/// The first file `where <name>` would print: the cwd, then each PATH folder, the name alone and with each PATHEXT
/// ending. A store alias is a link no program can open, so the entry itself is looked at.
fn first_on_path(name: &str, cwd: &str, env: &Env) -> Option<String> {
    let endings = env.non_empty("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD");
    let names: Vec<String> = std::iter::once(name.to_string())
        .filter(|n| n.contains('.'))
        .chain(endings.split(';').filter(|e| !e.is_empty()).map(|e| format!("{name}{e}")))
        .collect();
    let folders = std::iter::once(cwd).chain(env.get("PATH").unwrap_or("").split(';').filter(|d| !d.is_empty()));
    folders
        .flat_map(|dir| names.iter().map(move |n| join(Style::native(), &[dir.trim_matches('"'), n])))
        .find(|path| fs::symlink_metadata(path).is_ok_and(|meta| !meta.is_dir()))
}

/// True when `name` resolves into the Microsoft Store `WindowsApps` stub. Reads PATH; starts no program.
pub fn is_store_python(name: &str, cwd: &str, env: &Env) -> bool {
    env.is_windows()
        && first_on_path(name, cwd, env).is_some_and(|found| lazy!(r"[\\/](?i-u:WindowsApps)[\\/]").is_match(&found))
}

#[cfg(test)]
mod tests;
