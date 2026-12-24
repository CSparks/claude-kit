//! A probe command's output (scripts/broker/build-probes.mjs). The commit-memory and running-game readings are taken
//! by waiting builds alone and stay JavaScript.

use kit_base::runner::{run_program, Program};
use kit_base::Env;

pub const PROBE_TIMEOUT_MS: u64 = 15000;

/// The stdout of `cmd`, `None` when it cannot start, fails or runs past `timeout_ms` (it is then killed).
pub fn probe_output(cmd: &str, args: &[&str], timeout_ms: u64, env: &Env) -> Option<String> {
    let ran = run_program(&Program { program: cmd, args, cwd: ".", env, stdin: None, limit_ms: Some(timeout_ms) });
    ran.succeeded().then(|| String::from_utf8_lossy(&ran.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probe_returns_stdout_or_nothing() {
        let env = Env::from_process();
        let out = probe_output("git", &["--version"], PROBE_TIMEOUT_MS, &env);
        assert!(out.is_some_and(|text| text.starts_with("git version")));
        assert_eq!(probe_output("git", &["no-such-command"], PROBE_TIMEOUT_MS, &env), None);
        assert_eq!(probe_output("no-such-program-kit", &[], PROBE_TIMEOUT_MS, &env), None);
    }
}
