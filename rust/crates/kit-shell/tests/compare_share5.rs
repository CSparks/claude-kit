//! Share 5 of kit-shell gives the same answers as the JavaScript it ports.

mod common;

use kit_base::Env;
use kit_shell::inert::kit_led::KitCall;
use kit_shell::judges::delete_guidance::{delete_guidance, Refused};
use kit_shell::judges::fed_code_writes::fed_write_trigger;
use kit_shell::judges::given_code_writes::given_write_trigger;
use kit_shell::judges::hit_path_variables::hit_path;
use kit_shell::judges::inert_command::{is_inert_command, leader_of, InertCall};
use kit_shell::judges::search_outside::{resolved_segments, unresolved_target_note};
use kit_shell::judges::shell_source_write::{is_source_path, shell_source_writes};
use kit_shell::shell_segments::segments;
use kit_store::turn_state::TurnStore;
use kit_shell::judges::heredoc::heredoc_after;
use kit_shell::judges::identical_renames::identical_rename_targets;
use kit_shell::judges::redirect_operands::without_redirects;
use kit_shell::judges::redirect_writes::redirected_files;
use kit_shell::judges::search_shape::classify_calls;
use kit_shell::judges::search_targets::search_paths;
use kit_shell::judges::store_search::{file_operands, is_pattern_search, item_equivalent};
use kit_shell::judges::temp_argv_writes::temp_argv_proven;
use kit_shell::shell_lexer::{lex, LexOptions, TokenKind};
use kit_shell::shell_segments::shell_tokens;
use serde_json::{json, Value};

const VERBS: [&str; 9] =
    ["", "git restore", "git stash", "git stash push", "git config", "git pull --autostash", "git clean", "git rm", "git rebase"];

fn guidance(input: &str) -> Value {
    let Some(refusal) = input.strip_prefix("guidance|") else { return Value::Null };
    let cwd = common::repo();
    let mut answers = Vec::new();
    for verb in VERBS {
        for main_thread in [true, false] {
            for what in ["", "a,b"] {
                let holders: Vec<String> = what.split(',').filter(|_| !what.is_empty()).map(str::to_string).collect();
                let path = "src/a.rs";
                let cwd = cwd.to_str().unwrap_or("");
                let ctx = Refused { path, cwd, operand: "$F", verb, what, main_thread, holders: &holders };
                answers.push(delete_guidance(refusal, &ctx));
            }
        }
    }
    json!(answers)
}

fn judged(name: &str, input: &str, env: &Env) -> Value {
    let turns = TurnStore { dir: env!("CARGO_TARGET_TMPDIR").to_string(), uid: None, dry_run: true };
    let here = std::env::current_dir().unwrap_or_default();
    let here = here.to_str().unwrap_or("");
    let repo = common::repo();
    let repo = repo.to_str().unwrap_or("");
    let is_source = |path: &str| is_source_path(path, env);
    let call = KitCall { cwd: here, kit_root: repo, env, turns: &turns };
    let shells = ["", "bash", "powershell", "cmd"];
    match name {
        "fedWriteTrigger" => json!(shells.map(|shell| fed_write_trigger(input, shell, &is_source))),
        "givenWriteTrigger" => json!(shells.map(|shell| given_write_trigger(input, shell, &is_source))),
        "shellSourceWrites" => json!(["bash", "powershell"].map(|shell| shell_source_writes(input, &call, shell))),
        "isInertCommand" => json!(["bash", "powershell"].map(|shell| {
            let inert = InertCall { root: repo, shell, hook_cwd: here, kit_root: repo, env, turns: &turns };
            is_inert_command(input, &inert)
        })),
        "leaderOf" => json!(leader_of(input)),
        "resolvedSegments" => json!(resolved_segments(&segments(input, "bash"), "bash")),
        "unresolvedTargetNote" => json!(unresolved_target_note(&shell_tokens(input))),
        "hitPath" => {
            let hits = shell_source_writes(input, &call, "bash");
            json!(hits.iter().map(|hit| hit_path(hit, input, "bash", env)).collect::<Vec<_>>())
        }
        _ => json!({ "unknown": name }),
    }
}

fn answer(name: &str, input: &str, env: &Env) -> Value {
    let tokens = shell_tokens(input);
    match name {
        "heredocAfter" => heredoc_after(input, 0).map_or(Value::Null, |b| {
            json!({ "delimiter": b.delimiter, "body": b.body, "at": b.at, "start": b.start, "end": b.end })
        }),
        "withoutRedirects" => json!(without_redirects(&tokens)),
        "searchPaths" => json!([search_paths(&tokens, false), search_paths(&tokens, true)]),
        "fileOperands" => {
            let tool = tokens.first().map_or("", String::as_str);
            let rest = tokens.get(1..).unwrap_or(&[]);
            json!([file_operands(tool, rest), is_pattern_search(tool, rest, false), item_equivalent(input, "q.mjs")])
        }
        "classifyCalls" => json!([
            classify_calls("Bash", &json!({ "command": input })),
            classify_calls("Grep", &json!({ "pattern": input, "path": input })),
            classify_calls("Glob", &json!({ "pattern": input })),
        ]),
        "identicalRenameTargets" => {
            let mut found: Vec<String> = identical_rename_targets(&input.replace('\n', "\0")).into_iter().collect();
            found.sort();
            json!(found)
        }
        "tempArgvProven" => {
            let lexed = lex(input.trim(), LexOptions::shell("bash"));
            let quoted = lexed.tokens.iter().filter(|t| t.kind == TokenKind::Word && t.raw.starts_with('\''));
            json!(quoted.map(|t| temp_argv_proven(input, t)).collect::<Vec<_>>())
        }
        "redirectedFiles" => {
            let repo = common::repo();
            let start = repo.to_str().unwrap_or("");
            json!(["", "bash", "powershell", "cmd"].map(|shell| redirected_files(input, start, shell, &[], env)))
        }
        "deleteGuidance" => guidance(input),
        _ => judged(name, input, env),
    }
}

#[test]
fn share5_agrees_with_javascript() {
    let env = Env::from_process();
    common::compare("share5", |name, input| answer(name, input, &env));
}
