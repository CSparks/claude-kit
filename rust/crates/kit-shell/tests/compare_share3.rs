//! Share 3 of kit-shell gives the same answers as the JavaScript it ports.

mod common;

use kit_base::Env;
use kit_shell::hits::scan_types::{Hit, Removals, ScanContext, ScanOptions, ScanPolicy, Sweep};
use kit_shell::inert::kit_led::KitCall;
use kit_shell::inert::shell_variables::{assigned_values, Values};
use kit_shell::lead_command_walk::command_tokens;
use kit_shell::shell_lexer::{words, LexOptions};
use kit_shell::shell_segments::segments;
use kit_shell::targets::{
    blind_printer, builds_run_args, code_fed_hits, command_word, copy_variable, file_name_words, git_discards,
    patch_apply, powershell_parameter, powershell_runs_code, printer_substitutions, redirect_targets, shell_copy_target,
    touch_place, touch_target, variable_leader,
};
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

const SHELLS: [&str; 3] = ["bash", "powershell", ""];
const TOOLS: [&str; 5] = ["cp", "mv", "Copy-Item", "Move-Item", "install"];

struct Policy;

impl ScanPolicy for Policy {
    fn hit(&self, path: &str) -> Option<Hit> {
        (!path.contains("skip")).then(|| json!({ "path": path }))
    }
    fn code_hit(&self, _code: &str) -> Vec<Hit> {
        Vec::new()
    }
    fn read_script(&self, _path: &str) -> Option<String> {
        Some(String::new())
    }
}

impl Removals for Policy {
    fn unresolved(&self, operand: &str) -> Hit {
        json!({ "unresolved": operand })
    }
    fn sweep(&self, s: &Sweep) -> Hit {
        json!({ "sweep": s.verb, "path": s.path, "what": s.what, "always": s.always })
    }
}

/// The text after its first word and the space behind it.
fn arguments(text: &str) -> &str {
    let rest = text.trim_start();
    let word = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(rest.len());
    let after = rest[word..].trim_start();
    if word > 0 && after.len() < rest[word..].len() { after } else { text }
}

fn with_context(raw: &str, shell: &str, env: &Env, root: &str, run: impl FnOnce(&ScanContext) -> Vec<Hit>) -> Vec<Hit> {
    let parts = segments(raw, shell);
    let turns = TurnStore { dir: env!("CARGO_TARGET_TMPDIR").to_string(), uid: None, dry_run: true };
    let call = KitCall { cwd: root, kit_root: root, env, turns: &turns };
    let mut options = ScanOptions::new(&Policy, &call, shell);
    options.removals = Some(&Policy);
    let ctx = ScanContext {
        options,
        start_dir: root.to_string(),
        parts: &parts,
        raw,
        at: 0,
        vars: Values::new(),
        leaders: Values::new(),
        functions: Default::default(),
        touch_place_known: false,
        depth: 0,
    };
    run(&ctx)
}

