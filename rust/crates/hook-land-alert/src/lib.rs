//! Stop (hooks/land-alert.mjs): work that landed this turn is never silent. The stop is held once per landing until the
//! reply says what landed and what can be tried, and until each open bug on the changed code is fixed or waived.

mod bugs;
mod evidence;
mod handoff;
mod listed;

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::announced_landings::{named_in_reply, unannounced};
use hook_reply_rules::landed_commits::{is_pushed, landed_this_turn, Commit, LAND_SLOT, TURN_SKEW_MS};
use hook_reply_rules::open_bug_handover::{has_uat_line, still_blocking, Blocking, Bug, UAT_LEADS};
use hook_reply_rules::receipt_lines::{commit_line, FILL_LINE};
use hook_reply_rules::reflog;
use hook_reply_rules::stop::{digest, field, set, turn_store};
use hook_reply_rules::turn_transcript::turn_start_of;
use kit_base::jstext;
use kit_store::block_triage::triage_footer;
use kit_store::cache::{say_once, Unavailable};
use kit_store::git_state::remote_web_url;
use kit_store::transcript::Digest;
use regex::Regex;
use serde_json::json;

use bugs::{open_bugs, OpenBug};
use listed::missed_listed;

pub const CHECK: &dyn Check = &LandAlert;

const CHECK_ID: &str = "landing-alert";
const MAX_LISTED: usize = 12;
const MIN_QUOTE_CHARS: usize = 3;

/// The reply already told him the work landed.
static LANDED_RECEIPT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\[no-?alert(?-u:\b)",
        r"|(?-u:\b)(?:landed|pushed|deployed|shipped|published|went live|is live|now live)(?-u:\b)",
        r"|(?-u:\b)commit(?:ted|s)?(?-u:\b)[^\n]*(?-u:\b)[0-9a-f]{7,40}(?-u:\b)",
        r"|/commit/[0-9a-f]{7,40}(?-u:\b)",
        r"|(?-u:\b)[0-9a-f]{7,40}(?-u:\b)[^\n]*(?-u:\b)(?:landed|pushed|deployed|shipped|committed)(?-u:\b)",
    ))
    .ok()
});

/// The reply says what can be tried.
static TEST_RECEIPT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\[no-?(?:test|alert)(?-u:\b)",
        r"|(?-u:\b)(?:UAT|to try|nothing to test|can be tested)(?-u:\b)",
        r"|(?-u:\b)(?:tested?|verif(?:y|ied|ies))(?-u:\b)",
        r"|(?-u:\b)repro(?:duce|duced|s)?(?-u:\b)",
        r"|(?-u:\b)(?:cargo|npm|pnpm|yarn|pytest|jest|vitest|mocha|gradle|maven|go test|make|race_sim|geom_lint|preview)(?-u:\b)",
        r"|(?-u:\b)[0-9]+\s+passed(?-u:\b)",
    ))
    .ok()
});

fn says(pattern: &LazyLock<Option<Regex>>, reply: &str) -> bool {
    pattern.as_ref().is_some_and(|re| re.is_match(reply))
}

pub struct LandAlert;

fn waiver_form(id: &str) -> String {
    format!("[open-bug-waived: {id} \"<the maintainer's own words>\"]")
}

fn waived_in(reply: &str, id: &str) -> bool {
    let tag = format!(r#"\[open-bug-waived:\s*{}\s+["“][^"”\n]{{{MIN_QUOTE_CHARS},}}["”]\s*\]"#, regex::escape(id));
    Regex::new(&tag).is_ok_and(|re| re.is_match(reply))
}

/// The open bugs the reply neither waives nor handles, each with why it still stands.
fn unwaived(call: &Call, root: &str, landed: &[Commit], reply: &str) -> Result<Vec<(OpenBug, Blocking)>, Unavailable> {
    let subjects = landed.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>().join(" ");
    let found = open_bugs(call, root, landed)?.into_iter().filter(|bug| !waived_in(reply, &bug.id));
    Ok(found
        .filter_map(|bug| {
            let why = still_blocking(reply, &Bug { id: &bug.id, title: &bug.title, matched: &bug.matched }, &subjects)?;
            Some((bug, why))
        })
        .collect())
}

struct Alert<'a> {
    root: &'a str,
    landed: &'a [Commit],
    pushed: bool,
    has_landing: bool,
    has_test: bool,
    bugs: &'a [(OpenBug, Blocking)],
}

