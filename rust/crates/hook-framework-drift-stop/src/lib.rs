//! Stop (hooks/framework-drift-stop.mjs): a session that wrote framework files which are not on the framework's main is
//! held once per distinct set of that work. Git runs only for a checkout the session wrote into.

mod writes;

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::{field, main_thread_stop, session};
use hook_session_rules::framework_drift::discover::framework_checkouts;
use hook_session_rules::framework_drift::safe_git::safe_git;
use hook_session_rules::framework_drift::state::read_drift;
use hook_session_rules::Host;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::frameworks::frameworks::load_frameworks;
use kit_store::registry::{read_registry, registry_path};

use writes::{normal_path, session_writes, Written, Writes};

pub const CHECK: &dyn Check = &FrameworkDriftStop;

const CHECK_ID: &str = "framework-drift-stop";
const SHOWN_FILES: usize = 5;
const COMMITS_READ: &str = "--max-count=20";
const MS_PER_SECOND: i64 = 1000;

pub struct FrameworkDriftStop;

struct Unfinished {
    framework: String,
    path: String,
    uncommitted: Vec<String>,
    unpushed: usize,
}

/// True when a commit on origin/main that changed the file, authored at or after the write, holds the written text.
fn write_landed(checkout: &str, relative: &str, write: &Written, host: Host) -> bool {
    let written = write.text(&normal_path(&jspath::join(Style::native(), &[checkout, relative])));
    let Some(at_ms) = write.at_ms.filter(|_| !written.is_empty()) else { return false };
    let git = |args: &[&str]| {
        let mut all = vec!["--no-optional-locks", "-C", checkout];
        all.extend_from_slice(args);
        safe_git(&all, host).text().to_string()
    };
    let commits = git(&["log", COMMITS_READ, "--format=%H %at", "origin/main", "--", relative]);
    let wanted = written.replace("\r\n", "\n");
    commits.lines().filter_map(|row| row.split_once(' ')).any(|(sha, at)| {
        at.trim().parse::<i64>().is_ok_and(|at| at >= at_ms.div_euclid(MS_PER_SECOND))
            && git(&["cat-file", "blob", &format!("{sha}:{relative}")]).replace("\r\n", "\n").contains(&wanted)
    })
}

fn unfinished(call: &Call, written: &Writes) -> Vec<Unfinished> {
    let frameworks = load_frameworks(&jspath::join(Style::native(), &[&call.kit_root, "frameworks"]));
    let registry = read_registry(&registry_path(&call.env));
    let host = Host { env: &call.env, kit_root: &call.kit_root };
    let mut out = Vec::new();
    for checkout in framework_checkouts(&frameworks, &registry, &call.env).into_iter().filter(|c| c.registered) {
        let prefix = format!("{}/", normal_path(&checkout.path));
        if !written.keys().any(|file| file.starts_with(&prefix)) || call.time_is_up() {
            continue;
        }
        let drift = read_drift(&checkout.path, host);
        let held = |relative: &&String| {
            let file = normal_path(&jspath::join(Style::native(), &[&checkout.path, relative.as_str()]));
            written.get(&file).is_some_and(|write| !write_landed(&checkout.path, relative.as_str(), write, host))
        };
        let uncommitted: Vec<String> = drift.tracked_edits.iter().chain(&drift.untracked).filter(held).cloned().collect();
        if !uncommitted.is_empty() || !drift.local_commits.is_empty() {
            out.push(Unfinished { framework: checkout.framework, path: checkout.path, uncommitted, unpushed: drift.local_commits.len() });
        }
    }
    out
}

fn lines(list: &[Unfinished]) -> Vec<String> {
    let mut out = Vec::new();
    for one in list {
        out.push(format!("  {} ({})", one.path.replace('\\', "/"), one.framework));
        if !one.uncommitted.is_empty() {
            let shown = one.uncommitted.iter().take(SHOWN_FILES).cloned().collect::<Vec<_>>().join(", ");
            let more = if one.uncommitted.len() > SHOWN_FILES { format!(" +{} more", one.uncommitted.len() - SHOWN_FILES) } else { String::new() };
            out.push(format!("    uncommitted, written this session: {shown}{more}"));
        }
        if one.unpushed > 0 {
            let plural = if one.unpushed == 1 { "" } else { "s" };
            out.push(format!("    {} local commit{plural} not on origin/main", one.unpushed));
        }
    }
    out
}

fn message(lines: &str) -> String {
    [
        "",
        "Framework work left behind (KIT-D202, KIT-D203): this session wrote framework files that are not on the framework's main:",
        lines,
        "Land it before the session ends: copy the files to D:\\dev\\framework-backups\\<date>, finish them to compiling, commit with their ticket,",
        "push to the framework's main and re-pin the games. A stash, a parked patch or leaving it for an absent owner is no landing.",
        "Work another session reconciles right now: say so in the closing reply and stop again.",
    ]
    .join("\n")
}

impl Check for FrameworkDriftStop {
    fn name(&self) -> &'static str {
        "framework-drift-stop"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    // A session that wrote a framework file pays for git in that checkout; the ordinary one starts nothing.
    fn run(&self, call: &Call) -> Verdict {
        let transcript = field(call, "transcript_path");
        if !main_thread_stop(call, CHECK_ID) || !is_local(transcript, Style::native()) {
            return Ok(Answer::pass());
        }
        let written = session_writes(transcript);
        if written.is_empty() {
            return Ok(Answer::pass());
        }
        let list = unfinished(call, &written);
        if list.is_empty() {
            return Ok(Answer::pass());
        }
        let found = lines(&list).join("\n");
        // Not recorded as held once the block can no longer arrive.
        if call.time_is_up() || !first_sighting(&format!("framework-drift-stop-{}", session(call)), &found, &call.env) {
            return Ok(Answer::pass());
        }
        Ok(Answer::refuse(format!("{}\n{}", message(&found), exclude_footer(CHECK_ID, &call.transcript()))))
    }
}
