//! Stop (hooks/framework-drift-stop.mjs): a session that wrote framework files which are not on the framework's main, or
//! moved a submodule pin it has not committed, is held once per distinct set of that work. Git runs only for a checkout
//! or submodule the session wrote into. Work one of the session's agents still has in hand is listed and holds nothing
//! (KIT-T2330).

mod in_progress;
mod own_runs;
mod pins;
mod unowned;
mod writes;

pub use unowned::{may_have_unowned, unowned_notice};

use std::collections::BTreeMap;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_reply_rules::stop::{field, main_thread_stop, session};
use hook_session_rules::framework_drift::discover::registered_checkouts_of;
use hook_session_rules::framework_drift::safe_git::safe_git;
use hook_session_rules::framework_drift::state::read_drift;
use hook_session_rules::Host;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::paths::project_root;
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::frameworks::frameworks::load_frameworks;
use kit_store::registry::{read_registry, registry_path};

use in_progress::Agents;
use writes::{normal_path, session_writes, Written, Writes};

pub const CHECK: &dyn Check = &FrameworkDriftStop;

const CHECK_ID: &str = "framework-drift-stop";
const SHOWN_FILES: usize = 5;
const COMMITS_READ: &str = "--max-count=20";
const MS_PER_SECOND: i64 = 1000;
/// A stop of a session that wrote into a submodule asks git of its pins and of the framework checkouts.
const SUBMODULE_BUDGET: Budget = Budget { ms: 2_000, starts: 30 };

pub struct FrameworkDriftStop;

struct Unfinished {
    framework: String,
    path: String,
    uncommitted: Vec<String>,
    unpushed: usize,
    /// Files and commits each agent has in hand.
    held: BTreeMap<String, (usize, usize)>,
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

/// The holder of each local commit whose every file an agent has in hand. A merge lists no file and has none.
fn held_commits(checkout: &str, written: &Writes, agents: &mut Agents, host: Host) -> Vec<String> {
    let args = ["--no-optional-locks", "-C", checkout, "log", "--format=%x01", "--name-only", "HEAD", "--branches", "--not", "origin/main"];
    let listed = safe_git(&args, host);
    let mut holder_of = |relative: &str| {
        let file = normal_path(&jspath::join(Style::native(), &[checkout, relative]));
        written.get(&file).and_then(|write| agents.holder(write, checkout, &file))
    };
    listed
        .text()
        .split('\u{1}')
        .filter_map(|commit| {
            let files: Vec<&str> = commit.lines().map(str::trim_end).filter(|line| !line.is_empty()).collect();
            let holders: Option<Vec<String>> = files.iter().map(|file| holder_of(file)).collect();
            holders?.into_iter().next()
        })
        .collect()
}

fn unfinished(call: &Call, written: &Writes, agents: &mut Agents) -> Vec<Unfinished> {
    let frameworks = load_frameworks(&jspath::join(Style::native(), &[&call.kit_root, "frameworks"]));
    let registry = read_registry(&registry_path(&call.env));
    let host = Host { env: &call.env, kit_root: &call.kit_root };
    let mut out = Vec::new();
    for checkout in registered_checkouts_of(&frameworks, &registry, written.keys()) {
        if call.time_is_up() {
            break;
        }
        let drift = read_drift(&checkout.path, host);
        let held = |relative: &&String| {
            let file = normal_path(&jspath::join(Style::native(), &[&checkout.path, relative.as_str()]));
            written.get(&file).is_some_and(|write| !write_landed(&checkout.path, relative.as_str(), write, host))
        };
        let mut uncommitted = Vec::new();
        let mut in_hand: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for relative in drift.tracked_edits.iter().chain(&drift.untracked).filter(held) {
            let file = normal_path(&jspath::join(Style::native(), &[&checkout.path, relative.as_str()]));
            match written.get(&file).and_then(|write| agents.holder(write, &checkout.path, &file)) {
                Some(agent) => in_hand.entry(agent).or_default().0 += 1,
                None => uncommitted.push(relative.clone()),
            }
        }
        let mut unpushed = drift.local_commits.len();
        if unpushed > 0 {
            for agent in held_commits(&checkout.path, written, agents, host).into_iter().take(unpushed) {
                in_hand.entry(agent).or_default().1 += 1;
                unpushed -= 1;
            }
        }
        if !uncommitted.is_empty() || unpushed > 0 || !in_hand.is_empty() {
            out.push(Unfinished { framework: checkout.framework, path: checkout.path, uncommitted, unpushed, held: in_hand });
        }
    }
    out
}

fn lines(list: &[Unfinished]) -> Vec<String> {
    let mut out = Vec::new();
    for one in list.iter().filter(|one| !one.uncommitted.is_empty() || one.unpushed > 0) {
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

fn in_hand_lines(list: &[Unfinished]) -> Vec<String> {
    list.iter()
        .flat_map(|one| {
            let path = one.path.replace('\\', "/");
            one.held.iter().map(move |(agent, (files, commits))| {
                format!("  in progress by {agent} in {path}: {files} uncommitted file(s), {commits} local commit(s)")
            })
        })
        .collect()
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

    fn budget_for(&self, call: &Call) -> Budget {
        if pins::touched(call).1.is_empty() { Budget::ORDINARY } else { SUBMODULE_BUDGET }
    }

    // A session that wrote a framework file pays for git in that checkout; the ordinary one starts nothing.
    fn run(&self, call: &Call) -> Verdict {
        let transcript = field(call, "transcript_path");
        if !main_thread_stop(call, CHECK_ID) || !is_local(transcript, Style::native()) {
            return Ok(Answer::pass());
        }
        let written = session_writes(transcript);
        let moved = pins::moved_pins(call);
        if written.is_empty() && moved.is_empty() {
            return Ok(Answer::pass());
        }
        let mut agents = Agents::new(transcript, &project_root(field(call, "cwd")), call.clock.now_ms);
        let list = unfinished(call, &written, &mut agents);
        let framework = lines(&list).join("\n");
        let said: Vec<String> = [(!framework.is_empty()).then(|| message(&framework)), pins::message(&moved)].into_iter().flatten().collect();
        let found = said.join("\n");
        let in_hand: String = in_hand_lines(&list).iter().map(|line| format!("{line}\n")).collect();
        // Not recorded as held once the block can no longer arrive; work in hand is never recorded, so it holds the
        // first stop after its agent ends.
        if found.is_empty()
            || call.time_is_up()
            || !first_sighting(&format!("framework-drift-stop-{}", session(call)), &found, &call.env)
        {
            return Ok(Answer::pass().note(&in_hand));
        }
        Ok(Answer::refuse(format!("{found}\n{in_hand}{}", exclude_footer(CHECK_ID, &call.transcript()))))
    }
}