fn render(call: &Call, alert: &Alert) -> String {
    let state = if alert.pushed {
        "PUSHED (building) — confirm it is LIVE once the deploy completes"
    } else {
        "COMMITTED locally — NOT pushed yet (push at the task boundary, then confirm)"
    };
    let mut lines = vec![
        String::new(),
        "⚑ LANDING ALERT — work landed this turn. Tell the maintainer WHAT landed + WHAT CAN BE TESTED.".to_string(),
        format!("  State: {state}."),
        String::new(),
        "Receipt skeleton (the lines `t receipt` prints; complete the reply from them):".to_string(),
    ];
    let web = alert.pushed.then(|| remote_web_url(alert.root, &call.env)).flatten();
    for commit in alert.landed.iter().take(MAX_LISTED) {
        lines.push(commit_line(alert.root, commit, &call.env));
        lines.extend(web.as_ref().map(|base| format!("      {base}/commit/{}", commit.sha)));
    }
    if alert.landed.len() > MAX_LISTED {
        lines.push(format!("  …+{} more (t receipt lists them)", alert.landed.len() - MAX_LISTED));
    }
    lines.extend([FILL_LINE.to_string(), String::new(), "This alert is structural (KIT-T021/T099), not optional. To clear the gate:".to_string()]);
    if !alert.has_landing {
        let unnamed = alert.landed.iter().take(MAX_LISTED).map(|c| c.short_sha.as_str()).collect::<Vec<_>>().join(", ");
        lines.push(format!("  - MISSING: sha not found for {unnamed} — name the sha (a table cell or code span counts) or say \"pushed\"/\"deployed\"/\"landed\";"));
    }
    if !alert.has_test {
        lines.push("  - MISSING: no UAT step or no-test tag found — state WHAT THE MAINTAINER CAN UAT — a user-facing command/experience to try (open X, run Y and read it), or \"[no-test: <reason>]\"; automated suites are Claude's to run — cite results, never assign them (KIT-D045);".to_string());
        let leads = UAT_LEADS.iter().map(|lead| format!("\"{lead}:\"")).collect::<Vec<_>>().join(", ");
        lines.push(format!("    accepted: a line led by {leads} with the step after it (a bold lead, a bullet list below it and \", at <sha>\" before the colon all count), or \"[no-test: <reason>]\";"));
    }
    for (bug, why) in alert.bugs {
        let priority = if bug.priority.is_empty() { "no priority" } else { &bug.priority };
        let named = format!("OPEN BUG on this landing: {} [{priority}] {} — its text names {}, which the landed commits changed.", bug.id, bug.title, bug.matched.join(", "));
        lines.push(match why {
            Blocking::Unmentioned => format!("  - {named} Your reply hands nothing over, so it needs no waiver, but it must tell him in plain words that this bug is still open (use the words of its title); say that in one line (KIT-T1817);"),
            Blocking::Handover => format!("  - {named} Fix it, or hand the feature over only with {} quoting his words (KIT-T1759); a reply that offers nothing to try, ends in [no-test: <reason>] and says the bug is open needs no waiver (KIT-T1817);", waiver_form(&bug.id)),
        });
    }
    lines.push("  - if a deploy follows, confirm when it is LIVE (not just pushed);".to_string());
    if alert.bugs.is_empty() {
        lines.push("  - or \"[no-alert: <reason>]\" to suppress the whole gate.".to_string());
    }
    lines.push(String::new());
    lines.join("\n")
}

