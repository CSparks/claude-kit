//! Whether a shell call can write a hand-authored source file at all (hooks/lib/inert-command.mjs). A call that cannot
//! is never blamed for a source file that changed while it ran.
//!
//! Inert: every command the line runs is a generator, a reader, a kit verb, a build or test runner, a shell keyword or an
//! assignment, and no redirect aims at a source file inside the repo. A published runtime script that writes only the kit
//! store is a kit verb by its resolved path. Anything else stays attributable, as does a reader whose arguments write or
//! run, and what a `case` arm or `function` body runs is judged (reader_writes).

use std::sync::LazyLock;

use kit_base::Env;
use kit_store::turn_state::TurnStore;
use regex::Regex;

use crate::inert::kit_led::KitCall;
use crate::inert::kit_runtime_script::is_kit_runtime_script;
use crate::inert::move_lines_call::move_lines_call;
use crate::inert::node_args::{node_loaded_modules, node_script_name, node_script_path, node_test_files};
use crate::js;
use crate::lands_outside_repo::lands_outside_repo;
use crate::shell_cwd::command_cwd;
use crate::shell_segments::{blind_segments, segments, shell_args, Segment, Segments};
use crate::source_path::is_source_path;
use crate::targets::redirect_targets::redirect_targets;

use super::copy_landing::{copies_no_source, Landing};
use super::pattern;
use super::reader_writes::{case_arm, function_body, in_arm, writes_or_runs};

const BUILDS_RUN: &str = "--run";

static GENERATORS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)^(?:git|cargo|rustc|rustfmt|clippy-driver|npm|npx|pnpm|yarn|bun|make|cmake|ninja|dotnet|go|gofmt|prettier|eslint|black|ruff|isort|tsc|vite|esbuild|wasm-pack|gradle|gradlew|mvn|mvnw|bazel|adb|pytest|jest|vitest|mocha|cd|true|false|:)$")
});
// Commands that only read or print. sed and awk are judged separately.
static READERS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)^(?:cat|head|tail|less|more|wc|ls|stat|file|diff|cmp|grep|egrep|fgrep|rg|ag|ack|sort|uniq|cut|tr|echo|printf|pwd|date|sleep|which|whoami|tasklist|read|test|\[|\[\[|export|unset|local|declare)$")
});
static SED_IN_PLACE: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"[{}](?:--in-place(?-u:\b)|-[A-Za-z]*i)", js::SPACE_CLASS)));
static SED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^sed$"));
static AWK: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:awk|gawk|mawk|nawk)$"));
// An awk program writes through a redirect or pipe on print, system(), a getline pipe, inplace, or a loaded file.
static AWK_WRITES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?-u:\b)system[{s}]*\(|(?-u:\b)print(?:f)?(?-u:\b)[^;}}\n]*[>|]|\|[{s}]*getline(?-u:\b)|(?-u:\b)getline(?-u:\b)[^;}}\n]*<|(?-u:\b)inplace(?-u:\b)|[{s}]-f(?-u:\b)|--file(?-u:\b)|--source(?-u:\b)|[{s}]-i(?-u:\b)",
        s = js::SPACE_CLASS
    ))
});
static CALL_OPERATOR: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[&.]$"));
static TIMEOUT_WRAPPER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^timeout$"));
static DURATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]+(?:\.[0-9]+)?[smhd]?$"));
// A program a cargo build left under target/<profile>/.
static BUILT_EXE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)(?:^|[\\/])target[\\/](?:[A-Za-z0-9_.-]+[\\/])?(?:debug|release)[\\/](?:(?:deps|examples)[\\/])?[^\\/]+$")
});
// PowerShell cmdlets that only select, filter, format or print, and the ones that move a location.
static PS_READERS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)^(?:Set-Location|Push-Location|Pop-Location|Select-Object|Select-String|Where-Object|Out-String|Out-Host|Measure-Object|Sort-Object|Format-Table|Format-List|Get-Content|Get-ChildItem|Get-Item|Test-Path|Write-Output|Write-Host|sls|gc|gci|sl|select|where|measure)$")
});
static PS_WRITES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)(?-u:\b)(?:Set-Content|Add-Content|Out-File|Tee-Object|Remove-Item|Copy-Item|Move-Item|New-Item|Rename-Item|Invoke-Expression|iex|WriteAll[A-Za-z0-9_]+|File\]::)|>")
});
static PURE_READERS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)^(?:nl|tac|rev|paste|comm|fold|column|basename|dirname|realpath|readlink|du|df|jq|sha1sum|sha256sum|md5sum|cksum|tree)$")
});
static DIRECTORY_MAKERS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^mkdir$"));
static BROKER_CLIENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:submit|wait|watch|broker)\.mjs$"));
// The build budget's readout only reads; `--run "<command>"` starts that command, which is judged as itself.
static BUILDS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^builds$"));
static ENV_ASSIGN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static KEYWORD_ONLY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:for|select|esac|done|fi|\}|\))$"));
static KEYWORD_THEN_COMMAND: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:do|then|else|elif|if|while|until|time|!)$"));
static SHELL_QUOTING: LazyLock<Regex> = LazyLock::new(|| pattern(r#"["'`\\]"#));
static NODE_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)NODE_"));
static ENVIRONMENT_BUILTIN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)^(?:export|declare|typeset|readonly|local|read|eval|source|set|unset|alias|function|env)$")
});
static FUNCTION_DEFINITION: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\([{}]*\)", js::SPACE_CLASS)));
static COPY_TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:cp|mv)$"));
static PRINTF: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^printf$"));
static NODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^node$"));
// A kit verb that only reads or writes the kit store, by its bare name as typed.
static KIT_STORE_VERB: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:t|cap|rem|q|asked|gate-strictness)$"));
// code-graph reads, and writes the file --out names.
static CODE_GRAPH_VERB: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^code-graph$"));
static CODE_GRAPH_OUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--out(?:=|$)"));

