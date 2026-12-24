//! The Rust side of the share 2 comparison: each function of `compare/share2.mjs` by the same name, its answer shaped
//! as the JavaScript's.

use kit_base::Env;
use kit_shell::git_subcommand::GitCommand;
use kit_shell::inert::git_call_policy::{git_call_problem, GitLine};
use kit_shell::inert::git_run_commands::{git_run_commands, raw_git_call};
use kit_shell::inert::heredoc_split::{interpreter_mentions, names_interpreter, split_heredocs, HeredocSplit};
use kit_shell::inert::inert_code_body::proven_inert;
use kit_shell::inert::inert_spans::{blank_spans, inert_spans, kit_prose_spans, pipes_only_into_readers};
use kit_shell::inert::kit_led::{kit_led, KitCall};
use kit_shell::inert::kit_runtime_script::is_kit_runtime_script;
use kit_shell::inert::move_lines_call::move_lines_call;
use kit_shell::inert::node_args::{
    is_node_inline_flag, node_loaded_modules, node_script_name, node_script_path, node_test_files,
};
use kit_shell::inert::own_q_call::own_q_call;
use kit_shell::inert::prose_segments::mask_kit_prose;
use kit_shell::inert::shell_capable_code::is_shell_capable;
use kit_shell::inert::shell_substitutions::{substitution_end, substitutions};
use kit_shell::inert::shell_variables::{
    assigned_values, bash_assignments, expand_variables, preceding_values, why_unresolved, writes_to, Values,
};
use kit_shell::shell_segments::{segments, shell_args};
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

use crate::common::repo;

const SHELLS: [&str; 3] = ["", "bash", "powershell"];

pub struct Context {
    env: Env,
    repo: String,
    turns: TurnStore,
}

fn sorted(values: &Values) -> Value {
    let mut pairs: Vec<(&String, &String)> = values.iter().collect();
    pairs.sort();
    json!(pairs)
}

/// The names behind each `$` or `${`.
fn names(text: &str) -> Vec<&str> {
    text.match_indices('$')
        .filter_map(|(at, _)| {
            let rest = &text[at + 1..];
            let rest = rest.strip_prefix('{').unwrap_or(rest);
            let len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
            let name = &rest[..len];
            name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_').then_some(name)
        })
        .collect()
}

fn variables(s: &str, shell: &str) -> Value {
    let parts = segments(s, shell);
    let assigned = assigned_values(&parts, shell);
    let preceding = preceding_values(&parts, shell);
    let each: Vec<Value> = parts
        .parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let why: Vec<Value> = names(&part.text)
                .into_iter()
                .map(|name| {
                    let why = why_unresolved(&parts, i, name, shell, Some(&assigned[i]))
                        .map_or_else(|| json!({ "threw": "TypeError" }), |u| json!(u.code()));
                    json!([writes_to(&parts.text, name, shell), why])
                })
                .collect();
            json!({
                "assigned": sorted(&assigned[i]),
                "preceding": sorted(&preceding[i]),
                "expanded": [
                    expand_variables(&part.text, Some(&assigned[i]), shell),
                    expand_variables(&part.text, Some(&preceding[i]), shell),
                ],
                "why": why,
            })
        })
        .collect();
    json!(each)
}

fn split_json(split: HeredocSplit) -> Value {
    let expanded: Vec<Value> = split.expanded.iter().map(|e| json!({ "text": e.text, "at": e.at })).collect();
    let heredocs: Vec<Value> = split
        .heredocs
        .iter()
        .map(|h| {
            json!({
                "body": h.body, "quoted": h.quoted, "targets": h.targets, "lead": h.lead,
                "operator": [h.operator.0, h.operator.1], "span": [h.span.0, h.span.1], "cut": h.cut,
            })
        })
        .collect();
    json!({
        "bare": split.bare, "expanded": expanded, "heredocs": heredocs, "codeAts": split.code_ats,
        "exact": split.exact, "pipedCode": split.piped_code,
    })
}

fn git_json(git: &GitCommand) -> Value {
    let options: Vec<Value> = git.options.iter().map(|o| json!({ "flag": o.flag, "value": o.value })).collect();
    let config: serde_json::Map<String, Value> = git.config.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    json!({ "sub": git.sub, "args": git.args, "dir": git.dir, "config": config, "options": options })
}

fn write_word(text: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    text.split(|c| !word(c)).any(|w| ["rm", "cp", "mv", "tee"].contains(&w))
}

