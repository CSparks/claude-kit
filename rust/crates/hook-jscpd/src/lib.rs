//! PostToolUse (Write|Edit): the copy-paste detector over the edited file's folder (hooks/jscpd.mjs). A warning and a
//! gap log, never a refusal. It leaves first for data and document files, excluded and legacy paths, and where jscpd is
//! not installed; finding that out starts nothing. Where it is installed it starts one program, `node jscpd`.

use std::path::Path;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_edit_rules::legacy::under_legacy;
use hook_edit_rules::tools::node_script;
use kit_base::exec::run_status;
use kit_base::jspath::{self, Style};
use kit_base::paths;
use kit_store::config::legacy_dir;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::maintenance_log::log_gap;

pub const CHECK: &dyn Check = &Jscpd;

const CHECK_ID: &str = "duplication";
const THRESHOLD_PCT: &str = "5";
const MIN_LINES: &str = "8";
const MIN_TOKENS: &str = "50";
const TAIL: usize = 30;
const SKIP_EXT: [&str; 9] = ["lock", "sum", "json", "md", "yaml", "yml", "xml", "csv", "txt"];
const IGNORED: [&str; 6] = ["node_modules", "dist", "build", "target", ".venv", "vendor"];

pub struct Jscpd;

impl Check for Jscpd {
    fn name(&self) -> &'static str {
        "jscpd"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    /// The ordinary path of a machine with no jscpd starts nothing; where it is installed, its one run.
    fn budget(&self) -> Budget {
        Budget { ms: 5000, starts: 1 }
    }

    fn run(&self, call: &Call) -> Verdict {
        let env = &call.env;
        let file = call.payload.file_path();
        // Classified by the file the path leads to.
        let abs = jspath::resolve(Style::native(), &call.cwd, &[file]);
        let norm = abs.replace('\\', "/");
        if file.is_empty() || paths::is_vendored(&norm) || SKIP_EXT.contains(&paths::file_ext(&norm).as_str()) {
            return Ok(Answer::pass());
        }
        if !Path::new(&abs).exists() {
            return Ok(Answer::pass());
        }
        let dir = jspath::dirname(Style::native(), &abs);
        let root = paths::project_root(&dir);
        let legacy = legacy_dir(&root);
        if path_excluded(&root, CHECK_ID, &abs) || under_legacy(&root, &legacy, &abs, env) {
            return Ok(Answer::pass());
        }
        let Some(script) = node_script("jscpd", &dir, env) else {
            log_gap(env, "missing-tool", &root, "jscpd not installed (install: npm install -g jscpd)", call.clock.now_ms);
            return Ok(Answer::pass());
        };
        let ignored: Vec<String> = IGNORED.iter().copied().chain((!legacy.is_empty()).then_some(legacy.as_str())).map(|d| format!("**/{d}/**")).collect();
        let ignored = ignored.join(",");
        let args = [
            script.as_str(), "--silent", "--threshold", THRESHOLD_PCT, "--min-lines", MIN_LINES, "--min-tokens", MIN_TOKENS,
            "--reporters", "consoleFull", "--ignore", &ignored, &dir,
        ];
        let done = run_status("node", &args, &dir, env);
        // A report as well as a failing code, so a start that failed warns of nothing.
        if done.code == 0 || !done.out.to_lowercase().contains("duplicated lines") {
            return Ok(Answer::pass());
        }
        let lines: Vec<&str> = done.out.split('\n').filter(|line| !line.is_empty()).collect();
        let tail: Vec<String> = lines[lines.len().saturating_sub(TAIL)..].iter().map(|line| format!("  {line}")).collect();
        let text = format!("WARN [jscpd] duplication detected in {dir}:\n{}\n{}", tail.join("\n"), exclude_footer(CHECK_ID, &call.transcript()));
        log_gap(env, "duplication-warned", &dir, "jscpd flagged duplication above threshold", call.clock.now_ms);
        Ok(Answer::pass().note(&text))
    }
}
