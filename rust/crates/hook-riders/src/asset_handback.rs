//! An asset maker's report carries the method's lines (KIT-D227). One that lacks them is noted for the session's main
//! thread, which `broken-crate-notice` tells on its next tool call. It holds and refuses nothing.

use std::fs;
use std::sync::LazyLock;

use hook_core::Call;
use hook_reply_rules::stop::field;
use hook_session_rules::blocks_hit::{agent_report, waiting_turn};
use kit_base::jspath::{join, Style};
use kit_broker::slots::build_slot_dir::slot_dir;
use regex::Regex;

const ASSET_AGENT: &str = "game-asset-artist";
/// The folder `broken-crate-notice` reads a session's notices from.
const NOTICE_DIR: &str = "long-hold-notices";
/// The labels of the report lines, as agents/game-asset-artist.md writes them.
const LINES: [&str; 7] =
    ["Real object", "Outline match", "Surfaces per object", "Block-only parts", "Edge radius", "Finishes", "Compared"];

fn line_of(label: &str) -> Regex {
    Regex::new(&format!(r"(?mi)^[\s>*_\-•0-9.)]*{label}[*_]*[ \t]*:[*_]*[ \t]*(.*)$")).expect("a fixed pattern")
}

static REPORT_LINES: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| LINES.map(|label| (label, line_of(label))).to_vec());
static SURFACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"=\s*([0-9]+)").expect("a fixed pattern"));

/// The lines a job that shapes no model still owes.
const SURFACE_LINES: [&str; 2] = ["Finishes", "Compared"];
/// A report that says its own work is not over is no hand-back to judge.
static UNFINISHED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:not (?:yet )?(?:finished|complete|done)|unfinished|incomplete|hand[- ]?off|stopped (?:mid|part|before)",
        r"|nothing (?:is |has been )?committed yet|(?:runs?|builds?|tests?|jobs?) (?:is |are )?(?:still )?queued|resume me (?:when|once|after))",
    ))
    .expect("a fixed pattern")
});
static NO_MODEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:shapes? no (?:model|geometry)|no (?:model|geometry) (?:was |is )?(?:shaped|built|changed|made)|(?:surface|shader)s?[- ]only)\b")
        .expect("a fixed pattern")
});

/// What the report lacks, or states above what the method allows.
pub(crate) fn lacking(report: &str) -> Vec<String> {
    let mut found = Vec::new();
    if UNFINISHED.is_match(report) {
        return found;
    }
    let shapes_none = NO_MODEL.is_match(report);
    for (label, pattern) in REPORT_LINES.iter().filter(|(label, _)| !shapes_none || SURFACE_LINES.contains(label)) {
        let Some(value) = pattern.captures(report).map(|line| line[1].trim().to_string()).filter(|v| !v.is_empty()) else {
            found.push(format!("no `{label}:` line"));
            continue;
        };
        if *label == "Block-only parts" && !value.starts_with('0') {
            found.push(format!("block-only parts is {value}, must be 0"));
        }
        let many = SURFACES.captures_iter(&value).any(|count| &count[1] != "1");
        if *label == "Surfaces per object" && many {
            found.push(format!("surfaces per object is {value}, each must be 1"));
        }
    }
    found
}

/// Writes the notice for an asset maker's hand-back, when its report lacks something. `transcript` is read for an
/// asset maker only, so no other agent's stop pays for it.
pub(crate) fn note(call: &Call, transcript: &str) {
    let session: String = field(call, "session_id").chars().filter(|c| c.is_ascii_alphanumeric() || "_-".contains(*c)).collect();
    if !field(call, "agent_type").ends_with(ASSET_AGENT) || session.is_empty() || waiting_turn(transcript, &call.env) {
        return;
    }
    let found = lacking(&agent_report(transcript));
    if found.is_empty() {
        return;
    }
    let agent: String = field(call, "agent_id").chars().filter(char::is_ascii_alphanumeric).collect();
    let folder = join(Style::native(), &[&slot_dir(&call.env), NOTICE_DIR]);
    let text = format!(
        "Asset hand-back from agent {agent} does not meet the method (KIT-D227), so it is not done: {}. Ask that agent for the lines (agents/game-asset-artist.md, the method).\n",
        found.join("; ")
    );
    // A courtesy: a failed write never holds up the agent's stop.
    let _ = fs::create_dir_all(&folder)
        .and_then(|()| fs::write(join(Style::native(), &[&folder, &format!("{session}--asset-{agent}.notice")]), text));
}
