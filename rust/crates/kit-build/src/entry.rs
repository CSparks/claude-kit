//! `kit-build [--kit <root>] [--node <program>] <tool> <args...>`: carries out one call of cargo, cargo-nextest or cargo-ndk and
//! answers with its exit code.
//!
//! A call that compiles nothing, or one made by a build that already holds cores, runs untouched, a clean only of a folder
//! nobody else uses. With `--shim` in front, as the build shims call it, a build goes to the Node runner where the variable or
//! the budget file names that one, or the system is not Windows.
//!
//! `kit-build log [<project>] [--since 2h] [--failed]` reads the build log back; `builds --log` hands over to it.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::build_budget::{budget_config_path, project_switch};
use kit_broker::builds::build_run::find_real;
use kit_broker::builds::shim_path;
use kit_store::command::Call;

use crate::child::{exit_code, start, Output};
use crate::clean_guard::clean_refusal;
use crate::clean_line::CLEAN;
use crate::command::{judge, Judged, CARGO, TOOLS};
use crate::machine::now_ms;
use crate::{job_pool, log_reader};
use crate::run::{run_gated, Build};
use crate::waiting::not_built;

pub const EXIT_NOT_FOUND: i32 = 127;
pub const EXIT_NOT_STARTED: i32 = 126;
pub const EXIT_REFUSED: i32 = 64;
pub const EXIT_QUEUED: i32 = 75;
pub const HELD_ENV: &str = "CLAUDE_KIT_BUILD_HELD";
/// The word that has this program run a copy of a built one ([`crate::run_copy`]).
pub const RUN_COPY: &str = "run-copy";
/// The word that has this program sweep the build folders, where no service does it.
pub const SWEEP: &str = "sweep";
/// `node` gives a call to the Node runner, whatever the budget file says.
pub const RUNNER_ENV: &str = "CLAUDE_KIT_BUILD_RUNNER";
const NODE: &str = "node";
const DEPTH_ENV: &str = "CLAUDE_KIT_SHIM_DEPTH";
const MAX_DEPTH: i64 = 6;
const NODE_RUNNER: &str = "scripts/broker/build-run.mjs";

/// The kit this program belongs to.
#[derive(Clone, Debug, Default)]
pub struct Kit {
    pub root: String,
    /// The node program, empty when there is none.
    pub node: String,
}

fn runner_of(root: &str) -> String {
    jspath::join(Style::native(), &[root, NODE_RUNNER])
}

/// Both checkout and published runtimes carry the native program manifest.
fn root_of_program() -> String {
    let program = std::env::current_exe().unwrap_or_default();
    root_above(&program)
}

fn root_above(program: &Path) -> String {
    let holds = |dir: &&Path| dir.join("rust/published-programs.json").is_file();
    program.ancestors().skip(1).find(holds).map_or_else(String::new, |dir| dir.to_string_lossy().into_owned())
}

/// How many build shims deep this start is.
fn depth(env: &Env) -> i64 {
    env.get(DEPTH_ENV).and_then(|depth| depth.parse().ok()).unwrap_or(0)
}

/// The environment of a program this one starts, one shim deeper.
pub fn deeper(env: &Env) -> Env {
    let mut env = env.clone();
    env.set(DEPTH_ENV, &(depth(&env) + 1).to_string());
    env
}

fn run_untouched(real: &str, args: &[String], env: &Env) -> i32 {
    let Some(mut child) = start(real, args, &deeper(env), None, Output::Inherit) else { return EXIT_NOT_STARTED };
    child.wait().map_or(EXIT_NOT_STARTED, exit_code)
}

/// Gives the call to the Node runner.
fn run_in_node(kit: &Kit, tool: &str, args: &[String], env: &Env, why: &str) -> i32 {
    if kit.root.is_empty() || kit.node.is_empty() {
        eprintln!("{}", not_built(&format!("{why}, and that runner or node was not found")));
        return EXIT_NOT_STARTED;
    }
    let mut env = env.clone();
    env.set(RUNNER_ENV, NODE);
    let call = [[runner_of(&kit.root), tool.to_string()].as_slice(), args].concat();
    let Some(mut child) = start(&kit.node, &call, &env, None, Output::Inherit) else { return EXIT_NOT_STARTED };
    child.wait().map_or(EXIT_NOT_STARTED, exit_code)
}

/// Why the Node runner carries out a build the shim was asked for, `None` when this program does.
fn of_node(cwd: &str, env: &Env) -> Option<&'static str> {
    if !cfg!(windows) {
        return Some("the Rust runner runs on Windows alone");
    }
    let named = env.non_empty(RUNNER_ENV).map(str::to_string);
    let named = named.or_else(|| project_switch(&budget_config_path(env), "runner", cwd));
    (named.as_deref() == Some(NODE)).then_some("this project's builds go to the kit's other build runner")
}

