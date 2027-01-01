//! PreToolUse (Bash|PowerShell): refuses a copyleft or unlicensed dependency before it enters an adopted repo
//! (hooks/license-guard.mjs, KIT-T022). A lookup that fails lets the command through; only a positive finding refuses.
//! `[allow-license: <reason>]` in the command or `CLAUDE_KIT_ALLOW_LICENSE=1` is the deliberate escape.
//! `DIFFERENCES.md` lists where this is stricter than the JavaScript.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, CheckError, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::{jstext, paths};
use kit_shell::deeper_commands::TOO_DEEP_MESSAGE;
use kit_shell::shell_segments::shell_of_tool;
use kit_store::exclusions::exclude_footer;
use regex::Regex;
use serde_json::Value;

mod license;
mod packages;
mod registry;

pub use license::Finding;
pub use packages::{cargo_packages, npm_packages};
pub use registry::{Live, Registry, Reply};

pub const CHECK: &dyn Check = &LicenseGuard;

const HOOK: &str = "license-guard";
const CHECK_ID: &str = "license";
const ESCAPE_ENV: &str = "CLAUDE_KIT_ALLOW_LICENSE";
const ESCAPE_VALUES: [&str; 3] = ["1", "true", "yes"];

static ESCAPE_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i-u:\[allow-license\b)").expect("a fixed pattern"));

pub struct LicenseGuard;

impl Check for LicenseGuard {
    fn name(&self) -> &'static str {
        HOOK
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        judge(call, &Live::default())
    }
}

/// The whole hook with the license lookups given, so a test reaches no registry.
pub fn judge(call: &Call, registry: &dyn Registry) -> Verdict {
    let command = command_of(call)?;
    if command.is_empty() || escaped(call, command) {
        return Ok(Answer::pass());
    }
    let shell = shell_of_tool(call.payload.tool_name());
    if packages::hides_one(command, shell) && judged_here(call) {
        return Ok(Answer::refuse(format!(
            "\nBLOCKED: a command that may add a dependency is hidden in this line, so its license cannot be looked up (KIT-T022). {TOO_DEEP_MESSAGE}\n{}",
            exclude_footer(HOOK, &call.transcript())
        )));
    }
    let npm= npm_packages(command, shell);
    let cargo = cargo_packages(command, shell);
    if (npm.is_empty() && cargo.is_empty()) || !judged_here(call) {
        return Ok(Answer::pass());
    }

    let mut blocked: Vec<(&str, Finding)> = Vec::new();
    let mut cleared: Vec<&str> = Vec::new();
    let mut unchecked: Vec<&str> = Vec::new();
    let mut missing: Option<&'static str> = None;
    let asked = npm.iter().map(|pkg| (pkg, false)).chain(cargo.iter().map(|pkg| (pkg, true)));
    for (pkg, is_crate) in asked {
        let (name, version) = packages::split_spec(pkg);
        let reply = if call.time_is_up() {
            Reply::Failed
        } else if is_crate {
            registry.crate_record(call, pkg)
        } else {
            registry.npm_view(call, pkg)
        };
        let judged = match reply {
            Reply::Text(text) if is_crate => license::of_crate(&text, version),
            Reply::Text(text) => Some(license::of_npm(&text)),
            Reply::Failed => None,
            Reply::NoTool(tool) => {
                missing = Some(tool);
                None
            }
        };
        match judged {
            Some(Some(finding)) => blocked.push((name, finding)),
            Some(None) => cleared.push(name),
            None => unchecked.push(name),
        }
    }

    let answer = if blocked.is_empty() {
        Answer::pass().note(&ledger_note(&cleared)).warn(&unchecked_note(&unchecked))
    } else {
        Answer::refuse(refusal_text(&blocked) + &exclude_footer(HOOK, &call.transcript()))
    };
    Ok(match missing {
        Some(tool) => answer.fault(CHECK_ID, format!("{tool} could not be started, so no license was looked up")),
        None => answer,
    })
}

/// Whether the command's folder is in an adopted repo. A folder that is on no local drive is not probed, and one git
/// could not speak for is not cleared: both are judged.
fn judged_here(call: &Call) -> bool {
    let dir = call.work_dir();
    if !is_local(dir, Style::native()) {
        return true;
    }
    let root = paths::git_root(dir, &call.env);
    if !root.is_empty() {
        return paths::adopted(&root);
    }
    let inside = jspath::join(Style::native(), &[dir, "any"]);
    paths::git_root_of_file_checked(&inside, &call.env).is_err()
}

/// The command, trimmed. One that is present and no text is a fault, as `.trim` on it is in the JavaScript.
fn command_of(call: &Call) -> Result<&str, CheckError> {
    match call.payload.tool_input().get("command") {
        Some(Value::String(text)) => Ok(jstext::trim(text)),
        None | Some(Value::Null | Value::Bool(false)) => Ok(""),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Ok(""),
        Some(_) => Err("command.trim is not a function".into()),
    }
}

fn escaped(call: &Call, command: &str) -> bool {
    let set = call.env.get(ESCAPE_ENV).unwrap_or("");
    ESCAPE_TOKEN.is_match(command) || ESCAPE_VALUES.iter().any(|value| set.eq_ignore_ascii_case(value))
}

fn ledger_note(cleared: &[&str]) -> String {
    if cleared.is_empty() {
        return String::new();
    }
    format!(
        "\nINFO (license-guard): {} — license OK.\n  Remember to add an entry to THIRD_PARTY_LICENSES if this is a new dep.\n\n",
        cleared.join(", ")
    )
}

fn unchecked_note(unchecked: &[&str]) -> String {
    if unchecked.is_empty() {
        return String::new();
    }
    format!("\nWARNING (license-guard): {} — license NOT checked: no answer named one. Check it by hand.\n\n", unchecked.join(", "))
}

fn refusal_text(blocked: &[(&str, Finding)]) -> String {
    let mut lines = vec![String::new(), "BLOCKED: copyleft or unlicensed dependency (KIT-T022).".into(), String::new()];
    for (pkg, finding) in blocked {
        let license = if finding.license.is_empty() { String::new() } else { format!(" (license: \"{}\")", finding.license) };
        lines.push(format!("  {pkg}  —  {}{license}", finding.reason));
    }
    lines.extend(
        [
            "",
            "Copyleft contamination of a private/commercial codebase is irreversible.",
            "Only permissive dependencies are allowed: MIT · Apache-2.0 · BSD · ISC · 0BSD.",
            "",
            "If this is a false positive or the use is genuinely legal (e.g. it is a",
            "devDependency that never ships, GPL tooling only used at build time, etc.),",
            "add a deliberate, logged escape:",
            "  • append [allow-license: <reason>] to the install command, or",
            "  • set CLAUDE_KIT_ALLOW_LICENSE=1.",
            "",
            "Then ADD an entry to THIRD_PARTY_LICENSES in the repo root explaining the",
            "license, the dep, and why it is acceptable.",
            "",
        ]
        .map(String::from),
    );
    lines.join("\n")
}
