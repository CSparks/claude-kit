//! Has the hook service of a published copy take over at once, with no gap. The running one goes on until the new one has
//! proved itself, and stays when it cannot (hook-service/src/start.rs).

use kit_base::Env;

use crate::children::heard;
use crate::places::{exists, join};

const PROGRAM: &str = if cfg!(windows) { "hook-service.exe" } else { "hook-service" };
/// Above the program's own limit for a swap.
const LIMIT_MS: u64 = 200_000;

/// Puts a service of the kit folder `root` in the place of the running one: whether it did, and what it said.
pub fn restart(root: &str, cwd: &str, env: &Env) -> (bool, String) {
    let program = join(&[root, "bin", PROGRAM]);
    if !exists(&program) {
        return (false, format!("{root} holds no hook service; a running one goes on"));
    }
    heard(&program, &["--root", root, "--restart"], cwd, env, LIMIT_MS)
}

/// [`restart`] where a service runs; nothing where none does.
pub fn tell(root: &str, cwd: &str, env: &Env) -> (bool, String) {
    let home = env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string);
    let place = env.non_empty("CLAUDE_KIT_HOOK_SERVICE_DIR").map_or_else(|| join(&[&home, "claude-kit-hook-service"]), str::to_string);
    if exists(&join(&[&place, "service.json"])) { restart(root, cwd, env) } else { (true, String::new()) }
}
