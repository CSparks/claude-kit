//! SessionStart, UserPromptSubmit, PostToolUse, Stop: keeps the kit web UI up while a session runs (hooks/web-ui-ensure.mjs,
//! KIT-D185). It marks the machine active and starts the data server and the page server when they do not run, unless the
//! published copy brings the built page: the hook service serves that one. It waits for neither, and no failure of the page is
//! told: a machine may be without it.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use hook_core::{Answer, Budget, Call, Check, Event, Verdict};
use hook_reply_rules::asked_page::{is_page_published, kit_repo, vite_port, vite_ui, HOST};
use kit_base::detached::spawn_in;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::iso_time::iso_string;
use kit_base::Env;
use kit_store::subagent_transcript::claude_home;
use serde_json::json;

use crate::web_ui::{live_lease, web_dir};

const NODE: &str = "node";
/// A server that was started and does not answer yet is not started again before this.
const STARTING: Duration = Duration::from_secs(20);
const PROBE: Duration = Duration::from_millis(100);
const PROBED_FOR_MS: i64 = 30_000;
const UNSET_TOLD: &str = "kit-repo-told";

pub struct WebUiEnsure;

/// One caller at a time starts a server. The file stays until it is [`STARTING`] old.
fn my_turn(lock: &Path) -> bool {
    let take = || OpenOptions::new().write(true).create_new(true).open(lock).and_then(|mut file| write!(file, "{}", std::process::id())).is_ok();
    let old = || fs::metadata(lock).and_then(|meta| meta.modified()).is_ok_and(|at| SystemTime::now().duration_since(at).is_ok_and(|age| age >= STARTING));
    take() || (old() && fs::remove_file(lock).is_ok() && take())
}

/// Starts `node <args>` in `dir` when it is this caller's turn; its process id.
fn start(lock: &Path, dir: &Path, args: &[&str], env: &Env) -> io::Result<Option<u32>> {
    if !my_turn(lock) {
        return Ok(None);
    }
    let started = spawn_in(&dir.to_string_lossy(), NODE, args, env);
    if started.is_err() {
        let _ = fs::remove_file(lock);
    }
    started.map(|child| Some(child.id()))
}

/// The published runtime's server, else the one of this kit: a checkout never holds the machine's port.
fn start_server(web: &Path, call: &Call) -> io::Result<()> {
    let env = &call.env;
    let runtime = env.non_empty("CLAUDE_KIT_RUNTIME").map_or_else(|| Path::new(&claude_home(env).home).join("claude-kit-runtime"), Into::into);
    let mut kits = [runtime.join("current"), Path::new(&call.kit_root).to_path_buf()].into_iter();
    let Some(server) = kits.find_map(|kit| Some(kit.join("server").join("index.mjs")).filter(|file| file.exists())) else { return Ok(()) };
    start(&web.join("starting.lock"), web, &[&server.to_string_lossy()], env).map(drop)
}

/// True for one event in [`PROBED_FOR_MS`]: a page that is down holds each probe for all of [`PROBE`].
fn probe_is_due(web: &Path, port: u16, now_ms: i64) -> bool {
    static PROBED: Mutex<BTreeMap<(PathBuf, u16), i64>> = Mutex::new(BTreeMap::new());
    let mut probed = PROBED.lock().unwrap_or_else(PoisonError::into_inner);
    let last = probed.entry((web.to_path_buf(), port)).or_insert(i64::MIN);
    let is_due = now_ms.saturating_sub(*last) >= PROBED_FOR_MS;
    if is_due {
        *last = now_ms;
    }
    is_due
}

fn start_page(web: &Path, call: &Call) -> io::Result<()> {
    let (env, port) = (&call.env, vite_port(&call.env));
    let Some((ui, vite)) = vite_ui(env) else { return Ok(()) };
    if !probe_is_due(web, port, call.clock.now_ms) || TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), PROBE).is_ok() {
        return Ok(());
    }
    let args = [&*vite.to_string_lossy(), "--host", HOST, "--port", &port.to_string(), "--strictPort"];
    match start(&web.join("vite-starting.lock"), &ui, &args, env)? {
        Some(pid) => fs::write(web.join("vite.json"), json!({ "pid": pid, "port": port, "startedAt": iso_string(call.clock.now_ms) }).to_string()),
        None => Ok(()),
    }
}

/// Said once on this machine while the kit checkout is not set, where the session reads it.
fn unset_notice(web: &Path, call: &Call) -> Option<String> {
    let told = web.join(UNSET_TOLD);
    if !matches!(call.event(), Event::SessionStart | Event::UserPromptSubmit) || told.exists() || kit_repo(&call.env).is_some() {
        return None;
    }
    fs::write(told, iso_string(call.clock.now_ms)).ok()?;
    let command = Path::new(&call.kit_root).join("scripts").join("registry-set.mjs");
    Some(format!(
        "The kit web page server on port {} did not start: the kit checkout is not set. Run once: node \"{}\" kit-repo \"<path of the claude-kit checkout>\"",
        vite_port(&call.env),
        command.display()
    ))
}

impl Check for WebUiEnsure {
    fn name(&self) -> &'static str {
        "web-ui-ensure"
    }

    fn check_id(&self) -> &'static str {
        "web-ui-ensure"
    }

    /// Room for the probe of a page that does not answer.
    fn budget(&self) -> Budget {
        Budget { ms: 200, starts: 0 }
    }

    fn run(&self, call: &Call) -> Verdict {
        let web = web_dir(&call.env);
        if is_gate_dry_run(&call.env) || fs::create_dir_all(&web).and_then(|()| fs::write(web.join("active"), "")).is_err() {
            return Ok(Answer::pass());
        }
        if is_page_published(&call.env) {
            return Ok(Answer::pass());
        }
        if live_lease(&web).is_none() {
            let _ = start_server(&web, call);
        }
        let _ = start_page(&web, call);
        Ok(unset_notice(&web, call).map_or_else(Answer::pass, |text| Answer::pass().context(text)))
    }
}
