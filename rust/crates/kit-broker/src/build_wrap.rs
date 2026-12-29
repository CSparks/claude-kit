//! Put the build-budget shims ahead of cargo for one shell command (hooks/lib/build-wrap.mjs, KIT-D135).

use std::sync::LazyLock;

use kit_base::{jstext, Env};
use kit_shell::shell_segments::{segments, Segment};
use kit_store::writer_env::WRITER_ENV;
use regex::Regex;

use crate::broker_calls::{broker_calls, tool_calls, uses_tool};
use crate::build_scripts::{script_starts_build, BUILD_TOOL};

const SHIM_MARK: &str = "build-shims";
const POWERSHELL: &str = "PowerShell";

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("fixed pattern")
}

static BUILDS_TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?i-u:builds(?:\.cmd)?)$"));
static BUILDS_WRITER_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--(?:wait|run|cancel)(?-u:\b)"));

fn posix_path(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut chars = path.chars();
    match (chars.next(), chars.next()) {
        (Some(drive), Some(':')) if drive.is_ascii_alphabetic() => format!("/{}{}", drive.to_ascii_lowercase(), &path[2..]),
        _ => path,
    }
}

/// Each UTF-16 unit outside `[A-Za-z0-9_.|-]` becomes `_`, so a writer id cannot leave its quotes.
pub fn safe_writer(writer: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "_.|-".contains(c);
    writer.chars().map(|c| if safe(c) { c.to_string() } else { "_".repeat(c.len_utf16()) }).collect()
}

/// A `builds --wait` or `--run`: both record the writer (KIT-T1281, KIT-T1320). With `--help` or `-h` builds only
/// prints its forms.
fn is_builds_writer_call(text: &str) -> bool {
    tool_calls(text, &BUILDS_TOOL).iter().any(|args| {
        if args.iter().any(|w| w == "--help" || w == "-h") {
            return false;
        }
        let first = args.iter().find(|w| !w.starts_with(['"', '\''])).map_or("", String::as_str);
        BUILDS_WRITER_FLAG.is_match(first)
    })
}

/// A builds call with no cargo of its own needs the writer export alone (KIT-T2095).
pub fn needs_only_writer(text: &str) -> bool {
    is_builds_writer_call(text) && !uses_tool(text, &BUILD_TOOL)
}

fn is_build_piece(text: &str) -> bool {
    uses_tool(text, &BUILD_TOOL) || is_builds_writer_call(text)
}

fn join_pieces<'a>(kept: impl Iterator<Item = &'a Segment>) -> String {
    kept.enumerate().fold(String::new(), |joined, (i, piece)| {
        let text = jstext::trim(&piece.text);
        if i == 0 { text.to_string() } else { format!("{joined} {} {text}", piece.after) }
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitGit {
    /// The chain without its git pieces; `None` when a build piece also holds a git call or the quoting is ambiguous.
    pub build: Option<String>,
    /// The git-only pieces; `None` when the quoting is ambiguous.
    pub git: Option<String>,
}

/// `None` when the command needs no split. `git_calls` counts the git calls a text makes in `shell`.
pub fn split_git_calls(command: &str, shell: &str, git_calls: impl Fn(&str, &str) -> usize) -> Option<SplitGit> {
    if needs_only_writer(command) || git_calls(command, shell) == 0 {
        return None;
    }
    let parts = segments(command, shell);
    if parts.ambiguous() {
        return Some(SplitGit { build: None, git: None });
    }
    let pieces: Vec<&Segment> = parts.parts.iter().filter(|p| !jstext::trim(&p.text).is_empty()).collect();
    let is_git_only = |p: &Segment| !is_build_piece(&p.text) && git_calls(&p.text, shell) > 0;
    let build: Vec<&Segment> = pieces.iter().copied().filter(|p| !is_git_only(p)).collect();
    let clean = !build.iter().any(|p| git_calls(&p.text, shell) > 0);
    Some(SplitGit {
        build: clean.then(|| join_pieces(build.into_iter())),
        git: Some(join_pieces(pieces.iter().copied().filter(|p| is_git_only(p)))),
    })
}

/// The command with PATH led by the shim folder, or `None` when it needs none. A build the command starts from a script,
/// read from `cwd`, counts. `writer` (`session|agent`) is exported for the build's hold.
pub fn shimmed_command(command: &str, tool_name: &str, shim_dir: &str, writer: &str, cwd: &str, env: &Env) -> Option<String> {
    let who = safe_writer(writer);
    let powershell = tool_name == POWERSHELL;
    if !who.is_empty() && needs_only_writer(command) && !command.contains(WRITER_ENV) {
        return Some(if powershell {
            format!("$env:{WRITER_ENV} = '{who}'; {command}")
        } else {
            format!("export {WRITER_ENV}='{who}'; {command}")
        });
    }
    if command.contains(SHIM_MARK) || !broker_calls(command).is_empty() {
        return None;
    }
    if !uses_tool(command, &BUILD_TOOL) && !script_starts_build(command, cwd, env) {
        return None;
    }
    let named = !who.is_empty();
    Some(if powershell {
        let export = if named { format!("$env:{WRITER_ENV} = '{who}'; ") } else { String::new() };
        format!("{export}$env:PATH = '{shim_dir};' + $env:PATH; {command}")
    } else {
        let export = if named { format!("export {WRITER_ENV}='{who}'; ") } else { String::new() };
        let dir = if env.is_windows() { posix_path(shim_dir) } else { shim_dir.to_string() };
        format!("{export}export PATH=\"{dir}:$PATH\"; {command}")
    })
}

#[cfg(test)]
#[path = "build_wrap_tests.rs"]
mod tests;
