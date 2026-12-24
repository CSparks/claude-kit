//! A probe command's output (scripts/broker/build-probes.mjs). The commit-memory and running-game readings are taken
//! by waiting builds alone and stay JavaScript.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use kit_base::Env;

pub const PROBE_TIMEOUT_MS: u64 = 15000;
const POLL: Duration = Duration::from_millis(10);

/// The stdout of `cmd`, `None` when it cannot start, fails or runs past `timeout_ms` (it is then killed).
pub fn probe_output(cmd: &str, args: &[&str], timeout_ms: u64, env: &Env) -> Option<String> {
    let mut command = Command::new(cmd);
    command.args(args).env_clear().envs(env.iter()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().ok()?;
    let mut pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).map(|_| bytes)
    });
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let bytes = reader.join().ok()?.ok()?;
    status.success().then(|| String::from_utf8_lossy(&bytes).into_owned())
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
