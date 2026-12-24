//! `spawnSync` for the broker's reads: both streams whole, an optional time limit, no console window on Windows.

use std::io::{ErrorKind, Read};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use kit_base::Env;

const POLL: Duration = Duration::from_millis(5);

#[derive(Debug, Default)]
pub(crate) struct Spawned {
    /// `None` when the process could not start or was ended at its time limit.
    pub status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// What Node's `error` reads when `status` is `None`.
    pub error: Option<String>,
}

fn drain<R: Read + Send + 'static>(stream: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            let _ = stream.read_to_end(&mut bytes);
        }
        bytes
    })
}

pub(crate) fn spawn(program: &str, args: &[&str], cwd: &str, env: &Env, limit: Option<Duration>) -> Spawned {
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).env_clear().envs(env.iter());
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let failed = |code: &str| Some(format!("Error: spawnSync {program} {code}"));
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let code = if error.kind() == ErrorKind::NotFound { "ENOENT" } else { "UNKNOWN" };
            return Spawned { error: failed(code), ..Spawned::default() };
        }
    };
    let (stdout, stderr) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let started = Instant::now();
    let status = loop {
        match limit {
            None => break child.wait().ok(),
            Some(limit) => match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if started.elapsed() < limit => thread::sleep(POLL),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Spawned { error: failed("ETIMEDOUT"), ..Spawned::default() };
                }
            },
        }
    };
    Spawned {
        status: status.and_then(|s| s.code()),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
        error: None,
    }
}