fn answer(name: &str, s: &str, env: &Env, root: &str) -> Value {
    match name {
        "printsOnly" => json!(blind_printer::prints_only(s)),
        "parameterOf" => {
            // `split(/\s+/)` keeps an empty piece at either end.
            let spaces = |c: char| kit_shell::js::is_space(c);
            let mut pieces: Vec<&str> = s.split(spaces).filter(|p| !p.is_empty()).collect();
            if s.starts_with(spaces) || s.is_empty() {
                pieces.insert(0, "");
            }
            if s.ends_with(spaces) {
                pieces.push("");
            }
            let found = pieces.iter().map(|w| {
                powershell_parameter::parameter_of(w).map_or(Value::Null, |p| json!({ "name": p.name, "value": p.value }))
            });
            Value::Array(found.collect())
        }
        "runsCode" => json!(powershell_runs_code::runs_code(s)),
        "fromCommandWordOn" => {
            let found = words(s, LexOptions { blind: true, ..LexOptions::default() });
            let from = command_word::from_command_word_on(&found, |w| w.start, s);
            json!(from.iter().map(|w| w.start).collect::<Vec<_>>())
        }
        "maskFileNames" => json!(file_name_words::mask_file_names(s)),
        "substitutionBodies" => json!([
            printer_substitutions::substitution_bodies(s),
            printer_substitutions::heredoc_substitutions(s)
        ]),
        "launcherProblem" => json!(builds_run_args::launcher_problem(&command_tokens(s), root, env)),
        "expandBraces" => json!(shell_copy_target::expand_braces(s)),
        "tokenize" => json!([false, true].map(|ps| {
            let (tokens, open) = shell_copy_target::tokenize(s, ps);
            let tokens: Vec<_> = tokens.iter().map(|t| json!([t.v, t.quoted, t.impure, t.glob, t.other])).collect();
            json!([open, tokens])
        })),
        "copyTargets" => json!(TOOLS.map(|tool| {
            let found = shell_copy_target::copy_targets(tool, arguments(s));
            let proven = found.proven.map(|p| json!([p.sources, p.destination, p.landings, p.under, p.recursive, p.directory]));
            json!([proven, found.writes])
        })),
        "touchTargets" => json!([false, true]
            .map(|ps| touch_target::touch_targets(s, ps).map(|t| json!([t.files, t.no_create])))),
        "touchPlaceKnown" => {
            let parts = segments(s, "bash").parts;
            json!((0..parts.len()).map(|i| touch_place::touch_place_known(&parts, i, s, root, env)).collect::<Vec<_>>())
        }
        "patchTargets" => json!([0.0, 1.0, -1.0, f64::NAN].map(|strip| patch_apply::patch_targets(s, strip))),
        "appliesPatch" => json!(patch_apply::applies_patch(s)),
        "patchApplyHits" => json!(SHELLS.map(|shell| {
            let hits = with_context(s, shell, env, root, |ctx| patch_apply::patch_apply_hits(s, ctx));
            hits.iter().map(|h| h["path"].clone()).collect::<Vec<_>>()
        })),
        "discardsBlind" => json!(git_discards::discards_blind(s, env)),
        "discardHits" => json!(SHELLS
            .map(|shell| with_context(s, shell, env, root, |ctx| git_discards::discard_hits(s, ctx)))),
        "redirectTargets" => json!(SHELLS
            .iter()
            .flat_map(|shell| [false, true].map(|q| redirect_targets::redirect_targets(s, q, shell)))
            .collect::<Vec<_>>()),
        "copyVariable" => json!(["bash", "powershell"].map(|shell| {
            let parts = segments(s, shell);
            let visible = assigned_values(&parts, shell);
            let found = parts.parts.iter().enumerate().map(|(i, segment)| {
                let args = arguments(&segment.text);
                let found = copy_variable::copy_variable("cp", args, &parts, i, visible.get(i), shell);
                let advice = copy_variable::copy_variable_advice(found.as_ref(), shell);
                let row = found.map(|f| json!([f.operand, f.name, f.reason.map(|r| r.code())]));
                json!([row, advice])
            });
            found.collect::<Vec<_>>()
        })),
        "leaders" => json!(["bash", ""].map(|shell| {
            let parts = segments(s, shell);
            let values = variable_leader::leader_values(&parts, shell);
            let found = parts.parts.iter().enumerate();
            found.map(|(i, p)| variable_leader::resolve_leader(&p.text, values.get(i))).collect::<Vec<_>>()
        })),
        "feedsCode" => json!(SHELLS.map(|shell| code_fed_hits::feeds_code(s, shell, s))),
        _ => json!({ "unknown": name }),
    }
}

#[test]
fn share3_agrees_with_javascript() {
    let env = Env::from_process();
    let root = common::repo().to_string_lossy().into_owned();
    // `path.resolve` spells the root with the native separator.
    let root = kit_base::jspath::resolve(kit_base::jspath::Style::native(), &root, &[]);
    common::compare("share3", |name, input| answer(name, input, &env, &root));
}