impl Check for LandAlert {
    fn name(&self) -> &'static str {
        "land-alert"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    // A turn without a commit reads the reflog and starts nothing.
    fn run(&self, call: &Call) -> Verdict {
        if set(call, "stop_hook_active") || !call.adopted() {
            return Ok(Answer::pass());
        }
        let Some(digest) = digest(call) else { return Ok(Answer::pass()) };
        let turn = turn_start_of(&digest);
        let root = call.root();
        if turn.turn_start_ms == 0 {
            return Ok(Answer::pass());
        }
        let carried = field(call, "last_assistant_message");
        let reply = if jstext::trim(carried).is_empty() { turn.last_assistant.clone().unwrap_or_default() } else { carried.to_string() };
        let listed = missed_listed(call, &root, &digest.shas_said(), &reply);
        let mut answer = turn_alert(call, &digest, &root, turn.turn_start_ms, &reply)?;
        if call.time_is_up() {
            return Ok(answer);
        }
        listed.record(call, &root);
        if listed.alert.is_empty() {
            return Ok(answer);
        }
        let footer = triage_footer(&call.transcript());
        let turns_text = answer.refusal.take().map_or_else(String::new, |text| text.strip_suffix(&footer).map_or_else(|| text.clone(), str::to_string));
        Ok(Answer { refusal: Some(format!("{turns_text}{}{footer}", listed.alert)), ..answer })
    }
}

/// The alert on what was committed this turn.
fn turn_alert(call: &Call, digest: &Digest, root: &str, turn_start_ms: i64, reply: &str) -> Verdict {
    if call.head().is_empty() || !reflog::may_have_committed(root, turn_start_ms - TURN_SKEW_MS) {
        return Ok(Answer::pass());
    }
    let landed = unannounced(landed_this_turn(root, turn_start_ms, &call.env), digest.shas_named_before());
    if landed.is_empty() {
        return Ok(Answer::pass());
    }
    let head = call.head();
        let pushed = is_pushed(root, &call.env);
        let turns = turn_store(call);
        let marker = format!("{head}:{}", if pushed { "pushed" } else { "local" });
        if turns.read(root, LAND_SLOT).is_some_and(|state| state["alerted"] == marker.as_str()) {
            return Ok(Answer::pass());
        }
        let has_landing = says(&LANDED_RECEIPT, reply) || !named_in_reply(landed.clone(), reply).is_empty();
        let has_test = says(&TEST_RECEIPT, reply) || has_uat_line(reply);
        // The alert still goes out when the bugs cannot be looked up, and says so once.
        let found = unwaived(call, root, &landed, reply);
        let looked = found.is_ok();
        let (bugs, unchecked) = match found {
            Ok(bugs) => (bugs, None),
            Err(why) => (Vec::new(), say_once(&call.env, field(call, "session_id"), &why)),
        };
        let listed: Vec<&str> = landed.iter().map(|c| c.sha.as_str()).collect();
        let listing = json!({ "alerted": marker, "listed": listed, "turnStartMs": turn_start_ms, "at": call.clock.now_ms });
        let satisfied = has_landing && has_test && bugs.is_empty();
        // Nothing is recorded as alerted once the alert can no longer arrive.
        if call.time_is_up() {
            return Ok(Answer::pass());
        }
        // A good reply is not the end of it while the bugs were not looked up: the next stop on this landing looks again.
        let settled = if satisfied { looked } else { bugs.is_empty() || !has_landing || !has_test };
        if settled {
            turns.write(root, &listing, LAND_SLOT);
        }
        let said = unchecked.unwrap_or_default();
        if satisfied {
            return Ok(Answer::pass().note(&said));
        }
        let alert = Alert { root, landed: &landed, pushed, has_landing, has_test, bugs: &bugs };
        Ok(Answer::refuse(format!("{}{}", render(call, &alert), triage_footer(&call.transcript()))).note(&said))
}