/// What the judgement reads besides the command.
#[derive(Clone, Copy)]
pub struct InertCall<'a> {
    pub root: &'a str,
    /// `bash`, `powershell`, or empty.
    pub shell: &'a str,
    /// The directory the hook runs in.
    pub hook_cwd: &'a str,
    /// The kit copy the running hooks come from.
    pub kit_root: &'a str,
    pub env: &'a Env,
    pub turns: &'a TurnStore,
}

struct Context<'a> {
    call: InertCall<'a>,
    cwd: String,
    into_source: bool,
    line: &'a str,
    shaped: bool,
    lone: bool,
}

fn name_of(word: &str) -> String {
    let line_end = word.find(['\n', '\r', '\u{2028}', '\u{2029}']).unwrap_or(word.len());
    let (head, tail) = word.split_at(line_end);
    let name = format!("{}{tail}", head.rsplit(['\\', '/']).next().unwrap_or(head));
    let cut = name.len().checked_sub(4).filter(|&at| {
        [".exe", ".bat", ".cmd"].iter().any(|ext| name.as_bytes()[at..].eq_ignore_ascii_case(ext.as_bytes()))
    });
    cut.map_or_else(|| name.clone(), |at| name[..at].to_string())
}

/// The words past the leading assignments, call operators, group openers and wrappers, and whether any assignment or
/// call operator was dropped.
fn leading_parts(text: &str) -> (Vec<String>, bool) {
    let mut words = shell_args(text);
    let mut assigned = false;
    while let Some(first) = words.first() {
        if ENV_ASSIGN.is_match(first) || CALL_OPERATOR.is_match(first) {
            words.remove(0);
            assigned = true;
        } else if first.starts_with(['(', '{']) {
            let rest = first.trim_start_matches(['(', '{']).to_string();
            if rest.is_empty() {
                words.remove(0);
            } else {
                words[0] = rest;
            }
        } else if KEYWORD_THEN_COMMAND.is_match(first) {
            words.remove(0);
        } else if TIMEOUT_WRAPPER.is_match(first) {
            words.remove(0);
            while words.first().is_some_and(|w| w.starts_with('-')) {
                words.remove(0);
            }
            if words.first().is_some_and(|w| DURATION.is_match(w)) {
                words.remove(0);
            }
        } else {
            break;
        }
    }
    (words, assigned)
}

/// The program a segment runs: its first word past leading assignments, path and .exe/.bat/.cmd dropped.
pub fn leader_of(text: &str) -> String {
    name_of(leading_parts(text).0.first().map_or("", String::as_str))
}

/// A segment that can shape the environment of the kit call beside it.
fn shapes_environment(text: &str) -> bool {
    let (words, assigned) = leading_parts(text);
    let leader = name_of(words.first().map_or("", String::as_str));
    assigned
        || ENVIRONMENT_BUILTIN.is_match(&leader)
        || FUNCTION_DEFINITION.is_match(text)
        || (PRINTF.is_match(&leader) && words.iter().any(|word| word.starts_with("-v")))
}

fn shapes_environment_anywhere(command: &str, pieces: &[Segment], env: &Env) -> bool {
    NODE_NAME.is_match(&SHELL_QUOTING.replace_all(command, ""))
        || pieces.iter().any(|piece| shapes_environment(&piece.text))
        || !node_loaded_modules(&shell_args(env.get("NODE_OPTIONS").unwrap_or(""))).is_empty()
}

/// The line is one call, at most preceded by `cd` moves.
fn is_lone_call(parts: &Segments) -> bool {
    !parts.ambiguous()
        && parts.parts.iter().filter(|part| !js::trim(&part.text).is_empty() && leader_of(&part.text) != "cd").count() == 1
}

/// The text with each `$(...)` and backtick span cut out, and the commands those held.
fn split_substitutions(text: &str) -> (String, Vec<String>) {
    let mut outer = String::new();
    let mut inner = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(body) = rest.strip_prefix("$(") {
            let mut depth = 1usize;
            let end = body.char_indices().find(|&(_, c)| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                depth == 0
            });
            let (held, after) = end.map_or((body, ""), |(at, _)| (&body[..at], &body[at + 1..]));
            inner.push(held.to_string());
            rest = after;
        } else if let Some((held, after)) = rest.strip_prefix('`').and_then(|body| body.split_once('`')) {
            inner.push(held.to_string());
            rest = after;
        } else {
            outer.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    (outer, inner)
}