fn carry_out(kit: &Kit, tool: &str, real: &str, args: &[String], judged: &Judged, cwd: &str, env: &Env) -> i32 {
    if !judged.compiles || env.non_empty(HELD_ENV).is_some() {
        return run_untouched(real, args, env);
    }
    let cargo = if tool == CARGO { real.to_string() } else { find_real(CARGO, env, &kit.root, cwd).unwrap_or_else(|| CARGO.to_string()) };
    // Reuse the scope query when identifying a test harness after the queue grants cores.
    let event;
    let env = if crate::harness::requested(judged, args) {
        event = env.for_event();
        &event
    } else {
        env
    };
    run_gated(&Build { kit, tool, real, cargo: &cargo, args, judged, cwd, env })
}

fn sweep_here(call: Call) -> i32 {
    let Some(answer) = kit_sweep::command::run(&call) else {
        eprintln!("kit-build sweep: {}", kit_sweep::command::USAGE);
        return EXIT_REFUSED;
    };
    print!("{}", answer.stdout);
    eprint!("{}", answer.stderr);
    answer.code
}

pub fn main(mut args: Vec<String>) -> i32 {
    let mut kit = Kit::default();
    while args.len() > 1 && (args[0] == "--kit" || args[0] == "--node") {
        let value = args.remove(1);
        if args.remove(0) == "--kit" { kit.root = value } else { kit.node = value }
    }
    let by_shim = args.first().is_some_and(|word| word == "--shim");
    if by_shim {
        args.remove(0);
    }
    let env = Env::from_process();
    if args.first().is_some_and(|word| word == "log") {
        return log_reader::main(&args[1..], &env);
    }
    if args.first().is_some_and(|word| word == "pool") {
        return job_pool::serve(&args[1..]);
    }
    let cwd = std::env::current_dir().map(|dir| dir.to_string_lossy().into_owned()).unwrap_or_default();
    if kit.root.is_empty() {
        kit.root = root_of_program();
    }
    if args.first().is_some_and(|word| word == SWEEP) {
        return sweep_here(Call::new(args.split_off(1), cwd, env, kit.root, now_ms()));
    }
    let Some((tool, args)) = args.split_first().filter(|(tool, _)| TOOLS.contains(&tool.as_str())) else {
        eprintln!("usage: kit-build [--kit <root>] [--node <program>] cargo <args...>, or kit-build log [<project>] [--since 2h] [--failed]");
        return EXIT_REFUSED;
    };
    if depth(&env) >= MAX_DEPTH {
        let why = format!("{tool}: the build shim has started itself {MAX_DEPTH} times in a row; stopped. A shim folder is ahead of the real {tool} on PATH and no real one was found past it (KIT-T1830)");
        eprintln!("{}", not_built(&why));
        return EXIT_NOT_STARTED;
    }
    let Some(real) = find_real(tool, &env, &kit.root, &cwd) else {
        eprintln!("{}", not_built(&format!("{tool}: not found on PATH")));
        return EXIT_NOT_FOUND;
    };
    // Asked ahead of the choice of a runner: the Node one refuses every clean.
    if let Some(refused) = (tool == CARGO).then(|| clean_refusal(args, &cwd, &real, &env)).flatten() {
        eprintln!("{refused}");
        return EXIT_REFUSED;
    }
    let judged = judge(tool, args, &cwd);
    // What a build that holds cores starts runs untouched, whichever runner took them.
    let is_free = (judged.sub == CLEAN && !cfg!(windows)) || (judged.compiles && env.non_empty(HELD_ENV).is_none());
    if let Some(why) = of_node(&cwd, &env).filter(|_| by_shim && is_free) {
        if kit.node.is_empty() {
            kit.node = shim_path::find_real(NODE, &env, None, &cwd).unwrap_or_default();
        }
        return run_in_node(&kit, tool, args, &env, why);
    }
    carry_out(&kit, tool, &real, args, &judged, &cwd, &env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_without_node_in_checkout_and_runtime() {
        let dir = std::env::temp_dir().join(format!("kit-native-root-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("rust")).unwrap();
        std::fs::write(dir.join("rust/published-programs.json"), "{}").unwrap();
        for path in ["rust/target/debug/kit-build.exe", "bin/kit-build.exe"] {
            assert_eq!(root_above(&dir.join(path)), dir.to_string_lossy());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
