//! The two license lookups: `npm view` and the crates.io API. Each is one program start with a time limit.

use std::cell::OnceCell;
use std::io::ErrorKind;
use std::time::Duration;

use hook_core::Call;
use kit_base::exec::node_cli;
use kit_base::runner::{run_program, Ending, Program};

const LOOKUP_LIMIT: Duration = Duration::from_millis(8000);
const CRATES_API: &str = "https://crates.io/api/v1/crates/";
const AGENT: &str = "claude-kit-license-guard/1.0";

/// What a lookup gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    /// The program's standard output.
    Text(String),
    /// It ran and failed, or ran out of time.
    Failed,
    /// The named program is not there to start.
    NoTool(&'static str),
}

pub trait Registry {
    /// `npm view <pkg> license --json`.
    fn npm_view(&self, call: &Call, pkg: &str) -> Reply;
    /// The crates.io record of a crate.
    fn crate_record(&self, call: &Call, pkg: &str) -> Reply;
}

/// The real registries, made anew for each call.
pub struct Live {
    crates_api: String,
    npm_script: OnceCell<Option<String>>,
}

impl Default for Live {
    fn default() -> Live {
        Live::with_crates_api(CRATES_API)
    }
}

impl Live {
    /// Crate records are read below `base`, which ends in `/`.
    pub fn with_crates_api(base: &str) -> Live {
        Live { crates_api: base.to_string(), npm_script: OnceCell::new() }
    }
}

impl Registry for Live {
    fn npm_view(&self, call: &Call, pkg: &str) -> Reply {
        let view = ["view", pkg, "license", "--json"];
        if !call.env.is_windows() {
            return start("npm", &view, call);
        }
        // Windows starts no `npm.cmd` by the name `npm`, so node runs npm's own script. It is looked for from the
        // home folder: a repo's own copy of npm is not run by a gate.
        match self.npm_script.get_or_init(|| node_cli("npm", &call.env.home_dir(), &call.env)) {
            Some(script) => {
                let args: Vec<&str> = std::iter::once(script.as_str()).chain(view).collect();
                start("node", &args, call)
            }
            None => Reply::NoTool("npm"),
        }
    }

    /// The name goes to `curl` as one encoded argument and is never part of a program text.
    fn crate_record(&self, call: &Call, pkg: &str) -> Reply {
        let url = format!("{}{}", self.crates_api, encode_component(pkg.split('@').next().unwrap_or("")));
        start("curl", &["-q", "-s", "--max-time", "8", "-A", AGENT, &url], call)
    }
}

/// `encodeURIComponent`.
fn encode_component(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Runs `program` in the session's folder and environment, within the lookup's limit and the check's.
fn start(program: &'static str, args: &[&str], call: &Call) -> Reply {
    let limit_ms = u64::try_from(LOOKUP_LIMIT.min(call.time_left()).as_millis()).ok();
    let ran = run_program(&Program { program, args, cwd: &call.cwd, env: &call.env, stdin: None, limit_ms });
    match ran.ending {
        Ending::Exited(Some(0)) => Reply::Text(String::from_utf8_lossy(&ran.stdout).into_owned()),
        Ending::NotStarted(ErrorKind::NotFound) => Reply::NoTool(program),
        _ => Reply::Failed,
    }
}