/// A redirect that could write a source file of the repo. A line whose quoting cannot be trusted fails closed.
fn redirects_into_source(command: &str, call: &InertCall, cwd: &str) -> bool {
    let parts = segments(command, call.shell);
    if parts.ambiguous() {
        return parts.text.contains('>');
    }
    redirect_targets(&parts.text, true, call.shell).iter().any(|raw| {
        let target = raw.strip_prefix(['"', '\'']).unwrap_or(raw);
        let target = target.strip_suffix(['"', '\'']).unwrap_or(target);
        if target == "/dev/null" {
            return false;
        }
        target.contains(['$', '`', '*', '?'])
            || (is_source_path(target, call.env) && !lands_outside_repo(target, call.root, cwd, call.env))
    })
}

/// A node test run whose every file sits inside the repo.
fn is_test_run(args: &[String], ctx: &Context) -> bool {
    node_test_files(args).is_some_and(|files| {
        files.iter().all(|f| !f.contains(['$', '`', '*', '?']) && !lands_outside_repo(f, ctx.call.root, &ctx.cwd, ctx.call.env))
    })
}

fn inert_segment(text: &str, ctx: &Context) -> bool {
    let (outer, inner) = split_substitutions(text);
    if !inner.iter().all(|c| is_inert(c, ctx)) {
        return false;
    }
    let words = leading_parts(&outer).0;
    let Some(first) = words.first() else { return true };
    if KEYWORD_ONLY.is_match(first) {
        return true;
    }
    let held = match first.as_str() {
        "case" => Some(case_arm(&words)),
        "in" => Some(in_arm(&words)),
        "function" => Some(function_body(&words)),
        _ => None,
    };
    if let Some(held) = held {
        return held.is_some_and(|commands| is_inert(&commands, ctx));
    }
    let kit = KitCall { cwd: &ctx.cwd, kit_root: ctx.call.kit_root, env: ctx.call.env, turns: ctx.call.turns };
    if let Some(moved) = move_lines_call(&outer, &kit) {
        return moved.problem.is_empty();
    }
    let leader = name_of(first);
    if GENERATORS.is_match(&leader) {
        return true;
    }
    if KIT_STORE_VERB.is_match(first) {
        return !ctx.shaped && !ctx.into_source;
    }
    if CODE_GRAPH_VERB.is_match(first) {
        return !ctx.shaped && !ctx.into_source && !words.iter().any(|word| CODE_GRAPH_OUT.is_match(word));
    }
    if COPY_TOOL.is_match(&leader) {
        let landing = Landing { root: ctx.call.root, line: ctx.line, cwd: ctx.call.hook_cwd, env: ctx.call.env };
        return !ctx.into_source && copies_no_source(&outer, &landing);
    }
    let reads_only = (READERS.is_match(&leader)
        || PURE_READERS.is_match(&leader)
        || DIRECTORY_MAKERS.is_match(&leader)
        || (SED.is_match(&leader) && !SED_IN_PLACE.is_match(&outer))
        || (AWK.is_match(&leader) && !AWK_WRITES.is_match(&outer)))
        && !writes_or_runs(&leader, &words[1..], text);
    let ps_reads = PS_READERS.is_match(&leader) && !PS_WRITES.is_match(&outer);
    if reads_only || ps_reads || BUILT_EXE.is_match(first) {
        return !ctx.into_source;
    }
    if BUILDS.is_match(&leader) {
        let run = words.iter().position(|w| w == BUILDS_RUN);
        return !ctx.into_source && run.is_none_or(|at| words.get(at + 1).is_some_and(|command| is_inert(command, ctx)));
    }
    if !NODE.is_match(&leader) {
        return false;
    }
    let args = &words[1..];
    let script = node_script_name(args);
    let by_path = !ctx.into_source
        && !ctx.shaped
        && (BROKER_CLIENT.is_match(&script)
            || (ctx.lone && is_kit_runtime_script(&node_script_path(args), &ctx.cwd, ctx.call.env)));
    is_test_run(args, ctx) || by_path
}

fn pieces_of(command: &str, parts: Segments) -> Vec<Segment> {
    if parts.ambiguous() { blind_segments(command) } else { parts.parts }
}

fn is_inert(command: &str, ctx: &Context) -> bool {
    pieces_of(command, segments(command, ctx.call.shell))
        .iter()
        .all(|piece| js::trim(&piece.text).is_empty() || inert_segment(&piece.text, ctx))
}

pub fn is_inert_command(command: &str, call: &InertCall) -> bool {
    let cwd = command_cwd(command, call.root, None, "", call.env);
    let parts = segments(command, call.shell);
    let lone = is_lone_call(&parts);
    let shaped = shapes_environment_anywhere(command, &pieces_of(command, parts), call.env);
    let into_source = redirects_into_source(command, call, &cwd);
    is_inert(command, &Context { call: *call, cwd, into_source, line: command, shaped, lone })
}