impl Context {
    pub fn new() -> Self {
        let repo = repo().to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR);
        let turns = TurnStore { dir: env!("CARGO_TARGET_TMPDIR").to_string(), uid: None, dry_run: true };
        Context { env: Env::from_process(), repo, turns }
    }

    fn call(&self) -> KitCall<'_> {
        KitCall { cwd: &self.repo, kit_root: &self.repo, env: &self.env, turns: &self.turns }
    }

    fn git_calls(&self, s: &str) -> Value {
        let Some(git) = raw_git_call(s) else { return Value::Null };
        let problem = |lead: &[&str], shell: &str| {
            let lead: Vec<String> = lead.iter().map(|w| w.to_string()).collect();
            git_call_problem(&git, &GitLine { lead: &lead, raw: s, shell, blind: false, env: &self.env })
        };
        let run: Vec<Value> = [false, true]
            .iter()
            .map(|&blind| {
                let run = git_run_commands(&git, blind);
                json!({ "texts": run.texts, "problem": run.problem })
            })
            .collect();
        let leads: [&[&str]; 4] = [&[], &["A=1"], &["env", "-i"], &["CARGO_X=1"]];
        let problems: Vec<String> = leads.iter().map(|lead| problem(lead, "bash")).collect();
        json!({ "git": git_json(&git), "run": run, "problem": problems, "powershell": problem(&[], "powershell") })
    }

    pub fn answer(&self, name: &str, s: &str) -> Value {
        let call = self.call();
        let args = shell_args(s);
        match name {
            "shellCapable" => json!(is_shell_capable(s)),
            "provenInert" => json!(["python", "node", "any"].map(|kind| proven_inert(s, kind))),
            "substitutionList" => json!(SHELLS.map(|shell| {
                let all = substitutions(s, shell);
                let found: Vec<Value> = all
                    .found
                    .iter()
                    .map(|f| json!({ "start": f.start, "end": f.end, "body": f.body, "quoted": f.quoted }))
                    .collect();
                let at = all.unreadable_at.map_or(-1, |at| at as i64);
                json!({ "found": found, "unreadable": all.unreadable, "unreadableAt": at })
            })),
            "substitutionEnd" => {
                let units: Vec<u16> = s.encode_utf16().collect();
                let opens = |i: usize| {
                    units[i] == u16::from(b'`') || (units[i] == u16::from(b'$') && units.get(i + 1) == Some(&u16::from(b'(')))
                };
                let end = |i: usize, ps: bool| substitution_end(&units, i, ps).map_or(-1, |e| e as i64);
                json!((0..units.len()).filter(|&i| opens(i)).map(|i| [end(i, false), end(i, true)]).collect::<Vec<_>>())
            }
            "nodeArgs" => json!([&args[..], args.get(1..).unwrap_or_default()].map(|args| json!({
                "inline": args.iter().map(|a| is_node_inline_flag(a)).collect::<Vec<_>>(),
                "loaded": node_loaded_modules(args),
                "path": node_script_path(args),
                "name": node_script_name(args),
                "tests": node_test_files(args),
            }))),
            "variables" => json!(SHELLS.map(|shell| variables(s, shell))),
            "bashAssignments" => json!(bash_assignments(s)),
            "inertSpans" => json!(SHELLS.map(|shell| {
                let inert = inert_spans(s, shell);
                json!([inert, kit_prose_spans(s, shell), pipes_only_into_readers(s, shell), blank_spans(s, &inert)])
            })),
            "heredocs" => json!(SHELLS.map(|shell| {
                json!([split_heredocs(s, shell).map(split_json), names_interpreter(s, shell)])
            })),
            "mentions" => json!(interpreter_mentions(s)),
            "maskProse" => json!(["bash", "powershell"].map(|shell| mask_kit_prose(s, shell, &call, &write_word))),
            "kitLed" => json!(kit_led(s, &call)),
            "moveLines" => {
                json!(move_lines_call(s, &call).map(|m| json!({ "problem": m.problem, "paths": m.paths })))
            }
            "runtimeScript" => {
                json!(args.iter().map(|w| is_kit_runtime_script(w, &self.repo, &self.env)).collect::<Vec<_>>())
            }
            "ownQ" => json!(args.iter().map(|w| own_q_call(s, w, &call)).collect::<Vec<_>>()),
            "gitCalls" => self.git_calls(s),
            other => panic!("no Rust twin for {other}"),
        }
    }
}
