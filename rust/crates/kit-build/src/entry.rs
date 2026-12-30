//! `kit-build [--kit <root>] [--node <program>] cargo <args...>`: carries out one cargo call and answers with its exit code.
//!
//! A call that compiles nothing, or one made by a build that already holds cores, runs untouched. A compiling call this
//! program does not carry out goes to the Node runner, with the reason in the build log. With `--shim` in front, as the cargo
//! shim calls it, a compiling call of a project whose builds the budget file does not give this program goes there too.
//!
//! `kit-build log [<project>] [--since 2h] [--failed]` reads that log back; `builds --log` hands over to it.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::build_budget::{budget_config_path, project_switch};
use kit_broker::builds::build_run::find_real;
use kit_broker::builds::shim_path;
use kit_broker::slots::command_text::command_text;
use kit_store::command::Call;

use crate::child::{exit_code, start, Output};
use crate::command::{judge, Judged};
use crate::machine::now_ms;
use crate::{job_pool, log, log_reader};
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
/// `node` keeps a call with the Node runner, whatever the budget file says.
pub const RUNNER_ENV: &str = "CLAUDE_KIT_BUILD_RUNNER";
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

/// The nearest folder above this program that holds the Node runner.
fn root_of_program() -> String {
    let program = std::env::current_exe().unwrap_or_default();
    let holds = |dir: &&Path| Path::new(&runner_of(&dir.to_string_lossy())).exists();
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

/// Gives the call to the Node runner and logs why; `sub` is the subcommand of cargo it names.
pub fn hand_over(kit: &Kit, args: &[String], sub: &str, cwd: &str, env: &Env, why: &str) -> i32 {
    log::handed_over(env, cwd, &command_text(args, sub), why);
    let mut env = env.clone();
    env.set(RUNNER_ENV, "node");
    run_in_node(kit, args, &env, why)
}

fn run_in_node(kit: &Kit, args: &[String], env: &Env, why: &str) -> i32 {
    if kit.root.is_empty() || kit.node.is_empty() {
        eprintln!("{}", not_built(&format!("{why}, and that runner or node was not found")));
        return EXIT_NOT_STARTED;
    }
    let call = [[runner_of(&kit.root), "cargo".to_string()].as_slice(), args].concat();
    let Some(mut child) = start(&kit.node, &call, env, None, Output::Inherit) else { return EXIT_NOT_STARTED };
    child.wait().map_or(EXIT_NOT_STARTED, exit_code)
}

/// Whether builds in `cwd` are this program's: the variable says so, else the budget file for the project.
fn is_chosen(cwd: &str, env: &Env) -> bool {
    let named = env.non_empty(RUNNER_ENV).map(str::to_string);
    named.or_else(|| project_switch(&budget_config_path(env), "runner", cwd)).as_deref() == Some("rust")
}

/// Why the Node runner carries this call out.
fn not_ours(judged: &Judged) -> Option<String> {
    if !cfg!(windows) {
        return Some("the Rust runner runs on Windows alone".to_string());
    }
    (!judged.is_carried_out() && (judged.compiles || judged.sub == "clean")).then(|| format!("the Rust runner does not carry out cargo {} yet", judged.sub))
}

fn sweep_here(call: Call) -> i32 {
    let Some(answer) = kit_sweep::command::run(&call) else {
        eprintln!("kit-build sweep: --after-build <folder>, --check, or [root...] [--dry-run] [--walk] --json");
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
    if kit.node.is_empty() {
        kit.node = shim_path::find_real("node", &env, None, &cwd).unwrap_or_default();
    }
    if args.first().map(String::as_str) != Some("cargo") {
        eprintln!("usage: kit-build [--kit <root>] [--node <program>] cargo <args...>, or kit-build log [<project>] [--since 2h] [--failed]");
        return EXIT_REFUSED;
    }
    let args = &args[1..];
    if depth(&env) >= MAX_DEPTH {
        let why = format!("cargo: the build shim has started itself {MAX_DEPTH} times in a row; stopped. A shim folder is ahead of the real cargo on PATH and no real one was found past it (KIT-T1830)");
        eprintln!("{}", not_built(&why));
        return EXIT_NOT_STARTED;
    }
    let Some(real) = find_real("cargo", &env, &kit.root, &cwd) else {
        eprintln!("{}", not_built("cargo: not found on PATH"));
        return EXIT_NOT_FOUND;
    };
    let judged = judge(args, &cwd);
    if env.non_empty(HELD_ENV).is_some() && judged.sub != "clean" {
        return run_untouched(&real, args, &env);
    }
    if by_shim && (judged.compiles || judged.sub == "clean") && !is_chosen(&cwd, &env) {
        return run_in_node(&kit, args, &env, "this project's builds go to the kit's other build runner");
    }
    if let Some(why) = not_ours(&judged) {
        return hand_over(&kit, args, &judged.named,&cwd, &env, &why);
    }
    if !judged.compiles {
        return run_untouched(&real, args, &env);
    }
    run_gated(&Build { kit: &kit, real: &real, args, judged: &judged, cwd: &cwd, env: &env })
}
