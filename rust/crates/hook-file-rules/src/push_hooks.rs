//! Whether the pre-push gate a repo tracks is wired, so a `git push` runs it (hooks/lib/push-hooks.mjs, KIT-T1300). A
//! repo carries its gate in the tracked `.githooks/pre-push`, which git runs only once `core.hooksPath` points at it.
//!
//! Every git call that fails is an `Err`: the caller refuses what it could not check.

use kit_base::jspath::{self, Style};
use kit_base::local_path::leads_away;
use kit_base::runner::{run_program, Ending, Program};
use kit_base::{local_files, Env};

use crate::pattern::{lazy, slashed};

const HOOK: &str = "pre-push";
pub const HOOK_DIRS: [&str; 1] = [".githooks"];
const UNSET: i32 = 1;
const SHOWN_NAME_UNITS: usize = 40;
const ERROR_UNITS: usize = 200;
const GIT_LIMIT_MS: u64 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HookStatus {
    /// No repository here, or no tracked `pre-push` in a conventional directory: nothing to wire.
    Nothing,
    /// A `pre-push` hook stands where git looks for it.
    Wired { top: String },
    /// `<hook_dir>/pre-push` is tracked at the repo root and git looks elsewhere.
    Unwired { top: String, hook_dir: &'static str },
}

struct Exit {
    code: i32,
    out: String,
    err: String,
}

fn run(args: &[&str], cwd: &str, env: &Env) -> Result<Exit, String> {
    let ran = run_program(&Program { program: "git", args, cwd, env: &env.git_by_folder(), stdin: None, limit_ms: Some(GIT_LIMIT_MS) });
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    match ran.ending {
        Ending::Exited(code) => Ok(Exit { code: code.unwrap_or(-1), out: text(&ran.stdout), err: text(&ran.stderr) }),
        Ending::TimedOut => Err(format!("git was slow in {cwd}: no answer in {GIT_LIMIT_MS} ms, as on a loaded machine; run it again")),
        Ending::NotStarted(kind) => Err(format!("git could not be run in {cwd}: {}", std::io::Error::from(kind))),
    }
}

fn failed(what: &str, cwd: &str, exit: &Exit) -> String {
    let said: String = exit.err.trim().chars().take(ERROR_UNITS).collect();
    format!("git {what} failed in {cwd}: {said}")
}

fn must(args: &[&str], cwd: &str, env: &Env) -> Result<String, String> {
    let exit = run(args, cwd, env)?;
    if exit.code != 0 {
        return Err(failed(args[0], cwd, &exit));
    }
    Ok(exit.out)
}

/// A plain relative path with no `..`, safe to print in a command.
pub fn safe_hook_dir(dir: &str) -> bool {
    lazy!(r"^[A-Za-z0-9._/-]+$").is_match(dir) && !jspath::is_absolute(Style::native(), dir) && !dir.split('/').any(|part| part == "..")
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The one command that wires the gate.
pub fn wire_command(top: &str, hook_dir: &str) -> Result<String, String> {
    if !safe_hook_dir(hook_dir) {
        return Err("the hooks directory name is not a plain relative path".to_string());
    }
    Ok(format!("git -C {} config core.hooksPath {}", quote(&slashed(top)), quote(hook_dir)))
}

fn shown(name: &str) -> String {
    let plain: String = name.chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).take(SHOWN_NAME_UNITS).collect();
    serde_json::Value::String(plain).to_string()
}

fn resolved(top: &str, path: &str) -> String {
    jspath::resolve(Style::native(), top, &[path])
}

/// Judged by the repo `dir` belongs to, from its own config.
pub fn push_hook_status(dir: &str, env: &Env) -> Result<HookStatus, String> {
    let root = run(&["rev-parse", "--show-toplevel"], dir, env)?;
    if root.code != 0 {
        if root.err.to_ascii_lowercase().contains("not a git repository") {
            return Ok(HookStatus::Nothing);
        }
        return Err(failed("rev-parse", dir, &root));
    }
    let top = root.out.trim().to_string();
    let pathspec = format!(":(glob)*/{HOOK}");
    let listed = must(&["ls-files", "-z", "--", &pathspec], &top, env)?;
    let tracked: Vec<&str> = listed.split('\0').filter(|p| !p.is_empty()).collect();
    let suffix = format!("/{HOOK}");
    let oddly = tracked
        .iter()
        .map(|p| p.strip_suffix(&suffix).unwrap_or(p))
        .find(|d| !HOOK_DIRS.contains(d) && !safe_hook_dir(d));
    if let Some(odd) = oddly {
        return Err(format!(
            "a tracked {} sits in a directory whose name is no plain path, so no wiring command is offered",
            shown(&format!("{odd}{suffix}"))
        ));
    }
    let Some(hook_dir) = HOOK_DIRS.into_iter().find(|d| tracked.contains(&format!("{d}{suffix}").as_str())) else {
        return Ok(HookStatus::Nothing);
    };
    let configured = run(&["config", "--get", "core.hooksPath"], &top, env)?;
    if configured.code != 0 && configured.code != UNSET {
        return Err(failed("config", &top, &configured));
    }
    let hooks_path = if configured.code == 0 { configured.out.trim() } else { "" };
    let hooks_dir = if hooks_path.is_empty() {
        resolved(&top, must(&["rev-parse", "--git-path", "hooks"], &top, env)?.trim())
    } else {
        resolved(&top, hooks_path)
    };
    if local_files::exists(&resolved(&hooks_dir, HOOK)) {
        return Ok(HookStatus::Wired { top });
    }
    Ok(HookStatus::Unwired { top, hook_dir })
}

/// Whether the git dir holds a hook git would stop running once `core.hooksPath` points elsewhere.
fn has_own_hooks(top: &str, env: &Env) -> Result<bool, String> {
    let dir = resolved(top, must(&["rev-parse", "--git-path", "hooks"], top, env)?.trim());
    if !local_files::exists(&dir) && !leads_away(&dir) {
        return Ok(false);
    }
    let mut entries = local_files::entries(&dir).map_err(|error| format!("{dir} could not be listed: {error}"))?;
    Ok(entries.any(|e| !e.file_name().to_string_lossy().ends_with(".sample")))
}

/// Sets the repo's own `core.hooksPath` when its tracked gate is unwired, no `core.hooksPath` is set at any scope and the
/// git dir holds no hook of its own. True when git now runs the gate.
pub fn wire_push_hook(dir: &str, env: &Env) -> Result<bool, String> {
    let HookStatus::Unwired { top, hook_dir } = push_hook_status(dir, env)? else { return Ok(false) };
    if run(&["config", "--get", "core.hooksPath"], &top, env)?.code != UNSET || has_own_hooks(&top, env)? {
        return Ok(false);
    }
    must(&["config", "--local", "core.hooksPath", hook_dir], &top, env)?;
    Ok(matches!(push_hook_status(&top, env)?, HookStatus::Wired { .. }))
}
