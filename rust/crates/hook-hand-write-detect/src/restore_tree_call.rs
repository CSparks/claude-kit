//! A shell segment that runs the kit's restore-tree verb (hooks/lib/restore-tree-call.mjs): git's history, not the call, is
//! the author of every byte it writes.

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_shell::inert::node_args::node_script_name;
use kit_shell::shell_segments::{shell_args, to_path};
use regex::Regex;

const SCRIPT: &str = "restore-tree.mjs";

static VERB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^restore-tree(?:\.mjs)?$").expect("a fixed pattern"));
static ENV_ASSIGN: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[A-Za-z_][A-Za-z0-9_]*=").expect("a fixed pattern"));
static RUNNABLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.(?:exe|cmd|bat)$").expect("a fixed pattern"));

fn name_of(word: &str) -> String {
    RUNNABLE.replace(jspath::basename(Style::native(), word), "").into_owned()
}

/// True when the script at `path` is the kit's: a restore-tree.mjs sitting beside restore-tree/plan.mjs.
fn is_kit_script(path: &str, cwd: &str, env: &Env) -> bool {
    let style = Style::native();
    let Some(real) = jspath::realpath(&jspath::resolve(style, cwd, &[&to_path(path, env)])) else { return false };
    jspath::basename(style, &real) == SCRIPT && Path::new(&jspath::join(style, &[&jspath::dirname(style, &real), "restore-tree", "plan.mjs"])).exists()
}

/// True for the bare command `restore-tree`, or `node` running the kit's script. Leading assignments are skipped.
pub fn restore_tree_call(text: &str, cwd: &str, env: &Env) -> bool {
    let mut words = shell_args(text);
    let assignments = words.iter().take_while(|word| ENV_ASSIGN.is_match(word)).count();
    words.drain(..assignments);
    let Some(first) = words.first() else { return false };
    if VERB.is_match(&name_of(first)) {
        return !first.contains(['\\', '/']);
    }
    if !name_of(first).eq_ignore_ascii_case("node") || node_script_name(&words[1..]).to_lowercase() != SCRIPT {
        return false;
    }
    words.iter().skip(1).find(|word| name_of(word).to_lowercase() == SCRIPT).is_some_and(|word| is_kit_script(word, cwd, env))
}
