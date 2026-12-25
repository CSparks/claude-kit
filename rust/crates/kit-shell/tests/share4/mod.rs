//! The Rust side of the share 4 comparison, its answers shaped as share4.mjs gives them.

use kit_base::Env;
use kit_shell::hits::delete_operands::delete_operand_text;
use kit_shell::hits::git_calls::{commit_call, git_calls, GitCall};
use kit_shell::hits::in_place_edit::{awk_in_place_text, edits_in_place};
use kit_shell::hits::inert_argument_functions::inert_argument_functions;
use kit_shell::hits::install_owner::unowned_installs;
use kit_shell::hits::merge_file_hits::merge_file_hits;
use kit_shell::hits::package_install::{blank_argument_install, blank_segment_installs, leads_no_install};
use kit_shell::hits::printed_strings::mask_printed_strings;
use kit_shell::hits::quoted_operands::path_operands;
use kit_shell::hits::scan_types::{Ambiguous, Hit, Removals, ScanOptions, ScanPolicy, Sweep};
use kit_shell::hits::shell_invocation::shell_invocation;
use kit_shell::hits::shell_write_scan::patterns::fs_write;
use kit_shell::hits::shell_write_scan::scan_all_shell_writes;
use kit_shell::hits::shell_write_target::write_call_targets;
use kit_shell::hits::ssh_remote_mask::mask_ssh_remote;
use kit_shell::hits::test_pattern_mask::mask_test_pattern;
use kit_shell::inert::kit_led::KitCall;
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

const SHELLS: [&str; 3] = ["", "bash", "powershell"];

struct Gate {
    judges: bool,
}

impl ScanPolicy for Gate {
    fn hit(&self, path: &str) -> Option<Hit> {
        Some(json!({ "path": path }))
    }

    fn code_hit(&self, code: &str) -> Vec<Hit> {
        fs_write(code).map(|_| json!({ "code": code })).into_iter().collect()
    }

    fn read_script(&self, _path: &str) -> Option<String> {
        Some(String::new())
    }

    fn judges_ambiguity(&self) -> bool {
        self.judges
    }

    fn ambiguous(&self, unread: &Ambiguous) -> Option<Hit> {
        self.judges.then(|| ambiguity(unread))
    }
}

fn ambiguity(unread: &Ambiguous) -> Hit {
    json!({ "ambiguous": { "reason": unread.reason, "at": unread.at, "span": unread.span, "trigger": unread.trigger } })
}

impl Removals for Gate {
    fn unresolved(&self, operand: &str) -> Hit {
        json!({ "unresolved": operand })
    }

    fn sweep(&self, sweep: &Sweep) -> Hit {
        json!({ "sweep": sweep.what, "verb": sweep.verb, "path": sweep.path, "always": sweep.always })
    }
}

fn each(answer: impl Fn(&str) -> Value) -> Value {
    Value::Array(SHELLS.iter().map(|shell| answer(shell)).collect())
}

fn split(text: &str) -> Vec<String> {
    kit_shell::js::split_space(text).map(str::to_string).collect()
}

fn call(found: &GitCall) -> Value {
    let options: Vec<Value> = found.options.iter().map(|o| json!({ "flag": o.flag, "value": o.value })).collect();
    json!({
        "sub": found.sub, "args": found.args, "options": options, "dir": found.dir,
        "explicitDir": found.explicit_dir, "unparsed": found.unparsed,
    })
}

pub struct Context {
    env: Env,
    repo: String,
    turns: TurnStore,
}

impl Context {
    pub fn new() -> Context {
        let repo = crate::common::repo().to_string_lossy().into_owned();
        let turns = TurnStore { dir: env!("CARGO_TARGET_TMPDIR").to_string(), uid: None, dry_run: true };
        Context { env: Env::from_process(), repo, turns }
    }

    fn kit_call(&self) -> KitCall<'_> {
        KitCall { cwd: &self.repo, kit_root: &self.repo, env: &self.env, turns: &self.turns }
    }

    fn scan(&self, text: &str, gated: bool) -> Value {
        let gate = Gate { judges: gated };
        each(|shell| {
            let mut options = ScanOptions::new(&gate, &self.kit_call(), shell);
            options.exempt_by_destination = gated;
            options.judge_move_sources = !gated;
            options.removals = gated.then_some(&gate as &dyn Removals);
            Value::Array(scan_all_shell_writes(text, &options))
        })
    }

    pub fn answer(&self, name: &str, s: &str) -> Value {
        let env = &self.env;
        match name {
            "scan" => self.scan(s, true),
            "scanPlain" => self.scan(s, false),
            "writeTargets" => json!(write_call_targets(s)),
            "leadsNoInstall" => each(|shell| json!(leads_no_install(s, shell))),
            "blankArgument" => json!(blank_argument_install(s)),
            "blankSegment" => each(|shell| json!(blank_segment_installs(s, shell))),
            "unowned" => json!(unowned_installs(&split(s))),
            "sshMask" => json!(mask_ssh_remote(s)),
            "testPattern" => each(|shell| json!(mask_test_pattern(s, shell))),
            "printed" => each(|shell| json!(mask_printed_strings(s, shell))),
            "deleteText" => each(|shell| json!(delete_operand_text(s, shell))),
            "operands" => each(|shell| json!(path_operands(s, split(s), shell))),
            "inertFunctions" => {
                let mut names: Vec<String> = inert_argument_functions(s).into_iter().collect();
                names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
                json!(names)
            }
            "inPlace" => {
                let words = split(s);
                let mut found: Vec<bool> = ["sed", "perl", "awk"].iter().map(|t| edits_in_place(t, &words, s)).collect();
                found.push(awk_in_place_text(s));
                json!(found)
            }
            "invocation" => {
                let found = shell_invocation(&split(s));
                json!({ "inline": found.inline, "stdin": found.stdin, "script": found.script, "broken": found.broken })
            }
            "gitCalls" => each(|shell| Value::Array(git_calls(s, shell, &self.repo, env).iter().map(call).collect())),
            "commitCall" => {
                each(|shell| commit_call(s, shell, &self.repo, env).as_ref().map_or(Value::Null, call))
            }
            "mergeFile" => {
                let gate = Gate { judges: true };
                let options = ScanOptions::new(&gate, &self.kit_call(), "");
                Value::Array(merge_file_hits(s, &options))
            }
            other => panic!("no Rust twin for {other}"),
        }
    }
}
